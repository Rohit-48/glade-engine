//! The beds on the roof, order slips, and who can be helped with what is there. A customer only comes in when
//! there is a way to help them.

use std::collections::BTreeMap;

use engine::{Unsaved, prelude::*, random::Random};

use crate::{
    PlantShop,
    cabin::is_up,
    customers::{Customer, Doing, HAPPY, Match, Want, new_wish},
    data::{Data, Plant},
    day::Books,
    hands::{Hands, What},
    people::Person,
    pots::{Held, Pot},
};

/// The start of a bed, and how a shop remembers its beds that was saved before the roof could be walked on.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Bed {
    /// What grows there, a `Plant::id`.
    pub plant: String,
    /// From 0 to 1.
    pub growth: f32,
    /// Finished plants.
    pub ready: Vec<String>,
}

/// A plant in the small lift that there was before the roof could be walked on.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Cargo {
    pub plant: String,
    pub left: f32,
}

/// Where a bed can stand on the roof. The ones with the lowest numbers are there from the start.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BedSite {
    number: usize,
}

/// A place for one plant in the nearest bed. What grows there is a `Pot` that is a part of the bed. It has
/// soil as soon as the bed is built.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Plot {}

/// A bed on the roof, or the place for one.
pub struct Site {
    number: usize,
    place: Transform,
    /// From the left to the right.
    pub plots: Vec<Entity>,
    pub is_built: bool,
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

/// All places for beds, in the order of their numbers.
pub fn sites(world: &World) -> Vec<Site> {
    let mut sites = Vec::new();
    for (site, place) in world.query::<(&BedSite, &Transform)>().iter() {
        sites.push(Site {
            number: site.number,
            place: *place,
            plots: Vec::new(),
            is_built: false,
        });
    }
    let mut plots = world.query::<(Entity, &Pot, &Transform)>().with::<&Plot>();
    let mut plots: Vec<_> = plots.iter().collect();
    plots.sort_by(|a, b| a.2.position.x.total_cmp(&b.2.position.x));
    for (entity, pot, place) in plots {
        let away = |site: &Site| site.place.position.distance(place.position);
        let nearest = sites.iter_mut().min_by(|a, b| away(a).total_cmp(&away(b)));
        if let Some(site) = nearest {
            site.plots.push(entity);
            site.is_built |= pot.soil;
        }
    }
    sites.sort_by_key(|site| site.number);
    sites
}

/// Shows the beds and the boards for new ones. A shop that has no beds that can be walked to gets them from
/// what its books say.
pub fn lay_out(world: &mut World, ctx: &mut Context, data: &Data, books: &mut Books) {
    let mut sites = sites(world);
    let mut left_over: Vec<_> = books
        .lift
        .take()
        .map(|cargo| cargo.plant)
        .into_iter()
        .collect();
    if sites.iter().all(|site| !site.is_built) {
        // It was saved before there was a farm.
        if books.beds.is_empty() {
            books.beds = data.farm.beds.clone();
        }
        for (bed, site) in books.beds.drain(..).zip(&mut sites) {
            site.is_built = true;
            let mut ready = bed.ready.into_iter();
            for plot in &site.plots {
                let _ = world.insert_one(*plot, planted(data, ready.next(), 1.0));
            }
            left_over.extend(ready);
            // What was still growing has the last place.
            if let Some(last) = site.plots.last()
                && bed.growth > 0.0
                && world
                    .get::<&Pot>(*last)
                    .is_ok_and(|pot| pot.plant.is_none())
            {
                let _ = world.insert_one(*last, planted(data, Some(bed.plant), bed.growth));
            }
        }
    }
    // Nothing gets lost: what has no place in a bed any more stands in the shop.
    for plant in left_over {
        let pot = Pot {
            is_farmed: true,
            ..planted(data, Some(plant), 1.0)
        };
        // It hangs in the air until `tidy` finds a place for it.
        ctx.spawn(world, "farm_pot", (pot, Transform::at(Vec3::NEG_Y)));
    }
    for site in &sites {
        let prefab = match site.is_built {
            true => "farm_bed",
            false => "bed_boards",
        };
        ctx.spawn(world, prefab, (site.place, Unsaved));
    }
}

/// A place in a bed.
fn planted(data: &Data, plant: Option<String>, growth: f32) -> Pot {
    let comfort = plant.as_deref().and_then(|id| data.plant(id));
    let comfort = comfort.map_or((0.0, 1.0), |plant| plant.comfort);
    Pot {
        soil: true,
        growth: if plant.is_some() { growth } else { 0.0 },
        plant,
        water: (comfort.0 + comfort.1) / 2.0,
        ..Default::default()
    }
}

impl PlantShop {
    /// Everything that is ready: in pots, in the keeper's hands and on the roof.
    fn stock(&self, world: &World) -> Supply {
        let mut plants = BTreeMap::<String, u32>::new();
        let mut add = |id: &str| *plants.entry(id.to_owned()).or_default() += 1;
        for (pot, child) in world.query::<(&Pot, Option<&ChildOf>)>().iter() {
            // What somebody carries out is sold.
            let is_here = child.is_none_or(|child| child.parent == self.view.grip);
            if let Some(id) = pot.plant.as_deref().filter(|_| pot.is_ready() && is_here) {
                add(id);
            }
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
            let (least, longest) = self.data.rules.mode.customer_every;
            let rush = 1.0 + (self.data.rules.rush - 1.0) * today.fame;
            self.books.door.next = ctx.random.range(least..longest) * rush;
            self.books.door.came += 1;
        }
    }

