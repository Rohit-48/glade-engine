//! What a game and a plugin look like to the engine.

use std::{
    any::TypeId,
    collections::{BTreeMap, BTreeSet},
};

use anyhow::{Context as _, Result, anyhow, bail};
use glam::{Vec2, Vec3};
use hecs::{DynamicBundle, Entity, EntityBuilder, World};
use serde::{Serialize, de::DeserializeOwned};

use crate::{
    app::App,
    camera::Camera,
    input::Input,
    menu::{Menu, MenuEvent, MenuStyle, Page},
    pick::Ray,
    plugins::{self, Passed, Solids, Sounds, Weather},
    random::Random,
    render::{MakeFeature, PostOptions},
    ron_fields::parse,
    save::{SaveFiles, SavedGame, SavedKind, SavedKinds},
    scene::{Hidden, OnlyShadow, Tint},
    screen::Screen,
    settings::{Choice, Number, Settings},
    style::{Section, Style},
    time::STEP,
    transform::{Blend, Transform, remember},
};

/// A game. The engine calls these in a fixed order, always from one thread.
#[expect(unused_variables, reason = "most games don't need every method")]
pub trait Game: 'static {
    /// Once, when the program starts. It has to choose the first scene with `Context::load_scene`
    /// or `Context::load`.
    fn start(&mut self, world: &mut World, ctx: &mut Context);

    /// Each time the objects of a scene have appeared, also after its file was edited. If this
    /// fails after an edit, the old scene stays.
    fn loaded(&mut self, world: &mut World, ctx: &mut Context) -> Result<()> {
        Ok(())
    }

    /// Exactly 60 times per second, whatever the frame rate.
    fn step(&mut self, world: &mut World, ctx: &mut Context);

    /// For every picture: labels, menus and everything else on top of the world. egui sometimes calls this
    /// twice to find the right layout, but reports each key and click only once.
    fn ui(&mut self, ui: &mut egui::Ui, world: &World, ctx: &mut Context) {}

    /// The window has lost the focus, and the game rests until it is back. Called right away, so this is
    /// the moment to save. Only with `App::rest_without_focus`.
    fn resting(&mut self, world: &mut World, ctx: &mut Context) {}

    /// Once, before the window closes. The last chance to save.
    fn closing(&mut self, world: &World, ctx: &mut Context) {}
}

/// A feature that a game switches on with `App::plugins`.
#[expect(unused_variables, reason = "most plugins don't need every method")]
pub trait Plugin: 'static {
    fn name(&self) -> &'static str;

    /// Registers components and sections of the style file.
    fn setup(&mut self, setup: &mut Setup) -> Result<()>;

    /// After `Game::loaded`.
    fn loaded(&mut self, world: &mut World, ctx: &mut Context) {}

    /// After each step of the game, in the order in which the plugins were added.
    fn step(&mut self, world: &mut World, ctx: &mut Context) {}

    /// The game rests from now on, or goes on. There are no steps while it rests.
    fn rest(&mut self, is_resting: bool) {}
}

/// One plugin or several, in brackets.
pub trait Plugins {
    fn add_to(self, list: &mut Vec<Box<dyn Plugin>>);
}

impl<P: Plugin> Plugins for P {
    fn add_to(self, list: &mut Vec<Box<dyn Plugin>>) {
        list.push(Box::new(self));
    }
}

macro_rules! plugins_in_brackets {
    ($($name:ident)+) => {
        impl<$($name: Plugins),+> Plugins for ($($name,)+) {
            fn add_to(self, list: &mut Vec<Box<dyn Plugin>>) {
                #[expect(non_snake_case, reason = "each type names its value")]
                let ($($name,)+) = self;
                $($name.add_to(list);)+
            }
        }
    };
}
plugins_in_brackets!(A B);
plugins_in_brackets!(A B C);
plugins_in_brackets!(A B C D);
plugins_in_brackets!(A B C D E);
plugins_in_brackets!(A B C D E F);
plugins_in_brackets!(A B C D E F G);
plugins_in_brackets!(A B C D E F G H);
plugins_in_brackets!(A B C D E F G H I);
plugins_in_brackets!(A B C D E F G H I J);
plugins_in_brackets!(A B C D E F G H I J K);
plugins_in_brackets!(A B C D E F G H I J K L);
plugins_in_brackets!(A B C D E F G H I J K L M);
plugins_in_brackets!(A B C D E F G H I J K L M N);
plugins_in_brackets!(A B C D E F G H I J K L M N O);
plugins_in_brackets!(A B C D E F G H I J K L M N O P);

