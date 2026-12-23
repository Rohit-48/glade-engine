//! Solid things and how a character moves among them. Rapier does the geometry.

use anyhow::{Context as _, Result};
use glam::{Mat4, Vec3};
use hecs::{Entity, World};
use rapier3d::{
    control::{CharacterAutostep, CharacterLength, KinematicCharacterController},
    parry::shape::Capsule,
    prelude::{ColliderBuilder, PhysicsWorld, Pose, QueryFilter, QueryPipeline},
};

use crate::{
    assets::gltf::Model,
    game::{Plugin, Setup},
    scene::{Scene, Solidity},
    time::STEP,
    transform::Transform,
};

/// Switches on `Context::physics`.
pub struct Physics;

impl Plugin for Physics {
    fn name(&self) -> &'static str {
        "Physics"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        setup.physics = true;
        Ok(())
    }
}

/// The shape of something that walks: a capsule, which is a cylinder with round ends. It slides
/// along anything without catching on edges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Walker {
    pub radius: f32,
    /// Half the height of the cylinder, without its round ends.
    pub half_height: f32,
    /// Highest step it can walk up or down.
    pub step_height: f32,
    /// Steepest ground it can climb.
    pub max_slope_degrees: f32,
}

/// All solid things of the scene, and those that were spawned later. Children of other objects are not
/// solid, and neither are prefabs with `moves: true`, unless they have `stays_solid: true` too.
pub struct Solids {
    world: PhysicsWorld,
    moving: Vec<Moving>,
}

/// Something solid that can be somewhere else in the next step.
struct Moving {
    entity: Entity,
    /// Where it was when it was made solid. The points of its shape belong to that place.
    from: Mat4,
    now: Mat4,
}

/// Result of one step of walking.
pub struct Walked {
    /// Where the feet are now.
    pub feet: Vec3,
    pub grounded: bool,
    /// What was in the way, including the ground.
    pub touched: Vec<Entity>,
}

impl Solids {
    /// `entities` are the ones that show the scene's objects.
    pub(crate) fn new(scene: &Scene, entities: &[Entity]) -> Result<Self> {
        let mut solids = Self {
            world: PhysicsWorld::new(),
            moving: Vec::new(),
        };
        for (index, (object, entity)) in scene.objects.iter().zip(entities).enumerate() {
            let (Some(model), Some(solidity)) = (object.model, object.solidity) else {
                continue;
            };
            let (model, place) = (&scene.models[model], object.transform);
            let added = solids.insert(model, place, *entity, solidity);
            added.with_context(|| format!("object {index} cannot be made solid"))?;
        }
        // Nothing moves by itself, so one step is enough to sort everything for fast searching.
        solids.world.step();
        Ok(solids)
    }

    /// Something solid has appeared.
    pub(crate) fn add(
        &mut self,
        model: &Model,
        place: Mat4,
        entity: Entity,
        solidity: Solidity,
    ) -> Result<()> {
        self.insert(model, place, entity, solidity)?;
        self.world.step();
        Ok(())
    }

    fn insert(
        &mut self,
        model: &Model,
        place: Mat4,
        entity: Entity,
        solidity: Solidity,
    ) -> Result<()> {
        for (points, triangles) in model.solid_parts() {
            let points = points.iter().map(|p| place.transform_point3(*p)).collect();
            let triangles = triangles.as_chunks::<3>().0.to_vec();
            let shape = ColliderBuilder::trimesh(points, triangles)?.user_data(owner(entity));
            self.world.insert_collider(shape, None);
        }
        if solidity == Solidity::Moving {
            self.moving.push(Moving {
                entity,
                from: place,
                now: place,
            });
        }
        Ok(())
    }

