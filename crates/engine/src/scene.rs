//! Scene files. RON says what things are, the Blender layout says where they are.

use std::{collections::BTreeMap, path::Path, time::Instant};

use anyhow::{Context as _, Result, ensure};
use glam::{Mat4, Vec3};
use hecs::{Entity, EntityBuilder, World};
use ron::value::RawValue;
use serde::Deserialize;

use crate::{
    asset_path,
    assets::{
        gltf::{self, Marker, MaterialKind, Model},
        texture::Mask,
    },
    camera::Camera,
    game::Setup,
    ron_fields::parse,
    save::SavedGame,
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
    prefabs: BTreeMap<String, Prefab>,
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

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Prefab {
    /// File in `assets/models`.
    model: String,
    /// The game moves it. Other things can't bump into it by themselves, and grass grows where it
    /// happens to start.
    #[serde(default)]
    moves: bool,
    /// Which shading a material gets, if its name in Blender doesn't say.
    #[serde(default)]
    materials: BTreeMap<String, MaterialKind>,
    /// Values for the components that the game and its plugins have registered.
    #[serde(default)]
    components: BTreeMap<String, Box<RawValue>>,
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
    prefabs: Vec<(String, Prefab)>,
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
    /// Index into `Scene::models`.
    pub model: usize,
    pub transform: Mat4,
    /// See `Prefab::moves`.
    pub moves: bool,
}

/// Connects an entity with the object that shows it.
pub(crate) struct Shown {
    /// Index into `Scene::objects`.
    pub object: usize,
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
        let prefabs: Vec<_> = file.prefabs.into_iter().collect();
        let objects = place(&markers, &prefabs)?;
        let mut models = Vec::new();
        for (name, prefab) in &prefabs {
            let model = gltf::load_model(&models_folder.join(&prefab.model), &prefab.materials)?;
            // Without its plugin, a material would just be invisible.
            for plugin in model.materials.iter().filter_map(|m| m.kind.plugin()) {
                ensure!(
                    setup.plugins.contains(&plugin),
                    "prefab {name}: a material of {} needs the plugin {plugin}, which is off",
                    prefab.model
                );
            }
            models.push(model);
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
            models,
            objects,
            prefabs,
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
            models,
            objects,
            prefabs: Vec::new(),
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
            entity.add(start).add(Start(start));
            entity.add(Shown { object: index });
            if let Some(skeleton) = &self.models[object.model].skeleton {
                entity.add(skeleton.rest()).add(skeleton.clone());
            }
            let (name, prefab) = &self.prefabs[object.model];
            for (component, values) in &prefab.components {
                setup
                    .attach(component, values.get_ron(), &mut entity)
                    .with_context(|| format!("prefab {name}"))?;
            }
            if let Some(patch) = saved.and_then(|game| game.object(&object.name)) {
                let applied = setup.saved.apply(patch, &mut entity);
                applied.with_context(|| format!("saved object {}", object.name))?;
            }
            spawned.push(world.spawn(entity.build()));
        }
        Ok(spawned)
    }
}

/// Matches layout markers with prefab names. There is one model per prefab, in the same order.
fn place(markers: &[Marker], prefabs: &[(String, Prefab)]) -> Result<Vec<Object>> {
    markers
        .iter()
        .map(|marker| {
            let name = prefab_name(&marker.name);
            let model = prefabs
                .iter()
                .position(|(p, _)| p == name)
                .with_context(|| {
                    format!(
                        "the layout contains {}, but the scene file has no prefab {name}",
                        marker.name
                    )
                })?;
            Ok(Object {
                name: marker.name.clone(),
                model,
                transform: marker.transform,
                moves: prefabs[model].1.moves,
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
        let prefab = ron::from_str("(model: \"rock_a.glb\")").unwrap();
        let error = place(&markers, &[("rock_a".into(), prefab)])
            .unwrap_err()
            .to_string();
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

    /// A scene with one object, whose prefab has these components.
    fn spawn(components: &str) -> Result<World> {
        let mut setup = Setup::default();
        setup.component::<Door>("door");
        let text = format!("(model: \"door.glb\", components: {{{components}}})");
        let camera = Camera::looking_at(Vec3::Z, Vec3::ZERO, 1.0);
        let door = Object {
            name: "door".into(),
            model: 0,
            transform: Mat4::from_translation(Vec3::X),
            moves: false,
        };
        let mut scene = Scene::from_parts(camera, vec![Model::default()], vec![door]);
        scene.prefabs = vec![("door".into(), ron::from_str(&text)?)];
        let mut world = World::new();
        scene.spawn(&mut world, &setup, None)?;
        Ok(world)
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
