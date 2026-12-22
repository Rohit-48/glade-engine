//! The farm on the roof with its lift, order slips, and who can be helped with what is there. A customer
//! only comes in when there is a way to help them.

use std::collections::BTreeMap;

use engine::{Start, Unsaved, prelude::*, random::Random};

use crate::{
    PlantShop,
    customers::{Customer, Doing, HAPPY, Match, Want, new_wish},
    data::{Data, Plant},
    hands::{Hands, What, held},
    people::Person,
    pots::{Pot, SOIL, STAGES},
};

/// Places for plants in a bed, from its middle, and how large plants are there.
const ROW: [Vec3; 3] = [
    Vec3::new(-0.3, 0.26, 0.0),
    Vec3::new(0.0, 0.26, 0.0),
    Vec3::new(0.3, 0.26, 0.0),
];
const IN_BED: f32 = 1.1;

/// A bed on the roof. It grows one kind of plant after the other by itself.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Bed {
    /// What grows next, a `Plant::id`.
    pub plant: String,
    /// From 0 to 1.
    pub growth: f32,
    /// Finished plants. They stay when the player chooses that something else should grow.
    pub ready: Vec<String>,
}

/// A plant on its way down, or waiting in the lift.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Lift {
    pub plant: String,
    /// Seconds until it is down.
    pub left: f32,
}

/// The promise to keep a plant for somebody.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Slip {
    pub id: u32,
    pub plant: String,
    /// Who comes back: `Kind::name`, their prefab, and the most that they pay.
    pub kind: String,
    pub look: String,
    pub pays: f32,
    /// The last day on which it counts.
    pub until: Option<u32>,
    /// They are in the shop to get it.
    pub is_here: bool,
}

/// Finished plants and free slips that nobody counts on yet.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Supply {
    pub plants: BTreeMap<String, u32>,
    pub slips: usize,
}

impl Supply {
    /// How well somebody can be helped with a plant: the best one, and which that is.
    pub fn best(&self, data: &Data, want: &Want) -> Option<(Match, &str)> {
        let there = self.plants.iter().filter(|(_, count)| **count > 0);
        let suiting = there.filter_map(|(id, count)| {
            let suits = data.suits(want, data.plant(id)?);
            (suits != Match::No).then_some((suits == Match::Good, *count, id))
        });
        let (is_good, _, id) = suiting.max_by_key(|(is_good, count, _)| (*is_good, *count))?;
        Some((if is_good { Match::Good } else { Match::Poor }, id))
    }

    pub fn can_help(&self, data: &Data, want: &Want) -> bool {
        self.slips > 0 || self.best(data, want).is_some()
    }

    /// Sets aside what helps somebody. False if there is nothing.
    fn set_aside(&mut self, data: &Data, want: &Want) -> bool {
        if let Some(id) = self.best(data, want).map(|(_, id)| id.to_owned()) {
            return self.take(&id);
        }
        let has_slip = self.slips > 0;
        self.slips -= usize::from(has_slip);
        has_slip
    }

    pub fn take(&mut self, id: &str) -> bool {
        match self.plants.get_mut(id) {
            Some(count) if *count > 0 => {
                *count -= 1;
                true
            }
            _ => false,
        }
    }
}

/// Lets the beds grow. A full one waits.
pub fn grow(beds: &mut [Bed], data: &Data, dt: f32) {
    for bed in beds {
        let Some(plant) = data.plant(&bed.plant) else {
            continue;
        };
        if bed.ready.len() >= data.farm.most_ready {
            continue;
        }
        bed.growth += dt / data.bed_seconds(plant);
        if bed.growth >= 1.0 {
            bed.growth = 0.0;
            bed.ready.push(plant.id.clone());
        }
    }
}

/// Puts a plant back on the roof, where there is the most room.
pub fn give_back(beds: &mut [Bed], plant: String) {
    let same = |bed: &Bed| bed.plant != plant;
    if let Some(bed) = beds
        .iter_mut()
        .min_by_key(|bed| (bed.ready.len(), same(bed)))
    {
        bed.ready.push(plant);
    }
}

