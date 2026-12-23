//! Scene files. RON says what things are, the Blender layout says where they are.

use std::{collections::BTreeMap, path::Path, sync::Arc, time::Instant};

use anyhow::{Context as _, Result, ensure};
use glam::{Mat4, Vec3};
use hecs::{Entity, EntityBuilder, World};
use serde::{Deserialize, Serialize};

use crate::{
    asset_path,
    assets::{
        gltf::{self, Marker, MaterialKind, Model},
        texture::Mask,
    },
    camera::Camera,
    color::Color,
    game::{Setup, unknown},
    pick::{Bounds, Surface},
    ron_fields::parse,
    save::{Components, SavedGame, merge},
    transform::{Start, Transform},
};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneFile {
    camera: CameraFile,
    #[serde(default)]
    light_pool: Option<Area>,
    /// File in `assets/textures`. The pool of light shines through it.
    #[serde(default)]
    leaf_mask: Option<String>,
    #[serde(default)]
    shadow_area: Area,
    #[serde(default)]
    growth: Growth,
    /// File in `assets/models` with one empty per object.
    layout: String,
    prefabs: BTreeMap<String, PrefabFile>,
    /// What single objects of the layout do differently from their prefab, by name.
    #[serde(default)]
    objects: BTreeMap<String, Components>,
}

/// How many blades are planted. The style can only show fewer of them, not more.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Growth {
    /// Blades per square unit where the terrain is painted with full density.
    pub grass_per_unit: f32,
    pub moss_per_unit: f32,
}

/// A sphere in world space.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Area {
    pub center: Vec3,
    pub radius: f32,
}

impl Default for Area {
    fn default() -> Self {
        Self {
            center: Vec3::ZERO,
            radius: 12.0,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CameraFile {
    position: Vec3,
    look_at: Vec3,
    fov_degrees: f32,
}

/// A prefab as the file describes it. With `from`, it only lists what is different from another one.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct PrefabFile {
    /// The prefab that this one is a variant of.
    from: Option<String>,
    /// File in `assets/models`. Without a model it is only a place.
    model: Option<String>,
    /// The game moves it. Other things can't bump into it by themselves, and grass grows where it
    /// happens to start.
    moves: Option<bool>,
    /// It moves, and is in the way all the same: a lift, or a door that can be shut.
    stays_solid: Option<bool>,
    /// Which shading a material gets, if its name in Blender doesn't say.
    materials: BTreeMap<String, MaterialKind>,
    /// Other colours for materials, by their name in Blender.
    colors: BTreeMap<String, Color>,
    /// A model with the same bones whose clips this one uses too.
    clips: Option<String>,
    /// Values for the components that the game and its plugins have registered.
    components: Components,
}

impl PrefabFile {
    /// Fills in what this variant doesn't mention.
    fn complete(&self, all: &BTreeMap<String, Self>, generations: usize) -> Result<Self> {
        let Some(from) = &self.from else {
            return Ok(self.clone());
        };
        ensure!(generations < 20, "it is a variant of itself");
        let Some(base) = all.get(from) else {
            return Err(unknown("prefab", from, all.keys().map(String::as_str)));
        };
        let mut whole = base.complete(all, generations + 1)?;
        let own = self.clone();
        whole.model = own.model.or(whole.model);
        whole.moves = own.moves.or(whole.moves);
        whole.stays_solid = own.stays_solid.or(whole.stays_solid);
        whole.clips = own.clips.or(whole.clips);
        whole.materials.extend(own.materials);
        whole.colors.extend(own.colors);
        whole.components = patched(&whole.components, &own.components)?;
        Ok(whole)
    }
}

/// `patch` on top of `components`, field by field.
fn patched(components: &Components, patch: &Components) -> Result<Components> {
    let mut whole = components.clone();
    for (name, fields) in patch {
        let fields = match whole.get(name) {
            Some(old) => {
                let merged = merge(old.get_ron(), fields.get_ron())?;
                ron::value::RawValue::from_boxed_ron(merged.into())?
            }
            None => fields.clone(),
        };
        whole.insert(name.clone(), fields);
    }
    Ok(whole)
}

/// What objects are made from.
#[derive(Debug, Default)]
struct Prefab {
    name: String,
    /// Index into `Scene::models`.
    model: Option<usize>,
    moves: bool,
    stays_solid: bool,
    components: Components,
}

impl Prefab {
    /// Whether others bump into it.
    fn solidity(&self) -> Option<Solidity> {
        match (self.moves, self.stays_solid) {
            (false, _) => Some(Solidity::Fixed),
            (true, true) => Some(Solidity::Moving),
            (true, false) => None,
        }
    }
}

/// How something is solid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Solidity {
    Fixed,
    /// See `Solids::follow`.
    Moving,
}

/// A loaded scene file, before any of its objects are in the world.
#[derive(Debug)]
pub struct Scene {
    pub camera: Camera,
    /// What the camera looks at.
    pub look_at: Vec3,
    pub lighting: Lighting,
    pub growth: Growth,
    pub leaf_mask: Option<Mask>,
    pub models: Vec<Model>,
    pub objects: Vec<Object>,
    /// Around each model, in the same order.
    bounds: Vec<Bounds>,
    surfaces: Vec<Option<Surface>>,
    prefabs: Vec<Prefab>,
    /// Patches for objects, by name.
    changes: BTreeMap<String, Components>,
}

/// Where light and shadow fall. How they look is up to the style.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lighting {
    pub pool: Option<Area>,
    pub shadow_area: Area,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    /// From the layout, for example `rock_a.003`. No other object has the same.
    pub name: String,
    /// Index into `Scene::prefabs`.
    prefab: usize,
    /// Index into `Scene::models`. None for something that is only a place.
    pub model: Option<usize>,
    pub transform: Mat4,
    /// See `PrefabFile::moves`.
    pub moves: bool,
    pub(crate) solidity: Option<Solidity>,
}

