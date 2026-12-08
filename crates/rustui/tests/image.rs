use rustui::core::Interpolation;
use rustui::prelude::*;
use rustui::render::Bitmap;
use rustui::testing::{Snapshot, render};

/// 2×1: rojo | azul.
fn rojo_azul() -> Bitmap {
    Bitmap::new(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255])
}

fn es_rojo(p: [u8; 4]) -> bool {
    p[0] > 200 && p[1] < 60 && p[2] < 60
}
fn es_azul(p: [u8; 4]) -> bool {
    p[2] > 200 && p[0] < 60 && p[1] < 60
}
fn es_fondo(p: [u8; 4]) -> bool {
    p[0] > 230 && p[1] > 230 && p[2] > 230
}

#[test]
fn natural_size_by_default() {
    // Sin resizable ocupa 2×1 en el centro de una ventana 20×20.
    let img = render(
        Image::bitmap(rojo_azul()).interpolation(Interpolation::None),
        Snapshot::new(20.0, 21.0),
    );
    assert!(es_rojo(img.pixel(9, 10)) && es_azul(img.pixel(10, 10)));
    assert!(es_fondo(img.pixel(9, 11)) && es_fondo(img.pixel(8, 10)));
}

#[test]
fn stretch_fit_and_fill() {
    let lienzo = |img: Image| {
        render(
            img.interpolation(Interpolation::None)
                .frame()
                .size(100.0, 100.0),
            Snapshot::new(100.0, 100.0),
        )
    };
    // Estirada: llena todo, mitad roja y mitad azul.
    let s = lienzo(Image::bitmap(rojo_azul()).resizable());
    assert!(es_rojo(s.pixel(10, 5)) && es_azul(s.pixel(90, 95)));
    // Fit: 100×50 centrada; arriba y abajo queda fondo.
    let f = lienzo(Image::bitmap(rojo_azul()).scaled_to_fit());
    assert!(es_fondo(f.pixel(50, 10)) && es_rojo(f.pixel(10, 50)) && es_azul(f.pixel(90, 50)));
    // Fill: 200×100 centrada y recortada: se ven 50 px de cada color.
    let l = lienzo(Image::bitmap(rojo_azul()).scaled_to_fill());
    assert!(es_rojo(l.pixel(5, 5)) && es_rojo(l.pixel(45, 95)) && es_azul(l.pixel(55, 5)));
}

#[test]
fn decodes_png_bytes_and_shows_placeholder_on_error() {
    let dir = std::env::temp_dir().join(format!("rustui-img-{}", std::process::id()));
    let path = dir.join("ra.png");
    rojo_azul().save_png(&path).unwrap();
    let img = render(
        Image::file(&path)
            .interpolation(Interpolation::None)
            .resizable()
            .frame()
            .size(40.0, 20.0),
        Snapshot::new(40.0, 20.0),
    );
    assert!(es_rojo(img.pixel(5, 10)) && es_azul(img.pixel(35, 10)));
    std::fs::remove_dir_all(&dir).unwrap();

    // Un archivo inexistente no rompe nada: recuadro de 32×32.
    let img = render(Image::file("/no/existe.png"), Snapshot::new(40.0, 40.0));
    // Recuadro gris (FILL) de 32×32 centrado, distinto del fondo.
    let (dentro, fuera) = (img.pixel(6, 20), img.pixel(2, 20));
    assert_ne!(dentro, fuera, "{dentro:?} {fuera:?}");
    assert_eq!(img.pixel(37, 20), fuera);
}

#[test]
fn accessibility() {
    let mut ui = rustui::core::Ui::new(
        VStack::new((
            Image::bitmap(rojo_azul()).label("Bandera"),
            Image::bitmap(rojo_azul()).decorative(),
        )),
        rustui::core::Theme::light(),
    );
    ui.set_size(rustui::render::kurbo::Size::new(100.0, 100.0));
    ui.update();
    let tree = ui.accessibility_tree(1.0, "t");
    let images: Vec<_> = tree
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == rustui::core::accesskit::Role::Image)
        .collect();
    assert_eq!(images.len(), 1);
    assert_eq!(images[0].1.label(), Some("Bandera"));
}
