//! Mapas de bits RGBA8 en memoria: PNG y comparación con tolerancia (snapshot tests).

use std::io;
use std::path::Path;

/// Imagen RGBA de 8 bits por canal, filas de arriba abajo.
#[derive(Clone, PartialEq, Eq)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for Bitmap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Bitmap({}×{})", self.width, self.height)
    }
}

/// Resultado de comparar dos imágenes.
#[derive(Clone, Debug)]
pub struct Diff {
    /// Píxeles cuya diferencia en algún canal supera la tolerancia.
    pub differing: usize,
    pub total: usize,
    /// Mayor diferencia en un canal (0–255).
    pub max_delta: u8,
    /// Imagen que marca en rojo los píxeles distintos sobre la esperada atenuada.
    pub visual: Bitmap,
}

impl Diff {
    pub fn ratio(&self) -> f64 {
        self.differing as f64 / self.total.max(1) as f64
    }
}

impl Bitmap {
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Self {
        assert_eq!(
            pixels.len(),
            (width * height * 4) as usize,
            "tamaño de píxeles"
        );
        Self {
            width,
            height,
            pixels,
        }
    }

    /// Color RGBA del píxel `(x, y)`.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        self.pixels[i..i + 4].try_into().unwrap()
    }

    /// Guarda como PNG (crea las carpetas que falten).
    pub fn save_png(&self, path: impl AsRef<Path>) -> io::Result<()> {
        if let Some(dir) = path.as_ref().parent() {
            std::fs::create_dir_all(dir)?;
        }
        image::save_buffer_with_format(
            path,
            &self.pixels,
            self.width,
            self.height,
            image::ExtendedColorType::Rgba8,
            image::ImageFormat::Png,
        )
        .map_err(io::Error::other)
    }

    /// Lee un PNG (alias de [`Bitmap::load`], para las capturas).
    pub fn load_png(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::load(path)
    }

    /// Lee y decodifica un archivo PNG, JPEG, WebP o GIF (primer cuadro).
    pub fn load(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::decode(&std::fs::read(path)?)
    }

    /// Decodifica bytes PNG, JPEG, WebP o GIF; el formato se detecta por el contenido.
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let img = image::load_from_memory(bytes)
            .map_err(io::Error::other)?
            .into_rgba8();
        let (width, height) = img.dimensions();
        Ok(Self::new(width, height, img.into_raw()))
    }

    /// Convierte a la imagen que dibuja vello (alfa no premultiplicado).
    pub fn into_image_data(self) -> vello::peniko::ImageData {
        vello::peniko::ImageData {
            data: vello::peniko::Blob::new(std::sync::Arc::new(self.pixels)),
            format: vello::peniko::ImageFormat::Rgba8,
            alpha_type: vello::peniko::ImageAlphaType::Alpha,
            width: self.width,
            height: self.height,
        }
    }

    /// Compara con `expected`; un píxel difiere si algún canal se aleja más de
    /// `tolerance`. `None` si los tamaños no coinciden.
    pub fn diff(&self, expected: &Bitmap, tolerance: u8) -> Option<Diff> {
        if (self.width, self.height) != (expected.width, expected.height) {
            return None;
        }
        let mut differing = 0;
        let mut max_delta = 0;
        let mut visual = Vec::with_capacity(self.pixels.len());
        let (actual, _) = self.pixels.as_chunks::<4>();
        let (wanted, _) = expected.pixels.as_chunks::<4>();
        for (a, e) in actual.iter().zip(wanted) {
            let d = a
                .iter()
                .zip(e)
                .map(|(x, y)| x.abs_diff(*y))
                .max()
                .unwrap_or(0);
            max_delta = max_delta.max(d);
            if d > tolerance {
                differing += 1;
                visual.extend_from_slice(&[255, 0, 0, 255]);
            } else {
                // La esperada, atenuada para que resalte lo distinto.
                visual.extend(e[..3].iter().map(|c| 160 + c / 3));
                visual.push(255);
            }
        }
        Some(Diff {
            differing,
            total: (self.width * self.height) as usize,
            max_delta,
            visual: Bitmap::new(self.width, self.height, visual),
        })
    }
}
