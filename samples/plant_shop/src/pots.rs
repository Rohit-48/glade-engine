//! Pots, and the plants that grow in them. The places in the beds on the roof are pots too, see `Plot`.

use engine::{color::Color, prelude::*};

use crate::{
    data::{Data, Light, Plant, Rules},
    farm::Plot,
};

pub const STAGES: u32 = 4;
const DRY: Vec3 = Vec3::new(1.45, 1.35, 1.25);
const WET: Vec3 = Vec3::new(0.72, 0.68, 0.7);
/// A pot that is closer to a spot than this stands on it.
const ON_SPOT: f32 = 0.15;
/// Colour of dead leaves.
const BROWN: Vec3 = Vec3::new(0.75, 0.5, 0.32);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pot {
    pub soil: bool,
    /// `Plant::id`.
    pub plant: Option<String>,
    /// From 0, a seed, to 1, ready to sell.
    pub growth: f32,
    /// From 0 to 1.
    pub water: f32,
    /// From 0, healthy, to 1, dead.
    pub wilt: f32,
    /// It comes from the farm on the roof or came with the shop, and its pot is sold with it for good.
    pub is_farmed: bool,
    /// Where it stands now.
    #[serde(skip)]
    pub light: Light,
    /// It is finished and only waits here for somebody who wants it, so it needs nothing.
    #[serde(skip)]
    pub rests: bool,
}

/// How a kind of pot is filled.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shape {
    /// How high the soil is.
    soil: f32,
    /// How large plants are in it.
    size: f32,
    /// The prefab of the soil.
    model: String,
}

impl Default for Shape {
    fn default() -> Self {
        Self {
            soil: 0.215,
            size: 1.0,
            model: "soil".into(),
        }
    }
}

/// Where something in the keeper's hands came from. A saved game puts it back there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Held {
    pub from: Vec3,
}

impl Pot {
    pub fn is_ready(&self) -> bool {
        self.plant.is_some() && self.growth >= 1.0 && self.wilt < 0.5
    }

    pub fn is_dead(&self) -> bool {
        self.plant.is_some() && self.wilt >= 1.0
    }

    /// Starts at 1. The last one is only reached by a plant that is ready.
    pub fn stage(&self) -> u32 {
        1 + (self.growth * (STAGES - 1) as f32) as u32
    }

    fn grow(&mut self, plant: &Plant, rules: &Rules, dt: f32) {
        if self.is_dead() {
            return;
        }
        if self.rests {
            self.wilt = (self.wilt - dt / rules.recover_seconds).max(0.0);
            return;
        }
        self.water = (self.water - plant.thirst / 60.0 * dt).max(0.0);
        let (least, most) = plant.comfort;
        if !rules.mode.can_drown {
            self.water = self.water.min(most);
        }
        if (least..=most).contains(&self.water) {
            self.wilt = (self.wilt - dt / rules.recover_seconds).max(0.0);
            // It has to get well before it goes on.
            if self.wilt == 0.0 {
                let speed = match plant.likes(self.light) {
                    true => 1.0,
                    false => rules.wrong_light,
                };
                self.growth = (self.growth + dt * speed / plant.seconds).min(1.0);
            }
        } else {
            self.wilt = (self.wilt + dt / rules.wilt_seconds).min(rules.mode.most_wilt);
        }
    }

    /// In a bed on the roof every light is right and nothing wilts. Plants only wait while the soil is dry.
    fn grow_in_bed(&mut self, plant: &Plant, data: &Data, dt: f32) {
        if self.water > 0.0 && self.growth < 1.0 {
            self.water = (self.water - dt / data.farm.dries).max(0.0);
            self.growth = (self.growth + dt / data.bed_seconds(plant)).min(1.0);
        }
    }

    fn sprinkle(
        &mut self,
        plant: &Plant,
        rules: &Rules,
        sprinklers: &[(Vec3, f32)],
        here: Vec3,
        dt: f32,
    ) {
        let middle = (plant.comfort.0 + plant.comfort.1) / 2.0;
        let near = |(place, reach): &(Vec3, f32)| apart(*place, here) < *reach;
        if self.water < middle && sprinklers.iter().any(near) {
            self.water = (self.water + rules.sprinkler * dt).min(middle);
        }
    }
}

/// A place where a pot can stand.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Spot {
    pub light: Light,
    pub kind: Kind,
}