impl PlantShop {
    /// Everything that is ready: in pots, in the keeper's hands, in the lift and on the roof.
    fn stock(&self, world: &World) -> Supply {
        let mut plants = BTreeMap::<String, u32>::new();
        let mut add = |id: &str| *plants.entry(id.to_owned()).or_default() += 1;
        for (pot, child) in world.query::<(&Pot, Option<&ChildOf>)>().iter() {
            // What somebody carries out is sold.
            let is_here = child.is_none_or(|child| child.parent == self.keeper);
            if let Some(id) = pot.plant.as_deref().filter(|_| pot.is_ready() && is_here) {
                add(id);
            }
        }
        for id in self.books.beds.iter().flat_map(|bed| &bed.ready) {
            add(id);
        }
        if let Some(lift) = &self.books.lift {
            add(&lift.plant);
        }
        if let (Hands::Pot(pot), Some(id)) = (&self.hands, &self.arriving)
            && !world.satisfies::<&Pot>(*pot)
        {
            add(id);
        }
        let slips = self.data.farm.slips.saturating_sub(self.books.slips.len());
        Supply { plants, slips }
    }

    /// What is left when everybody in the shop has been helped, and everybody with a promise, and whether
    /// there is enough for them. `without` is somebody who doesn't count.
    fn supply(&self, world: &World, without: Option<Entity>) -> (Supply, bool) {
        let mut left = self.stock(world);
        let mut all = world.query::<(Entity, &Customer)>();
        let here = all.iter().filter(|(entity, _)| Some(*entity) != without);
        let here = here.map(|(_, customer)| customer);
        let mut here: Vec<_> = here.filter(|c| c.doing != Doing::Leaving).collect();
        // Those with a promise come first, and then those who take only what they asked for.
        here.sort_by_key(|customer| {
            let (slip, longest) = (customer.slip.is_none(), customer.longest.to_bits());
            (slip, matches!(customer.want, Want::Hint(_)), longest)
        });
        let mut is_enough = true;
        for customer in here {
            is_enough &= match customer.slip {
                // They can always come back later: their slip is still theirs.
                Some(_) => self.takes_promised(&mut left, customer),
                None => left.set_aside(&self.data, &customer.want),
            };
        }
        for slip in self.books.slips.iter().filter(|slip| !slip.is_here) {
            left.take(&slip.plant);
        }
        (left, is_enough)
    }

    /// Whether there is a way to help somebody right now.
    pub fn can_be_helped(&self, world: &World, customer: &Customer) -> bool {
        self.has_free_slip()
            || customer.slip.is_some()
            || self.stock(world).best(&self.data, &customer.want).is_some()
    }

    /// Whoever asks for something that there is no way to help with any more, because somebody else got it,
    /// wants something else instead.
    pub fn change_minds(&self, world: &World, random: &mut Random) {
        let asking = match self.data.rules.mode.any_order {
            true => self.line.waiting(world),
            false => self.line.first(world).into_iter().collect(),
        };
        for entity in asking {
            let one = world.get::<&Customer>(entity);
            if one.is_ok_and(|customer| self.can_be_helped(world, &customer)) {
                continue;
            }
            // Better something that nobody else needs.
            let (left, _) = self.supply(world, Some(entity));
            let today = self.today();
            let want = new_wish(&self.data, &today, &left, random)
                .or_else(|| new_wish(&self.data, &today, &self.stock(world), random));
            if let (Some(want), Ok(mut customer)) = (want, world.get::<&mut Customer>(entity)) {
                customer.want = want;
                customer.say("Or rather something else");
            }
        }
    }

    fn takes_promised(&self, left: &mut Supply, customer: &Customer) -> bool {
        if let Want::Plant(id) = &customer.want {
            left.take(id);
        }
        true
    }

    /// The first slip whose plant is ready, while its owner is not here.
    fn due(&self, world: &World) -> Option<usize> {
        let mut stock = self.stock(world);
        let mut all = world.query::<&Customer>();
        for customer in all.iter().filter(|c| c.doing != Doing::Leaving) {
            if customer.slip.is_some() {
                self.takes_promised(&mut stock, customer);
            }
        }
        // Whoever is in the shop already and wants just that plant goes first.
        for customer in all.iter().filter(|c| c.doing != Doing::Leaving) {
            if customer.slip.is_none()
                && let Some((Match::Good, id)) = stock.best(&self.data, &customer.want)
            {
                let id = id.to_owned();
                stock.take(&id);
            }
        }
        let slips = self.books.slips.iter();
        slips
            .enumerate()
            .find(|(_, slip)| !slip.is_here && stock.take(&slip.plant))
            .map(|(index, _)| index)
    }

