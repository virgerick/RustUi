use rustui_core::views::scroll::ScrollWidget;
use rustui_core::*;
use rustui_reactive::state;
use rustui_render::kurbo::{Point, Size, Vec2};

/// 20 filas de 30 de alto (con 0 de separación) en un scroll de 200 de alto.
fn ui_con_filas(clicks: rustui_reactive::Signal<Vec<u32>>) -> Ui {
    let filas: Vec<_> = (0..20u32)
        .map(|i| {
            // Botones de ancho completo: cubren también la zona del indicador.
            Button::with_label(
                Text::new(format!("fila {i}"))
                    .frame()
                    .max_width(f64::INFINITY),
                move || clicks.update(|v| v.push(i)),
            )
            .frame()
            .height(30)
        })
        .collect();
    let mut ui = Ui::new(
        ScrollView::new(filas).spacing(0.0).frame().size(300, 200),
        Theme::light(),
    );
    ui.set_size(Size::new(300.0, 200.0));
    ui.update();
    ui
}

fn offset(ui: &Ui) -> f64 {
    let id = ui.find_all::<ScrollWidget>()[0];
    ui.widget::<ScrollWidget>(id).unwrap().offset()
}

#[test]
fn wheel_scrolls_and_clamps() {
    let clicks = state(Vec::new());
    let mut ui = ui_con_filas(clicks);
    let centro = Point::new(150.0, 100.0);

    ui.scroll(centro, Vec2::new(0.0, -100.0));
    ui.update();
    assert_eq!(offset(&ui), 100.0);

    // Contenido = 600, visible = 200: máximo 400.
    ui.scroll(centro, Vec2::new(0.0, -10_000.0));
    ui.update();
    assert_eq!(offset(&ui), 400.0);

    ui.scroll(centro, Vec2::new(0.0, 10_000.0));
    ui.update();
    assert_eq!(offset(&ui), 0.0);
}

#[test]
fn clicks_hit_scrolled_content() {
    let clicks = state(Vec::new());
    let mut ui = ui_con_filas(clicks);
    ui.scroll(Point::new(150.0, 100.0), Vec2::new(0.0, -95.0));
    ui.update();
    // Con offset 95, y=10 cae en la fila 3 (90..120).
    ui.click(Point::new(150.0, 10.0));
    assert_eq!(clicks.get(), vec![3]);
}

#[test]
fn tab_reveals_focused_row() {
    let clicks = state(Vec::new());
    let mut ui = ui_con_filas(clicks);
    for _ in 0..10 {
        ui.press(Key::Tab);
    }
    // La fila 9 (270..300) debe quedar visible dentro de 0..200.
    let foco = ui.focused().unwrap();
    let r = ui.rect_of(foco);
    assert!(
        r.y0 >= 0.0 && r.y1 <= 200.0,
        "fila enfocada fuera de vista: {r:?}"
    );
    assert!(offset(&ui) > 0.0);
}

#[test]
fn thumb_drag_scrolls() {
    let clicks = state(Vec::new());
    let mut ui = ui_con_filas(clicks);
    // Indicador vertical en el borde derecho, arriba.
    let inicio = Point::new(300.0 - 6.0, 20.0);
    for (kind, pos) in [
        (PointerKind::Move, inicio),
        (PointerKind::Down, inicio),
        (PointerKind::Move, Point::new(inicio.x, 200.0)),
        (PointerKind::Up, Point::new(inicio.x, 200.0)),
    ] {
        ui.pointer(PointerEvent {
            kind,
            pos,
            modifiers: Modifiers::default(),
            clicks: 1,
        });
        ui.update();
    }
    assert_eq!(offset(&ui), 400.0);
    assert!(
        clicks.get().is_empty(),
        "arrastrar el indicador no debe pulsar filas"
    );
}
