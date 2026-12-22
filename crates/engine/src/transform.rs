//! Where things are, and how to show them between two simulation steps.

use glam::{Mat4, Quat, Vec3};
use hecs::World;
use serde::{Deserialize, Serialize};

/// Place, turn and size of an object.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Unchecked")]
pub struct Transform {
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

/// Where the layout put an object. This stays the same while the object moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Start(pub Transform);

/// A `Transform` from a file. A single unusable number in one would spread through the world.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Unchecked {
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
}

impl Default for Unchecked {
    fn default() -> Self {
        let Transform {
            position,
            rotation,
            scale,
        } = Transform::default();
        Self {
            position,
            rotation,
            scale,
        }
    }
}

impl TryFrom<Unchecked> for Transform {
    type Error = &'static str;

    fn try_from(file: Unchecked) -> Result<Self, Self::Error> {
        let numbers = file.position.is_finite() && file.scale.is_finite();
        if !numbers || (file.rotation.length() - 1.0).abs() > 0.01 {
            return Err("this is not a place, turn and size");
        }
        Ok(Self {
            position: file.position,
            rotation: file.rotation,
            scale: file.scale,
        })
    }
}

impl Transform {
    /// Not turned, in its normal size.
    pub fn at(position: Vec3) -> Self {
        Self {
            position,
            ..Default::default()
        }
    }

    pub fn from_matrix(matrix: Mat4) -> Self {
        let (scale, rotation, position) = matrix.to_scale_rotation_translation();
        Self {
            position,
            rotation,
            scale,
        }
    }

    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.position)
    }

    /// Turns around the up axis, counterclockwise seen from above.
    pub fn rotate_y(&mut self, radians: f32) {
        // Rounding errors would slowly make the rotation longer or shorter than 1.
        self.rotation = (Quat::from_rotation_y(radians) * self.rotation).normalize();
    }
}

/// The simulation takes 60 steps per second, but a screen may show 144 pictures. Components with
/// this trait are shown somewhere between their last two states.
pub trait Blend: hecs::Component + Clone {
    /// `t` goes from 0 (`self`) to 1 (`next`).
    fn blend(&self, next: &Self, t: f32) -> Self;
}

impl Blend for Transform {
    fn blend(&self, next: &Self, t: f32) -> Self {
        Self {
            position: self.position.lerp(next.position, t),
            rotation: self.rotation.slerp(next.rotation, t),
            scale: self.scale.lerp(next.scale, t),
        }
    }
}

/// What a component was one step ago.
pub(crate) struct Before<T>(pub T);

/// Call before each step.
pub(crate) fn remember<T: Blend>(world: &mut World) {
    let mut new = Vec::new();
    for (entity, now, before) in world.query_mut::<(hecs::Entity, &T, Option<&mut Before<T>>)>() {
        match before {
            Some(before) => before.0 = now.clone(),
            None => new.push((entity, Before(now.clone()))),
        }
    }
    for (entity, before) in new {
        // It was there a moment ago.
        let _ = world.insert_one(entity, before);
    }
}

/// The state to show, between the previous step (alpha 0) and the current one (alpha 1).
pub(crate) fn between<T: Blend>(before: Option<&Before<T>>, now: &T, alpha: f32) -> T {
    match before {
        // Blending all the way still rounds, and screenshots should show the state itself.
        Some(before) if alpha < 1.0 => before.0.blend(now, alpha),
        _ => now.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn things_are_shown_between_two_steps() {
        let mut world = World::new();
        let place = |x| Transform {
            position: Vec3::X * x,
            ..Transform::from_matrix(Mat4::IDENTITY)
        };
        let entity = world.spawn((place(1.0),));
        remember::<Transform>(&mut world);
        world.get::<&mut Transform>(entity).unwrap().position.x = 3.0;
        let shown = |world: &World, alpha| {
            let mut query = world.query_one::<(&Transform, Option<&Before<Transform>>)>(entity);
            let (now, before) = query.get().unwrap();
            between(before, now, alpha).position.x
        };
        assert_eq!([0.0, 0.5, 1.0].map(|a| shown(&world, a)), [1.0, 2.0, 3.0]);
        remember::<Transform>(&mut world);
        assert_eq!(shown(&world, 0.0), 3.0);
    }

    #[test]
    fn turning_for_a_long_time_keeps_the_size() {
        let mut place = Transform::from_matrix(Mat4::IDENTITY);
        for _ in 0..100_000 {
            place.rotate_y(0.1);
        }
        assert!((place.rotation.length() - 1.0).abs() < 1e-5);
    }
}
