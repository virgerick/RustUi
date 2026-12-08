//! Árbol retenido de nodos y el trait [`Widget`] que implementa cada nodo.
//!
//! Las vistas ([`crate::View`]) son descripciones efímeras; al construirse producen
//! nodos retenidos en este árbol. El layout sigue el modelo de SwiftUI:
//! el padre **propone** un tamaño, el hijo **elige** el suyo y el padre lo **coloca**.

use std::any::Any;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::marker::PhantomData;
use std::rc::Rc;

use rustui_reactive::Scope;
use rustui_render::kurbo::{Affine, Point, Rect, Size, Vec2};
use rustui_render::{Scene, TextSystem};

use crate::env::Env;
use crate::style::Theme;
use crate::view::View;

/// Identificador de un nodo del árbol. Incluye una generación para que un id viejo
/// nunca apunte a un nodo nuevo que reutilizó la misma posición.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId {
    index: u32,
    generation: u32,
}

/// Tamaño propuesto por el padre. `None` = "dime tu tamaño ideal";
/// `f64::INFINITY` = "toma todo lo que quieras".
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Proposal {
    pub width: Option<f64>,
    pub height: Option<f64>,
}

impl NodeId {
    /// Identificador estable para AccessKit.
    pub(crate) fn to_a11y(self) -> accesskit::NodeId {
        accesskit::NodeId(((self.generation as u64) << 32) | self.index as u64)
    }

    pub(crate) fn from_a11y(id: accesskit::NodeId) -> Self {
        Self {
            index: id.0 as u32,
            generation: (id.0 >> 32) as u32,
        }
    }
}

impl Proposal {
    pub const UNSPECIFIED: Self = Self {
        width: None,
        height: None,
    };
    pub const ZERO: Self = Self {
        width: Some(0.0),
        height: Some(0.0),
    };
    pub const INFINITY: Self = Self {
        width: Some(f64::INFINITY),
        height: Some(f64::INFINITY),
    };

    pub fn new(width: Option<f64>, height: Option<f64>) -> Self {
        Self { width, height }
    }

    /// Reemplaza `None` por un valor por defecto en ambos ejes.
    pub fn replacing_unspecified(self, default: f64) -> Size {
        Size::new(
            self.width.unwrap_or(default),
            self.height.unwrap_or(default),
        )
    }

    pub fn get(&self, axis: Axis) -> Option<f64> {
        match axis {
            Axis::Horizontal => self.width,
            Axis::Vertical => self.height,
        }
    }

    pub fn with(self, axis: Axis, value: Option<f64>) -> Self {
        match axis {
            Axis::Horizontal => Self {
                width: value,
                ..self
            },
            Axis::Vertical => Self {
                height: value,
                ..self
            },
        }
    }
}

impl From<Size> for Proposal {
    fn from(s: Size) -> Self {
        Self {
            width: Some(s.width),
            height: Some(s.height),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
    pub fn of(self, size: Size) -> f64 {
        match self {
            Axis::Horizontal => size.width,
            Axis::Vertical => size.height,
        }
    }
    pub fn cross(self) -> Axis {
        match self {
            Axis::Horizontal => Axis::Vertical,
            Axis::Vertical => Axis::Horizontal,
        }
    }
}

// ---------------------------------------------------------------------------
// Eventos

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerKind {
    Down,
    Move,
    Up,
}

/// Evento de puntero en coordenadas lógicas de ventana.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerEvent {
    pub kind: PointerKind,
    pub pos: Point,
    pub modifiers: Modifiers,
    /// Clics seguidos en el mismo lugar (2 = doble clic). Lo calcula [`crate::Ui`];
    /// al crear el evento basta con 1.
    pub clicks: u8,
}

impl PointerEvent {
    pub fn new(kind: PointerKind, pos: Point) -> Self {
        Self {
            kind,
            pos,
            modifiers: Modifiers::default(),
            clicks: 1,
        }
    }
}

/// Teclas con nombre que el framework entiende; el resto llega como texto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Enter,
    Tab,
    Space,
    Backspace,
    Delete,
    Escape,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    Home,
    End,
    /// Tecla de función F1–F24.
    Function(u8),
    /// Tecla que produce un carácter (p. ej. `"a"`); útil para atajos como Ctrl+A.
    Character(String),
    /// Tecla sin equivalente; si produce texto, viene en [`KeyEvent::text`].
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

impl Modifiers {
    /// Ctrl en Linux/Windows, Cmd en macOS.
    pub fn command(&self) -> bool {
        if cfg!(target_os = "macos") {
            self.meta
        } else {
            self.ctrl
        }
    }
}

/// Forma del cursor del mouse sobre un widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CursorShape {
    #[default]
    Default,
    /// Mano: elementos que se pueden presionar.
    Pointer,
    /// Barra de texto: campos editables.
    Text,
}

