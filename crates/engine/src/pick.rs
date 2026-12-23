//! What is under the mouse.

use std::sync::Arc;

use glam::Vec3;
use hecs::{Entity, World};

use crate::{assets::gltf::Model, transform::Transform};

/// A straight line that starts somewhere and never ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub direction: Vec3,
}

impl Ray {
    pub fn at(&self, distance: f32) -> Vec3 {
        self.origin + self.direction * distance
    }

    /// Where it goes through a level floor.
    pub fn at_height(&self, height: f32) -> Option<Vec3> {
        let distance = (height - self.origin.y) / self.direction.y;
        (distance.is_finite() && distance >= 0.0).then(|| self.at(distance))
    }
}

/// A box around an object, in the space of its model. Everything with a model has one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

impl Bounds {
    pub(crate) fn of_model(model: &Model) -> Self {
        let points = || model.meshes.iter().flat_map(|mesh| &mesh.positions);
        Self::around(points().copied())
    }

    fn around(points: impl Iterator<Item = Vec3> + Clone) -> Self {
        Self {
            min: points.clone().reduce(Vec3::min).unwrap_or_default(),
            max: points.reduce(Vec3::max).unwrap_or_default(),
        }
    }

    pub fn center(&self) -> Vec3 {
        self.min.midpoint(self.max)
    }

    /// How far along the ray it enters the box. A ray that starts inside gives 0.
    ///
    /// Between each pair of opposite sides, the ray is inside for some stretch of its length. It is
    /// inside the box where all three stretches overlap.
    fn hit(&self, ray: &Ray) -> Option<f32> {
        let a = (self.min - ray.origin) / ray.direction;
        let b = (self.max - ray.origin) / ray.direction;
        let enter = a.min(b).max_element().max(0.0);
        let leave = a.max(b).min_element();
        (enter <= leave).then_some(enter)
    }
}

/// The triangles that a click can hit, in the space of the model. Meshes whose name starts with `col_`
/// replace the visible ones. That helps with thin things, which are hard to click.
///
/// They are in small groups, each with a box around it. Neighbours in a mesh are mostly neighbours in space
/// too, so a ray misses nearly all boxes, and with them all the triangles inside.
#[derive(Debug, Clone)]
pub(crate) struct Surface {
    /// Around all of them. It can be larger than the visible model.
    bounds: Bounds,
    groups: Arc<Vec<(Bounds, Vec<[Vec3; 3]>)>>,
}

/// How many triangles share a box.
const GROUP: usize = 24;

impl Surface {
    /// None for a model with a skeleton. Its box has to do, because its triangles move.
    pub fn of_model(model: &Model) -> Option<Self> {
        if model.skeleton.is_some() {
            return None;
        }
        let visible = || model.meshes.iter().map(|m| (&m.positions, &m.indices));
        let hidden = || model.colliders.iter().map(|(points, i)| (points, i));
        let parts: Vec<_> = match model.colliders.is_empty() {
            true => visible().collect(),
            false => hidden().collect(),
        };
        let corners = |(points, indices): (&Vec<Vec3>, &Vec<u32>)| {
            let triangles = indices.as_chunks::<3>().0.iter();
            let triangles = triangles.map(|t| t.map(|i| points[i as usize]));
            triangles.collect::<Vec<_>>()
        };
        let triangles: Vec<_> = parts.into_iter().flat_map(corners).collect();
        let groups = triangles.chunks(GROUP).map(|group| {
            let bounds = Bounds::around(group.iter().flatten().copied());
            (bounds, group.to_vec())
        });
        Some(Self {
            bounds: Bounds::around(triangles.iter().flatten().copied()),
            groups: Arc::new(groups.collect()),
        })
    }

    fn hit(&self, ray: &Ray) -> Option<f32> {
        let near = self
            .groups
            .iter()
            .filter(|(bounds, _)| bounds.hit(ray).is_some());
        let triangles = near.flat_map(|(_, triangles)| triangles);
        let hits = triangles.filter_map(|corners| meet(corners, ray));
        hits.min_by(f32::total_cmp)
    }
}

/// How far along the ray it goes through a triangle, from either side.
///
/// Every point of the triangle's plane is `a + u * ab + v * ac`, and every point of the ray is
/// `origin + t * direction`. Setting them equal gives three equations, one per axis, for u, v and t. The
/// point is inside the triangle if u and v are not negative and add up to 1 at most.
fn meet([a, b, c]: &[Vec3; 3], ray: &Ray) -> Option<f32> {
    let (ab, ac) = (*b - *a, *c - *a);
    let across = ray.direction.cross(ac);
    let scale = ab.dot(across);
    if scale == 0.0 {
        return None;
    }
    let from = ray.origin - *a;
    let u = from.dot(across) / scale;
    let along = from.cross(ab);
    let v = ray.direction.dot(along) / scale;
    let t = ac.dot(along) / scale;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t >= 0.0).then_some(t)
}