    /// Lets people in: whoever was promised a plant that is ready now, and new customers, but only if there
    /// is a way to help them.
    pub fn open_door(&mut self, world: &World, ctx: &mut Context) {
        // Whoever has a slip and has left without a plant or a new promise doesn't come back.
        let mut here = world.query::<&Customer>();
        let here: Vec<_> = here
            .iter()
            .filter(|customer| customer.doing != Doing::Leaving)
            .collect();
        let is_here = |id: u32| here.iter().any(|customer| customer.slip == Some(id));
        self.books
            .slips
            .retain(|slip| !slip.is_here || is_here(slip.id));

        let door = &mut self.books.door;
        door.next -= ctx.dt();
        door.back = (door.back - ctx.dt()).max(0.0);
        if !self.is_open() {
            return;
        }
        if self.books.door.back == 0.0
            && here.len() < self.line.len()
            && let Some(index) = self.due(world)
        {
            let slip = &mut self.books.slips[index];
            slip.is_here = true;
            let slip = slip.clone();
            self.books.door.back = self.data.farm.back_every;
            self.line.come_back(world, ctx, &self.data, &slip);
            return;
        }
        let new = here.iter().filter(|customer| customer.slip.is_none());
        let most = self.data.rules.most_customers.min(self.line.len());
        if self.books.door.next > 0.0 || new.count() >= most || here.len() >= self.line.len() {
            return;
        }
        let (supply, true) = self.supply(world, None) else {
            return;
        };
        let is_first = self.books.day == 1 && self.books.door.came == 0;
        let today = self.today();
        if self
            .line
            .come_in(world, ctx, &self.data, &today, &supply, is_first)
        {
            let (least, longest) = self.data.rules.customer_every;
            let rush = 1.0 + (self.data.rules.rush - 1.0) * today.fame;
            self.books.door.next = ctx.random.range(least..longest) * rush;
            self.books.door.came += 1;
        }
    }

    /// Seconds until plants of a kind are ready, the soonest first. 0 for those that are.
    fn soon(&self, world: &World, plant: &Plant) -> Vec<f32> {
        let mut times = Vec::new();
        for (pot, child) in world.query::<(&Pot, Option<&ChildOf>)>().iter() {
            let is_here = child.is_none_or(|child| child.parent == self.keeper);
            if is_here && pot.plant.as_ref() == Some(&plant.id) && !pot.is_dead() {
                let slower = match plant.likes(pot.light) {
                    true => 1.0,
                    false => 1.0 / self.data.rules.wrong_light,
                };
                times.push((1.0 - pot.growth) * plant.seconds * slower);
            }
        }
        for bed in &self.books.beds {
            let ready = bed.ready.iter().filter(|id| **id == plant.id);
            times.extend(ready.map(|_| 0.0));
            // A full bed goes on as soon as one is taken, so it counts as well.
            if bed.plant == plant.id {
                times.push((1.0 - bed.growth) * self.data.bed_seconds(plant));
            }
        }
        if self
            .books
            .lift
            .as_ref()
            .is_some_and(|lift| lift.plant == plant.id)
        {
            times.push(0.0);
        }
        times.sort_by(f32::total_cmp);
        times
    }

    /// Seconds until each promise can be kept, or None where nothing grows for it.
    pub fn slip_times(&self, world: &World) -> Vec<Option<f32>> {
        let mut taken = BTreeMap::<&str, usize>::new();
        let slips = self.books.slips.iter();
        slips
            .map(|slip| {
                let rank = taken.entry(&slip.plant).or_default();
                *rank += 1;
                self.soon(world, self.data.plant(&slip.plant)?)
                    .get(*rank - 1)
                    .copied()
            })
            .collect()
    }

    /// The plant to promise somebody: one that is just right and ready the soonest, and when that is. If
    /// nothing suitable grows, the one that is the quickest to grow.
    pub fn to_promise(&self, world: &World, want: &Want) -> Option<(&Plant, Option<f32>)> {
        let known = self.data.plants_on(self.books.day);
        let good = known.filter(|plant| self.data.suits(want, plant) == Match::Good);
        let promised = |plant: &Plant| {
            let slips = self.books.slips.iter();
            slips.filter(|slip| slip.plant == plant.id).count()
        };
        let times = good.map(|plant| {
            let time = self.soon(world, plant).get(promised(plant)).copied();
            (plant, time)
        });
        times.min_by(|(a, first), (b, second)| {
            let key = |plant: &Plant, time: Option<f32>| time.unwrap_or(1e6 + plant.seconds);
            key(a, *first).total_cmp(&key(b, *second))
        })
    }

