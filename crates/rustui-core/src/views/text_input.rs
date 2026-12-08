//! Edición de texto: [`TextField`] (una línea) y [`TextEditor`] (varias líneas).
//!
//! Ambos comparten el mismo núcleo:
//! - Selección con el mouse: arrastre, Shift+clic, doble clic (palabra) y triple clic
//!   (línea).
//! - Teclado: movimiento por carácter, palabra (Ctrl/Alt), línea e inicio/fin del texto,
//!   y borrado por palabra.
//! - Portapapeles (Ctrl/Cmd+C, X, V) y deshacer/rehacer (Ctrl/Cmd+Z, Ctrl+Shift+Z o
//!   Ctrl+Y), agrupando lo escrito de corrido.

use std::ops::Range;
use std::rc::Rc;

use rustui_reactive::{Binding, effect};
use rustui_render::kurbo::{Affine, Point, Rect, RoundedRect, Size, Stroke, Vec2};
use rustui_render::parley::{Affinity, Cursor, Selection};
use rustui_render::peniko::Fill;
use rustui_render::{TextLayout, TextSystem, draw_text};

use crate::env::CurrentFont;
use crate::style::Font;
use crate::view::View;
use crate::widget::{
    BuildCx, EventCx, Key, KeyEvent, LayoutCx, NodeId, PaintCx, PointerEvent, PointerKind,
    Proposal, Widget,
};

/// Ancho ideal de los campos cuando no se les propone uno.
const IDEAL_WIDTH: f64 = 180.0;
/// Líneas visibles de un `TextEditor` cuando no se le propone altura.
const IDEAL_LINES: f64 = 5.0;
const PADDING: (f64, f64) = (7.0, 9.0);
/// Pasos de deshacer que se guardan.
const UNDO_LIMIT: usize = 200;

// ---------------------------------------------------------------------------
// Vistas

/// Campo de texto de una línea.
///
/// ```ignore
/// let nombre = state(String::new());
/// TextField::new("Nombre", nombre).on_submit(move || guardar(nombre.get()))
/// ```
pub struct TextField {
    placeholder: String,
    binding: Binding<String>,
    on_submit: Option<Rc<dyn Fn()>>,
}

impl TextField {
    pub fn new(placeholder: impl Into<String>, binding: impl Into<Binding<String>>) -> Self {
        Self {
            placeholder: placeholder.into(),
            binding: binding.into(),
            on_submit: None,
        }
    }

    /// Acción al presionar Enter.
    pub fn on_submit(mut self, f: impl Fn() + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
        self
    }
}

impl View for TextField {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        build_input(cx, self.binding, self.placeholder, self.on_submit, false)
    }
}

/// Editor de texto de varias líneas, con ajuste de línea y desplazamiento propio.
/// Enter inserta un salto de línea. Ocupa la altura que se le proponga (por defecto,
/// unas cinco líneas).
///
/// ```ignore
/// let notas = state(String::new());
/// TextEditor::new(notas).placeholder("Escribe aquí…").frame().height(160.0)
/// ```
pub struct TextEditor {
    placeholder: String,
    binding: Binding<String>,
}

impl TextEditor {
    pub fn new(binding: impl Into<Binding<String>>) -> Self {
        Self {
            placeholder: String::new(),
            binding: binding.into(),
        }
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }
}

impl View for TextEditor {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        build_input(cx, self.binding, self.placeholder, None, true)
    }
}

fn build_input(
    cx: &mut BuildCx,
    binding: Binding<String>,
    placeholder: String,
    on_submit: Option<Rc<dyn Fn()>>,
    multiline: bool,
) -> NodeId {
    let font = cx.env().get::<CurrentFont>().0;
    let widget = TextInputWidget {
        core: EditCore::new(font, multiline),
        placeholder,
        placeholder_layout: None,
        binding: binding.clone(),
        on_submit,
        focused: false,
        scroll: Vec2::ZERO,
        inner: Rect::ZERO,
        dragging: false,
    };
    let node = cx.add(widget, vec![]);
    let updater = cx.updater::<TextInputWidget>(node);
    effect(move || {
        let value = binding.get();
        updater.update(move |w| w.core.set_external(value));
    });
    node
}

