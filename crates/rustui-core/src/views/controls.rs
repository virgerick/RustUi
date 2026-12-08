//! Controles editables: [`TextField`], [`Toggle`] y [`Slider`].
//!
//! Todos reciben un [`Binding`] (o una `Signal`, que se convierte sola): leen el valor
//! de forma reactiva y escriben en él cuando el usuario interactúa.

use std::ops::RangeInclusive;
use std::rc::Rc;

use rustui_reactive::{Binding, effect};
use rustui_render::kurbo::{Affine, Circle, Line, Point, Rect, RoundedRect, Size, Stroke};
use rustui_render::parley::{Affinity, Cursor};
use rustui_render::peniko::{Color as PColor, Fill};
use rustui_render::{TextLayout, draw_text};

use crate::env::CurrentFont;
use crate::style::Font;
use crate::view::View;
use crate::views::text::Text;
use crate::widget::{
    BuildCx, EventCx, Key, KeyEvent, LayoutCx, NodeId, PaintCx, PointerEvent, PointerKind,
    Proposal, Widget, align_in,
};

/// Ancho ideal de los controles que se estiran (campos de texto, sliders).
const IDEAL_FLEX_WIDTH: f64 = 180.0;

fn flexible_width(proposal: Option<f64>) -> f64 {
    match proposal {
        Some(w) if w.is_finite() => w.max(40.0),
        _ => IDEAL_FLEX_WIDTH,
    }
}

// ---------------------------------------------------------------------------
// TextField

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
        let font = cx.env().get::<CurrentFont>().0;
        let widget = TextFieldWidget {
            text: String::new(),
            placeholder: self.placeholder,
            binding: self.binding.clone(),
            on_submit: self.on_submit,
            font,
            caret: 0,
            anchor: 0,
            focused: false,
            layout: None,
            placeholder_layout: None,
            line_height: 0.0,
            scroll: 0.0,
            inner: Rect::ZERO,
        };
        let node = cx.add(widget, vec![]);
        let updater = cx.updater::<TextFieldWidget>(node);
        let binding = self.binding;
        effect(move || {
            let value = binding.get();
            updater.update(move |w| w.set_external(value));
        });
        node
    }
}

pub struct TextFieldWidget {
    text: String,
    placeholder: String,
    binding: Binding<String>,
    on_submit: Option<Rc<dyn Fn()>>,
    font: Font,
    /// Posición del cursor (índice de byte).
    caret: usize,
    /// Extremo fijo de la selección; igual a `caret` si no hay selección.
    anchor: usize,
    focused: bool,
    layout: Option<TextLayout>,
    placeholder_layout: Option<TextLayout>,
    line_height: f64,
    /// Desplazamiento horizontal para mantener el cursor visible.
    scroll: f64,
    inner: Rect,
}

const FIELD_PADDING: (f64, f64) = (7.0, 9.0);

fn prev_boundary(s: &str, i: usize) -> usize {
    s[..i].char_indices().next_back().map_or(0, |(j, _)| j)
}

fn next_boundary(s: &str, i: usize) -> usize {
    s[i..].chars().next().map_or(i, |c| i + c.len_utf8())
}

impl TextFieldWidget {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn selection(&self) -> std::ops::Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    fn set_external(&mut self, value: String) {
        if value != self.text {
            self.text = value;
            self.caret = self.text.len();
            self.anchor = self.caret;
            self.layout = None;
        }
    }

    fn ensure_layouts(&mut self, cx: &mut LayoutCx) {
        if self.layout.is_none() {
            let mut l = cx.text.build(&self.text, self.font.size, self.font.weight);
            l.break_all_lines(None);
            self.layout = Some(l);
        }
        if self.placeholder_layout.is_none() {
            // Si no hay placeholder, se mide un texto de referencia para la altura de línea.
            let sample = if self.placeholder.is_empty() {
                "Ag"
            } else {
                &self.placeholder
            };
            let mut l = cx.text.build(sample, self.font.size, self.font.weight);
            l.break_all_lines(None);
            self.line_height = l.height().ceil() as f64;
            self.placeholder_layout = Some(l);
        }
    }

