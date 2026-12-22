//! What the keeper can do with things: which action fits, and what happens then.

use std::f32::consts::FRAC_PI_2;

use engine::{Start, prelude::*};

use crate::{
    PlantShop,
    customers::{ANNOYED, Customer, HAPPY, Match},
    lessons::Lesson,
    panels::Open,
    people::Person,
    pots::{Pot, place_for_new},
};

/// Something that can be clicked.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Usable {
    pub what: What,
    /// Where the keeper stands to use it, seen from the object. Otherwise as near as possible.
    pub stand: Option<Vec3>,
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
        }
    }

    fn sound(self) -> Option<&'static str> {
        match self {
            Self::PickUp | Self::PutDown | Self::TakeCan => Some("pot"),
            Self::TakeSoil | Self::AddSoil | Self::EmptyPot => Some("soil"),
            Self::Plant => Some("seed"),
            Self::Water => Some("water"),
            Self::ChooseSeed | Self::Offer | Self::Talk => None,
        }
    }

    /// The clip that goes with it and its length in seconds.
    fn clip(self) -> Option<(&'static str, f32)> {
        match self {
            Self::Water => Some(("water", 1.6)),
            Self::AddSoil | Self::Plant | Self::TakeSoil | Self::EmptyPot => Some(("work", 0.9)),
            _ => None,
        }
    }
}

/// Something that the keeper is on the way to.
#[derive(Debug, Clone, Copy)]
pub struct Plan {
    pub target: Entity,
    /// What they are doing now that they are there.
    doing: Option<Action>,
}

/// Where things are in the hands, seen from the bone `carry`.
fn held(entity: Entity, what: What) -> ChildOf {
    let mut place = Transform::at(Vec3::new(0.0, -0.12, 0.0));
    if what == What::Can {
        // Its spout points to the side.
        place.rotate_y(FRAC_PI_2);
    }
    ChildOf::joint(entity, "carry", place)
}

