//! What a game and a plugin look like to the engine.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, anyhow, bail};
use glam::Vec3;
use hecs::{EntityBuilder, World};
use serde::de::DeserializeOwned;

use crate::{
    app::App,
    camera::Camera,
    input::Input,
    plugins::{self, Solids},
    render::{MakeFeature, PostOptions},
    ron_fields::parse,
    style::{Section, Style},
    time::STEP,
    transform::{Blend, remember},
};

/// A game. The engine calls these in a fixed order, always from one thread.
#[expect(unused_variables, reason = "most games don't need every method")]
pub trait Game: 'static {
    /// Once, when the program starts. It has to choose the first scene with `Context::load_scene`.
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
    pub(crate) remember: Vec<fn(&mut World)>,
    pub(crate) features: Vec<MakeFeature>,
    pub(crate) physics: bool,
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
    /// While true, keys and mouse only reach the user interface.
    pub ui_takes_input: bool,
    pub style: Style,
    pub(crate) physics: Option<Solids>,
    /// The camera that is really used: the game's, or the one flown with F2.
    pub(crate) shown: Camera,
    pub(crate) focus_distance: f32,
    pub(crate) flying: bool,
    pub(crate) next_scene: Option<String>,
    pub(crate) scene_edited: bool,
    pub(crate) changed: BTreeSet<String>,
    pub(crate) quit: bool,
    pub(crate) headless: bool,
    pub(crate) flags: BTreeSet<&'static str>,
    pub(crate) folder: PathBuf,
}

impl Context {
    /// Replaces all entities by those of `assets/scenes/<name>.ron`, at the end of this step.
    pub fn load_scene(&mut self, name: &str) {
        self.next_scene = Some(name.to_owned());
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

    /// True for screenshots and tests, which should not depend on settings or saved games.
    pub fn is_headless(&self) -> bool {
        self.headless
    }

    /// Whether an option registered with `App::flag` was given on the command line.
    pub fn flag(&self, name: &str) -> bool {
        self.flags.contains(name)
    }

    /// True for one step after something in this folder of `assets/` has changed. Scenes, models,
    /// textures and the style reload by themselves.
    pub fn folder_changed(&self, folder: &str) -> bool {
        self.changed.contains(folder)
    }

    /// Where the game may write files. The folder it is installed in can be read-only.
    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

pub(crate) fn folder(app_name: &str) -> PathBuf {
    match std::env::var_os("APPDATA") {
        Some(data) => PathBuf::from(data).join(app_name),
        None => PathBuf::from("."),
    }
}

impl App {
    /// Collects what the game and its plugins register.
    pub(crate) fn set_up(&mut self) -> Result<Setup> {
        let mut setup = std::mem::take(&mut self.setup);
        setup.blend::<crate::Transform>();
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