    fn caret_x(&self, index: usize) -> f64 {
        match &self.layout {
            Some(l) if !self.text.is_empty() => {
                Cursor::from_byte_index(l, index, Affinity::Downstream)
                    .geometry(l, 1.0)
                    .x0
            }
            _ => 0.0,
        }
    }

    fn index_at(&self, p: Point) -> usize {
        match &self.layout {
            Some(l) => {
                let x = (p.x - self.inner.x0 + self.scroll) as f32;
                let y = (p.y - self.inner.y0) as f32;
                Cursor::from_point(l, x, y).index()
            }
            None => self.text.len(),
        }
    }

    fn keep_caret_visible(&mut self) {
        let x = self.caret_x(self.caret);
        let w = self.inner.width().max(1.0);
        if x - self.scroll > w - 2.0 {
            self.scroll = x - w + 2.0;
        } else if x < self.scroll {
            self.scroll = x;
        }
        let content = self.layout.as_ref().map_or(0.0, |l| l.width() as f64);
        self.scroll = self.scroll.clamp(0.0, (content - w + 2.0).max(0.0));
    }

    fn replace_selection(&mut self, with: &str) {
        let range = self.selection();
        self.text.replace_range(range.clone(), with);
        self.caret = range.start + with.len();
        self.anchor = self.caret;
    }

    fn edited(&mut self, cx: &mut EventCx) {
        self.layout = None;
        cx.request_layout();
        let (binding, value) = (self.binding.clone(), self.text.clone());
        cx.run_after(move || binding.set(value));
    }

    fn move_caret(&mut self, to: usize, extend: bool) {
        self.caret = to;
        if !extend {
            self.anchor = to;
        }
    }
}