impl PlantShop {
    /// What using something would do now, or why it can't be used.
    pub fn action(&self, world: &World, target: Entity) -> Result<Action, String> {
        let usable = world.get::<&Usable>(target);
        let what = usable.map_err(|_| String::new())?.what;
        let no = |reason: &str| Err(reason.to_owned());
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
                let (Some(customer), Ok(pot)) = (self.line.first(world), pot(*held)) else {
                    return no("Nobody is waiting");
                };
                let Some(plant) = pot.plant.as_deref().and_then(|id| self.data.plant(id)) else {
                    return no("There is no plant in it");
                };
                match world.get::<&Customer>(customer).map(|c| c.want.fits(plant)) {
                    Err(_) | Ok(Match::No) => no("They want something else"),
                    Ok(_) if !pot.is_ready() => no("It is not ready yet"),
                    Ok(_) => Ok(Action::Offer),
                }
            }
            (What::Counter | What::Customer, _) => match self.line.first(world) {
                Some(_) => Ok(Action::Talk),
                None => no("Nobody is waiting"),
            },
            (_, Hands::Pot(_)) => no("Put the pot down first"),
            (What::Can, _) => Ok(Action::TakeCan),
            (What::Soil, _) => Ok(Action::TakeSoil),
            (What::Seeds, _) => Ok(Action::ChooseSeed),
        }
    }

    /// Sends the keeper to something. What they do is decided when they get there.
    pub fn go_and_use(&mut self, world: &World, target: Entity) {
        if let Some((stand, _)) = self.stand(world, target)
            && let Ok((person, place)) = world
                .query_one::<(&mut Person, &Transform)>(self.keeper)
                .get()
        {
            person.go(&self.paths, place.position, stand);
            self.plan = Some(Plan {
                target,
                doing: None,
            });
        }
    }

    /// Where to stand to use something, and where to look.
    fn stand(&self, world: &World, mut target: Entity) -> Option<(Vec3, Vec3)> {
        let is = |entity, what| world.get::<&Usable>(entity).is_ok_and(|u| u.what == what);
        // Plants are handed over at the counter.
        if is(target, What::Customer) {
            let mut all = world.query::<(Entity, &Usable)>();
            target = all.iter().find(|(_, u)| u.what == What::Counter)?.0;
        }
        let place = world.get::<&Transform>(target).ok()?.position;
        let offset = world.get::<&Usable>(target).ok()?.stand;
        let stand = self.paths.nearest(place + offset.unwrap_or_default())?;
        Some((stand, place))
    }

    /// Carries out the plan, once the keeper is there.
    pub fn work(&mut self, world: &mut World, ctx: &mut Context) {
        let Some(mut plan) = self.plan else {
            return;
        };
        let idle = world.get::<&Person>(self.keeper).map(|p| p.is_idle());
        if !idle.unwrap_or(false) {
            return;
        }
        self.plan = None;
        // It may not fit any more, for example because the customer has left.
        let action = match self.action(world, plan.target) {
            Ok(action) => action,
            Err(reason) => return self.say(reason),
        };
        if plan.doing != Some(action)
            && let Some((_, look_at)) = self.stand(world, plan.target)
            && let Ok(mut person) = world.get::<&mut Person>(self.keeper)
        {
            person.look_at = Some(look_at);
            if let Some(sound) = action.sound() {
                ctx.play(sound, look_at);
            }
            if action.clip().is_some() {
                person.busy = action.clip();
                plan.doing = Some(action);
                self.plan = Some(plan);
                return;
            }
        }
        self.apply(world, ctx, action, plan.target);
    }

    fn apply(&mut self, world: &mut World, ctx: &mut Context, action: Action, target: Entity) {
        match action {
            Action::PickUp => self.take(world, target, What::Pot),
            Action::PutDown => {
                let spot = world.get::<&Start>(target).map(|start| start.0.position);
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
                let scoop = ctx.spawn(world, "soil_scoop", (held(self.keeper, What::Soil),));
                self.hold(world, Hands::Soil(scoop));
            }
            Action::ChooseSeed => self.open(Open::Seeds),
            Action::AddSoil | Action::Plant | Action::Water | Action::EmptyPot => {
                self.change_pot(world, ctx, action, target);
            }
            Action::Offer => self.open(Open::Price),
            Action::Talk => self.open(Open::Talk),
        }
    }

    fn change_pot(&mut self, world: &World, ctx: &mut Context, action: Action, target: Entity) {
        let pot = match self.hands {
            Hands::Pot(held) if action == Action::EmptyPot => held,
            _ => target,
        };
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
                pot.water = (pot.water + self.data.rules.watering).min(1.0);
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
        match self.books.seeds.get_mut(id).filter(|left| **left > 0) {
            Some(left) => *left -= 1,
            None => {
                let price = self.data.express_price(&plant);
                if price > self.books.money {
                    return self.say("You can't afford that".into());
                }
                self.books.money -= price;
                self.books.ledger.express += price;
            }
        }
        let bag = ctx.spawn(world, "seed_bag", (held(self.keeper, What::Seeds),));
        self.hold(world, Hands::Seed(plant.id, bag));
    }

    /// Who gets the plant in the keeper's hands, how well it fits, and its usual price.
    pub fn deal(&self, world: &World) -> Option<(Entity, Match, i32)> {
        let Hands::Pot(pot) = self.hands else {
            return None;
        };
        let customer = self.line.first(world)?;
        let id = world.get::<&Pot>(pot).ok()?.plant.clone()?;
        let plant = self.data.plant(&id)?;
        let fits = world.get::<&Customer>(customer).ok()?.want.fits(plant);
        (fits != Match::No).then_some((customer, fits, plant.price))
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
        self.add_stars(self.data.rules.stars_for(share, is_good));
        self.books.money += price + tip;
        self.books.ledger.sold += 1;
        self.books.ledger.income += price;
        self.books.ledger.tips += tip;
        self.say(match tip {
            0 => format!("+{price}"),
            _ => format!("+{price}, and {tip} as a tip"),
        });
        self.close();
        let _ = world.insert_one(pot, held(entity, What::Pot));
        self.hold(world, Hands::Empty);
        self.line.leave(world, &self.paths, entity, true);
        if is_happy && let Ok(person) = world.query_one_mut::<&mut Person>(entity) {
            person.busy = Some(HAPPY);
        }
        ctx.play("coins", None);
        self.learn(Lesson::Sell);
        // They bring back an old pot, so the shop doesn't run out of them.
        if let Some(spot) = place_for_new(world) {
            ctx.spawn(world, "grow_pot", (Transform::at(spot),));
        }
    }

    /// There is nothing for the first customer, and they would rather know than wait.
    pub fn decline(&mut self, world: &mut World) {
        self.close();
        let Some(first) = self.line.first(world) else {
            return;
        };
        if let Ok(customer) = world.query_one_mut::<&mut Customer>(first) {
            customer.say("Another time, then");
        }
        self.add_stars(self.data.rules.reputation.declined);
        self.line.leave(world, &self.paths, first, false);
    }

    fn take(&mut self, world: &mut World, thing: Entity, what: What) {
        let _ = world.insert_one(thing, held(self.keeper, what));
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

    fn hold(&mut self, world: &World, hands: Hands) {
        self.hands = hands;
        if let Ok(mut person) = world.get::<&mut Person>(self.keeper) {
            person.carries = self.hands != Hands::Empty;
        }
    }
}
