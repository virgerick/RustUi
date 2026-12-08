//! Ejemplo de la fase 0: contador con estado reactivo.

use rustui::prelude::*;

fn contador() -> impl View {
    let cuenta = state(0);
    let es_par = memo(move || cuenta.get() % 2 == 0);

    VStack::new((
        Text::new(move || format!("Cuenta: {}", cuenta.get())).font(Font::large_title()),
        Text::new(move || {
            if es_par.get() {
                "par".to_string()
            } else {
                "impar".to_string()
            }
        })
        .foreground(Color::SECONDARY),
        HStack::new((
            Button::new("−", move || cuenta.update(|c| *c -= 1)),
            Button::new("Reiniciar", move || cuenta.set(0)).style(ButtonStyle::Bordered),
            Button::new("+", move || cuenta.update(|c| *c += 1)),
        ))
        .spacing(12.0),
        HStack::new((
            Circle().fill(Color::RED).frame().size(16, 16),
            Circle().fill(Color::ORANGE).frame().size(16, 16),
            Circle().fill(Color::GREEN).frame().size(16, 16),
            Spacer::new(),
            Text::new("Fase 0 · RustUi")
                .font(Font::caption())
                .foreground(Color::SECONDARY),
        ))
        .padding(12.0)
        .background(RoundedRectangle(10.0).fill(Color::FILL))
        .frame()
        .max_width(320.0),
    ))
    .spacing(16.0)
    .padding(24.0)
    .frame()
    .max_width(f64::INFINITY)
    .max_height(f64::INFINITY)
}

fn main() {
    App::new()
        .window("Contador", contador)
        .size(420.0, 320.0)
        .run();
}
