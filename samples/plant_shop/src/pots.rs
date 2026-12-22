//! Pots, and the plants that grow in them.

use engine::{Start, color::Color, prelude::*};

use crate::data::{Data, Plant, Rules};

pub const STAGES: u32 = 4;
/// Height of the soil in a pot.
const SOIL: Vec3 = Vec3::new(0.0, 0.215, 0.0);
const DRY: Vec3 = Vec3::new(1.45, 1.35, 1.25);
const WET: Vec3 = Vec3::new(0.72, 0.68, 0.7);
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
        if (least..=most).contains(&self.water) {
            self.wilt = (self.wilt - dt / rules.recover_seconds).max(0.0);
            // It has to get well before it goes on.
            if self.wilt == 0.0 {
                self.growth = (self.growth + dt / plant.seconds).min(1.0);
            }
        } else {
            self.wilt = (self.wilt + dt / rules.wilt_seconds).min(1.0);
        }
    }
}

/// A place where a pot can stand.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Spot {}

/// The objects that show what is in a pot.
#[derive(Default)]
pub struct Contents {
    soil: Option<Entity>,
    /// The name of its prefab comes first.
    plant: Option<(String, Entity)>,
}

pub fn grow(world: &mut World, data: &Data, dt: f32) {
    for pot in world.query_mut::<&mut Pot>() {
        if let Some(plant) = pot.plant.as_deref().and_then(|id| data.plant(id)) {
            pot.grow(plant, &data.rules, dt);
        }
    }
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

/// Where a pot could be put down.
pub fn free_spots(world: &World) -> Vec<(Entity, Vec3)> {
    let mut pots = world.query::<(&Pot, &Transform)>().without::<&ChildOf>();
    let taken: Vec<_> = pots.iter().map(|(_, place)| place.position).collect();
    let mut spots = world.query::<(Entity, &Spot, &Start)>();
    let spots = spots
        .iter()
        .map(|(spot, _, start)| (spot, start.0.position));
    spots
        .filter(|(_, spot)| taken.iter().all(|pot| pot.distance(*spot) > 0.15))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How a pot does after some seconds, with water added whenever it falls below `refill`.
    fn after(seconds: f32, start: f32, refill: f32) -> Pot {
        let data = Data::load().unwrap();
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
    fn every_plant_in_the_data_makes_sense() {
        let data = Data::load().unwrap();
        for plant in &data.plants {
            let (least, most) = plant.comfort;
            assert!(plant.price > plant.seed_price, "{}", plant.id);
            assert!(0.0 <= least && least < most && most <= 1.0, "{}", plant.id);
            // One watering of a plant that is just thirsty is never too much.
            assert!(least + data.rules.watering <= most + 0.01, "{}", plant.id);
        }
    }
}
