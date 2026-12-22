//! Scatters blades of grass and moss over models. Plain data, no GPU.

use std::collections::{BTreeMap, HashMap};

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

use crate::{
    assets::gltf::{MaterialKind, MeshData, normal_matrix},
    scene::Scene,
};

/// Side of a chunk in world units. Smaller chunks cull better but need more draw calls.
const CHUNK_SIZE: f32 = 4.0;
/// Grid size for finding ground underneath objects.
const COVER_CELL: f32 = 0.1;
/// Grass grows underneath things that hang higher than this above the ground.
const HEADROOM: f32 = 1.5;
/// Moss does not grow on faces that point further down than this.
const MOSS_MIN_UP: f32 = 0.1;

/// One blade as the GPU reads it. Must match `Blade` in `grass.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Blade {
    pub root: Vec3,
    /// Direction the blade leans in, as a fraction of a full turn.
    angle: u16,
    /// Position in its chunk, 0 to 1. Thinning removes the highest ranks first.
    rank: u16,
    /// Normal of the ground below, so that a meadow shades like the ground it grows on.
    normal: [i8; 3],
    /// 0 for grass, 127 for moss.
    kind: i8,
    /// Random variation of height, width, lean and tint.
    random: [u8; 4],
}

/// Neighbouring blades of one kind that are culled and thinned together.
#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    pub first: u32,
    pub count: u32,
    /// Bounds of the roots, not of the blades.
    pub min: Vec3,
    pub max: Vec3,
}

#[derive(Debug, PartialEq)]
pub struct Meadow {
    pub blades: Vec<Blade>,
    pub chunks: Vec<Chunk>,
}

impl Meadow {
    /// Grows grass on terrain and moss on moss rocks. The same scene always gives the same blades.
    pub fn grow(scene: &Scene) -> Self {
        let mut random = Random(1);
        let cover = Cover::new(scene);
        // An ordered map, because the order of a HashMap changes from run to run.
        let mut cells: BTreeMap<_, Vec<Blade>> = BTreeMap::new();
        for object in &scene.objects {
            let model = &scene.models[object.model];
            for mesh in &model.meshes {
                let (density, moss) = match model.materials[mesh.material].kind {
                    MaterialKind::Terrain => (scene.growth.grass_per_unit, false),
                    MaterialKind::MossRock => (scene.growth.moss_per_unit, true),
                    _ => continue,
                };
                scatter(
                    mesh,
                    object.transform,
                    density,
                    moss,
                    &mut random,
                    |blade| {
                        if !moss && cover.hides(blade.root) {
                            return;
                        }
                        let cell = (blade.root / CHUNK_SIZE).floor();
                        let key = (moss, cell.x as i32, cell.z as i32);
                        cells.entry(key).or_default().push(blade);
                    },
                );
            }
        }

        let (mut blades, mut chunks) = (Vec::new(), Vec::new());
        for mut cell in cells.into_values() {
            random.shuffle(&mut cell);
            let count = cell.len();
            for (index, blade) in cell.iter_mut().enumerate() {
                blade.rank = (index * usize::from(u16::MAX) / count) as u16;
            }
            chunks.push(Chunk {
                first: blades.len() as u32,
                count: count as u32,
                min: cell.iter().map(|b| b.root).fold(Vec3::INFINITY, Vec3::min),
                max: cell
                    .iter()
                    .map(|b| b.root)
                    .fold(Vec3::NEG_INFINITY, Vec3::max),
            });
            blades.extend(cell);
        }
        Self { blades, chunks }
    }
}

/// Lowest point of all objects above each spot of ground. Without it, tips of blades that grow
/// underneath a rock would stick out of its sides.
struct Cover(HashMap<(i32, i32), f32>);

