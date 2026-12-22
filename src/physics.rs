//! Solid things and how a character moves among them. Rapier does the geometry.

use anyhow::{Context, Result};
use glam::Vec3;
use rapier3d::{
    control::{CharacterAutostep, CharacterLength, KinematicCharacterController},
    prelude::{ColliderBuilder, PhysicsWorld, Pose, QueryFilter, SharedShape},
};

use crate::{
    scene::{Role, Scene},
    time::STEP,
};

/// The character is a capsule, a cylinder with round ends. It slides along anything without
/// catching on edges.
const RADIUS: f32 = 0.36;
const HALF_HEIGHT: f32 = 0.05;
/// Steepest ground the character can climb.
const MAX_SLOPE_DEGREES: f32 = 52.0;

pub struct Physics {
    world: PhysicsWorld,
    capsule: SharedShape,
    controller: KinematicCharacterController,
}

/// Result of one step of walking.
pub struct Walked {
    /// Where the feet are now.
    pub feet: Vec3,
    pub grounded: bool,
    /// Indices of the scene objects that were in the way.
    pub touched: Vec<usize>,
}

impl Physics {
    pub fn new(scene: &Scene) -> Result<Self> {
        let mut world = PhysicsWorld::new();
        for (index, object) in scene.objects.iter().enumerate() {
            if object.role == Role::Player {
                continue;
            }
            for (points, triangles) in scene.models[object.model].solid_parts() {
                let points = points
                    .iter()
                    .map(|p| object.transform.transform_point3(*p))
                    .collect();
                let triangles = triangles.as_chunks::<3>().0.to_vec();
                let shape = ColliderBuilder::trimesh(points, triangles)
                    .with_context(|| format!("object {index} cannot be made solid"))?
                    .user_data(index as u128);
                world.insert_collider(shape, None);
            }
        }
        // Nothing moves by itself, so one step is enough to sort everything for fast searching.
        world.step();
        Ok(Self {
            world,
            capsule: SharedShape::capsule_y(HALF_HEIGHT, RADIUS),
            controller: KinematicCharacterController {
                offset: CharacterLength::Absolute(0.02),
                autostep: Some(CharacterAutostep {
                    max_height: CharacterLength::Absolute(0.25),
                    min_width: CharacterLength::Absolute(0.2),
                    include_dynamic_bodies: false,
                }),
                max_slope_climb_angle: MAX_SLOPE_DEGREES.to_radians(),
                min_slope_slide_angle: MAX_SLOPE_DEGREES.to_radians(),
                snap_to_ground: Some(CharacterLength::Absolute(0.25)),
                ..Default::default()
            },
        })
    }

    /// Moves the character as far as the world allows. When it hits something it keeps the part
    /// of the movement that runs along the surface and drops the part that goes into it. That is
    /// why walking into a wall at an angle slides along the wall.
    pub fn walk(&self, feet: Vec3, movement: Vec3) -> Walked {
        let to_center = Vec3::Y * (HALF_HEIGHT + RADIUS);
        let world = &self.world;
        let queries = world.broad_phase.as_query_pipeline(
            world.narrow_phase.query_dispatcher(),
            &world.bodies,
            &world.colliders,
            QueryFilter::default(),
        );
        let mut touched = Vec::new();
        let moved = self.controller.move_shape(
            STEP,
            &queries,
            &*self.capsule,
            &Pose::from_translation(feet + to_center),
            movement,
            |hit| touched.push(world.colliders[hit.handle].user_data as usize),
        );
        Walked {
            feet: feet + moved.translation,
            grounded: moved.grounded,
            touched,
        }
    }

    /// Puts something that floats down on whatever is below it.
    pub fn drop_to_ground(&self, feet: Vec3) -> Vec3 {
        let landed = self.walk(feet, Vec3::NEG_Y * 50.0);
        if landed.grounded { landed.feet } else { feet }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_world_is_solid() {
        let scene = Scene::load("demo").unwrap();
        let physics = Physics::new(&scene).unwrap();
        let lantern = scene.find(Role::Lantern).unwrap();
        let place = scene.objects[lantern].transform.w_axis.truncate();

        // Falls onto the ground in front of the lantern, then walks into it for two seconds.
        let mut feet = physics.drop_to_ground(place + Vec3::new(0.0, 3.0, 4.0));
        assert!((feet.y - place.y).abs() < 0.6, "{feet}");
        let mut touched = false;
        for _ in 0..120 {
            let walked = physics.walk(feet, Vec3::new(0.0, -0.01, -3.0 * STEP));
            touched |= walked.touched.contains(&lantern);
            feet = walked.feet;
        }
        assert!(touched);
        assert!(
            feet.z > place.z + 0.6,
            "stopped by the lantern, not inside: {feet}"
        );
    }
}
