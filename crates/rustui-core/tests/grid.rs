use rustui_core::views::lazy::LazyWidget;
use rustui_core::views::text::TextWidget;
use rustui_core::*;
use rustui_reactive::state;
use rustui_render::kurbo::{Point, Size, Vec2};

fn ui(view: impl View, w: f64, h: f64) -> Ui {
    let mut ui = Ui::new(view, Theme::light());
    ui.set_size(Size::new(w, h));
    ui.update();
    ui
}

fn text_rect(ui: &Ui, text: &str) -> rustui_render::kurbo::Rect {
    let id = ui
        .find_all::<TextWidget>()
        .into_iter()
        .find(|&t| ui.widget::<TextWidget>(t).unwrap().text() == text)
        .unwrap_or_else(|| panic!("no hay {text:?}"));
    ui.rect_of(id)
}

#[test]
fn grid_aligns_columns_across_rows() {
    let ui = ui(
        Grid::new((
            GridRow::new((Text::new("Nombre"), Text::new("Ana"))),
            Divider,
            GridRow::new((
                Text::new("Correo electrónico"),
                Text::new("ana@ejemplo.com"),
            )),
        ))
        .alignment(Alignment::LEADING),
        500.0,
        300.0,
    );
    let (n, c) = (
        text_rect(&ui, "Nombre"),
        text_rect(&ui, "Correo electrónico"),
    );
    let (a, e) = (text_rect(&ui, "Ana"), text_rect(&ui, "ana@ejemplo.com"));
    // Primera columna alineada a la izquierda, del ancho de su celda más ancha.
    assert_eq!(n.x0, c.x0);
    assert_eq!(a.x0, e.x0);
    assert!(
        (a.x0 - (c.x1 + 8.0)).abs() < 0.01,
        "segunda columna tras la más ancha"
    );
    // El divisor ocupa todo el ancho del grid.
    let grid_w = e.x1 - c.x0;
    let div = ui
        .find_all::<views::stack::DividerWidget>()
        .first()
        .map(|&d| ui.rect_of(d))
        .unwrap();
    assert!((div.width() - grid_w).abs() < 0.01);
    assert!(div.y0 > n.y1 && div.y1 < c.y0);
}

#[test]
fn grid_gives_extra_width_to_flexible_columns() {
    let ui = ui(
        Grid::new((GridRow::new((
            Text::new("Etiqueta"),
            Rectangle().frame().height(10.0),
        )),)),
        400.0,
        100.0,
    );
    let t = text_rect(&ui, "Etiqueta");
    let rect = ui.find_all::<views::shape::ShapeWidget>()[0];
    let r = ui.rect_of(rect);
    assert!(
        (r.x1 - 400.0).abs() < 0.01 && (t.x0 - 0.0).abs() < 0.01,
        "{t:?} {r:?}"
    );
    assert!((r.x0 - (t.x1 + 8.0)).abs() < 0.01);
}

#[test]
fn grid_item_column_math() {
    let w = |items: &[GridItem], width| views::grid::column_widths(items, width, 10.0);
    assert_eq!(
        w(&[GridItem::flexible(), GridItem::flexible()], 210.0),
        [100.0, 100.0]
    );
    assert_eq!(
        w(&[GridItem::fixed(50.0), GridItem::flexible()], 210.0),
        [50.0, 150.0]
    );
    // Adaptativa: tantas de ≥ 60 como quepan en 210 con separación 10 → 3 de 63.3.
    let a = w(&[GridItem::adaptive(60.0)], 210.0);
    assert_eq!(a.len(), 3);
    assert!((a[0] - 190.0 / 3.0).abs() < 1e-9);
    // Con máximo: no se estira más allá.
    assert_eq!(w(&[GridItem::flexible().max(40.0)], 210.0), [40.0]);
    // Muy angosta: al menos una columna.
    assert_eq!(w(&[GridItem::adaptive(100.0)], 50.0).len(), 1);
}

#[test]
fn lazy_vgrid_builds_only_visible_rows_and_reflows() {
    let items = state((0..10_000).collect::<Vec<u32>>());
    let mut ui = ui(
        ScrollView::new(
            LazyVGrid::new(
                vec![GridItem::adaptive(90.0)],
                move || items.get(),
                |i| *i,
                |i| Text::new(format!("#{i}")).frame().size(90.0, 40.0),
            )
            .spacing(10.0)
            .column_spacing(10.0),
        ),
        400.0,
        300.0,
    );
    let lazy = ui.find_all::<LazyWidget<u32, u32>>()[0];
    let built = |ui: &Ui| {
        ui.widget::<LazyWidget<u32, u32>>(lazy)
            .unwrap()
            .built_rows()
    };
    // 400 de ancho → 4 columnas (4·90 + 3·10 = 390).
    let (a, b) = (text_rect(&ui, "#0"), text_rect(&ui, "#1"));
    assert!((a.y0 - b.y0).abs() < 0.01 && b.x0 > a.x1);
    assert!(
        (text_rect(&ui, "#4").y0 - a.y0 - 50.0).abs() < 0.01,
        "#4 empieza la 2.ª fila"
    );
    let n = built(&ui);
    assert!(n > 0 && n < 200, "solo filas visibles: {n}");

    // Desplazarse lejos construye otras celdas y libera las anteriores.
    for _ in 0..50 {
        ui.scroll(Point::new(200.0, 150.0), Vec2::new(0.0, -2000.0));
        ui.update();
    }
    assert!(built(&ui) < 200);
    assert!(ui.find_all::<TextWidget>().len() < 200);

    // Más angosto → menos columnas: se reacomoda.
    ui.scroll(Point::new(100.0, 100.0), Vec2::new(0.0, 1e9));
    ui.set_size(Size::new(200.0, 300.0));
    ui.update();
    let (a, b) = (text_rect(&ui, "#0"), text_rect(&ui, "#2"));
    assert!(b.y0 > a.y0, "con 2 columnas, #2 baja de fila");
}
