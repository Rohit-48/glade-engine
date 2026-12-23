//! Days and evenings: the books, the rent, what the evening shop adds, and how it all ends.

use std::collections::{BTreeMap, BTreeSet};

use engine::{Start, prelude::*};

use crate::{
    PlantShop,
    clock::Wake,
    customers::Door,
    data::{Adds, Data, Mode, Rules, Upgrade},
    farm::{Bed, Cargo, Slip},
    lessons::Lesson,
    pots,
    weather::Sky,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// The clock waits until the keeper opens the shop.
    Morning,
    /// Until the last customer has left. A saved game that says nothing else is here.
    #[default]
    Open,
    /// What the day has brought.
    Summary,
    /// Free time, until the keeper goes to sleep. It once was only a list of things to buy.
    #[serde(alias = "Shopping")]
    Evening,
    Won,
    Lost,
}

impl Phase {
    /// Something to read, and meanwhile the shop stands still.
    pub fn is_page(self) -> bool {
        matches!(self, Self::Summary | Self::Won | Self::Lost)
    }

    /// The shop is closed, and the keeper can do what they like.
    pub fn is_free_time(self) -> bool {
        matches!(self, Self::Morning | Self::Evening)
    }
}

/// The books of one day.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ledger {
    pub sold: u32,
    pub income: i32,
    pub tips: i32,
    /// For seeds that were bought in the middle of the day.
    pub express: i32,
    pub rent: i32,
    /// Customers who had to wait too long.
    pub lost: u32,
    /// Promises that ran out.
    pub broken: u32,
    pub stars_before: f32,
}

/// How the shop is doing. The keeper carries a copy, and that is what a saved game remembers, next to the
/// pots.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Books {
    pub mode: Mode,
    /// 0 until a new game has begun.
    pub day: u32,
    /// Seconds since the shop has opened.
    pub time: f32,
    /// The time of the day, from 0 to 24. 0 in a shop that was saved before there was a clock.
    pub hour: f32,
    /// The keeper has turned the sign before the evening.
    pub is_closed: bool,
    pub sky: Sky,
    /// How many seconds the plants still grow before the next morning.
    pub night: f32,
    pub door: Door,
    pub phase: Phase,
    pub ledger: Ledger,
    pub money: i32,
    /// Reputation.
    pub stars: f32,
    /// They had all the stars once.
    pub reached_goal: bool,
    pub has_won: bool,
    /// Seeds in the cabinet, by `Plant::id`.
    pub seeds: BTreeMap<String, u32>,
    /// What the beds on the roof start with. `lay_out` turns them into real ones, also those of a shop that was
    /// saved when they were only a list. The same goes for a plant in the small lift that there was.
    pub beds: Vec<Bed>,
    pub lift: Option<Cargo>,
    /// Open promises.
    pub slips: Vec<Slip>,
    /// What people ask for more often, by `Plant::id`.
    pub liked: Vec<String>,
    pub liked_tomorrow: Vec<String>,
    /// Upgrades that were bought, by their id.
    pub owned: BTreeSet<String>,
    /// What the tutorial doesn't have to explain any more.
    pub learnt: BTreeSet<Lesson>,
}

impl Books {
    pub fn new(mode: Mode, data: &Data) -> Self {
        let rules = &data.rules;
        Self {
            mode,
            day: 1,
            hour: rules.wakes,
            phase: Phase::Morning,
            door: opening(rules),
            ledger: Ledger {
                stars_before: rules.start_reputation,
                ..Default::default()
            },
            money: rules.start_money,
            stars: rules.start_reputation,
            seeds: rules.start_seeds.clone(),
            beds: data.farm.beds.clone(),
            ..Default::default()
        }
    }

    /// A shop from before there was a clock.
    pub fn add_clock(&mut self, rules: &Rules) {
        if self.hour > 0.0 {
            return;
        }
        self.hour = match self.phase {
            Phase::Open => rules.opens + self.time / rules.mode.hour_seconds,
            _ => rules.closes,
        };
        self.hour = self.hour.min(rules.closes);
        if self.phase != Phase::Open {
            self.night = rules.mode.night_growth;
        }
    }
}

/// In the morning.
fn opening(rules: &Rules) -> Door {
    Door {
        next: rules.first_customer,
        came: 0,
        back: 0.0,
    }
}

/// Waits in the layout until something is bought.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ForSale {
    /// `Upgrade::id`.
    upgrade: String,
    /// The prefab that appears then.
    adds: String,
}

impl PlantShop {
    pub fn add_stars(&mut self, stars: f32) {
        if stars < 0.0 && !self.data.rules.mode.stars_fall {
            return;
        }
        let goal = self.data.rules.goal;
        self.books.stars = (self.books.stars + stars).clamp(0.0, goal);
        self.books.reached_goal |= self.books.stars >= goal;
    }

    /// Hours until the shop closes.
    pub fn left(&self) -> f32 {
        (self.data.rules.closes - self.books.hour).max(0.0)
    }

