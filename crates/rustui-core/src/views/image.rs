//! `Image`: muestra un mapa de bits (PNG, JPEG, WebP o GIF) desde un archivo, desde
//! bytes embebidos con `include_bytes!` o desde un [`Bitmap`] ya decodificado.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use rustui_render::Bitmap;
use rustui_render::kurbo::{Affine, Line, Rect, RoundedRect, Size, Stroke};
use rustui_render::peniko::{Fill, ImageBrush, ImageData, ImageQuality};

use crate::style::Color;
use crate::view::View;
use crate::widget::{BuildCx, LayoutCx, NodeId, PaintCx, Proposal, Widget};

/// Cómo se ajusta una imagen redimensionable al espacio que recibe.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContentMode {
    /// Estira cada eje por separado hasta llenar el espacio (deforma).
    #[default]
    Stretch,
    /// Escala sin deformar hasta que cabe entera; puede sobrar espacio.
    Fit,
    /// Escala sin deformar hasta cubrir todo el espacio; lo que sobra se recorta.
    Fill,
}

/// Calidad del escalado.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Interpolation {
    /// Píxeles duros (pixel art, íconos pequeños ampliados).
    None,
    /// Bilineal.
    #[default]
    Medium,
    /// Bicúbica.
    High,
}

#[derive(Clone)]
enum Source {
    File(PathBuf),
    Bytes(&'static [u8]),
    Bitmap(Rc<Bitmap>),
}

/// Resultado de cargar una imagen: los píxeles listos para vello o el error.
type Loaded = Rc<Result<ImageData, String>>;

thread_local! {
    /// Imágenes ya decodificadas: reconstruir una vista no vuelve a leer el archivo.
    static CACHE: RefCell<HashMap<CacheKey, Loaded>> = RefCell::new(HashMap::new());
}

#[derive(Hash, PartialEq, Eq)]
enum CacheKey {
    File(PathBuf),
    Bytes(usize, usize),
}

/// Olvida las imágenes en caché (p. ej. si un archivo cambió en disco).
pub fn clear_image_cache() {
    CACHE.with(|c| c.borrow_mut().clear());
}

fn load(source: &Source) -> Loaded {
    let (key, decode): (CacheKey, Box<dyn FnOnce() -> std::io::Result<Bitmap>>) = match source {
        Source::Bitmap(b) => return Rc::new(Ok((**b).clone().into_image_data())),
        Source::File(path) => (CacheKey::File(path.clone()), {
            let path = path.clone();
            Box::new(move || Bitmap::load(path))
        }),
        Source::Bytes(bytes) => (
            CacheKey::Bytes(bytes.as_ptr() as usize, bytes.len()),
            Box::new(move || Bitmap::decode(bytes)),
        ),
    };
    CACHE.with(|c| {
        c.borrow_mut()
            .entry(key)
            .or_insert_with(|| {
                Rc::new(decode().map(Bitmap::into_image_data).map_err(|e| {
                    let what = match source {
                        Source::File(p) => p.display().to_string(),
                        _ => "bytes embebidos".to_string(),
                    };
                    let msg = format!("no se pudo cargar la imagen ({what}): {e}");
                    eprintln!("rustui: {msg}");
                    msg
                }))
            })
            .clone()
    })
}

/// Imagen de mapa de bits. Por defecto ocupa su tamaño natural (1 píxel = 1 punto);
/// con [`Image::resizable`] toma el espacio propuesto.
///
/// ```ignore
/// Image::bytes(include_bytes!("../assets/logo.png"))
///     .resizable()
///     .scaled_to_fit()
///     .frame().size(120.0, 120.0)
/// ```
///
/// Si la imagen no se puede cargar se muestra un recuadro de reemplazo y se informa
/// el error por stderr una sola vez.
#[derive(Clone)]
pub struct Image {
    source: Source,
    resizable: bool,
    mode: ContentMode,
    interpolation: Interpolation,
    label: Option<String>,
    decorative: bool,
    corner_radius: f64,
}

impl Image {
    fn with(source: Source) -> Self {
        Self {
            source,
            resizable: false,
            mode: ContentMode::Stretch,
            interpolation: Interpolation::Medium,
            label: None,
            decorative: false,
            corner_radius: 0.0,
        }
    }

