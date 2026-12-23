//! Presents rendered frames in a window.

use std::sync::Arc;

use anyhow::{Context as _, Result};
use wgpu::CurrentSurfaceTexture as Frame;
use winit::{dpi::PhysicalSize, event::WindowEvent, window::Window};

use super::{
    Renderer, create_instance,
    timing::{Timer, Times},
    ui::{Ui, show_panel},
};
use crate::{
    game::{Game, Setup},
    runner::Runner,
};

/// Frames behind each update of the times in the panel.
const TIMED_FRAMES: u32 = 30;

/// Not an sRGB format, which would make the GPU encode colours. The composite pass does that
/// itself, because egui blends its panel in already encoded colours.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

pub struct WindowRenderer {
    window: Arc<Window>,
    pub renderer: Renderer,
    ui: Ui,
    panel_open: bool,
    times: Option<Times>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

impl WindowRenderer {
    pub fn new(window: Arc<Window>, setup: &Setup) -> Result<Self> {
        let instance = create_instance();
        let surface = instance.create_surface(window.clone())?;
        let renderer = Renderer::new(instance, Some(&surface), FORMAT, setup)?;

        let size = window.inner_size();
        let mut config = surface
            .get_default_config(
                &renderer.gpu().adapter,
                size.width.max(1),
                size.height.max(1),
            )
            .context("the GPU cannot draw to this window")?;
        config.format = FORMAT;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&renderer.gpu().device, &config);
        log::info!("surface: {}x{} {FORMAT:?}", config.width, config.height);

        let ui = Ui::new(renderer.gpu(), &window, FORMAT);
        Ok(Self {
            window,
            renderer,
            ui,
            panel_open: false,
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

    /// Returns true if the panel or a menu used the event, so the game should ignore it.
    pub fn on_event(&mut self, event: &WindowEvent) -> bool {
        self.ui.on_event(&self.window, event)
    }

    /// Whether somebody is changing the look with the F1 panel.
    pub fn is_panel_open(&self) -> bool {
        self.panel_open
    }

    pub fn toggle_panel(&mut self) {
        self.panel_open = !self.panel_open;
        // Measuring only runs while someone is looking. A GPU that can't leaves the times out.
        self.times = None;
        self.renderer.timer = match self.panel_open {
            true => {
                let passes = self.renderer.passes();
                Timer::new(self.renderer.gpu(), passes, 0, TIMED_FRAMES).ok()
            }
            false => None,
        };
    }

    /// Draws one frame and the user interface on top. Returns true if the style should be saved.
    ///
    /// `alpha` is how far we are between the last two steps.
    pub fn render<G: Game>(&mut self, runner: &mut Runner<G>, alpha: f32) -> Result<bool> {
        let (frame, reconfigure) = match self.surface.get_current_texture() {
            Frame::Success(frame) => (frame, false),
            Frame::Suboptimal(frame) => (frame, true),
            // Nothing to draw to right now. The next frame tries again.
            Frame::Timeout | Frame::Occluded => return Ok(false),
            Frame::Outdated => {
                self.configure();
                return Ok(false);
            }
            Frame::Lost => {
                log::warn!("window surface lost, recreating it");
                self.surface = self
                    .renderer
                    .gpu()
                    .instance
                    .create_surface(self.window.clone())?;
                self.configure();
                return Ok(false);
            }
            // Already reported by the error handler in gpu.rs.
            Frame::Validation => return Ok(false),
        };

        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self
            .renderer
            .gpu()
            .device
            .create_command_encoder(&Default::default());
        let size = (self.config.width, self.config.height);
        let shown = runner.view(alpha, size.0 as f32 / size.1 as f32);
        self.renderer.draw(&mut encoder, &view, size, &shown);
        (runner.ctx.drawn, runner.ctx.aspect) = (shown.camera, shown.aspect);
        let mut save = false;
        let (panel_open, times) = (self.panel_open, self.times.as_ref());
        self.ui.draw(
            self.renderer.gpu(),
            &self.window,
            &mut encoder,
            &view,
            size,
            |ui| {
                if panel_open {
                    // On a second call the click is already gone, so it must not be overwritten.
                    save |= show_panel(ui.ctx(), &runner.name, &mut runner.ctx.style, times);
                } else {
                    runner.ctx.style.choose(None);
                }
                runner.game.ui(ui, &runner.world, &mut runner.ctx);
            },
        );
        runner.ctx.input.pointer_on_ui = self.ui.has_pointer();
        self.renderer.gpu().queue.submit([encoder.finish()]);
        if let Some(mut timer) = self.renderer.timer.take() {
            self.times = timer.poll(self.renderer.gpu()).or(self.times.take());
            self.renderer.timer = Some(timer);
        }

        self.window.pre_present_notify();
        self.renderer.gpu().queue.present(frame);
        if reconfigure {
            self.configure();
        }
        Ok(save)
    }

    /// How many wgpu errors have been logged since start.
    pub fn error_count(&self) -> usize {
        self.renderer.gpu().error_count()
    }

    fn configure(&self) {
        self.surface
            .configure(&self.renderer.gpu().device, &self.config);
    }
}