    pub fn has_free_slip(&self) -> bool {
        self.books.slips.len() < self.data.farm.slips
    }

    /// Writes an order slip for the customer that the list is about. They go home happy.
    pub fn promise(&mut self, world: &mut World) {
        self.close();
        let Some(served) = self.served(world) else {
            return;
        };
        let Some(customer) = world.get::<&Customer>(served).ok().map(|c| (*c).clone()) else {
            return;
        };
        if let Some(id) = customer.slip {
            // They have one already, and just come back later.
            for slip in self.books.slips.iter_mut().filter(|slip| slip.id == id) {
                slip.is_here = false;
            }
        } else {
            let plant = self.to_promise(world, &customer.want);
            let Some(plant) = plant.map(|(plant, _)| plant.id.clone()) else {
                return;
            };
            if !self.has_free_slip() {
                return;
            }
            let last = self.books.slips.iter().map(|slip| slip.id).max();
            let days = self.data.rules.mode.slip_days;
            self.books.slips.push(Slip {
                id: last.unwrap_or(0) + 1,
                plant,
                kind: customer.kind,
                look: customer.look,
                pays: customer.pays,
                until: days.map(|days| self.books.day + days),
                is_here: false,
            });
        }
        if let Ok(customer) = world.query_one_mut::<&mut Customer>(served) {
            customer.say("Lovely! I'll come back");
        }
        self.line.leave(world, &self.paths, served, false);
        if let Ok(person) = world.query_one_mut::<&mut Person>(served) {
            person.busy = Some(HAPPY);
        }
        self.changed = true;
    }

    /// Promises that have run out by this evening. Returns how many.
    pub fn end_promises(&mut self) -> u32 {
        let before = self.books.slips.len();
        let day = self.books.day;
        self.books
            .slips
            .retain(|slip| slip.until.is_none_or(|last| last > day));
        (before - self.books.slips.len()) as u32
    }

    /// What people will ask for more often tomorrow.
    pub fn choose_liked(&mut self, ctx: &mut Context) {
        let mut known: Vec<_> = self.data.plants_on(self.books.day + 1).collect();
        self.books.liked_tomorrow.clear();
        for _ in 0..self.data.farm.liked.min(known.len()) {
            let Some(plant) = ctx.random.choose(&known).copied() else {
                break;
            };
            known.retain(|other| other.id != plant.id);
            self.books.liked_tomorrow.push(plant.id.clone());
        }
    }

    /// The names of some plants, such as "Moon fern and Star ivy".
    pub fn names(&self, ids: &[String]) -> String {
        let names = ids.iter().filter_map(|id| self.data.plant(id));
        let names: Vec<_> = names.map(|plant| plant.name.as_str()).collect();
        names.join(" and ")
    }

    /// The finished plants on the roof and in the lift, each kind once, and how many there are.
    pub fn on_roof(&self) -> Vec<(&Plant, usize)> {
        let mut ready: Vec<_> = self.books.beds.iter().flat_map(|bed| &bed.ready).collect();
        ready.extend(self.books.lift.iter().map(|lift| &lift.plant));
        let count = |plant: &Plant| ready.iter().filter(|id| ***id == plant.id).count();
        let plants = self.data.plants.iter().map(|plant| (plant, count(plant)));
        plants.filter(|(_, count)| *count > 0).collect()
    }

    /// The seconds until one more is ready in a bed. None if it is full.
    pub fn bed_left(&self, bed: &Bed) -> Option<f32> {
        let plant = self.data.plant(&bed.plant)?;
        let grows = bed.ready.len() < self.data.farm.most_ready;
        grows.then(|| (1.0 - bed.growth) * self.data.bed_seconds(plant))
    }

    /// What the next bed costs, if there is room for one.
    pub fn bed_price(&self) -> Option<i32> {
        let bought = self.books.beds.len() - self.data.farm.beds.len();
        self.data.farm.bed_prices.get(bought).copied()
    }

    /// Lets the keeper walk to the lift and send for a plant.
    pub fn order(&mut self, world: &World, id: &str) {
        self.close();
        if let Some(lift) = crate::find(world, What::Lift) {
            self.go_and_use(world, lift);
            self.order = Some(id.to_owned());
        }
    }

