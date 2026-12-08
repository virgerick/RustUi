//! Demo de pestañas: cada una conserva su estado al cambiar (Ctrl+1…3).
use rustui::prelude::*;

fn main() {
    App::new()
        .window("Pestañas", || {
            TabView::new()
                .tab("Contador", contador)
                .tab("Ajustes", ajustes)
                .tab("Acerca de", || {
                    Text::new("RustUi · interfaz declarativa en Rust").foreground(Color::SECONDARY)
                })
        })
        .size(460.0, 320.0)
        .run();
}

fn contador() -> impl View {
    let n = state(0);
    VStack::new((
        Text::new(move || format!("{}", n.get())).font(Font::large_title()),
        Button::new("Sumar", move || n.update(|v| *v += 1)),
    ))
    .spacing(12.0)
}

fn ajustes() -> impl View {
    let oscuro = state(false);
    let volumen = state(40.0);
    VStack::new((
        Toggle::new("Modo compacto", oscuro),
        HStack::new((Text::new("Volumen"), Slider::new(volumen, 0.0..=100.0))).spacing(12.0),
    ))
    .spacing(14.0)
    .padding(24)
}
