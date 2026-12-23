//! Saved games. A saved game is a list of differences from a scene file: for each object, the
//! fields of saved components that no longer have the value they started with, and which objects were
//! added or removed. Everything else still comes from the scene file, so improving a scene also improves
//! games that are under way.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    thread::JoinHandle,
};

use anyhow::{Context as _, Result, bail, ensure};
use hecs::{Entity, EntityBuilder, World};
use ron::value::RawValue;
use serde::{Deserialize, Serialize};

use crate::{
    asset_path, files,
    game::Component,
    ron_fields::{Fields, parse},
    settings::Settings,
    transform::Transform,
};

/// Reads the text of an older saved game, see `App::save_version`.
pub type Convert =
    fn(version: u32, text: &str, settings: &mut Settings) -> Result<Option<SavedGame>>;

/// Fields of components as text, by name of the component.
pub(crate) type Components = BTreeMap<String, Box<RawValue>>;

/// A scene and what has changed in it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SavedGame {
    scene: String,
    /// By name of the object in the layout, then by name of the component.
    objects: BTreeMap<String, Components>,
    pub(crate) added: Vec<Added>,
    /// Names of objects in the layout that are gone.
    pub(crate) removed: Vec<String>,
}

/// An object that is not in the layout.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Added {
    pub prefab: String,
    pub place: Transform,
    /// What is different from the prefab.
    pub components: Components,
}

/// Keeps an object and its children out of saved games, as if they were gone already.
#[derive(Debug, Clone, Copy, Default)]
pub struct Unsaved;

impl SavedGame {
    /// The scene as it starts.
    pub fn new(scene: &str) -> Self {
        Self {
            scene: scene.to_owned(),
            ..Default::default()
        }
    }

    /// Changes a component of one object. `fields` can be any struct with some of its fields.
    pub fn set(&mut self, object: &str, component: &str, fields: &impl Serialize) -> Result<()> {
        let fields = RawValue::from_rust(fields)?;
        let object = self.objects.entry(object.to_owned()).or_default();
        object.insert(component.to_owned(), fields);
        Ok(())
    }

    pub(crate) fn add(&mut self, object: &str, components: Components) {
        self.objects.insert(object.to_owned(), components);
    }

    pub(crate) fn scene(&self) -> &str {
        &self.scene
    }

    pub(crate) fn object(&self, name: &str) -> Option<&Components> {
        self.objects.get(name)
    }

    pub(crate) fn object_names(&self) -> impl Iterator<Item = &str> {
        self.objects.keys().map(String::as_str)
    }

    /// Reads what is in a file, for example to test that an old one still works.
    pub fn from_text(text: &str) -> Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct File {
            #[serde(rename = "version")]
            _version: u32,
            scene: String,
            objects: BTreeMap<String, Components>,
            #[serde(default)]
            added: Vec<Added>,
            #[serde(default)]
            removed: Vec<String>,
        }
        let File {
            scene,
            objects,
            added,
            removed,
            ..
        } = parse(text)?;
        Ok(Self {
            scene,
            objects,
            added,
            removed,
        })
    }

    fn to_text(&self, version: u32) -> Result<String> {
        let mut text = format!(
            "(\n    version: {version},\n    scene: {},\n    objects: {{\n",
            ron::to_string(&self.scene)?
        );
        for (object, components) in &self.objects {
            let (object, components) = (ron::to_string(object)?, list(components)?);
            text += &format!("        {object}: {components},\n");
        }
        text += "    },\n";
        if !self.added.is_empty() {
            text += "    added: [\n";
            for added in &self.added {
                let prefab = ron::to_string(&added.prefab)?;
                let (place, components) = (ron::to_string(&added.place)?, list(&added.components)?);
                text += &format!(
                    "        (prefab: {prefab}, place: {place}, components: {components}),\n"
                );
            }
            text += "    ],\n";
        }
        if !self.removed.is_empty() {
            text += &format!("    removed: {},\n", ron::to_string(&self.removed)?);
        }
        Ok(text + ")\n")
    }
}

fn list(components: &Components) -> Result<String> {
    let mut text = "{\n".to_owned();
    for (component, fields) in components {
        let name = ron::to_string(component)?;
        text += &format!("            {name}: {},\n", fields.get_ron());
    }
    Ok(text + "        }")
}