// ---------------------------------------------------------------------------
// Núcleo de edición

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditKind {
    None,
    Insert,
    Delete,
    Other,
}

#[derive(Clone)]
struct Snapshot {
    text: String,
    anchor: usize,
    focus: usize,
}

/// Qué hizo una tecla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyOutcome {
    Ignored,
    Moved,
    Edited,
    Submit,
}

/// Texto, selección y layout de un campo editable. La selección vive en un
/// [`Selection`] de parley mientras el layout es válido (recuerda la columna al subir
/// y bajar de línea); los índices de byte la reconstruyen tras cada cambio.
struct EditCore {
    text: String,
    font: Font,
    multiline: bool,
    wrap: Option<f32>,
    layout: Option<TextLayout>,
    sel: Option<Selection>,
    anchor: usize,
    focus: usize,
    line_height: f64,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last: EditKind,
}

fn byte_cursor(l: &TextLayout, i: usize) -> Cursor {
    Cursor::from_byte_index(l, i, Affinity::Downstream)
}

impl EditCore {
    fn new(font: Font, multiline: bool) -> Self {
        Self {
            text: String::new(),
            font,
            multiline,
            wrap: None,
            layout: None,
            sel: None,
            anchor: 0,
            focus: 0,
            line_height: 0.0,
            undo: Vec::new(),
            redo: Vec::new(),
            last: EditKind::None,
        }
    }

    fn range(&self) -> Range<usize> {
        self.anchor.min(self.focus)..self.anchor.max(self.focus)
    }

    fn invalidate(&mut self) {
        self.layout = None;
        self.sel = None;
    }

    fn ensure(&mut self, ts: &mut TextSystem) {
        if self.line_height == 0.0 {
            let mut l = ts.build("Ag", self.font.size, self.font.weight);
            l.break_all_lines(None);
            self.line_height = l.height().ceil() as f64;
        }
        if self.layout.is_none() {
            let mut l = ts.build(&self.text, self.font.size, self.font.weight);
            l.break_all_lines(self.wrap);
            self.sel = Some(Selection::new(
                byte_cursor(&l, self.anchor),
                byte_cursor(&l, self.focus),
            ));
            self.layout = Some(l);
        }
    }

    fn set_selection(&mut self, sel: Selection) {
        self.anchor = sel.anchor().index();
        self.focus = sel.focus().index();
        self.sel = Some(sel);
    }

    fn select_range(&mut self, anchor: usize, focus: usize) {
        self.anchor = anchor.min(self.text.len());
        self.focus = focus.min(self.text.len());
        self.sel = self
            .layout
            .as_ref()
            .map(|l| Selection::new(byte_cursor(l, self.anchor), byte_cursor(l, self.focus)));
    }

    /// Cambio que llega del binding (no del usuario): cursor al final, sin historial.
    fn set_external(&mut self, value: String) {
        if value != self.text {
            self.text = value;
            self.anchor = self.text.len();
            self.focus = self.anchor;
            self.undo.clear();
            self.redo.clear();
            self.last = EditKind::None;
            self.invalidate();
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.text.clone(),
            anchor: self.anchor,
            focus: self.focus,
        }
    }

    fn restore(&mut self, s: Snapshot) {
        self.text = s.text;
        self.anchor = s.anchor;
        self.focus = s.focus;
        self.invalidate();
    }

    /// Reemplaza la selección por `with`, agrupando en el historial lo escrito de corrido.
    fn replace(&mut self, ts: &mut TextSystem, with: &str, kind: EditKind) {
        let starts_group = kind != self.last
            || kind == EditKind::Other
            || !self.range().is_empty()
            || with.chars().any(char::is_whitespace);
        if starts_group {
            self.undo.push(self.snapshot());
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.last = kind;
        let r = self.range();
        self.text.replace_range(r.clone(), with);
        let caret = r.start + with.len();
        self.anchor = caret;
        self.focus = caret;
        self.invalidate();
        self.ensure(ts);
    }

    fn undo(&mut self, ts: &mut TextSystem) -> bool {
        let Some(prev) = self.undo.pop() else {
            return false;
        };
        self.redo.push(self.snapshot());
        self.restore(prev);
        self.last = EditKind::None;
        self.ensure(ts);
        true
    }

    fn redo(&mut self, ts: &mut TextSystem) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo.push(self.snapshot());
        self.restore(next);
        self.last = EditKind::None;
        self.ensure(ts);
        true
    }

