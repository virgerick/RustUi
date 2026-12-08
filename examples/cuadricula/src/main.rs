//! Demo de cuadrículas: `Grid` (formulario alineado) y `LazyVGrid` adaptativa con 2 000
//! mosaicos (solo se construyen los visibles).
use rustui::prelude::*;

fn main() {
    App::new()
        .window("Cuadrícula", raiz)
        .size(520.0, 560.0)
        .run();
}

/// Datos del formulario: `#[derive(Observable)]` da una señal por campo.
#[derive(Clone, Observable)]
struct Formulario {
    nombre: String,
    correo: String,
    avisos: bool,
}

fn raiz() -> impl View {
    let form = Formulario {
        nombre: "Ana".into(),
        correo: String::new(),
        avisos: true,
    }
    .observe();
    VStack::new((
        Grid::new((
            GridRow::new((
                Text::new("Nombre"),
                TextField::new("Tu nombre", form.nombre),
            )),
            GridRow::new((
                Text::new("Correo electrónico"),
                TextField::new("nombre@ejemplo.com", form.correo),
            )),
            Divider,
            GridRow::new((
                Text::new("Avisos"),
                Toggle::new("Recibir avisos", form.avisos),
            )),
        ))
        .alignment(Alignment::LEADING)
        .vertical_spacing(10.0),
        Divider,
        ScrollView::new(
            LazyVGrid::new(
                vec![GridItem::adaptive(80.0)],
                || (0..2000u32).collect(),
                |i| *i,
                mosaico,
            )
            .spacing(8.0),
        ),
    ))
    .spacing(14.0)
    .padding(16)
}

fn mosaico(i: u32) -> impl View {
    let tono = (i * 37 % 255) as u8;
    ZStack::new((
        RoundedRectangle(10.0).fill(Color::rgb8(tono, 120, 255 - tono)),
        Text::new(format!("{i}"))
            .foreground(Color::WHITE)
            .font(Font::headline()),
    ))
    .frame()
    .height(70.0)
}
