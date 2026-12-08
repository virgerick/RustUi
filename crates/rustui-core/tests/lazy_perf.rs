use std::time::Instant;

use rustui_core::*;
use rustui_reactive::state;
use rustui_render::kurbo::{Point, Size, Vec2};

#[test]
#[ignore = "medición manual: cargo test --release --test lazy_perf -- --ignored --nocapture"]
fn lazy_100k() {
    let items = state((0..100_000).collect::<Vec<u32>>());
    let t = Instant::now();
    let mut ui = Ui::new(
        ScrollView::new(LazyVStack::new(
            move || items.get(),
            |i| *i,
            |i| Text::new(format!("fila {i}")),
        )),
        Theme::light(),
    );
    ui.set_size(Size::new(400.0, 800.0));
    ui.update();
    eprintln!("primer layout: {:?}", t.elapsed());
    let t = Instant::now();
    for _ in 0..100 {
        ui.scroll(Point::new(200.0, 400.0), Vec2::new(0.0, -500.0));
        ui.update();
    }
    eprintln!(
        "100 pasos de scroll: {:?} ({:?}/paso)",
        t.elapsed(),
        t.elapsed() / 100
    );
}
