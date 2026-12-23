//! What goes by the clock: the hands on the wall, the sign by the door, and the night.

use std::f32::consts::{PI, TAU};

use engine::{Start, prelude::*, time::approach};

use crate::{
    PlantShop,
    data::Plant,
    day::Phase,
    farm::Plot,
    hands::Hands,
    pots::{self, Pot},
};

/// Seconds until it is dark after the keeper has gone to sleep, how long it stays so, and until it is
/// light again.
const FALL_ASLEEP: f32 = 1.3;
const DARK: f32 = 1.2;
const WAKE_UP: f32 = 1.4;
/// The clock hurries until the first full hour after the shop has opened. Hours per second.
const HURRY: f32 = 0.3;
/// A long time of growing passes in pieces of this many seconds.
const PIECE: f32 = 1.0;

/// A hand of the clock.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClockHand {
    /// How long it takes to go around once.
    hours: f32,
}

impl Default for ClockHand {
    fn default() -> Self {
        Self { hours: 12.0 }
    }
}

/// The sign next to the door. It has one side for each state.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sign {
    /// How far it has turned to its open side, from 0 to 1.
    #[serde(skip)]
    open: f32,
}

/// Where the keeper gets up.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Wake {}

/// The time as people write it, in steps of ten minutes.
pub fn time_of_day(hour: f32) -> String {
    let steps = (hour * 6.0 + 1e-3).floor() as u32;
    format!("{}:{}0", steps / 6 % 24, steps % 6)
}

impl PlantShop {
    /// How many real seconds an hour takes.
    pub fn hour_seconds(&self) -> f32 {
        let mode = &self.data.rules.mode;
        mode.hour_seconds * mode.day_lengths.get(self.day_length).unwrap_or(&1.0)
    }

    /// Lets the clock go on. It waits in the morning, and stands still at midnight.
    pub fn run_clock(&mut self, dt: f32) {
        let hours = dt / self.hour_seconds();
        let rules = &self.data.rules;
        let books = &mut self.books;
        match books.phase {
            Phase::Open if books.hour < rules.opens => {
                books.hour = (books.hour + HURRY * dt).min(rules.opens);
            }
            // Whoever is still in the shop stays as long as it takes, but it gets no later than midnight.
            Phase::Open | Phase::Evening => books.hour = (books.hour + hours).min(24.0),
            _ => {}
        }
    }

    pub fn open_shop(&mut self, ctx: &mut Context) {
        ctx.play("arrive", None);
        self.changed = true;
        self.books.is_closed = false;
        if self.books.phase == Phase::Morning {
            self.enter(Phase::Open);
        }
    }

    /// Nobody comes in any more, but whoever is there is still served.
    pub fn close_shop(&mut self, ctx: &mut Context) {
        self.close();
        ctx.play("arrive", None);
        self.changed = true;
        self.books.is_closed = true;
    }

    /// Plants that would grow tonight if they had some water.
    pub fn thirsty(&self, world: &World) -> usize {
        let mut pots = world.query::<(&Pot, Option<&Plot>)>();
        let thirsty = pots.iter().filter(|(pot, plot)| {
            let plant = pot.plant.as_deref().and_then(|id| self.data.plant(id));
            let is_dry = |plant: &Plant| match plot {
                Some(_) => pot.water == 0.0,
                None => pot.water < plant.comfort.0,
            };
            plant.is_some_and(|plant| pot.growth < 1.0 && !pot.is_dead() && is_dry(plant))
        });
        thirsty.count()
    }

    /// Lets everything grow for a part of the night. Those who stay up see it, and the rest happens while
    /// the keeper sleeps, so it makes no difference when they go to bed.
    pub fn grow_at_night(&mut self, world: &mut World, seconds: f32) {
        let mut left = seconds.min(self.books.night);
        self.books.night -= left;
        while left > 0.0 {
            let piece = left.min(PIECE);
            pots::rest(world, &self.data, piece);
            left -= piece;
        }
    }

    pub fn go_to_sleep(&mut self, world: &mut World, ctx: &mut Context) {
        self.close();
        self.plan = None;
        // Nobody holds a pot all night.
        match self.hands {
            Hands::Pot(pot) => {
                if let Some(spot) = pots::place_for_new(world) {
                    self.put_down(world, pot, Transform::at(spot));
                }
            }
            _ => self.put_away(world, ctx),
        }
        ctx.play("evening", None);
        self.asleep = Some(0.0);
    }

    /// Goes on with the night. The game is saved as soon as the next day is there, so whoever leaves in the
    /// middle finds either the evening or the morning.
    pub fn sleep(&mut self, world: &mut World, dt: f32) {
        let Some(asleep) = &mut self.asleep else {
            return;
        };
        let was_awake = *asleep < FALL_ASLEEP;
        *asleep += dt;
        let is_over = *asleep >= FALL_ASLEEP + DARK + WAKE_UP;
        if was_awake && *asleep >= FALL_ASLEEP {
            self.next_day(world);
        }
        if is_over {
            self.asleep = None;
            self.say_for(
                "A new day. The sign by the door opens the shop, whenever you are ready.",
                8.0,
            );
        }
    }

    /// From 0, awake, to 1, when nothing can be seen.
    pub fn darkness(&self) -> f32 {
        let Some(asleep) = self.asleep else {
            return 0.0;
        };
        let waking = (asleep - FALL_ASLEEP - DARK) / WAKE_UP;
        (asleep / FALL_ASLEEP).min(1.0 - waking).clamp(0.0, 1.0)
    }

    /// Turns the hands of the clock and the sign.
    pub fn show_clock(&self, world: &mut World) {
        for (hand, place, Start(start)) in world.query_mut::<(&ClockHand, &mut Transform, &Start)>()
        {
            // Seen from the front, a clock turns the other way round than angles do.
            let turn = -TAU * (self.books.hour / hand.hours).fract();
            place.rotation = start.rotation * Quat::from_rotation_z(turn);
        }
        for (sign, place, Start(start)) in world.query_mut::<(&mut Sign, &mut Transform, &Start)>()
        {
            let wanted = f32::from(self.is_open());
            sign.open += (wanted - sign.open) * approach(7.0);
            place.rotation = start.rotation * Quat::from_rotation_y(PI * sign.open);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_written_as_people_do() {
        let times = [7.5, 8.0, 14.17, 19.99, 24.0].map(time_of_day);
        assert_eq!(times, ["7:30", "8:00", "14:10", "19:50", "0:00"]);
    }
}
