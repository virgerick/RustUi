//! Inspector de depuración (F12 o Ctrl+Shift+I): contornos de layout de todos los nodos
//! y detalle del nodo bajo el puntero (ruta, tamaño y posición).

use rustui_render::kurbo::{Affine, Point, Rect, RoundedRect, Stroke};
use rustui_render::peniko::{Color, Fill};
use rustui_render::{Scene, draw_text};

use crate::ui::Ui;
use crate::widget::{Key, KeyEvent, NodeId};

#[derive(Default)]
pub(crate) struct Inspector {
    pub(crate) enabled: bool,
    /// Punto fijado con [`Ui::inspect_point`]; tiene prioridad sobre el puntero.
    pinned: Option<Point>,
}

impl Ui {
    /// Activa o desactiva el inspector. Al activarlo imprime el árbol en stderr.
    pub fn toggle_inspector(&mut self) {
        self.inspector.enabled = !self.inspector.enabled;
        self.inspector.pinned = None;
        if self.inspector.enabled {
            eprintln!(
                "rustui: inspector activado (F12 para cerrar)\n{}",
                self.debug_tree()
            );
        }
        self.needs_paint = true;
    }

    /// Fija el punto inspeccionado (en vez del puntero) hasta cerrar el inspector.
    pub fn inspect_point(&mut self, p: Point) {
        self.inspector.pinned = Some(p);
        self.needs_paint = true;
    }

    pub fn inspector_enabled(&self) -> bool {
        self.inspector.enabled
    }

    /// Atajos del inspector. Devuelve `true` si consumió la tecla.
    pub(crate) fn inspector_key(&mut self, event: &KeyEvent) -> bool {
        let m = event.modifiers;
        let toggle = event.key == Key::Function(12)
            || (m.command()
                && m.shift
                && matches!(&event.key, Key::Character(c) if c.eq_ignore_ascii_case("i")));
        if toggle {
            self.toggle_inspector();
        }
        toggle
    }

    /// Nodo más profundo (visible, no fragmento) que contiene `p`, interactivo o no.
    pub fn node_at(&self, p: Point) -> Option<NodeId> {
        fn visit(ui: &Ui, id: NodeId, p: Point) -> Option<NodeId> {
            let node = ui.tree.node(id);
            if node.widget.as_deref().is_some_and(|w| w.hidden()) {
                return None;
            }
            if !node.fragment && !node.rect.contains(p) {
                return None;
            }
            for &c in node.children.iter().rev() {
                if let Some(hit) = visit(ui, c, p) {
                    return Some(hit);
                }
            }
            (!node.fragment).then_some(id)
        }
        visit(self, self.window_root, p)
    }

    /// Ruta de nombres desde la raíz hasta `id` (sin la raíz de la ventana).
    pub fn node_path(&self, id: NodeId) -> String {
        self.path_to(id)
            .into_iter()
            .skip(1)
            .filter(|&n| !self.tree.node(n).fragment)
            .map(|n| self.debug_name_of(n))
            .collect::<Vec<_>>()
            .join(" › ")
    }

    fn debug_name_of(&self, id: NodeId) -> &'static str {
        self.tree
            .node(id)
            .widget
            .as_deref()
            .map_or("?", |w| w.debug_name())
    }

    /// Dibuja el inspector sobre la escena ya pintada.
    pub(crate) fn paint_inspector(&mut self, scene: &mut Scene, scale: f64) {
        if !self.inspector.enabled {
            return;
        }
        let t = Affine::scale(scale);
        let outline = Color::from_rgba8(255, 45, 85, 110);
        let mut stack = vec![self.window_root];
        while let Some(id) = stack.pop() {
            let node = self.tree.node(id);
            if node.widget.as_deref().is_some_and(|w| w.hidden()) {
                continue;
            }
            if !node.fragment && id != self.window_root {
                let r = self.shown_rect_of(id);
                scene.stroke(&Stroke::new(1.0 / scale), t, outline, None, &r);
            }
            stack.extend(node.children.iter().copied());
        }

        let Some(p) = self.inspector.pinned.or(self.pointer) else {
            return;
        };
        let Some(id) = self.node_at(p) else { return };
        if id == self.window_root {
            return;
        }
        let r = self.shown_rect_of(id);
        let accent = Color::from_rgba8(10, 132, 255, 255);
        scene.fill(Fill::NonZero, t, accent.with_alpha(0.15), None, &r);
        scene.stroke(&Stroke::new(2.0 / scale), t, accent, None, &r);

        // Etiqueta: ruta en la primera línea, tamaño y posición en la segunda.
        // Los últimos niveles de la ruta (la completa sale en stderr al activar).
        let path = self.node_path(id);
        let parts: Vec<&str> = path.split(" › ").collect();
        let short = if parts.len() > 4 {
            format!("… › {}", parts[parts.len() - 4..].join(" › "))
        } else {
            path.clone()
        };
        let label = format!(
            "{short}\n{:.1} × {:.1}  en ({:.1}, {:.1})",
            r.width(),
            r.height(),
            r.x0,
            r.y0
        );
        let mut layout = self.text.borrow_mut().build(&label, 11.0, 500.0);
        layout.break_all_lines(Some((self.size.width - 12.0).max(40.0) as f32));
        let (w, h) = (layout.width() as f64 + 12.0, layout.height() as f64 + 8.0);
        // Debajo del nodo si cabe; si no, encima. Dentro de la ventana.
        let mut y = r.y1 + 4.0;
        if y + h > self.size.height {
            y = (r.y0 - h - 4.0).max(0.0);
        }
        let x = r.x0.clamp(0.0, (self.size.width - w).max(0.0));
        let bg = RoundedRect::from_rect(Rect::new(x, y, x + w, y + h), 5.0);
        scene.fill(
            Fill::NonZero,
            t,
            Color::from_rgba8(28, 28, 30, 235),
            None,
            &bg,
        );
        draw_text(
            scene,
            &layout,
            t * Affine::translate((x + 6.0, y + 4.0)),
            Color::WHITE,
        );
    }
}