/// Pulsación de tecla (o texto confirmado por un IME, con `key = Key::Other`).
#[derive(Clone, Debug, PartialEq)]
pub struct KeyEvent {
    pub key: Key,
    pub text: Option<String>,
    pub modifiers: Modifiers,
}

/// Comportamiento retenido de un nodo: medir, colocar, pintar y reaccionar a eventos.
pub trait Widget: Any {
    /// Devuelve el tamaño que el nodo elige para la propuesta dada.
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size;

    /// Coloca a los hijos dentro de `rect` (coordenadas absolutas de ventana, unidades lógicas).
    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        for i in 0..cx.child_count() {
            cx.place_child(i, rect);
        }
    }

    /// Pinta el nodo. Los hijos se pintan después, encima.
    fn paint(&mut self, _cx: &mut PaintCx, _rect: Rect) {}

    /// Si es `Some`, el nodo recibe clics y esta es la acción a ejecutar.
    /// Si además es enfocable, Enter/Espacio también la ejecutan.
    fn tap_action(&self) -> Option<Rc<dyn Fn()>> {
        None
    }

    /// El nodo puede recibir el foco del teclado.
    fn focusable(&self) -> bool {
        false
    }

    /// El nodo quiere recibir los eventos de puntero crudos (arrastre, posición del cursor).
    /// Al presionar sobre él, captura el puntero hasta soltar.
    fn wants_pointer(&self) -> bool {
        false
    }

    fn on_pointer(&mut self, _cx: &mut EventCx, _event: &PointerEvent) {}

    /// Devuelve `true` si consumió la tecla.
    fn on_key(&mut self, _cx: &mut EventCx, _event: &KeyEvent) -> bool {
        false
    }

    fn on_focus_changed(&mut self, _cx: &mut EventCx, _focused: bool) {}

    /// Un fragmento no tiene layout propio: sus hijos se insertan en el padre
    /// (así un `if` o un `ForEach` dentro de un `VStack` aportan sus vistas al stack).
    fn is_fragment(&self) -> bool {
        false
    }

    /// Acepta entrada de texto (activa el IME de la plataforma mientras tiene el foco).
    fn accepts_text(&self) -> bool {
        false
    }

    /// Forma del cursor cuando el puntero está sobre este nodo.
    fn cursor(&self) -> CursorShape {
        if self.tap_action().is_some() {
            CursorShape::Pointer
        } else {
            CursorShape::Default
        }
    }

    /// El nodo reclama el punto antes que sus hijos (p. ej. el indicador de un scroll,
    /// que se dibuja encima del contenido).
    fn claims_point(&self, _p: Point) -> bool {
        false
    }

    /// Recorta el pintado de los hijos al rectángulo del nodo (contenedores con scroll).
    fn clips_children(&self) -> bool {
        false
    }

    /// Pinta encima de los hijos (p. ej. barras de desplazamiento).
    fn paint_over(&mut self, _cx: &mut PaintCx, _rect: Rect) {}

    /// Rueda del mouse o gesto de desplazamiento (`delta` en unidades lógicas;
    /// positivo = el contenido se mueve hacia abajo/derecha). Devuelve `true` si lo consumió.
    fn on_scroll(&mut self, _cx: &mut EventCx, _delta: Vec2) -> bool {
        false
    }

    /// Pide desplazarse para que `target` (coordenadas absolutas) sea visible dentro de
    /// `rect`, el rectángulo de este nodo. Devuelve `true` si cambió algo.
    fn reveal(&mut self, _target: Rect, _rect: Rect) -> bool {
        false
    }

    /// El nodo (y su subárbol) está oculto: no se pinta, no recibe eventos, no entra en el
    /// orden de foco ni en la accesibilidad (p. ej. pantallas tapadas de una navegación).
    fn hidden(&self) -> bool {
        false
    }

    /// Tema con el que se pinta este nodo y su subárbol (`.color_scheme`).
    fn theme(&self) -> Option<crate::style::Theme> {
        None
    }

    /// Animación implícita que este nodo aplica a su subárbol (`.animation`).
    fn animation(&self) -> Option<crate::animation::Animation> {
        None
    }

    /// Transición de entrada/salida de este nodo (`.transition`).
    fn transition(&self) -> Option<crate::animation::Transition> {
        None
    }

    /// Rol de accesibilidad. `None` = el nodo no se expone a los lectores de pantalla
    /// (sus descendientes expuestos se cuelgan del ancestro expuesto más cercano).
    fn a11y_role(&self) -> Option<accesskit::Role> {
        None
    }

    /// Propiedades de accesibilidad (valor, estado, acciones…) además del rol.
    fn a11y_props(&self, _node: &mut accesskit::Node) {}

    /// Sobrescrituras de accesibilidad que este nodo aplica al siguiente nodo expuesto
    /// (las usan los modificadores `.accessibility_*`).
    fn a11y_override(&self) -> Option<&crate::a11y::A11yOverride> {
        None
    }

    /// Acción pedida por una tecnología de asistencia (además de Click y Focus, que
    /// resuelve `Ui`). Devuelve `true` si la manejó.
    fn on_a11y_action(&mut self, _cx: &mut EventCx, _request: &accesskit::ActionRequest) -> bool {
        false
    }

    /// Nombre para depuración (inspector, volcados del árbol).
    fn debug_name(&self) -> &'static str {
        // `ruta::TipoWidget<args>` → `Tipo`.
        let full = std::any::type_name::<Self>();
        let base = full.split('<').next().unwrap_or(full);
        let name = base.rsplit("::").next().unwrap_or(base);
        match name.strip_suffix("Widget") {
            Some(short) if !short.is_empty() => short,
            _ => name,
        }
    }
}

