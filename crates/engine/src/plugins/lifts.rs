//! Lifts, which go up and down with whoever stands in them.

use anyhow::Result;
use glam::Vec3;
use hecs::{Entity, World};
use serde::{Deserialize, Serialize};

use crate::{
    family::ChildOf,
    game::{Context, Plugin, Setup},
    time::STEP,
    transform::{Start, Transform},
};

/// Moves every `Lift`, and every `Passenger` inside. Put it before `FirstPerson` in the list of plugins, so
/// that the eyes come along in the same step.
pub struct Lifts;

/// Something that moves between two places and takes what is inside along. A saved game goes on
/// in the middle of a ride. A prefab with `stays_solid: true` has a floor to stand on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Lift {
    /// How far the other place is from where the layout put it.
    pub by: Vec3,
    /// How long a ride takes.
    pub seconds: f32,
    /// Two opposite corners of the room inside, seen from the lift.
    pub room: (Vec3, Vec3),
    /// Where it is or goes to: the other place, or where the layout put it.
    is_away: bool,
    /// How much of the time for a ride away has passed, from 0 to 1.
    at: f32,
}

/// Comes along with a `Lift` while it is inside.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Passenger {}

impl Default for Lift {
    fn default() -> Self {
        Self {
            by: Vec3::Y * 3.0,
            seconds: 3.0,
            room: (Vec3::new(-1.0, -0.1, -1.0), Vec3::new(1.0, 2.0, 1.0)),
            is_away: false,
            at: 0.0,
        }
    }
}

impl Lift {
    /// Starts a ride to the other place, or back.
    pub fn go(&mut self) {
        self.is_away = !self.is_away;
    }

    pub fn is_moving(&self) -> bool {
        self.at != self.goal()
    }

    /// Whether it is at the other place, or on its way there.
    pub fn is_away(&self) -> bool {
        self.is_away
    }

    /// Whether something is inside. `lift` is where the lift is.
    pub fn holds(&self, lift: Vec3, thing: Vec3) -> bool {
        let there = thing - lift;
        let (a, b) = self.room;
        there.cmpge(a.min(b)).all() && there.cmple(a.max(b)).all()
    }

    fn goal(&self) -> f32 {
        f32::from(self.is_away)
    }

    /// The share of the way after a share of the time. This curve is flat at both ends, so the lift starts
    /// and stops gently: its slope, which is the speed, is 6t(1 - t). That is 0 at the start and at the end,
    /// and half as fast again as the average in the middle.
    fn way(&self) -> f32 {
        self.at * self.at * (3.0 - 2.0 * self.at)
    }

    fn step(&mut self) {
        let step = STEP / self.seconds.max(STEP);
        let left = self.goal() - self.at;
        self.at = match left.abs() <= step {
            true => self.goal(),
            false => self.at + step.copysign(left),
        };
    }
}

impl Plugin for Lifts {
    fn name(&self) -> &'static str {
        "Lifts"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        setup.component::<Lift>("lift");
        setup.saves::<Lift>();
        setup.component::<Passenger>("passenger");
        Ok(())
    }

    fn step(&mut self, world: &mut World, ctx: &mut Context) {
        if ctx.paused {
            return;
        }
        let has_moved = ride(world);
        if has_moved && let Some(solids) = &mut ctx.physics {
            solids.follow(world);
        }
    }
}

fn ride(world: &mut World) -> bool {
    let mut rides = Vec::new();
    let lifts = world.query_mut::<(Entity, &mut Lift, &mut Transform, &Start)>();
    for (entity, lift, place, Start(start)) in lifts {
        lift.step();
        let (before, now) = (place.position, start.position + lift.by * lift.way());
        if now != before {
            place.position = now;
            rides.push((entity, lift.clone(), before, now - before));
        }
    }
    for (entity, lift, before, movement) in &rides {
        let passengers = world.query_mut::<(Entity, &mut Transform)>();
        // What belongs to a passenger follows by itself.
        for (passenger, place) in passengers.with::<&Passenger>().without::<&ChildOf>() {
            if passenger != *entity && lift.holds(*before, place.position) {
                place.position += *movement;
            }
        }
    }
    !rides.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lift_takes_along_what_is_inside() {
        let mut world = World::new();
        let place = |x, y| Transform::at(Vec3::new(x, y, 0.0));
        let at = |world: &World, entity| world.get::<&Transform>(entity).unwrap().position;
        let start = place(5.0, 1.0);
        let lift = world.spawn((Lift::default(), start, Start(start)));
        let inside = world.spawn((Passenger {}, place(5.5, 1.5)));
        let outside = world.spawn((Passenger {}, place(7.0, 1.0)));
        let scenery = world.spawn((place(5.0, 1.0),));
        assert!(!ride(&mut world));

        world.get::<&mut Lift>(lift).unwrap().go();
        let mut fastest = 0.0_f32;
        let mut steps = 0;
        while world.get::<&Lift>(lift).unwrap().is_moving() {
            let before = at(&world, inside).y;
            assert!(ride(&mut world) || steps == 0);
            fastest = fastest.max(at(&world, inside).y - before);
            steps += 1;
            assert!(steps < 1000);
        }
        assert_eq!(steps, (3.0 / STEP).round() as u32);
        assert!((fastest / STEP - 1.5).abs() < 0.01, "{}", fastest / STEP);
        let wanted = Vec3::new(5.5, 4.5, 0.0);
        assert!(at(&world, inside).distance(wanted) < 1e-4);
        assert_eq!(at(&world, lift), Vec3::new(5.0, 4.0, 0.0));
        assert_eq!(at(&world, outside), Vec3::new(7.0, 1.0, 0.0));
        assert_eq!(at(&world, scenery), Vec3::new(5.0, 1.0, 0.0));

        // It can turn around in the middle.
        world.get::<&mut Lift>(lift).unwrap().go();
        for _ in 0..60 {
            ride(&mut world);
        }
        world.get::<&mut Lift>(lift).unwrap().go();
        for _ in 0..61 {
            ride(&mut world);
        }
        assert!(!world.get::<&Lift>(lift).unwrap().is_moving());
        assert!(at(&world, inside).distance(wanted) < 1e-4);
    }
}
