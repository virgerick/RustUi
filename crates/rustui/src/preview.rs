//! Previews: vistas registradas con `#[preview]` que se pueden ver aisladas.
//!
//! - `RUSTUI_PREVIEW=1 cargo run` abre el navegador de previews en lugar de la app
//!   (`App::run` lo detecta). `RUSTUI_PREVIEW=texto` abre la primera cuyo nombre o
//!   módulo contenga `texto`.
//! - [`check_all`] construye y distribuye cada preview sin ventana: una prueba de humo
//!   que se puede llamar desde `#[test]`.

use rustui_core::{
    AnyView, Button, ButtonStyle, Color, Divider, Font, ForEach, Insets, ScrollView, Text, Theme,
    Ui, VStack, View, ViewExt, dyn_view,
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
    let oscuro = state(false);
    let tamano = state(0usize);
    let detail = dyn_view(move || {
        let p = all[selected.get().min(all.len() - 1)];
        let scheme = if oscuro.get() {
            rustui_core::ColorScheme::Dark
        } else {
            rustui_core::ColorScheme::Light
        };
        let (_, size) = SIZES[tamano.get()];
        // La preview, con el tema elegido y su fondo, en el tamaño elegido.
        let lienzo = rustui_core::ZStack::new((
            rustui_core::Rectangle().fill(Color::BACKGROUND),
            (p.build)(),
        ))
        .color_scheme(scheme);
        let lienzo = match size {
            // Tamaño fijo: si no cabe, se desplaza (la cabecera queda fija).
            Some((w, h)) => ScrollView::new(
                lienzo
                    .frame()
                    .size(w, h)
                    .overlay(rustui_core::Rectangle().stroke(Color::SEPARATOR, 1.0)),
            )
            .boxed(),
            None => lienzo.fill_max(rustui_core::Alignment::CENTER).boxed(),
        };
        VStack::new((
            rustui_core::HStack::new((
                VStack::new((
                    Text::new(p.title).font(Font::headline()),
                    Text::new(format!("{}::{} · {}:{}", p.module, p.name, p.file, p.line))
                        .font(Font::caption())
                        .foreground(Color::SECONDARY),
                ))
                .alignment(rustui_core::HorizontalAlignment::Leading)
                .spacing(2.0),
                rustui_core::Spacer::new(),
                segmented(
                    vec!["Claro", "Oscuro"],
                    move || oscuro.get() as usize,
                    move |i| oscuro.set(i == 1),
                ),
                segmented(
                    SIZES.map(|(n, _)| n).to_vec(),
                    move || tamano.get(),
                    move |i| tamano.set(i),
                ),
            ))
            .spacing(12.0),
            Divider,
            lienzo.fill_max(rustui_core::Alignment::CENTER),
        ))
        .spacing(8.0)
        .padding(16)
    });

    rustui_core::NavigationSplitView::new(sidebar.padding(8), detail)
        .sidebar_width(240.0)
        .boxed()
}

/// `mi_app::vistas::tarjeta` → `vistas::tarjeta` (sin el crate).
fn short_module(module: &str) -> &str {
    module.split_once("::").map_or(module, |(_, rest)| rest)
}

/// Tamaños del lienzo: libre (todo el espacio) o fijos.
const SIZES: [(&str, Option<(f64, f64)>); 3] = [
    ("Libre", None),
    ("Teléfono", Some((390.0, 640.0))),
    ("Tableta", Some((768.0, 540.0))),
];

/// Control segmentado simple.
fn segmented(
    labels: Vec<&'static str>,
    current: impl Fn() -> usize + Clone + 'static,
    choose: impl Fn(usize) + Clone + 'static,
) -> impl View {
    let buttons: Vec<AnyView> = labels
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let (current, choose, current2) = (current.clone(), choose.clone(), current.clone());
            let fondo = dyn_view(move || {
                let color = if current() == i {
                    Color::BACKGROUND
                } else {
                    Color::CLEAR
                };
                rustui_core::RoundedRectangle(6.0).fill(color)
            });
            Button::with_label(
                Text::new(*label)
                    .font(Font::caption())
                    .foreground(Color::PRIMARY)
                    .padding(Insets::symmetric(4.0, 10.0))
                    .background(fondo),
                move || choose(i),
            )
            .style(ButtonStyle::Plain)
            .accessibility_role(rustui_core::accesskit::Role::RadioButton)
            .accessibility_selected(move || current2() == i)
            .boxed()
        })
        .collect();
    rustui_core::HStack::new(buttons)
        .spacing(2.0)
        .padding(2)
        .background(rustui_core::Capsule().fill(Color::FILL))
}

/// Renderiza cada preview a `dir/<nombre>.claro.png` y `dir/<nombre>.oscuro.png`
/// (`width`×`height` lógicos, escala 2). Devuelve las rutas escritas.
pub fn render_all(
    dir: impl AsRef<std::path::Path>,
    width: f64,
    height: f64,
) -> std::io::Result<Vec<std::path::PathBuf>> {
    let mut out = Vec::new();
    for p in all() {
        for (suffix, snap) in [
            (
                "claro",
                crate::testing::Snapshot::new(width, height).scale(2.0),
            ),
            (
                "oscuro",
                crate::testing::Snapshot::new(width, height)
                    .scale(2.0)
                    .dark(),
            ),
        ] {
            let img = crate::testing::render((p.build)(), snap);
            let path = dir.as_ref().join(format!("{}.{suffix}.png", p.name));
            img.save_png(&path)?;
            out.push(path);
        }
    }
    Ok(out)
}