    /// Whether a plant that suits somebody is ready in the shop: how well, and its name.
    pub fn in_shop_for(&self, world: &World, want: &Want) -> Option<(Match, &Plant)> {
        let mut pots = world.query::<&Pot>().without::<&ChildOf>();
        let ready = pots.iter().filter(|pot| pot.is_ready());
        let plants = ready.filter_map(|pot| self.data.plant(pot.plant.as_deref()?));
        let suits = plants.map(|plant| (self.data.suits(want, plant), plant));
        let suits = suits.filter(|(suits, _)| *suits != Match::No);
        suits.max_by_key(|(suits, _)| *suits == Match::Good)
    }

    /// Plants on the roof that would please somebody, the best first.
    pub fn on_roof_for(&self, want: &Want) -> Vec<(Match, &Plant)> {
        let plants = self.on_roof().into_iter();
        let mut suiting: Vec<_> = plants
            .map(|(plant, _)| (self.data.suits(want, plant), plant))
            .filter(|(suits, _)| *suits != Match::No)
            .collect();
        suiting.sort_by_key(|(suits, plant)| (*suits != Match::Good, -plant.price));
        suiting
    }

    /// Sends a finished plant down. The keeper waits for it.
    pub fn fetch(&mut self, world: &World, ctx: &mut Context, id: &str) {
        self.close();
        let mut beds = self.books.beds.iter_mut();
        let found = beds.find_map(|bed| {
            let place = bed.ready.iter().position(|ready| ready == id)?;
            Some(bed.ready.remove(place))
        });
        let Some(plant) = found else {
            return self.say("There is none left on the roof".into());
        };
        // Something that nobody took goes up again.
        if let Some(old) = self.books.lift.take() {
            give_back(&mut self.books.beds, old.plant);
        }
        let left = self.data.farm.lift;
        self.books.lift = Some(Lift { plant, left });
        self.changed = true;
        let lift = crate::find(world, What::Lift);
        if let Some(lift) = lift {
            if let Ok(place) = world.get::<&Transform>(lift) {
                ctx.play("door", place.position);
            }
            self.wait_at(world, lift, left);
        }
    }

    /// One step of the beds and the lift.
    pub fn run_farm(&mut self, ctx: &Context) {
        grow(&mut self.books.beds, &self.data, ctx.dt());
        if let Some(lift) = &mut self.books.lift {
            lift.left = (lift.left - ctx.dt()).max(0.0);
        }
    }

    /// Nobody loses their patience while the lift is on its way.
    pub fn is_lift_moving(&self) -> bool {
        self.books.lift.as_ref().is_some_and(|lift| lift.left > 0.0)
    }

    /// Takes the plant out of the lift. Until it stands somewhere, a saved game has it on the roof.
    pub fn take_from_lift(&mut self, world: &mut World, ctx: &mut Context) {
        self.put_away(world, ctx);
        let Some(lift) = self.books.lift.take() else {
            return;
        };
        let comfort = self
            .data
            .plant(&lift.plant)
            .map_or((0.0, 1.0), |p| p.comfort);
        let pot = Pot {
            soil: true,
            plant: Some(lift.plant),
            growth: 1.0,
            water: (comfort.0 + comfort.1) / 2.0,
            is_farmed: true,
            ..Default::default()
        };
        self.arriving = pot.plant.clone();
        let parts = (held(self.keeper, What::Pot), pot, Unsaved);
        let pot = ctx.spawn(world, "grow_pot", parts);
        self.hold(world, Hands::Pot(pot));
    }

    /// The plant in the keeper's hands, if it comes from the roof and has not stood anywhere yet.
    pub fn just_fetched(&self, world: &World) -> Option<String> {
        let Hands::Pot(pot) = self.hands else {
            return None;
        };
        let Ok(held) = world.get::<&Pot>(pot) else {
            // It only appears at the end of this step.
            return self.arriving.clone();
        };
        let is_new = world.satisfies::<&Unsaved>(pot);
        held.plant.clone().filter(|_| is_new && held.is_farmed)
    }

    /// Sends the plant in the keeper's hands up again.
    pub fn send_back(&mut self, world: &World, ctx: &mut Context) {
        let Hands::Pot(pot) = self.hands else {
            return;
        };
        let plant = world
            .get::<&Pot>(pot)
            .ok()
            .and_then(|pot| pot.plant.clone());
        if let Some(plant) = plant {
            give_back(&mut self.books.beds, plant);
        }
        ctx.despawn(pot);
        self.hold(world, Hands::Empty);
    }

