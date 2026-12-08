use rustui_core::*;
use rustui_render::kurbo::{Point, Size};

#[test]
fn inspector_toggles_and_describes_node_under_pointer() {
    let mut ui = Ui::new(
        VStack::new((Text::new("Hola"), Button::new("OK", || {}).padding(4))),
        Theme::light(),
    );
    ui.set_size(Size::new(300.0, 200.0));
    ui.update();
    assert!(!ui.inspector_enabled());
    ui.key(KeyEvent {
        key: Key::Function(12),
        text: None,
        modifiers: Modifiers::default(),
    });
    assert!(ui.inspector_enabled());

    // Nodo más profundo bajo el puntero aunque no sea interactivo (el texto del botón).
    let ok = ui
        .find_all::<views::text::TextWidget>()
        .into_iter()
        .find(|&t| ui.widget::<views::text::TextWidget>(t).unwrap().text() == "OK")
        .unwrap();
    let c = ui.rect_of(ok).center();
    assert_eq!(ui.node_at(c), Some(ok));
    assert_eq!(ui.node_path(ok), "Stack › Padding › Button › Text");

    ui.pointer(PointerEvent {
        kind: PointerKind::Move,
        pos: c,
        modifiers: Modifiers::default(),
        clicks: 1,
    });
    assert!(ui.needs_redraw());
    let mut scene = rustui_render::Scene::new();
    ui.paint(&mut scene, 2.0);

    // Ctrl+Shift+I también lo alterna.
    ui.key(KeyEvent {
        key: Key::Character("I".into()),
        text: None,
        modifiers: Modifiers {
            ctrl: true,
            shift: true,
            ..Default::default()
        },
    });
    assert!(!ui.inspector_enabled());
    assert_eq!(ui.node_at(Point::new(-5.0, -5.0)), None);
}
