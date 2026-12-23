//! Objects that belong to another object: a carried pot, a hat, the plant in a pot.

use std::{collections::HashSet, sync::Arc};

use anyhow::{Context as _, Result, ensure};
use glam::Mat4;
use hecs::{Entity, World};

use crate::{
    animation::{Pose, Skeleton},
    camera::Camera,
    transform::Transform,
};

/// Makes an object follow another one, and disappear with it. After every step the engine sets its
/// `Transform`, which always says where it is in the world. To move it, change `place`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChildOf {
    pub parent: Entity,
    /// Follows this joint of the parent's skeleton instead of the parent's origin.
    pub joint: Option<String>,
    /// Where it is, seen from the parent.
    pub place: Transform,
}

impl ChildOf {
    pub fn new(parent: Entity, place: Transform) -> Self {
        Self {
            parent,
            joint: None,
            place,
        }
    }

    pub fn joint(parent: Entity, joint: &str, place: Transform) -> Self {
        Self {
            parent,
            joint: Some(joint.to_owned()),
            place,
        }
    }
}

/// Keeps an object at a fixed place of the picture, for example what somebody holds in first person. It is
/// lit like everything else there, but nothing in the world is ever in front of it, so it can't get
/// stuck in a wall. Its children come along.
#[derive(Debug, Clone, PartialEq)]
pub struct InView {
    /// Seen from the camera: +X is right, +Y up and -Z ahead.
    pub place: Transform,
}

/// Moves everything with an `InView` along with the game's camera. Call this before `place_children`.
pub(crate) fn place_in_view(world: &mut World, camera: &Camera) {
    for (view, place) in world.query_mut::<(&InView, &mut Transform)>() {
        *place = Transform::from_matrix(camera.matrix() * view.place.matrix());
    }
}

/// All objects with an `InView`, and what belongs to them.
pub(crate) fn in_view(world: &World) -> HashSet<Entity> {
    let mut query = world.query::<(Entity, &InView)>();
    let mut found: HashSet<_> = query.iter().map(|(entity, _)| entity).collect();
    if found.is_empty() {
        return found;
    }
    let mut children = world.query::<(Entity, &ChildOf)>();
    let children: Vec<_> = children
        .iter()
        .map(|(e, child)| (e, child.parent))
        .collect();
    // Each round finds one more generation.
    loop {
        let before = found.len();
        let next = children.iter().filter(|(_, parent)| found.contains(parent));
        let next: Vec<_> = next.map(|(entity, _)| *entity).collect();
        found.extend(next);
        if found.len() == before {
            return found;
        }
    }
}

/// How many parents, grandparents and so on it has. None if one of them is gone.
pub(crate) fn depth(world: &World, entity: Entity) -> Result<Option<usize>> {
    let mut depth = 0;
    let mut now = entity;
    while let Ok(child) = world.get::<&ChildOf>(now) {
        now = child.parent;
        depth += 1;
        ensure!(depth < 100, "an object is its own parent");
        if !world.contains(now) {
            return Ok(None);
        }
    }
    Ok(Some(depth))
}

/// Sorts objects so that children come before their parents. Otherwise they keep their order.
pub(crate) fn children_first(world: &World, entities: Vec<Entity>) -> Result<Vec<Entity>> {
    let mut sorted = Vec::with_capacity(entities.len());
    for entity in entities {
        sorted.push((depth(world, entity)?, entity));
    }
    sorted.sort_by_key(|(depth, _)| std::cmp::Reverse(*depth));
    Ok(sorted.into_iter().map(|(_, entity)| entity).collect())
}