// ---------------------------------------------------------------------------
// Árbol

pub(crate) struct Node {
    pub(crate) widget: Option<Box<dyn Widget>>,
    pub(crate) children: Vec<NodeId>,
    pub(crate) rect: Rect,
    pub(crate) fragment: bool,
}

struct Slot {
    generation: u32,
    node: Option<Node>,
}

#[derive(Default)]
pub(crate) struct Tree {
    slots: Vec<Slot>,
    free: Vec<u32>,
    /// Si es `Some`, `remove` aparta los nodos aquí en vez de destruirlos (para que
    /// puedan salir con una transición animada).
    pub(crate) retained: Option<Vec<NodeId>>,
}

impl Tree {
    pub(crate) fn insert(&mut self, widget: Box<dyn Widget>, children: Vec<NodeId>) -> NodeId {
        let node = Node {
            fragment: widget.is_fragment(),
            widget: Some(widget),
            children,
            rect: Rect::ZERO,
        };
        if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index as usize];
            slot.generation += 1;
            slot.node = Some(node);
            NodeId {
                index,
                generation: slot.generation,
            }
        } else {
            self.slots.push(Slot {
                generation: 0,
                node: Some(node),
            });
            NodeId {
                index: (self.slots.len() - 1) as u32,
                generation: 0,
            }
        }
    }

    pub(crate) fn contains(&self, id: NodeId) -> bool {
        self.get(id).is_some()
    }

    fn get(&self, id: NodeId) -> Option<&Node> {
        let slot = self.slots.get(id.index as usize)?;
        if slot.generation != id.generation {
            return None;
        }
        slot.node.as_ref()
    }

    fn get_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        let slot = self.slots.get_mut(id.index as usize)?;
        if slot.generation != id.generation {
            return None;
        }
        slot.node.as_mut()
    }

    pub(crate) fn node(&self, id: NodeId) -> &Node {
        self.get(id).expect("nodo eliminado")
    }

    pub(crate) fn node_mut(&mut self, id: NodeId) -> &mut Node {
        self.get_mut(id).expect("nodo eliminado")
    }

    /// Elimina un nodo y todos sus descendientes.
    pub(crate) fn remove(&mut self, id: NodeId) {
        if let Some(retained) = &mut self.retained
            && self
                .slots
                .get(id.index as usize)
                .is_some_and(|s| s.generation == id.generation && s.node.is_some())
        {
            retained.push(id);
            return;
        }
        self.destroy(id);
    }

    fn destroy(&mut self, id: NodeId) {
        if !self.contains(id) {
            return;
        }
        let Some(node) = self.slots[id.index as usize].node.take() else {
            return;
        };
        self.free.push(id.index);
        for c in node.children {
            self.destroy(c);
        }
    }

    /// Saca temporalmente el widget del nodo para poder pasarle `&mut Tree` a la vez.
    pub(crate) fn with_widget<R>(
        &mut self,
        id: NodeId,
        f: impl FnOnce(&mut dyn Widget, &mut Tree) -> R,
    ) -> R {
        let mut w = self
            .node_mut(id)
            .widget
            .take()
            .expect("widget en uso (reentrada)");
        let r = f(w.as_mut(), self);
        self.node_mut(id).widget = Some(w);
        r
    }

    /// Hijos para layout: los fragmentos se reemplazan por sus propios hijos.
    pub(crate) fn layout_children(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        self.collect_layout_children(id, &mut out);
        out
    }

    fn collect_layout_children(&self, id: NodeId, out: &mut Vec<NodeId>) {
        for &c in &self.node(id).children {
            if self.node(c).fragment {
                self.collect_layout_children(c, out);
            } else {
                out.push(c);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Actualizaciones diferidas

pub(crate) type UpdateFn = Box<dyn FnOnce(&mut UpdateCx)>;

/// Actualizaciones pendientes generadas por efectos reactivos; se aplican entre eventos,
/// cuando nadie tiene prestado el árbol.
pub(crate) type UpdateQueue = Rc<RefCell<VecDeque<UpdateFn>>>;

/// Acceso al árbol para aplicar una actualización (cambiar un widget o reconstruir hijos).
pub struct UpdateCx<'a> {
    pub(crate) tree: &'a mut Tree,
    pub(crate) updates: UpdateQueue,
}

impl UpdateCx<'_> {
    /// Modifica el widget de `node` si todavía existe y es del tipo `W`.
    pub fn widget_mut<W: Widget>(&mut self, node: NodeId, f: impl FnOnce(&mut W)) {
        if !self.tree.contains(node) {
            return;
        }
        self.tree.with_widget(node, |w, _| {
            let any: &mut dyn Any = w;
            if let Some(w) = any.downcast_mut::<W>() {
                f(w);
            }
        });
    }

    /// Construye `view` dentro de `scope`, con el environment `env`.
    pub fn build(&mut self, view: impl View, env: Env, scope: Scope) -> NodeId {
        let mut cx = BuildCx {
            tree: self.tree,
            env,
            updates: self.updates.clone(),
        };
        scope.run(|| view.build(&mut cx))
    }

    /// Elimina un nodo y su subárbol.
    pub fn remove(&mut self, node: NodeId) {
        self.tree.remove(node);
    }

    /// Reemplaza la lista de hijos de `node`.
    pub fn set_children(&mut self, node: NodeId, children: Vec<NodeId>) {
        if let Some(n) = self.tree.get_mut(node) {
            n.children = children;
        }
    }

    pub fn contains(&self, node: NodeId) -> bool {
        self.tree.contains(node)
    }
}

/// Handle para modificar el widget de un nodo desde un efecto reactivo.
pub struct Updater<W> {
    node: NodeId,
    queue: UpdateQueue,
    _ty: PhantomData<fn(W)>,
}

impl<W> Clone for Updater<W> {
    fn clone(&self) -> Self {
        Self {
            node: self.node,
            queue: self.queue.clone(),
            _ty: PhantomData,
        }
    }
}

impl<W: Widget> Updater<W> {
    /// Encola una modificación; se aplica antes del próximo layout y fuerza re-layout.
    pub fn update(&self, f: impl FnOnce(&mut W) + 'static) {
        let node = self.node;
        self.queue
            .borrow_mut()
            .push_back(Box::new(move |cx: &mut UpdateCx| {
                cx.widget_mut::<W>(node, f)
            }));
    }
}

/// Handle para encolar actualizaciones arbitrarias del árbol (vistas dinámicas).
#[derive(Clone)]
pub struct TreeUpdater {
    queue: UpdateQueue,
}

impl TreeUpdater {
    pub fn update(&self, f: impl FnOnce(&mut UpdateCx) + 'static) {
        self.queue.borrow_mut().push_back(Box::new(f));
    }
}

// ---------------------------------------------------------------------------
// Contextos

/// Contexto de construcción: crea nodos y da acceso al environment.
pub struct BuildCx<'a> {
    pub(crate) tree: &'a mut Tree,
    pub(crate) env: Env,
    pub(crate) updates: UpdateQueue,
}