/// Data on an entity that a scene file can fill in. Fields that the file leaves out keep their
/// default.
pub trait Component: hecs::Component + Default + DeserializeOwned {}

impl<T: hecs::Component + Default + DeserializeOwned> Component for T {}

type Attach = fn(&str, &mut EntityBuilder) -> Result<()>;

/// Everything the game and its plugins have registered.
#[derive(Default)]
pub struct Setup {
    pub(crate) style: Style,
    components: BTreeMap<&'static str, Attach>,
    names: BTreeMap<TypeId, &'static str>,
    pub(crate) saved: SavedKinds,
    pub(crate) remember: Vec<fn(&mut World)>,
    pub(crate) features: Vec<MakeFeature>,
    pub(crate) physics: bool,
    /// The audio channels. None without the plugin `Audio`.
    pub(crate) channels: Option<Vec<String>>,
    pub(crate) post: PostOptions,
    pub(crate) choices: Vec<Choice>,
    pub(crate) numbers: Vec<Number>,
    /// Names of the plugins.
    pub(crate) plugins: Vec<&'static str>,
}

impl Setup {
    /// Lets scene files attach this component by name.
    pub fn component<T: Component>(&mut self, name: &'static str) {
        let attach: Attach = |text, entity| {
            entity.add(parse::<T>(text)?);
            Ok(())
        };
        let old = self.components.insert(name, attach);
        assert!(old.is_none(), "there are two components called {name}");
        self.names.insert(TypeId::of::<T>(), name);
    }

    /// Marks a component as part of a saved game.
    pub fn saves<T: Component + Serialize>(&mut self) {
        let name = match self.names.get(&TypeId::of::<T>()) {
            Some(name) => name,
            None if TypeId::of::<T>() == TypeId::of::<Transform>() => "transform",
            None => panic!("{} has to be a component first", std::any::type_name::<T>()),
        };
        self.saved.0.insert(name, SavedKind::of::<T>(name));
    }

    /// Adds a section to `style.ron` and to the F1 panel.
    pub fn style<T: Section>(&mut self) {
        self.style.add::<T>();
    }

    /// Lets the player choose a number, see `App::number`.
    pub fn number(
        &mut self,
        name: &'static str,
        (least, most, default): (f32, f32, f32),
        step: f32,
        unit: &'static str,
    ) {
        assert!(
            least < most && (least..=most).contains(&default),
            "{name} needs other limits"
        );
        self.numbers.push(Number {
            name,
            least,
            most,
            default,
            step,
            unit,
        });
    }

    /// Lets the player choose one of several options, see `App::choice`.
    pub fn choice(&mut self, name: &'static str, options: &'static [&'static str]) {
        assert!(!options.is_empty(), "{name} needs options");
        self.choices.push(Choice { name, options });
    }

    /// Shows this component between its last two states, for smooth movement on any screen.
    pub(crate) fn blend<T: Blend>(&mut self) {
        self.remember.push(remember::<T>);
    }

    pub(crate) fn attach(&self, name: &str, text: &str, entity: &mut EntityBuilder) -> Result<()> {
        let Some(attach) = self.components.get(name) else {
            bail!(missing("component", name, self.components.keys().copied()));
        };
        attach(text, entity).with_context(|| format!("component {name}"))
    }
}

/// Explains a name that nobody registered.
pub(crate) fn missing<'a>(
    what: &str,
    name: &str,
    known: impl Iterator<Item = &'a str>,
) -> anyhow::Error {
    match plugins::owner(name) {
        Some(plugin) => anyhow!("{what} {name} belongs to the plugin {plugin}, which is off"),
        None => unknown(what, name, known),
    }
}

/// Explains a name that is not in a list.
pub(crate) fn unknown<'a>(
    what: &str,
    name: &str,
    known: impl Iterator<Item = &'a str>,
) -> anyhow::Error {
    let known: Vec<_> = known.collect();
    let known = known.join(", ");
    anyhow!("there is no {what} called {name}, only {known}")
}

