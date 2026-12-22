//! Days and evenings: what a day has brought, the rent, what the evening shop adds, and how it all ends.

use engine::{Start, prelude::*};

use crate::{
    PlantShop,
    data::{Adds, Upgrade},
    people::Person,
    pots,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Open,
    /// What the day has brought.
    Summary,
    /// The evening shop.
    Shopping,
    Won,
    Lost,
}

/// The books of one day.
#[derive(Debug, Clone, Default)]
pub struct Ledger {
    pub sold: u32,
    pub income: i32,
    pub tips: i32,
    /// For seeds that were bought in the middle of the day.
    pub express: i32,
    pub rent: i32,
    /// Customers who had to wait too long.
    pub lost: u32,
    pub stars_before: f32,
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
        let goal = self.data.rules.goal;
        self.stars = (self.stars + stars).clamp(0.0, goal);
        self.reached_goal |= self.stars >= goal;
    }

    /// Seconds until the shop closes.
    pub fn left(&self) -> f32 {
        (self.data.rules.day_seconds - self.time).max(0.0)
    }

    /// Pays the rent once everybody has left.
    pub fn end_day(&mut self) {
        self.close();
        self.plan = None;
        self.ledger.rent = self.data.rules.rent_on(self.day);
        self.money -= self.ledger.rent;
        let phase = match (self.money, self.reached_goal && !self.has_won) {
            (..0, _) => Phase::Lost,
            (_, true) => Phase::Won,
            _ => Phase::Summary,
        };
        self.has_won |= phase == Phase::Won;
        self.enter(phase);
    }

    pub fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.selected = 0;
        self.notice = None;
    }

    pub fn next_day(&mut self, world: &mut World) {
        self.day += 1;
        self.time = 0.0;
        self.ledger = Ledger {
            stars_before: self.stars,
            ..Default::default()
        };
        self.line.next = self.data.rules.first_customer;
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
            Adds::Things => !self.owned.contains(&upgrade.id),
            Adds::Pot => {
                let (pots, spots) = pots::room(world);
                pots < spots
            }
        }
    }

    pub fn buy_seed(&mut self, id: &str) {
        let Some(price) = self.data.plant(id).map(|plant| plant.seed_price) else {
            return;
        };
        if price <= self.money {
            self.money -= price;
            *self.seeds.entry(id.to_owned()).or_default() += 1;
        }
    }

    pub fn buy_upgrade(&mut self, world: &World, ctx: &mut Context, id: &str) {
        let Some(upgrade) = self.data.upgrades.iter().find(|u| u.id == id).cloned() else {
            return;
        };
        if upgrade.price > self.money || !self.is_for_sale(world, &upgrade) {
            return;
        }
        self.money -= upgrade.price;
        match upgrade.adds {
            Adds::Pot => add_pot(world, ctx),
            Adds::Things => self.build(world, ctx, id),
        }
    }

    pub fn build(&mut self, world: &World, ctx: &mut Context, id: &str) {
        self.owned.insert(id.to_owned());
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
        let data = Data::load().unwrap();
        for upgrade in data.upgrades.iter().filter(|u| u.adds == Adds::Things) {
            assert!(waiting.contains(&upgrade.id), "{}", upgrade.id);
        }
        for id in waiting {
            assert!(data.upgrades.iter().any(|u| u.id == id), "{id}");
        }
    }
}