impl Cover {
    fn new(scene: &Scene) -> Self {
        let mut cover = Self(HashMap::new());
        for object in &scene.objects {
            // Walks away, so grass must grow where it starts.
            if object.moves {
                continue;
            }
            let model = &scene.models[object.model];
            for mesh in &model.meshes {
                // Grass grows right up to flowers.
                let kind = model.materials[mesh.material].kind;
                if matches!(kind, MaterialKind::Terrain | MaterialKind::Foliage) {
                    continue;
                }
                // A blade that leans into a rock disappears in it, but inside glass it would show.
                let margin = if kind == MaterialKind::Glass {
                    0.35
                } else {
                    0.0
                };
                for corners in mesh.indices.as_chunks::<3>().0 {
                    cover.add(
                        margin,
                        corners.map(|index| {
                            object
                                .transform
                                .transform_point3(mesh.positions[index as usize])
                        }),
                    );
                }
            }
        }
        cover
    }

    fn cell(point: Vec3) -> (i32, i32) {
        let cell = (point / COVER_CELL).floor();
        (cell.x as i32, cell.z as i32)
    }

    /// Marks every cell the triangle's bounds touch. That is a little too much, which leaves a
    /// small gap around objects. The margin widens it.
    fn add(&mut self, margin: f32, corners: [Vec3; 3]) {
        let [a, b, c] = corners;
        let (min, max) = (a.min(b).min(c), a.max(b).max(c));
        let ((x0, z0), (x1, z1)) = (Self::cell(min - margin), Self::cell(max + margin));
        for x in x0..=x1 {
            for z in z0..=z1 {
                let lowest = self.0.entry((x, z)).or_insert(f32::INFINITY);
                *lowest = lowest.min(min.y);
            }
        }
    }

    fn hides(&self, root: Vec3) -> bool {
        self.0
            .get(&Self::cell(root))
            .is_some_and(|lowest| *lowest < root.y + HEADROOM)
    }
}

/// Spreads blades evenly over the surface, `density` per square unit.
fn scatter(
    mesh: &MeshData,
    transform: Mat4,
    density: f32,
    moss: bool,
    random: &mut Random,
    mut add: impl FnMut(Blade),
) {
    let to_world = normal_matrix(transform);
    for corners in mesh.indices.as_chunks::<3>().0 {
        let corners = corners.map(|index| index as usize);
        let [a, b, c] = corners.map(|i| transform.transform_point3(mesh.positions[i]));
        let area = (b - a).cross(c - a).length() / 2.0;
        // Rounding up or down at random keeps small triangles from always getting none.
        let count = (area * density + random.unit()) as u32;
        for _ in 0..count {
            // Barycentric weights: how much each corner counts at this point. The square root
            // makes up for the triangle getting narrower towards its first corner.
            let (across, along) = (random.unit().sqrt(), random.unit());
            let weights = [1.0 - across, across * (1.0 - along), across * along];
            let blend = |values: &[Vec3]| -> Vec3 {
                corners
                    .iter()
                    .zip(weights)
                    .map(|(&i, w)| values[i] * w)
                    .sum()
            };
            let normal = (to_world * blend(&mesh.normals)).normalize_or(Vec3::Y);
            let grows = if moss {
                normal.y > MOSS_MIN_UP
            } else {
                random.unit() < blend(&mesh.colors).x
            };
            if !grows {
                continue;
            }
            add(Blade {
                root: transform.transform_point3(blend(&mesh.positions)),
                angle: random.next() as u16,
                rank: 0,
                normal: (normal * 127.0).round().to_array().map(|v| v as i8),
                kind: if moss { 127 } else { 0 },
                random: (random.next() as u32).to_le_bytes(),
            });
        }
    }
}

