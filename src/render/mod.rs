//! Runs the render passes in order. `window.rs` and `headless.rs` decide where the result goes.

mod gpu;
mod mesh;
mod opaque;
mod shader;
mod window;

use anyhow::Result;

use crate::{sim::Snapshot, style::Style};
use gpu::Gpu;
use opaque::OpaquePass;

pub use gpu::create_instance;
pub use window::WindowRenderer;

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

pub struct Renderer {
    pub gpu: Gpu,
    opaque: OpaquePass,
    depth: Option<Depth>,
}

struct Depth {
    size: (u32, u32),
    view: wgpu::TextureView,
}

impl Renderer {
    pub fn new(
        instance: wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        output_format: wgpu::TextureFormat,
    ) -> Result<Self> {
        let gpu = pollster::block_on(Gpu::new(instance, surface))?;
        let opaque = OpaquePass::new(&gpu, output_format)?;
        Ok(Self {
            gpu,
            opaque,
            depth: None,
        })
    }

    /// Records every pass needed to draw one frame into `target`.
    pub fn draw(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        style: &Style,
        snapshot: &Snapshot,
    ) {
        let depth = match self.depth.take() {
            Some(depth) if depth.size == size => depth,
            _ => Depth::new(&self.gpu.device, size),
        };
        let aspect = size.0 as f32 / size.1 as f32;
        self.opaque.draw(
            &self.gpu.queue,
            encoder,
            target,
            &depth.view,
            aspect,
            style,
            snapshot,
        );
        self.depth = Some(depth);
    }
}

impl Depth {
    fn new(device: &wgpu::Device, size: (u32, u32)) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        Self {
            size,
            view: texture.create_view(&Default::default()),
        }
    }
}