impl BuildCx<'_> {
    /// Agrega un nodo con sus hijos ya construidos.
    pub fn add(&mut self, widget: impl Widget, children: Vec<NodeId>) -> NodeId {
        self.tree.insert(Box::new(widget), children)
    }

    pub fn env(&self) -> &Env {
        &self.env
    }

    /// Ejecuta `build` con el environment modificado por `change`; al terminar lo restaura.
    pub fn with_env<R>(
        &mut self,
        change: impl FnOnce(&mut Env),
        build: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let saved = self.env.clone();
        change(&mut self.env);
        let r = build(self);
        self.env = saved;
        r
    }

    pub fn updater<W: Widget>(&self, node: NodeId) -> Updater<W> {
        Updater {
            node,
            queue: self.updates.clone(),
            _ty: PhantomData,
        }
    }

    pub fn tree_updater(&self) -> TreeUpdater {
        TreeUpdater {
            queue: self.updates.clone(),
        }
    }
}

/// Contexto de layout de un nodo.
pub struct LayoutCx<'a> {
    pub(crate) tree: &'a mut Tree,
    pub text: &'a mut TextSystem,
    updates: &'a UpdateQueue,
    node: NodeId,
    children: Vec<NodeId>,
    parent_axis: Option<Axis>,
    child_axis: Option<Axis>,
    visible: Option<Rect>,
    child_visible: Option<Rect>,
}

