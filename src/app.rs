//! Window and event loop.

use std::{path::Path, sync::Arc};

use anyhow::{Result, bail};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

use crate::{render::Renderer, style::Style};

/// Opens the window and runs until it is closed. Fails if anything went wrong on the way,
/// including wgpu errors that did not stop the program.
pub fn run() -> Result<()> {
    let style = Style::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/style.ron"))?;
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);

    let mut app = App {
        style,
        renderer: None,
        window: None,
        failure: None,
    };
    event_loop.run_app(&mut app)?;

    if let Some(error) = app.failure {
        return Err(error);
    }
    let errors = app.renderer.map_or(0, |renderer| renderer.error_count());
    if errors > 0 {
        bail!("finished with {errors} wgpu error(s), see the log above");
    }
    log::info!("closed cleanly, no wgpu errors");
    Ok(())
}

struct App {
    style: Style,
    // Both are None until the event loop starts, because winit only allows windows after that.
    renderer: Option<Renderer>,
    window: Option<Arc<Window>>,
    failure: Option<anyhow::Error>,
}

impl App {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let attributes = Window::default_attributes()
            .with_title("Glade")
            .with_inner_size(LogicalSize::new(1280, 720));
        let window = Arc::new(event_loop.create_window(attributes)?);
        self.renderer = Some(Renderer::new(window.clone())?);
        window.request_redraw();
        self.window = Some(window);
        Ok(())
    }

    fn stop_on_error(&mut self, event_loop: &ActiveEventLoop, result: Result<()>) {
        if let Err(error) = result {
            self.failure = Some(error);
            event_loop.exit();
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let result = self.open(event_loop);
            self.stop_on_error(event_loop, result);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let (Some(window), Some(renderer)) = (&self.window, &mut self.renderer) else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                renderer.resize(size);
                window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                // While minimised, stop asking for frames. Restoring sends a Resized event.
                if window.is_minimized() != Some(true) {
                    window.request_redraw();
                }
                let result = renderer.render(&self.style);
                self.stop_on_error(event_loop, result);
            }
            _ => {}
        }
    }
}
