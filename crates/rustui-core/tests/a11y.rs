use std::collections::HashMap;

use rustui_core::accesskit::{self, Action, ActionData, ActionRequest, Role, TreeId};
use rustui_core::*;
use rustui_reactive::state;
use rustui_render::kurbo::Size;

struct Arbol {
    nodes: HashMap<accesskit::NodeId, accesskit::Node>,
    root: accesskit::NodeId,
    focus: accesskit::NodeId,
}

fn arbol(ui: &Ui) -> Arbol {
    let u = ui.accessibility_tree(2.0, "Prueba");
    Arbol {
        root: u.tree.unwrap().root,
        focus: u.focus,
        nodes: u.nodes.into_iter().collect(),
    }
}

impl Arbol {
    fn find(&self, role: Role, label: &str) -> accesskit::NodeId {
        *self
            .nodes
            .iter()
            .find(|(_, n)| {
                n.role() == role && (n.label() == Some(label) || n.value() == Some(label))
            })
            .unwrap_or_else(|| panic!("no hay {role:?} {label:?}"))
            .0
    }

    /// Roles en orden de documento (recorrido en profundidad desde la raíz).
    fn roles(&self) -> Vec<(Role, String)> {
        let mut out = Vec::new();
        let mut stack = vec![self.root];
        while let Some(id) = stack.pop() {
            let n = &self.nodes[&id];
            let name = n.label().or(n.value()).unwrap_or("").to_string();
            out.push((n.role(), name));
            stack.extend(n.children().iter().rev());
        }
        out
    }
}

fn req(action: Action, target: accesskit::NodeId, data: Option<ActionData>) -> ActionRequest {
    ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: target,
        data,
    }
}

#[test]
fn tree_exposes_controls_with_names() {
    let on = state(true);
    let nombre = state(String::new());
    let mut ui = Ui::new(
        VStack::new((
            Text::new("Ajustes").font(Font::title()),
            Rectangle().frame().size(20, 20),
            Toggle::new("Wi‑Fi", on),
            TextField::new("Nombre", nombre),
            Button::new("✕", || {}).accessibility_label("Eliminar"),
            Text::new("decoración").accessibility_hidden(),
        )),
        Theme::light(),
    );
    ui.set_size(Size::new(400.0, 400.0));
    ui.update();
    let a = arbol(&ui);
    assert_eq!(
        a.roles(),
        vec![
            (Role::Window, "Prueba".into()),
            (Role::Label, "Ajustes".into()),
            (Role::Switch, "Wi‑Fi".into()),
            (Role::TextInput, "Nombre".into()),
            (Role::Button, "Eliminar".into()),
        ]
    );
    let sw = &a.nodes[&a.find(Role::Switch, "Wi‑Fi")];
    assert_eq!(sw.toggled(), Some(accesskit::Toggled::True));
    assert!(sw.supports_action(Action::Click) && sw.supports_action(Action::Focus));
    // Bounds en píxeles físicos (escala 2).
    let b = sw.bounds().unwrap();
    assert!(b.width() > 100.0);
}

#[test]
fn actions_click_focus_set_value_increment() {
    let clicks = state(0);
    let nombre = state(String::new());
    let volumen = state(50.0);
    let mut ui = Ui::new(
        VStack::new((
            Button::new("Aceptar", move || clicks.update(|c| *c += 1)),
            TextField::new("Nombre", nombre),
            Slider::new(volumen, 0.0..=100.0).step(10.0),
        )),
        Theme::light(),
    );
    ui.set_size(Size::new(400.0, 400.0));
    ui.update();
    let a = arbol(&ui);

    ui.accessibility_action(&req(Action::Click, a.find(Role::Button, "Aceptar"), None));
    ui.update();
    assert_eq!(clicks.get(), 1);

    let campo = a.find(Role::TextInput, "Nombre");
    ui.accessibility_action(&req(Action::Focus, campo, None));
    ui.update();
    assert_eq!(arbol(&ui).focus, campo);
    ui.accessibility_action(&req(
        Action::SetValue,
        campo,
        Some(ActionData::Value("Ana".into())),
    ));
    ui.update();
    assert_eq!(nombre.get(), "Ana");
    assert_eq!(arbol(&ui).nodes[&campo].value(), Some("Ana"));

    let slider = *a
        .nodes
        .iter()
        .find(|(_, n)| n.role() == Role::Slider)
        .unwrap()
        .0;
    ui.accessibility_action(&req(Action::Increment, slider, None));
    ui.update();
    assert_eq!(volumen.get(), 60.0);
    assert_eq!(arbol(&ui).nodes[&slider].numeric_value(), Some(60.0));
}