impl Widget for TextFieldWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        self.ensure_layouts(cx);
        let (pv, ph) = FIELD_PADDING;
        Size::new(flexible_width(proposal.width), self.line_height + 2.0 * pv)
            .max(Size::new(2.0 * ph, 0.0))
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        self.ensure_layouts(cx);
        let (pv, ph) = FIELD_PADDING;
        self.inner = rect.inset((-ph, -pv));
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
        let origin = Affine::translate((self.inner.x0 - self.scroll, self.inner.y0));
        let sel = self.selection();
        if self.focused && !sel.is_empty() {
            let (x0, x1) = (self.caret_x(sel.start), self.caret_x(sel.end));
            let r = Rect::new(x0, 0.0, x1, self.line_height);
            let color = theme.accent.with_alpha(0.3);
            cx.scene.fill(Fill::NonZero, t * origin, color, None, &r);
        }
        if self.text.is_empty() {
            if let Some(l) = &self.placeholder_layout
                && !self.placeholder.is_empty()
            {
                draw_text(cx.scene, l, t * origin, theme.secondary);
            }
        } else if let Some(l) = &self.layout {
            draw_text(cx.scene, l, t * origin, theme.primary);
        }
        if self.focused && sel.is_empty() {
            let x = self.caret_x(self.caret).round() + 0.5;
            let line = Line::new((x, 1.0), (x, self.line_height - 1.0));
            cx.scene
                .stroke(&Stroke::new(1.5), t * origin, theme.accent, None, &line);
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
            self.anchor = self.caret;
        }
        cx.request_paint();
    }

    fn on_pointer(&mut self, cx: &mut EventCx, event: &PointerEvent) {
        match event.kind {
            PointerKind::Down => {
                let i = self.index_at(event.pos);
                self.move_caret(i, event.modifiers.shift);
            }
            PointerKind::Move => {
                let i = self.index_at(event.pos);
                self.move_caret(i, true);
            }
            PointerKind::Up => {}
        }
        self.keep_caret_visible();
        cx.request_paint();
    }

    fn on_key(&mut self, cx: &mut EventCx, event: &KeyEvent) -> bool {
        let m = event.modifiers;
        let shift = m.shift;
        let sel = self.selection();
        match &event.key {
            Key::Enter => {
                if let Some(f) = self.on_submit.clone() {
                    cx.run_after(move || f());
                }
            }
            Key::Escape | Key::Tab => return false,
            Key::Backspace => {
                if sel.is_empty() {
                    self.anchor = prev_boundary(&self.text, self.caret);
                }
                if !self.selection().is_empty() {
                    self.replace_selection("");
                    self.edited(cx);
                }
            }
            Key::Delete => {
                if sel.is_empty() {
                    self.anchor = next_boundary(&self.text, self.caret);
                }
                if !self.selection().is_empty() {
                    self.replace_selection("");
                    self.edited(cx);
                }
            }
            Key::ArrowLeft => {
                let to = if !shift && !sel.is_empty() {
                    sel.start
                } else {
                    prev_boundary(&self.text, self.caret)
                };
                self.move_caret(to, shift);
            }
            Key::ArrowRight => {
                let to = if !shift && !sel.is_empty() {
                    sel.end
                } else {
                    next_boundary(&self.text, self.caret)
                };
                self.move_caret(to, shift);
            }
            Key::Home | Key::ArrowUp => self.move_caret(0, shift),
            Key::End | Key::ArrowDown => self.move_caret(self.text.len(), shift),
            Key::Character(c) if m.command() && c.eq_ignore_ascii_case("a") => {
                self.anchor = 0;
                self.caret = self.text.len();
            }
            _ => {
                let Some(text) = &event.text else {
                    return false;
                };
                if m.command() || text.chars().any(char::is_control) {
                    return false;
                }
                self.replace_selection(text);
                self.edited(cx);
            }
        }
        self.keep_caret_visible();
        cx.request_paint();
        true
    }

    fn a11y_role(&self) -> Option<accesskit::Role> {
        Some(accesskit::Role::TextInput)
    }

    fn a11y_props(&self, node: &mut accesskit::Node) {
        node.set_value(self.text.as_str());
        if !self.placeholder.is_empty() {
            node.set_placeholder(self.placeholder.as_str());
            if self.text.is_empty() {
                node.set_label(self.placeholder.as_str());
            }
        }
        node.add_action(accesskit::Action::SetValue);
    }

    fn on_a11y_action(&mut self, cx: &mut EventCx, request: &accesskit::ActionRequest) -> bool {
        match (&request.action, &request.data) {
            (accesskit::Action::SetValue, Some(accesskit::ActionData::Value(v))) => {
                self.text = v.to_string();
                self.caret = self.text.len();
                self.anchor = self.caret;
                self.edited(cx);
                true
            }
            _ => false,
        }
    }
}

// ---------------------------------------------------------------------------
// Toggle

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ToggleStyle {
    /// Interruptor; la fila ocupa el ancho disponible (estilo iOS).
    #[default]
    Switch,
    /// Casilla de verificación seguida de la etiqueta.
    Checkbox,
}

/// Control de encendido/apagado ligado a un `Binding<bool>`.
pub struct Toggle {
    label: Option<Text>,
    binding: Binding<bool>,
    style: ToggleStyle,
}

impl Toggle {
    /// `label` puede ser `""` para no mostrar etiqueta.
    pub fn new(label: impl Into<String>, binding: impl Into<Binding<bool>>) -> Self {
        let label: String = label.into();
        Self {
            label: (!label.is_empty()).then(|| Text::new(label)),
            binding: binding.into(),
            style: ToggleStyle::default(),
        }
    }

    pub fn style(mut self, style: ToggleStyle) -> Self {
        self.style = style;
        self
    }
}

