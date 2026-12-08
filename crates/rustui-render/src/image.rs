//! Imágenes RGBA8 en memoria: PNG y comparación con tolerancia (snapshot tests).

use std::io;
use std::path::Path;

/// Imagen RGBA de 8 bits por canal, filas de arriba abajo.
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Image({}×{})", self.width, self.height)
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
    pub visual: Image,
}

impl Diff {
    pub fn ratio(&self) -> f64 {
        self.differing as f64 / self.total.max(1) as f64
    }
}

impl Image {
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

    pub fn save_png(&self, path: impl AsRef<Path>) -> io::Result<()> {
        if let Some(dir) = path.as_ref().parent() {
            std::fs::create_dir_all(dir)?;
        }
        let file = io::BufWriter::new(std::fs::File::create(path)?);
        let mut enc = png::Encoder::new(file, self.width, self.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().map_err(io::Error::other)?;
        w.write_image_data(&self.pixels).map_err(io::Error::other)?;
        w.finish().map_err(io::Error::other)
    }

    pub fn load_png(path: impl AsRef<Path>) -> io::Result<Self> {
        let file = io::BufReader::new(std::fs::File::open(path)?);
        let mut dec = png::Decoder::new(file);
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
        let mut reader = dec.read_info().map_err(io::Error::other)?;
        let mut buf = vec![
            0;
            reader
                .output_buffer_size()
                .ok_or_else(|| io::Error::other("PNG demasiado grande"))?
        ];
        let info = reader.next_frame(&mut buf).map_err(io::Error::other)?;
        buf.truncate(info.buffer_size());
        let pixels = match info.color_type {
            png::ColorType::Rgba => buf,
            png::ColorType::GrayscaleAlpha => buf
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|&[l, a]| [l, l, l, a])
                .collect(),
            other => {
                return Err(io::Error::other(format!(
                    "formato PNG no soportado: {other:?}"
                )));
            }
        };
        Ok(Self::new(info.width, info.height, pixels))
    }

    /// Compara con `expected`; un píxel difiere si algún canal se aleja más de
    /// `tolerance`. `None` si los tamaños no coinciden.
    pub fn diff(&self, expected: &Image, tolerance: u8) -> Option<Diff> {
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
            visual: Image::new(self.width, self.height, visual),
        })
    }
}
