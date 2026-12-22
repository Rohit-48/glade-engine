//! Loads `.glb` files: models with meshes and materials, and layouts made of named empties.

use std::{collections::BTreeMap, path::Path, sync::Arc};

use anyhow::{Context, Result, bail, ensure};
use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Vec2, Vec3};
use serde::Deserialize;

use super::texture::Image;
use crate::{animation::Skeleton, color::Color};

#[derive(Debug, Default)]
pub struct Model {
    pub meshes: Vec<MeshData>,
    pub materials: Vec<MaterialData>,
    pub images: Vec<Image>,
    /// Simple shapes that stand in for the meshes when something walks into them.
    pub(crate) colliders: Vec<Triangles>,
    pub skeleton: Option<Arc<Skeleton>>,
}

/// Corner points, and three indices per triangle.
type Triangles = (Vec<Vec3>, Vec<u32>);

/// Triangles that share one material. Node transforms are already applied to the vertices.
#[derive(Debug, Default)]
pub struct MeshData {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    /// Painted values. On terrain, red is grass density and green is moss. On foliage, red is
    /// sway and green is brightness.
    pub colors: Vec<Vec3>,
    pub indices: Vec<u32>,
    /// Index into `Model::materials`.
    pub material: usize,
    /// Which joints move each vertex, for meshes that follow a skeleton.
    pub influences: Option<Vec<Influence>>,
}

/// Up to four joints and their shares, which add up to 1.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Influence {
    pub joints: [u8; 4],
    pub weights: [f32; 4],
}

impl Influence {
    /// `order` maps the file's joint numbers to ours.
    fn new(joints: [u16; 4], weights: [f32; 4], order: &[u8]) -> Result<Self> {
        let total: f32 = weights.iter().sum();
        ensure!(total > 0.01, "a vertex follows no bone");
        let mut ours = [0; 4];
        for (ours, joint) in ours.iter_mut().zip(joints) {
            let found = order.get(usize::from(joint));
            *ours = *found.context("a vertex follows a bone that does not exist")?;
        }
        Ok(Self {
            joints: ours,
            weights: weights.map(|weight| weight / total),
        })
    }
}

#[derive(Debug, Clone)]
pub struct MaterialData {
    /// Linear colour, multiplied with the texture.
    pub color: [f32; 3],
    /// Index into `Model::images`.
    pub image: Option<usize>,
    pub kind: MaterialKind,
}

/// Which shading a material gets. The scene file or the material's name in Blender decides.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub enum MaterialKind {
    Ramp,
    Terrain,
    MossRock,
    Foliage,
    /// The wall of a vessel.
    Glass,
    /// What is inside a glass vessel. It should fill it completely.
    Filling,
    /// Gives off its own light.
    Glow,
    /// A thin pane of glass. It bends nothing and only shows faint reflections.
    Window,
}

impl MaterialKind {
    fn from_name(name: &str, chosen: &BTreeMap<String, Self>) -> Self {
        // Blender adds .001 to repeated names. It also allows names like foliage.petal.
        let name = name.split('.').next().unwrap_or_default();
        chosen.get(name).copied().unwrap_or(match name {
            "terrain" => Self::Terrain,
            "moss_rock" => Self::MossRock,
            "foliage" => Self::Foliage,
            "glass" => Self::Glass,
            "filling" => Self::Filling,
            "glow" => Self::Glow,
            "window" => Self::Window,
            _ => Self::Ramp,
        })
    }

    /// The plugin that draws it. Ramp needs none.
    pub(crate) fn plugin(self) -> Option<&'static str> {
        match self {
            Self::Ramp => None,
            Self::Terrain | Self::MossRock => Some("Grass"),
            Self::Foliage => Some("Foliage"),
            Self::Glass | Self::Filling | Self::Glow | Self::Window => Some("Glass"),
        }
    }

    /// Solid things hide what is behind them and cast plain shadows.
    pub const SOLID: [Self; 3] = [Self::Ramp, Self::Terrain, Self::MossRock];

    pub fn is_solid(self) -> bool {
        Self::SOLID.contains(&self)
    }

    /// What unpainted models get: terrain is grass everywhere, foliage is bright and stands still.
    fn default_paint(self) -> Vec3 {
        match self {
            Self::Foliage => Vec3::Y,
            _ => Vec3::X,
        }
    }
}

impl Model {
    /// Points and triangle indices of everything you can't walk through. Meshes whose name starts
    /// with `col_` replace the visible ones.
    pub fn solid_parts(&self) -> Vec<(&[Vec3], &[u32])> {
        if !self.colliders.is_empty() {
            return self
                .colliders
                .iter()
                .map(|(points, indices)| (points.as_slice(), indices.as_slice()))
                .collect();
        }
        self.meshes
            .iter()
            .filter(|mesh| {
                let kind = self.materials[mesh.material].kind;
                kind.is_solid() || matches!(kind, MaterialKind::Glass | MaterialKind::Window)
            })
            .map(|mesh| (mesh.positions.as_slice(), mesh.indices.as_slice()))
            .collect()
    }
}