impl View for Toggle {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let children = self.label.map(|l| vec![l.build(cx)]).unwrap_or_default();
        let binding = self.binding.clone();
        let action: Rc<dyn Fn()> = Rc::new(move || binding.set(!binding.get()));
        let node = cx.add(
            ToggleWidget {
                on: false,
                style: self.style,
                action,
                control: Rect::ZERO,
                label_size: Size::ZERO,
            },
            children,
        );
        let updater = cx.updater::<ToggleWidget>(node);
        let binding = self.binding;
        effect(move || {
            let on = binding.get();
            updater.update(move |w| w.on = on);
        });
        node
    }
}

pub struct ToggleWidget {
    on: bool,
    style: ToggleStyle,
    action: Rc<dyn Fn()>,
    control: Rect,
    label_size: Size,
}

const TOGGLE_GAP: f64 = 10.0;

impl ToggleWidget {
    pub fn is_on(&self) -> bool {
        self.on
    }

    fn control_size(&self) -> Size {
        match self.style {
            ToggleStyle::Switch => Size::new(42.0, 24.0),
            ToggleStyle::Checkbox => Size::new(20.0, 20.0),
        }
    }
}

impl Widget for ToggleWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        let control = self.control_size();
        let has_label = cx.child_count() > 0;
        self.label_size = if has_label {
            let avail = proposal
                .width
                .map(|w| (w - control.width - TOGGLE_GAP).max(0.0));
            cx.measure_child(0, Proposal::new(avail, proposal.height))
        } else {
            Size::ZERO
        };
        let gap = if has_label { TOGGLE_GAP } else { 0.0 };
        let hug = self.label_size.width + gap + control.width;
        let width = match (self.style, proposal.width) {
            (ToggleStyle::Switch, Some(w)) if w.is_finite() && has_label => w.max(hug),
            _ => hug,
        };
        Size::new(width, self.label_size.height.max(control.height))
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        let control = self.control_size();
        let has_label = cx.child_count() > 0;
        let cy = rect.center().y;
        match self.style {
            ToggleStyle::Switch => {
                self.control =
                    Rect::from_center_size(Point::new(rect.x1 - control.width / 2.0, cy), control);
                if has_label {
                    let area = Rect::new(rect.x0, rect.y0, self.control.x0 - TOGGLE_GAP, rect.y1);
                    cx.place_child(0, align_in(area, self.label_size, 0.0, 0.5));
                }
            }
            ToggleStyle::Checkbox => {
                self.control =
                    Rect::from_center_size(Point::new(rect.x0 + control.width / 2.0, cy), control);
                if has_label {
                    let area = Rect::new(self.control.x1 + TOGGLE_GAP, rect.y0, rect.x1, rect.y1);
                    cx.place_child(0, align_in(area, self.label_size, 0.0, 0.5));
                }
            }
        }
    }

    fn paint(&mut self, cx: &mut PaintCx, _rect: Rect) {
        let theme = cx.theme;
        let t = cx.transform;
        let r = self.control;
        let pressed = cx.is_pressed();
        match self.style {
            ToggleStyle::Switch => {
                let track = if self.on {
                    theme.accent
                } else {
                    theme.separator
                };
                let track = if pressed {
                    crate::style::mix(track, PColor::BLACK, 0.1)
                } else {
                    track
                };
                let shape = RoundedRect::from_rect(r, r.height() / 2.0);
                cx.scene.fill(Fill::NonZero, t, track, None, &shape);
                let radius = r.height() / 2.0 - 2.5;
                let cx_knob = if self.on {
                    r.x1 - r.height() / 2.0
                } else {
                    r.x0 + r.height() / 2.0
                };
                let knob = Circle::new((cx_knob, r.center().y), radius);
                cx.scene.fill(Fill::NonZero, t, PColor::WHITE, None, &knob);
            }
            ToggleStyle::Checkbox => {
                let shape = RoundedRect::from_rect(r, 5.0);
                if self.on {
                    cx.scene.fill(Fill::NonZero, t, theme.accent, None, &shape);
                    let mut check = rustui_render::kurbo::BezPath::new();
                    check.move_to((r.x0 + r.width() * 0.24, r.y0 + r.height() * 0.52));
                    check.line_to((r.x0 + r.width() * 0.43, r.y0 + r.height() * 0.70));
                    check.line_to((r.x0 + r.width() * 0.76, r.y0 + r.height() * 0.32));
                    let stroke = Stroke::new(2.2)
                        .with_caps(rustui_render::kurbo::Cap::Round)
                        .with_join(rustui_render::kurbo::Join::Round);
                    cx.scene.stroke(&stroke, t, theme.on_accent, None, &check);
                } else {
                    let inner = RoundedRect::from_rect(r.inset(-0.75), 4.5);
                    cx.scene
                        .fill(Fill::NonZero, t, theme.background, None, &inner);
                    cx.scene
                        .stroke(&Stroke::new(1.5), t, theme.secondary, None, &inner);
                }
            }
        }
    }

    fn tap_action(&self) -> Option<Rc<dyn Fn()>> {
        Some(self.action.clone())
    }

    fn focusable(&self) -> bool {
        true
    }

    fn a11y_role(&self) -> Option<accesskit::Role> {
        Some(match self.style {
            ToggleStyle::Switch => accesskit::Role::Switch,
            ToggleStyle::Checkbox => accesskit::Role::CheckBox,
        })
    }

    fn a11y_props(&self, node: &mut accesskit::Node) {
        node.set_toggled(if self.on {
            accesskit::Toggled::True
        } else {
            accesskit::Toggled::False
        });
    }
}

