use rustui::prelude::*;

#[preview]
fn tarjeta_simple() -> impl View {
    VStack::new((
        Text::new("Título").font(Font::headline()),
        Text::new("Detalle"),
    ))
    .padding(12)
    .background(RoundedRectangle(10.0).fill(Color::FILL))
}

#[preview("Botones en fila")]
fn botones() -> impl View {
    HStack::new((Button::new("Uno", || {}), Button::new("Dos", || {})))
}

#[test]
fn previews_are_registered_with_metadata() {
    let all = rustui::preview::all();
    let names: Vec<_> = all.iter().map(|p| p.name).collect();
    assert_eq!(names, ["tarjeta_simple", "botones"]);
    let b = rustui::preview::find("Botones").unwrap();
    assert_eq!(b.name, "botones");
    assert_eq!(all[0].title, "tarjeta simple");
    assert!(b.file.ends_with("preview.rs") && b.line > 0);
    assert_eq!(b.module, "preview");
}

#[test]
fn check_all_builds_every_preview() {
    assert_eq!(rustui::preview::check_all(), 2);
}
