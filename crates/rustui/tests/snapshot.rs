use rustui::prelude::*;
use rustui::testing::{Snapshot, assert_snapshot, render};

fn tarjeta() -> impl View {
    VStack::new((
        Text::new("Tarjeta").font(Font::headline()),
        Rectangle().fill(Color::RED).frame().size(40.0, 20.0),
    ))
    .padding(12)
}

#[test]
fn render_produces_expected_pixels() {
    let img = render(
        Rectangle().fill(Color::RED).frame().size(40.0, 20.0),
        Snapshot::new(100.0, 60.0).scale(2.0),
    );
    assert_eq!((img.width, img.height), (200, 120));
    // Centro: el rectángulo rojo. Esquina: fondo del tema claro.
    let [r, g, b, a] = img.pixel(100, 60);
    assert!(
        r > 200 && g < 80 && b < 80 && a == 255,
        "{:?}",
        img.pixel(100, 60)
    );
    let fondo = img.pixel(2, 2);
    assert!(fondo[0] > 240 && fondo[1] > 240, "{fondo:?}");

    let oscuro = render(Spacer::new(), Snapshot::new(10.0, 10.0).dark());
    assert!(oscuro.pixel(5, 5)[0] < 40, "fondo oscuro");
}

#[test]
fn snapshot_roundtrip_and_failure() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    let path = dir.join("prueba_tarjeta.png");
    let _ = std::fs::remove_file(&path);

    let img = render(tarjeta(), Snapshot::new(200.0, 120.0));
    assert_snapshot("prueba_tarjeta", &img); // la crea
    assert!(path.exists());
    assert_snapshot(
        "prueba_tarjeta",
        &render(tarjeta(), Snapshot::new(200.0, 120.0)),
    ); // igual

    // Un cambio visible hace fallar la comparación.
    let distinta = render(
        VStack::new((
            Text::new("Tarjeta").font(Font::headline()),
            Rectangle().fill(Color::BLUE).frame().size(40.0, 20.0),
        ))
        .padding(12),
        Snapshot::new(200.0, 120.0),
    );
    let r = std::panic::catch_unwind(|| assert_snapshot("prueba_tarjeta", &distinta));
    let msg = *r.unwrap_err().downcast::<String>().unwrap();
    assert!(msg.contains("difiere en"), "{msg}");
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn color_scheme_overrides_a_subtree() {
    // Ventana clara; la mitad derecha se pinta con el tema oscuro.
    let img = render(
        HStack::new((
            Rectangle().fill(Color::BACKGROUND),
            Rectangle()
                .fill(Color::BACKGROUND)
                .color_scheme(rustui::core::ColorScheme::Dark),
        ))
        .spacing(0.0),
        Snapshot::new(100.0, 40.0),
    );
    assert!(img.pixel(20, 20)[0] > 200, "izquierda clara");
    assert!(img.pixel(80, 20)[0] < 50, "derecha oscura");
}
