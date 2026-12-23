//! What the keeper can do with things: which action fits, and what happens then.

use engine::{Start, prelude::*};

use crate::{
    PlantShop,
    customers::{ANNOYED, Customer, HAPPY, Match},
    day::Phase,
    lessons::Lesson,
    panels::Open,
    people::Person,
    pots::{Held, Pot, has_room, place_for_new},
};

/// How far away things can be to use them, from the eyes.
pub const REACH: f32 = 2.4;
/// How far somebody can walk away before what they are doing comes to nothing.
const TOO_FAR: f32 = 3.0;

/// Something that can be used.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Usable {
    pub what: What,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub enum What {
    #[default]
    Pot,
    Spot,
    Soil,
    Seeds,
    Can,
    Compost,
    Counter,
    Customer,
    /// Starts the lift.
    Button,
    /// A place for one plant in a bed on the roof.
    Plot,
    /// They lie where a bed can be built.
    Boards,
    /// A plant that is a part of the ship.
    Rooted,
    /// Turns between open and closed.
    Sign,
    /// Orders seeds and things for the shop.
    Register,
    Bunk,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Hands {
    #[default]
    Empty,
    /// The watering can.
    Can(Entity),
    /// A scoop, and the entity that shows it.
    Soil(Entity),
    /// `Plant::id`, and the entity that shows the bag.
    Seed(String, Entity),
    Pot(Entity),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    PickUp,
    PutDown,
    TakeCan,
    TakeSoil,
    ChooseSeed,
    AddSoil,
    Plant,
    Water,
    EmptyPot,
    Offer,
    Talk,
    RideUp,
    RideDown,
    BuildBed,
    Harvest,
    WaterBed,
    OpenShop,
    CloseShop,
    Order,
    Sleep,
}

impl Action {
    pub fn text(self) -> &'static str {
        match self {
            Self::PickUp => "Pick up",
            Self::PutDown => "Put down here",
            Self::TakeCan => "Take the watering can",
            Self::TakeSoil => "Take some soil",
            Self::ChooseSeed => "Choose a seed",
            Self::AddSoil => "Add soil",
            Self::Plant => "Plant the seed",
            Self::Water => "Water",
            Self::EmptyPot => "Empty the pot",
            Self::Offer => "Offer the plant",
            Self::Talk => "Talk to the customer",
            Self::RideUp => "Go up to the roof",
            Self::RideDown => "Go down to the shop",
            Self::BuildBed => "Build a bed",
            Self::Harvest => "Put it into a pot",
            Self::WaterBed => "Water the bed",
            Self::OpenShop => "Open the shop",
            Self::CloseShop => "Close the shop for today",
            Self::Order => "Order something",
            Self::Sleep => "Go to sleep",
        }
    }

    fn sound(self) -> Option<&'static str> {
        match self {
            Self::PickUp | Self::PutDown | Self::TakeCan | Self::BuildBed => Some("pot"),
            Self::RideUp | Self::RideDown => Some("seed"),
            Self::TakeSoil | Self::AddSoil | Self::EmptyPot | Self::Harvest => Some("soil"),
            Self::Plant => Some("seed"),
            Self::Water | Self::WaterBed => Some("water"),
            Self::ChooseSeed | Self::Offer | Self::Talk => None,
            // They make their own sound, if any.
            Self::OpenShop | Self::CloseShop | Self::Order | Self::Sleep => None,
        }
    }

    /// The clip that goes with it and its length in seconds.
    fn clip(self) -> Option<(&'static str, f32)> {
        match self {
            Self::Water | Self::WaterBed => Some(("water", 1.6)),
            Self::AddSoil | Self::Plant | Self::TakeSoil | Self::EmptyPot | Self::Harvest => {
                Some(("work", 0.9))
            }
            Self::BuildBed => Some(("work", 1.8)),
            _ => None,
        }
    }
}

/// Something that takes the keeper a moment.
#[derive(Debug, Clone, Copy)]
pub struct Plan {
    pub action: Action,
    target: Entity,
    /// Seconds.
    left: f32,
    takes: f32,
}

impl Plan {
    /// From 0 to 1.
    pub fn progress(&self) -> f32 {
        1.0 - self.left / self.takes
    }
}

/// Something in a customer's hands.
fn held(entity: Entity) -> ChildOf {
    ChildOf::joint(entity, "carry", Transform::at(Vec3::Y * -0.12))
}

