//! Window and event loop.

use std::{sync::Arc, time::Instant};

use anyhow::{Result, bail};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

use crate::{
    asset_path, input::Input, render::WindowRenderer, sim::Sim, style::Style, time::FixedStep,
};

/// Opens the window and runs until it is closed. Fails if anything went wrong on the way,
/// including wgpu errors that did not stop the program.
pub fn run() -> Result<()> {
    let style = Style::load(&asset_path("style.ron"))?;
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);

    let mut app = App {
        style,
        sim: Sim::default(),
        input: Input::default(),
        clock: FixedStep::default(),
        last_frame: Instant::now(),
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
    sim: Sim,
    input: Input,
    clock: FixedStep,
    last_frame: Instant,
    // Both are None until the event loop starts, because winit only allows windows after that.
    renderer: Option<WindowRenderer>,
    window: Option<Arc<Window>>,
    failure: Option<anyhow::Error>,
}

impl App {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let attributes = Window::default_attributes()
            .with_title("Glade")
            .with_inner_size(LogicalSize::new(1280, 720));
        let window = Arc::new(event_loop.create_window(attributes)?);
        self.renderer = Some(WindowRenderer::new(window.clone())?);
        // Loading does not count as simulated time.
        self.last_frame = Instant::now();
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
                let now = Instant::now();
                let elapsed = now - self.last_frame;
                self.last_frame = now;
                for _ in 0..self.clock.advance(elapsed.as_secs_f64()) {
                    self.sim.step(&mut self.input);
                }
                let result = renderer.render(&self.style, &self.sim.snapshot(self.clock.alpha()));
                self.stop_on_error(event_loop, result);
            }
            WindowEvent::KeyboardInput { event, .. } => self.input.key(&event),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Right,
                ..
            } => self.input.looking = state == ElementState::Pressed,
            WindowEvent::Focused(false) => self.input.clear(),
            _ => {}
        }
    }

    // Raw motion keeps arriving when the pointer reaches the edge of the screen.
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            self.input.mouse_motion(delta);
        }
    }
}
