//! Presents rendered frames in a window.

use std::sync::Arc;

use anyhow::{Context, Result};
use wgpu::CurrentSurfaceTexture as Frame;
use winit::{dpi::PhysicalSize, window::Window};

use super::{Renderer, create_instance};
use crate::{sim::Snapshot, style::Style};

/// With an sRGB format the GPU encodes our linear colours when it writes them. Milestone 6
/// replaces this with a composite pass that does the encoding itself.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8UnormSrgb;

pub struct WindowRenderer {
    window: Arc<Window>,
    renderer: Renderer,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

impl WindowRenderer {
    pub fn new(window: Arc<Window>) -> Result<Self> {
        let instance = create_instance();
        let surface = instance.create_surface(window.clone())?;
        let renderer = Renderer::new(instance, Some(&surface), FORMAT)?;

        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&renderer.gpu.adapter, size.width.max(1), size.height.max(1))
            .context("the GPU cannot draw to this window")?;
        config.format = FORMAT;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&renderer.gpu.device, &config);
        log::info!("surface: {}x{} {FORMAT:?}", config.width, config.height);

        Ok(Self {
            window,
            renderer,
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
        self.configure();
    }

    pub fn render(&mut self, style: &Style, snapshot: &Snapshot) -> Result<()> {
        let (frame, reconfigure) = match self.surface.get_current_texture() {
            Frame::Success(frame) => (frame, false),
            Frame::Suboptimal(frame) => (frame, true),
            // Nothing to draw to right now. The next frame tries again.
            Frame::Timeout | Frame::Occluded => return Ok(()),
            Frame::Outdated => {
                self.configure();
                return Ok(());
            }
            Frame::Lost => {
                log::warn!("window surface lost, recreating it");
                self.surface = self
                    .renderer
                    .gpu
                    .instance
                    .create_surface(self.window.clone())?;
                self.configure();
                return Ok(());
            }
            // Already reported by the error handler in gpu.rs.
            Frame::Validation => return Ok(()),
        };

        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self
            .renderer
            .gpu
            .device
            .create_command_encoder(&Default::default());
        let size = (self.config.width, self.config.height);
        self.renderer
            .draw(&mut encoder, &view, size, style, snapshot);
        self.renderer.gpu.queue.submit([encoder.finish()]);

        self.window.pre_present_notify();
        self.renderer.gpu.queue.present(frame);
        if reconfigure {
            self.configure();
        }
        Ok(())
    }

    /// How many wgpu errors have been logged since start.
    pub fn error_count(&self) -> usize {
        self.renderer.gpu.error_count()
    }

    fn configure(&self) {
        self.surface
            .configure(&self.renderer.gpu.device, &self.config);
    }
}