impl PlantShop {
    /// What using something would do now, or why it can't be used.
    pub fn action(&self, world: &World, target: Entity) -> Result<Action, String> {
        let usable = world.get::<&Usable>(target);
        let what = usable.map_err(|_| String::new())?.what;
        let no = |reason: &str| Err(reason.to_owned());
        let nobody = match what {
            What::Customer => "Not at the counter",
            _ => "Nobody is waiting",
        };
        let pot = |pot: Entity| world.get::<&Pot>(pot).map(|pot| Pot::clone(&pot));
        match (what, &self.hands) {
            (What::Pot, hands) => {
                let pot = pot(target).unwrap_or_default();
                match hands {
                    Hands::Empty => Ok(Action::PickUp),
                    Hands::Pot(_) => no("Your hands are full"),
                    Hands::Soil(_) if pot.soil => no("It has soil already"),
                    Hands::Soil(_) => Ok(Action::AddSoil),
                    Hands::Seed(..) if !pot.soil => no("It needs soil first"),
                    Hands::Seed(..) if pot.plant.is_some() => no("Something grows here already"),
                    Hands::Seed(..) => Ok(Action::Plant),
                    Hands::Can(_) if !pot.soil => no("It needs soil first"),
                    Hands::Can(_) if pot.is_dead() => no("It is too late for this one"),
                    Hands::Can(_) => Ok(Action::Water),
                }
            }
            (What::Spot, Hands::Pot(_)) => Ok(Action::PutDown),
            (What::Spot, _) => no(""),
            (What::Compost, Hands::Pot(held)) => match pot(*held) {
                Ok(pot) if pot.soil => Ok(Action::EmptyPot),
                _ => no("The pot is empty"),
            },
            (What::Compost, _) => no("Bring a pot to empty it"),
            (What::Counter | What::Customer, Hands::Pot(held)) => {
                let (Some(customer), Ok(pot)) = (self.guest(world, target), pot(*held)) else {
                    return no(nobody);
                };
                let Some(plant) = pot.plant.as_deref().and_then(|id| self.data.plant(id)) else {
                    return no("There is no plant in it");
                };
                match world
                    .get::<&Customer>(customer)
                    .map(|c| self.data.suits(&c.want, plant))
                {
                    Err(_) | Ok(Match::No) => no("They want something else"),
                    Ok(_) if !pot.is_ready() => no("It is not ready yet"),
                    Ok(_) => Ok(Action::Offer),
                }
            }
            (What::Counter | What::Customer, _) => match self.guest(world, target) {
                Some(_) => Ok(Action::Talk),
                None => no(nobody),
            },
            (What::Plot, hands) => {
                let pot = pot(target).unwrap_or_default();
                match hands {
                    Hands::Empty if pot.is_ready() && !has_room(world) => {
                        no("There is no free place for one more pot")
                    }
                    Hands::Empty if pot.is_ready() => Ok(Action::Harvest),
                    Hands::Empty if pot.plant.is_some() => no(""),
                    Hands::Empty => no("Bring a seed"),
                    Hands::Can(_) => Ok(Action::WaterBed),
                    Hands::Seed(..) if pot.plant.is_some() => no("Something grows here already"),
                    Hands::Seed(..) => Ok(Action::Plant),
                    Hands::Soil(_) => no("It has soil already"),
                    Hands::Pot(_) => no("Your hands are full"),
                }
            }
            (What::Boards, _) => match self.bed_price(world) {
                Some(price) if price <= self.books.money => Ok(Action::BuildBed),
                _ => no("You can't afford that yet"),
            },
            (What::Button, _) => match self.can_ride(world) {
                Ok(()) if self.is_downstairs(world) => Ok(Action::RideUp),
                Ok(()) => Ok(Action::RideDown),
                Err(reason) => no(reason),
            },
            (What::Rooted, _) => no("It has its roots here"),
            (What::Sign, _) => match self.books.phase {
                Phase::Evening => no("The shop opens again tomorrow"),
                Phase::Open if self.left() == 0.0 => no("It is late, and the shop is closed"),
                Phase::Open if self.is_open() => Ok(Action::CloseShop),
                _ => Ok(Action::OpenShop),
            },
            (What::Register, _) if self.books.phase.is_free_time() => Ok(Action::Order),
            (What::Register, _) => no("Orders are for when the shop is closed"),
            (What::Bunk, _) => match self.books.phase {
                Phase::Evening => Ok(Action::Sleep),
                Phase::Morning => no("You have only just got up"),
                _ if self.is_open() => no("The shop is still open"),
                _ => no("Somebody is still in the shop"),
            },
            (_, Hands::Pot(_)) => no("Put the pot down first"),
            (What::Can, _) => Ok(Action::TakeCan),
            (What::Soil, _) => Ok(Action::TakeSoil),
            (What::Seeds, _) => Ok(Action::ChooseSeed),
        }
    }

