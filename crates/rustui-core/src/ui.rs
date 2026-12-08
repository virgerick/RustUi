//! [`Ui`]: dueño del árbol de nodos. Recibe eventos, aplica actualizaciones reactivas,
//! hace layout y pinta. Es independiente de la ventana (útil para pruebas headless).

use std::cell::RefCell;
use std::rc::Rc;

use rustui_reactive::{Scope, batch};
use rustui_render::kurbo::{Affine, Point, Rect, RoundedRect, Size, Stroke, Vec2};
use rustui_render::peniko::{self, Fill};
use rustui_render::{Scene, TextSystem};

use crate::env::Env;
use crate::style::Theme;
use crate::view::View;
use crate::views::presentation::OverlayHost;
use crate::widget::{
    BuildCx, CursorShape, EventCx, Key, KeyEvent, LayoutCx, Modifiers, NodeId, PaintCx,
    PointerEvent, PointerKind, Proposal, Tree, UpdateCx, UpdateQueue, Widget, align_in,
};

/// Raíz interna: superpone y centra el contenido (como la ventana de SwiftUI).
struct RootWidget {
    sizes: Vec<Size>,
}

impl Widget for RootWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        self.sizes = (0..cx.child_count())
            .map(|i| cx.measure_child(i, proposal))
            .collect();
        proposal.replacing_unspecified(0.0)
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        for (i, &s) in self.sizes.iter().enumerate() {
            let s = Size::new(s.width.min(rect.width()), s.height.min(rect.height()));
            cx.place_child(i, align_in(rect, s, 0.5, 0.5));
        }
    }
}

pub struct Ui {
    pub(crate) tree: Tree,
    pub(crate) text: Rc<RefCell<TextSystem>>,
    clipboard: Rc<RefCell<Box<dyn crate::clipboard::Clipboard>>>,
    /// Último clic: (tiempo, posición, cuenta) para detectar dobles y triples clics.
    last_click: Option<(f64, Point, u8)>,
    pub(crate) window_root: NodeId,
    content_root: NodeId,
    scope: Scope,
    pub(crate) updates: UpdateQueue,
    theme: Theme,
    /// Temas impuestos por `.color_scheme` en la rama que se está pintando.
    theme_stack: Vec<Theme>,
    pub(crate) size: Size,
    needs_layout: bool,
    pub(crate) needs_paint: bool,
    pub(crate) pointer: Option<Point>,
    pub(crate) hovered: Option<NodeId>,
    pub(crate) pressed: Option<NodeId>,
    pub(crate) captured: Option<NodeId>,
    pub(crate) focused: Option<NodeId>,
    /// El foco llegó por teclado: se dibuja el anillo de foco.
    pub(crate) focus_visible: bool,
    pub(crate) animator: crate::animation::Animator,
    overlays: OverlayHost,
    pub(crate) inspector: crate::inspector::Inspector,
}

impl Ui {
    /// Construye el árbol a partir de la vista raíz.
    pub fn new(root: impl View, theme: Theme) -> Self {
        let mut tree = Tree::default();
        let updates = UpdateQueue::default();
        let scope = Scope::new_in(None);
        // La raíz existe antes que el contenido para que `sheet`/`alert` puedan colgar
        // sus capas de ella.
        let window_root = tree.insert(Box::new(RootWidget { sizes: Vec::new() }), vec![]);
        let overlays = OverlayHost::new(window_root);
        let mut env = Env::default();
        env.set(overlays.clone());
        let content_root = scope.run(|| {
            let mut cx = BuildCx {
                tree: &mut tree,
                env,
                updates: updates.clone(),
            };
            root.build(&mut cx)
        });
        tree.node_mut(window_root).children = vec![content_root];
        Self {
            tree,
            text: Default::default(),
            clipboard: Rc::new(RefCell::new(Box::new(
                crate::clipboard::MemoryClipboard::default(),
            ))),
            last_click: None,
            window_root,
            content_root,
            scope,
            updates,
            theme,
            size: Size::new(800.0, 600.0),
            needs_layout: true,
            needs_paint: true,
            pointer: None,
            hovered: None,
            pressed: None,
            captured: None,
            focused: None,
            focus_visible: false,
            animator: Default::default(),
            theme_stack: Vec::new(),
            overlays,
            inspector: Default::default(),
        }
    }