/// SplitMix64, a small random number generator that gives the same numbers on every machine.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// From 0 up to but not including 1.
    fn unit(&mut self) -> f32 {
        // An f32 holds 24 bits exactly.
        (self.next() >> 40) as f32 / (1 << 24) as f32
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for last in (1..items.len()).rev() {
            let other = self.next() % (last as u64 + 1);
            items.swap(last, other as usize);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        assets::gltf::{MaterialData, Model},
        camera::Camera,
        scene::Object,
    };

    /// A sloped 10 x 10 square that is painted bare on one side.
    fn slope() -> MeshData {
        let positions = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]
            .map(|(x, z)| Vec3::new(x, x * 0.5, z));
        MeshData {
            positions: positions.to_vec(),
            normals: vec![Vec3::new(-0.5, 1.0, 0.0).normalize(); 4],
            uvs: vec![Default::default(); 4],
            colors: [0.0, 1.0, 1.0, 0.0].map(|grass| Vec3::X * grass).to_vec(),
            indices: vec![0, 2, 1, 0, 3, 2],
            material: 0,
            influences: None,
        }
    }

    fn roots(moss: bool) -> Vec<Vec3> {
        let mut roots = Vec::new();
        scatter(
            &slope(),
            Mat4::IDENTITY,
            50.0,
            moss,
            &mut Random(7),
            |blade| roots.push(blade.root),
        );
        roots
    }

    #[test]
    fn blades_cover_the_surface_evenly() {
        let roots = roots(true);
        let area = 10.0 * 125f32.sqrt();
        assert!((roots.len() as f32 / (area * 50.0) - 1.0).abs() < 0.03);
        assert!(roots.iter().all(|p| (p.y - p.x * 0.5).abs() < 1e-4));
        for quarter in 0..4 {
            let inside = |p: &&Vec3| (p.x / 5.0) as i32 + 2 * (p.z / 5.0) as i32 == quarter;
            let share = roots.iter().filter(inside).count() as f32 / roots.len() as f32;
            assert!((share - 0.25).abs() < 0.03, "{share}");
        }
    }

    #[test]
    fn painted_density_thins_the_grass() {
        let roots = roots(false);
        let on_bare_side = roots.iter().filter(|p| p.x < 5.0).count() as f32;
        // Density rises from 0 to 1, so a quarter of the blades fall in the lower half.
        assert!((on_bare_side / roots.len() as f32 - 0.25).abs() < 0.04);
    }

    #[test]
    fn no_grass_underneath_low_objects() {
        let triangle = |y| [(0.0, 0.0), (2.0, 0.0), (0.0, 2.0)].map(|(x, z)| Vec3::new(x, y, z));
        let mut cover = Cover(HashMap::new());
        cover.add(0.0, triangle(1.0));
        assert!(cover.hides(Vec3::new(0.5, 0.0, 0.5)));
        assert!(!cover.hides(Vec3::new(3.0, 0.0, 0.5)), "beside it");
        assert!(!cover.hides(Vec3::new(0.5, -5.0, 0.5)), "far below it");
    }

    #[test]
    fn chunks_hold_every_blade_once_and_are_repeatable() {
        let material = MaterialData {
            color: [1.0; 3],
            image: None,
            kind: MaterialKind::Terrain,
        };
        let model = Model {
            meshes: vec![slope()],
            materials: vec![material],
            ..Default::default()
        };
        let object = Object {
            name: "hill".into(),
            model: 0,
            transform: Mat4::IDENTITY,
            moves: false,
        };
        let camera = Camera::looking_at(Vec3::Z, Vec3::ZERO, 1.0);
        let mut scene = Scene::from_parts(camera, vec![model], vec![object]);
        scene.growth.grass_per_unit = 50.0;
        let meadow = Meadow::grow(&scene);
        assert!(meadow.blades.len() > 1000 && meadow.chunks.len() > 4);
        let mut next = 0;
        for chunk in &meadow.chunks {
            assert_eq!(chunk.first, next);
            next += chunk.count;
            let blades = &meadow.blades[chunk.first as usize..next as usize];
            assert!(blades.is_sorted_by_key(|b| b.rank));
            assert!(blades.iter().all(|b| b.kind == blades[0].kind));
            assert!((chunk.max - chunk.min).x <= CHUNK_SIZE);
        }
        assert_eq!(next as usize, meadow.blades.len());
        assert!(meadow == Meadow::grow(&scene));
    }
}