    /// Who is meant by the counter or a customer. In a strict queue that is always the first one. Otherwise
    /// it is the one that was clicked, and at the counter whoever likes the plant in the keeper's hands best.
    pub fn guest(&self, world: &World, target: Entity) -> Option<Entity> {
        if !self.data.rules.mode.any_order {
            return self.line.first(world);
        }
        let waiting = self.line.waiting(world);
        if world.satisfies::<&Customer>(target) {
            return waiting.into_iter().find(|entity| *entity == target);
        }
        let held = match self.hands {
            Hands::Pot(pot) => world.get::<&Pot>(pot).ok(),
            _ => None,
        };
        let plant = held.and_then(|pot| self.data.plant(pot.plant.as_deref()?));
        let find = |wanted: Match| {
            waiting.iter().copied().find(|entity| {
                let customer = world.get::<&Customer>(*entity);
                plant.is_some_and(|p| customer.is_ok_and(|c| self.data.suits(&c.want, p) == wanted))
            })
        };
        find(Match::Good)
            .or_else(|| find(Match::Poor))
            .or(waiting.first().copied())
    }

    /// The customer that the open list is about, if they are still there.
    pub fn served(&self, world: &World) -> Option<Entity> {
        if !self.data.rules.mode.any_order {
            return self.line.first(world);
        }
        let waiting = self.line.waiting(world);
        self.served.filter(|entity| waiting.contains(entity))
    }

    /// Starts to do something. It has an effect right away or after a moment, see `work`.
    pub fn begin(&mut self, world: &mut World, ctx: &mut Context, action: Action, target: Entity) {
        let place = world.get::<&Transform>(target).map(|place| place.position);
        if let (Some(sound), Ok(place)) = (action.sound(), place) {
            ctx.play(sound, place);
        }
        let Some((clip, takes)) = action.clip() else {
            return self.apply(world, ctx, action, target);
        };
        // Nobody sees the keeper do it, but their shadow does.
        if let Ok(mut person) = world.get::<&mut Person>(self.keeper) {
            person.busy = Some((clip, takes));
        }
        self.plan = Some(Plan {
            action,
            target,
            left: takes,
            takes,
        });
    }

    /// Goes on with what the keeper is doing.
    pub fn work(&mut self, world: &mut World, ctx: &mut Context) {
        let Some(plan) = &mut self.plan else {
            return;
        };
        plan.left -= ctx.dt();
        if plan.left > 0.0 {
            return;
        }
        let Plan { action, target, .. } = *plan;
        self.plan = None;
        let place = |entity| world.get::<&Transform>(entity).map(|place| place.position);
        let is_near = match (place(self.keeper), place(target)) {
            (Ok(keeper), Ok(target)) => (keeper - target).with_y(0.0).length() < TOO_FAR,
            _ => false,
        };
        // It may not fit any more, for example because the customer has left.
        match self.action(world, target) {
            Ok(now) if now == action && is_near => self.apply(world, ctx, action, target),
            Ok(_) => {}
            Err(reason) => self.say(reason),
        }
    }

    fn apply(&mut self, world: &mut World, ctx: &mut Context, action: Action, target: Entity) {
        match action {
            Action::PickUp => self.take(world, target, What::Pot),
            Action::PutDown => {
                let spot = world.get::<&Transform>(target).map(|spot| spot.position);
                if let (Hands::Pot(pot), Ok(spot)) = (self.hands.clone(), spot) {
                    self.put_down(world, pot, Transform::at(spot));
                }
            }
            Action::TakeCan => {
                self.put_away(world, ctx);
                self.take(world, target, What::Can);
            }
            Action::TakeSoil => {
                self.put_away(world, ctx);
                let scoop = ctx.spawn(world, "soil_scoop", (self.view.held(What::Soil),));
                self.hold(world, Hands::Soil(scoop));
            }
            Action::ChooseSeed => self.open(Open::Seeds),
            Action::OpenShop => self.open_shop(ctx),
            Action::CloseShop => self.open(Open::Sign),
            Action::Order => self.open(Open::Shop),
            Action::Sleep => self.open(Open::Sleep),
            Action::RideUp | Action::RideDown => self.ride(),
            Action::BuildBed => self.build_bed(world, ctx, target),
            Action::Harvest => self.harvest(world, ctx, target),
            Action::WaterBed => self.water_bed(world, target),
            Action::AddSoil | Action::Plant | Action::Water | Action::EmptyPot => {
                self.change_pot(world, ctx, action, target);
            }
            Action::Offer | Action::Talk => {
                self.served = self.guest(world, target);
                self.open(match action {
                    Action::Offer => Open::Price,
                    _ => Open::Talk,
                });
            }
        }
    }