/// A named point in a layout file.
#[derive(Debug, PartialEq)]
pub struct Marker {
    pub name: String,
    pub transform: Mat4,
}

/// `kinds` chooses the shading of materials whose name doesn't say it. `colors` replaces the colours
/// of materials, by their full name.
pub fn load_model(
    path: &Path,
    kinds: &BTreeMap<String, MaterialKind>,
    colors: &BTreeMap<String, Color>,
) -> Result<Model> {
    read_model(path, kinds, colors)
        .with_context(|| format!("could not load model {}", path.display()))
}

pub fn load_layout(path: &Path) -> Result<Vec<Marker>> {
    read_layout(path).with_context(|| format!("could not load layout {}", path.display()))
}

/// Only the skeleton of a model, for its clips.
pub fn load_skeleton(path: &Path) -> Result<Skeleton> {
    let read = || {
        let (document, buffers, _) = gltf::import(path)?;
        let skeleton = Skeleton::read(&document, &buffers, &nodes(&document)?)?;
        anyhow::Ok(skeleton.context("it has no skeleton")?.0)
    };
    read().with_context(|| format!("could not load the clips of {}", path.display()))
}

fn read_model(
    path: &Path,
    kinds: &BTreeMap<String, MaterialKind>,
    colors: &BTreeMap<String, Color>,
) -> Result<Model> {
    let (document, buffers, images) = gltf::import(path)?;
    let names = || document.materials().filter_map(|material| material.name());
    for name in colors.keys() {
        ensure!(
            names().any(|n| n == name),
            "there is no material called {name}, only {}",
            names().collect::<Vec<_>>().join(", ")
        );
    }

    let mut materials: Vec<_> = document
        .materials()
        .map(|material| {
            let pbr = material.pbr_metallic_roughness();
            let [r, g, b, _] = pbr.base_color_factor();
            let replaced = material.name().and_then(|name| colors.get(name));
            MaterialData {
                color: replaced.map_or([r, g, b], |color| color.0),
                image: pbr
                    .base_color_texture()
                    .map(|info| info.texture().source().index()),
                kind: MaterialKind::from_name(material.name().unwrap_or_default(), kinds),
            }
        })
        .collect();
    // glTF gives meshes without a material a white one. Ours goes at the end of the list.
    let default_material = materials.len();
    materials.push(MaterialData {
        color: [1.0; 3],
        image: None,
        kind: MaterialKind::Ramp,
    });

    let mut meshes = Vec::new();
    let mut colliders = Vec::new();
    let nodes = nodes(&document)?;
    let (skeleton, order) = Skeleton::read(&document, &buffers, &nodes)?.unzip();
    for (node, transform) in nodes {
        // The joints alone place a skinned mesh. glTF says to ignore its node's transform.
        let order = order.as_ref().filter(|_| node.skin().is_some());
        let transform = if order.is_some() {
            Mat4::IDENTITY
        } else {
            transform
        };
        let Some(mesh) = node.mesh() else { continue };
        let name = node.name().unwrap_or("unnamed");
        for primitive in mesh.primitives() {
            ensure!(
                primitive.mode() == gltf::mesh::Mode::Triangles,
                "object {name} contains loose edges or points"
            );
            let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()]));
            let positions: Vec<Vec3> = reader
                .read_positions()
                .with_context(|| format!("object {name} has no vertices"))?
                .map(|p| transform.transform_point3(p.into()))
                .collect();
            let normal_matrix = normal_matrix(transform);
            let normals = reader
                .read_normals()
                .with_context(|| format!("object {name} has no normals, enable them in export"))?
                .map(|n| (normal_matrix * Vec3::from(n)).normalize_or_zero())
                .collect();
            let uvs = match reader.read_tex_coords(0) {
                Some(uvs) => uvs.into_f32().map(Vec2::from).collect(),
                None => vec![Vec2::ZERO; positions.len()],
            };
            let material = primitive.material().index().unwrap_or(default_material);
            let colors = match reader.read_colors(0) {
                Some(colors) => colors.into_rgb_f32().map(Vec3::from).collect(),
                None => vec![materials[material].kind.default_paint(); positions.len()],
            };
            let influences = order
                .map(|order| {
                    ensure!(
                        materials[material].kind == MaterialKind::Ramp,
                        "object {name}: only plain materials can follow a skeleton"
                    );
                    let joints = reader.read_joints(0).context("missing bone numbers")?;
                    let weights = reader.read_weights(0).context("missing bone weights")?;
                    let pairs = joints.into_u16().zip(weights.into_f32());
                    pairs
                        .map(|(joints, weights)| Influence::new(joints, weights, order))
                        .collect::<Result<Vec<_>>>()
                        .with_context(|| format!("object {name}"))
                })
                .transpose()?;
            let mut indices: Vec<u32> = match reader.read_indices() {
                Some(indices) => indices.into_u32().collect(),
                None => (0..positions.len() as u32).collect(),
            };
            if name.starts_with("col_") {
                colliders.push((positions, indices));
                continue;
            }
            // A mirrored object turns its triangles inside out. Swapping two corners fixes that.
            if transform.determinant() < 0.0 {
                for corners in indices.as_chunks_mut::<3>().0 {
                    corners.swap(1, 2);
                }
            }
            meshes.push(MeshData {
                positions,
                normals,
                uvs,
                colors,
                indices,
                material,
                influences,
            });
        }
    }
    ensure!(!meshes.is_empty(), "the file contains no meshes");

    Ok(Model {
        meshes,
        materials,
        images: images
            .into_iter()
            .map(convert_image)
            .collect::<Result<_>>()?,
        colliders,
        skeleton: skeleton.map(Arc::new),
    })
}