    /// Whether more customers come today.
    pub fn is_open(&self) -> bool {
        self.books.phase == Phase::Open && !self.books.is_closed && self.left() > 0.0
    }

    /// Pays the rent once everybody has left.
    pub fn end_day(&mut self, ctx: &mut Context) {
        self.close();
        self.plan = None;
        self.books.night = self.data.rules.mode.night_growth;
        self.books.ledger.broken = self.end_promises();
        let broken = self.books.ledger.broken as f32;
        self.add_stars(self.data.rules.reputation.broken_promise * broken);
        self.choose_liked(ctx);
        self.books.ledger.rent = self.data.rules.rent_on(self.books.day);
        self.books.money -= self.books.ledger.rent;
        let phase = match (
            self.books.money,
            self.books.reached_goal && !self.books.has_won,
        ) {
            (..0, _) => Phase::Lost,
            (_, true) => Phase::Won,
            _ => Phase::Summary,
        };
        self.books.has_won |= phase == Phase::Won;
        ctx.play(
            if phase == Phase::Won {
                "win"
            } else {
                "evening"
            },
            None,
        );
        self.enter(phase);
    }

    pub fn enter(&mut self, phase: Phase) {
        self.changed = true;
        self.books.phase = phase;
        self.selected = 0;
        self.notice = None;
    }

    pub fn next_day(&mut self, world: &mut World) {
        self.close();
        self.grow_at_night(world, f32::INFINITY);
        self.learn(Lesson::Sleep);
        self.books.liked = std::mem::take(&mut self.books.liked_tomorrow);
        self.books.day += 1;
        self.books.time = 0.0;
        self.books.hour = self.data.rules.wakes;
        self.books.is_closed = false;
        self.books.sky.new_day(&self.data.weather, self.books.hour);
        self.books.ledger = Ledger {
            stars_before: self.books.stars,
            ..Default::default()
        };
        self.books.door = opening(&self.data.rules);
        self.enter(Phase::Morning);
        // Next to the bunk.
        let bunk = world.query_mut::<(&Wake, &Start)>().into_iter().next();
        let bunk = bunk.map(|(_, start)| start.0);
        let keeper = world.query_one_mut::<(&mut Eyes, &mut Transform)>(self.keeper);
        if let (Ok((eyes, place)), Some(bunk)) = (keeper, bunk) {
            *place = bunk;
            eyes.arrive();
        }
    }

    /// Whether something can still be bought, whatever it costs.
    pub fn is_for_sale(&self, world: &World, upgrade: &Upgrade) -> bool {
        match upgrade.adds {
            Adds::Things => !self.books.owned.contains(&upgrade.id),
            Adds::Pot => {
                let (pots, spots) = pots::room(world);
                pots < spots
            }
        }
    }

    pub fn pay(&mut self, ctx: &mut Context, price: i32) {
        self.books.money -= price;
        self.changed = true;
        ctx.play("coins", None);
    }

    pub fn buy_seed(&mut self, ctx: &mut Context, id: &str) {
        let Some(price) = self.data.plant(id).map(|plant| plant.seed_price) else {
            return;
        };
        if price <= self.books.money {
            self.pay(ctx, price);
            *self.books.seeds.entry(id.to_owned()).or_default() += 1;
        }
    }

    pub fn buy_upgrade(&mut self, world: &World, ctx: &mut Context, id: &str) {
        let Some(upgrade) = self.data.upgrades.iter().find(|u| u.id == id).cloned() else {
            return;
        };
        if upgrade.price > self.books.money || !self.is_for_sale(world, &upgrade) {
            return;
        }
        self.pay(ctx, upgrade.price);
        match upgrade.adds {
            Adds::Pot => add_pot(world, ctx),
            Adds::Things => self.build(world, ctx, id),
        }
    }

    pub fn build(&mut self, world: &World, ctx: &mut Context, id: &str) {
        self.books.owned.insert(id.to_owned());
        for (thing, start) in world.query::<(&ForSale, &Start)>().iter() {
            if thing.upgrade == id {
                ctx.spawn(world, &thing.adds, (start.0,));
            }
        }
        // It may stand in the way.
        self.rebuilt = true;
    }
}

pub fn add_pot(world: &World, ctx: &mut Context) {
    if let Some(spot) = pots::place_for_new(world) {
        ctx.spawn(world, "grow_pot", (Transform::at(spot),));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Shop, app, data::Data};

    #[test]
    fn every_upgrade_adds_something() {
        let game = app().headless(Shop::default(), &[]).unwrap();
        let mut waiting = Vec::new();
        for thing in game.world.query::<&ForSale>().iter() {
            waiting.push(thing.upgrade.clone());
        }
        let data = Data::load(Mode::Classic).unwrap();
        for upgrade in data.upgrades.iter().filter(|u| u.adds == Adds::Things) {
            assert!(waiting.contains(&upgrade.id), "{}", upgrade.id);
        }
        for id in waiting {
            assert!(data.upgrades.iter().any(|u| u.id == id), "{id}");
        }
    }
}