    /// Takes the shapes of everything that moves to where the objects are now. The engine does it after
    /// each step of the game.
    ///
    /// The points of a shape were calculated for the place where it started. `now * from⁻¹` first undoes
    /// that place and then applies the new one, so it is how far the shape has to go.
    pub(crate) fn follow(&mut self, world: &World) {
        let mut has_moved = false;
        for moving in &mut self.moving {
            let Ok(place) = world.get::<&Transform>(moving.entity) else {
                continue;
            };
            let now = place.matrix();
            if now.abs_diff_eq(moving.now, 1e-6) {
                continue;
            }
            (moving.now, has_moved) = (now, true);
            let (_, rotation, translation) =
                (now * moving.from.inverse()).to_scale_rotation_translation();
            let pose = Pose::from_parts(translation, rotation);
            for (_, collider) in self.world.colliders.iter_mut() {
                if collider.user_data == owner(moving.entity) {
                    collider.set_position(pose);
                }
            }
        }
        if has_moved {
            self.world.step();
        }
    }

    /// Something has gone. Things that were never solid change nothing.
    pub(crate) fn remove(&mut self, entity: Entity) {
        self.moving.retain(|moving| moving.entity != entity);
        let gone: Vec<_> = self
            .world
            .colliders
            .iter()
            .filter(|(_, collider)| collider.user_data == owner(entity))
            .map(|(handle, _)| handle)
            .collect();
        if !gone.is_empty() {
            for handle in gone {
                self.world.remove_collider(handle);
            }
            self.world.step();
        }
    }

    /// Moves someone as far as the world allows. Hitting something keeps the part
    /// of the movement that runs along the surface and drops the part that goes into it. That is
    /// why walking into a wall at an angle slides along the wall.
    pub fn walk(&self, walker: &Walker, feet: Vec3, movement: Vec3) -> Walked {
        let height = CharacterLength::Absolute(walker.step_height);
        let controller = KinematicCharacterController {
            offset: CharacterLength::Absolute(0.02),
            autostep: Some(CharacterAutostep {
                max_height: height,
                min_width: CharacterLength::Absolute(0.2),
                include_dynamic_bodies: false,
            }),
            max_slope_climb_angle: walker.max_slope_degrees.to_radians(),
            min_slope_slide_angle: walker.max_slope_degrees.to_radians(),
            snap_to_ground: Some(height),
            ..Default::default()
        };
        let to_center = Vec3::Y * (walker.half_height + walker.radius);
        let (world, queries) = (&self.world, self.queries());
        let mut touched = Vec::new();
        let moved = controller.move_shape(
            STEP,
            &queries,
            &Capsule::new_y(walker.half_height, walker.radius),
            &Pose::from_translation(feet + to_center),
            movement,
            |hit| {
                touched.extend(Entity::from_bits(
                    world.colliders[hit.handle].user_data as u64,
                ))
            },
        );
        Walked {
            feet: feet + moved.translation,
            grounded: moved.grounded,
            touched,
        }
    }

    /// Whether someone could stand here without touching anything that is too high to step on.
    pub fn is_free(&self, walker: &Walker, feet: Vec3) -> bool {
        // The capsule without its lowest part. A very low step leaves a ball.
        let half_height = (walker.half_height - walker.step_height / 2.0).max(0.0);
        let top = 2.0 * (walker.half_height + walker.radius);
        let center = feet + Vec3::Y * (top - half_height - walker.radius);
        let shape = Capsule::new_y(half_height, walker.radius);
        let queries = self.queries();
        let mut touched = queries.intersect_shape(Pose::from_translation(center), &shape);
        touched.next().is_none()
    }

    fn queries(&self) -> QueryPipeline<'_> {
        let world = &self.world;
        world.broad_phase.as_query_pipeline(
            world.narrow_phase.query_dispatcher(),
            &world.bodies,
            &world.colliders,
            QueryFilter::default(),
        )
    }

    /// Puts something that floats down on whatever is below it.
    pub fn drop_to_ground(&self, walker: &Walker, feet: Vec3) -> Vec3 {
        let landed = self.walk(walker, feet, Vec3::NEG_Y * 50.0);
        if landed.grounded { landed.feet } else { feet }
    }
}