/// An entity that was placed by the layout.
pub(crate) struct Placed {
    /// Index into `Scene::objects`.
    pub object: usize,
}

/// An entity that was added later.
pub(crate) struct Spawned {
    /// Index into `Scene::prefabs`.
    prefab: usize,
}

/// An entity that has a model.
pub(crate) struct Shown {
    /// Index into `Scene::models`.
    pub model: usize,
    /// Things with the same model are drawn in this order, so that pictures repeat exactly.
    pub order: usize,
    /// Its place at the start, without the rounding of a `Transform`.
    pub start: Mat4,
}

/// Multiplies the colours of an object. White changes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tint(pub Color);

impl Default for Tint {
    fn default() -> Self {
        Self(Color([1.0; 3]))
    }
}

/// While this is true, an object is not drawn and has no shadow. Everything else goes on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Hidden(pub bool);

/// While this is true, only the shadow of an object is drawn, for example of somebody whose eyes the
/// player sees through.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct OnlyShadow(pub bool);

impl Object {
    /// Something made from the prefab that `Scene::from_parts` gives to each model.
    #[cfg(test)]
    pub(crate) fn of_model(model: usize, transform: Mat4, moves: bool) -> Self {
        Self {
            name: format!("model {model}"),
            prefab: model,
            model: Some(model),
            transform,
            moves,
            solidity: (!moves).then_some(Solidity::Fixed),
        }
    }
}

