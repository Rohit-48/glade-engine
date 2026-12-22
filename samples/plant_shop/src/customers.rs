//! Customers come in, look around, queue at the counter, and leave with a plant or without.

use engine::{Start, Unsaved, paths::Paths, prelude::*, random::Random};

use crate::{
    data::{Data, Hint, Plant},
    people::Person,
    pots::Pot,
};

/// How long somebody's words stay above their head, in seconds.
const WORDS: f32 = 3.0;
/// Clips and their length in seconds.
pub const HAPPY: (&str, f32) = ("happy", 1.5);
pub const ANNOYED: (&str, f32) = ("annoyed", 1.5);

/// A place in the queue. 0 is at the counter.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Queue {
    place: usize,
}

/// Behind the door.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Entrance {}

/// Just inside the door.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Inside {}

/// A place with something to look at.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Browse {}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Want {
    /// `Plant::id`.
    Plant(String),
    Hint(Hint),
}

/// How well a plant fits a wish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    No,
    /// It has some of the traits that were asked for.
    Poor,
    Good,
}

impl Want {
    pub fn fits(&self, plant: &Plant) -> Match {
        match self {
            Self::Plant(id) if *id == plant.id => Match::Good,
            Self::Plant(_) => Match::No,
            Self::Hint(hint) => {
                let has = |wanted: &&String| plant.traits.contains(wanted);
                match hint.traits.iter().filter(has).count() {
                    0 => Match::No,
                    all if all == hint.traits.len() => Match::Good,
                    _ => Match::Poor,
                }
            }
        }
    }

    pub fn text(&self, data: &Data) -> String {
        match self {
            Self::Plant(id) => data.plant(id).map_or(id, |plant| &plant.name).clone(),
            Self::Hint(hint) => hint.text.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Doing {
    /// At this place, for so many seconds more.
    Looking(usize, f32),
    /// Their place in the queue.
    Queuing(usize),
    Leaving,
}

/// A saved game contains everybody but those who are leaving.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Customer {
    /// `Kind::name`.
    pub kind: String,
    pub want: Want,
    /// The most that they pay, as a share of the usual price.
    pub pays: f32,
    /// Seconds that they still wait, and how many it were at first.
    pub patience: f32,
    pub longest: f32,
    pub doing: Doing,
    /// The lowest price that was too much for them.
    pub refused: Option<f32>,
    /// Words above their head, and the seconds that they stay.
    pub says: Option<(String, f32)>,
}

impl Default for Customer {
    fn default() -> Self {
        Self {
            kind: String::new(),
            want: Want::Plant(String::new()),
            pays: 1.0,
            patience: 0.0,
            longest: 0.0,
            doing: Doing::Leaving,
            refused: None,
            says: None,
        }
    }
}

impl Customer {
    pub fn place(&self) -> Option<usize> {
        match self.doing {
            Doing::Queuing(place) => Some(place),
            _ => None,
        }
    }

    pub fn say(&mut self, words: &str) {
        self.says = Some((words.to_owned(), WORDS));
    }
}

/// What customers know of the shop.
pub struct Today {
    pub day: u32,
    /// Somebody may still come in.
    pub is_open: bool,
    /// Whoever only looks around has to go.
    pub is_closing: bool,
    /// From 0 to 1, where 1 is the goal.
    pub fame: f32,
}

/// Who comes next. A part of the books, so it is saved.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Door {
    /// Seconds until the next customer.
    pub next: f32,
    /// How many have come today.
    pub came: u32,
}

/// The queue.
#[derive(Default)]
pub struct Line {
    /// Where people stand, the first one at the counter.
    places: Vec<Vec3>,
    /// Where they look around, and a point that they look at from there.
    browse: Vec<(Vec3, Vec3)>,
    entrance: Vec3,
    inside: Vec3,
    /// What the first one looks at.
    counter: Vec3,
}

impl Line {
    pub fn new(world: &World, counter: Vec3) -> Result<Self> {
        let mut places: Vec<_> = world
            .query::<(&Queue, &Start)>()
            .iter()
            .map(|(queue, start)| (queue.place, start.0.position))
            .collect();
        places.sort_by_key(|(place, _)| *place);
        let mut entrance = world.query::<(&Entrance, &Start)>();
        let mut inside = world.query::<(&Inside, &Start)>();
        let (Some((_, entrance)), Some((_, inside))) =
            (entrance.iter().next(), inside.iter().next())
        else {
            anyhow::bail!("the layout needs an entrance and an inside");
        };
        let browse = world
            .query::<(&Browse, &Start)>()
            .iter()
            .map(|(_, Start(at))| (at.position, at.position + at.rotation * Vec3::Z))
            .collect();
        Ok(Self {
            places: places.into_iter().map(|(_, at)| at).collect(),
            browse,
            entrance: entrance.0.position,
            inside: inside.0.position,
            counter,
        })
    }