/// What a collider remembers of the entity that it belongs to.
fn owner(entity: Entity) -> u128 {
    entity.to_bits().get().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::gltf::{MaterialData, MaterialKind, MeshData};
    use crate::{camera::Camera, scene::Object};

    /// A flat square in the plane that `transform` turns away from the ground.
    fn square(transform: Mat4, moves: bool) -> Object {
        Object::of_model(0, transform, moves)
    }

    #[test]
    fn walking_stops_at_solid_things_and_says_which() {
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let model = Model {
            meshes: vec![MeshData {
                positions: corners.map(|(x, z)| Vec3::new(x, 0.0, z) * 9.0).to_vec(),
                indices: vec![0, 2, 1, 0, 3, 2],
                ..Default::default()
            }],
            materials: vec![MaterialData {
                color: [1.0; 3],
                image: None,
                kind: MaterialKind::Ramp,
            }],
            ..Default::default()
        };
        let wall = |z| {
            let upright = Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
            Mat4::from_translation(Vec3::new(0.0, 0.0, z)) * upright
        };
        let objects = vec![
            square(Mat4::IDENTITY, false),
            // Something that moves is not in the way.
            square(wall(-1.0), true),
            square(wall(-3.0), false),
        ];
        let mut world = hecs::World::new();
        let entities: Vec<_> = objects.iter().map(|_| world.spawn(())).collect();
        let camera = Camera::looking_at(Vec3::Z, Vec3::ZERO, 1.0);
        let scene = Scene::from_parts(camera, vec![model], objects);
        let mut physics = Solids::new(&scene, &entities).unwrap();

        let walker = Walker {
            radius: 0.3,
            half_height: 0.2,
            step_height: 0.2,
            max_slope_degrees: 45.0,
        };
        let mut feet = physics.drop_to_ground(&walker, Vec3::Y * 2.0);
        assert!(feet.y.abs() < 0.05, "{feet}");
        let mut touched = Vec::new();
        for _ in 0..120 {
            let walked = physics.walk(&walker, feet, Vec3::new(0.0, -0.01, -3.0 * STEP));
            assert!(walked.grounded);
            touched.extend(walked.touched);
            feet = walked.feet;
        }
        assert!((feet.z + 2.7).abs() < 0.05, "{feet}");
        assert!(touched.contains(&entities[2]) && !touched.contains(&entities[1]));
        // Standing on the ground is fine, standing in a wall is not.
        for (z, free) in [(0.0, true), (-2.5, true), (-2.9, false)] {
            let feet = Vec3::new(0.0, 0.0, z);
            assert_eq!(physics.is_free(&walker, feet), free, "{z}");
        }
        // The same wall appears somewhere else, and goes away again.
        let (new, there) = (world.spawn(()), Vec3::new(0.0, 0.0, 3.0));
        assert!(physics.is_free(&walker, there));
        let model = &scene.models[0];
        physics.add(model, wall(3.0), new, Solidity::Fixed).unwrap();
        assert!(!physics.is_free(&walker, there));
        physics.remove(new);
        assert!(physics.is_free(&walker, there));

        // One that moves is in the way wherever it is.
        let place = Transform::from_matrix(wall(3.0));
        let moving = world.spawn((place,));
        physics
            .add(model, wall(3.0), moving, Solidity::Moving)
            .unwrap();
        for (z, x) in [(1.5, 0.0), (3.0, 0.0), (3.0, 40.0)] {
            world.get::<&mut Transform>(moving).unwrap().position = Vec3::new(x, 0.0, z);
            physics.follow(&world);
            for stand in [1.5, 3.0] {
                let is_free = x > 0.0 || stand != z;
                let feet = Vec3::new(0.0, 0.0, stand);
                assert_eq!(physics.is_free(&walker, feet), is_free, "{z} {x} {stand}");
            }
        }
    }
}
