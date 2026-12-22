//! Starting a game: its options, the window and the event loop.

use std::{collections::BTreeSet, path::PathBuf, process::ExitCode, sync::Arc, time::Instant};

use anyhow::{Context as _, Result, bail, ensure};
use serde::Serialize;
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
    files::folder,
    game::{Component, Game, Plugin, Plugins, Setup},
    headless, logging,
    reload::Watcher,
    render::{WindowRenderer, shader_folder},
    runner::Runner,
    save::Convert,
    style::Section,
    time::FixedStep,
};

const SHOT_SIZE: (u32, u32) = (1920, 1080);

/// Everything the engine needs to know before a game starts.
pub struct App {
    pub(crate) name: String,
    pub(crate) setup: Setup,
    pub(crate) plugins: Vec<Box<dyn Plugin>>,
    flags: Vec<&'static str>,
    pub(crate) save_version: u32,
    pub(crate) convert: Option<Convert>,
}

/// What the command line can choose.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Options {
    /// Replaces the first scene that the game asks for.
    pub scene: Option<String>,
    frame: Option<u32>,
    /// Render one picture here instead of opening a window.
    shot: Option<PathBuf>,
    /// Draw the user interface into that picture too.
    ui: bool,
    /// Print how long everything takes instead of opening a window.
    timings: bool,
    /// The game's own options.
    pub flags: BTreeSet<&'static str>,
}

impl App {
    /// The name is the window's title. It also names the folder for saved games and the log.
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            setup: Setup::default(),
            plugins: Vec::new(),
            flags: Vec::new(),
            save_version: 1,
            convert: None,
        }
    }

    /// Switches on features, for example `DefaultPlugins` or `(DefaultPlugins, Grass)`.
    pub fn plugins(mut self, plugins: impl Plugins) -> Self {
        plugins.add_to(&mut self.plugins);
        self
    }

    /// Lets scene files attach this component by name.
    pub fn component<T: Component>(mut self, name: &'static str) -> Self {
        self.setup.component::<T>(name);
        self
    }

    /// Makes a component part of saved games: `Transform`, or one that is already registered. Only
    /// fields that differ from the scene file are saved.
    pub fn saves<T: Component + Serialize>(mut self) -> Self {
        self.setup.saves::<T>();
        self
    }

    /// Raise this from 1 when older saved games no longer fit. `convert` turns their text into a
    /// `SavedGame`, or into `None` if there was no game in it.
    pub fn save_version(mut self, version: u32, convert: Convert) -> Self {
        (self.save_version, self.convert) = (version, Some(convert));
        self
    }

    /// Adds a section to `style.ron` and to the F1 panel.
    pub fn style<T: Section>(mut self) -> Self {
        self.setup.style::<T>();
        self
    }

    /// Adds an option to the command line, see `Context::flag`. For testing.
    pub fn flag(mut self, name: &'static str) -> Self {
        self.flags.push(name);
        self
    }

    /// Runs the game until its window closes. Return the result from `main`.
    pub fn run(self, game: impl Game) -> ExitCode {
        let name = self.name.clone();
        logging::start(&folder(&name), &name);
        match self.start(game) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                log::error!("{error:#}");
                logging::show_failure(&name, &format!("{error:#}"));
                ExitCode::FAILURE
            }
        }
    }

    /// Loads the game without a window, for tests and tools. See `headless`.
    pub fn headless<G: Game>(self, game: G, flags: &[&'static str]) -> Result<Runner<G>> {
        let options = Options {
            flags: flags.iter().copied().collect(),
            ..Default::default()
        };
        Runner::new(self, game, options, true)
    }

    fn start(self, game: impl Game) -> Result<()> {
        let options = Options::parse(std::env::args().skip(1), &self.flags)?;
        let (shot, timings, ui) = (options.shot.clone(), options.timings, options.ui);
        if shot.is_none() && !timings {
            return run_window(Runner::new(self, game, options, false)?);
        }
        let frame = options.frame.unwrap_or(120);
        let mut runner = Runner::new(self, game, options, true)?;
        for _ in 0..frame {
            runner.step()?;
        }
        let (width, height) = SHOT_SIZE;
        if let Some(path) = shot {
            let picture = match ui {
                true => headless::render_with_ui(&mut runner, width, height)?,
                false => headless::render(&runner, width, height)?,
            };
            picture
                .save(&path)
                .with_context(|| format!("could not write {}", path.display()))?;
            log::info!("wrote frame {frame} to {}", path.display());
        }
        if timings {
            println!("{}", headless::timings(&mut runner, width, height)?);
        }
        Ok(())
    }
}