/// What the engine can do with a component that is marked as saved.
#[derive(Clone, Copy)]
pub(crate) struct SavedKind {
    pub name: &'static str,
    /// The component as text.
    read: fn(&World, Entity) -> Option<Result<String>>,
    /// Puts saved fields on top of the ones it has.
    apply: fn(&str, &mut EntityBuilder) -> Result<()>,
}

impl SavedKind {
    pub fn of<T: Component + Serialize>(name: &'static str) -> Self {
        Self {
            name,
            read: |world, entity| {
                let component = world.get::<&T>(entity).ok()?;
                Some(ron::to_string(&*component).map_err(Into::into))
            },
            apply: |patch, entity| {
                let now = match entity.get::<&T>() {
                    Some(component) => ron::to_string(component)?,
                    None => ron::to_string(&T::default())?,
                };
                entity.add(parse::<T>(&merge(&now, patch)?)?);
                Ok(())
            },
        }
    }
}

/// The components that are marked as saved.
#[derive(Clone, Default)]
pub(crate) struct SavedKinds(pub BTreeMap<&'static str, SavedKind>);

impl SavedKinds {
    /// Whether an object that is not in the layout belongs into a saved game. Its place alone is no
    /// reason: nearly everything has one.
    pub fn worth_saving(&self, world: &World, entity: Entity) -> bool {
        let mut kinds = self.0.values().filter(|kind| kind.name != "transform");
        kinds.any(|kind| (kind.read)(world, entity).is_some())
    }

    /// What is different between an object as it is and as it started.
    pub fn difference(
        &self,
        (world, entity): (&World, Entity),
        (start_world, start): (&World, Entity),
    ) -> Result<Components> {
        let mut changed = BTreeMap::new();
        for kind in self.0.values() {
            let Some(now) = (kind.read)(world, entity).transpose()? else {
                continue;
            };
            let start = (kind.read)(start_world, start).transpose()?;
            if let Some(patch) = difference(&now, start.as_deref())? {
                let patch = RawValue::from_boxed_ron(patch.into())?;
                changed.insert(kind.name.to_owned(), patch);
            }
        }
        Ok(changed)
    }

    /// Changes the components of an object that is about to be spawned.
    pub fn apply(&self, patch: &Components, entity: &mut EntityBuilder) -> Result<()> {
        for (name, fields) in patch {
            let Some(kind) = self.0.get(name.as_str()) else {
                bail!("the component {name} is not one that is saved");
            };
            (kind.apply)(fields.get_ron(), entity).with_context(|| format!("component {name}"))?;
        }
        Ok(())
    }
}

/// The fields that have changed. A value without named fields counts as one.
fn difference(now: &str, start: Option<&str>) -> Result<Option<String>> {
    if start == Some(now) {
        return Ok(None);
    }
    let fields = |text: &str| parse::<Fields>(text).ok();
    let (Some(Fields(now_fields)), start) = (fields(now), start.and_then(fields)) else {
        return Ok(Some(now.to_owned()));
    };
    let start = start.map(|Fields(fields)| fields).unwrap_or_default();
    let changed = now_fields
        .into_iter()
        .filter(|(name, value)| start.get(name) != Some(value));
    Ok(Some(to_text(changed)))
}

/// `patch` on top of `now`, field by field.
pub(crate) fn merge(now: &str, patch: &str) -> Result<String> {
    let (Ok(Fields(mut now)), Ok(Fields(patch))) = (parse(now), parse(patch)) else {
        return Ok(patch.to_owned());
    };
    now.extend(patch);
    Ok(to_text(now))
}

fn to_text(fields: impl IntoIterator<Item = (String, Box<RawValue>)>) -> String {
    let fields = fields.into_iter();
    let fields: Vec<_> = fields
        .map(|(name, value)| format!("{name}: {}", value.get_ron().trim()))
        .collect();
    format!("({})", fields.join(", "))
}

/// Reads and writes saved games.
pub(crate) struct SaveFiles {
    /// None in tests and screenshots, which neither read nor write any.
    pub folder: Option<PathBuf>,
    pub kinds: SavedKinds,
    pub version: u32,
    pub convert: Option<Convert>,
    /// Writes the last file. A disk can take its time, and the game should not stutter meanwhile.
    pub writing: Option<JoinHandle<()>>,
}

impl SaveFiles {
    fn path(&self, slot: &str) -> Option<PathBuf> {
        assert!(slot != "settings", "this name belongs to the settings");
        Some(self.folder.as_ref()?.join(format!("{slot}.ron")))
    }

    /// Starts to write. The file is only sure to be there after `finish`.
    pub fn write(&mut self, slot: &str, game: SavedGame) {
        let Some(path) = self.path(slot) else {
            return;
        };
        // Two at once could end in the wrong order.
        self.finish();
        let version = self.version;
        self.writing = Some(std::thread::spawn(move || {
            let text = game.to_text(version);
            match text.and_then(|text| files::write(&path, &text)) {
                // Some games save every few seconds.
                Ok(()) => log::debug!("saved {}", path.display()),
                Err(error) => log::error!("could not save the game: {error:#}"),
            }
        }));
    }

    /// Waits until everything is written.
    pub fn finish(&mut self) {
        if let Some(writing) = self.writing.take()
            && writing.join().is_err()
        {
            log::error!("could not save the game");
        }
    }

    /// None if there is no saved game, or one that can't be used. That one is set aside.
    pub fn read(&mut self, slot: &str, settings: &mut Settings) -> Option<SavedGame> {
        self.finish();
        let path = self.path(slot)?;
        self.try_read(&path, settings).unwrap_or_else(|error| {
            files::set_aside(&path, &error);
            None
        })
    }

    fn try_read(&self, path: &Path, settings: &mut Settings) -> Result<Option<SavedGame>> {
        /// The rest of the file may look different in another version, so this is read first.
        #[derive(Deserialize)]
        struct Header {
            version: u32,
        }
        let Some(text) = files::read(path)? else {
            return Ok(None);
        };
        let Header { version } = parse(&text)?;
        ensure!(
            version <= self.version,
            "it comes from a newer game: it has version {version}, this one reads up to {}",
            self.version
        );
        if version == self.version {
            let game = SavedGame::from_text(&text)?;
            self.check(&game)?;
            return Ok(Some(game));
        }
        let Some(convert) = self.convert else {
            bail!("nothing converts version {version}, see App::save_version");
        };
        let game = convert(version, &text, settings)?;
        // The old file goes only when everything from it is safe somewhere else.
        settings.write();
        match &game {
            Some(game) => {
                self.check(game)?;
                files::write(path, &game.to_text(self.version)?)?;
            }
            None => std::fs::remove_file(path)?,
        }
        log::info!("converted {} from version {version}", path.display());
        Ok(game)
    }

    /// Finds mistakes now, while the file can still be set aside.
    fn check(&self, game: &SavedGame) -> Result<()> {
        let scene = asset_path("scenes").join(format!("{}.ron", game.scene));
        ensure!(scene.is_file(), "there is no scene {}", game.scene);
        for (object, patch) in &game.objects {
            self.kinds
                .apply(patch, &mut EntityBuilder::new())
                .with_context(|| format!("object {object}"))?;
        }
        for added in &game.added {
            self.kinds
                .apply(&added.components, &mut EntityBuilder::new())
                .with_context(|| format!("added {}", added.prefab))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Transform, files::TestFolder};
    use glam::Vec3;

    #[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
    #[serde(default, deny_unknown_fields)]
    struct Door {
        open: bool,
        key: Option<String>,
        speed: f32,
    }

    #[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
    struct Coins(u32);

    fn kinds() -> SavedKinds {
        let kinds = [
            SavedKind::of::<Transform>("transform"),
            SavedKind::of::<Door>("door"),
            SavedKind::of::<Coins>("coins"),
        ];
        SavedKinds(kinds.map(|kind| (kind.name, kind)).into())
    }

    fn door(speed: f32) -> Door {
        Door {
            open: false,
            key: Some("red".into()),
            speed,
        }
    }

    #[test]
    fn only_changed_fields_are_saved_and_the_rest_follows_the_scene() {
        let (kinds, mut world, mut start) = (kinds(), World::new(), World::new());
        let place = Transform::default();
        let before = start.spawn((door(1.0), place, Coins(1)));
        let now = world.spawn((door(1.0), place, Coins(1)));
        let same = kinds.difference((&world, now), (&start, before)).unwrap();
        assert!(same.is_empty());

        world.get::<&mut Door>(now).unwrap().open = true;
        world.get::<&mut Transform>(now).unwrap().position = Vec3::new(0.1, -2.5e-7, 3.0);
        world.get::<&mut Coins>(now).unwrap().0 = 5;
        let patch = kinds.difference((&world, now), (&start, before)).unwrap();
        assert_eq!(patch["door"].get_ron(), "(open: true)");

        // The scene has a faster door by now.
        let mut entity = EntityBuilder::new();
        entity.add(door(2.0)).add(place);
        kinds.apply(&patch, &mut entity).unwrap();
        let expected = Door {
            open: true,
            ..door(2.0)
        };
        assert_eq!(entity.get::<&Door>(), Some(&expected));
        let moved = *world.get::<&Transform>(now).unwrap();
        assert_eq!(entity.get::<&Transform>(), Some(&moved));
        assert_eq!(entity.get::<&Coins>(), Some(&Coins(5)));
    }

    fn files(folder: &TestFolder, version: u32, convert: Option<Convert>) -> SaveFiles {
        SaveFiles {
            folder: Some(folder.0.clone()),
            kinds: kinds(),
            version,
            convert,
            writing: None,
        }
    }

    #[test]
    fn the_last_of_many_quick_saves_wins() {
        let folder = TestFolder::new("quick-saves");
        let mut files = files(&folder, 1, None);
        for coins in 0..20 {
            let mut game = SavedGame::new("anywhere");
            game.set("me", "coins", &Coins(coins)).unwrap();
            files.write("one", game);
        }
        files.finish();
        let text = std::fs::read_to_string(folder.0.join("one.ron")).unwrap();
        let game = SavedGame::from_text(&text).unwrap();
        assert_eq!(game.objects["me"]["coins"].get_ron(), "(19)");
    }

    #[test]
    fn a_saved_game_survives_the_file() {
        let mut game = SavedGame::new("a \"b\"");
        game.set("door.001", "door", &door(0.1)).unwrap();
        game.set("me", "coins", &Coins(3)).unwrap();
        let text = game.to_text(4).unwrap();
        assert!(!text.contains("added") && !text.contains("removed"));
        assert_eq!(SavedGame::from_text(&text).unwrap(), game);

        let mut chest = SavedGame::default();
        chest.set("", "coins", &Coins(7)).unwrap();
        for components in [Components::new(), chest.objects.remove("").unwrap()] {
            game.added.push(Added {
                prefab: "chest".into(),
                place: Transform::at(Vec3::new(0.1, 0.0, -2.5e-7)),
                components,
            });
        }
        game.removed.push("door.002".into());
        let text = game.to_text(4).unwrap();
        assert_eq!(SavedGame::from_text(&text).unwrap(), game);
    }

    #[test]
    fn a_damaged_saved_game_is_kept_aside() {
        let folder = TestFolder::new("damaged-save");
        let mut files = files(&folder, 2, None);
        let settings = &mut Settings::default();
        assert_eq!(files.read("one", settings), None);
        for text in [
            "(version: 2, sce",
            "(version: 2, scene: \"nowhere\", objects: {})",
            // From a newer game, from an older one that nothing converts, and without a version.
            "(version: 3, something: \"new\")",
            "(version: 1)",
            "(volume: 0.8)",
        ] {
            std::fs::write(folder.0.join("one.ron"), text).unwrap();
            assert_eq!(files.read("one", settings), None);
            let aside = std::fs::read_to_string(folder.0.join("one.damaged.ron"));
            assert_eq!(aside.unwrap(), text);
        }
    }

    #[test]
    fn mistakes_in_a_saved_game_are_found() {
        let mut entity = EntityBuilder::new();
        for (component, fields) in [
            ("door", "(opne: true)"),
            ("dor", "()"),
            ("transform", "(position: (NaN, 0.0, 0.0))"),
            ("transform", "(rotation: (0.0, 0.0, 0.0, 0.0))"),
        ] {
            let fields = RawValue::from_boxed_ron(fields.into()).unwrap();
            let patch = [(component.to_owned(), fields)].into();
            assert!(kinds().apply(&patch, &mut entity).is_err(), "{patch:?}");
        }
    }

    #[test]
    fn an_old_file_without_a_game_is_converted_only_once() {
        let folder = TestFolder::new("convert");
        let convert: Convert = |version, text, settings| {
            assert_eq!((version, text), (1, "(version: 1, loud: true)"));
            settings.set_volume("Music", 1.0);
            Ok(None)
        };
        let path = folder.0.join("one.ron");
        std::fs::write(&path, "(version: 1, loud: true)").unwrap();
        let mut settings = Settings::load(&folder.0);
        let mut files = files(&folder, 2, Some(convert));
        assert_eq!(files.read("one", &mut settings), None);
        assert!(!path.exists());
        assert_eq!(Settings::load(&folder.0).volume("Music"), 1.0);
    }
}