    /// Tamaño de la ventana en unidades lógicas.
    pub fn set_size(&mut self, size: Size) {
        if self.size != size {
            self.size = size;
            self.needs_layout = true;
            self.animator.suppress = true;
        }
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
        self.needs_paint = true;
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Color de fondo de la ventana.
    pub fn background(&self) -> peniko::Color {
        self.theme.background
    }

    /// Hay cambios pendientes que requieren un nuevo cuadro.
    pub fn needs_redraw(&self) -> bool {
        self.needs_layout
            || self.needs_paint
            || !self.updates.borrow().is_empty()
            || self.animator.is_active()
    }

    /// Forma del cursor según el elemento bajo el puntero.
    pub fn cursor(&self) -> CursorShape {
        match self.hovered {
            Some(h) if self.tree.contains(h) => self
                .tree
                .node(h)
                .widget
                .as_deref()
                .map_or(CursorShape::Default, |w| w.cursor()),
            _ => CursorShape::Default,
        }
    }

    /// El nodo con foco acepta texto: la plataforma debe activar el IME.
    pub fn wants_text_input(&self) -> bool {
        self.focused
            .is_some_and(|f| self.widget_flag(f, |w| w.accepts_text()))
    }

    /// Aplica las actualizaciones encoladas por los efectos y recalcula el layout si hace falta.
    pub fn update(&mut self) {
        // Un layout puede encolar más trabajo (contenedores perezosos que construyen filas);
        // se repite unas pocas veces hasta estabilizarse.
        self.begin_animation_pass();
        for _ in 0..4 {
            self.update_pass();
            if self.updates.borrow().is_empty() {
                break;
            }
        }
        self.end_animation_pass();
    }

    fn update_pass(&mut self) {
        let mut applied = false;
        self.retain_removals();
        loop {
            let next = self.updates.borrow_mut().pop_front();
            let Some(apply) = next else { break };
            let mut cx = UpdateCx {
                tree: &mut self.tree,
                updates: self.updates.clone(),
            };
            apply(&mut cx);
            applied = true;
        }
        self.settle_removals();
        if applied {
            // Pueden haber desaparecido nodos referenciados por el estado de interacción.
            let tree = &self.tree;
            for slot in [
                &mut self.hovered,
                &mut self.pressed,
                &mut self.captured,
                &mut self.focused,
            ] {
                if slot.is_some_and(|id| !tree.contains(id)) {
                    *slot = None;
                }
            }
            // Fase 1: cualquier cambio rehace el layout completo (el texto cachea su shaping).
            self.needs_layout = true;
        }
        if self.needs_layout {
            self.layout();
            if std::env::var_os("RUSTUI_DEBUG_LAYOUT").is_some() {
                eprintln!("{}", self.debug_tree());
            }
            self.needs_layout = false;
            self.needs_paint = true;
            // Un control que quedó oculto (p. ej. pantalla tapada) pierde el foco.
            if let Some(f) = self.focused
                && self
                    .path_to(f)
                    .iter()
                    .any(|&n| self.widget_flag(n, |w| w.hidden()))
            {
                self.focused = None;
            }
            if let Some(p) = self.pointer
                && self.captured.is_none()
            {
                self.hovered = self.hit_test(p);
            }
        }
    }

    fn layout(&mut self) {
        let (root, size) = (self.window_root, self.size);
        let mut text = self.text.borrow_mut();
        let text = &mut *text;
        let rect = Rect::from_origin_size(Point::ZERO, size);
        let updates = &self.updates;
        let inherited = crate::widget::Inherited {
            axis: None,
            visible: None,
        };
        self.tree.with_widget(root, |w, tree| {
            let mut cx = LayoutCx::new(tree, text, updates, root, inherited);
            w.measure(&mut cx, Proposal::from(size));
            w.place(&mut cx, rect);
        });
        self.tree.node_mut(root).rect = rect;
    }

    /// Actualiza, pinta y renderiza la ventana completa a una imagen (sin ventana real).
    /// El tamaño en píxeles es el lógico por `scale`.
    pub fn render_image(
        &mut self,
        renderer: &mut rustui_render::OffscreenRenderer,
        scale: f64,
    ) -> Result<rustui_render::Bitmap, rustui_render::Error> {
        self.update();
        let mut scene = Scene::new();
        self.paint(&mut scene, scale);
        let (w, h) = (
            (self.size.width * scale).round() as u32,
            (self.size.height * scale).round() as u32,
        );
        renderer.render(&scene, w, h, self.background())
    }

    /// Pinta todo el árbol en `scene` (que se limpia antes). `scale` = factor DPI.
    pub fn paint(&mut self, scene: &mut Scene, scale: f64) {
        scene.reset();
        let transform = Affine::scale(scale);
        let clip = Rect::from_origin_size(Point::ZERO, self.size);
        self.paint_node(self.window_root, scene, transform, clip);
        self.paint_inspector(scene, scale);
        self.needs_paint = false;
    }

    fn paint_node(&mut self, id: NodeId, scene: &mut Scene, transform: Affine, clip: Rect) {
        let node = self.tree.node(id);
        if node.widget.as_deref().is_some_and(|w| w.hidden()) {
            return;
        }
        let state = self.paint_state(id, node.rect);
        let rect = state.rect;
        // Culling: lo que queda fuera del área visible (p. ej. filas fuera de un scroll)
        // no se pinta. Los fragmentos no tienen rectángulo propio.
        if !node.fragment && rect.intersect(clip).is_zero_area() && rect != Rect::ZERO {
            return;
        }
        // Vista que entra o sale: capa con opacidad y transformación propia.
        let layer_transform = state.layer.map(|(alpha, extra)| {
            scene.push_layer(Fill::NonZero, peniko::Mix::Normal, alpha, transform, &clip);
            transform * extra
        });
        let transform = layer_transform.unwrap_or(transform);
        // `.color_scheme(...)`: esta rama se pinta con otro tema.
        let own_theme = self.tree.node(id).widget.as_deref().and_then(|w| w.theme());
        let pushed = own_theme.is_some();
        if let Some(t) = own_theme {
            self.theme_stack.push(t);
        }
        let (theme, hovered, pressed, focused) = (
            self.theme_stack.last().unwrap_or(&self.theme),
            self.hovered,
            self.pressed,
            self.focused,
        );
        let make_cx = |scene| PaintCx {
            scene,
            theme,
            transform,
            node: id,
            hovered,
            pressed,
            focused,
        };
        let (accepts_text, clips) = self.tree.with_widget(id, |w, _| {
            w.paint(&mut make_cx(&mut *scene), rect);
            (w.accepts_text(), w.clips_children())
        });
        let child_clip = if clips {
            scene.push_clip_layer(Fill::NonZero, transform, &rect);
            clip.intersect(rect)
        } else {
            clip
        };
        let mut children = self.tree.node(id).children.clone();
        if self.animator.is_active() {
            children.extend(self.ghosts_of(id));
        }
        for c in children {
            self.paint_node(c, scene, transform, child_clip);
        }
        if clips {
            scene.pop_layer();
        }
        let (theme, hovered, pressed, focused) = (
            self.theme_stack.last().unwrap_or(&self.theme),
            self.hovered,
            self.pressed,
            self.focused,
        );
        self.tree.with_widget(id, |w, _| {
            let mut cx = PaintCx {
                scene,
                theme,
                transform,
                node: id,
                hovered,
                pressed,
                focused,
            };
            w.paint_over(&mut cx, rect);
        });
        if self.focus_visible && self.focused == Some(id) && !accepts_text {
            let ring = RoundedRect::from_rect(rect.inflate(3.0, 3.0), 10.0);
            let accent = self.theme_stack.last().unwrap_or(&self.theme).accent;
            let color = accent.with_alpha(0.6);
            scene.stroke(&Stroke::new(2.5), transform, color, None, &ring);
        }
        if pushed {
            self.theme_stack.pop();
        }
        if layer_transform.is_some() {
            scene.pop_layer();
        }
    }

    /// Cadena de nodos desde la raíz hasta `target` (inclusive).
    pub(crate) fn path_to(&self, target: NodeId) -> Vec<NodeId> {
        fn visit(ui: &Ui, id: NodeId, target: NodeId, path: &mut Vec<NodeId>) -> bool {
            path.push(id);
            if id == target {
                return true;
            }
            for &c in &ui.tree.node(id).children {
                if visit(ui, c, target, path) {
                    return true;
                }
            }
            path.pop();
            false
        }
        let mut path = Vec::new();
        visit(self, self.window_root, target, &mut path);
        path
    }

    /// Cadena de nodos bajo el punto `p`, de la raíz al más profundo.
    fn path_at(&self, p: Point) -> Vec<NodeId> {
        let mut path = Vec::new();
        let mut current = self.window_root;
        'outer: loop {
            path.push(current);
            for c in self.tree.layout_children(current).into_iter().rev() {
                if self.tree.node(c).rect.contains(p) {
                    current = c;
                    continue 'outer;
                }
            }
            return path;
        }
    }