impl Scene {
    /// Loads `assets/scenes/<name>.ron` and everything it mentions.
    pub(crate) fn load(name: &str, setup: &Setup) -> Result<Self> {
        let start = Instant::now();
        let path = asset_path("scenes").join(format!("{name}.ron"));
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("could not read scene {}", path.display()))?;
        let file = parse(&text).map_err(anyhow::Error::from);
        file.and_then(|file| Self::from_file(file, &asset_path(""), setup))
            .with_context(|| format!("could not load scene {}", path.display()))
            .inspect(|scene| {
                let (objects, models) = (scene.objects.len(), scene.models.len());
                let seconds = start.elapsed().as_secs_f32();
                log::info!("scene {name}: {objects} objects, {models} models, {seconds:.2} s");
            })
    }

    fn from_file(file: SceneFile, assets: &Path, setup: &Setup) -> Result<Self> {
        let models_folder = assets.join("models");
        let markers = gltf::load_layout(&models_folder.join(&file.layout))?;
        let (mut models, mut sources, mut prefabs) = (Vec::new(), Vec::new(), Vec::new());
        for (name, prefab) in &file.prefabs {
            let prefab = prefab.complete(&file.prefabs, 0);
            let prefab = prefab.with_context(|| format!("prefab {name}"))?;
            let mut index = None;
            if let Some(model) = prefab.model {
                // Variants that look the same share one model.
                let source = (model, prefab.materials, prefab.colors, prefab.clips);
                index = sources.iter().position(|other| *other == source);
                if index.is_none() {
                    let model = load_model(&models_folder, &source, setup);
                    models.push(model.with_context(|| format!("prefab {name}"))?);
                    sources.push(source);
                    index = Some(models.len() - 1);
                }
            }
            prefabs.push(Prefab {
                name: name.clone(),
                model: index,
                moves: prefab.moves.unwrap_or(false),
                stays_solid: prefab.stays_solid.unwrap_or(false),
                components: prefab.components,
            });
        }
        let objects = place(&markers, &prefabs)?;
        for name in file.objects.keys() {
            ensure!(
                objects.iter().any(|object| object.name == *name),
                "the scene file changes {name}, but the layout has no such object"
            );
        }
        let mask = |file: &String| Mask::load(&assets.join("textures").join(file));
        let camera = &file.camera;
        Ok(Self {
            camera: Camera::looking_at(
                camera.position,
                camera.look_at,
                camera.fov_degrees.to_radians(),
            ),
            look_at: camera.look_at,
            lighting: Lighting {
                pool: file.light_pool,
                shadow_area: file.shadow_area,
            },
            growth: file.growth,
            leaf_mask: file.leaf_mask.as_ref().map(mask).transpose()?,
            bounds: models.iter().map(Bounds::of_model).collect(),
            surfaces: models.iter().map(Surface::of_model).collect(),
            models,
            objects,
            prefabs,
            changes: file.objects,
        })
    }

    /// A scene without files.
    #[cfg(test)]
    pub(crate) fn from_parts(camera: Camera, models: Vec<Model>, objects: Vec<Object>) -> Self {
        Self {
            camera,
            look_at: Vec3::ZERO,
            lighting: Lighting {
                pool: None,
                shadow_area: Area::default(),
            },
            growth: Growth::default(),
            leaf_mask: None,
            bounds: models.iter().map(Bounds::of_model).collect(),
            surfaces: models.iter().map(Surface::of_model).collect(),
            // One without components for each model.
            prefabs: (0..models.len())
                .map(|model| Prefab {
                    model: Some(model),
                    ..Default::default()
                })
                .collect(),
            models,
            objects,
            changes: BTreeMap::new(),
        }
    }

    /// Makes one entity per object, in the same order, with the changes of a saved game.
    pub(crate) fn spawn(
        &self,
        world: &mut World,
        setup: &Setup,
        saved: Option<&SavedGame>,
    ) -> Result<Vec<Entity>> {
        for name in saved.iter().flat_map(|game| game.object_names()) {
            if !self.objects.iter().any(|object| object.name == name) {
                log::warn!("the saved game mentions {name}, which is no longer in the scene");
            }
        }
        let mut entity = EntityBuilder::new();
        let mut spawned = Vec::with_capacity(self.objects.len());
        for (index, object) in self.objects.iter().enumerate() {
            let start = Transform::from_matrix(object.transform);
            entity.add_bundle((start, Start(start), Placed { object: index }));
            self.build(object.prefab, index, object.transform, &mut entity);
            let prefab = &self.prefabs[object.prefab];
            let attached = match self.changes.get(&object.name) {
                Some(patch) => patched(&prefab.components, patch)
                    .and_then(|components| attach(&components, setup, &mut entity)),
                None => attach(&prefab.components, setup, &mut entity),
            };
            attached.with_context(|| format!("object {}", object.name))?;
            if let Some(patch) = saved.and_then(|game| game.object(&object.name)) {
                let applied = setup.saved.apply(patch, &mut entity);
                applied.with_context(|| format!("saved object {}", object.name))?;
            }
            spawned.push(world.spawn(entity.build()));
        }
        Ok(spawned)
    }

    pub(crate) fn has_prefab(&self, name: &str) -> bool {
        self.prefabs.iter().any(|prefab| prefab.name == name)
    }

    /// The prefab that something added was made from.
    pub(crate) fn prefab_of(&self, spawned: &Spawned) -> &str {
        &self.prefabs[spawned.prefab].name
    }

    /// Turns a reserved entity into an object that is not in the layout. `own` are components that
    /// the game chose, and they win over those of the prefab. `saved` changes some of their fields.
    pub(crate) fn appear(
        &self,
        world: &mut World,
        entity: Entity,
        prefab: &str,
        own: &mut EntityBuilder,
        saved: Option<&Components>,
        setup: &Setup,
    ) -> Result<()> {
        let Some(index) = self.prefabs.iter().position(|p| p.name == prefab) else {
            let names = self.prefabs.iter().map(|p| p.name.as_str());
            return Err(unknown("prefab", prefab, names));
        };
        let start = own.get::<&Transform>().copied().unwrap_or_default();
        let mut object = EntityBuilder::new();
        object.add_bundle((start, Start(start), Spawned { prefab: index }));
        // Behind everything from the layout. Newer entities have higher numbers, more or less.
        let order = self.objects.len() + entity.id() as usize;
        self.build(index, order, start.matrix(), &mut object);
        attach(&self.prefabs[index].components, setup, &mut object)
            .with_context(|| format!("prefab {prefab}"))?;
        if let Some(saved) = saved {
            let applied = setup.saved.apply(saved, &mut object);
            applied.with_context(|| format!("saved {prefab}"))?;
        }
        world.insert(entity, object.build())?;
        world.insert(entity, own.build())?;
        Ok(())
    }

    /// Adds what every object with this prefab needs to be seen.
    /// The model of a prefab, if it stands in the way.
    pub(crate) fn solid(&self, prefab: &str) -> Option<(&Model, Solidity)> {
        let prefab = self.prefabs.iter().find(|p| p.name == prefab)?;
        Some((&self.models[prefab.model?], prefab.solidity()?))
    }

    fn build(&self, prefab: usize, order: usize, start: Mat4, entity: &mut EntityBuilder) {
        let Some(model) = self.prefabs[prefab].model else {
            return;
        };
        entity.add_bundle((
            Shown {
                model,
                order,
                start,
            },
            self.bounds[model],
        ));
        if let Some(surface) = &self.surfaces[model] {
            entity.add(surface.clone());
        }
        if let Some(skeleton) = &self.models[model].skeleton {
            entity.add(skeleton.rest()).add(skeleton.clone());
        }
    }
}