    /// Whoever stands at the counter.
    pub fn first(&self, world: &World) -> Option<Entity> {
        let place = self.places.first()?;
        let mut all = world.query::<(Entity, &Customer, &Person, &Transform)>();
        let first = all.iter().find(|(_, customer, person, at)| {
            customer.place() == Some(0) && person.is_idle() && at.position.distance(*place) < 0.3
        });
        first.map(|(entity, ..)| entity)
    }

    /// Everybody who stands in the queue, from the first to the last.
    pub fn waiting(&self, world: &World) -> Vec<Entity> {
        let mut all = world.query::<(Entity, &Customer, &Person)>();
        let mut waiting: Vec<_> = all
            .iter()
            .filter(|(.., person)| person.is_idle())
            .filter_map(|(entity, customer, _)| Some((customer.place()?, entity)))
            .collect();
        waiting.sort_unstable();
        waiting.into_iter().map(|(_, entity)| entity).collect()
    }

    /// Everybody goes on with what they are doing. Returns how many have lost their patience.
    pub fn step(
        &self,
        world: &mut World,
        ctx: &mut Context,
        data: &Data,
        paths: &Paths,
        today: &Today,
        door: &mut Door,
    ) -> u32 {
        self.greet(world, ctx, paths);
        self.look_around(world, ctx.dt(), paths, today);
        self.move_up(world, paths);
        let gone = self.wait(world, ctx.dt(), paths, data.rules.mode.customers_leave);
        door.next -= ctx.dt();
        let customers = world.query_mut::<&Customer>().into_iter();
        let here = customers.filter(|c| c.doing != Doing::Leaving).count();
        let most = data.rules.most_customers.min(self.places.len());
        if today.is_open && door.next <= 0.0 && here < most {
            let (least, longest) = data.rules.customer_every;
            let rush = 1.0 + (data.rules.rush - 1.0) * today.fame;
            door.next = ctx.random.range(least..longest) * rush;
            let is_first = today.day == 1 && door.came == 0;
            self.come_in(world, ctx, data, today, is_first);
            door.came += 1;
        }
        for (entity, customer, person) in world.query::<(Entity, &Customer, &Person)>().iter() {
            if customer.doing == Doing::Leaving && person.is_idle() {
                ctx.despawn(entity);
            }
        }
        gone
    }

    fn come_in(
        &self,
        world: &World,
        ctx: &mut Context,
        data: &Data,
        today: &Today,
        is_first: bool,
    ) {
        let random = &mut ctx.random;
        let often = |kind: &crate::data::Kind| match kind.from_day <= today.day {
            true => kind.often,
            false => 0.0,
        };
        let Some(kind) = random.weighted(&data.customers.kinds, often) else {
            return;
        };
        let growing: Vec<_> = world
            .query::<&Pot>()
            .iter()
            .filter_map(|pot| pot.plant.clone())
            .collect();
        let Some(want) = wish(data, today.day, &growing, kind.hints, random) else {
            return;
        };
        let Some(prefab) = random.choose(&kind.looks) else {
            return;
        };
        let mut taken = Vec::new();
        let mut queue = 0;
        for customer in world.query::<&Customer>().iter() {
            match customer.doing {
                Doing::Looking(place, _) => taken.push(place),
                Doing::Queuing(_) => queue += 1,
                Doing::Leaving => {}
            }
        }
        let free: Vec<_> = (0..self.browse.len())
            .filter(|place| !taken.contains(place))
            .collect();
        let (least, longest) = data.rules.looks_around;
        let doing = match random.choose(&free) {
            Some(place) if longest > 0.0 => Doing::Looking(*place, random.range(least..longest)),
            _ => Doing::Queuing(queue),
        };
        let patience = random.range(kind.patience.0..kind.patience.1);
        let mut customer = Customer {
            kind: kind.name.clone(),
            want,
            pays: random.range(kind.pays.0..kind.pays.1),
            patience,
            longest: patience,
            doing,
            refused: None,
            says: None,
        };
        if is_first {
            customer.want = Want::Plant(data.rules.first_wish.clone());
            customer.pays = customer.pays.max(1.0);
            let patience = data.rules.first_patience;
            (customer.patience, customer.longest) = (patience, patience);
        }
        let mut start = Transform::at(self.entrance);
        start.scale = Vec3::splat(kind.size);
        // Into the room.
        let ahead = self.inside - self.entrance;
        start.rotate_y(ahead.x.atan2(ahead.z));
        ctx.spawn(world, prefab, (start, customer));
    }