/// What a place is for. New pots go to the first kind that has room.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub enum Kind {
    /// Where plants grow.
    #[default]
    Bench,
    /// Where pots are only in passing.
    Counter,
    /// Where finished plants wait.
    Shelf,
    Roof,
    /// In the lift.
    Cabin,
}

/// Makes places near it suit every plant.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GrowLamp {
    reach: f32,
}

/// Waters pots near it, but never too much.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sprinkler {
    reach: f32,
}

/// The objects that show what is in a pot.
#[derive(Default)]
pub struct Contents {
    soil: Option<Entity>,
    /// The name of its prefab comes first.
    plant: Option<(String, Entity)>,
}

type Growing<'a> = (
    &'a mut Pot,
    &'a Transform,
    Option<&'a ChildOf>,
    Option<&'a Plot>,
);

pub fn grow(world: &mut World, data: &Data, dt: f32) {
    let sprinklers = sprinklers(world);
    for (pot, place, carried, plot) in world.query_mut::<Growing>() {
        let Some(plant) = pot.plant.as_deref().and_then(|id| data.plant(id)) else {
            continue;
        };
        if plot.is_some() {
            pot.grow_in_bed(plant, data, dt);
            continue;
        }
        pot.grow(plant, &data.rules, dt);
        if carried.is_none() {
            pot.sprinkle(plant, &data.rules, &sprinklers, place.position, dt);
        }
    }
}

/// Where they are, and how far they reach.
fn sprinklers(world: &mut World) -> Vec<(Vec3, f32)> {
    let all = world.query_mut::<(&Sprinkler, &Transform)>().into_iter();
    all.map(|(sprinkler, place)| (place.position, sprinkler.reach))
        .collect()
}

/// Finds out what is different where each pot stands.
pub fn settle(world: &mut World) {
    let spots = lit_spots(world);
    for (pot, place) in world.query_mut::<(&mut Pot, &Transform)>() {
        let mut spots = spots.iter();
        let spot = spots.find(|(spot, ..)| spot.distance(place.position) < ON_SPOT);
        pot.light = spot.map_or(Light::Half, |(_, light, _)| *light);
        let waits = spot.is_some_and(|(.., kind)| *kind != Kind::Bench);
        pot.rests = waits && pot.is_ready();
    }
}

/// Lets everything grow while the shop is closed. Water isn't used up, but a plant that was left dry sleeps
/// as well.
pub fn rest(world: &mut World, data: &Data, dt: f32) {
    let sprinklers = sprinklers(world);
    for (pot, place, carried, plot) in world.query_mut::<Growing>() {
        if let Some(plant) = pot.plant.as_deref().and_then(|id| data.plant(id)) {
            if carried.is_none() && plot.is_none() {
                pot.sprinkle(plant, &data.rules, &sprinklers, place.position, dt);
            }
            let water = pot.water;
            if plot.is_some() {
                pot.grow_in_bed(plant, data, dt);
                pot.water = water;
            } else if water >= plant.comfort.0 {
                pot.grow(plant, &data.rules, dt);
                pot.water = water;
            }
        }
    }
}

/// Every place for a pot, its light and what it is for.
fn lit_spots(world: &mut World) -> Vec<(Vec3, Light, Kind)> {
    let mut lamps = Vec::new();
    for (lamp, place) in world.query_mut::<(&GrowLamp, &Transform)>() {
        lamps.push((place.position, lamp.reach));
    }
    let spots = world.query_mut::<(&Spot, &Transform)>().into_iter();
    spots
        .map(|(spot, place)| {
            let near = |lamp: &(Vec3, f32)| apart(lamp.0, place.position) < lamp.1;
            let light = match lamps.iter().any(near) {
                true => Light::Lamp,
                false => spot.light,
            };
            (place.position, light, spot.kind)
        })
        .collect()
}

/// Seen from above.
fn apart(a: Vec3, b: Vec3) -> f32 {
    (a - b).with_y(0.0).length()
}