/// The nearest object that the ray hits, and how far away it is. Things that are not `wanted` are
/// never in the way. Objects with a skeleton count as a box.
pub fn pick(world: &World, ray: &Ray, wanted: impl Fn(Entity) -> bool) -> Option<(Entity, f32)> {
    let mut objects = world.query::<(Entity, &Bounds, &Transform, Option<&Surface>)>();
    // Most rays miss the box, and testing that is much quicker.
    let mut boxes: Vec<_> = objects
        .iter()
        .filter_map(|(entity, bounds, place, surface)| {
            // Turning the ray instead of the box keeps the box's sides along the axes. The direction
            // is not made one unit long again, so distances stay those of the world.
            let inverse = place.matrix().inverse();
            let local = Ray {
                origin: inverse.transform_point3(ray.origin),
                direction: inverse.transform_vector3(ray.direction),
            };
            let bounds = surface.map_or(bounds, |surface| &surface.bounds);
            Some((bounds.hit(&local)?, entity, local, surface))
        })
        .collect();
    boxes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut nearest: Option<(Entity, f32)> = None;
    for (box_hit, entity, local, surface) in boxes {
        // Nothing in the boxes that are left can be nearer.
        if nearest.is_some_and(|(_, distance)| distance <= box_hit) {
            break;
        }
        if !wanted(entity) {
            continue;
        }
        let hit = surface.map_or(Some(box_hit), |surface| surface.hit(&local));
        if let Some(hit) = hit
            && nearest.is_none_or(|(_, distance)| hit < distance)
        {
            nearest = Some((entity, hit));
        }
    }
    nearest
}

#[cfg(test)]
mod tests {
    use glam::Quat;

    use super::*;

    const RAY: Ray = Ray {
        origin: Vec3::new(0.0, 5.0, 0.0),
        direction: Vec3::NEG_Y,
    };

    #[test]
    fn the_nearest_wanted_box_is_picked() {
        let mut world = World::new();
        // Long along X, but turned so that it is long along Z.
        let place = |position: Vec3| Transform {
            rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            scale: Vec3::ONE * 0.5,
            position,
        };
        let bounds = Bounds {
            min: Vec3::new(-4.0, -1.0, -1.0),
            max: Vec3::new(4.0, 1.0, 1.0),
        };
        let low = world.spawn((place(Vec3::ZERO), bounds));
        let high = world.spawn((place(Vec3::Y * 2.0), bounds));
        let picked = |x, z| {
            let origin = Vec3::new(x, 5.0, z);
            (
                pick(&world, &Ray { origin, ..RAY }, |_| true),
                pick(&world, &Ray { origin, ..RAY }, |entity| entity != high),
            )
        };
        assert_eq!(picked(0.0, 0.0), (Some((high, 2.5)), Some((low, 4.5))));
        assert_eq!(picked(0.0, 1.9), (Some((high, 2.5)), Some((low, 4.5))));
        assert_eq!(picked(1.9, 0.0), (None, None));
        let away = Ray {
            direction: Vec3::Y,
            ..RAY
        };
        assert_eq!(pick(&world, &away, |_| true), None, "behind the start");
    }

    #[test]
    fn only_the_surface_can_be_hit_not_the_empty_part_of_the_box() {
        let mut world = World::new();
        let corners = [Vec3::ZERO, Vec3::X * 2.0, Vec3::Z * 2.0];
        let bounds = Bounds {
            min: Vec3::ZERO,
            max: Vec3::new(2.0, 0.0, 2.0),
        };
        let surface = Surface {
            bounds,
            groups: Arc::new(vec![(bounds, vec![corners])]),
        };
        // What can be seen may be smaller than what can be hit.
        let visible = Bounds {
            max: Vec3::ONE * 0.1,
            ..bounds
        };
        let place = Transform::at(Vec3::Y);
        let half = world.spawn((place, visible, surface));
        for direction in [Vec3::NEG_Y, Vec3::Y] {
            let hit = |x, z| {
                let origin = Vec3::new(x, 1.0, z) - direction * 3.0;
                pick(&world, &Ray { origin, direction }, |_| true)
            };
            assert_eq!(hit(0.5, 0.5), Some((half, 3.0)));
            assert_eq!(hit(1.5, 1.5), None);
            assert_eq!(hit(-0.1, 0.5), None);
        }
    }

    #[test]
    fn a_ray_meets_the_floor_ahead_of_it() {
        assert_eq!(RAY.at_height(1.0), Some(Vec3::Y));
        assert_eq!(RAY.at_height(6.0), None);
        let level = Ray {
            direction: Vec3::X,
            ..RAY
        };
        assert_eq!(level.at_height(0.0), None);
    }
}