    fn change_pot(&mut self, world: &World, ctx: &mut Context, action: Action, target: Entity) {
        let pot = match self.hands {
            Hands::Pot(held) if action == Action::EmptyPot => held,
            _ => target,
        };
        if action == Action::EmptyPot && world.get::<&Pot>(pot).is_ok_and(|pot| pot.is_farmed) {
            // The shop has enough pots of its own.
            ctx.despawn(pot);
            return self.hold(world, Hands::Empty);
        }
        let Ok(mut pot) = world.get::<&mut Pot>(pot) else {
            return;
        };
        match (action, self.hands.clone()) {
            (Action::AddSoil, Hands::Soil(scoop)) => {
                pot.soil = true;
                self.books.learnt.insert(Lesson::Fill);
                ctx.despawn(scoop);
                self.hold(world, Hands::Empty);
            }
            (Action::Plant, Hands::Seed(seed, bag)) => {
                (pot.plant, pot.growth, pot.wilt) = (Some(seed), 0.0, 0.0);
                self.books.learnt.insert(Lesson::Sow);
                ctx.despawn(bag);
                self.hold(world, Hands::Empty);
            }
            (Action::Water, _) => {
                pot.water = match self.data.rules.mode.can_drown {
                    true => (pot.water + self.data.rules.watering).min(1.0),
                    // What is too much for the plant runs off.
                    false => 1.0,
                };
                self.books.learnt.insert(Lesson::Water);
            }
            (Action::EmptyPot, _) => *pot = Pot::default(),
            _ => {}
        }
    }

    /// Takes a seed, or buys one if there are none left.
    pub fn choose_seed(&mut self, world: &mut World, ctx: &mut Context, id: &str) {
        let Some(plant) = self.data.plant(id).cloned() else {
            return;
        };
        self.put_away(world, ctx);
        let is_gift = self.gift(world) == Some(id);
        match self.books.seeds.get_mut(id).filter(|left| **left > 0) {
            Some(left) => *left -= 1,
            None if is_gift => {}
            None => {
                let price = self.data.express_price(&plant);
                if price > self.books.money {
                    return self.say("You can't afford that".into());
                }
                self.books.money -= price;
                self.books.ledger.express += price;
            }
        }
        let bag = ctx.spawn(world, "seed_bag", (self.view.held(What::Seeds),));
        self.hold(world, Hands::Seed(plant.id, bag));
    }

    /// The free seed for somebody who has no seeds, no plants and no money for one.
    pub fn gift(&self, world: &World) -> Option<&str> {
        let gift = self.data.rules.mode.gift.as_deref()?;
        let known = self.data.plants_on(self.books.day);
        let cheapest = known.map(|plant| self.data.express_price(plant)).min()?;
        let has_seed = self.books.seeds.values().any(|left| *left > 0)
            || matches!(self.hands, Hands::Seed(..));
        let mut pots = world.query::<&Pot>();
        let has_plant = pots.iter().any(|pot| pot.plant.is_some());
        (!has_seed && !has_plant && self.books.money < cheapest).then_some(gift)
    }

    /// Who gets the plant in the keeper's hands, how well it fits, and its usual price for them.
    pub fn deal(&self, world: &World) -> Option<(Entity, Match, i32)> {
        let Hands::Pot(pot) = self.hands else {
            return None;
        };
        let customer = self.served(world)?;
        let pot = world.get::<&Pot>(pot).ok()?;
        let plant = self.data.plant(pot.plant.as_deref()?)?;
        let who = world.get::<&Customer>(customer).ok()?;
        let fits = self.data.suits(&who.want, plant);
        let mut price = match pot.is_farmed {
            true => self.data.farm_price(plant),
            false => plant.price as f32,
        };
        if who.slip.is_some() && fits == Match::Good {
            price *= 1.0 + self.data.farm.promise_pays;
        }
        (fits != Match::No).then_some((customer, fits, price.round() as i32))
    }

