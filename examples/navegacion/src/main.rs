//! Demo de navegación: pila con barra y botón Atrás, hoja modal y alerta.
use rustui::prelude::*;

#[derive(Clone, PartialEq, Eq, Hash)]
enum Ruta {
    Fruta(usize),
}

const FRUTAS: [(&str, &str); 4] = [
    ("Manzana", "Crujiente y dulce; hay cientos de variedades."),
    ("Mango", "Tropical, jugoso y muy aromático."),
    ("Kiwi", "Ácido, verde por dentro y lleno de vitamina C."),
    ("Pera", "Suave y granulosa; madura mejor fuera del árbol."),
];

fn main() {
    App::new()
        .window("Navegación", raiz)
        .size(420.0, 480.0)
        .run();
}

fn raiz() -> impl View {
    let path = NavigationPath::new();
    let ajustes = state(false);
    let favoritas = state(Vec::<usize>::new());
    NavigationStack::new(
        path,
        move || {
            VStack::new((
                ForEach::new(
                    || (0..FRUTAS.len()).collect(),
                    |i| *i,
                    move |i| NavigationLink::new(FRUTAS[i].0, path, Ruta::Fruta(i)),
                ),
                Spacer::new(),
                Text::new(move || format!("Favoritas: {}", favoritas.with(Vec::len)))
                    .foreground(Color::SECONDARY),
                Button::new("Ajustes…", move || {
                    with_animation(Animation::smooth(), || ajustes.set(true))
                })
                .style(ButtonStyle::Bordered),
            ))
            .spacing(4.0)
            .padding(16)
            .navigation_title("Frutas")
            .sheet(ajustes, move || hoja_ajustes(ajustes, favoritas))
        },
        move |Ruta::Fruta(i)| detalle(i, favoritas),
    )
}

fn detalle(i: usize, favoritas: Signal<Vec<usize>>) -> impl View {
    let (nombre, texto) = FRUTAS[i];
    let es_favorita = move || favoritas.with(|f| f.contains(&i));
    VStack::new((
        Text::new(nombre).font(Font::large_title()),
        Text::new(texto),
        Button::new(
            move || {
                if es_favorita() {
                    "Quitar de favoritas"
                } else {
                    "Marcar favorita"
                }
                .to_string()
            },
            move || {
                favoritas.update(|f| match f.iter().position(|&x| x == i) {
                    Some(p) => {
                        f.remove(p);
                    }
                    None => f.push(i),
                })
            },
        ),
        Spacer::new(),
    ))
    .spacing(12.0)
    .padding(20)
    .navigation_title(nombre)
}

fn hoja_ajustes(abierta: Signal<bool>, favoritas: Signal<Vec<usize>>) -> impl View {
    let confirmar = state(false);
    VStack::new((
        Text::new("Ajustes").font(Font::title2()),
        Text::new("Esta hoja se cierra con Escape, tocando el fondo o con el botón.")
            .foreground(Color::SECONDARY),
        HStack::new((
            Button::new("Borrar favoritas", move || confirmar.set(true))
                .style(ButtonStyle::Bordered)
                .tint(Color::RED),
            Spacer::new(),
            Button::new("Listo", move || {
                with_animation(Animation::smooth(), || abierta.set(false))
            }),
        )),
    ))
    .spacing(12.0)
    .alert(
        confirmar,
        Alert::new("¿Borrar favoritas?")
            .message("Se quitarán todas las frutas marcadas.")
            .button("Cancelar", ButtonRole::Cancel, || {})
            .button("Borrar", ButtonRole::Destructive, move || {
                favoritas.set(vec![])
            }),
    )
}

// Previews: `RUSTUI_PREVIEW=1 cargo run -p navegacion`.

#[preview("Detalle de una fruta")]
fn preview_detalle() -> impl View {
    detalle(1, state(vec![]))
}

#[preview("Hoja de ajustes")]
fn preview_ajustes() -> impl View {
    hoja_ajustes(state(true), state(vec![0, 2]))
        .padding(20)
        .frame()
        .max_width(420.0)
}
