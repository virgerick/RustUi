//! Demo de animaciones: explícitas (`with_animation`), implícitas (`.animation`) y
//! transiciones de entrada/salida (`.transition`).
use rustui::prelude::*;

fn main() {
    App::new()
        .window("Animaciones", raiz)
        .size(420.0, 480.0)
        .run();
}

fn raiz() -> impl View {
    let abierto = state(false);
    let ancho = state(80.0);
    let items = state(vec![1u32, 2, 3]);
    let siguiente = state(4u32);

    VStack::new((
        Text::new("Animaciones").font(Font::title()),
        // Implícita: la barra se anima sola cada vez que cambia `ancho`.
        HStack::new((
            dyn_view(move || {
                RoundedRectangle(6.0)
                    .fill(Color::ACCENT)
                    .frame()
                    .size(ancho.get(), 24.0)
            }),
            Spacer::new(),
        ))
        .animation(Animation::bouncy()),
        HStack::new((
            Button::new("Más ancho", move || {
                ancho.update(|w| *w = (*w + 80.0f64).min(320.0))
            }),
            Button::new("Más angosto", move || {
                ancho.update(|w| *w = (*w - 80.0f64).max(40.0))
            }),
        ))
        .spacing(8.0),
        Divider,
        // Explícita + transición.
        Button::new("Mostrar / ocultar", move || {
            with_animation(Animation::smooth(), || abierto.update(|a| *a = !*a))
        }),
        when(
            move || abierto.get(),
            || {
                Text::new("¡Hola! Entro con escala y fundido.")
                    .padding(12)
                    .background(RoundedRectangle(10.0).fill(Color::FILL))
                    .transition(Transition::scale(0.6))
            },
        ),
        Divider,
        HStack::new((
            Button::new("Agregar", move || {
                let n = siguiente.get();
                siguiente.set(n + 1);
                with_animation(Animation::snappy(), || items.update(|v| v.insert(0, n)));
            }),
            Button::new("Quitar", move || {
                with_animation(Animation::snappy(), || {
                    items.update(|v| {
                        v.pop();
                    })
                })
            }),
        ))
        .spacing(8.0),
        ForEach::new(
            move || items.get(),
            |n| *n,
            |n| {
                Text::new(format!("Elemento {n}"))
                    .padding(8)
                    .frame()
                    .max_width(f64::INFINITY)
                    .background(RoundedRectangle(8.0).fill(Color::FILL))
                    .transition(
                        Transition::move_edge(Edge::Leading).combined(Transition::opacity()),
                    )
            },
        ),
        Spacer::new(),
    ))
    .spacing(10.0)
    .padding(20)
}