// ---------------------------------------------------------------------------
// Slider

/// Selector de un valor numérico dentro de un rango.
pub struct Slider {
    binding: Binding<f64>,
    range: RangeInclusive<f64>,
    step: Option<f64>,
}

impl Slider {
    pub fn new(binding: impl Into<Binding<f64>>, range: RangeInclusive<f64>) -> Self {
        Self {
            binding: binding.into(),
            range,
            step: None,
        }
    }

    /// Redondea el valor a múltiplos de `step`.
    pub fn step(mut self, step: f64) -> Self {
        self.step = Some(step);
        self
    }
}

impl View for Slider {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let node = cx.add(
            SliderWidget {
                value: *self.range.start(),
                range: self.range,
                step: self.step,
                binding: self.binding.clone(),
                track: Rect::ZERO,
                dragging: false,
            },
            vec![],
        );
        let updater = cx.updater::<SliderWidget>(node);
        let binding = self.binding;
        effect(move || {
            let v = binding.get();
            updater.update(move |w| w.value = w.clamp(v));
        });
        node
    }
}

pub struct SliderWidget {
    value: f64,
    range: RangeInclusive<f64>,
    step: Option<f64>,
    binding: Binding<f64>,
    track: Rect,
    dragging: bool,
}

const KNOB_RADIUS: f64 = 10.0;

impl SliderWidget {
    pub fn value(&self) -> f64 {
        self.value
    }

    fn clamp(&self, v: f64) -> f64 {
        let (lo, hi) = (*self.range.start(), *self.range.end());
        let v = match self.step {
            Some(s) if s > 0.0 => lo + ((v - lo) / s).round() * s,
            _ => v,
        };
        v.clamp(lo, hi)
    }

    fn fraction(&self) -> f64 {
        let (lo, hi) = (*self.range.start(), *self.range.end());
        if hi > lo {
            (self.value - lo) / (hi - lo)
        } else {
            0.0
        }
    }

    fn set(&mut self, cx: &mut EventCx, v: f64) {
        let v = self.clamp(v);
        if v != self.value {
            self.value = v;
            let binding = self.binding.clone();
            cx.run_after(move || binding.set(v));
        }
        cx.request_paint();
    }
}

impl Widget for SliderWidget {
    fn measure(&mut self, _cx: &mut LayoutCx, proposal: Proposal) -> Size {
        Size::new(flexible_width(proposal.width), 2.0 * KNOB_RADIUS + 4.0)
    }

