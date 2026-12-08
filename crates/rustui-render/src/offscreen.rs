//! Renderizado sin ventana: la misma escena y el mismo renderer GPU que la app, pero a
//! una textura en memoria cuyos píxeles se leen de vuelta (capturas, pruebas, previews).

use vello::util::RenderContext;
use vello::wgpu;
use vello::{AaConfig, Renderer, RendererOptions, Scene};

use crate::bitmap::Bitmap;
use crate::{Color, Error};

/// Renderizador a imagen. Crearlo es caro (inicializa la GPU): reutilízalo.
pub struct OffscreenRenderer {
    context: RenderContext,
    dev_id: usize,
    renderer: Renderer,
}

impl OffscreenRenderer {
    /// Inicializa un dispositivo GPU sin superficie. Falla si no hay adaptador (en CI
    /// sin GPU sirve un Vulkan por software como lavapipe).
    pub fn new() -> Result<Self, Error> {
        let mut context = RenderContext::new();
        let dev_id = pollster::block_on(context.device(None)).ok_or(Error::NoCompatibleDevice)?;
        let device = &context.devices[dev_id].device;
        let renderer = Renderer::new(
            device,
            RendererOptions {
                antialiasing_support: vello::AaSupport::area_only(),
                ..Default::default()
            },
        )?;
        Ok(Self {
            context,
            dev_id,
            renderer,
        })
    }

    /// Renderiza `scene` a una imagen de `width`×`height` píxeles sobre `base`.
    pub fn render(
        &mut self,
        scene: &Scene,
        width: u32,
        height: u32,
        base: Color,
    ) -> Result<Bitmap, Error> {
        let (width, height) = (width.max(1), height.max(1));
        let handle = &self.context.devices[self.dev_id];
        let (device, queue) = (&handle.device, &handle.queue);
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rustui offscreen"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.renderer.render_to_texture(
            device,
            queue,
            scene,
            &view,
            &vello::RenderParams {
                base_color: base,
                width,
                height,
                antialiasing_method: AaConfig::Area,
            },
        )?;

        // Las filas del búfer deben estar alineadas a 256 bytes.
        let row = width * 4;
        let padded =
            row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rustui readback"),
            size: (padded * height) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("rustui readback"),
        });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: None,
                },
            },
            size,
        );
        queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|_| Error::NoCompatibleDevice)?;
        let data = slice
            .get_mapped_range()
            .map_err(|_| Error::NoCompatibleDevice)?;
        let mut pixels = Vec::with_capacity((row * height) as usize);
        for y in 0..height as usize {
            let start = y * padded as usize;
            pixels.extend_from_slice(&data[start..start + row as usize]);
        }
        drop(data);
        buffer.unmap();
        Ok(Bitmap::new(width, height, pixels))
    }
}
