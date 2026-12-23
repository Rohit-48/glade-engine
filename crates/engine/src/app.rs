//! Starting a game: its options, the window and the event loop.

use std::{
    collections::BTreeSet,
    path::PathBuf,
    process::ExitCode,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, bail, ensure};
use glam::Vec2;
use serde::Serialize;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{
        DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent,
    },
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window, WindowId, WindowLevel},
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
    screen::{Pace, Place},
    style::Section,
    time::FixedStep,
};

const SHOT_SIZE: (u32, u32) = (1920, 1080);
/// A click on a resting window comes this soon after the focus. It is only meant to wake the game.
const WAKING_CLICK: Duration = Duration::from_millis(200);

/// Everything the engine needs to know before a game starts.
pub struct App {
    pub(crate) name: String,
    pub(crate) setup: Setup,
    pub(crate) plugins: Vec<Box<dyn Plugin>>,
    flags: Vec<&'static str>,
    rests: bool,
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
    /// Size of the picture.
    size: Option<(u32, u32)>,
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
            rests: false,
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

    /// Lets the player choose something in the settings. The first option is the default. Read it with
    /// `Settings::choice`.
    pub fn choice(mut self, name: &'static str, options: &'static [&'static str]) -> Self {
        self.setup.choice(name, options);
        self
    }

    /// Lets the player choose a number with a slider in the settings. `limits` are the least, the most and
    /// the default. `unit` follows the number. Read it with `Settings::number`.
    pub fn number(
        mut self,
        name: &'static str,
        limits: (f32, f32, f32),
        step: f32,
        unit: &'static str,
    ) -> Self {
        self.setup.number(name, limits, step, unit);
        self
    }

    /// Without the focus, the game rests: no steps, no pictures and no sound, so that another program gets
    /// the whole computer. It goes on right where it was. See `Game::resting`. While the F1 panel
    /// is open it doesn't rest, so that changes to files show up next to the program that makes them.
    pub fn rest_without_focus(mut self) -> Self {
        self.rests = true;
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
            let rests = self.rests;
            return run_window(Runner::new(self, game, options, false)?, rests);
        }
        let frame = options.frame.unwrap_or(120);
        let (width, height) = options.size.unwrap_or(SHOT_SIZE);
        let mut runner = Runner::new(self, game, options, true)?;
        for _ in 0..frame {
            runner.step()?;
        }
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
                "--size" => {
                    let value = value()?;
                    let size = value.split_once('x').and_then(|(width, height)| {
                        Some((width.parse().ok()?, height.parse().ok()?))
                    });
                    let size = size.filter(|(width, height)| *width > 0 && *height > 0);
                    parsed.size = Some(size.context("--size looks like 1280x720")?);
                }
                _ => {
                    let name = option.strip_prefix("--").unwrap_or_default();
                    let Some(flag) = flags.iter().find(|flag| **flag == name) else {
                        let own: String = flags.iter().map(|f| format!(" [--{f}]")).collect();
                        bail!(
                            "unknown option {option}\noptions: [--scene name] [--shot out.png] \
                             [--ui] [--timings] [--frame 120] \
                             [--size 1920x1080]{own}"
                        );
                    };
                    parsed.flags.insert(flag);
                }
            }
        }
        ensure!(
            parsed.shot.is_some()
                || parsed.timings
                || (parsed.frame.is_none() && parsed.size.is_none()),
            "--frame and --size only work together with --shot or --timings"
        );
        Ok(parsed)
    }
}

