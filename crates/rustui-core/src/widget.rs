//! Árbol retenido de nodos y el trait [`Widget`] que implementa cada nodo.
//!
//! Las vistas ([`crate::View`]) son descripciones efímeras; al construirse producen
//! nodos retenidos en este árbol. El layout sigue el modelo de SwiftUI:
//! el padre **propone** un tamaño, el hijo **elige** el suyo y el padre lo **coloca**.

use std::any::Any;
use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use rustui_render::kurbo::{Affine, Point, Rect, Size};
use rustui_render::{Scene, TextSystem};

use crate::env::Env;
use crate::style::Theme;

/// Identificador de un nodo del árbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId(pub(crate) usize);

/// Tamaño propuesto por el padre. `None` = "dime tu tamaño ideal";
/// `f64::INFINITY` = "toma todo lo que quieras".
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Proposal {
    pub width: Option<f64>,
    pub height: Option<f64>,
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
    fn tap_action(&self) -> Option<Rc<dyn Fn()>> {
        None
    }
}

pub(crate) struct Node {
    pub(crate) widget: Option<Box<dyn Widget>>,
    pub(crate) children: Vec<NodeId>,
    pub(crate) rect: Rect,
}

#[derive(Default)]
pub(crate) struct Tree {
    nodes: Vec<Option<Node>>,
}

impl Tree {
    pub(crate) fn insert(&mut self, widget: Box<dyn Widget>, children: Vec<NodeId>) -> NodeId {
        self.nodes.push(Some(Node {
            widget: Some(widget),
            children,
            rect: Rect::ZERO,
        }));
        NodeId(self.nodes.len() - 1)
    }

    pub(crate) fn node(&self, id: NodeId) -> &Node {
        self.nodes[id.0].as_ref().expect("nodo eliminado")
    }

    pub(crate) fn node_mut(&mut self, id: NodeId) -> &mut Node {
        self.nodes[id.0].as_mut().expect("nodo eliminado")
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
}

/// Actualizaciones pendientes generadas por efectos reactivos; se aplican entre eventos.
pub(crate) type UpdateQueue = Rc<RefCell<Vec<(NodeId, Box<dyn FnOnce(&mut dyn Widget)>)>>>;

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
        self.queue.borrow_mut().push((
            self.node,
            Box::new(move |w: &mut dyn Widget| {
                let any: &mut dyn Any = w;
                if let Some(w) = any.downcast_mut::<W>() {
                    f(w);
                }
            }),
        ));
    }
}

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
}

/// Contexto de layout de un nodo.
pub struct LayoutCx<'a> {
    pub(crate) tree: &'a mut Tree,
    pub text: &'a mut TextSystem,
    pub(crate) node: NodeId,
    parent_axis: Option<Axis>,
    child_axis: Option<Axis>,
}

impl<'a> LayoutCx<'a> {
    pub(crate) fn root(tree: &'a mut Tree, text: &'a mut TextSystem, node: NodeId) -> Self {
        Self {
            tree,
            text,
            node,
            parent_axis: None,
            child_axis: None,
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

    pub fn child_count(&self) -> usize {
        self.tree.node(self.node).children.len()
    }

    fn child_id(&self, i: usize) -> NodeId {
        self.tree.node(self.node).children[i]
    }

    fn with_child<R>(
        &mut self,
        i: usize,
        f: impl FnOnce(&mut dyn Widget, &mut LayoutCx) -> R,
    ) -> R {
        let id = self.child_id(i);
        let text = &mut *self.text;
        let axis = self.child_axis;
        self.tree.with_widget(id, |w, tree| {
            let mut cx = LayoutCx {
                tree,
                text,
                node: id,
                parent_axis: axis,
                child_axis: axis,
            };
            f(w, &mut cx)
        })
    }

    pub fn measure_child(&mut self, i: usize, proposal: Proposal) -> Size {
        self.with_child(i, |w, cx| w.measure(cx, proposal))
    }

    pub fn place_child(&mut self, i: usize, rect: Rect) {
        let id = self.child_id(i);
        self.tree.node_mut(id).rect = rect;
        self.with_child(i, |w, cx| w.place(cx, rect));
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
}

impl PaintCx<'_> {
    pub fn is_hovered(&self) -> bool {
        self.hovered == Some(self.node)
    }
    pub fn is_pressed(&self) -> bool {
        self.pressed == Some(self.node) && self.is_hovered()
    }
}

/// Coloca un hijo de tamaño `size` dentro de `rect` según factores de alineación (0..1).
pub fn align_in(rect: Rect, size: Size, h: f64, v: f64) -> Rect {
    let x = rect.x0 + (rect.width() - size.width) * h;
    let y = rect.y0 + (rect.height() - size.height) * v;
    Rect::from_origin_size(Point::new(x, y), size)
}