/// Everything apart from the entities that a game works with.
pub struct Context {
    /// Set this to show the world from somewhere else.
    pub camera: Camera,
    /// The point that depth of field keeps sharp.
    pub focus: Vec3,
    pub input: Input,
    pub style: Style,
    /// Set this to change the weather. Needs the plugin `ShowWeather`.
    pub weather: Weather,
    pub(crate) passed: Passed,
    /// What the player has chosen. Kept between runs.
    pub settings: Settings,
    /// Frame limit, resolution, and whether the window stays in front.
    pub screen: Screen,
    /// Starts with another number each time, except in tests and screenshots.
    pub random: Random,
    pub(crate) physics: Option<Solids>,
    pub(crate) sounds: Option<Sounds>,
    /// While it is open, keys and mouse don't reach the game.
    pub(crate) menu: Page,
    /// An open menu holds the game.
    pub(crate) paused: bool,
    /// The camera that is really used: the game's, or the one flown with F2.
    pub(crate) shown: Camera,
    /// The camera of the picture that is being drawn, between two steps.
    pub(crate) drawn: Camera,
    /// Width of the picture divided by its height.
    pub(crate) aspect: f32,
    pub(crate) focus_distance: f32,
    pub(crate) flying: bool,
    /// Radians per unit of mouse movement, while the mouse turns the view directly.
    pub(crate) quick_look: Option<f32>,
    /// The next picture doesn't glide there from the last one.
    pub(crate) cut: bool,
    /// Something outside of the game, like the F1 panel, needs a free mouse.
    pub(crate) needs_mouse: bool,
    pub(crate) appearing: Vec<Appearing>,
    pub(crate) disappearing: Vec<Entity>,
    pub(crate) ready: Vec<Entity>,
    /// The scene to go to, as a saved game that may contain no changes.
    pub(crate) next_scene: Option<SavedGame>,
    pub(crate) save_files: SaveFiles,
    /// Where to save the game.
    pub(crate) save_as: Option<String>,
    pub(crate) scene_edited: bool,
    pub(crate) changed: BTreeSet<String>,
    /// The same for changes that the game hasn't heard of, because it was paused.
    pub(crate) missed: BTreeSet<String>,
    pub(crate) quit: bool,
    pub(crate) headless: bool,
    pub(crate) flags: BTreeSet<&'static str>,
}

/// An object that will be there at the end of the step.
pub(crate) struct Appearing {
    pub entity: Entity,
    pub prefab: String,
    pub own: EntityBuilder,
}

impl Context {
    /// Adds an object made from a prefab of the scene file, at the end of this step. `own` are
    /// components that differ from those of the prefab, such as `(Transform::at(place),)`. The entity
    /// can be passed around right away.
    pub fn spawn(&mut self, world: &World, prefab: &str, own: impl DynamicBundle) -> Entity {
        let entity = world.reserve_entity();
        let mut components = EntityBuilder::new();
        components.add_bundle(own);
        self.appearing.push(Appearing {
            entity,
            prefab: prefab.to_owned(),
            own: components,
        });
        entity
    }

    /// Removes an object and all its children, at the end of this step.
    pub fn despawn(&mut self, entity: Entity) {
        self.disappearing.push(entity);
    }

    /// Objects that have appeared since the last step, from the layout or spawned. Children come
    /// before their parents, so an object in this list is complete.
    pub fn ready(&self) -> &[Entity] {
        &self.ready
    }

    /// The line of sight through the mouse, for `pick`. None while the mouse is somewhere else.
    pub fn pointer_ray(&self) -> Option<Ray> {
        let pointer = self.input.pointer().filter(|_| !self.menu.is_open())?;
        Some(self.shown.ray(pointer, self.aspect))
    }

    /// Where a place in the world is on the screen, in the units of `Input::point_at`.
    pub fn on_screen(&self, place: Vec3) -> Option<Vec2> {
        self.shown.project(place, self.aspect)
    }

    /// Shows the next picture right from where the camera is then, instead of gliding there. For somebody who
    /// is suddenly somewhere else.
    pub fn cut(&mut self) {
        self.cut = true;
    }

    /// Draws text or anything else right above a place in the world. `id` tells labels apart, for
    /// example the entity it belongs to. The mouse goes through it.
    pub fn label(
        &self,
        ui: &egui::Ui,
        id: impl std::hash::Hash + std::fmt::Debug,
        place: Vec3,
        contents: impl FnOnce(&mut egui::Ui),
    ) {
        let Some(at) = self.drawn.project(place, self.aspect) else {
            return;
        };
        let screen = ui.ctx().content_rect();
        let at = screen.center() + egui::vec2(at.x, -at.y) * screen.size() / 2.0;
        egui::Area::new(egui::Id::unique(("label", id)))
            .order(egui::Order::Background)
            .fixed_pos(at)
            .pivot(egui::Align2::CENTER_BOTTOM)
            .interactable(false)
            .constrain(false)
            .fade_in(false)
            .show(ui.ctx(), contents);
    }

    /// Whether a file or folder of the game's own, directly in `assets/`, has just changed. See
    /// `read_asset`.
    pub fn asset_changed(&self, name: &str) -> bool {
        self.changed.contains(name)
    }

