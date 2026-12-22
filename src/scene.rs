//! Scene files. RON says what things are, the Blender layout says where they are.

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use glam::{Mat4, Vec3};
use serde::Deserialize;

use crate::{
    asset_path,
    assets::{
        gltf::{self, Marker, MaterialKind, Model},
        texture::Mask,
    },
    camera::{Camera, CameraRig},
};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneFile {
    camera: CameraFile,
    focus: Vec3,
    light_pool: Area,
    /// File in `assets/textures`.
    leaf_mask: String,
    shadow_area: Area,
    growth: Growth,
    /// The character stays inside this circle.
    walk_area: Area,
    /// How far the character gets in one cycle of its walk clip.
    stride: f32,
    lantern: LanternLevels,
    /// File in `assets/models` with one empty per object.
    layout: String,
    prefabs: BTreeMap<String, Prefab>,
}

/// How many blades are planted. The style can only show fewer of them, not more.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Growth {
    /// Blades per square unit where the terrain is painted with full density.
    pub grass_per_unit: f32,
    pub moss_per_unit: f32,
}

/// A sphere in world space.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Area {
    pub center: Vec3,
    pub radius: f32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CameraFile {
    position: Vec3,
    look_at: Vec3,
    fov_degrees: f32,
    follow: f32,
    orbit_degrees: f32,
    tilt_degrees: (f32, f32),
    zoom: (f32, f32),
}

/// How full the lantern is, 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LanternLevels {
    asleep: f32,
    awake: f32,
}

/// What an object does in the game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
pub enum Role {
    #[default]
    Scenery,
    Player,
    Lantern,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Prefab {
    /// File in `assets/models`.
    model: String,
    #[serde(default)]
    role: Role,
}

#[derive(Debug)]
pub struct Scene {
    pub camera: Camera,
    pub camera_rig: CameraRig,
    /// The point that the camera keeps sharp when there is no character.
    pub focus: Vec3,
    pub lighting: Lighting,
    pub growth: Growth,
    pub walk_area: Area,
    pub stride: f32,
    pub lantern_levels: LanternLevels,
    /// Whether the lantern starts awake.
    pub awake: bool,
    pub leaf_mask: Mask,
    pub models: Vec<Model>,
    pub objects: Vec<Object>,
}

/// Where light and shadow fall. How they look is up to the style.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lighting {
    pub pool: Area,
    pub shadow_area: Area,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Object {
    /// Index into `Scene::models`.
    pub model: usize,
    pub transform: Mat4,
    pub role: Role,
}

/// Where the inside of the lantern is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LanternShape {
    /// The middle of its floor.
    pub bottom: Vec3,
    pub height: f32,
    levels: LanternLevels,
}

impl LanternShape {
    /// Middle of the liquid's surface. `wake` goes from 0 (asleep) to 1 (awake).
    pub fn surface(&self, wake: f32) -> Vec3 {
        // Starts and stops gently.
        let eased = wake * wake * (3.0 - 2.0 * wake);
        let level = self.levels.asleep + (self.levels.awake - self.levels.asleep) * eased;
        self.bottom + Vec3::Y * self.height * level
    }
}

impl Scene {
    /// Loads `assets/scenes/<name>.ron` and everything it mentions.
    pub fn load(name: &str) -> Result<Self> {
        let path = asset_path("scenes").join(format!("{name}.ron"));
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("could not read scene {}", path.display()))?;
        let file: SceneFile =
            ron::from_str(&text).with_context(|| format!("could not parse {}", path.display()))?;

        let model_path = |file: &str| asset_path("models").join(file);
        let markers = gltf::load_layout(&model_path(&file.layout))?;
        let names: Vec<_> = file.prefabs.keys().map(String::as_str).collect();
        let roles: Vec<_> = file.prefabs.values().map(|prefab| prefab.role).collect();
        let objects = place(&markers, &names, &roles)?;
        let models = file
            .prefabs
            .values()
            .map(|prefab| gltf::load_model(&model_path(&prefab.model)))
            .collect::<Result<Vec<_>>>()?;
        log::info!(
            "scene {name}: {} objects from {} models",
            objects.len(),
            models.len()
        );

        let camera = &file.camera;
        Ok(Self {
            camera: Camera::looking_at(
                camera.position,
                camera.look_at,
                camera.fov_degrees.to_radians(),
            ),
            camera_rig: CameraRig {
                look_at: camera.look_at,
                follow: camera.follow,
                orbit: camera.orbit_degrees.to_radians(),
                tilt: (
                    camera.tilt_degrees.0.to_radians(),
                    camera.tilt_degrees.1.to_radians(),
                ),
                zoom: camera.zoom,
            },
            focus: file.focus,
            lighting: Lighting {
                pool: file.light_pool,
                shadow_area: file.shadow_area,
            },
            growth: file.growth,
            walk_area: file.walk_area,
            stride: file.stride,
            lantern_levels: file.lantern,
            awake: false,
            leaf_mask: Mask::load(&asset_path("textures").join(&file.leaf_mask))?,
            models,
            objects,
        })
    }
    /// Index of the first object with this role.
    pub fn find(&self, role: Role) -> Option<usize> {
        self.objects.iter().position(|object| object.role == role)
    }

    /// Measures the lantern by the mesh of its liquid, which fills the whole inside.
    pub fn lantern_shape(&self) -> Option<LanternShape> {
        let object = &self.objects[self.find(Role::Lantern)?];
        let model = &self.models[object.model];
        let liquid = model
            .meshes
            .iter()
            .find(|mesh| model.materials[mesh.material].kind == MaterialKind::Liquid)?;
        let points = || {
            let place = |p: &Vec3| object.transform.transform_point3(*p);
            liquid.positions.iter().map(place)
        };
        let low = points().reduce(Vec3::min)?;
        let high = points().reduce(Vec3::max)?;
        Some(LanternShape {
            bottom: low.midpoint(high).with_y(low.y),
            height: high.y - low.y,
            levels: self.lantern_levels,
        })
    }
}

/// Matches layout markers with prefab names. Object models are indices into `prefabs`.
fn place(markers: &[Marker], prefabs: &[&str], roles: &[Role]) -> Result<Vec<Object>> {
    markers
        .iter()
        .map(|marker| {
            let name = prefab_name(&marker.name);
            let model = prefabs.iter().position(|p| *p == name).with_context(|| {
                format!(
                    "the layout contains {}, but the scene file has no prefab {name}",
                    marker.name
                )
            })?;
            Ok(Object {
                model,
                transform: marker.transform,
                role: roles[model],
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
    fn liquid_rises_when_the_lantern_wakes() {
        let mut scene = Scene::load("demo").unwrap();
        let shape = scene.lantern_shape().unwrap();
        assert!(shape.surface(1.0).y > shape.surface(0.0).y + 0.3);
        assert!(shape.surface(1.0).y < shape.bottom.y + shape.height);
        scene.objects.clear();
        assert!(scene.lantern_shape().is_none());
    }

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
        let error = place(&markers, &["rock_a"], &[Role::Scenery])
            .unwrap_err()
            .to_string();
        assert!(error.contains("rokc_a.001"), "{error}");
    }

    #[test]
    fn demo_scene_loads() {
        let scene = Scene::load("demo").unwrap();
        assert!(!scene.objects.is_empty());
        assert!(scene.objects.iter().all(|o| o.model < scene.models.len()));
    }
}
