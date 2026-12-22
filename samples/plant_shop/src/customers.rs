//! Customers come in, queue at the counter, and leave with their plant.

use engine::{Start, paths::Paths, prelude::*};

use crate::{data::Data, people::Person};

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

#[derive(Debug, Clone)]
pub struct Customer {
    /// `Plant::id`.
    pub wants: String,
    /// Place in the queue. None when they are leaving.
    pub place: Option<usize>,
}

/// The queue, and who comes next.
#[derive(Default)]
pub struct Line {
    /// Where people stand, the first one at the counter.
    places: Vec<Vec3>,
    entrance: Vec3,
    inside: Vec3,
    /// What the first one looks at.
    counter: Vec3,
    /// Seconds until the next customer comes.
    pub next: f32,
}

impl Line {
    pub fn new(world: &World, counter: Vec3, first: f32) -> Result<Self> {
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
        Ok(Self {
            places: places.into_iter().map(|(_, at)| at).collect(),
            entrance: entrance.0.position,
            inside: inside.0.position,
            counter,
            next: first,
        })
    }

    /// Whoever stands at the counter.
    pub fn first(&self, world: &World) -> Option<Entity> {
        let place = self.places.first()?;
        let mut all = world.query::<(Entity, &Customer, &Person, &Transform)>();
        let first = all.iter().find(|(_, customer, person, at)| {
            customer.place == Some(0) && person.is_idle() && at.position.distance(*place) < 0.3
        });
        first.map(|(entity, ..)| entity)
    }

    pub fn step(&mut self, world: &mut World, ctx: &mut Context, data: &Data, paths: &Paths) {
        self.move_up(world, paths);
        self.next -= ctx.dt();
        let waiting = world.query_mut::<&Customer>().into_iter();
        let waiting = waiting.filter(|customer| customer.place.is_some()).count();
        let most = data.rules.most_customers.min(self.places.len());
        if self.next <= 0.0 && waiting < most {
            let (least, longest) = data.rules.customer_every;
            self.next = ctx.random.range(least..longest);
            self.come_in(world, ctx, data, waiting);
        }
        for (entity, customer, person) in world.query::<(Entity, &Customer, &Person)>().iter() {
            if customer.place.is_none() && person.is_idle() {
                ctx.despawn(entity);
            }
        }
    }

    fn come_in(&self, world: &World, ctx: &mut Context, data: &Data, place: usize) {
        let random = &mut ctx.random;
        let (Some(plant), Some(prefab)) = (
            random.choose(&data.plants),
            random.choose(&data.rules.customers),
        ) else {
            return;
        };
        let customer = Customer {
            wants: plant.id.clone(),
            place: Some(place),
        };
        let mut start = Transform::at(self.entrance);
        // Into the room.
        let ahead = self.inside - self.entrance;
        start.rotate_y(ahead.x.atan2(ahead.z));
        ctx.spawn(world, prefab, (start, customer));
    }

    /// Sends everybody on who has just appeared. `Person` comes from their prefab, so it was not there
    /// before.
    pub fn greet(&self, world: &World, ctx: &Context, paths: &Paths) {
        for entity in ctx.ready() {
            if let Ok((customer, person)) =
                world.query_one::<(&Customer, &mut Person)>(*entity).get()
                && let Some(place) = customer.place
            {
                person.go(paths, self.inside, self.places[place]);
                person.way.push_front(self.inside);
                // The door needs a moment.
                person.busy = Some(("idle", 0.5));
            }
        }
    }

    /// Closes the gaps in the queue.
    fn move_up(&self, world: &mut World, paths: &Paths) {
        let mut queue: Vec<_> = world
            .query::<(Entity, &Customer)>()
            .iter()
            .filter_map(|(entity, customer)| Some((customer.place?, entity)))
            .collect();
        queue.sort_unstable();
        for (place, (before, entity)) in queue.into_iter().enumerate() {
            let one = world.query_one_mut::<(&mut Customer, &mut Person, &Transform)>(entity);
            let Ok((customer, person, at)) = one else {
                continue;
            };
            if place != before {
                customer.place = Some(place);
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

    /// Sends a customer out of the shop with what is in their hands.
    pub fn leave(&self, world: &mut World, paths: &Paths, entity: Entity) {
        let one = world.query_one_mut::<(&mut Customer, &mut Person, &Transform)>(entity);
        if let Ok((customer, person, at)) = one {
            customer.place = None;
            person.carries = true;
            person.go(paths, at.position, self.inside);
            person.way.push_back(self.entrance);
        }
    }
}
