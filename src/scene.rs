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
    camera::Camera,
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
    /// How full the lantern is, 0 to 1.
    liquid_level: f32,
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
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Prefab {
    /// File in `assets/models`.
    model: String,
}

#[derive(Debug)]
pub struct Scene {
    pub camera: Camera,
    /// The point that the camera keeps sharp.
    pub focus: Vec3,
    pub lighting: Lighting,
    pub growth: Growth,
    pub leaf_mask: Mask,
    pub models: Vec<Model>,
    pub objects: Vec<Object>,
}

/// Where light and shadow fall. How they look is up to the style.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lighting {
    pub pool: Area,
    pub shadow_area: Area,
    /// A point in the middle of the surface of the lantern's liquid.
    pub liquid: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Object {
    /// Index into `Scene::models`.
    pub model: usize,
    pub transform: Mat4,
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
        let objects = place(&markers, &names)?;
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
            focus: file.focus,
            lighting: Lighting {
                pool: file.light_pool,
                shadow_area: file.shadow_area,
                liquid: liquid_surface(&models, &objects, file.liquid_level),
            },
            growth: file.growth,
            leaf_mask: Mask::load(&asset_path("textures").join(&file.leaf_mask))?,
            models,
            objects,
        })
    }
}

/// Middle of the liquid's surface when the first lantern in the scene is filled to `level`.
fn liquid_surface(models: &[Model], objects: &[Object], level: f32) -> Vec3 {
    objects
        .iter()
        .find_map(|object| {
            let model = &models[object.model];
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
            Some(low.midpoint(high).with_y(low.y + (high.y - low.y) * level))
        })
        // Without a lantern nothing reads this.
        .unwrap_or_default()
}

/// Matches layout markers with prefab names. Object models are indices into `prefabs`.
fn place(markers: &[Marker], prefabs: &[&str]) -> Result<Vec<Object>> {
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
    use glam::Vec3Swizzles;

    #[test]
    fn liquid_rises_with_its_level() {
        let scene = Scene::load("demo").unwrap();
        let surface = |level| liquid_surface(&scene.models, &scene.objects, level);
        assert!(surface(0.0).y > -1.0 && surface(1.0).y > surface(0.0).y + 1.0);
        assert_eq!(surface(0.0).xz(), surface(1.0).xz());
        assert_eq!(liquid_surface(&[], &[], 0.5), Vec3::ZERO);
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
        let error = place(&markers, &["rock_a"]).unwrap_err().to_string();
        assert!(error.contains("rokc_a.001"), "{error}");
    }

    #[test]
    fn demo_scene_loads() {
        let scene = Scene::load("demo").unwrap();
        assert!(!scene.objects.is_empty());
        assert!(scene.objects.iter().all(|o| o.model < scene.models.len()));
    }
}