    /// Replaces all entities by those of `assets/scenes/<name>.ron`, at the end of this step.
    pub fn load_scene(&mut self, name: &str) {
        self.next_scene = Some(SavedGame::new(name));
    }

    /// Goes on with a saved game, at the end of this step. Returns false if there is none. One that
    /// can't be used is renamed and counts as none.
    pub fn load(&mut self, slot: &str) -> bool {
        let game = self.save_files.read(slot, &mut self.settings);
        let found = game.is_some();
        self.next_scene = game.or(self.next_scene.take());
        found
    }

    /// Saves what has changed in the scene, at the end of this step. That is every component that
    /// was marked with `App::saves`, and which objects of the layout are gone. An object that was spawned
    /// is saved too if it has such a component, apart from its `Transform`. `Unsaved` keeps something out.
    /// What it can't save is who is whose child, and components that no scene file could attach: put those
    /// back in `Game::loaded` or when the object is in `ready`. Tests and screenshots write nothing.
    pub fn save(&mut self, slot: &str) {
        self.save_as = Some(slot.to_owned());
    }

    /// Plays a sound from `assets/audio.ron`: at a place in the world, or `None` for music and the
    /// like. Starting a loop that is already playing changes nothing. Needs the plugin `Audio`.
    pub fn play(&mut self, name: &str, place: impl Into<Option<Vec3>>) {
        let sounds = self.sounds.as_mut();
        let sounds = sounds.expect("the game plays sounds, but the plugin Audio is off");
        sounds.asked.push((name.to_owned(), place.into()));
    }

    /// Turns a loop down, from 1, as loud as in `assets/audio.ron`, to 0, silent. Also for one that starts
    /// later. Needs the plugin `Audio`.
    pub fn set_loudness(&mut self, name: &str, loudness: f32) {
        let sounds = self.sounds.as_mut();
        let sounds = sounds.expect("the game plays sounds, but the plugin Audio is off");
        match sounds.loudness.get_mut(name) {
            Some(old) => *old = loudness,
            None => _ = sounds.loudness.insert(name.to_owned(), loudness),
        }
    }

    /// Whether the plugin `Audio` is on.
    pub(crate) fn has_sounds(&self) -> bool {
        self.sounds.is_some()
    }

    /// What was played in the last step. For tests.
    pub fn played(&self) -> &[(String, Option<Vec3>)] {
        self.sounds.as_ref().map_or(&[], |sounds| &sounds.played)
    }

    /// Call this in every `Game::ui`. It opens the menu when someone presses Escape, and draws it.
    pub fn menu<'a>(&mut self, ui: &egui::Ui, menu: &Menu<'a>) -> Option<MenuEvent<'a>> {
        let style = self.style.get::<MenuStyle>();
        let shown = self.menu.show(ui.ctx(), menu, &mut self.settings, style);
        self.quit |= shown.quit;
        self.paused = menu.pauses && self.menu.is_open();
        shown.event
    }

    /// Shows the menu, for example when the game starts.
    pub fn open_menu(&mut self) {
        self.menu = Page::Main;
    }

    pub fn is_menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// In `Game::loaded`: true if the scene that was already running has been edited.
    pub fn scene_edited(&self) -> bool {
        self.scene_edited
    }

    /// Seconds per step. Always the same, so everything moves at one speed on every computer.
    pub fn dt(&self) -> f32 {
        STEP
    }

    /// Solid things. Needs the plugin `Physics`.
    pub fn physics(&self) -> &Solids {
        let physics = self.physics.as_ref();
        physics.expect("the game uses physics, but the plugin Physics is off or no scene is loaded")
    }

    /// Closes the window.
    pub fn quit(&mut self) {
        self.quit = true;
    }

    /// True while someone flies around with F2. The game gets no input then.
    pub fn is_flying(&self) -> bool {
        self.flying
    }

    /// Whether an option registered with `App::flag` was given on the command line.
    pub fn flag(&self, name: &str) -> bool {
        self.flags.contains(name)
    }
}

impl App {
    /// Collects what the game and its plugins register.
    pub(crate) fn set_up(&mut self) -> Result<Setup> {
        let mut setup = std::mem::take(&mut self.setup);
        setup.component::<Tint>("tint");
        setup.component::<Hidden>("hidden");
        setup.component::<OnlyShadow>("only_shadow");
        setup.blend::<Transform>();
        setup.blend::<crate::animation::Pose>();
        setup.plugins = self.plugins.iter().map(|plugin| plugin.name()).collect();
        for plugin in &mut self.plugins {
            plugin
                .setup(&mut setup)
                .with_context(|| format!("plugin {}", plugin.name()))?;
        }
        Ok(setup)
    }
}
