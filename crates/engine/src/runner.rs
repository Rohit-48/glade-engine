//! Runs a game step by step. `app.rs` does it in real time, `headless.rs` without a window.

use std::{cell::RefCell, collections::BTreeMap};

use anyhow::{Context as _, Result};
use hecs::{Entity, EntityBuilder, World};
use winit::keyboard::KeyCode;

use crate::{
    app::{App, Options},
    asset_path,
    camera::Camera,
    family::{ChildOf, children_first, place_children, place_in_view},
    files::folder,
    game::{Appearing, Context, Game, Plugin, Setup},
    input::Input,
    menu::Page,
    plugins::{Passed, Solids, Weather},
    random::Random,
    render::View,
    save::{Added, Components, SaveFiles, SavedGame, Unsaved},
    scene::{Placed, Scene, Spawned},
    screen::Screen,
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
    is_resting: bool,
    /// Saved games are compared to this. Making it takes longer than comparing.
    fresh: RefCell<Option<Fresh>>,
}

/// The scene as it starts.
struct Fresh {
    scene_number: u32,
    world: World,
    objects: Vec<Entity>,
    /// One object of each prefab that something was added from.
    prefabs: BTreeMap<String, Entity>,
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
        settings.choices = setup.choices.clone();
        settings.numbers = setup.numbers.clone();
        let mut ctx = Context {
            camera,
            focus: glam::Vec3::ZERO,
            input: Input::default(),
            style,
            weather: Weather::CLEAR,
            passed: Passed::default(),
            settings,
            screen: Screen::default(),
            random: Random::new(if headless { 1 } else { seconds_now() }),
            physics: None,
            sounds: setup.channels.is_some().then(Default::default),
            menu: Page::default(),
            paused: false,
            shown: camera,
            drawn: camera,
            aspect: WIDESCREEN,
            focus_distance: NEAREST_FOCUS,
            flying: false,
            quick_look: None,
            cut: false,
            needs_mouse: false,
            appearing: Vec::new(),
            disappearing: Vec::new(),
            ready: Vec::new(),
            next_scene: None,
            save_files: SaveFiles {
                folder,
                kinds: setup.saved.clone(),
                version: app.save_version,
                convert: app.convert,
                writing: None,
            },
            save_as: None,
            scene_edited: false,
            changed: Default::default(),
            missed: Default::default(),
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
            is_resting: false,
            fresh: RefCell::default(),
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
        let mut entities = scene.spawn(&mut world, &self.setup, saved)?;
        let mut physics = match self.setup.physics {
            true => Some(Solids::new(scene, &entities)?),
            false => None,
        };
        for name in saved.iter().flat_map(|game| &game.removed) {
            let object = scene.objects.iter().position(|object| object.name == *name);
            // The layout may have lost it too by now.
            if let Some(object) = object {
                remove(&mut world, physics.as_mut(), entities[object]);
            }
        }
        for added in saved.iter().flat_map(|game| &game.added) {
            if !scene.has_prefab(&added.prefab) {
                let prefab = &added.prefab;
                log::warn!("the saved game has added {prefab}, which is no longer in the scene");
                continue;
            }
            let mut own = EntityBuilder::new();
            own.add(added.place);
            let entity = world.reserve_entity();
            let appearing = Appearing {
                entity,
                prefab: added.prefab.clone(),
                own,
            };
            let saved = Some(&added.components);
            appear(
                &mut world,
                physics.as_mut(),
                scene,
                &self.setup,
                appearing,
                saved,
            )?;
            entities.push(entity);
        }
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
        if let Some(solids) = &mut ctx.physics {
            // A saved game may have them somewhere else than the layout.
            solids.follow(&world);
        }
        let loaded = self.game.loaded(&mut world, ctx);
        ctx.scene_edited = false;
        if loaded.is_ok() {
            for plugin in &mut self.plugins {
                plugin.loaded(&mut world, ctx);
            }
        }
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
        let mut fresh = self.fresh.borrow_mut();
        let fresh = match &mut *fresh {
            Some(fresh) if fresh.scene_number == self.scene_number => fresh,
            old => {
                let mut world = World::new();
                old.insert(Fresh {
                    scene_number: self.scene_number,
                    objects: self.scene.spawn(&mut world, &self.setup, None)?,
                    world,
                    prefabs: BTreeMap::new(),
                })
            }
        };
        let saved = &self.setup.saved;
        let mut game = SavedGame::new(&self.scene_name);
        let mut left = vec![false; self.scene.objects.len()];
        for (entity, placed) in self.world.query::<(Entity, &Placed)>().iter() {
            if is_unsaved(&self.world, entity) {
                continue;
            }
            left[placed.object] = true;
            let before = (&fresh.world, fresh.objects[placed.object]);
            let changed = saved.difference((&self.world, entity), before)?;
            if !changed.is_empty() {
                game.add(&self.scene.objects[placed.object].name, changed);
            }
        }
        let gone = self.scene.objects.iter().zip(left);
        let gone = gone.filter(|(_, left)| !left);
        game.removed = gone.map(|(object, _)| object.name.clone()).collect();

        let mut query = self.world.query::<(Entity, &Spawned, &Transform)>();
        let query = query.iter().filter(|(entity, ..)| {
            saved.worth_saving(&self.world, *entity) && !is_unsaved(&self.world, *entity)
        });
        let mut added: Vec<_> = query.collect();
        // The same things always make the same file, however they got there.
        let order = |place: &Transform| place.position.to_array().map(|x| x + 0.0);
        added.sort_by(|(a, .., at), (b, .., other)| {
            let by_place = order(at).partial_cmp(&order(other));
            by_place.map_or(a.id().cmp(&b.id()), |o| o.then(a.id().cmp(&b.id())))
        });
        for (entity, spawned, place) in added {
            let prefab = self.scene.prefab_of(spawned);
            let before = match fresh.prefabs.get(prefab) {
                Some(entity) => *entity,
                None => {
                    let entity = fresh.world.reserve_entity();
                    let (world, own) = (&mut fresh.world, &mut EntityBuilder::new());
                    let scene = &self.scene;
                    scene.appear(world, entity, prefab, own, None, &self.setup)?;
                    fresh.prefabs.insert(prefab.to_owned(), entity);
                    entity
                }
            };
            let now = (&self.world, entity);
            let mut components = saved.difference(now, (&fresh.world, before))?;
            components.remove("transform");
            game.added.push(Added {
                prefab: prefab.to_owned(),
                place: *place,
                components,
            });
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
            match self.saved_game() {
                Ok(game) => self.ctx.save_files.write(&slot, game),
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
        self.ctx.save_files.finish();
        self.ctx.settings.write();
        Ok(())
    }

    /// The window has lost the focus. The game saves and then stands still, and `step` should not be called
    /// until `wake`.
    pub fn rest(&mut self) -> Result<()> {
        self.is_resting = true;
        self.ctx.input.clear();
        for plugin in &mut self.plugins {
            plugin.rest(true);
        }
        self.game.resting(&mut self.world, &mut self.ctx);
        self.ctx.settings.write();
        self.change_scene()?;
        // From now on anything may happen to the program.
        self.ctx.save_files.finish();
        Ok(())
    }

    /// The window is back in front.
    pub fn wake(&mut self) {
        self.is_resting = false;
        for plugin in &mut self.plugins {
            plugin.rest(false);
        }
    }

    pub(crate) fn is_resting(&self) -> bool {
        self.is_resting
    }

    /// Advances the world by exactly one `time::STEP`.
    pub fn step(&mut self) -> Result<()> {
        for remember in &self.setup.remember {
            remember(&mut self.world);
        }
        let ctx = &mut self.ctx;
        self.camera_before = ctx.shown;
        self.focus_before = ctx.focus_distance;
        self.steps += 1;
        if ctx.paused {
            // Plugins go on, because the settings can change how loud something is. What is ready and which
            // files have changed waits for the game.
            for plugin in &mut self.plugins {
                plugin.step(&mut self.world, ctx);
            }
            ctx.settings.step();
            ctx.missed.append(&mut ctx.changed);
            if std::mem::take(&mut ctx.cut) {
                self.camera_before = ctx.shown;
            }
            return self.change_scene();
        }
        ctx.changed.append(&mut ctx.missed);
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
        if let Some(solids) = &mut ctx.physics {
            solids.follow(&self.world);
        }
        for plugin in &mut self.plugins {
            plugin.step(&mut self.world, ctx);
        }
        if std::mem::take(&mut ctx.cut) {
            self.camera_before = ctx.shown;
        }
        ctx.settings.step();
        ctx.changed.clear();
        settle(&mut self.world, ctx, &self.scene, &self.setup, Vec::new())?;
        self.change_scene()
    }

    /// The world between the previous step (alpha 0) and the current one (alpha 1).
    pub(crate) fn view(&self, alpha: f32, aspect: f32) -> View<'_> {
        let ctx = &self.ctx;
        let simulated = match alpha < 1.0 {
            true => self.camera_before.lerp(&ctx.shown, alpha),
            false => ctx.shown,
        };
        // Moving is smooth because it is blended, but that shows it a little late. For turning with the mouse
        // that would feel heavy, so this always takes the newest angles, and what the mouse has done since.
        let mut camera = simulated;
        if let Some(speed) = ctx.quick_look {
            (camera.yaw, camera.pitch) = (ctx.shown.yaw, ctx.shown.pitch);
            camera.turn(ctx.input.look() * speed);
        }
        View {
            world: &self.world,
            style: &ctx.style,
            weather: ctx.weather,
            passed: ctx.passed,
            alpha,
            aspect,
            camera,
            simulated: (!ctx.flying).then_some(simulated),
            focus_distance: self.focus_before + (ctx.focus_distance - self.focus_before) * alpha,
            time: (self.steps as f32 + alpha - 1.0) * STEP,
            resolution: ctx.screen.resolution(),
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
    for appearing in std::mem::take(&mut ctx.appearing) {
        new.push(appearing.entity);
        appear(world, ctx.physics.as_mut(), scene, setup, appearing, None)?;
    }
    for entity in std::mem::take(&mut ctx.disappearing) {
        remove(world, ctx.physics.as_mut(), entity);
    }
    place_in_view(world, &ctx.camera);
    place_children(world)?;
    new.retain(|entity| world.contains(*entity));
    ctx.ready = children_first(world, new)?;
    Ok(())
}

/// Puts something into the world that is not in the layout. `saved` are fields from a saved game.
fn appear(
    world: &mut World,
    solids: Option<&mut Solids>,
    scene: &Scene,
    setup: &Setup,
    mut appearing: Appearing,
    saved: Option<&Components>,
) -> Result<()> {
    let (entity, prefab) = (appearing.entity, &appearing.prefab);
    scene.appear(world, entity, prefab, &mut appearing.own, saved, setup)?;
    if let Some(solids) = solids
        && let Some((model, solidity)) = scene.solid(prefab)
        && !world.satisfies::<&ChildOf>(entity)
    {
        let place = world.get::<&Transform>(entity)?.matrix();
        let added = solids.add(model, place, entity, solidity);
        added.with_context(|| format!("prefab {prefab} cannot be made solid"))?;
    }
    Ok(())
}

/// Whether an object or something that it belongs to is marked as `Unsaved`.
fn is_unsaved(world: &World, mut entity: Entity) -> bool {
    loop {
        if world.satisfies::<&Unsaved>(entity) {
            return true;
        }
        match world.get::<&ChildOf>(entity) {
            Ok(child) => entity = child.parent,
            Err(_) => return false,
        }
    }
}

fn remove(world: &mut World, solids: Option<&mut Solids>, entity: Entity) {
    // Asking twice does no harm.
    let _ = world.despawn(entity);
    if let Some(solids) = solids {
        solids.remove(entity);
    }
}

/// A number that is different each time.
fn seconds_now() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(0, |time| time.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_belongs_to_something_unsaved_is_not_saved_either() {
        let mut world = World::new();
        let child = |parent| ChildOf::new(parent, Transform::default());
        let bag = world.spawn((Unsaved,));
        let purse = world.spawn((child(bag),));
        let coin = world.spawn((child(purse),));
        let table = world.spawn((0,));
        let cup = world.spawn((child(table),));
        for (entity, expected) in [
            (bag, true),
            (purse, true),
            (coin, true),
            (table, false),
            (cup, false),
        ] {
            assert_eq!(is_unsaved(&world, entity), expected);
        }
    }
}