    /// Lee un archivo (relativo al directorio de trabajo). Se decodifica una vez.
    pub fn file(path: impl AsRef<Path>) -> Self {
        Self::with(Source::File(path.as_ref().to_path_buf()))
    }

    /// Bytes embebidos en el binario: `Image::bytes(include_bytes!("logo.png"))`.
    pub fn bytes(bytes: &'static [u8]) -> Self {
        Self::with(Source::Bytes(bytes))
    }

    /// Un mapa de bits ya en memoria (generado o descargado).
    pub fn bitmap(bitmap: Bitmap) -> Self {
        Self::with(Source::Bitmap(Rc::new(bitmap)))
    }

    /// Toma el tamaño que se le propone en lugar del natural.
    pub fn resizable(mut self) -> Self {
        self.resizable = true;
        self
    }

    /// Redimensionable y sin deformar: cabe entera (ver [`ContentMode::Fit`]).
    pub fn scaled_to_fit(mut self) -> Self {
        self.resizable = true;
        self.mode = ContentMode::Fit;
        self
    }

    /// Redimensionable y sin deformar: cubre todo y recorta (ver [`ContentMode::Fill`]).
    pub fn scaled_to_fill(mut self) -> Self {
        self.resizable = true;
        self.mode = ContentMode::Fill;
        self
    }

    pub fn content_mode(mut self, mode: ContentMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn interpolation(mut self, interpolation: Interpolation) -> Self {
        self.interpolation = interpolation;
        self
    }

    /// Recorta las esquinas con este radio.
    pub fn corner_radius(mut self, radius: f64) -> Self {
        self.corner_radius = radius;
        self
    }

    /// Descripción para lectores de pantalla.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Imagen decorativa: los lectores de pantalla la ignoran.
    pub fn decorative(mut self) -> Self {
        self.decorative = true;
        self
    }
}

impl View for Image {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let loaded = load(&self.source);
        cx.add(
            ImageWidget {
                loaded,
                resizable: self.resizable,
                mode: self.mode,
                interpolation: self.interpolation,
                label: self.label,
                decorative: self.decorative,
                corner_radius: self.corner_radius,
            },
            vec![],
        )
    }
}

/// Tamaño del recuadro que reemplaza a una imagen que no cargó.
const PLACEHOLDER: Size = Size::new(32.0, 32.0);

struct ImageWidget {
    loaded: Loaded,
    resizable: bool,
    mode: ContentMode,
    interpolation: Interpolation,
    label: Option<String>,
    decorative: bool,
    corner_radius: f64,
}

impl ImageWidget {
    fn natural(&self) -> Size {
        match &*self.loaded {
            Ok(img) => Size::new(img.width as f64, img.height as f64),
            Err(_) => PLACEHOLDER,
        }
    }
}

/// Tamaño que ocupa una imagen de tamaño natural `n` ante `proposal`.
fn fitted_size(n: Size, resizable: bool, mode: ContentMode, proposal: Proposal) -> Size {
    if !resizable || n.is_zero_area() {
        return n;
    }
    match (mode, proposal.width, proposal.height) {
        (ContentMode::Stretch, w, h) => Size::new(w.unwrap_or(n.width), h.unwrap_or(n.height)),
        // Con un solo eje propuesto, el otro sigue la proporción.
        (_, Some(w), None) if w.is_finite() => Size::new(w, w * n.height / n.width),
        (_, None, Some(h)) if h.is_finite() => Size::new(h * n.width / n.height, h),
        (ContentMode::Fit, Some(w), Some(h)) => {
            let s = scale_fit(n, Size::new(w, h));
            if s.is_finite() {
                Size::new(n.width * s, n.height * s)
            } else {
                n
            }
        }
        // Fill ocupa exactamente lo propuesto (y recorta al pintar).
        (ContentMode::Fill, Some(w), Some(h)) if w.is_finite() && h.is_finite() => Size::new(w, h),
        _ => n,
    }
}

/// Escala uniforme para que `n` quepa en `room` (ignora ejes infinitos).
fn scale_fit(n: Size, room: Size) -> f64 {
    let sx = room.width / n.width;
    let sy = room.height / n.height;
    match (sx.is_finite(), sy.is_finite()) {
        (true, true) => sx.min(sy),
        (true, false) => sx,
        (false, true) => sy,
        (false, false) => f64::INFINITY,
    }
}

impl Widget for ImageWidget {
    fn measure(&mut self, _cx: &mut LayoutCx, proposal: Proposal) -> Size {
        fitted_size(self.natural(), self.resizable, self.mode, proposal)
    }

