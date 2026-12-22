//! What is under the mouse.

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
        let min = points().copied().reduce(Vec3::min).unwrap_or_default();
        let max = points().copied().reduce(Vec3::max).unwrap_or_default();
        Self { min, max }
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

/// The nearest object that the ray goes through, and how far away it is. Things that are not `wanted`
/// are never in the way.
///
/// It tests boxes instead of the exact shapes, because thin things would be hard to click.
pub fn pick(world: &World, ray: &Ray, wanted: impl Fn(Entity) -> bool) -> Option<(Entity, f32)> {
    world
        .query::<(Entity, &Bounds, &Transform)>()
        .iter()
        .filter(|(entity, ..)| wanted(*entity))
        .filter_map(|(entity, bounds, place)| {
            // Turning the ray instead of the box keeps the box's sides along the axes. The direction
            // is not made one unit long again, so distances stay those of the world.
            let inverse = place.matrix().inverse();
            let local = Ray {
                origin: inverse.transform_point3(ray.origin),
                direction: inverse.transform_vector3(ray.direction),
            };
            Some((entity, bounds.hit(&local)?))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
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