    /// Desplaza los contenedores con scroll para que el nodo sea visible.
    pub fn reveal(&mut self, id: NodeId) {
        let target = self.tree.node(id).rect;
        let mut changed = false;
        for ancestor in self.path_to(id).into_iter().rev().skip(1) {
            let rect = self.tree.node(ancestor).rect;
            changed |= self
                .tree
                .with_widget(ancestor, |w, _| w.reveal(target, rect));
        }
        if changed {
            self.needs_layout = true;
        }
    }

    /// Rueda del mouse / gesto de desplazamiento en `pos` (unidades lógicas).
    /// Se ofrece al contenedor más profundo bajo el puntero y sube si no lo consume.
    pub fn scroll(&mut self, pos: Point, delta: Vec2) {
        self.animator.suppress = true;
        for id in self.path_at(pos).into_iter().rev() {
            if self.dispatch(id, |w, cx| w.on_scroll(cx, delta)) {
                break;
            }
        }
    }

    fn widget_flag(&self, id: NodeId, f: impl Fn(&dyn Widget) -> bool) -> bool {
        self.tree.node(id).widget.as_deref().is_some_and(f)
    }

    fn is_interactive(&self, id: NodeId) -> bool {
        self.widget_flag(id, |w| {
            w.tap_action().is_some() || w.wants_pointer() || w.focusable()
        })
    }