    fn paint(&mut self, cx: &mut PaintCx, rect: Rect) {
        let t = cx.transform;
        let clip = RoundedRect::from_rect(rect, self.corner_radius);
        let Ok(img) = &*self.loaded else {
            // Recuadro de reemplazo con una cruz.
            let fill = Color::FILL.resolve(cx.theme);
            let line = Color::SECONDARY.resolve(cx.theme);
            cx.scene.fill(Fill::NonZero, t, fill, None, &clip);
            let r = rect.inset(-rect.width().min(rect.height()) * 0.3);
            let stroke = Stroke::new(1.5);
            for l in [
                Line::new((r.x0, r.y0), (r.x1, r.y1)),
                Line::new((r.x1, r.y0), (r.x0, r.y1)),
            ] {
                cx.scene.stroke(&stroke, t, line, None, &l);
            }
            return;
        };
        let n = Size::new(img.width as f64, img.height as f64);
        if n.is_zero_area() || rect.is_zero_area() {
            return;
        }
        let (sx, sy) = match self.mode {
            ContentMode::Stretch => (rect.width() / n.width, rect.height() / n.height),
            ContentMode::Fit => {
                let s = scale_fit(n, rect.size());
                (s, s)
            }
            ContentMode::Fill => {
                let s = (rect.width() / n.width).max(rect.height() / n.height);
                (s, s)
            }
        };
        let (w, h) = (n.width * sx, n.height * sy);
        let origin = (
            rect.x0 + (rect.width() - w) / 2.0,
            rect.y0 + (rect.height() - h) / 2.0,
        );
        let quality = match self.interpolation {
            Interpolation::None => ImageQuality::Low,
            Interpolation::Medium => ImageQuality::Medium,
            Interpolation::High => ImageQuality::High,
        };
        let brush = ImageBrush::new(img.clone()).with_quality(quality);
        let image_t = t * Affine::translate(origin) * Affine::scale_non_uniform(sx, sy);
        let clipped = self.mode == ContentMode::Fill || self.corner_radius > 0.0;
        if clipped {
            cx.scene.push_clip_layer(Fill::NonZero, t, &clip);
        }
        cx.scene.draw_image(&brush, image_t);
        if clipped {
            cx.scene.pop_layer();
        }
    }

    fn a11y_role(&self) -> Option<accesskit::Role> {
        (!self.decorative).then_some(accesskit::Role::Image)
    }

    fn a11y_props(&self, node: &mut accesskit::Node) {
        if let Some(label) = &self.label {
            node.set_label(label.as_str());
        }
    }

    fn debug_name(&self) -> &'static str {
        "Image"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: Size = Size::new(200.0, 100.0);

    fn p(w: Option<f64>, h: Option<f64>) -> Proposal {
        Proposal::new(w, h)
    }

    #[test]
    fn fixed_size_ignores_proposal() {
        let s = fitted_size(N, false, ContentMode::Fit, p(Some(50.0), Some(50.0)));
        assert_eq!(s, N);
    }

    #[test]
    fn fit_keeps_aspect_ratio() {
        let s = fitted_size(N, true, ContentMode::Fit, p(Some(100.0), Some(100.0)));
        assert_eq!(s, Size::new(100.0, 50.0));
        let s = fitted_size(N, true, ContentMode::Fit, p(None, Some(50.0)));
        assert_eq!(s, Size::new(100.0, 50.0));
        let s = fitted_size(
            N,
            true,
            ContentMode::Fit,
            p(Some(400.0), Some(f64::INFINITY)),
        );
        assert_eq!(s, Size::new(400.0, 200.0));
    }

    #[test]
    fn fill_and_stretch_take_the_proposal() {
        let s = fitted_size(N, true, ContentMode::Fill, p(Some(80.0), Some(80.0)));
        assert_eq!(s, Size::new(80.0, 80.0));
        let s = fitted_size(N, true, ContentMode::Stretch, p(Some(80.0), None));
        assert_eq!(s, Size::new(80.0, 100.0));
    }
}