/// Makes the models follow what is in the pots.
pub fn show(world: &mut World, ctx: &mut Context) {
    for entity in ctx.ready().to_vec() {
        if world.satisfies::<&Pot>(entity) {
            let _ = world.insert_one(entity, Contents::default());
        }
    }
    let usual = Shape::default();
    type Shown<'a> = (Entity, &'a Pot, &'a mut Contents, Option<&'a Shape>);
    for (entity, pot, contents, shape) in world.query::<Shown>().iter() {
        let shape = shape.unwrap_or(&usual);
        if pot.soil != contents.soil.is_some() {
            match contents.soil.take() {
                Some(soil) => ctx.despawn(soil),
                None => {
                    let place = Transform::at(Vec3::Y * shape.soil);
                    let parts = (ChildOf::new(entity, place), soil_tint(pot));
                    contents.soil = Some(ctx.spawn(world, &shape.model, parts));
                }
            }
        }
        let wanted = pot.plant.as_ref();
        let wanted = wanted.map(|plant| format!("{plant}_{}", pot.stage()));
        if wanted.as_ref() != contents.plant.as_ref().map(|(prefab, _)| prefab) {
            if let Some((_, old)) = contents.plant.take() {
                ctx.despawn(old);
            }
            contents.plant = wanted.map(|prefab| {
                let parts = (
                    ChildOf::new(entity, plant_place(pot, shape)),
                    plant_tint(pot),
                );
                let plant = ctx.spawn(world, &prefab, parts);
                (prefab, plant)
            });
        }
        // Those that have only just been asked for are not there yet, but look right already.
        if let Some(mut tint) = contents.soil.and_then(|e| world.get::<&mut Tint>(e).ok()) {
            *tint = soil_tint(pot);
        }
        if let Some((_, plant)) = contents.plant
            && let Ok(mut tint) = world.get::<&mut Tint>(plant)
            && let Ok(mut child) = world.get::<&mut ChildOf>(plant)
        {
            *tint = plant_tint(pot);
            child.place = plant_place(pot, shape);
        }
    }
}

fn soil_tint(pot: &Pot) -> Tint {
    Tint(Color(DRY.lerp(WET, pot.water).into()))
}

fn plant_tint(pot: &Pot) -> Tint {
    Tint(Color(Vec3::ONE.lerp(BROWN, pot.wilt).into()))
}

/// Plants get larger within each stage too, and hang their leaves when they wilt.
fn plant_place(pot: &Pot, shape: &Shape) -> Transform {
    let within = (pot.growth * (STAGES - 1) as f32).fract();
    let size = shape.size * (0.85 + 0.15 * if pot.growth < 1.0 { within } else { 1.0 });
    Transform {
        position: Vec3::Y * shape.soil,
        scale: Vec3::new(size, size * (1.0 - 0.45 * pot.wilt), size),
        ..Default::default()
    }
}

/// Where a new pot goes: the free place furthest to the left on a bench, and only then somewhere else.
pub fn place_for_new(world: &World) -> Option<Vec3> {
    let kind = |spot| {
        world
            .get::<&Spot>(spot)
            .map_or(Kind::Cabin, |spot| spot.kind)
    };
    let spots = free_spots(world).into_iter();
    let spots = spots.map(|(entity, place)| (kind(entity), place));
    let first = spots.min_by(|a, b| a.0.cmp(&b.0).then(a.1.x.total_cmp(&b.1.x)));
    first.map(|(_, place)| place)
}

/// Puts every pot that hangs in the air on a free place, as near as possible to where it came from. That
/// happens when the scene is loaded again while somebody holds one.
pub fn tidy(world: &mut World) {
    let mut spots = Vec::new();
    for (_, place) in world.query_mut::<(&Spot, &Transform)>() {
        spots.push(place.position);
    }
    let is_spot = |place: Vec3| spots.iter().any(|s| s.distance(place) < ON_SPOT);
    let mut pots = world
        .query::<(Entity, &Pot, &Transform, Option<&Held>)>()
        .without::<&ChildOf>()
        .without::<&Plot>();
    let lost: Vec<_> = pots
        .iter()
        .filter(|(.., place, held)| held.is_some() || !is_spot(place.position))
        .map(|(entity, .., held)| (entity, held.map(|held| held.from)))
        .collect();
    drop(pots);
    for (pot, from) in lost {
        // Its own place in the air must not count as taken.
        let _ = world.remove_one::<Held>(pot);
        let nearest = |from: Vec3| {
            let free = free_spots(world).into_iter().map(|(_, spot)| spot);
            free.min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))
        };
        let spot = match from {
            Some(from) => nearest(from),
            None => place_for_new(world),
        };
        if let Some(spot) = spot {
            let _ = world.insert_one(pot, Transform::at(spot));
        }
    }
}

/// The shop's own pots, and how many there is room for. A sold plant takes its pot along, but there is
/// always room for the one that comes back.
pub fn room(world: &World) -> (usize, usize) {
    let mut pots = world.query::<&Pot>().without::<&Plot>();
    let pots = pots.iter().filter(|pot| !pot.is_farmed).count();
    let mut spots = world.query::<&Spot>();
    let spots = spots.iter().filter(|spot| spot.kind == Kind::Bench).count();
    (pots, spots)
}