/// Opens the window and runs until it is closed. Fails if anything went wrong on the way,
/// including wgpu errors that did not stop the program.
fn run_window<G: Game>(runner: Runner<G>, rests: bool) -> Result<()> {
    let mut folders = vec![asset_path("")];
    folders.extend(shader_folder());
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut windowed = Windowed {
        runner,
        watcher: Watcher::new(folders)?,
        clock: FixedStep::default(),
        last_frame: Instant::now(),
        pace: Pace::new(Instant::now()),
        rests,
        woken: None,
        pictures: 0,
        longest: 0.0,
        pointer: None,
        last_mouse: None,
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
    pace: Pace,
    /// Whether the game wants to rest without focus.
    rests: bool,
    /// When the game last went on after a rest.
    woken: Option<Instant>,
    /// Pictures since the game last began to rest or went on, and the longest time between two, in seconds.
    pictures: u32,
    longest: f32,
    /// The last event that has moved the mouse, if it is over the window.
    pointer: Option<WindowEvent>,
    /// Only with `leaves_mouse_alone`.
    last_mouse: Option<PhysicalPosition<f64>>,
    // None until the event loop starts, because winit only allows windows after that.
    running: Option<Running>,
    failure: Option<anyhow::Error>,
}

struct Running {
    window: Arc<Window>,
    renderer: WindowRenderer,
    /// Which scene the renderer has, see `Runner::scene_number`.
    scene_number: u32,
    on_top: bool,
    /// The mouse is hidden and can't leave the window.
    has_mouse: bool,
    /// At least one picture is there.
    has_drawn: bool,
}

impl Running {
    /// Where an event has moved the mouse to, in the units of `Input::point_at`.
    fn pointed_at(&self, event: &WindowEvent) -> Option<Vec2> {
        let WindowEvent::CursorMoved { position, .. } = event else {
            return None;
        };
        let size = self.window.inner_size();
        let share = |at: f64, whole: u32| (2.0 * at / f64::from(whole.max(1)) - 1.0) as f32;
        let (x, y) = (
            share(position.x, size.width),
            share(position.y, size.height),
        );
        Some(Vec2::new(x, -y))
    }

    /// Hides the mouse and keeps it in the window, or gives it back.
    fn catch_mouse(&mut self, catch: bool) {
        let catch = catch && self.window.has_focus();
        if self.has_mouse == catch {
            return;
        }
        self.has_mouse = catch;
        // The user interface should forget where it was.
        if catch {
            let device_id = DeviceId::dummy();
            self.renderer
                .on_event(&WindowEvent::CursorLeft { device_id });
        }
        if leaves_mouse_alone() {
            return;
        }
        let window = &self.window;
        let caught = match catch {
            true => {
                // It may be over another window, and the next click would go there.
                let size = window.inner_size();
                let middle = PhysicalPosition::new(size.width / 2, size.height / 2);
                // Some systems can hold it in place, others only inside the window.
                window
                    .set_cursor_position(middle)
                    .and_then(|()| window.set_cursor_grab(CursorGrabMode::Locked))
                    .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined))
            }
            false => window.set_cursor_grab(CursorGrabMode::None),
        };
        if let Err(error) = caught {
            log::warn!("could not catch the mouse: {error}");
        }
        window.set_cursor_visible(!catch);
    }

    /// Where the window is now. None while it is minimised.
    fn place(&self, before: Option<Place>) -> Option<Place> {
        if self.window.is_minimized() == Some(true) {
            return None;
        }
        let maximized = self.window.is_maximized();
        // This keeps the place that it goes back to.
        let mut place = before.unwrap_or_default();
        place.maximized = maximized;
        if !maximized {
            let (at, size) = (self.window.outer_position().ok()?, self.window.inner_size());
            (place.x, place.y) = (at.x, at.y);
            (place.width, place.height) = (size.width, size.height);
        }
        Some(place)
    }
}

/// For tests that run while somebody else uses the computer: the mouse stays free, and turns the view by moving
/// over the window.
fn leaves_mouse_alone() -> bool {
    std::env::var_os("ENGINE_LEAVE_MOUSE").is_some()
}