    fn place(&mut self, _cx: &mut LayoutCx, rect: Rect) {
        let y = rect.center().y;
        self.track = Rect::new(
            rect.x0 + KNOB_RADIUS,
            y - 2.0,
            rect.x1 - KNOB_RADIUS,
            y + 2.0,
        );
    }

    fn paint(&mut self, cx: &mut PaintCx, _rect: Rect) {
        let theme = cx.theme;
        let t = cx.transform;
        let track = self.track;
        let x = track.x0 + track.width() * self.fraction();
        cx.scene.fill(
            Fill::NonZero,
            t,
            theme.separator,
            None,
            &RoundedRect::from_rect(track, 2.0),
        );
        let filled = Rect::new(track.x0, track.y0, x, track.y1);
        cx.scene.fill(
            Fill::NonZero,
            t,
            theme.accent,
            None,
            &RoundedRect::from_rect(filled, 2.0),
        );
        let knob = Circle::new((x, track.center().y), KNOB_RADIUS);
        let shadow = Circle::new((x, track.center().y + 1.0), KNOB_RADIUS + 0.5);
        cx.scene.fill(
            Fill::NonZero,
            t,
            PColor::BLACK.with_alpha(0.18),
            None,
            &shadow,
        );
        let knob_color = if self.dragging || cx.is_pressed() {
            crate::style::mix(PColor::WHITE, PColor::BLACK, 0.08)
        } else {
            PColor::WHITE
        };
        cx.scene.fill(Fill::NonZero, t, knob_color, None, &knob);
    }

    fn focusable(&self) -> bool {
        true
    }

    fn wants_pointer(&self) -> bool {
        true
    }

    fn cursor(&self) -> crate::widget::CursorShape {
        crate::widget::CursorShape::Pointer
    }

    fn on_pointer(&mut self, cx: &mut EventCx, event: &PointerEvent) {
        self.dragging = event.kind != PointerKind::Up;
        let track = self.track;
        if track.width() <= 0.0 {
            return;
        }
        let f = ((event.pos.x - track.x0) / track.width()).clamp(0.0, 1.0);
        let (lo, hi) = (*self.range.start(), *self.range.end());
        self.set(cx, lo + f * (hi - lo));
    }

    fn on_key(&mut self, cx: &mut EventCx, event: &KeyEvent) -> bool {
        let (lo, hi) = (*self.range.start(), *self.range.end());
        let step = self.step.unwrap_or((hi - lo) / 20.0);
        let v = match event.key {
            Key::ArrowLeft | Key::ArrowDown => self.value - step,
            Key::ArrowRight | Key::ArrowUp => self.value + step,
            Key::Home => lo,
            Key::End => hi,
            _ => return false,
        };
        self.set(cx, v);
        true
    }

    fn a11y_role(&self) -> Option<accesskit::Role> {
        Some(accesskit::Role::Slider)
    }

    fn a11y_props(&self, node: &mut accesskit::Node) {
        let (lo, hi) = (*self.range.start(), *self.range.end());
        node.set_numeric_value(self.value);
        node.set_min_numeric_value(lo);
        node.set_max_numeric_value(hi);
        node.set_numeric_value_step(self.step.unwrap_or((hi - lo) / 20.0));
        node.add_action(accesskit::Action::Increment);
        node.add_action(accesskit::Action::Decrement);
        node.add_action(accesskit::Action::SetValue);
    }

    fn on_a11y_action(&mut self, cx: &mut EventCx, request: &accesskit::ActionRequest) -> bool {
        let (lo, hi) = (*self.range.start(), *self.range.end());
        let step = self.step.unwrap_or((hi - lo) / 20.0);
        let v = match (&request.action, &request.data) {
            (accesskit::Action::Increment, _) => self.value + step,
            (accesskit::Action::Decrement, _) => self.value - step,
            (accesskit::Action::SetValue, Some(accesskit::ActionData::NumericValue(v))) => *v,
            _ => return false,
        };
        self.set(cx, v);
        true
    }
}