fn attach(components: &Components, setup: &Setup, entity: &mut EntityBuilder) -> Result<()> {
    for (name, values) in components {
        setup.attach(name, values.get_ron(), entity)?;
    }
    Ok(())
}

/// Everything that decides what a model looks like: its file, shading, colours and clips.
type Source = (
    String,
    BTreeMap<String, MaterialKind>,
    BTreeMap<String, Color>,
    Option<String>,
);

fn load_model(folder: &Path, source: &Source, setup: &Setup) -> Result<Model> {
    let (file, kinds, colors, clips) = source;
    let mut model = gltf::load_model(&folder.join(file), kinds, colors)?;
    // Without its plugin, a material would just be invisible.
    for plugin in model.materials.iter().filter_map(|m| m.kind.plugin()) {
        ensure!(
            setup.plugins.contains(&plugin),
            "a material of {file} needs the plugin {plugin}, which is off"
        );
    }
    if let Some(clips) = clips {
        let skeleton = model.skeleton.as_mut().and_then(Arc::get_mut);
        let skeleton = skeleton.with_context(|| format!("{file} has no skeleton"))?;
        let taken = skeleton.use_clips_of(&gltf::load_skeleton(&folder.join(clips))?);
        taken.with_context(|| format!("{file} can't use the clips of {clips}"))?;
    }
    Ok(model)
}

/// Matches layout markers with prefab names.
fn place(markers: &[Marker], prefabs: &[Prefab]) -> Result<Vec<Object>> {
    markers
        .iter()
        .map(|marker| {
            let name = prefab_name(&marker.name);
            let prefab = prefabs
                .iter()
                .position(|prefab| prefab.name == name)
                .with_context(|| {
                    format!(
                        "the layout contains {}, but the scene file has no prefab {name}",
                        marker.name
                    )
                })?;
            Ok(Object {
                name: marker.name.clone(),
                prefab,
                model: prefabs[prefab].model,
                transform: marker.transform,
                moves: prefabs[prefab].moves,
                solidity: prefabs[prefab].solidity(),
            })
        })
        .collect()
}