impl<G: Game> Windowed<G> {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let mut attributes = Window::default_attributes()
            .with_title(&self.runner.name)
            .with_inner_size(LogicalSize::new(1280, 720));
        if let Some(place) = self.runner.ctx.settings.window() {
            let monitors = event_loop.available_monitors().map(|monitor| Place {
                x: monitor.position().x,
                y: monitor.position().y,
                width: monitor.size().width,
                height: monitor.size().height,
                maximized: false,
            });
            if place.is_reachable(monitors) {
                attributes = attributes
                    .with_position(PhysicalPosition::new(place.x, place.y))
                    .with_inner_size(PhysicalSize::new(place.width, place.height));
            }
            attributes = attributes.with_maximized(place.maximized);
        }
        let window = Arc::new(event_loop.create_window(attributes)?);
        let mut renderer = WindowRenderer::new(window.clone(), &self.runner.setup)?;
        renderer.renderer.set_scene(&self.runner.scene);
        // Loading does not count as simulated time.
        self.last_frame = Instant::now();
        self.running = Some(Running {
            window,
            renderer,
            scene_number: self.runner.scene_number,
            on_top: false,
            has_mouse: false,
            has_drawn: false,
        });
        Ok(())
    }

    /// Lets the game rest. It saves on the way.
    fn rest(&mut self) -> Result<()> {
        let Some(running) = &self.running else {
            return Ok(());
        };
        if !self.rests || running.renderer.is_panel_open() || self.runner.is_resting() {
            return Ok(());
        }
        self.runner.rest()?;
        let active = self
            .woken
            .map_or(0.0, |woken| woken.elapsed().as_secs_f32());
        if active > 0.0 {
            log::debug!(
                "{:.1} pictures per second, the longest took {:.1} ms",
                self.pictures as f32 / active,
                self.longest * 1000.0
            );
        }
        self.pictures = 0;
        log::info!("resting");
        Ok(())
    }

    fn wake(&mut self) {
        if self.runner.is_resting() {
            self.runner.wake();
            let now = Instant::now();
            // The time in between doesn't count.
            (self.last_frame, self.woken) = (now, Some(now));
            self.pace = Pace::new(now);
            log::info!("going on, {} pictures were needed", self.pictures);
            (self.pictures, self.longest) = (0, 0.0);
        }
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
        self.longest = self.longest.max(elapsed.as_secs_f32());
        self.last_frame = now;
        // While resting, Windows may still ask for a picture, for example of another size. That shows the
        // same moment again.
        if !runner.is_resting() {
            for _ in 0..self.clock.advance(elapsed.as_secs_f64()) {
                runner.step()?;
            }
            if let Some(place) = running.place(runner.ctx.settings.window()) {
                runner.ctx.settings.set_window(place);
            }
        }
        // The user interface may have asked for another scene in the last frame.
        runner.change_scene()?;
        if running.scene_number != runner.scene_number {
            running.scene_number = runner.scene_number;
            running.renderer.renderer.set_scene(&runner.scene);
            self.last_frame = Instant::now();
        }

        self.pictures += 1;
        runner.ctx.needs_mouse = running.renderer.is_panel_open();
        let had_input = !runner.ctx.menu.is_open();
        let save_style = running.renderer.render(runner, self.clock.alpha())?;
        if running.on_top != runner.ctx.screen.on_top {
            running.on_top = runner.ctx.screen.on_top;
            running.window.set_window_level(match running.on_top {
                true => WindowLevel::AlwaysOnTop,
                false => WindowLevel::Normal,
            });
        }
        if had_input && runner.ctx.menu.is_open() {
            runner.ctx.input.clear();
        }
        running.catch_mouse(runner.ctx.input.caught && !runner.is_resting());
        if save_style {
            match runner.ctx.style.save(&asset_path("style.ron")) {
                Ok(()) => log::info!("saved style.ron"),
                Err(error) => log::error!("{error:#}"),
            }
        }
        if runner.ctx.quit {
            event_loop.exit();
        }
        // Somebody may have gone somewhere else while the game was loading.
        if !std::mem::replace(&mut running.has_drawn, true) && !running.window.has_focus() {
            return self.rest();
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
        match &event {
            WindowEvent::CursorMoved { .. } => self.pointer = Some(event.clone()),
            WindowEvent::CursorLeft { .. } => self.pointer = None,
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                ..
            } if self.woken.is_some_and(|at| at.elapsed() < WAKING_CLICK) => return,
            WindowEvent::Focused(true) if self.runner.is_resting() => {
                self.wake();
                // The mouse has moved meanwhile, or not at all, and then nobody would say where it is.
                if let (Some(moved), Some(running)) = (&self.pointer, &mut self.running) {
                    running.renderer.on_event(moved);
                    self.runner.ctx.input.point_at(running.pointed_at(moved));
                }
            }
            _ => {}
        }
        let Some(running) = &mut self.running else {
            return;
        };
        // Nobody would ever read these while the game rests.
        if self.runner.is_resting()
            && let WindowEvent::CursorMoved { .. } | WindowEvent::CursorLeft { .. } = event
        {
            return;
        }
        let ctx = &mut self.runner.ctx;
        let is_mouse = matches!(
            event,
            WindowEvent::CursorMoved { .. }
                | WindowEvent::MouseInput { .. }
                | WindowEvent::MouseWheel { .. }
        );
        // A hidden mouse can't be on a button.
        let used_by_ui = match running.has_mouse && is_mouse {
            true => false,
            false => running.renderer.on_event(&event) || ctx.menu.is_open(),
        };
        if leaves_mouse_alone()
            && let WindowEvent::CursorMoved { position, .. } = &event
        {
            let before = self.last_mouse.replace(*position).unwrap_or(*position);
            ctx.input
                .mouse_motion((position.x - before.x, position.y - before.y));
        }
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
            WindowEvent::CursorMoved { .. } | WindowEvent::CursorLeft { .. } => {
                ctx.input.point_at(running.pointed_at(&event));
            }
            WindowEvent::MouseWheel { delta, .. } if !used_by_ui => {
                ctx.input.mouse_wheel(match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines,
                    // Touchpads report pixels.
                    MouseScrollDelta::PixelDelta(pixels) => pixels.y as f32 / 50.0,
                });
            }
            WindowEvent::Focused(false) => {
                ctx.input.clear();
                running.catch_mouse(false);
                let result = self.rest();
                self.stop_on_error(event_loop, result);
            }
            _ => {}
        }
    }

    /// Asks for the next frame. Asking while one is drawn is not safe: Windows can send a second
    /// paint message in the middle of the first, which swallows the request and freezes the picture.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(ControlFlow::Wait);
        // While minimised or resting, nothing is drawn. Restoring sends events, and that starts it again.
        if let Some(running) = &self.running
            && running.window.is_minimized() != Some(true)
            && !(self.runner.is_resting() && running.has_drawn)
        {
            let limit = self.runner.ctx.screen.frame_limit;
            match self.pace.wait(Instant::now(), limit) {
                None => running.window.request_redraw(),
                Some(next) => event_loop.set_control_flow(ControlFlow::WaitUntil(next)),
            }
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
        let small = parse("--timings --size 640x360").unwrap();
        assert_eq!(small.size, Some((640, 360)));
        assert!(parse("--awake").unwrap().flags.contains("awake"));
    }

    #[test]
    fn mistakes_are_reported() {
        for line in [
            "--shot",
            "--frame x --shot a.png",
            "--frame 5",
            "--size 640x360",
            "--timings --size 640",
            "--timings --size 0x360",
            "--nope",
            "awake",
            "--scene",
        ] {
            assert!(parse(line).is_err(), "{line}");
        }
    }
}