impl Options {
    fn parse(args: impl IntoIterator<Item = String>, flags: &[&'static str]) -> Result<Self> {
        let mut parsed = Self::default();
        let mut args = args.into_iter();
        while let Some(option) = args.next() {
            let mut value = || {
                args.next()
                    .with_context(|| format!("{option} needs a value"))
            };
            match option.as_str() {
                "--scene" => parsed.scene = Some(value()?),
                "--frame" => {
                    let frame = value()?.parse().context("--frame needs a whole number")?;
                    parsed.frame = Some(frame);
                }
                "--shot" => parsed.shot = Some(value()?.into()),
                "--ui" => parsed.ui = true,
                "--timings" => parsed.timings = true,
                _ => {
                    let name = option.strip_prefix("--").unwrap_or_default();
                    let Some(flag) = flags.iter().find(|flag| **flag == name) else {
                        let own: String = flags.iter().map(|f| format!(" [--{f}]")).collect();
                        bail!(
                            "unknown option {option}\noptions: [--scene name] [--shot out.png] \
                             [--ui] [--timings] [--frame 120]{own}"
                        );
                    };
                    parsed.flags.insert(flag);
                }
            }
        }
        ensure!(
            parsed.shot.is_some() || parsed.timings || parsed.frame.is_none(),
            "--frame only works together with --shot or --timings"
        );
        Ok(parsed)
    }
}

/// Opens the window and runs until it is closed. Fails if anything went wrong on the way,
/// including wgpu errors that did not stop the program.
fn run_window<G: Game>(runner: Runner<G>) -> Result<()> {
    let mut folders = vec![asset_path("")];
    folders.extend(shader_folder());
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut windowed = Windowed {
        runner,
        watcher: Watcher::new(folders)?,
        clock: FixedStep::default(),
        last_frame: Instant::now(),
        running: None,
        failure: None,
    };
    event_loop.run_app(&mut windowed)?;
    windowed.runner.close()?;

    if let Some(error) = windowed.failure {
        return Err(error);
    }
    let errors = windowed
        .running
        .map_or(0, |running| running.renderer.error_count());
    if errors > 0 {
        bail!("finished with {errors} wgpu error(s), see the log above");
    }
    log::info!("closed cleanly, no wgpu errors");
    Ok(())
}

struct Windowed<G> {
    runner: Runner<G>,
    watcher: Watcher,
    clock: FixedStep,
    last_frame: Instant,
    // None until the event loop starts, because winit only allows windows after that.
    running: Option<Running>,
    failure: Option<anyhow::Error>,
}

struct Running {
    window: Arc<Window>,
    renderer: WindowRenderer,
    /// Which scene the renderer has, see `Runner::scene_number`.
    scene_number: u32,
}

impl<G: Game> Windowed<G> {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let attributes = Window::default_attributes()
            .with_title(&self.runner.name)
            .with_inner_size(LogicalSize::new(1280, 720));
        let window = Arc::new(event_loop.create_window(attributes)?);
        let mut renderer = WindowRenderer::new(window.clone(), &self.runner.setup)?;
        renderer.renderer.set_scene(&self.runner.scene);
        // Loading does not count as simulated time.
        self.last_frame = Instant::now();
        self.running = Some(Running {
            window,
            renderer,
            scene_number: self.runner.scene_number,
        });
        Ok(())
    }

    /// Reloads changed files. Anything that fails to load is logged and keeps its old version.
    fn reload_changes(&mut self) {
        let Some(mut changes) = self.watcher.poll() else {
            return;
        };
        let (runner, Some(running)) = (&mut self.runner, &mut self.running) else {
            return;
        };
        let mut changed = |test: &dyn Fn(&str) -> bool| {
            let before = changes.len();
            changes.retain(|name| !test(name));
            changes.len() < before
        };
        if changed(&|name| name.ends_with(".wgsl")) {
            report("shaders", running.renderer.renderer.reload_shaders());
        }
        if changed(&|name| name == "style.ron") {
            report("style", runner.ctx.style.load(&asset_path("style.ron")));
        }
        if changed(&|name| ["scenes", "models", "textures"].contains(&name)) {
            report("scene", runner.reload_scene());
        }
        // The rest belongs to the plugins.
        runner.ctx.changed.extend(changes);
    }