    /// Nodo interactivo más profundo bajo `p`.
    fn hit_test(&self, p: Point) -> Option<NodeId> {
        fn visit(ui: &Ui, id: NodeId, p: Point) -> Option<NodeId> {
            let node = ui.tree.node(id);
            if !node.fragment && !node.rect.contains(p) || ui.widget_flag(id, |w| w.hidden()) {
                return None;
            }
            if ui.widget_flag(id, |w| w.claims_point(p)) {
                return Some(id);
            }
            for &c in node.children.iter().rev() {
                if let Some(hit) = visit(ui, c, p) {
                    return Some(hit);
                }
            }
            (!node.fragment && ui.is_interactive(id)).then_some(id)
        }
        visit(self, self.window_root, p)
    }

    /// Ejecuta un handler de evento sobre el widget `id` y procesa sus efectos.
    pub(crate) fn dispatch<R>(
        &mut self,
        id: NodeId,
        f: impl FnOnce(&mut dyn Widget, &mut EventCx) -> R,
    ) -> R {
        let rect = self.tree.node(id).rect;
        let mut cx = EventCx::new(rect, self.text.clone(), self.clipboard.clone());
        let r = self.tree.with_widget(id, |w, _| f(w, &mut cx));
        self.finish_event(cx);
        r
    }

    fn finish_event(&mut self, cx: EventCx) {
        self.needs_layout |= cx.needs_layout;
        self.needs_paint |= cx.needs_paint;
        if !cx.actions.is_empty() {
            // Fuera de cualquier préstamo del árbol: los efectos solo encolan cambios.
            batch(|| {
                for a in cx.actions {
                    a();
                }
            });
        }
    }

    pub(crate) fn run_tap(&mut self, id: NodeId) {
        let action: Option<Rc<dyn Fn()>> = self
            .tree
            .node(id)
            .widget
            .as_ref()
            .and_then(|w| w.tap_action());
        if let Some(action) = action {
            batch(|| action());
        }
    }

    /// Cambia el nodo con foco.
    pub fn set_focus(&mut self, target: Option<NodeId>) {
        if self.focused == target {
            return;
        }
        if let Some(old) = self.focused.take()
            && self.tree.contains(old)
        {
            self.dispatch(old, |w, cx| w.on_focus_changed(cx, false));
        }
        self.focused = target;
        if let Some(new) = target {
            self.dispatch(new, |w, cx| w.on_focus_changed(cx, true));
        }
        self.needs_paint = true;
    }

    pub fn focused(&self) -> Option<NodeId> {
        self.focused
    }

    fn focus_order(&self) -> Vec<NodeId> {
        fn visit(ui: &Ui, id: NodeId, out: &mut Vec<NodeId>) {
            if ui.widget_flag(id, |w| w.hidden()) {
                return;
            }
            if ui.widget_flag(id, |w| w.focusable()) {
                out.push(id);
            }
            for &c in &ui.tree.node(id).children {
                visit(ui, c, out);
            }
        }
        let mut out = Vec::new();
        // Con un modal abierto, el foco queda atrapado en él.
        let start = self.overlays.top().map_or(self.window_root, |l| l.node);
        visit(self, start, &mut out);
        out
    }