    /// Sends everybody on who has just appeared: from outside, or from a saved game, where they can be
    /// anywhere. `Person` comes from their prefab, so it was not there before.
    fn greet(&self, world: &World, ctx: &Context, paths: &Paths) {
        for entity in ctx.ready() {
            type Someone<'a> = (&'a Customer, &'a mut Person, &'a Transform);
            if let Ok((customer, person, at)) = world.query_one::<Someone>(*entity).get() {
                // The layout may have changed since the game was saved.
                let goal = match customer.doing {
                    Doing::Looking(place, _) => self.browse.get(place).map(|(at, _)| *at),
                    Doing::Queuing(place) => self.places.get(place).copied(),
                    Doing::Leaving => Some(self.entrance),
                };
                let goal = goal.unwrap_or(self.inside);
                let width = self.entrance.distance(self.inside);
                if at.position.distance(self.entrance) >= width {
                    person.go(paths, at.position, goal);
                    continue;
                }
                person.go(paths, self.inside, goal);
                person.way.push_front(self.inside);
                // The door needs a moment.
                person.busy = Some(("idle", 0.5));
            }
        }
    }

    /// Those who have seen enough go to the end of the queue. Nobody starts to queue when the shop has
    /// closed.
    fn look_around(&self, world: &mut World, dt: f32, paths: &Paths, today: &Today) {
        let customers = world.query_mut::<&Customer>().into_iter();
        let mut queue = customers.filter(|c| c.place().is_some()).count();
        let mut gone = Vec::new();
        type Someone<'a> = (Entity, &'a mut Customer, &'a mut Person, &'a Transform);
        for (entity, customer, person, at) in world.query_mut::<Someone>() {
            let Doing::Looking(place, left) = customer.doing else {
                continue;
            };
            if today.is_closing {
                gone.push(entity);
            } else if !person.is_idle() {
                // Still on the way.
            } else if left > 0.0 || queue >= self.places.len() {
                person.look_at = self.browse.get(place).map(|(_, there)| *there);
                person.gesture = Some(("look", 0.1));
                customer.doing = Doing::Looking(place, left - dt);
            } else {
                customer.doing = Doing::Queuing(queue);
                person.go(paths, at.position, self.places[queue]);
                queue += 1;
            }
        }
        for entity in gone {
            self.leave(world, paths, entity, false);
        }
    }

    /// Closes the gaps in the queue.
    fn move_up(&self, world: &mut World, paths: &Paths) {
        // Somebody who is happy about a new plant needs the place a moment longer.
        let mut all = world.query::<(&Customer, &Person)>();
        let is_happy = |(customer, person): (&Customer, &Person)| {
            customer.doing == Doing::Leaving && person.busy.is_some()
        };
        if all.iter().any(is_happy) {
            return;
        }
        drop(all);
        let mut queue: Vec<_> = world
            .query::<(Entity, &Customer)>()
            .iter()
            .filter_map(|(entity, customer)| Some((customer.place()?, entity)))
            .collect();
        queue.sort_unstable();
        for (place, (before, entity)) in queue.into_iter().enumerate() {
            let one = world.query_one_mut::<(&mut Customer, &mut Person, &Transform)>(entity);
            let Ok((customer, person, at)) = one else {
                continue;
            };
            if place != before {
                customer.doing = Doing::Queuing(place);
                person.go(paths, at.position, self.places[place]);
            }
            if person.is_idle() {
                person.look_at = Some(match place {
                    0 => self.counter,
                    _ => self.places[place - 1],
                });
            }
        }
    }

    /// Words fade, and patience runs out if there is an end to it.
    fn wait(&self, world: &mut World, dt: f32, paths: &Paths, is_limited: bool) -> u32 {
        let mut gone = Vec::new();
        for (entity, customer) in world.query_mut::<(Entity, &mut Customer)>() {
            if let Some((_, left)) = &mut customer.says {
                *left -= dt;
                if *left <= 0.0 {
                    customer.says = None;
                }
            }
            if is_limited && customer.place().is_some() {
                customer.patience -= dt;
                if customer.patience <= 0.0 {
                    customer.say("I can't wait any longer");
                    gone.push(entity);
                }
            }
        }
        for entity in &gone {
            self.leave(world, paths, *entity, false);
            if let Ok(person) = world.query_one_mut::<&mut Person>(*entity) {
                person.busy = Some(ANNOYED);
            }
        }
        gone.len() as u32
    }

    /// Sends a customer out of the shop.
    pub fn leave(&self, world: &mut World, paths: &Paths, entity: Entity, carries: bool) {
        let one = world.query_one_mut::<(&mut Customer, &mut Person, &Transform)>(entity);
        if let Ok((customer, person, at)) = one {
            customer.doing = Doing::Leaving;
            person.carries = carries;
            person.go(paths, at.position, self.inside);
            person.way.push_back(self.entrance);
            // What they carry goes with them.
            let _ = world.insert_one(entity, Unsaved);
        }
    }
}

