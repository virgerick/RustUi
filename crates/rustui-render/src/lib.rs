//! Capa de renderizado 2D de RustUi: escena vectorial (vello), texto (parley) y
//! presentación en una superficie de ventana (wgpu).

pub use parley;
pub use vello;
pub use vello::Scene;
pub use vello::kurbo;
pub use vello::peniko;

use parley::{FontContext, FontWeight, LayoutContext, PositionedLayoutItem, StyleProperty};
use vello::kurbo::Affine;
use vello::peniko::{Color, Fill};
use vello::util::{RenderContext, RenderSurface};
use vello::wgpu;
use vello::{AaConfig, Renderer, RendererOptions};

/// Layout de texto ya conformado (shaped). Se puede volver a cortar en líneas a distintos anchos.
pub type TextLayout = parley::Layout<()>;

/// Contextos de fuentes y de layout de texto, compartidos por toda la app.
pub struct TextSystem {
    font_cx: FontContext,
    layout_cx: LayoutContext<()>,
}

impl Default for TextSystem {
    fn default() -> Self {
        Self {
            font_cx: FontContext::new(),
            layout_cx: LayoutContext::new(),
        }
    }
}

impl TextSystem {
    /// Construye (conforma) un párrafo con tamaño y peso de fuente uniformes.
    pub fn build(&mut self, text: &str, size: f32, weight: f32) -> TextLayout {
        let mut builder = self
            .layout_cx
            .ranged_builder(&mut self.font_cx, text, 1.0, true);
        builder.push_default(StyleProperty::FontSize(size));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(weight)));
        builder.build(text)
    }
}

/// Dibuja un layout de texto ya cortado en líneas en `transform` con un color sólido.
pub fn draw_text(scene: &mut Scene, layout: &TextLayout, transform: Affine, color: Color) {
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(run) = item else {
                continue;
            };
            let font = run.run().font();
            let coords: Vec<i16> = run
                .run()
                .normalized_coords()
                .iter()
                .map(|c| c.to_bits())
                .collect();
            scene
                .draw_glyphs(font)
                .font_size(run.run().font_size())
                .normalized_coords(&coords)
                .transform(transform)
                .brush(color)
                .draw(
                    Fill::NonZero,
                    run.positioned_glyphs().map(|g| vello::Glyph {
                        id: g.id,
                        x: g.x,
                        y: g.y,
                    }),
                );
        }
    }
}

pub mod bitmap;
pub mod offscreen;

pub use bitmap::{Bitmap, Diff};
pub use offscreen::OffscreenRenderer;

/// Error al inicializar o usar la GPU.
pub type Error = vello::Error;

/// Renderizador GPU asociado a una superficie (ventana).
pub struct GpuRenderer<'w> {
    context: RenderContext,
    surface: RenderSurface<'w>,
    renderer: Renderer,
}

impl<'w> GpuRenderer<'w> {
    /// Crea la superficie y el dispositivo para `target` (normalmente `Arc<Window>`).
    pub fn new(
        target: impl Into<wgpu::SurfaceTarget<'w>>,
        width: u32,
        height: u32,
    ) -> Result<Self, Error> {
        let mut context = RenderContext::new();
        let surface = pollster::block_on(context.create_surface(
            target,
            width.max(1),
            height.max(1),
            wgpu::PresentMode::AutoVsync,
        ))?;
        let device = &context.devices[surface.dev_id].device;
        let renderer = Renderer::new(
            device,
            RendererOptions {
                antialiasing_support: vello::AaSupport::area_only(),
                ..Default::default()
            },
        )?;
        Ok(Self {
            context,
            surface,
            renderer,
        })
    }

    /// Ajusta la superficie al nuevo tamaño en píxeles físicos.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.context
                .resize_surface(&mut self.surface, width, height);
        }
    }

    /// Renderiza `scene` y la presenta. `base` es el color de fondo.
    pub fn render(&mut self, scene: &Scene, base: Color) -> Result<(), Error> {
        let handle = &self.context.devices[self.surface.dev_id];
        let (width, height) = (self.surface.config.width, self.surface.config.height);
        self.renderer.render_to_texture(
            &handle.device,
            &handle.queue,
            scene,
            &self.surface.target_view,
            &vello::RenderParams {
                base_color: base,
                width,
                height,
                antialiasing_method: AaConfig::Area,
            },
        )?;

        let frame = match self.surface.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.context.configure_surface(&self.surface);
                return Ok(());
            }
            _ => return Ok(()), // ventana oculta o timeout: se omite el cuadro
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = handle
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("rustui blit"),
            });
        self.surface.blitter.copy(
            &handle.device,
            &mut encoder,
            &self.surface.target_view,
            &view,
        );
        handle.queue.submit([encoder.finish()]);
        handle.queue.present(frame);
        Ok(())
    }
}