/// Removes the `.001` that Blender adds to repeated names.
fn prefab_name(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((prefab, number))
            if number.len() >= 3 && number.bytes().all(|b| b.is_ascii_digit()) =>
        {
            prefab
        }
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blender_suffixes_are_removed() {
        assert_eq!(prefab_name("rock_a"), "rock_a");
        assert_eq!(prefab_name("rock_a.003"), "rock_a");
        assert_eq!(prefab_name("rock_a.1003"), "rock_a");
        assert_eq!(prefab_name("rock.big"), "rock.big");
    }

    #[test]
    fn unknown_names_are_reported() {
        let markers = [Marker {
            name: "rokc_a.001".into(),
            transform: Mat4::IDENTITY,
        }];
        let prefab = Prefab {
            name: "rock_a".into(),
            ..Default::default()
        };
        let error = place(&markers, &[prefab]).unwrap_err().to_string();
        assert!(error.contains("rokc_a.001"), "{error}");
    }

    #[derive(Debug, Clone, PartialEq, Default, Deserialize)]
    #[serde(default, deny_unknown_fields)]
    struct Door {
        lock: Lock,
        width: f32,
    }

    #[derive(Debug, Clone, PartialEq, Default, Deserialize)]
    enum Lock {
        #[default]
        Open,
        Key(String),
    }

    /// Reads prefabs without loading their models, and places one object of the prefab "door".
    fn scene(prefabs: &str, changes: &str) -> Result<Scene> {
        let files: BTreeMap<String, PrefabFile> = parse(&format!("{{{prefabs}}}"))?;
        let camera = Camera::looking_at(Vec3::Z, Vec3::ZERO, 1.0);
        let mut scene = Scene::from_parts(camera, vec![Model::default()], vec![]);
        scene.prefabs = files
            .iter()
            .map(|(name, prefab)| {
                Ok(Prefab {
                    name: name.clone(),
                    model: Some(0),
                    moves: false,
                    stays_solid: false,
                    components: prefab.complete(&files, 0)?.components,
                })
            })
            .collect::<Result<_>>()?;
        let marker = Marker {
            name: "door".into(),
            transform: Mat4::from_translation(Vec3::X),
        };
        scene.objects = place(&[marker], &scene.prefabs)?;
        scene.changes = parse(&format!("{{{changes}}}"))?;
        Ok(scene)
    }

    fn setup() -> Setup {
        let mut setup = Setup::default();
        setup.component::<Door>("door");
        setup
    }

    /// A scene with one object, whose prefab has these components.
    fn spawn(components: &str) -> Result<World> {
        let scene = scene(&format!("\"door\": (components: {{{components}}})"), "")?;
        let mut world = World::new();
        scene.spawn(&mut world, &setup(), None)?;
        Ok(world)
    }

    #[test]
    fn prefabs_and_objects_are_patches() {
        let scene = scene(
            r#""plain": (components: {"door": (width: 2.0, lock: Key("blue"))}),
               "door": (from: "plain", components: {"door": (lock: Key("red"))}),
               "wide": (from: "door")"#,
            r#""door": {"door": (width: 3.0)}"#,
        )
        .unwrap();
        let mut world = World::new();
        let setup = setup();
        let placed = scene.spawn(&mut world, &setup, None).unwrap()[0];
        let red = |width| Door {
            lock: Lock::Key("red".into()),
            width,
        };
        assert_eq!(*world.get::<&Door>(placed).unwrap(), red(3.0));

        // What the game asks for wins over the prefab.
        let mut appear = |own: &mut EntityBuilder, prefab| {
            let entity = world.reserve_entity();
            let result = scene.appear(&mut world, entity, prefab, own, None, &setup);
            result.map(|()| {
                let door = Door::clone(&world.get::<&Door>(entity).unwrap());
                (door, world.get::<&Transform>(entity).unwrap().position)
            })
        };
        let mut own = EntityBuilder::new();
        assert_eq!(appear(&mut own, "wide").unwrap(), (red(2.0), Vec3::ZERO));
        own.add_bundle((Transform::at(Vec3::Y), Door::default()));
        let expected = (Door::default(), Vec3::Y);
        assert_eq!(appear(&mut own, "wide").unwrap(), expected);
        let error = appear(&mut own, "window").unwrap_err().to_string();
        assert!(
            error.contains("window") && error.contains("wide"),
            "{error}"
        );
    }

    #[test]
    fn a_prefab_cannot_be_a_variant_of_itself() {
        assert!(scene(r#""door": (from: "gate"), "gate": (from: "door")"#, "").is_err());
        assert!(scene(r#""door": (from: "gate")"#, "").is_err());
    }

    #[test]
    fn components_from_the_file_are_attached() {
        let world = spawn("\"door\": (lock: Key(\"red\"))").unwrap();
        let mut query = world.query::<(&Door, &Transform)>();
        let (door, place) = query.iter().next().unwrap();
        assert_eq!(door.lock, Lock::Key("red".into()));
        assert_eq!(door.width, 0.0);
        assert_eq!(place.position, Vec3::X);
    }

    #[test]
    fn mistakes_in_components_say_where_they_are() {
        for (components, expected) in [
            ("\"door\": (widht: 1.0)", ["door", "widht"]),
            ("\"dor\": ()", ["dor", "only door"]),
            ("\"glow\": ()", ["glow", "plugin Glass"]),
        ] {
            let error = format!("{:#}", spawn(components).err().unwrap());
            assert!(expected.iter().all(|e| error.contains(e)), "{error}");
        }
    }
}
