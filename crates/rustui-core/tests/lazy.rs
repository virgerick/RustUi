use rustui_core::views::lazy::LazyWidget;
use rustui_core::views::scroll::ScrollWidget;
use rustui_core::views::text::TextWidget;
use rustui_core::*;
use rustui_reactive::{Signal, state};
use rustui_render::kurbo::{Point, Size, Vec2};

type Lazy = LazyWidget<u32, u32>;

/// 10 000 filas de 30 de alto en un scroll de 300.
fn ui_con(items: Signal<Vec<u32>>) -> Ui {
    let mut ui = Ui::new(
        ScrollView::new(
            LazyVStack::new(
                move || items.get(),
                |i| *i,
                |i| Text::new(format!("fila {i}")).frame().height(30),
            )
            .spacing(0.0),
        )
        .frame()
        .size(300, 300),
        Theme::light(),
    );
    ui.set_size(Size::new(300.0, 300.0));
    ui.update();
    ui
}

fn lazy(ui: &Ui) -> &Lazy {
    ui.widget::<Lazy>(ui.find_all::<Lazy>()[0]).unwrap()
}

fn visibles(ui: &Ui) -> Vec<String> {
    ui.find_all::<TextWidget>()
        .into_iter()
        .filter(|&id| {
            let r = ui.rect_of(id);
            r.y1 > 0.0 && r.y0 < 300.0
        })
        .map(|id| ui.widget::<TextWidget>(id).unwrap().text().to_owned())
        .collect()
}

#[test]
fn only_visible_rows_are_built() {
    let items = state((0..10_000).collect::<Vec<u32>>());
    let ui = ui_con(items);
    let l = lazy(&ui);
    assert_eq!(l.len(), 10_000);
    // 300 visibles + 300 de margen abajo = ~20 filas de 30.
    assert!(
        l.built_rows() <= 25,
        "se construyeron {} filas",
        l.built_rows()
    );
    assert_eq!(visibles(&ui).first().map(String::as_str), Some("fila 0"));
}

#[test]
fn scrolling_builds_new_rows_and_frees_old_ones() {
    let items = state((0..10_000).collect::<Vec<u32>>());
    let mut ui = ui_con(items);
    let primera = ui.find_all::<TextWidget>()[0];

    // Desplazar a la fila 5000 (5000 * 30 = 150 000).
    ui.scroll(Point::new(150.0, 150.0), Vec2::new(0.0, -150_000.0));
    ui.update();
    let v = visibles(&ui);
    assert_eq!(
        v.first().map(String::as_str),
        Some("fila 5000"),
        "visibles: {v:?}"
    );
    assert!(lazy(&ui).built_rows() <= 35);
    assert!(!ui.contains(primera), "la fila 0 debe liberarse");
}

#[test]
fn item_changes_update_rows() {
    let items = state(vec![1u32, 2, 3]);
    let mut ui = ui_con(items);
    assert_eq!(visibles(&ui), ["fila 1", "fila 2", "fila 3"]);
    items.set(vec![3, 4]);
    ui.update();
    assert_eq!(visibles(&ui), ["fila 3", "fila 4"]);
}

#[test]
fn variable_heights_reach_the_true_end() {
    // Alturas alternadas de 20 y 60 (promedio 40), con una estimación inicial mala (100).
    let items = state((0..1_000).collect::<Vec<u32>>());
    let mut ui = Ui::new(
        ScrollView::new(
            LazyVStack::new(
                move || items.get(),
                |i| *i,
                |i| {
                    let h = if i % 2 == 0 { 20 } else { 60 };
                    Text::new(format!("fila {i}")).frame().height(h)
                },
            )
            .spacing(0.0)
            .estimated_row_height(100.0),
        )
        .frame()
        .size(300, 300),
        Theme::light(),
    );
    ui.set_size(Size::new(300.0, 300.0));
    ui.update();

    // Bajar hasta el fondo en varios pasos (las alturas se van midiendo).
    for _ in 0..20 {
        ui.scroll(Point::new(150.0, 150.0), Vec2::new(0.0, -100_000.0));
        ui.update();
    }
    let ultima = ui
        .find_all::<TextWidget>()
        .into_iter()
        .find(|&id| ui.widget::<TextWidget>(id).unwrap().text() == "fila 999")
        .expect("la última fila debe estar construida");
    // El texto está centrado en su marco de 60 de alto: el marco termina en y = centro + 30.
    let r = ui.rect_of(ultima);
    assert!(
        (r.center().y + 30.0 - 300.0).abs() < 0.5,
        "la última fila debe tocar el borde inferior: {r:?}"
    );
    let s = ui.find_all::<ScrollWidget>()[0];
    let offset = ui.widget::<ScrollWidget>(s).unwrap().offset();
    assert!((offset - (40_000.0 - 300.0)).abs() < 0.5, "offset {offset}");
}
