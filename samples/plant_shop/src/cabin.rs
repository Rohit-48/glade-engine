//! The lift that the keeper rides to the roof.

use engine::{Start, prelude::*};

use crate::{PlantShop, day::Phase};

/// Everything above this is on the roof. It is between the highest shelf and the deck.
const UP: f32 = 2.6;
/// How near the middle of the doorway the keeper has to come before the doors open.
const NEAR: f32 = 1.5;
/// Seconds until the doors are open or shut.
const DOORS: f32 = 0.6;
/// The doors are this far in front of the middle of the cabin, and whoever is this far away from them is out
/// of their way.
const FRONT: f32 = 0.585;
const CLEAR: f32 = 0.3;

/// One half of the doors. It goes wherever the lift goes, and stays shut while that moves.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LiftDoor {
    /// How far it moves to open.
    by: Vec3,
}

/// What the lift is doing.
#[derive(Debug, Clone, Copy, Default)]
pub struct Cabin {
    /// The keeper has pressed the button, and the doors close first.
    is_called: bool,
    pub is_moving: bool,
    /// Not in the shop, and the keeper isn't either.
    pub is_away: bool,
    /// From 0, shut, to 1.
    open: f32,
}

impl Cabin {
    /// The lift may be on the roof or on its way in a saved game.
    pub fn of_saved(world: &World) -> Self {
        let mut lifts = world.query::<&Lift>();
        let lift = lifts.iter().next();
        let is_moving = lift.is_some_and(Lift::is_moving);
        Self {
            is_moving,
            is_away: is_moving || lift.is_some_and(Lift::is_away),
            ..Self::default()
        }
    }

    /// Whether it is on its way, or about to be.
    pub fn is_busy(&self) -> bool {
        self.is_called || self.is_moving
    }
}

/// Whether a place is on the roof.
pub fn is_up(place: Vec3) -> bool {
    place.y > UP
}

/// In front of the lift on the roof.
pub fn landing(world: &World) -> Option<Vec3> {
    let mut lifts = world.query::<(&Lift, &Start)>();
    let (lift, Start(start)) = lifts.iter().next()?;
    Some(start.position + lift.by + Vec3::Z * 1.3)
}

impl PlantShop {
    /// Where the lift is, and whether the keeper is inside and out of the way of the doors.
    fn cabin_place(&self, world: &World) -> Option<(Vec3, bool)> {
        let mut lifts = world.query::<(&Lift, &Transform)>();
        let (lift, place) = lifts.iter().next()?;
        let keeper = world.get::<&Transform>(self.keeper).ok()?.position;
        let is_inside =
            lift.holds(place.position, keeper) && keeper.z - place.position.z < FRONT - CLEAR;
        Some((place.position, is_inside))
    }

    pub fn is_in_lift(&self, world: &World) -> bool {
        self.cabin_place(world).is_some_and(|(place, _)| {
            let keeper = world.get::<&Transform>(self.keeper);
            keeper.is_ok_and(|keeper| {
                (keeper.position - place).with_y(0.0).abs().max_element() < NEAR / 2.0
            })
        })
    }

    /// Whether the keeper can see what happens in the shop.
    pub fn is_downstairs(&self, world: &World) -> bool {
        let keeper = world.get::<&Transform>(self.keeper);
        !keeper.is_ok_and(|place| place.position.y > UP / 2.0)
    }

    /// Whether the button does something, or why not.
    pub fn can_ride(&self, world: &World) -> Result<(), &'static str> {
        match self.cabin_place(world) {
            _ if self.cabin.is_busy() => Err("It is on its way"),
            Some((_, true)) => Ok(()),
            _ => Err("Step in first"),
        }
    }

    pub fn ride(&mut self) {
        self.cabin.is_called = true;
    }

    /// Opens and shuts the doors, and starts when they are shut.
    pub fn run_lift(&mut self, world: &mut World, ctx: &mut Context) {
        let Some((place, is_inside)) = self.cabin_place(world) else {
            return;
        };
        let mut doorway = place + Vec3::Z * FRONT;
        let mut cabin = self.cabin;
        // Whoever steps out again doesn't want to go.
        cabin.is_called &= is_inside;
        let mut lifts = world.query::<&mut Lift>();
        let Some(lift) = lifts.iter().next() else {
            return;
        };
        if cabin.is_called && cabin.open == 0.0 {
            lift.go();
            cabin.is_called = false;
            ctx.play("lift", place);
        }
        let was_moving = std::mem::replace(&mut cabin.is_moving, lift.is_moving());
        cabin.is_away = cabin.is_moving || lift.is_away();
        if was_moving && !cabin.is_moving {
            ctx.play("arrive", doorway);
            self.changed = true;
        }
        drop(lifts);

        let keeper = world
            .get::<&Transform>(self.keeper)
            .map(|place| place.position);
        doorway.y = keeper.as_ref().map_or(doorway.y, |keeper| keeper.y);
        let is_near = keeper.is_ok_and(|keeper| keeper.distance(doorway) < NEAR);
        let is_wanted = is_near && !cabin.is_moving && !cabin.is_called;
        let (before, step) = (cabin.open, ctx.dt() / DOORS);
        cabin.open = match is_wanted {
            true => (before + step).min(1.0),
            false => (before - step).max(0.0),
        };
        let has_turned = (before == 0.0 || before == 1.0) && cabin.open != before;
        if has_turned {
            ctx.play("door", doorway);
        }
        self.cabin = cabin;

        let start = world.query_mut::<(&Lift, &Start)>().into_iter().next();
        let start = start.map_or(place, |(_, start)| start.0.position);
        // Doors start and stop gently, like the lift.
        let open = cabin.open * cabin.open * (3.0 - 2.0 * cabin.open);
        for (door, Start(shut), now) in world.query_mut::<(&LiftDoor, &Start, &mut Transform)>() {
            now.position = shut.position + (place - start) + door.by * open;
        }
    }

    /// How many people are waiting in the shop while the keeper is on the roof.
    pub fn waiting_below(&self, world: &World) -> usize {
        match self.books.phase {
            Phase::Open if !self.is_downstairs(world) => self.line.waiting(world).len(),
            _ => 0,
        }
    }
}
