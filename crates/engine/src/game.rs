//! What a game and a plugin look like to the engine.

use std::{
    any::TypeId,
    collections::{BTreeMap, BTreeSet},
};

use anyhow::{Context as _, Result, anyhow, bail};
use glam::Vec3;
use hecs::{EntityBuilder, World};
use serde::{Serialize, de::DeserializeOwned};

use crate::{
    app::App,
    camera::Camera,
    input::Input,
    menu::{Menu, MenuEvent, MenuStyle, Page},
    plugins::{self, Solids, Sounds},
    render::{MakeFeature, PostOptions},
    ron_fields::parse,
    save::{SaveFiles, SavedGame, SavedKind, SavedKinds},
    settings::Settings,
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

    /// For every picture: menus and everything else on top of the world. egui sometimes calls this
    /// twice to find the right layout, but reports each key and click only once.
    fn ui(&mut self, ui: &mut egui::Ui, world: &World, ctx: &mut Context) {}

    /// Once, before the window closes. The last chance to save.
    fn closing(&mut self, world: &World, ctx: &mut Context) {}
}

/// A feature that a game switches on with `App::plugins`.
#[expect(unused_variables, reason = "most plugins don't need every method")]
pub trait Plugin: 'static {
    fn name(&self) -> &'static str;

    /// Registers components and sections of the style file.
    fn setup(&mut self, setup: &mut Setup) -> Result<()>;

    /// After each step of the game, in the order in which the plugins were added.
    fn step(&mut self, world: &mut World, ctx: &mut Context) {}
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
        None => {
            let known: Vec<_> = known.collect();
            anyhow!(
                "there is no {what} called {name}, only {}",
                known.join(", ")
            )
        }
    }
}

/// Everything apart from the entities that a game works with.
pub struct Context {
    /// Set this to show the world from somewhere else.
    pub camera: Camera,
    /// The point that depth of field keeps sharp.
    pub focus: Vec3,
    pub input: Input,
    pub style: Style,
    /// What the player has chosen. Kept between runs.
    pub settings: Settings,
    pub(crate) physics: Option<Solids>,
    pub(crate) sounds: Option<Sounds>,
    /// While it is open, keys and mouse don't reach the game.
    pub(crate) menu: Page,
    /// The camera that is really used: the game's, or the one flown with F2.
    pub(crate) shown: Camera,
    pub(crate) focus_distance: f32,
    pub(crate) flying: bool,
    /// The scene to go to, as a saved game that may contain no changes.
    pub(crate) next_scene: Option<SavedGame>,
    pub(crate) save_files: SaveFiles,
    /// Where to save the game.
    pub(crate) save_as: Option<String>,
    pub(crate) scene_edited: bool,
    pub(crate) changed: BTreeSet<String>,
    pub(crate) quit: bool,
    pub(crate) headless: bool,
    pub(crate) flags: BTreeSet<&'static str>,
}

impl Context {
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
    /// was marked with `App::saves`. Tests and screenshots write nothing.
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

    /// What was played in the last step. For tests.
    pub fn played(&self) -> &[(String, Option<Vec3>)] {
        self.sounds.as_ref().map_or(&[], |sounds| &sounds.played)
    }

    /// Call this in every `Game::ui`. It opens the menu when someone presses Escape, and draws it.
    pub fn menu<'a>(&mut self, ui: &egui::Ui, menu: &Menu<'a>) -> Option<MenuEvent<'a>> {
        let style = self.style.get::<MenuStyle>();
        let shown = self.menu.show(ui.ctx(), menu, &mut self.settings, style);
        self.quit |= shown.quit;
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