    fn move_focus(&mut self, backwards: bool) {
        let order = self.focus_order();
        if order.is_empty() {
            return;
        }
        let pos = self
            .focused
            .and_then(|f| order.iter().position(|&n| n == f));
        let next = match (pos, backwards) {
            (None, false) => 0,
            (None, true) => order.len() - 1,
            (Some(i), false) => (i + 1) % order.len(),
            (Some(i), true) => (i + order.len() - 1) % order.len(),
        };
        self.focus_visible = true;
        self.set_focus(Some(order[next]));
        self.reveal(order[next]);
    }

    /// Evento de puntero (posición en unidades lógicas).
    pub fn pointer(&mut self, mut event: PointerEvent) {
        self.pointer = Some(event.pos);
        event.clicks = match (event.kind, self.last_click) {
            (PointerKind::Down, last) => {
                let now = self.animator_now();
                let count = match last {
                    Some((t, p, n)) if now - t < 0.5 && (p - event.pos).hypot() < 4.0 => {
                        n.saturating_add(1)
                    }
                    _ => 1,
                };
                self.last_click = Some((now, event.pos, count));
                count
            }
            (_, Some((_, _, n))) => n,
            (_, None) => 1,
        };
        if self.inspector.enabled {
            self.needs_paint = true;
        }
        match event.kind {
            PointerKind::Move => {
                if let Some(c) = self.captured {
                    self.dispatch(c, |w, cx| w.on_pointer(cx, &event));
                }
                let hovered = self.hit_test(event.pos);
                if hovered != self.hovered {
                    self.hovered = hovered;
                    self.needs_paint = true;
                }
            }
            PointerKind::Down => {
                self.hovered = self.hit_test(event.pos);
                self.focus_visible = false;
                let target = self.hovered;
                let focus = target.filter(|&t| self.widget_flag(t, |w| w.focusable()));
                self.set_focus(focus);
                if let Some(t) = target {
                    if self.widget_flag(t, |w| w.wants_pointer()) {
                        self.captured = Some(t);
                        self.dispatch(t, |w, cx| w.on_pointer(cx, &event));
                    }
                    self.pressed = Some(t);
                }
                self.needs_paint = true;
            }
            PointerKind::Up => {
                if let Some(c) = self.captured.take() {
                    self.dispatch(c, |w, cx| w.on_pointer(cx, &event));
                }
                self.hovered = self.hit_test(event.pos);
                if let Some(pressed) = self.pressed.take() {
                    self.needs_paint = true;
                    if self.hovered == Some(pressed) {
                        self.run_tap(pressed);
                    }
                }
            }
        }
    }

    pub fn pointer_leave(&mut self) {
        self.pointer = None;
        if self.hovered.take().is_some() {
            self.needs_paint = true;
        }
    }

    fn animator_now(&self) -> f64 {
        self.animator.now()
    }

    /// Pone texto en el portapapeles (útil en pruebas).
    pub fn set_clipboard_text(&mut self, text: &str) {
        self.clipboard.borrow_mut().set(text.to_owned());
    }

    /// Instala el portapapeles (la plataforma pone el del sistema).
    pub fn set_clipboard(&mut self, clipboard: impl crate::clipboard::Clipboard + 'static) {
        *self.clipboard.borrow_mut() = Box::new(clipboard);
    }

    /// Pulsación de tecla (o texto confirmado por el IME).
    pub fn key(&mut self, event: KeyEvent) {
        if self.inspector_key(&event) {
            return;
        }
        if event.key == Key::Tab {
            self.move_focus(event.modifiers.shift);
            return;
        }
        // La tecla va al nodo con foco y sube por sus ancestros hasta que alguien la
        // maneja. Sin foco, va a la capa modal de arriba (si hay).
        let target = self.focused.or(self.overlays.top().map(|l| l.node));
        if let Some(target) = target {
            for id in self.path_to(target).into_iter().rev() {
                if self.dispatch(id, |w, cx| w.on_key(cx, &event)) {
                    return;
                }
            }
        }
        match event.key {
            Key::Enter | Key::Space => {
                if let Some(f) = self.focused {
                    self.run_tap(f);
                }
            }
            Key::Escape => match self.overlays.top() {
                Some(layer) => batch(|| (layer.dismiss)()),
                None => self.set_focus(None),
            },
            _ => {}
        }
    }

