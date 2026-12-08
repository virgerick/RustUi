use rustui_core::views::text::TextWidget;
use rustui_core::*;
use rustui_reactive::state;
use rustui_render::kurbo::{Point, Size};

fn ui(view: impl View) -> Ui {
    let mut ui = Ui::new(view, Theme::light());
    ui.set_size(Size::new(400.0, 400.0));
    ui.update();
    ui
}

/// Textos visibles (se pintan y reciben eventos), en orden.
fn visible(ui: &Ui) -> Vec<String> {
    let tree = ui.accessibility_tree(1.0, "t");
    let mut out = Vec::new();
    let nodes: std::collections::HashMap<_, _> = tree.nodes.into_iter().collect();
    let mut stack = vec![tree.tree.unwrap().root];
    while let Some(id) = stack.pop() {
        let n = &nodes[&id];
        if let Some(s) = n.value().or(n.label()) {
            out.push(s.to_string());
        }
        stack.extend(n.children().iter().rev());
    }
    out.retain(|s| s != "t");
    out
}

fn center_of_text(ui: &Ui, text: &str) -> Point {
    let id = ui
        .find_all::<TextWidget>()
        .into_iter()
        .find(|&t| ui.widget::<TextWidget>(t).unwrap().text() == text)
        .unwrap_or_else(|| panic!("no hay texto {text:?}"));
    ui.rect_of(id).center()
}

