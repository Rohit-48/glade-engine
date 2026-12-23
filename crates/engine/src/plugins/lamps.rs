//! Small lights, such as lamps and glowing strips. They have no shadows, so keep them close to what
//! they light.

use anyhow::Result;
use glam::Vec3;
use hecs::World;
use serde::Deserialize;

use crate::{
    color::Color,
    game::{Plugin, Setup},
    plugins::LitAt,
    transform::{Before, Transform, between},
};

/// Lets objects with a `Lamp` light up what is around them.
pub struct Lamps;

impl Plugin for Lamps {
    fn name(&self) -> &'static str {
        "Lamps"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        setup.component::<Lamp>("lamp");
        Ok(())
    }
}

/// A light that shines in all directions. A scene shows the 16 that are nearest to the camera.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Lamp {
    pub color: Color,
    /// 1 is as bright as the brightest end of the light ramp, right next to the lamp.
    pub strength: f32,
    /// Nothing further away than this gets any light.
    pub range: f32,
    /// Where the light is, seen from the object. Moving it off a wall lights more of that wall.
    pub offset: Vec3,
}

impl Default for Lamp {
    fn default() -> Self {
        Self {
            color: Color([1.0; 3]),
            strength: 1.0,
            range: 2.0,
            offset: Vec3::ZERO,
        }
    }
}

/// Places and values of the lamps that are nearest to `eye`.
pub(crate) fn nearest(world: &World, alpha: f32, eye: Vec3, most: usize) -> Vec<(Vec3, Lamp)> {
    type Placed<'a> = (
        &'a Lamp,
        Option<&'a LitAt>,
        &'a Transform,
        Option<&'a Before<Transform>>,
    );
    let mut lamps: Vec<_> = world
        .query::<Placed>()
        .iter()
        .map(|(lamp, lit, now, before)| {
            let strength = lamp.strength * lit.map_or(1.0, LitAt::lamp);
            (Lamp { strength, ..*lamp }, now, before)
        })
        .filter(|(lamp, ..)| lamp.strength > 0.0 && lamp.range > 0.0)
        .map(|(lamp, now, before)| {
            let place = between(before, now, alpha).matrix();
            (place.transform_point3(lamp.offset), lamp)
        })
        .collect();
    if lamps.len() > most {
        lamps.sort_by(|a, b| {
            let distance = |lamp: &(Vec3, Lamp)| lamp.0.distance_squared(eye);
            distance(a).total_cmp(&distance(b))
        });
        lamps.truncate(most);
    }
    lamps
}

#[cfg(test)]
mod tests {
    use glam::Mat4;

    use super::*;

    #[test]
    fn the_nearest_lamps_win_and_dark_ones_do_not_count() {
        let mut world = World::new();
        for (x, strength) in [(5.0, 1.0), (1.0, 1.0), (0.5, 0.0), (3.0, 1.0)] {
            let lamp = Lamp {
                strength,
                offset: Vec3::Y,
                ..Default::default()
            };
            world.spawn((
                lamp,
                Transform::from_matrix(Mat4::from_translation(Vec3::X * x)),
            ));
        }
        let places = |most| {
            let lamps = nearest(&world, 1.0, Vec3::ZERO, most);
            lamps.iter().map(|lamp| lamp.0).collect::<Vec<_>>()
        };
        assert_eq!(
            places(2),
            [Vec3::new(1.0, 1.0, 0.0), Vec3::new(3.0, 1.0, 0.0)]
        );
        assert_eq!(places(16).len(), 3);
    }
}