/// Estado heredado de padre a hijo durante el layout.
#[derive(Clone, Copy)]
pub(crate) struct Inherited {
    pub(crate) axis: Option<Axis>,
    pub(crate) visible: Option<Rect>,
}

impl<'a> LayoutCx<'a> {
    pub(crate) fn new(
        tree: &'a mut Tree,
        text: &'a mut TextSystem,
        updates: &'a UpdateQueue,
        node: NodeId,
        inherited: Inherited,
    ) -> Self {
        let children = tree.layout_children(node);
        Self {
            tree,
            text,
            updates,
            node,
            children,
            parent_axis: inherited.axis,
            child_axis: inherited.axis,
            visible: inherited.visible,
            child_visible: inherited.visible,
        }
    }

    /// Eje del stack que contiene a este nodo (lo usa `Spacer`).
    pub fn parent_axis(&self) -> Option<Axis> {
        self.parent_axis
    }

    /// Define el eje que verán los hijos como `parent_axis` (los stacks lo fijan).
    pub fn set_child_axis(&mut self, axis: Option<Axis>) {
        self.child_axis = axis;
    }

    /// Área visible (coordenadas absolutas) si este nodo está dentro de un scroll.
    pub fn visible_rect(&self) -> Option<Rect> {
        self.visible
    }

    /// Define el área visible para los hijos (los contenedores con scroll la fijan).
    pub fn set_child_visible(&mut self, rect: Option<Rect>) {
        self.child_visible = match (self.visible, rect) {
            (Some(outer), Some(inner)) => Some(outer.intersect(inner)),
            (_, r) => r,
        };
    }

    pub fn child_count(&self) -> usize {
        self.children.len()
    }

    fn with_child<R>(
        &mut self,
        i: usize,
        f: impl FnOnce(&mut dyn Widget, &mut LayoutCx) -> R,
    ) -> R {
        let id = self.children[i];
        let text = &mut *self.text;
        let updates = self.updates;
        let inherited = Inherited {
            axis: self.child_axis,
            visible: self.child_visible,
        };
        self.tree.with_widget(id, |w, tree| {
            let mut cx = LayoutCx::new(tree, text, updates, id, inherited);
            f(w, &mut cx)
        })
    }

    pub fn measure_child(&mut self, i: usize, proposal: Proposal) -> Size {
        self.with_child(i, |w, cx| w.measure(cx, proposal))
    }

    /// El hijo `i` es un widget de tipo `W`.
    pub(crate) fn child_is<W: Widget>(&self, i: usize) -> bool {
        self.tree
            .node(self.children[i])
            .widget
            .as_deref()
            .is_some_and(|w| (w as &dyn Any).is::<W>())
    }

    /// Da acceso al contexto de layout del hijo `i` (para contenedores que distribuyen
    /// a sus nietos, como `Grid` con sus `GridRow`).
    pub(crate) fn with_child_cx<R>(&mut self, i: usize, f: impl FnOnce(&mut LayoutCx) -> R) -> R {
        self.with_child(i, |_, cx| f(cx))
    }