    fn frame(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        self.reload_changes();
        let (runner, Some(running)) = (&mut self.runner, &mut self.running) else {
            return Ok(());
        };
        let now = Instant::now();
        let elapsed = now - self.last_frame;
        self.last_frame = now;
        for _ in 0..self.clock.advance(elapsed.as_secs_f64()) {
            runner.step()?;
        }
        // The user interface may have asked for another scene in the last frame.
        runner.change_scene()?;
        if running.scene_number != runner.scene_number {
            running.scene_number = runner.scene_number;
            running.renderer.renderer.set_scene(&runner.scene);
            self.last_frame = Instant::now();
        }

        let had_input = !runner.ctx.menu.is_open();
        let save_style = running.renderer.render(runner, self.clock.alpha())?;
        if had_input && runner.ctx.menu.is_open() {
            runner.ctx.input.clear();
        }
        if save_style {
            match runner.ctx.style.save(&asset_path("style.ron")) {
                Ok(()) => log::info!("saved style.ron"),
                Err(error) => log::error!("{error:#}"),
            }
        }
        if runner.ctx.quit {
            event_loop.exit();
        }
        Ok(())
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

impl<G: Game> ApplicationHandler for Windowed<G> {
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
        let ctx = &mut self.runner.ctx;
        let used_by_ui = running.renderer.on_event(&event) || ctx.menu.is_open();
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => running.renderer.resize(size),
            WindowEvent::RedrawRequested => {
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
            // Releases always get through, so nothing stays held down.
            WindowEvent::KeyboardInput { event, .. }
                if !used_by_ui || event.state == ElementState::Released =>
            {
                ctx.input.key(&event);
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Right,
                ..
            } => ctx.input.looking = state == ElementState::Pressed && !used_by_ui,
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } if !used_by_ui => ctx.input.click(),
            WindowEvent::CursorMoved { position, .. } => {
                let size = running.window.inner_size();
                let share = |at: f64, whole: u32| (2.0 * at / f64::from(whole.max(1)) - 1.0) as f32;
                let (x, y) = (
                    share(position.x, size.width),
                    share(position.y, size.height),
                );
                ctx.input.point_at(Some(glam::Vec2::new(x, -y)));
            }
            WindowEvent::CursorLeft { .. } => ctx.input.point_at(None),
            WindowEvent::MouseWheel { delta, .. } if !used_by_ui => {
                ctx.input.mouse_wheel(match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines,
                    // Touchpads report pixels.
                    MouseScrollDelta::PixelDelta(pixels) => pixels.y as f32 / 50.0,
                });
            }
            WindowEvent::Focused(false) => ctx.input.clear(),
            _ => {}
        }
    }

    /// Asks for the next frame. Asking while one is drawn is not safe: Windows can send a second
    /// paint message in the middle of the first, which swallows the request and freezes the picture.
    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        // While minimised, nothing is drawn. Restoring sends events, and that starts it again.
        if let Some(running) = &self.running
            && running.window.is_minimized() != Some(true)
        {
            running.window.request_redraw();
        }
    }

    // Raw motion keeps arriving when the pointer reaches the edge of the screen.
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            self.runner.ctx.input.mouse_motion(delta);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Options> {
        Options::parse(line.split_whitespace().map(String::from), &["awake"])
    }

    #[test]
    fn screenshot_command_parses() {
        let options = parse("--scene demo --frame 7 --shot out.png").unwrap();
        assert_eq!(options.frame, Some(7));
        assert_eq!(options.shot, Some("out.png".into()));
        assert_eq!(options.scene, Some("demo".into()));
        assert_eq!(parse("").unwrap(), Options::default());
        assert!(parse("--timings --frame 3").unwrap().timings);
        assert!(parse("--awake").unwrap().flags.contains("awake"));
    }

    #[test]
    fn mistakes_are_reported() {
        for line in [
            "--shot",
            "--frame x --shot a.png",
            "--frame 5",
            "--nope",
            "awake",
            "--scene",
        ] {
            assert!(parse(line).is_err(), "{line}");
        }
    }
}