/// Whether one more pot can come from the roof. Every pot has its place then, wherever others stand.
pub fn has_room(world: &World) -> bool {
    let pots = world.query::<&Pot>().without::<&Plot>().iter().count();
    pots < world.query::<&Spot>().iter().count()
}

/// Where a pot could be put down.
pub fn free_spots(world: &World) -> Vec<(Entity, Vec3)> {
    let mut pots = world.query::<(&Pot, &Transform)>().without::<&ChildOf>();
    let taken: Vec<_> = pots.iter().map(|(_, place)| place.position).collect();
    let mut spots = world.query::<(Entity, &Spot, &Transform)>();
    let spots = spots.iter().map(|(spot, _, place)| (spot, place.position));
    spots
        .filter(|(_, spot)| taken.iter().all(|pot| pot.distance(*spot) > ON_SPOT))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Mode;

    /// How a pot does after some seconds, with water added whenever it falls below `refill`.
    fn after(seconds: f32, start: f32, refill: f32) -> Pot {
        let data = Data::load(Mode::Classic).unwrap();
        let fern = data.plant("moon_fern").unwrap();
        let mut pot = Pot {
            soil: true,
            plant: Some(fern.id.clone()),
            water: start,
            ..Default::default()
        };
        for _ in 0..(seconds * 60.0) as u32 {
            if pot.water < refill {
                pot.water += data.rules.watering;
            }
            pot.grow(fern, &data.rules, 1.0 / 60.0);
        }
        pot
    }

    #[test]
    fn a_cared_for_plant_goes_through_all_stages_and_a_neglected_one_dies() {
        for (seconds, stage) in [(1.0, 1), (31.0, 2), (61.0, 3), (88.0, 3), (91.0, 4)] {
            let pot = after(seconds, 0.5, 0.3);
            assert_eq!((pot.stage(), pot.wilt), (stage, 0.0), "{seconds} s");
            assert_eq!(pot.is_ready(), stage == 4);
        }
        let dry = after(60.0, 0.1, 0.0);
        assert!(dry.is_dead() && !dry.is_ready());
        let drowned = after(5.0, 1.0, 0.0);
        assert!(drowned.wilt > 0.0 && drowned.growth == 0.0);
        // It gets well once the water has gone down.
        let recovered = after(40.0, 1.0, 0.0);
        assert!(recovered.wilt == 0.0 && recovered.growth > 0.0);
    }

    #[test]
    fn a_bed_waits_for_water_and_a_shelf_needs_none() {
        let data = Data::load(Mode::Classic).unwrap();
        let fern = data.plant("moon_fern").unwrap();
        let mut pot = Pot {
            soil: true,
            plant: Some(fern.id.clone()),
            ..Default::default()
        };
        let wait = |pot: &mut Pot, seconds: f32| {
            for _ in 0..(seconds * 10.0) as u32 {
                pot.grow_in_bed(fern, &data, 0.1);
            }
        };
        wait(&mut pot, 1000.0);
        assert_eq!((pot.growth, pot.wilt), (0.0, 0.0));
        // One watering is enough for a fern.
        pot.water = 1.0;
        wait(&mut pot, 90.0);
        assert!((pot.growth - 0.5).abs() < 0.01, "{}", pot.growth);
        wait(&mut pot, 91.0);
        assert!(pot.is_ready());
        let water = pot.water;
        assert!(water > 0.5);
        wait(&mut pot, 1000.0);
        assert_eq!(pot.water, water, "a finished one needs none");

        (pot.water, pot.wilt, pot.rests) = (0.0, 0.2, true);
        pot.grow(fern, &data.rules, 100.0);
        assert_eq!((pot.wilt, pot.is_ready()), (0.0, true));
    }

    #[test]
    fn plants_grow_slowly_in_the_wrong_light() {
        let data = Data::load(Mode::Classic).unwrap();
        let fern = data.plant("moon_fern").unwrap();
        let grown = |light| {
            let mut pot = Pot {
                soil: true,
                plant: Some(fern.id.clone()),
                water: 0.6,
                light,
                ..Default::default()
            };
            pot.grow(fern, &data.rules, 1.0);
            pot.growth
        };
        let good = grown(Light::Shade);
        assert_eq!(grown(Light::Half), good);
        assert_eq!(grown(Light::Lamp), good);
        assert!((grown(Light::Sun) - good * data.rules.wrong_light).abs() < 1e-6);
    }
}
