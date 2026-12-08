//! Previews: vistas registradas con `#[preview]` que se pueden ver aisladas.
//!
//! - `RUSTUI_PREVIEW=1 cargo run` abre el navegador de previews en lugar de la app
//!   (`App::run` lo detecta). `RUSTUI_PREVIEW=texto` abre la primera cuyo nombre o
//!   módulo contenga `texto`.
//! - [`check_all`] construye y distribuye cada preview sin ventana: una prueba de humo
//!   que se puede llamar desde `#[test]`.

use rustui_core::{
    AnyView, Button, ButtonStyle, Color, Divider, Font, ForEach, HStack, Insets, ScrollView, Text,
    Theme, Ui, VStack, View, ViewExt, dyn_view,
};
use rustui_reactive::state;
use rustui_render::kurbo::Size;
use rustui_shell::WindowConfig;

/// Una vista registrada con `#[preview]`.
pub struct Preview {
    /// Título legible (el argumento de `#[preview("…")]` o el nombre de la función).
    pub title: &'static str,
    /// Nombre de la función.
    pub name: &'static str,
    pub module: &'static str,
    pub file: &'static str,
    pub line: u32,
    pub build: fn() -> AnyView,
}

inventory::collect!(Preview);

/// Todas las previews registradas, ordenadas por módulo y línea.
pub fn all() -> Vec<&'static Preview> {
    let mut v: Vec<&'static Preview> = inventory::iter::<Preview>.into_iter().collect();
    v.sort_by_key(|p| (p.module, p.file, p.line));
    v
}

/// Primera preview cuyo nombre, título o módulo contiene `query`.
pub fn find(query: &str) -> Option<&'static Preview> {
    all()
        .into_iter()
        .find(|p| p.name.contains(query) || p.title.contains(query) || p.module.contains(query))
}

/// Construye y distribuye cada preview sin ventana (tema claro y oscuro, a 400×300).
/// Devuelve cuántas revisó. Hace panic, con el nombre de la preview, si alguna falla.
pub fn check_all() -> usize {
    let previews = all();
    for p in &previews {
        for theme in [Theme::light(), Theme::dark()] {
            let result = std::panic::catch_unwind(|| {
                let mut ui = Ui::new((p.build)(), theme);
                ui.set_size(Size::new(400.0, 300.0));
                ui.update();
                let mut scene = rustui_render::Scene::new();
                ui.paint(&mut scene, 1.0);
            });
            if let Err(e) = result {
                let msg = e
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| e.downcast_ref::<&str>().copied())
                    .unwrap_or("?");
                panic!(
                    "la preview `{}` ({}:{}) falló: {msg}",
                    p.name, p.file, p.line
                );
            }
        }
    }
    previews.len()
}

/// Abre el navegador de previews. `initial`: texto para elegir la primera seleccionada.
pub fn run(initial: Option<&str>) {
    let previews = all();
    let start = initial
        .and_then(|q| {
            previews
                .iter()
                .position(|p| p.name.contains(q) || p.title.contains(q) || p.module.contains(q))
        })
        .unwrap_or(0);
    let config = WindowConfig {
        title: "Previews".into(),
        size: (900.0, 620.0),
    };
    rustui_shell::run(config, move || browser(previews, start));
}

fn browser(previews: Vec<&'static Preview>, start: usize) -> impl View {
    if previews.is_empty() {
        return VStack::new((
            Text::new("No hay previews").font(Font::title2()),
            Text::new("Marca una función `fn() -> impl View` con #[preview].")
                .foreground(Color::SECONDARY),
        ))
        .spacing(8.0)
        .boxed();
    }
    let selected = state(start);
    let list = previews.clone();
    let sidebar = ScrollView::new(ForEach::new(
        move || (0..list.len()).collect(),
        |i| *i,
        move |i| {
            let p = previews[i];
            let fondo = dyn_view(move || {
                // La barra lateral es FILL: la fila elegida toma el fondo de la ventana.
                let color = if selected.get() == i {
                    Color::BACKGROUND
                } else {
                    Color::CLEAR
                };
                rustui_core::RoundedRectangle(6.0).fill(color)
            });
            Button::with_label(
                VStack::new((
                    Text::new(p.title).foreground(Color::PRIMARY),
                    Text::new(short_module(p.module))
                        .font(Font::caption())
                        .foreground(Color::SECONDARY),
                ))
                .alignment(rustui_core::HorizontalAlignment::Leading)
                .spacing(2.0)
                .padding(Insets::symmetric(6.0, 10.0))
                .fill_max(rustui_core::Alignment::LEADING)
                .background(fondo),
                move || selected.set(i),
            )
            .style(ButtonStyle::Plain)
        },
    ))
    .spacing(2.0);

    let all = all();
    let detail = dyn_view(move || {
        let p = all[selected.get().min(all.len() - 1)];
        VStack::new((
            Text::new(p.title).font(Font::headline()),
            Text::new(format!("{}::{} · {}:{}", p.module, p.name, p.file, p.line))
                .font(Font::caption())
                .foreground(Color::SECONDARY),
            Divider,
            (p.build)().fill_max(rustui_core::Alignment::CENTER),
        ))
        .spacing(6.0)
        .padding(16)
    });

    HStack::new((
        sidebar
            .padding(8)
            .frame()
            .width(240.0)
            .max_height(f64::INFINITY)
            .background(rustui_core::Rectangle().fill(Color::FILL)),
        Divider,
        detail,
    ))
    .spacing(0.0)
    .boxed()
}

/// `mi_app::vistas::tarjeta` → `vistas::tarjeta` (sin el crate).
fn short_module(module: &str) -> &str {
    module.split_once("::").map_or(module, |(_, rest)| rest)
}
