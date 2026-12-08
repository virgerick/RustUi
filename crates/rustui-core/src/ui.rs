//! [`Ui`]: dueño del árbol de nodos. Recibe eventos, aplica actualizaciones reactivas,
//! hace layout y pinta. Es independiente de la ventana (útil para pruebas headless).

use std::rc::Rc;

use rustui_reactive::batch;
use rustui_render::kurbo::{Affine, Point, Rect, Size};
use rustui_render::{Scene, TextSystem, peniko};

use crate::env::Env;
use crate::style::Theme;
use crate::view::View;
use crate::widget::{BuildCx, LayoutCx, NodeId, PaintCx, Proposal, Tree, UpdateQueue, align_in};

pub struct Ui {
    tree: Tree,
    text: TextSystem,
    root: NodeId,
    updates: UpdateQueue,
    theme: Theme,
    size: Size,
    needs_layout: bool,
    needs_paint: bool,
    pointer: Option<Point>,
    hovered: Option<NodeId>,
    pressed: Option<NodeId>,
}

impl Ui {
    /// Construye el árbol a partir de la vista raíz.
    pub fn new(root: impl View, theme: Theme) -> Self {
        let mut tree = Tree::default();
        let updates = UpdateQueue::default();
        let root = {
            let mut cx = BuildCx {
                tree: &mut tree,
                env: Env::default(),
                updates: updates.clone(),
            };
            root.build(&mut cx)
        };
        Self {
            tree,
            text: TextSystem::default(),
            root,
            updates,
            theme,
            size: Size::new(800.0, 600.0),
            needs_layout: true,
            needs_paint: true,
            pointer: None,
            hovered: None,
            pressed: None,
        }
    }

    /// Tamaño de la ventana en unidades lógicas.
    pub fn set_size(&mut self, size: Size) {
        if self.size != size {
            self.size = size;
            self.needs_layout = true;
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
        self.needs_layout || self.needs_paint || !self.updates.borrow().is_empty()
    }

    /// El puntero está sobre un elemento interactivo (para cambiar el cursor).
    pub fn is_pointer_over_interactive(&self) -> bool {
        self.hovered.is_some()
    }

    /// Aplica las actualizaciones encoladas por los efectos y recalcula el layout si hace falta.
    pub fn update(&mut self) {
        let pending: Vec<_> = std::mem::take(&mut *self.updates.borrow_mut());
        if !pending.is_empty() {
            for (node, apply) in pending {
                self.tree.with_widget(node, |w, _| apply(w));
            }
            // Fase 0: cualquier cambio rehace el layout completo (los textos cachean su shaping).
            self.needs_layout = true;
        }
        if self.needs_layout {
            self.layout();
            self.needs_layout = false;
            self.needs_paint = true;
            if let Some(p) = self.pointer {
                self.hovered = self.hit_test(p);
            }
        }
    }

    fn layout(&mut self) {
        let (root, size) = (self.root, self.size);
        let text = &mut self.text;
        let measured = self.tree.with_widget(root, |w, tree| {
            w.measure(&mut LayoutCx::root(tree, text, root), Proposal::from(size))
        });
        // Como en SwiftUI, la raíz se centra en la ventana.
        let s = Size::new(
            measured.width.min(size.width),
            measured.height.min(size.height),
        );
        let rect = align_in(Rect::from_origin_size(Point::ZERO, size), s, 0.5, 0.5);
        self.tree.node_mut(root).rect = rect;
        self.tree.with_widget(root, |w, tree| {
            w.place(&mut LayoutCx::root(tree, text, root), rect)
        });
    }

    /// Pinta todo el árbol en `scene` (que se limpia antes). `scale` = factor DPI.
    pub fn paint(&mut self, scene: &mut Scene, scale: f64) {
        scene.reset();
        let transform = Affine::scale(scale);
        self.paint_node(self.root, scene, transform);
        self.needs_paint = false;
    }

    fn paint_node(&mut self, id: NodeId, scene: &mut Scene, transform: Affine) {
        let rect = self.tree.node(id).rect;
        let (theme, hovered, pressed) = (&self.theme, self.hovered, self.pressed);
        self.tree.with_widget(id, |w, _| {
            let mut cx = PaintCx {
                scene,
                theme,
                transform,
                node: id,
                hovered,
                pressed,
            };
            w.paint(&mut cx, rect);
        });
        let children = self.tree.node(id).children.clone();
        for c in children {
            self.paint_node(c, scene, transform);
        }
    }

    /// Nodo interactivo más profundo bajo `p`.
    fn hit_test(&self, p: Point) -> Option<NodeId> {
        fn visit(tree: &Tree, id: NodeId, p: Point) -> Option<NodeId> {
            let node = tree.node(id);
            if !node.rect.contains(p) {
                return None;
            }
            for &c in node.children.iter().rev() {
                if let Some(hit) = visit(tree, c, p) {
                    return Some(hit);
                }
            }
            let interactive = node
                .widget
                .as_ref()
                .is_some_and(|w| w.tap_action().is_some());
            interactive.then_some(id)
        }
        visit(&self.tree, self.root, p)
    }

    pub fn pointer_move(&mut self, p: Point) {
        self.pointer = Some(p);
        let hovered = self.hit_test(p);
        if hovered != self.hovered {
            self.hovered = hovered;
            self.needs_paint = true;
        }
    }

    pub fn pointer_leave(&mut self) {
        self.pointer = None;
        if self.hovered.take().is_some() {
            self.needs_paint = true;
        }
    }

    pub fn pointer_down(&mut self) {
        self.pressed = self.hovered;
        if self.pressed.is_some() {
            self.needs_paint = true;
        }
    }

    pub fn pointer_up(&mut self) {
        let Some(pressed) = self.pressed.take() else {
            return;
        };
        self.needs_paint = true;
        if self.hovered == Some(pressed) {
            let action: Option<Rc<dyn Fn()>> = self
                .tree
                .node(pressed)
                .widget
                .as_ref()
                .and_then(|w| w.tap_action());
            if let Some(action) = action {
                // Fuera de cualquier préstamo del árbol: los efectos solo encolan cambios.
                batch(|| action());
            }
        }
    }

    /// Rectángulo (en unidades lógicas) del nodo; útil en pruebas.
    pub fn rect_of(&self, id: NodeId) -> Rect {
        self.tree.node(id).rect
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    /// Acceso tipado al widget de un nodo; útil en pruebas e inspección.
    pub fn widget<W: crate::widget::Widget>(&self, id: NodeId) -> Option<&W> {
        let w: &dyn std::any::Any = self.tree.node(id).widget.as_deref()?;
        w.downcast_ref::<W>()
    }

    /// Hijos de un nodo; útil en pruebas.
    pub fn children_of(&self, id: NodeId) -> Vec<NodeId> {
        self.tree.node(id).children.clone()
    }
}
