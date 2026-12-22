//! Window and event loop.

use std::{path::PathBuf, sync::Arc, time::Instant};

use anyhow::{Result, bail};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{
        DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent,
    },
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

use crate::{
    asset_path,
    audio::Audio,
    input::Input,
    menu::{Choice, Menu},
    reload::Watcher,
    render::WindowRenderer,
    save::{self, Progress, Save},
    scene::Scene,
    sim::Sim,
    style::Style,
    time::FixedStep,
};

/// Opens the window and runs until it is closed. Fails if anything went wrong on the way,
/// including wgpu errors that did not stop the program.
pub fn run(scene_name: &str, scene: Scene) -> Result<()> {
    let style = Style::load(&asset_path("style.ron"))?;
    let watcher = Watcher::new(asset_path(""))?;
    let save_path = save::folder().join("save.ron");
    let save = Save::load(&save_path);
    let audio = Audio::new(&style.sound, save.volumes)?;
    let mut sim = Sim::new(&scene)?;
    if let Some(game) = &save.game {
        sim.restore(&Progress {
            lantern_awake: game.lantern_awake || scene.awake,
            ..*game
        });
    }
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);

    let mut app = App {
        scene_name: scene_name.to_owned(),
        style,
        sim,
        scene,
        watcher,
        audio,
        menu: Menu::new(save.game.is_some(), save.volumes),
        save_path,
        input: Input::default(),
        clock: FixedStep::default(),
        last_frame: Instant::now(),
        running: None,
        failure: None,
    };
    event_loop.run_app(&mut app)?;
    app.save();

    if let Some(error) = app.failure {
        return Err(error);
    }
    let errors = app
        .running
        .map_or(0, |running| running.renderer.error_count());
    if errors > 0 {
        bail!("finished with {errors} wgpu error(s), see the log above");
    }
    log::info!("closed cleanly, no wgpu errors");
    Ok(())
}

struct App {
    scene_name: String,
    style: Style,
    scene: Scene,
    sim: Sim,
    watcher: Watcher,
    audio: Audio,
    menu: Menu,
    save_path: PathBuf,
    input: Input,
    clock: FixedStep,
    last_frame: Instant,
    // None until the event loop starts, because winit only allows windows after that.
    running: Option<Running>,
    failure: Option<anyhow::Error>,
}

struct Running {
    window: Arc<Window>,
    renderer: WindowRenderer,
}

impl App {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let attributes = Window::default_attributes()
            .with_title("Glade")
            .with_inner_size(LogicalSize::new(1280, 720));
        let window = Arc::new(event_loop.create_window(attributes)?);
        let mut renderer = WindowRenderer::new(window.clone())?;
        renderer.renderer.set_scene(&self.scene);
        // Loading does not count as simulated time.
        self.last_frame = Instant::now();
        window.request_redraw();
        self.running = Some(Running { window, renderer });
        Ok(())
    }

    /// Reloads changed files. Anything that fails to load is logged and keeps its old version.
    fn reload_changes(&mut self) {
        let Some(changes) = self.watcher.poll() else {
            return;
        };
        let Some(running) = &mut self.running else {
            return;
        };
        let renderer = &mut running.renderer.renderer;
        if changes.shaders {
            report("shaders", renderer.reload_shaders());
        }
        if changes.style {
            let loaded = Style::load(&asset_path("style.ron"));
            report("style", loaded.map(|style| self.style = style));
        }
        if changes.scene {
            let loaded = Scene::load(&self.scene_name).and_then(|scene| {
                self.sim.set_scene(&scene)?;
                renderer.set_scene(&scene);
                self.scene = scene;
                Ok(())
            });
            report("scene", loaded);
        }
        if changes.sounds {
            report("sounds", self.audio.reload(&self.style.sound));
        }
    }

    fn save(&self) {
        let game = self.menu.has_game.then(|| self.sim.progress()).flatten();
        let save = Save::new(self.menu.volumes, game);
        match save.store(&self.save_path) {
            Ok(()) => log::info!("saved the game"),
            Err(error) => log::error!("{error:#}"),
        }
    }

    /// Escape goes back and forth between the game and the menu.
    fn toggle_menu(&mut self) {
        self.input.clear();
        if !self.menu.open {
            self.menu.open = true;
            self.save();
        } else if self.menu.has_game {
            self.menu.open = false;
        }
    }

    fn choose(&mut self, choice: Choice, event_loop: &ActiveEventLoop) -> Result<()> {
        match choice {
            Choice::Continue => self.menu.open = false,
            Choice::NewGame => {
                self.sim = Sim::new(&self.scene)?;
                self.menu.has_game = true;
                self.menu.open = false;
            }
            Choice::Quit => event_loop.exit(),
        }
        Ok(())
    }

    fn frame(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        self.reload_changes();
        let Some(running) = &mut self.running else {
            return Ok(());
        };
        let now = Instant::now();
        let elapsed = now - self.last_frame;
        self.last_frame = now;
        for _ in 0..self.clock.advance(elapsed.as_secs_f64()) {
            self.sim.step(&mut self.input, &self.style);
        }
        let snapshot = self.sim.snapshot(self.clock.alpha());
        for cue in self.sim.take_cues() {
            self.audio.play(cue, &snapshot.camera, &self.style.sound);
        }
        let actions = running
            .renderer
            .render(&mut self.style, &mut self.menu, &snapshot)?;
        self.audio.adjust(&self.style.sound, self.menu.volumes);
        if actions.save_style {
            match self.style.save(&asset_path("style.ron")) {
                Ok(()) => log::info!("saved style.ron"),
                Err(error) => log::error!("{error:#}"),
            }
        }
        match actions.choice {
            Some(choice) => self.choose(choice, event_loop),
            None => Ok(()),
        }
    }

    fn stop_on_error(&mut self, event_loop: &ActiveEventLoop, result: Result<()>) {
        if let Err(error) = result {
            self.failure = Some(error);
            event_loop.exit();
        }
    }
}

fn report(what: &str, result: Result<()>) {
    match result {
        Ok(()) => log::info!("reloaded {what}"),
        Err(error) => log::error!("kept the old {what}: {error:#}"),
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_none() {
            let result = self.open(event_loop);
            self.stop_on_error(event_loop, result);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(running) = &mut self.running else {
            return;
        };
        let used_by_panel = running.renderer.on_event(&event) || self.menu.open;
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                running.renderer.resize(size);
                running.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                // While minimised, stop asking for frames. Restoring sends a Resized event.
                if running.window.is_minimized() != Some(true) {
                    running.window.request_redraw();
                }
                let result = self.frame(event_loop);
                self.stop_on_error(event_loop, result);
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(KeyCode::F1),
                        state: ElementState::Pressed,
                        repeat: false,
                        ..
                    },
                ..
            } => running.renderer.toggle_panel(),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(KeyCode::Escape),
                        state: ElementState::Pressed,
                        repeat: false,
                        ..
                    },
                ..
            } => self.toggle_menu(),
            // Releases always get through, so nothing stays held down.
            WindowEvent::KeyboardInput { event, .. }
                if !used_by_panel || event.state == ElementState::Released =>
            {
                self.input.key(&event);
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Right,
                ..
            } => self.input.looking = state == ElementState::Pressed && !used_by_panel,
            WindowEvent::MouseWheel { delta, .. } if !used_by_panel => {
                self.input.mouse_wheel(match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines,
                    // Touchpads report pixels.
                    MouseScrollDelta::PixelDelta(pixels) => pixels.y as f32 / 50.0,
                });
            }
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