    /// Fija el rectángulo del hijo `i` sin llamar a su `place`.
    pub(crate) fn set_child_rect(&mut self, i: usize, rect: Rect) {
        let id = self.children[i];
        self.tree.node_mut(id).rect = rect;
    }

    pub fn place_child(&mut self, i: usize, rect: Rect) {
        let id = self.children[i];
        self.tree.node_mut(id).rect = rect;
        self.with_child(i, |w, cx| w.place(cx, rect));
    }

    /// Construye una vista durante el layout (contenedores perezosos). El nodo creado
    /// no queda enganchado al árbol hasta que se pase a [`LayoutCx::set_children`].
    pub fn build(&mut self, view: impl View, env: Env, scope: Scope) -> NodeId {
        let mut cx = BuildCx {
            tree: self.tree,
            env,
            updates: self.updates.clone(),
        };
        scope.run(|| view.build(&mut cx))
    }

    /// Elimina un nodo (y su subárbol) que este nodo ya no usa.
    pub fn remove(&mut self, node: NodeId) {
        self.tree.remove(node);
    }

    /// Reemplaza los hijos de este nodo.
    pub fn set_children(&mut self, children: Vec<NodeId>) {
        self.tree.node_mut(self.node).children = children;
        self.children = self.tree.layout_children(self.node);
    }

    /// Pide otro pase de layout al terminar este (p. ej. si cambiaron tamaños estimados).
    pub fn request_another_pass(&mut self) {
        self.updates.borrow_mut().push_back(Box::new(|_| {}));
    }
}

/// Contexto de pintado.
pub struct PaintCx<'a> {
    pub scene: &'a mut Scene,
    pub theme: &'a Theme,
    /// Transformación de unidades lógicas a píxeles físicos.
    pub transform: Affine,
    pub(crate) node: NodeId,
    pub(crate) hovered: Option<NodeId>,
    pub(crate) pressed: Option<NodeId>,
    pub(crate) focused: Option<NodeId>,
}

impl PaintCx<'_> {
    pub fn is_hovered(&self) -> bool {
        self.hovered == Some(self.node)
    }
    pub fn is_pressed(&self) -> bool {
        self.pressed == Some(self.node) && self.is_hovered()
    }
    pub fn is_focused(&self) -> bool {
        self.focused == Some(self.node)
    }
}

/// Contexto para manejar eventos.
pub struct EventCx {
    /// Rectángulo del nodo (coordenadas lógicas de ventana).
    pub rect: Rect,
    pub(crate) actions: Vec<Box<dyn FnOnce()>>,
    pub(crate) needs_layout: bool,
    pub(crate) needs_paint: bool,
    text: Rc<RefCell<TextSystem>>,
    clipboard: Rc<RefCell<Box<dyn crate::clipboard::Clipboard>>>,
}

impl EventCx {
    pub(crate) fn new(
        rect: Rect,
        text: Rc<RefCell<TextSystem>>,
        clipboard: Rc<RefCell<Box<dyn crate::clipboard::Clipboard>>>,
    ) -> Self {
        Self {
            rect,
            actions: Vec::new(),
            needs_layout: false,
            needs_paint: false,
            text,
            clipboard,
        }
    }

    /// Sistema de texto, para conformar texto durante un evento.
    pub fn text_system(&self) -> std::cell::RefMut<'_, TextSystem> {
        self.text.borrow_mut()
    }

    /// Portapapeles del sistema (o el de memoria en pruebas).
    pub fn clipboard(&self) -> std::cell::RefMut<'_, Box<dyn crate::clipboard::Clipboard>> {
        self.clipboard.borrow_mut()
    }

    /// Ejecuta `f` al terminar el evento (fuera de cualquier préstamo del árbol).
    /// Úsalo para escribir en señales y bindings.
    pub fn run_after(&mut self, f: impl FnOnce() + 'static) {
        self.actions.push(Box::new(f));
    }

    /// El contenido del nodo cambió de tamaño.
    pub fn request_layout(&mut self) {
        self.needs_layout = true;
    }

    /// El aspecto del nodo cambió.
    pub fn request_paint(&mut self) {
        self.needs_paint = true;
    }
}

/// Coloca un hijo de tamaño `size` dentro de `rect` según factores de alineación (0..1).
pub fn align_in(rect: Rect, size: Size, h: f64, v: f64) -> Rect {
    let x = rect.x0 + (rect.width() - size.width) * h;
    let y = rect.y0 + (rect.height() - size.height) * v;
    Rect::from_origin_size(Point::new(x, y), size)
}