    /// Asks for a price. They pay it, or find it too high and wait less patiently.
    pub fn sell(&mut self, world: &mut World, ctx: &mut Context, share: f32) {
        let (Hands::Pot(pot), Some((entity, fits, usual))) = (&self.hands, self.deal(world)) else {
            return;
        };
        let (pot, rules) = (*pot, &self.data.rules);
        let is_good = fits == Match::Good;
        let Ok(customer) = world.query_one_mut::<&mut Customer>(entity) else {
            return;
        };
        let limit = customer.pays * if is_good { 1.0 } else { rules.poor_match_pays };
        let limit = limit.max(rules.lowest_price());
        if share > limit {
            customer.refused = Some(share);
            customer.patience -= customer.longest * rules.refusal;
            customer.say("That is too much!");
            ctx.play("refuse", None);
            if let Ok(person) = world.query_one_mut::<&mut Person>(entity) {
                person.gesture = Some(ANNOYED);
            }
            return;
        }
        let price = (usual as f32 * share).round() as i32;
        let is_happy = is_good && share <= 1.0;
        let tip = match is_happy {
            true => (price as f32 * rules.tip).ceil() as i32,
            false => 0,
        };
        customer.say(match (is_happy, is_good, share) {
            (true, ..) => "Just what I wanted!",
            (_, false, _) => "Well, it will do",
            (_, _, share) if share <= rules.reputation.neutral_price => "Thank you",
            _ => "Hm. That was expensive",
        });
        let is_farmed = world.get::<&Pot>(pot).is_ok_and(|pot| pot.is_farmed);
        let mut stars = self.data.rules.stars_for(share, is_good);
        if is_farmed && stars > 0.0 {
            stars *= self.data.rules.mode.farm_stars;
        }
        self.add_stars(stars);
        self.books.money += price + tip;
        self.books.ledger.sold += 1;
        self.books.ledger.income += price;
        self.books.ledger.tips += tip;
        self.say(match tip {
            0 => format!("+{price}"),
            _ => format!("+{price}, and {tip} as a tip"),
        });
        self.close();
        let _ = world.insert_one(pot, held(entity));
        self.hold(world, Hands::Empty);
        self.line.leave(world, &self.paths, entity, true);
        if is_happy && let Ok(person) = world.query_one_mut::<&mut Person>(entity) {
            person.busy = Some(HAPPY);
        }
        ctx.play("coins", None);
        self.learn(Lesson::Sell);
        // They bring back an old pot, so the shop doesn't run out of them. Those that hold a
        // plant from the roof don't come back.
        if !is_farmed && let Some(spot) = place_for_new(world) {
            ctx.spawn(world, "grow_pot", (Transform::at(spot),));
        }
    }

    /// There is nothing for this customer, and they would rather know than wait.
    pub fn decline(&mut self, world: &mut World) {
        self.close();
        let Some(served) = self.served(world) else {
            return;
        };
        let mut had_promise = false;
        if let Ok(customer) = world.query_one_mut::<&mut Customer>(served) {
            customer.say("Another time, then");
            had_promise = customer.slip.is_some();
        }
        let reputation = &self.data.rules.reputation;
        self.add_stars(match had_promise {
            true => reputation.broken_promise,
            false => reputation.declined,
        });
        self.line.leave(world, &self.paths, served, false);
    }

    fn take(&mut self, world: &mut World, thing: Entity, what: What) {
        let from = world.get::<&Transform>(thing).map(|place| place.position);
        if let Ok(from) = from
            && what == What::Pot
        {
            let _ = world.insert_one(thing, Held { from });
        }
        let _ = world.insert_one(thing, self.view.held(what));
        self.hold(
            world,
            match what {
                What::Can => Hands::Can(thing),
                _ => Hands::Pot(thing),
            },
        );
    }

    pub fn put_down(&mut self, world: &mut World, thing: Entity, place: Transform) {
        let _ = world.remove_one::<ChildOf>(thing);
        let _ = world.remove_one::<Held>(thing);
        let _ = world.insert_one(thing, place);
        self.hold(world, Hands::Empty);
    }

    /// Empties the hands, unless there is a pot in them. A seed goes into the cabinet.
    pub fn put_away(&mut self, world: &mut World, ctx: &mut Context) {
        match self.hands.clone() {
            Hands::Empty => {}
            Hands::Pot(_) => self.say("Put the pot on a free place".into()),
            Hands::Can(can) => {
                let start = world.get::<&Start>(can).map(|start| start.0);
                self.put_down(world, can, start.unwrap_or_default());
            }
            Hands::Soil(scoop) => {
                ctx.despawn(scoop);
                self.hold(world, Hands::Empty);
            }
            Hands::Seed(id, bag) => {
                ctx.despawn(bag);
                *self.books.seeds.entry(id).or_default() += 1;
                self.hold(world, Hands::Empty);
            }
        }
    }

    pub fn hold(&mut self, world: &World, hands: Hands) {
        self.hands = hands;
        if let Ok(mut person) = world.get::<&mut Person>(self.keeper) {
            person.carries = self.hands != Hands::Empty;
        }
    }
}
