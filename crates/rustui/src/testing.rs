//! Utilidades de prueba: renderizar vistas a imagen sin ventana y comparar contra
//! capturas guardadas (snapshot tests).
//!
//! ```ignore
//! #[test]
//! fn tarjeta_se_ve_bien() {
//!     let img = rustui::testing::render(tarjeta(), Snapshot::new(320.0, 200.0));
//!     rustui::testing::assert_snapshot("tarjeta", &img);
//! }
//! ```
//!
//! La primera vez se guarda `tests/snapshots/tarjeta.png` (revísala y súbela al
//! repositorio). Luego cada ejecución compara contra ella; si difiere, falla y deja la
//! imagen real y una de diferencias en `target/rustui-snapshots/`. Para aceptar cambios
//! intencionales: `RUSTUI_UPDATE_SNAPSHOTS=1 cargo test`.

use std::path::PathBuf;
use std::sync::Mutex;

use rustui_core::{ColorScheme, Theme, Ui, View};
use rustui_render::kurbo::Size;
use rustui_render::{Bitmap, OffscreenRenderer};

/// Opciones de renderizado de una captura.
#[derive(Clone, Copy, Debug)]
pub struct Snapshot {
    pub width: f64,
    pub height: f64,
    /// Factor de escala (DPI): 2.0 = píxeles dobles.
    pub scale: f64,
    pub scheme: ColorScheme,
}

impl Snapshot {
    /// Tamaño lógico, escala 1, tema claro.
    pub fn new(width: f64, height: f64) -> Self {
        Self {
            width,
            height,
            scale: 1.0,
            scheme: ColorScheme::Light,
        }
    }

    pub fn scale(mut self, scale: f64) -> Self {
        self.scale = scale;
        self
    }

    pub fn dark(mut self) -> Self {
        self.scheme = ColorScheme::Dark;
        self
    }
}

/// Renderizador compartido. Es un `static` (nunca se destruye): wgpu usa thread-locals
/// en sus destructores, que no se pueden tocar mientras termina un hilo de prueba.
static RENDERER: Mutex<Option<OffscreenRenderer>> = Mutex::new(None);

/// Ejecuta `f` con el renderizador compartido (se crea la primera vez).
fn with_renderer<R>(f: impl FnOnce(&mut OffscreenRenderer) -> R) -> R {
    let mut r = RENDERER.lock().unwrap_or_else(|e| e.into_inner());
    let renderer = r.get_or_insert_with(|| {
        OffscreenRenderer::new().unwrap_or_else(|e| {
            panic!(
                "rustui::testing necesita una GPU (o un Vulkan por software como \
                 lavapipe) para renderizar: {e}"
            )
        })
    });
    f(renderer)
}

/// Construye `view`, lo distribuye y lo renderiza a imagen.
pub fn render(view: impl View, options: Snapshot) -> Bitmap {
    let mut ui = Ui::new(view, Theme::for_scheme(options.scheme));
    ui.set_size(Size::new(options.width, options.height));
    render_ui(&mut ui, options.scale)
}

/// Renderiza un `Ui` ya existente (p. ej. después de simular clics).
pub fn render_ui(ui: &mut Ui, scale: f64) -> Bitmap {
    with_renderer(|r| ui.render_image(r, scale)).expect("error al renderizar")
}

/// Diferencia por canal que se considera igual (antialiasing entre GPUs).
const TOLERANCE: u8 = 3;
/// Proporción de píxeles distintos que se acepta.
const MAX_RATIO: f64 = 0.002;

fn manifest_dir() -> PathBuf {
    std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Compara `image` con `tests/snapshots/<name>.png` del crate que ejecuta la prueba.
/// Si no existe (o con `RUSTUI_UPDATE_SNAPSHOTS=1`) la guarda y pasa.
#[track_caller]
pub fn assert_snapshot(name: &str, image: &Bitmap) {
    let root = manifest_dir();
    let path = root.join("tests/snapshots").join(format!("{name}.png"));
    let update = std::env::var_os("RUSTUI_UPDATE_SNAPSHOTS").is_some();
    if update || !path.exists() {
        image
            .save_png(&path)
            .expect("no se pudo guardar la captura");
        eprintln!("rustui: captura guardada en {}", path.display());
        return;
    }
    let expected = Bitmap::load_png(&path)
        .unwrap_or_else(|e| panic!("no se pudo leer {}: {e}", path.display()));
    let out = target_dir(&root).join("rustui-snapshots");
    let actual = out.join(format!("{name}.actual.png"));
    match image.diff(&expected, TOLERANCE) {
        None => {
            let _ = image.save_png(&actual);
            panic!(
                "la captura `{name}` cambió de tamaño: {}×{} (esperado {}×{}). \
                 Imagen real: {}",
                image.width,
                image.height,
                expected.width,
                expected.height,
                actual.display()
            );
        }
        Some(d) if d.ratio() > MAX_RATIO => {
            let diff = out.join(format!("{name}.diff.png"));
            let _ = image.save_png(&actual);
            let _ = d.visual.save_png(&diff);
            panic!(
                "la captura `{name}` difiere en {} de {} píxeles ({:.2} %, máx. Δ {}).\n  \
                 esperada: {}\n  real:     {}\n  diferencias: {}\n\
                 Si el cambio es intencional: RUSTUI_UPDATE_SNAPSHOTS=1 cargo test",
                d.differing,
                d.total,
                d.ratio() * 100.0,
                d.max_delta,
                path.display(),
                actual.display(),
                diff.display()
            );
        }
        Some(_) => {}
    }
}

/// `target/` del workspace (o `CARGO_TARGET_DIR`).
fn target_dir(manifest: &std::path::Path) -> PathBuf {
    if let Some(t) = std::env::var_os("CARGO_TARGET_DIR") {
        return PathBuf::from(t);
    }
    manifest
        .ancestors()
        .find(|d| d.join("target").is_dir())
        .map_or_else(|| manifest.join("target"), |d| d.join("target"))
}
