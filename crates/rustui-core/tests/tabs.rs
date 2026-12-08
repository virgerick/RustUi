use rustui_core::views::text::TextWidget;
use rustui_core::*;
use rustui_reactive::state;
use rustui_render::kurbo::{Point, Size};

fn ui(view: impl View) -> Ui {
    let mut ui = Ui::new(view, Theme::light());
    ui.set_size(Size::new(500.0, 400.0));
    ui.update();
    ui
}

/// (rol, nombre, seleccionado) de los nodos accesibles, en orden.
fn a11y(ui: &Ui) -> Vec<(accesskit::Role, String, Option<bool>)> {
    let t = ui.accessibility_tree(1.0, "t");
    let nodes: std::collections::HashMap<_, _> = t.nodes.into_iter().collect();
    let mut out = Vec::new();
    let mut stack = vec![t.tree.unwrap().root];
    while let Some(id) = stack.pop() {
        let n = &nodes[&id];
        let name = n.label().or(n.value()).unwrap_or("").to_string();
        out.push((n.role(), name, n.is_selected()));
        stack.extend(n.children().iter().rev());
    }
    out
}

fn texts(ui: &Ui) -> Vec<String> {
    a11y(ui)
        .into_iter()
        .filter(|(r, _, _)| *r == accesskit::Role::Label)
        .map(|(_, n, _)| n)
        .collect()
}

fn center(ui: &Ui, text: &str) -> Point {
    let id = ui
        .find_all::<TextWidget>()
        .into_iter()
        .find(|&t| ui.widget::<TextWidget>(t).unwrap().text() == text)
        .unwrap();
    ui.rect_of(id).center()
}

#[test]
fn tabs_switch_and_keep_state() {
    let sel = state(0);
    let mut ui = ui(TabView::new()
        .tab("Uno", || {
            let n = state(0);
            VStack::new((
                Text::new(move || format!("n = {}", n.get())),
                Button::new("Sumar", move || n.update(|v| *v += 1)),
            ))
        })
        .tab("Dos", || Text::new("segunda"))
        .selection(sel));
    assert_eq!(texts(&ui), ["n = 0"]);
    let tabs: Vec<_> = a11y(&ui)
        .into_iter()
        .filter(|(r, _, _)| *r == accesskit::Role::Tab)
        .collect();
    assert_eq!(
        tabs,
        [
            (accesskit::Role::Tab, "Uno".into(), Some(true)),
            (accesskit::Role::Tab, "Dos".into(), Some(false)),
        ]
    );
    assert!(
        a11y(&ui)
            .iter()
            .any(|(r, _, _)| *r == accesskit::Role::TabList)
    );

    ui.click(center(&ui, "Sumar"));
    let sumar = center(&ui, "Sumar");
    ui.click(center(&ui, "Dos"));
    assert_eq!(sel.get(), 1);
    assert_eq!(texts(&ui), ["segunda"]);
    // El panel oculto no recibe clics.
    ui.click(sumar);

    // Ctrl+1 vuelve (con foco dentro del TabView); el estado se conservó.
    ui.press(Key::Tab);
    ui.key(KeyEvent {
        key: Key::Character("1".into()),
        text: None,
        modifiers: Modifiers {
            ctrl: true,
            ..Default::default()
        },
    });
    ui.update();
    assert_eq!(sel.get(), 0);
    assert_eq!(texts(&ui), ["n = 1"]);

    // Cambiar la selección desde fuera también cambia el panel.
    sel.set(1);
    ui.update();
    assert_eq!(texts(&ui), ["segunda"]);
}

#[test]
fn split_view_collapses_sidebar_keeping_state() {
    let visible = state(true);
    let mut ui = ui(NavigationSplitView::new(
        {
            let n = state(0);
            VStack::new((
                Text::new(move || format!("lateral {}", n.get())),
                Button::new("Más", move || n.update(|v| *v += 1)),
            ))
        },
        Text::new("detalle"),
    )
    .sidebar_width(180.0)
    .sidebar_visible(visible));
    let detalle = center(&ui, "detalle");
    assert!(
        (detalle.x - (181.0 + 319.0 / 2.0)).abs() < 1.0,
        "{detalle:?}"
    );
    ui.click(center(&ui, "Más"));
    assert_eq!(texts(&ui), ["lateral 1", "detalle"]);

    with_animation(Animation::linear(0.3), || visible.set(false));
    ui.update();
    assert_eq!(texts(&ui), ["detalle"]);
    assert!((center(&ui, "detalle").x - 250.0).abs() < 1.0);
    assert!(ui.is_animating(), "el detalle se desliza a su nuevo sitio");
    ui.advance_time(1.0);
    ui.update();

    visible.set(true);
    ui.update();
    assert_eq!(texts(&ui), ["lateral 1", "detalle"]);
}
