//! Days and evenings: the books, the rent, what the evening shop adds, and how it all ends.

use std::collections::{BTreeMap, BTreeSet};

use engine::{Start, prelude::*};

use crate::{
    PlantShop,
    customers::Door,
    data::{Adds, Data, Mode, Rules, Upgrade},
    farm::{Bed, Lift, Slip},
    hands::Hands,
    lessons::Lesson,
    people::Person,
    pots,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    #[default]
    Open,
    /// What the day has brought.
    Summary,
    /// The evening shop.
    Shopping,
    Won,
    Lost,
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
    /// On the roof. Always some, unless the shop was saved before there was a farm.
    pub beds: Vec<Bed>,
    pub lift: Option<Lift>,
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

    /// Seconds until the shop closes. Without a clock it never does.
    pub fn left(&self) -> f32 {
        match self.data.rules.mode.customers {
            Some(_) => f32::INFINITY,
            None => (self.data.rules.day_seconds - self.books.time).max(0.0),
        }
    }

    /// Whether more customers come today.
    pub fn is_open(&self) -> bool {
        let customers = self.data.rules.mode.customers;
        customers.is_none_or(|all| self.books.door.came < all) && self.left() > 0.0
    }

    /// Pays the rent once everybody has left.
    pub fn end_day(&mut self, world: &mut World, ctx: &mut Context) {
        self.close();
        self.plan = None;
        // Nobody holds a pot all night.
        match self.hands {
            Hands::Pot(_) if self.just_fetched(world).is_some() => self.send_back(world, ctx),
            Hands::Pot(pot) => {
                if let Some(spot) = pots::place_for_new(world) {
                    self.put_down(world, pot, Transform::at(spot));
                }
            }
            _ => self.put_away(world, ctx),
        }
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
        self.books.liked = std::mem::take(&mut self.books.liked_tomorrow);
        self.books.day += 1;
        self.books.time = 0.0;
        self.books.ledger = Ledger {
            stars_before: self.books.stars,
            ..Default::default()
        };
        self.books.door = opening(&self.data.rules);
        self.enter(Phase::Open);
        // Something new may stand where the keeper was.
        let keeper = world.query_one_mut::<(&mut Person, &mut Transform, &Start)>(self.keeper);
        if let Ok((person, place, Start(start))) = keeper {
            person.stop();
            *place = *start;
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
