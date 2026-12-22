//! Owns the window surface and runs the render passes in order.

mod gpu;

use std::sync::Arc;

use anyhow::{Context, Result};
use wgpu::CurrentSurfaceTexture as Frame;
use winit::{dpi::PhysicalSize, window::Window};

use crate::style::Style;
use gpu::Gpu;

pub struct Renderer {
    window: Arc<Window>,
    gpu: Gpu,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

impl Renderer {
    pub fn new(window: Arc<Window>) -> Result<Self> {
        let instance = gpu::create_instance();
        let surface = instance.create_surface(window.clone())?;
        let gpu = pollster::block_on(Gpu::new(instance, Some(&surface)))?;

        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1))
            .context("the GPU cannot draw to this window")?;
        // With an sRGB surface the GPU encodes our linear colours when it writes them. Milestone 6
        // replaces this with a composite pass that does the encoding itself.
        config.format = surface
            .get_capabilities(&gpu.adapter)
            .formats
            .into_iter()
            .find(|format| format.is_srgb())
            .context("the window has no sRGB format")?;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&gpu.device, &config);
        log::info!(
            "surface: {}x{} {:?}",
            config.width,
            config.height,
            config.format
        );

        Ok(Self {
            window,
            gpu,
            surface,
            config,
        })
    }

    pub fn resize(&mut self, size: PhysicalSize<u32>) {
        // A minimised window reports 0x0, which is not a valid surface size.
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.gpu.device, &self.config);
    }

    pub fn render(&mut self, style: &Style) -> Result<()> {
        let (frame, reconfigure) = match self.surface.get_current_texture() {
            Frame::Success(frame) => (frame, false),
            Frame::Suboptimal(frame) => (frame, true),
            // Nothing to draw to right now. The next frame tries again.
            Frame::Timeout | Frame::Occluded => return Ok(()),
            Frame::Outdated => {
                self.surface.configure(&self.gpu.device, &self.config);
                return Ok(());
            }
            Frame::Lost => {
                log::warn!("window surface lost, recreating it");
                self.surface = self.gpu.instance.create_surface(self.window.clone())?;
                self.surface.configure(&self.gpu.device, &self.config);
                return Ok(());
            }
            // Already reported by the error handler in gpu.rs.
            Frame::Validation => return Ok(()),
        };

        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        clear_pass(&mut encoder, &view, style);
        self.gpu.queue.submit([encoder.finish()]);

        self.window.pre_present_notify();
        self.gpu.queue.present(frame);
        if reconfigure {
            self.surface.configure(&self.gpu.device, &self.config);
        }
        Ok(())
    }

    /// How many wgpu errors have been logged since start.
    pub fn error_count(&self) -> usize {
        self.gpu.error_count()
    }
}

fn clear_pass(encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, style: &Style) {
    let background = wgpu::Color {
        r: style.background.r.into(),
        g: style.background.g.into(),
        b: style.background.b.into(),
        a: 1.0,
    };
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("clear"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(background),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
}