    pub fn buy_bed(&mut self, ctx: &mut Context) {
        let Some(price) = self.bed_price().filter(|price| *price <= self.books.money) else {
            return;
        };
        self.pay(ctx, price);
        let known = self.data.plants_on(self.books.day);
        let beds = &self.books.beds;
        let beds_with = |plant: &Plant| beds.iter().filter(|bed| bed.plant == plant.id).count();
        if let Some(plant) = known.min_by_key(|plant| beds_with(plant)) {
            let plant = plant.id.clone();
            self.books.beds.push(Bed {
                plant,
                ..Default::default()
            });
        }
    }

    /// Chooses what grows next in a bed. What is finished stays there.
    pub fn choose_for_bed(&mut self, index: usize, plant: &str) {
        if let Some(bed) = self.books.beds.get_mut(index)
            && bed.plant != plant
        {
            (bed.plant, bed.growth) = (plant.to_owned(), 0.0);
            self.changed = true;
        }
    }
}

/// Where a bed is. The first ones are there from the start.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BedPlace {
    number: usize,
    /// What stands in it, with the name of its prefab.
    #[serde(skip)]
    plants: [Option<(String, Entity)>; 3],
}

/// The part of the lift that moves.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Platform {
    /// How far up it goes, in metres.
    up: f32,
    /// The pot on it, and the plant in there.
    #[serde(skip)]
    cargo: [Option<(String, Entity)>; 2],
}

/// Swaps the model at a place if another prefab belongs there now.
fn swap(
    world: &World,
    ctx: &mut Context,
    parent: Entity,
    now: &mut Option<(String, Entity)>,
    wanted: Option<String>,
    place: Transform,
) {
    if now.as_ref().map(|(prefab, _)| prefab) != wanted.as_ref() {
        if let Some((_, old)) = now.take() {
            ctx.despawn(old);
        }
        *now = wanted.map(|prefab| {
            let model = ctx.spawn(world, &prefab, (ChildOf::new(parent, place),));
            (prefab, model)
        });
    }
}

impl PlantShop {
    /// Makes the beds and the lift look like what the books say.
    pub fn show_farm(&self, world: &mut World, ctx: &mut Context) {
        type Place<'a> = (Entity, &'a mut BedPlace, &'a mut Hidden);
        for (entity, place, hidden) in world.query::<Place>().iter() {
            let bed = self.books.beds.get(place.number);
            hidden.0 = bed.is_none();
            for (n, now) in place.plants.iter_mut().enumerate() {
                let wanted = bed.and_then(|bed| match n.cmp(&bed.ready.len()) {
                    std::cmp::Ordering::Less => Some(format!("{}_{STAGES}", bed.ready[n])),
                    std::cmp::Ordering::Equal => {
                        let stage = 1 + (bed.growth * (STAGES - 1) as f32) as u32;
                        Some(format!("{}_{}", bed.plant, stage.min(STAGES - 1)))
                    }
                    std::cmp::Ordering::Greater => None,
                });
                let mut spot = Transform::at(ROW[n]);
                spot.scale = Vec3::splat(IN_BED);
                swap(world, ctx, entity, now, wanted, spot);
            }
        }
        let lift = self.books.lift.as_ref();
        type Moving<'a> = (Entity, &'a mut Platform, &'a mut Transform, &'a Start);
        for (entity, platform, place, Start(start)) in world.query::<Moving>().iter() {
            // Up during the first half of the time, and down again with the plant.
            let share = lift.map_or(0.0, |lift| lift.left / self.data.farm.lift);
            let height = 1.0 - (2.0 * share - 1.0).abs();
            let smooth = height * height * (3.0 - 2.0 * height);
            place.position = start.position + Vec3::Y * platform.up * smooth;
            let cargo = lift.filter(|_| share < 0.5);
            let [pot, plant] = &mut platform.cargo;
            let wanted = cargo.map(|_| "lift_pot".to_owned());
            swap(world, ctx, entity, pot, wanted, Transform::default());
            let wanted = cargo.map(|lift| format!("{}_{STAGES}", lift.plant));
            swap(world, ctx, entity, plant, wanted, Transform::at(SOIL));
        }
    }
}
