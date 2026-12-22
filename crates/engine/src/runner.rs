//! Runs a game step by step. `app.rs` does it in real time, `headless.rs` without a window.

use anyhow::{Context as _, Result};
use hecs::{Entity, World};
use winit::keyboard::KeyCode;

use crate::{
    app::{App, Options},
    asset_path,
    camera::Camera,
    family::{ChildOf, children_first, place_children},
    files::folder,
    game::{Context, Game, Plugin, Setup},
    input::Input,
    menu::Page,
    plugins::Solids,
    random::Random,
    render::View,
    save::{SaveFiles, SavedGame},
    scene::{Placed, Scene},
    settings::Settings,
    time::STEP,
    transform::Transform,
};

/// The focus never comes closer than this.
pub(crate) const NEAREST_FOCUS: f32 = 1.0;

/// Shape of pictures without a window.
const WIDESCREEN: f32 = 16.0 / 9.0;

/// A game together with everything it runs on, apart from the screen.
pub struct Runner<G> {
    pub game: G,
    pub world: World,
    pub ctx: Context,
    pub(crate) name: String,
    pub(crate) scene: Scene,
    /// Counts up whenever `scene` is another one, so that the renderer knows.
    pub(crate) scene_number: u32,
    scene_name: String,
    pub(crate) setup: Setup,
    plugins: Vec<Box<dyn Plugin>>,
    camera_before: Camera,
    focus_before: f32,
    steps: u64,
}

impl<G: Game> Runner<G> {
    pub(crate) fn new(mut app: App, mut game: G, options: Options, headless: bool) -> Result<Self> {
        let setup = app.set_up()?;
        let mut style = setup.style.clone();
        style.load(&asset_path("style.ron"))?;
        let camera = Camera::looking_at(glam::Vec3::Z, glam::Vec3::ZERO, 1.0);
        let folder = (!headless).then(|| folder(&app.name));
        let mut settings = folder.as_deref().map(Settings::load).unwrap_or_default();
        settings.channels = setup.channels.clone().unwrap_or_default();
        let mut ctx = Context {
            camera,
            focus: glam::Vec3::ZERO,
            input: Input::default(),
            style,
            settings,
            random: Random::new(if headless { 1 } else { seconds_now() }),
            physics: None,
            sounds: setup.channels.is_some().then(Default::default),
            menu: Page::default(),
            shown: camera,
            drawn: camera,
            aspect: WIDESCREEN,
            focus_distance: NEAREST_FOCUS,
            flying: false,
            appearing: Vec::new(),
            disappearing: Vec::new(),
            ready: Vec::new(),
            next_scene: None,
            save_files: SaveFiles {
                folder,
                kinds: setup.saved.clone(),
                version: app.save_version,
                convert: app.convert,
            },
            save_as: None,
            scene_edited: false,
            changed: Default::default(),
            quit: false,
            headless,
            flags: options.flags,
        };
        let mut world = World::new();
        game.start(&mut world, &mut ctx);
        let asked = ctx.next_scene.take();
        // The command line can start somewhere else.
        let first = options.scene.map(|name| SavedGame::new(&name)).or(asked);
        let first = first.context("Game::start has to load a scene")?;
        let name = first.scene().to_owned();
        let mut runner = Self {
            game,
            world,
            ctx,
            name: app.name,
            scene: Scene::load(&name, &setup)?,
            scene_number: 0,
            scene_name: name,
            setup,
            plugins: std::mem::take(&mut app.plugins),
            camera_before: camera,
            focus_before: NEAREST_FOCUS,
            steps: 0,
        };
        runner.enter(None, Some(&first))?;
        Ok(runner)
    }

    /// Puts the objects of a scene into a new world. `edited` is a new version of the scene that is
    /// already running. If anything fails, the old world stays.
    fn enter(&mut self, edited: Option<Scene>, saved: Option<&SavedGame>) -> Result<()> {
        let is_edited = edited.is_some();
        let scene = edited.as_ref().unwrap_or(&self.scene);
        let mut world = World::new();
        let entities = scene.spawn(&mut world, &self.setup, saved)?;
        let physics = match self.setup.physics {
            true => Some(Solids::new(scene, &entities)?),
            false => None,
        };
        let ctx = &mut self.ctx;
        let old = (
            std::mem::replace(&mut ctx.physics, physics),
            std::mem::replace(&mut ctx.camera, scene.camera),
            std::mem::replace(&mut ctx.focus, scene.look_at),
        );
        // Whatever was about to happen belongs to the old world.
        ctx.appearing.clear();
        ctx.disappearing.clear();
        ctx.scene_edited = is_edited;
        let loaded = self.game.loaded(&mut world, ctx);
        ctx.scene_edited = false;
        let loaded = loaded.and_then(|()| settle(&mut world, ctx, scene, &self.setup, entities));
        if let Err(error) = loaded {
            (ctx.physics, ctx.camera, ctx.focus) = old;
            return Err(error);
        }
        self.world = world;
        if let Some(scene) = edited {
            self.scene = scene;
        }
        self.scene_number += 1;
        // Nothing glides in from the old scene.
        if !ctx.flying {
            ctx.shown = ctx.camera;
        }
        ctx.focus_distance = ctx.shown.distance_ahead(ctx.focus).max(NEAREST_FOCUS);
        self.camera_before = ctx.shown;
        self.focus_before = ctx.focus_distance;
        Ok(())
    }

