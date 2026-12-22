//! Presents rendered frames in a window.

use std::sync::Arc;

use anyhow::{Context, Result};
use wgpu::CurrentSurfaceTexture as Frame;
use winit::{dpi::PhysicalSize, event::WindowEvent, window::Window};

use super::{
    Renderer, create_instance,
    timing::{Timer, Times},
    ui::{Actions, Overlay, Ui},
};
use crate::{menu::Menu, sim::Snapshot, style::Style};

/// Frames behind each update of the times in the panel.
const TIMED_FRAMES: u32 = 30;

/// Not an sRGB format, which would make the GPU encode colours. The composite pass does that
/// itself, because egui blends its panel in already encoded colours.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

pub struct WindowRenderer {
    window: Arc<Window>,
    pub renderer: Renderer,
    ui: Ui,
    times: Option<Times>,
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

        let ui = Ui::new(&renderer.gpu, &window, FORMAT);
        Ok(Self {
            window,
            renderer,
            ui,
            times: None,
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

    /// Returns true if the panel or the menu used the event, so the game should ignore it.
    pub fn on_event(&mut self, event: &WindowEvent) -> bool {
        self.ui.on_event(&self.window, event)
    }

    pub fn toggle_panel(&mut self) {
        self.ui.visible = !self.ui.visible;
        // Measuring only runs while someone is looking. A GPU that can't leaves the times out.
        self.times = None;
        self.renderer.timer = match self.ui.visible {
            true => Timer::new(&self.renderer.gpu, 0, TIMED_FRAMES).ok(),
            false => None,
        };
    }

    /// Draws one frame. The panel may edit `style`, which shows from the next frame on.
    pub fn render(
        &mut self,
        style: &mut Style,
        menu: &mut Menu,
        snapshot: &Snapshot,
    ) -> Result<Actions> {
        let (frame, reconfigure) = match self.surface.get_current_texture() {
            Frame::Success(frame) => (frame, false),
            Frame::Suboptimal(frame) => (frame, true),
            // Nothing to draw to right now. The next frame tries again.
            Frame::Timeout | Frame::Occluded => return Ok(Actions::default()),
            Frame::Outdated => {
                self.configure();
                return Ok(Actions::default());
            }
            Frame::Lost => {
                log::warn!("window surface lost, recreating it");
                self.surface = self
                    .renderer
                    .gpu
                    .instance
                    .create_surface(self.window.clone())?;
                self.configure();
                return Ok(Actions::default());
            }
            // Already reported by the error handler in gpu.rs.
            Frame::Validation => return Ok(Actions::default()),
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
        let actions = self.ui.draw(
            &self.renderer.gpu,
            &self.window,
            &mut encoder,
            &view,
            size,
            Overlay {
                style,
                menu,
                hint: snapshot.hint,
                times: self.times,
            },
        );
        self.renderer.gpu.queue.submit([encoder.finish()]);
        if let Some(timer) = &mut self.renderer.timer {
            self.times = timer.poll(&self.renderer.gpu).or(self.times);
        }

        self.window.pre_present_notify();
        self.renderer.gpu.queue.present(frame);
        if reconfigure {
            self.configure();
        }
        Ok(actions)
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
