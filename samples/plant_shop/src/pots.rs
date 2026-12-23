//! Pots, and the plants that grow in them.

use engine::{Start, color::Color, prelude::*};

use crate::data::{Data, Light, Plant, Rules};

pub const STAGES: u32 = 4;
/// Height of the soil in a pot.
pub const SOIL: Vec3 = Vec3::new(0.0, 0.215, 0.0);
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
    /// It comes from the farm on the roof, with its pot.
    pub is_farmed: bool,
    /// Where it stands now.
    #[serde(skip)]
    pub light: Light,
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
}

impl Pot {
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
    /// On the counter, where pots are only in passing.
    pub counter: bool,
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

pub fn grow(world: &mut World, data: &Data, dt: f32) {
    let lights = lights(world);
    let sprinklers = sprinklers(world);
    for (pot, place, carried) in world.query_mut::<(&mut Pot, &Transform, Option<&ChildOf>)>() {
        pot.light = light_at(&lights, place.position);
        let Some(plant) = pot.plant.as_deref().and_then(|id| data.plant(id)) else {
            continue;
        };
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

fn light_at(lights: &[(Vec3, Light)], here: Vec3) -> Light {
    let light = lights
        .iter()
        .find(|(spot, _)| spot.distance(here) < ON_SPOT);
    light.map_or(Light::Half, |(_, light)| *light)
}

/// Lets everything grow while the shop is closed. Water isn't used up, but a plant that was left dry sleeps
/// as well.
pub fn rest(world: &mut World, data: &Data, dt: f32) {
    let sprinklers = sprinklers(world);
    let lights = lights(world);
    for (pot, place, carried) in world.query_mut::<(&mut Pot, &Transform, Option<&ChildOf>)>() {
        pot.light = light_at(&lights, place.position);
        if let Some(plant) = pot.plant.as_deref().and_then(|id| data.plant(id)) {
            if carried.is_none() {
                pot.sprinkle(plant, &data.rules, &sprinklers, place.position, dt);
            }
            let water = pot.water;
            if water >= plant.comfort.0 {
                pot.grow(plant, &data.rules, dt);
                pot.water = water;
            }
        }
    }
}

/// Every place for a pot and its light.
fn lights(world: &mut World) -> Vec<(Vec3, Light)> {
    let mut lamps = Vec::new();
    for (lamp, place) in world.query_mut::<(&GrowLamp, &Transform)>() {
        lamps.push((place.position, lamp.reach));
    }
    let spots = world.query_mut::<(&Spot, &Start)>().into_iter();
    spots
        .map(|(spot, Start(place))| {
            let near = |lamp: &(Vec3, f32)| apart(lamp.0, place.position) < lamp.1;
            let light = match lamps.iter().any(near) {
                true => Light::Lamp,
                false => spot.light,
            };
            (place.position, light)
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
    for (entity, pot, contents) in world.query::<(Entity, &Pot, &mut Contents)>().iter() {
        if pot.soil != contents.soil.is_some() {
            match contents.soil.take() {
                Some(soil) => ctx.despawn(soil),
                None => {
                    let parts = (ChildOf::new(entity, Transform::at(SOIL)), soil_tint(pot));
                    contents.soil = Some(ctx.spawn(world, "soil", parts));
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
                let parts = (ChildOf::new(entity, plant_place(pot)), plant_tint(pot));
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
            child.place = plant_place(pot);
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
fn plant_place(pot: &Pot) -> Transform {
    let within = (pot.growth * (STAGES - 1) as f32).fract();
    let size = 0.85 + 0.15 * if pot.growth < 1.0 { within } else { 1.0 };
    Transform {
        position: SOIL,
        scale: Vec3::new(size, size * (1.0 - 0.45 * pot.wilt), size),
        ..Default::default()
    }
}

/// Where a new pot goes: the free place furthest to the left, and only then on the counter.
pub fn place_for_new(world: &World) -> Option<Vec3> {
    let on_counter = |spot| world.get::<&Spot>(spot).is_ok_and(|spot| spot.counter);
    let spots = free_spots(world).into_iter();
    let spots = spots.map(|(entity, place)| (on_counter(entity), place));
    let first = spots.min_by(|a, b| a.0.cmp(&b.0).then(a.1.x.total_cmp(&b.1.x)));
    first.map(|(_, place)| place)
}

/// Puts every pot that hangs in the air on a free place, if possible where it came from. That happens
/// when the scene is loaded again while somebody holds one.
pub fn tidy(world: &mut World) {
    let mut spots = Vec::new();
    for (_, start) in world.query_mut::<(&Spot, &Start)>() {
        spots.push(start.0.position);
    }
    let is_spot = |place: Vec3| spots.iter().any(|s| s.distance(place) < ON_SPOT);
    let mut pots = world
        .query::<(Entity, &Pot, &Transform, Option<&Held>)>()
        .without::<&ChildOf>();
    let lost: Vec<_> = pots
        .iter()
        .filter(|(.., place, held)| held.is_some() || !is_spot(place.position))
        .map(|(entity, .., held)| (entity, held.map(|held| held.from)))
        .collect();
    drop(pots);
    for (pot, from) in lost {
        // Its own place in the air must not count as taken.
        let _ = world.remove_one::<Held>(pot);
        let is_free = |from: &Vec3| {
            let mut free = free_spots(world).into_iter();
            free.any(|(_, spot)| spot.distance(*from) < ON_SPOT)
        };
        if let Some(spot) = from.filter(is_free).or_else(|| place_for_new(world)) {
            let _ = world.insert_one(pot, Transform::at(spot));
        }
    }
}

/// Pots in the shop, and how many there is room for. A sold plant takes its pot along, but there is
/// always room for the one that comes back.
pub fn room(world: &World) -> (usize, usize) {
    let pots = world.query::<&Pot>().iter().count();
    let spots = world.query::<&Spot>().iter().filter(|s| !s.counter).count();
    (pots, spots)
}

/// Where a pot could be put down.
pub fn free_spots(world: &World) -> Vec<(Entity, Vec3)> {
    let mut pots = world.query::<(&Pot, &Transform)>().without::<&ChildOf>();
    let taken: Vec<_> = pots.iter().map(|(_, place)| place.position).collect();
    let mut spots = world.query::<(Entity, &Spot, &Start)>();
    let spots = spots
        .iter()
        .map(|(spot, _, start)| (spot, start.0.position));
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