    /// Seconds until plants of a kind are ready, the soonest first. 0 for those that are.
    fn soon(&self, world: &World, plant: &Plant) -> Vec<f32> {
        let mut times = Vec::new();
        type Growing<'a> = (&'a Pot, Option<&'a ChildOf>, Option<&'a Plot>);
        for (pot, child, plot) in world.query::<Growing>().iter() {
            let is_here = child.is_none_or(|child| child.parent == self.view.grip);
            if is_here && pot.plant.as_ref() == Some(&plant.id) && !pot.is_dead() {
                let slower = match plant.likes(pot.light) {
                    _ if plot.is_some() => self.data.farm.slower,
                    true => 1.0,
                    false => 1.0 / self.data.rules.wrong_light,
                };
                times.push((1.0 - pot.growth) * plant.seconds * slower);
            }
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

    /// The finished plants on the roof, each kind once, and how many there are.
    pub fn on_roof(&self, world: &World) -> Vec<(&Plant, usize)> {
        let mut pots = world.query::<(&Pot, &Transform)>().without::<&ChildOf>();
        let ready = pots.iter().filter(|(pot, _)| pot.is_ready());
        let ready = ready.filter(|(_, place)| is_up(place.position));
        let ready: Vec<_> = ready.filter_map(|(pot, _)| pot.plant.as_ref()).collect();
        let count = |plant: &Plant| ready.iter().filter(|id| ***id == plant.id).count();
        let plants = self.data.plants.iter().map(|plant| (plant, count(plant)));
        plants.filter(|(_, count)| *count > 0).collect()
    }

    /// What the next bed costs.
    pub fn bed_price(&self, world: &World) -> Option<i32> {
        let built = sites(world).iter().filter(|site| site.is_built).count();
        let bought = built.saturating_sub(self.data.farm.beds.len());
        self.data.farm.bed_prices.get(bought).copied()
    }

    /// Whether a plant that suits somebody is ready in the shop: how well, and its name.
    pub fn in_shop_for(&self, world: &World, want: &Want) -> Option<(Match, &Plant)> {
        let mut pots = world.query::<(&Pot, &Transform)>().without::<&ChildOf>();
        let ready = pots.iter().filter(|(pot, _)| pot.is_ready());
        let ready = ready.filter(|(_, place)| !is_up(place.position));
        let plants = ready.filter_map(|(pot, _)| self.data.plant(pot.plant.as_deref()?));
        let suits = plants.map(|plant| (self.data.suits(want, plant), plant));
        let suits = suits.filter(|(suits, _)| *suits != Match::No);
        suits.max_by_key(|(suits, _)| *suits == Match::Good)
    }

    /// Plants on the roof that would please somebody, the best first.
    pub fn on_roof_for(&self, world: &World, want: &Want) -> Vec<(Match, &Plant)> {
        let plants = self.on_roof(world).into_iter();
        let mut suiting: Vec<_> = plants
            .map(|(plant, _)| (self.data.suits(want, plant), plant))
            .filter(|(suits, _)| *suits != Match::No)
            .collect();
        suiting.sort_by_key(|(suits, plant)| (*suits != Match::Good, -plant.price));
        suiting
    }

    /// Builds the bed that some boards are for.
    pub fn build_bed(&mut self, world: &mut World, ctx: &mut Context, boards: Entity) {
        let price = self.bed_price(world);
        let Some(price) = price.filter(|price| *price <= self.books.money) else {
            return;
        };
        let Ok(there) = world.get::<&Transform>(boards).map(|place| place.position) else {
            return;
        };
        let mut sites = sites(world).into_iter();
        let Some(site) = sites.find(|site| site.place.position.distance(there) < 0.1) else {
            return;
        };
        for plot in site.plots {
            let bare = Pot {
                soil: true,
                ..Default::default()
            };
            let _ = world.insert_one(plot, bare);
        }
        ctx.despawn(boards);
        ctx.spawn(world, "farm_bed", (site.place, Unsaved));
        self.pay(ctx, price);
        // Somebody may stand where it goes.
        self.rebuilt = true;
    }

    /// Waters everything that grows in the same bed as one plant.
    pub fn water_bed(&self, world: &World, plot: Entity) {
        let sites = sites(world);
        let bed = sites.iter().find(|site| site.plots.contains(&plot));
        for plot in bed.into_iter().flat_map(|site| &site.plots) {
            if let Ok(mut pot) = world.get::<&mut Pot>(*plot) {
                pot.water = 1.0;
            }
        }
    }

    /// Cuts a finished plant out of its bed. It is in a pot and in the keeper's hands then.
    pub fn harvest(&mut self, world: &World, ctx: &mut Context, plot: Entity) {
        let Ok(from) = world.get::<&Transform>(plot).map(|place| place.position) else {
            return;
        };
        let Ok(mut bed) = world.get::<&mut Pot>(plot) else {
            return;
        };
        let pot = Pot {
            is_farmed: true,
            ..planted(&self.data, bed.plant.take(), 1.0)
        };
        bed.growth = 0.0;
        self.arriving = pot.plant.clone();
        let parts = (self.view.held(What::Pot), pot, Held { from });
        let pot = ctx.spawn(world, "farm_pot", parts);
        self.hold(world, Hands::Pot(pot));
    }
}