    fn selected_text(&self) -> &str {
        &self.text[self.range()]
    }

    fn clean_paste(&self, s: &str) -> String {
        if self.multiline {
            s.replace("\r\n", "\n")
        } else {
            s.replace("\r\n", " ").replace(['\n', '\r'], " ")
        }
    }

    /// Rectángulo del cursor en coordenadas del layout.
    fn caret_rect(&self) -> Rect {
        match (&self.layout, &self.sel) {
            (Some(l), Some(s)) if !self.text.is_empty() => {
                let b = s.focus().geometry(l, 1.5);
                Rect::new(b.x0, b.y0, b.x1, b.y1)
            }
            _ => Rect::new(0.0, 0.0, 1.5, self.line_height),
        }
    }

    fn selection_rects(&self) -> Vec<Rect> {
        match (&self.layout, &self.sel) {
            (Some(l), Some(s)) if !s.is_collapsed() => s
                .geometry(l)
                .into_iter()
                .map(|(b, _)| Rect::new(b.x0, b.y0, b.x1, b.y1))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn content_size(&self) -> Size {
        match &self.layout {
            Some(l) => Size::new(l.width() as f64, (l.height() as f64).max(self.line_height)),
            None => Size::new(0.0, self.line_height),
        }
    }

    /// Clic en `p` (coordenadas del layout) con `clicks` seguidos.
    fn pointer_down(&mut self, p: Point, clicks: u8, shift: bool) {
        let (Some(l), Some(s)) = (&self.layout, &self.sel) else {
            return;
        };
        let (x, y) = (p.x as f32, p.y as f32);
        let sel = match clicks {
            1 if shift => s.shift_click_extension(l, x, y),
            1 => Selection::from_point(l, x, y),
            2 => Selection::word_from_point(l, x, y),
            _ if self.multiline => Selection::hard_line_from_point(l, x, y),
            _ => Selection::new(byte_cursor(l, 0), byte_cursor(l, self.text.len())),
        };
        self.set_selection(sel);
        self.last = EditKind::None;
    }

    fn pointer_drag(&mut self, p: Point) {
        if let (Some(l), Some(s)) = (&self.layout, &self.sel) {
            let sel = s.extend_to_point(l, p.x as f32, p.y as f32);
            self.set_selection(sel);
        }
    }

    fn on_key(
        &mut self,
        ts: &mut TextSystem,
        clipboard: &mut dyn crate::clipboard::Clipboard,
        event: &KeyEvent,
    ) -> KeyOutcome {
        self.ensure(ts);
        let m = event.modifiers;
        let shift = m.shift;
        let cmd = m.command();
        // Moverse por palabras: Ctrl en Linux/Windows, Alt (Option) en macOS.
        let word = if cfg!(target_os = "macos") {
            m.alt
        } else {
            m.ctrl
        };
        let (Some(l), Some(s)) = (self.layout.as_ref(), self.sel) else {
            return KeyOutcome::Ignored;
        };
        let len = self.text.len();
        let to = |s: Selection, i: usize| {
            if shift {
                s.extend(byte_cursor(l, i))
            } else {
                Selection::new(byte_cursor(l, i), byte_cursor(l, i))
            }
        };
        let moved = match &event.key {
            Key::ArrowLeft if !shift && !s.is_collapsed() && !word => {
                Some(to(s, s.text_range().start))
            }
            Key::ArrowRight if !shift && !s.is_collapsed() && !word => {
                Some(to(s, s.text_range().end))
            }
            Key::ArrowLeft if word => Some(s.previous_visual_word(l, shift)),
            Key::ArrowRight if word => Some(s.next_visual_word(l, shift)),
            Key::ArrowLeft => Some(s.previous_visual(l, shift)),
            Key::ArrowRight => Some(s.next_visual(l, shift)),
            Key::ArrowUp if self.multiline => Some(s.previous_line(l, shift)),
            Key::ArrowDown if self.multiline => Some(s.next_line(l, shift)),
            Key::ArrowUp => Some(to(s, 0)),
            Key::ArrowDown => Some(to(s, len)),
            Key::Home if cmd => Some(to(s, 0)),
            Key::End if cmd => Some(to(s, len)),
            Key::Home => Some(s.line_start(l, shift)),
            Key::End => Some(s.line_end(l, shift)),
            Key::Character(c) if cmd && c.eq_ignore_ascii_case("a") => {
                Some(Selection::new(byte_cursor(l, 0), byte_cursor(l, len)))
            }
            _ => None,
        };
        if let Some(sel) = moved {
            self.set_selection(sel);
            self.last = EditKind::None;
            return KeyOutcome::Moved;
        }

        match &event.key {
            Key::Backspace | Key::Delete => {
                if s.is_collapsed() {
                    let back = event.key == Key::Backspace;
                    let ext = match (back, word) {
                        (true, true) => s.previous_visual_word(l, true),
                        (true, false) => s.previous_visual(l, true),
                        (false, true) => s.next_visual_word(l, true),
                        (false, false) => s.next_visual(l, true),
                    };
                    self.set_selection(ext);
                }
                if self.range().is_empty() {
                    return KeyOutcome::Moved;
                }
                self.replace(ts, "", EditKind::Delete);
                KeyOutcome::Edited
            }
            Key::Enter if self.multiline && !cmd => {
                self.replace(ts, "\n", EditKind::Other);
                KeyOutcome::Edited
            }
            Key::Enter => KeyOutcome::Submit,
            Key::Escape | Key::Tab => KeyOutcome::Ignored,
            Key::Character(c) if cmd => match c.to_ascii_lowercase().as_str() {
                "c" | "x" => {
                    if self.range().is_empty() {
                        return KeyOutcome::Ignored;
                    }
                    clipboard.set(self.selected_text().to_string());
                    if c.eq_ignore_ascii_case("x") {
                        self.replace(ts, "", EditKind::Other);
                        KeyOutcome::Edited
                    } else {
                        KeyOutcome::Moved
                    }
                }
                "v" => match clipboard.get() {
                    Some(t) if !t.is_empty() => {
                        let t = self.clean_paste(&t);
                        self.replace(ts, &t, EditKind::Other);
                        KeyOutcome::Edited
                    }
                    _ => KeyOutcome::Moved,
                },
                "z" if shift => {
                    if self.redo(ts) {
                        KeyOutcome::Edited
                    } else {
                        KeyOutcome::Moved
                    }
                }
                "z" => {
                    if self.undo(ts) {
                        KeyOutcome::Edited
                    } else {
                        KeyOutcome::Moved
                    }
                }
                "y" => {
                    if self.redo(ts) {
                        KeyOutcome::Edited
                    } else {
                        KeyOutcome::Moved
                    }
                }
                _ => KeyOutcome::Ignored,
            },
            _ => {
                let Some(text) = &event.text else {
                    return KeyOutcome::Ignored;
                };
                if cmd || text.chars().any(char::is_control) {
                    return KeyOutcome::Ignored;
                }
                self.replace(ts, text, EditKind::Insert);
                KeyOutcome::Edited
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Widget

/// Widget de [`TextField`] y [`TextEditor`].
pub struct TextInputWidget {
    core: EditCore,
    placeholder: String,
    placeholder_layout: Option<TextLayout>,
    binding: Binding<String>,
    on_submit: Option<Rc<dyn Fn()>>,
    focused: bool,
    /// Desplazamiento del contenido para mantener el cursor visible.
    scroll: Vec2,
    inner: Rect,
    dragging: bool,
}

impl TextInputWidget {
    pub fn text(&self) -> &str {
        &self.core.text
    }

    /// Rango seleccionado en bytes (vacío = solo cursor).
    pub fn selection(&self) -> Range<usize> {
        self.core.range()
    }

    /// Selecciona `range` (bytes). Útil en pruebas.
    pub fn select(&mut self, range: Range<usize>) {
        self.core.select_range(range.start, range.end);
    }

    pub fn can_undo(&self) -> bool {
        !self.core.undo.is_empty()
    }

    fn to_layout(&self, p: Point) -> Point {
        Point::new(
            p.x - self.inner.x0 + self.scroll.x,
            p.y - self.inner.y0 + self.scroll.y,
        )
    }

    fn keep_caret_visible(&mut self) {
        let c = self.core.caret_rect();
        let content = self.core.content_size();
        let (w, h) = (self.inner.width().max(1.0), self.inner.height().max(1.0));
        if self.core.multiline {
            if c.y1 - self.scroll.y > h {
                self.scroll.y = c.y1 - h;
            } else if c.y0 < self.scroll.y {
                self.scroll.y = c.y0;
            }
            self.scroll.y = self.scroll.y.clamp(0.0, (content.height - h).max(0.0));
            self.scroll.x = 0.0;
        } else {
            if c.x1 - self.scroll.x > w - 1.0 {
                self.scroll.x = c.x1 - w + 1.0;
            } else if c.x0 < self.scroll.x {
                self.scroll.x = c.x0;
            }
            self.scroll.x = self.scroll.x.clamp(0.0, (content.width - w + 2.0).max(0.0));
            self.scroll.y = 0.0;
        }
    }

    fn edited(&mut self, cx: &mut EventCx) {
        cx.request_layout();
        let (binding, value) = (self.binding.clone(), self.core.text.clone());
        cx.run_after(move || binding.set(value));
    }
}

impl Widget for TextInputWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        self.core.ensure(cx.text);
        let (pv, ph) = PADDING;
        let width = match proposal.width {
            Some(w) if w.is_finite() => w.max(2.0 * ph + 20.0),
            _ => IDEAL_WIDTH,
        };
        let height = if self.core.multiline {
            match proposal.height {
                Some(h) if h.is_finite() => h.max(self.core.line_height + 2.0 * pv),
                _ => IDEAL_LINES * self.core.line_height + 2.0 * pv,
            }
        } else {
            self.core.line_height + 2.0 * pv
        };
        Size::new(width, height)
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        let (pv, ph) = PADDING;
        self.inner = rect.inset((-ph, -pv));
        if self.core.multiline {
            let w = Some(self.inner.width().max(1.0) as f32);
            if self.core.wrap != w {
                self.core.wrap = w;
                self.core.invalidate();
            }
        }
        self.core.ensure(cx.text);
        if self.placeholder_layout.is_none() && !self.placeholder.is_empty() {
            let mut l = cx.text.build(
                &self.placeholder,
                self.core.font.size,
                self.core.font.weight,
            );
            l.break_all_lines(self.core.wrap);
            self.placeholder_layout = Some(l);
        }
        self.keep_caret_visible();
    }

    fn paint(&mut self, cx: &mut PaintCx, rect: Rect) {
        let theme = cx.theme;
        let t = cx.transform;
        let shape = RoundedRect::from_rect(rect, 8.0);
        cx.scene.fill(Fill::NonZero, t, theme.fill, None, &shape);
        let (border, width) = if self.focused {
            (theme.accent, 2.0)
        } else {
            (theme.separator, 1.0)
        };
        cx.scene.stroke(
            &Stroke::new(width),
            t,
            border,
            None,
            &shape.rect().inset(-0.5).to_rounded_rect(8.0),
        );

        cx.scene.push_clip_layer(Fill::NonZero, t, &self.inner);
        let origin =
            t * Affine::translate((self.inner.x0 - self.scroll.x, self.inner.y0 - self.scroll.y));
        if self.focused {
            let color = theme.accent.with_alpha(0.3);
            for r in self.core.selection_rects() {
                cx.scene.fill(Fill::NonZero, origin, color, None, &r);
            }
        }
        if self.core.text.is_empty() {
            if let Some(l) = &self.placeholder_layout {
                draw_text(cx.scene, l, origin, theme.secondary);
            }
        } else if let Some(l) = &self.core.layout {
            draw_text(cx.scene, l, origin, theme.primary);
        }
        if self.focused && self.core.range().is_empty() {
            let c = self.core.caret_rect();
            let x = c.x0.round() + 0.75;
            let caret = Rect::new(x - 0.75, c.y0 + 1.0, x + 0.75, c.y1 - 1.0);
            cx.scene
                .fill(Fill::NonZero, origin, theme.accent, None, &caret);
        }
        cx.scene.pop_layer();
    }

    fn focusable(&self) -> bool {
        true
    }

    fn wants_pointer(&self) -> bool {
        true
    }

    fn accepts_text(&self) -> bool {
        true
    }

    fn cursor(&self) -> crate::widget::CursorShape {
        crate::widget::CursorShape::Text
    }

    fn on_focus_changed(&mut self, cx: &mut EventCx, focused: bool) {
        self.focused = focused;
        if !focused {
            let f = self.core.focus;
            self.core.select_range(f, f);
        }
        cx.request_paint();
    }

    fn on_pointer(&mut self, cx: &mut EventCx, event: &PointerEvent) {
        self.core.ensure(&mut cx.text_system());
        let p = self.to_layout(event.pos);
        match event.kind {
            PointerKind::Down => {
                self.core
                    .pointer_down(p, event.clicks, event.modifiers.shift);
                self.dragging = true;
            }
            PointerKind::Move if self.dragging => self.core.pointer_drag(p),
            PointerKind::Move => return,
            PointerKind::Up => self.dragging = false,
        }
        self.keep_caret_visible();
        cx.request_paint();
    }

    fn on_scroll(&mut self, cx: &mut EventCx, delta: Vec2) -> bool {
        if !self.core.multiline {
            return false;
        }
        let max = (self.core.content_size().height - self.inner.height()).max(0.0);
        let y = (self.scroll.y - delta.y).clamp(0.0, max);
        if y == self.scroll.y {
            return false;
        }
        self.scroll.y = y;
        cx.request_paint();
        true
    }

    fn on_key(&mut self, cx: &mut EventCx, event: &KeyEvent) -> bool {
        let outcome = {
            let mut ts = cx.text_system();
            let mut clipboard = cx.clipboard();
            self.core.on_key(&mut ts, &mut **clipboard, event)
        };
        match outcome {
            KeyOutcome::Ignored => return false,
            KeyOutcome::Moved => {}
            KeyOutcome::Edited => self.edited(cx),
            KeyOutcome::Submit => {
                if let Some(f) = self.on_submit.clone() {
                    cx.run_after(move || f());
                }
            }
        }
        self.keep_caret_visible();
        cx.request_paint();
        true
    }

    fn a11y_role(&self) -> Option<accesskit::Role> {
        Some(if self.core.multiline {
            accesskit::Role::MultilineTextInput
        } else {
            accesskit::Role::TextInput
        })
    }

    fn a11y_props(&self, node: &mut accesskit::Node) {
        node.set_value(self.core.text.as_str());
        if !self.placeholder.is_empty() {
            node.set_placeholder(self.placeholder.as_str());
            if self.core.text.is_empty() {
                node.set_label(self.placeholder.as_str());
            }
        }
        node.add_action(accesskit::Action::SetValue);
    }

    fn on_a11y_action(&mut self, cx: &mut EventCx, request: &accesskit::ActionRequest) -> bool {
        match (&request.action, &request.data) {
            (accesskit::Action::SetValue, Some(accesskit::ActionData::Value(v))) => {
                self.core.select_range(0, self.core.text.len());
                self.core.replace(&mut cx.text_system(), v, EditKind::Other);
                self.edited(cx);
                true
            }
            _ => false,
        }
    }

    fn debug_name(&self) -> &'static str {
        if self.core.multiline {
            "TextEditor"
        } else {
            "TextField"
        }
    }
}
