//! Accesibilidad: árbol de AccessKit generado a partir del árbol de nodos, acciones de
//! tecnologías de asistencia y modificadores `.accessibility_*`.

use accesskit::{Action, ActionRequest, Node, Role, TreeId, TreeInfo, TreeUpdate};
use rustui_render::kurbo::Size;

use crate::ui::Ui;
use crate::view::View;
use crate::views::text::TextWidget;
use crate::widget::{BuildCx, LayoutCx, NodeId, Proposal, Widget};

/// Propiedades que un modificador impone al siguiente nodo accesible.
#[derive(Clone, Default)]
pub struct A11yOverride {
    pub label: Option<String>,
    pub hint: Option<String>,
    pub hidden: bool,
    /// Rol en lugar del que declara el widget (controles propios).
    pub role: Option<Role>,
    /// Estado "seleccionado" (pestañas, filas de una lista), evaluado en cada envío.
    pub selected: Option<std::rc::Rc<dyn Fn() -> bool>>,
}

/// Vista con sobrescrituras de accesibilidad (ver [`crate::ViewExt::accessibility_label`]).
pub struct Accessibility<V> {
    pub(crate) content: V,
    pub(crate) props: A11yOverride,
}

impl<V: View> View for Accessibility<V> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let child = self.content.build(cx);
        cx.add(AccessibilityWidget(self.props), vec![child])
    }
}

struct AccessibilityWidget(A11yOverride);

impl Widget for AccessibilityWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        cx.measure_child(0, proposal)
    }

    fn a11y_override(&self) -> Option<&A11yOverride> {
        Some(&self.0)
    }
}

/// Roles cuyo nombre sale del texto que contienen (y cuyos descendientes no se exponen,
/// para que el lector no lea dos veces lo mismo).
fn label_from_contents(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::CheckBox
            | Role::Switch
            | Role::Link
            | Role::MenuItem
            | Role::Tab
            | Role::RadioButton
    )
}

impl Ui {
    /// Árbol de accesibilidad completo. `scale` convierte a píxeles físicos;
    /// `title` es el nombre de la ventana.
    pub fn accessibility_tree(&self, scale: f64, title: &str) -> TreeUpdate {
        let root = self.window_root;
        let mut nodes = Vec::new();
        let mut children = Vec::new();
        for &c in &self.tree.node(root).children {
            self.collect_a11y(c, scale, None, &mut nodes, &mut children);
        }
        let mut window = Node::new(Role::Window);
        window.set_label(title);
        window.set_children(children);
        nodes.push((root.to_a11y(), window));

        // El foco debe ser un nodo del árbol enviado (no uno oculto o no accesible).
        let focus = self
            .focused
            .map(NodeId::to_a11y)
            .filter(|f| nodes.iter().any(|(id, _)| id == f))
            .unwrap_or(root.to_a11y());
        let mut tree = TreeInfo::new(root.to_a11y());
        tree.toolkit_name = Some("RustUi".into());
        tree.toolkit_version = Some(env!("CARGO_PKG_VERSION").into());
        TreeUpdate {
            nodes,
            tree: Some(tree),
            tree_id: TreeId::ROOT,
            focus,
        }
    }