/// What somebody asks for. Plants that grow in the shop are asked for more often, so that a day is
/// not only luck.
fn wish(
    data: &Data,
    day: u32,
    growing: &[String],
    hints: f32,
    random: &mut Random,
) -> Option<Want> {
    let known: Vec<_> = data.plants_on(day).collect();
    let favour = |want: &Want| {
        let mut favour = 0.0;
        for plant in known.iter().filter(|p| want.fits(p) == Match::Good) {
            let here = growing.contains(&plant.id);
            favour = f32::max(favour, if here { data.rules.favour_growing } else { 1.0 });
        }
        favour
    };
    let wants: Vec<_> = match random.unit() < hints {
        true => {
            let hints = data.customers.hints.iter().cloned();
            hints.map(Want::Hint).collect()
        }
        false => known.iter().map(|p| Want::Plant(p.id.clone())).collect(),
    };
    random.weighted(&wants, favour).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Mode;

    #[test]
    fn hints_can_be_met_fully_or_partly() {
        let data = Data::load(Mode::Classic).unwrap();
        let hint = |traits: &[&str]| {
            Want::Hint(Hint {
                text: String::new(),
                traits: traits.iter().map(|t| t.to_string()).collect(),
            })
        };
        let fern = data.plant("moon_fern").unwrap();
        assert_eq!(hint(&["small", "shade"]).fits(fern), Match::Good);
        assert_eq!(hint(&["large", "shade"]).fits(fern), Match::Poor);
        assert_eq!(hint(&["flowers"]).fits(fern), Match::No);
        assert_eq!(Want::Plant("moon_fern".into()).fits(fern), Match::Good);
        assert_eq!(Want::Plant("star_cactus".into()).fits(fern), Match::No);
    }

    #[test]
    fn people_ask_for_known_plants_and_mostly_for_those_in_the_shop() {
        let data = Data::load(Mode::Classic).unwrap();
        let mut random = Random::new(5);
        let growing = ["star_cactus".to_owned()];
        let mut cactus = 0;
        for n in 0..600 {
            let hints = if n % 2 == 0 { 0.0 } else { 1.0 };
            let want = wish(&data, 1, &growing, hints, &mut random).unwrap();
            let mut known = data.plants_on(1);
            assert!(known.any(|p| want.fits(p) == Match::Good), "{want:?}");
            let plant = data.plant("star_cactus").unwrap();
            cactus += u32::from(want.fits(plant) == Match::Good);
        }
        assert!((400..560).contains(&cactus), "{cactus}");
    }
}