    /// Simula un clic completo en `p`; útil en pruebas.
    pub fn click(&mut self, p: Point) {
        for kind in [PointerKind::Move, PointerKind::Down, PointerKind::Up] {
            self.pointer(PointerEvent {
                kind,
                pos: p,
                modifiers: Modifiers::default(),
                clicks: 1,
            });
        }
        self.update();
    }

    /// Escribe texto en el nodo con foco; útil en pruebas.
    pub fn type_text(&mut self, text: &str) {
        self.key(KeyEvent {
            key: Key::Other,
            text: Some(text.to_owned()),
            modifiers: Modifiers::default(),
        });
        self.update();
    }

    /// Presiona una tecla sin modificadores; útil en pruebas.
    pub fn press(&mut self, key: Key) {
        self.key(KeyEvent {
            key,
            text: None,
            modifiers: Modifiers::default(),
        });
        self.update();
    }

    /// Presiona una tecla con modificadores (p. ej. Ctrl+C); útil en pruebas.
    pub fn press_with(&mut self, key: Key, modifiers: Modifiers) {
        self.key(KeyEvent {
            key,
            text: None,
            modifiers,
        });
        self.update();
    }

    /// Rectángulo (en unidades lógicas) del nodo; útil en pruebas.
    pub fn rect_of(&self, id: NodeId) -> Rect {
        self.tree.node(id).rect
    }

    /// Nodo raíz del contenido (la vista pasada a [`Ui::new`]).
    pub fn root(&self) -> NodeId {
        self.content_root
    }

    pub fn contains(&self, id: NodeId) -> bool {
        self.tree.contains(id)
    }

    /// Acceso tipado al widget de un nodo; útil en pruebas e inspección.
    pub fn widget<W: Widget>(&self, id: NodeId) -> Option<&W> {
        let w: &dyn std::any::Any = self.tree.node(id).widget.as_deref()?;
        w.downcast_ref::<W>()
    }

    /// Modifica el widget de un nodo (si es de tipo `W`) y repinta; útil en pruebas.
    pub fn widget_mut<W: Widget>(&mut self, id: NodeId, f: impl FnOnce(&mut W)) {
        let w: Option<&mut dyn std::any::Any> = self
            .tree
            .node_mut(id)
            .widget
            .as_deref_mut()
            .map(|w| w as &mut dyn std::any::Any);
        if let Some(w) = w.and_then(|w| w.downcast_mut::<W>()) {
            f(w);
            self.needs_paint = true;
        }
    }

    /// Hijos de un nodo; útil en pruebas.
    pub fn children_of(&self, id: NodeId) -> Vec<NodeId> {
        self.tree.node(id).children.clone()
    }

    /// Hijos efectivos para layout (con los fragmentos expandidos).
    pub fn layout_children_of(&self, id: NodeId) -> Vec<NodeId> {
        self.tree.layout_children(id)
    }

    /// Volcado legible del árbol con el rectángulo de cada nodo.
    pub fn debug_tree(&self) -> String {
        fn visit(ui: &Ui, id: NodeId, depth: usize, out: &mut String) {
            use std::fmt::Write;
            let node = ui.tree.node(id);
            let name = node.widget.as_ref().map_or("?", |w| w.debug_name());
            let r = node.rect;
            let _ = writeln!(
                out,
                "{:indent$}{name} [{:.1}, {:.1}, {:.1}×{:.1}]",
                "",
                r.x0,
                r.y0,
                r.width(),
                r.height(),
                indent = depth * 2
            );
            for &c in &node.children {
                visit(ui, c, depth + 1, out);
            }
        }
        let mut out = String::new();
        visit(self, self.window_root, 0, &mut out);
        out
    }

    /// Busca, en orden de árbol, los nodos cuyo widget es de tipo `W`.
    pub fn find_all<W: Widget>(&self) -> Vec<NodeId> {
        fn visit<W: Widget>(ui: &Ui, id: NodeId, out: &mut Vec<NodeId>) {
            if ui.widget::<W>(id).is_some() {
                out.push(id);
            }
            for &c in &ui.tree.node(id).children {
                visit::<W>(ui, c, out);
            }
        }
        let mut out = Vec::new();
        visit::<W>(self, self.window_root, &mut out);
        out
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        self.scope.dispose();
    }
}