fn read_layout(path: &Path) -> Result<Vec<Marker>> {
    let (document, _, _) = gltf::import(path)?;
    nodes(&document)?
        .into_iter()
        .filter(|(node, _)| node.mesh().is_none())
        .map(|(node, transform)| {
            Ok(Marker {
                name: node.name().context("an empty has no name")?.to_owned(),
                transform,
            })
        })
        .collect()
}

/// Every node of the default scene with its world transform.
///
/// A node's transform is relative to its parent, so the world transform is the product of all
/// transforms from the root down to the node.
fn nodes(document: &gltf::Document) -> Result<Vec<(gltf::Node<'_>, Mat4)>> {
    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next())
        .context("the file contains no scene")?;
    let mut waiting: Vec<_> = scene.nodes().map(|node| (node, Mat4::IDENTITY)).collect();
    let mut found = Vec::new();
    while let Some((node, parent)) = waiting.pop() {
        let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        waiting.extend(node.children().map(|child| (child, world)));
        found.push((node, world));
    }
    Ok(found)
}

/// The matrix that keeps normals at right angles to the surface.
///
/// Squash a sphere flat and its normals must turn *towards* the squashed axis, the opposite of
/// what the positions do. The inverse transpose does exactly that, and equals the plain matrix
/// when there is only rotation.
pub fn normal_matrix(transform: Mat4) -> Mat3 {
    Mat3::from_mat4(transform).inverse().transpose()
}

fn convert_image(image: gltf::image::Data) -> Result<Image> {
    let pixels = match image.format {
        gltf::image::Format::R8G8B8A8 => image.pixels,
        gltf::image::Format::R8G8B8 => image
            .pixels
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect(),
        other => bail!("textures must be 8-bit RGB or RGBA, found {other:?}"),
    };
    Ok(Image {
        width: image.width,
        height: image.height,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collision_meshes_replace_the_visible_ones() {
        let part = |kind| {
            let material = MaterialData {
                color: [1.0; 3],
                image: None,
                kind,
            };
            (MeshData::default(), material)
        };
        let kinds = [
            MaterialKind::Ramp,
            MaterialKind::Glass,
            MaterialKind::Filling,
            MaterialKind::Glow,
            MaterialKind::Foliage,
        ];
        let (mut meshes, materials): (Vec<_>, Vec<_>) = kinds.map(part).into_iter().unzip();
        for (index, mesh) in meshes.iter_mut().enumerate() {
            mesh.material = index;
        }
        let mut model = Model {
            meshes,
            materials,
            ..Default::default()
        };
        assert_eq!(model.solid_parts().len(), 2);
        model.colliders.push((vec![Vec3::ZERO; 3], vec![0, 1, 2]));
        assert_eq!(model.solid_parts().len(), 1);
    }

    #[test]
    fn weights_are_checked_and_add_up_to_one() {
        let order = [2, 0, 1];
        let good = Influence::new([0, 2, 0, 0], [0.5, 1.5, 0.0, 0.0], &order).unwrap();
        assert_eq!(good.joints[..2], [2, 1]);
        assert_eq!(good.weights, [0.25, 0.75, 0.0, 0.0]);
        assert!(Influence::new([0; 4], [0.0; 4], &order).is_err());
        assert!(Influence::new([3, 0, 0, 0], [1.0, 0.0, 0.0, 0.0], &order).is_err());
    }

    #[test]
    fn normals_stay_perpendicular_when_squashed() {
        let squash = Mat4::from_scale(Vec3::new(1.0, 0.2, 1.0));
        let (normal, along) = (Vec3::new(1.0, 1.0, 0.0), Vec3::new(1.0, -1.0, 0.0));
        assert_eq!(normal.dot(along), 0.0);
        let turned = normal_matrix(squash) * normal;
        assert!(turned.dot(squash.transform_vector3(along)).abs() < 1e-5);
    }

    #[test]
    fn material_names_choose_the_shading() {
        let chosen = [("water".into(), MaterialKind::Filling)].into();
        for (name, kind) in [
            ("terrain", MaterialKind::Terrain),
            ("moss_rock.002", MaterialKind::MossRock),
            ("foliage.petal", MaterialKind::Foliage),
            ("glass", MaterialKind::Glass),
            ("filling.001", MaterialKind::Filling),
            ("water", MaterialKind::Filling),
            ("glow", MaterialKind::Glow),
            ("window", MaterialKind::Window),
            ("wood", MaterialKind::Ramp),
        ] {
            assert_eq!(MaterialKind::from_name(name, &chosen), kind);
        }
    }
}