    /// Recorre `id`: si es accesible lo agrega a `nodes` y su id a `parent_children`;
    /// si no, sube sus descendientes accesibles al padre.
    fn collect_a11y(
        &self,
        id: NodeId,
        scale: f64,
        pending: Option<&A11yOverride>,
        nodes: &mut Vec<(accesskit::NodeId, Node)>,
        parent_children: &mut Vec<accesskit::NodeId>,
    ) {
        let node = self.tree.node(id);
        let Some(widget) = node.widget.as_deref() else {
            return;
        };
        if widget.hidden() {
            return;
        }
        // Los modificadores acumulan sobrescrituras para el siguiente nodo accesible.
        let merged;
        let pending = match widget.a11y_override() {
            Some(o) => {
                if o.hidden {
                    return;
                }
                let mut m = pending.cloned().unwrap_or_default();
                m.label = o.label.clone().or(m.label);
                m.hint = o.hint.clone().or(m.hint);
                m.role = o.role.or(m.role);
                m.selected = o.selected.clone().or(m.selected);
                merged = m;
                Some(&merged)
            }
            None => pending,
        };

        let Some(role) = widget
            .a11y_role()
            .map(|r| pending.and_then(|o| o.role).unwrap_or(r))
        else {
            for &c in &node.children {
                self.collect_a11y(c, scale, pending, nodes, parent_children);
            }
            return;
        };

        let mut a = Node::new(role);
        let r = node.rect;
        a.set_bounds(accesskit::Rect::new(
            r.x0 * scale,
            r.y0 * scale,
            r.x1 * scale,
            r.y1 * scale,
        ));
        widget.a11y_props(&mut a);
        if widget.tap_action().is_some() {
            a.add_action(Action::Click);
        }
        if widget.focusable() {
            a.add_action(Action::Focus);
        }

        // Un diálogo se anuncia con su primer texto (el título).
        if role == Role::Dialog
            && a.label().is_none()
            && let Some(title) = self.first_text(id)
        {
            a.set_label(title);
        }
        if label_from_contents(role) {
            if a.label().is_none() {
                let text = self.descendant_text(id);
                if !text.is_empty() {
                    a.set_label(text);
                }
            }
        } else {
            let mut children = Vec::new();
            for &c in &node.children {
                self.collect_a11y(c, scale, None, nodes, &mut children);
            }
            a.set_children(children);
        }

        if let Some(o) = pending {
            if let Some(label) = &o.label {
                if role == Role::Label {
                    a.set_value(label.as_str());
                } else {
                    a.set_label(label.as_str());
                }
            }
            if let Some(hint) = &o.hint {
                a.set_description(hint.as_str());
            }
            if let Some(selected) = &o.selected {
                a.set_selected(selected());
            }
        }
        nodes.push((id.to_a11y(), a));
        parent_children.push(id.to_a11y());
    }

    fn first_text(&self, id: NodeId) -> Option<String> {
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            if let Some(t) = self.widget::<TextWidget>(n)
                && !t.text().is_empty()
            {
                return Some(t.text().to_owned());
            }
            stack.extend(self.tree.node(n).children.iter().rev());
        }
        None
    }

    /// Texto visible de los descendientes, unido con espacios.
    fn descendant_text(&self, id: NodeId) -> String {
        let mut parts = Vec::new();
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            if let Some(t) = self.widget::<TextWidget>(n)
                && !t.text().is_empty()
            {
                parts.push(t.text().to_owned());
            }
            stack.extend(self.tree.node(n).children.iter().rev());
        }
        parts.join(" ")
    }

    /// Ejecuta una acción pedida por una tecnología de asistencia.
    pub fn accessibility_action(&mut self, request: &ActionRequest) {
        let id = NodeId::from_a11y(request.target_node);
        if !self.tree.contains(id) {
            return;
        }
        match request.action {
            Action::Click => {
                self.set_focus_if_focusable(id);
                self.run_tap(id);
            }
            Action::Focus => {
                self.focus_visible = true;
                self.set_focus(Some(id));
                self.reveal(id);
            }
            Action::Blur => {
                if self.focused == Some(id) {
                    self.set_focus(None);
                }
            }
            Action::ScrollIntoView => self.reveal(id),
            _ => {
                self.dispatch(id, |w, cx| w.on_a11y_action(cx, request));
            }
        }
        self.needs_paint = true;
    }

    fn set_focus_if_focusable(&mut self, id: NodeId) {
        let focusable = self
            .tree
            .node(id)
            .widget
            .as_deref()
            .is_some_and(|w| w.focusable());
        if focusable {
            self.set_focus(Some(id));
        }
    }
}
