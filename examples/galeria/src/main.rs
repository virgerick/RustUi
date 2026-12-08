//! Galería de fotos: miniaturas recortadas (`scaled_to_fill`) en una cuadrícula y un
//! detalle que muestra la foto entera (`scaled_to_fit`). Las imágenes van embebidas
//! en el binario con `include_bytes!`.
use rustui::core::Interpolation;
use rustui::prelude::*;

struct Foto {
    titulo: &'static str,
    bytes: &'static [u8],
}

const FOTOS: &[Foto] = &[
    Foto {
        titulo: "Océano",
        bytes: include_bytes!("../assets/oceano.jpg"),
    },
    Foto {
        titulo: "Atardecer",
        bytes: include_bytes!("../assets/atardecer.jpg"),
    },
    Foto {
        titulo: "Bosque",
        bytes: include_bytes!("../assets/bosque.jpg"),
    },
    Foto {
        titulo: "Aurora",
        bytes: include_bytes!("../assets/aurora.jpg"),
    },
    Foto {
        titulo: "Mosaico",
        bytes: include_bytes!("../assets/mosaico.jpg"),
    },
];

const CORAZON: &[u8] = include_bytes!("../assets/corazon.png");

#[derive(Clone, PartialEq, Eq, Hash)]
enum Ruta {
    Foto(usize),
}

fn main() {
    App::new().window("Galería", raiz).size(520.0, 480.0).run();
}

fn raiz() -> impl View {
    let path = NavigationPath::new();
    NavigationStack::new(
        path,
        move || {
            ScrollView::new(
                LazyVGrid::new(
                    vec![GridItem::adaptive(140.0)],
                    || (0..FOTOS.len()).collect(),
                    |i| *i,
                    move |i| {
                        Button::with_label(miniatura(i), move || path.push(Ruta::Foto(i)))
                            .style(ButtonStyle::Plain)
                    },
                )
                .spacing(12.0)
                .padding(16),
            )
            .navigation_title("Galería")
        },
        |Ruta::Foto(i)| detalle(i),
    )
}

fn miniatura(i: usize) -> impl View {
    let foto = &FOTOS[i];
    VStack::new((
        Image::bytes(foto.bytes)
            .scaled_to_fill()
            .corner_radius(10.0)
            .label(foto.titulo)
            .frame()
            .height(100.0),
        Text::new(foto.titulo).font(Font::caption()),
    ))
    .spacing(4.0)
}

fn detalle(i: usize) -> impl View {
    let foto = &FOTOS[i];
    let favorita = state(false);
    VStack::new((
        Image::bytes(foto.bytes)
            .scaled_to_fit()
            .corner_radius(12.0)
            .label(foto.titulo),
        HStack::new((
            // Pixel art de 16×16 ampliado sin suavizar.
            when(
                move || favorita.get(),
                || {
                    Image::bytes(CORAZON)
                        .resizable()
                        .interpolation(Interpolation::None)
                        .decorative()
                        .frame()
                        .size(24.0, 24.0)
                },
            ),
            Button::new(
                move || {
                    if favorita.get() {
                        "Quitar de favoritas"
                    } else {
                        "Marcar favorita"
                    }
                    .to_string()
                },
                move || favorita.update(|f| *f = !*f),
            )
            .style(ButtonStyle::Bordered),
        ))
        .spacing(10.0),
    ))
    .spacing(12.0)
    .padding(16)
    .navigation_title(foto.titulo)
}