/// Puts every child where its parent takes it. Children whose parent is gone are removed.
///
/// A place is a matrix that turns points of an object into points of the space around it. For a
/// child that space is its parent, so parent * child turns its points into points of the world. Parents
/// go first, because their own place has to be known by then.
pub(crate) fn place_children(world: &mut World) -> Result<()> {
    let mut children = Vec::new();
    let mut orphans = Vec::new();
    for (entity, _) in world.query::<(Entity, &ChildOf)>().iter() {
        match depth(world, entity)? {
            Some(depth) => children.push((depth, entity)),
            None => orphans.push(entity),
        }
    }
    for orphan in orphans {
        world.despawn(orphan)?;
    }
    children.sort_unstable_by_key(|(depth, _)| *depth);
    for (_, entity) in children {
        let child = world.get::<&ChildOf>(entity)?;
        let mut matrix = child.place.matrix();
        if let Some(joint) = &child.joint {
            matrix = joint_place(world, child.parent, joint)? * matrix;
        }
        if let Ok(parent) = world.get::<&Transform>(child.parent) {
            matrix = parent.matrix() * matrix;
        }
        drop(child);
        world.insert_one(entity, Transform::from_matrix(matrix))?;
    }
    Ok(())
}

fn joint_place(world: &World, parent: Entity, joint: &str) -> Result<Mat4> {
    let mut query = world.query_one::<(&Pose, &Arc<Skeleton>)>(parent);
    let (pose, skeleton) = query.get().context("the parent has no skeleton")?;
    Ok(skeleton.place(pose, skeleton.joint(joint)?))
}

#[cfg(test)]
mod tests {
    use glam::{Quat, Vec3};

    use super::*;

    fn at(place: Vec3) -> Transform {
        Transform::at(place)
    }

    #[test]
    fn children_are_ready_before_their_parents() {
        let mut world = World::new();
        let place = Transform::default();
        let bench = world.spawn((place,));
        let pot = world.spawn((ChildOf::new(bench, place),));
        let plant = world.spawn((ChildOf::new(pot, place),));
        let other = world.spawn((place,));
        let sorted = children_first(&world, vec![bench, pot, other, plant]).unwrap();
        assert_eq!(sorted, [plant, pot, bench, other]);
    }

    #[test]
    fn children_follow_through_several_generations() {
        let mut world = World::new();
        let quarter = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let parent = world.spawn((Transform {
            position: Vec3::Y,
            rotation: quarter,
            scale: Vec3::ONE * 2.0,
        },));
        // The grandchild comes first, so its parent's place is not known yet.
        let child = world.reserve_entity();
        let grandchild = world.spawn((ChildOf::new(child, at(Vec3::X)),));
        world
            .insert_one(child, ChildOf::new(parent, at(Vec3::X)))
            .unwrap();
        place_children(&mut world).unwrap();
        // Turning left by 90 degrees makes +X point to -Z, and the parent is twice as large.
        for (entity, expected) in [(child, -2.0), (grandchild, -4.0)] {
            let place = world.get::<&Transform>(entity).unwrap().position;
            assert!(
                place.distance(Vec3::new(0.0, 1.0, expected)) < 1e-5,
                "{place}"
            );
        }

        world.despawn(parent).unwrap();
        place_children(&mut world).unwrap();
        assert!(world.is_empty(), "children disappear with their parent");
    }

    #[test]
    fn things_in_view_stay_in_front_of_the_camera() {
        let mut world = World::new();
        let place = at(Vec3::new(0.2, -0.1, -0.5));
        let hand = world.spawn((at(Vec3::ZERO), InView { place }));
        let pot = world.spawn((ChildOf::new(hand, at(Vec3::Y * 0.1)),));
        let plant = world.spawn((ChildOf::new(pot, at(Vec3::ZERO)),));
        let other = world.spawn((at(Vec3::ZERO),));
        let camera = Camera::looking_at(Vec3::ONE, Vec3::new(3.0, 0.0, 2.0), 1.0);
        place_in_view(&mut world, &camera);
        place_children(&mut world).unwrap();
        let seen = world.get::<&Transform>(plant).unwrap().position;
        let expected = camera.matrix().transform_point3(Vec3::new(0.2, 0.0, -0.5));
        assert!(seen.distance(expected) < 1e-5, "{seen} {expected}");
        assert_eq!(in_view(&world), HashSet::from([hand, pot, plant]));
        assert!(!in_view(&world).contains(&other));
    }

    #[test]
    fn circles_are_reported() {
        let mut world = World::new();
        let a = world.reserve_entity();
        let b = world.spawn((ChildOf::new(a, at(Vec3::X)),));
        world.insert_one(a, ChildOf::new(b, at(Vec3::X))).unwrap();
        assert!(place_children(&mut world).is_err());
    }
}