    /// Loads the running scene again after its files have changed. The game goes on: what it would
    /// save is taken over.
    pub fn reload_scene(&mut self) -> Result<()> {
        let scene = Scene::load(&self.scene_name, &self.setup)?;
        let game = self.saved_game()?;
        self.enter(Some(scene), Some(&game))
    }

    /// What `Context::save` would write now.
    pub fn saved_game(&self) -> Result<SavedGame> {
        let mut start = World::new();
        let started = self.scene.spawn(&mut start, &self.setup, None)?;
        let mut game = SavedGame::new(&self.scene_name);
        for (entity, placed) in self.world.query::<(Entity, &Placed)>().iter() {
            let before = (&start, started[placed.object]);
            let changed = self.setup.saved.difference((&self.world, entity), before)?;
            if !changed.is_empty() {
                game.add(&self.scene.objects[placed.object].name, changed);
            }
        }
        Ok(game)
    }

    /// Goes on with a saved game. For tests, which have no files.
    pub fn load_game(&mut self, game: SavedGame) -> Result<()> {
        self.ctx.next_scene = Some(game);
        self.change_scene()
    }

    /// Enters a changed copy of the scene as if it had been loaded like that. For tests.
    pub fn edit_scene(&mut self, edit: impl FnOnce(&mut Scene)) -> Result<()> {
        edit(&mut self.scene);
        self.enter(None, None)
    }

    /// Saves, and then goes to another scene, if the game has asked for that.
    pub(crate) fn change_scene(&mut self) -> Result<()> {
        if let Some(slot) = self.ctx.save_as.take() {
            let game = self.saved_game();
            match game.and_then(|game| self.ctx.save_files.write(&slot, &game)) {
                Ok(()) => log::info!("saved the game as {slot}"),
                Err(error) => log::error!("could not save the game: {error:#}"),
            }
        }
        if let Some(next) = self.ctx.next_scene.take() {
            self.scene = Scene::load(next.scene(), &self.setup)?;
            self.scene_name = next.scene().to_owned();
            self.enter(None, Some(&next))?;
        }
        Ok(())
    }

    /// Lets the game save before the window closes.
    pub(crate) fn close(&mut self) -> Result<()> {
        self.game.closing(&self.world, &mut self.ctx);
        self.ctx.next_scene = None;
        self.change_scene()?;
        self.ctx.settings.write();
        Ok(())
    }

    /// Advances the world by exactly one `time::STEP`.
    pub fn step(&mut self) -> Result<()> {
        for remember in &self.setup.remember {
            remember(&mut self.world);
        }
        let ctx = &mut self.ctx;
        self.camera_before = ctx.shown;
        self.focus_before = ctx.focus_distance;
        if ctx.input.take_press(KeyCode::F2) {
            ctx.flying = !ctx.flying;
        }
        if ctx.flying {
            // The keys steer the camera now, so the game gets none of them.
            let mut input = std::mem::take(&mut ctx.input);
            self.game.step(&mut self.world, ctx);
            ctx.shown.fly(&mut input);
            input.take_scroll();
            ctx.input = input;
        } else {
            self.game.step(&mut self.world, ctx);
            ctx.shown = ctx.camera;
        }
        for plugin in &mut self.plugins {
            plugin.step(&mut self.world, ctx);
        }
        ctx.settings.step();
        ctx.changed.clear();
        settle(&mut self.world, ctx, &self.scene, &self.setup, Vec::new())?;
        self.steps += 1;
        self.change_scene()
    }

    /// The world between the previous step (alpha 0) and the current one (alpha 1).
    pub(crate) fn view(&self, alpha: f32, aspect: f32) -> View<'_> {
        let ctx = &self.ctx;
        let camera = match alpha < 1.0 {
            true => self.camera_before.lerp(&ctx.shown, alpha),
            false => ctx.shown,
        };
        View {
            world: &self.world,
            style: &ctx.style,
            alpha,
            aspect,
            camera,
            focus_distance: self.focus_before + (ctx.focus_distance - self.focus_before) * alpha,
            time: (self.steps as f32 + alpha - 1.0) * STEP,
        }
    }
}

/// The end of a step: objects appear and disappear, children follow their parents, and everything
/// that is new becomes ready. `new` are entities that have just been placed by the layout.
fn settle(
    world: &mut World,
    ctx: &mut Context,
    scene: &Scene,
    setup: &Setup,
    mut new: Vec<Entity>,
) -> Result<()> {
    for mut appearing in std::mem::take(&mut ctx.appearing) {
        let (entity, prefab) = (appearing.entity, &appearing.prefab);
        scene.appear(world, entity, prefab, &mut appearing.own, setup)?;
        if let Some(solids) = &mut ctx.physics
            && let Some(model) = scene.solid(prefab)
            && !world.satisfies::<&ChildOf>(entity)
        {
            let place = world.get::<&Transform>(entity)?.matrix();
            let added = solids.add(model, place, entity);
            added.with_context(|| format!("prefab {prefab} cannot be made solid"))?;
        }
        new.push(entity);
    }
    for entity in std::mem::take(&mut ctx.disappearing) {
        // Asking twice does no harm.
        let _ = world.despawn(entity);
        if let Some(solids) = &mut ctx.physics {
            solids.remove(entity);
        }
    }
    place_children(world)?;
    new.retain(|entity| world.contains(*entity));
    ctx.ready = children_first(world, new)?;
    Ok(())
}

/// A number that is different each time.
fn seconds_now() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(0, |time| time.as_secs())
}