fn settle(ui: &mut Ui) {
    ui.advance_time(5.0);
    ui.update();
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Ruta {
    Detalle(u32),
}

#[test]
fn push_pop_keeps_state_of_covered_screens() {
    let path = NavigationPath::<Ruta>::new();
    let mut ui = ui(NavigationStack::new(
        path,
        move || {
            let n = state(0);
            VStack::new((
                Text::new(move || format!("Cuenta {}", n.get())),
                Button::new("Sumar", move || n.update(|v| *v += 1)),
                NavigationLink::new("Ir al 7", path, Ruta::Detalle(7)),
            ))
            .navigation_title("Inicio")
        },
        |ruta| match ruta {
            Ruta::Detalle(n) => Text::new(format!("Detalle {n}")).navigation_title("Detalle"),
        },
    ));
    assert_eq!(visible(&ui)[..2], ["Inicio".to_string(), "Cuenta 0".into()]);

    let sumar = center_of_text(&ui, "Sumar");
    ui.click(sumar);
    ui.click(center_of_text(&ui, "Ir al 7"));
    settle(&mut ui);
    assert_eq!(path.routes(), [Ruta::Detalle(7)]);
    assert!(
        ui.focused().is_none(),
        "el enlace quedó oculto: pierde el foco"
    );
    assert_eq!(visible(&ui), ["Atrás", "Detalle", "Detalle 7"]);

    // La pantalla tapada no recibe clics.
    ui.click(sumar);
    // Volver con Alt+← (con foco dentro de la pila) conserva el estado de la raíz.
    ui.press(Key::Tab);
    ui.key(KeyEvent {
        key: Key::ArrowLeft,
        text: None,
        modifiers: Modifiers {
            alt: true,
            ..Default::default()
        },
    });
    ui.update();
    settle(&mut ui);
    assert!(path.routes().is_empty());
    assert!(visible(&ui).contains(&"Cuenta 1".to_string()));
}

#[test]
fn accessibility_focus_never_points_to_hidden_node() {
    let path = NavigationPath::<Ruta>::new();
    let mut ui = ui(NavigationStack::new(
        path,
        move || NavigationLink::new("Ir", path, Ruta::Detalle(1)),
        |_| Text::new("hoja"),
    ));
    // Pulsar por accesibilidad enfoca el enlace y lo tapa con la nueva pantalla.
    let t = ui.accessibility_tree(1.0, "t");
    let link = t
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Ir ›"))
        .unwrap()
        .0;
    ui.accessibility_action(&accesskit::ActionRequest {
        action: accesskit::Action::Click,
        target_tree: accesskit::TreeId::ROOT,
        target_node: link,
        data: None,
    });
    ui.update();
    let t = ui.accessibility_tree(1.0, "t");
    assert!(t.nodes.iter().any(|(id, _)| *id == t.focus));
}

#[test]
fn back_button_pops() {
    let path = NavigationPath::<Ruta>::new();
    let mut ui = ui(NavigationStack::new(
        path,
        || Text::new("raíz").navigation_title("Inicio"),
        |_| Text::new("hoja"),
    ));
    path.push(Ruta::Detalle(1));
    ui.update();
    assert!(ui.is_animating());
    settle(&mut ui);
    // Sin título propio, la barra muestra solo "‹ Inicio".
    ui.click(center_of_text(&ui, "‹ Inicio"));
    settle(&mut ui);
    assert!(path.is_empty());
    assert_eq!(visible(&ui), ["Inicio", "raíz"]);
}

#[test]
fn sheet_traps_focus_and_escape_closes() {
    let abierto = state(false);
    let detras = state(0);
    let mut ui = ui(VStack::new((
        Button::new("Detrás", move || detras.update(|v| *v += 1)),
        Button::new("Abrir", move || abierto.set(true)),
    ))
    .sheet(abierto, || {
        VStack::new((
            Text::new("Hoja"),
            Button::new("Uno", || {}),
            Button::new("Dos", || {}),
        ))
    }));
    let detras_pos = center_of_text(&ui, "Detrás");
    ui.click(center_of_text(&ui, "Abrir"));
    settle(&mut ui);
    assert!(visible(&ui).contains(&"Hoja".to_string()));
    let t = ui.accessibility_tree(1.0, "t");
    let dialog = t
        .nodes
        .iter()
        .find(|(_, n)| n.role() == accesskit::Role::Dialog)
        .unwrap();
    assert_eq!(dialog.1.label(), Some("Hoja"));
    assert!(dialog.1.is_modal());

    // La capa bloquea el contenido de abajo; tocar el fondo la cierra.
    ui.click(detras_pos);
    settle(&mut ui);
    assert_eq!(detras.get(), 0);
    assert!(abierto.get(), "la tarjeta tapa el botón: el clic no cierra");
    ui.click(Point::new(3.0, 3.0));
    settle(&mut ui);
    assert!(!abierto.get());
    assert!(!visible(&ui).contains(&"Hoja".to_string()));

    // Tab solo recorre la hoja; Escape la cierra.
    abierto.set(true);
    ui.update();
    let mut enfocados = Vec::new();
    for _ in 0..3 {
        ui.press(Key::Tab);
        let t = ui.accessibility_tree(1.0, "t");
        let label = t
            .nodes
            .into_iter()
            .find(|(id, _)| *id == t.focus)
            .unwrap()
            .1;
        enfocados.push(label.label().unwrap_or("").to_string());
    }
    assert_eq!(enfocados, ["Uno", "Dos", "Uno"]);
    ui.press(Key::Escape);
    settle(&mut ui);
    assert!(!abierto.get());
    assert!(ui.focused().is_none());
}

#[test]
fn alert_buttons_dismiss_and_run() {
    let ver = state(false);
    let borrado = state(false);
    let mut ui = ui(Text::new("app").alert(
        ver,
        Alert::new("¿Borrar todo?")
            .message("No se puede deshacer.")
            .button("Borrar", ButtonRole::Destructive, move || borrado.set(true))
            .button("Cancelar", ButtonRole::Cancel, || {}),
    ));
    ver.set(true);
    ui.update();
    settle(&mut ui);
    let v = visible(&ui);
    // El diálogo se anuncia con su título y luego su contenido.
    assert_eq!(
        v,
        [
            "app",
            "¿Borrar todo?",
            "¿Borrar todo?",
            "No se puede deshacer.",
            "Cancelar",
            "Borrar"
        ]
    );
    ui.click(center_of_text(&ui, "Borrar"));
    settle(&mut ui);
    assert!(borrado.get() && !ver.get());
    assert_eq!(visible(&ui), ["app"]);
}

#[test]
fn sheet_closes_when_presenter_disappears() {
    let mostrar = state(true);
    let abierto = state(true);
    let mut ui = ui(VStack::new((when(
        move || mostrar.get(),
        move || Text::new("presentador").sheet(abierto, || Text::new("hoja")),
    ),)));
    assert!(visible(&ui).contains(&"hoja".to_string()));
    mostrar.set(false);
    ui.update();
    settle(&mut ui);
    assert!(!visible(&ui).contains(&"hoja".to_string()));
}

#[test]
fn accessibility_click_on_back_pops() {
    let path = NavigationPath::<Ruta>::new();
    let mut ui = ui(NavigationStack::new(
        path,
        || Text::new("raíz").navigation_title("Inicio"),
        |_| Text::new("hoja").navigation_title("Hoja"),
    ));
    path.push(Ruta::Detalle(1));
    ui.update();
    let back_node = |ui: &Ui| {
        ui.find_all::<TextWidget>()
            .into_iter()
            .find(|&t| ui.widget::<TextWidget>(t).unwrap().text().starts_with('‹'))
            .unwrap()
    };
    let antes = back_node(&ui);
    path.push(Ruta::Detalle(2));
    ui.update();
    settle(&mut ui);
    // Navegar más hondo no reconstruye el botón Atrás (conserva identidad y foco).
    assert_eq!(back_node(&ui), antes);
    assert_eq!(ui.widget::<TextWidget>(antes).unwrap().text(), "‹ Hoja");
    let t = ui.accessibility_tree(1.0, "t");
    let back = t
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Atrás"))
        .unwrap()
        .0;
    ui.accessibility_action(&accesskit::ActionRequest {
        action: accesskit::Action::Click,
        target_tree: accesskit::TreeId::ROOT,
        target_node: back,
        data: None,
    });
    ui.update();
    settle(&mut ui);
    assert_eq!(path.routes(), [Ruta::Detalle(1)]);
    assert_eq!(ui.widget::<TextWidget>(antes).unwrap().text(), "‹ Inicio");
}
