//! What can be changed without writing Rust: plants, customers, upgrades and the rules of the shop, from
//! `assets/data`.

use std::collections::BTreeMap;

use anyhow::Context as _;
use engine::{prelude::*, read_asset};

use crate::{
    customers::{Match, Want},
    farm::Bed,
    weather::Climate,
};

/// The two ways to play.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Mode {
    /// No hurry and nothing to lose.
    Cosy,
    /// With rent, patience, and plants that die. Games saved before there were modes are like this.
    #[default]
    Classic,
}

/// How much light a place gets.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Light {
    Shade,
    #[default]
    Half,
    Sun,
    /// Under a grow lamp, which suits every plant.
    Lamp,
}

impl Light {
    pub fn name(self) -> &'static str {
        match self {
            Self::Shade => "shade",
            Self::Half => "half shade",
            Self::Sun => "sun",
            Self::Lamp => "grow lamp",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plant {
    /// Its prefabs are called like this, with the growth stage at the end.
    pub id: String,
    pub name: String,
    pub seed_price: i32,
    pub price: i32,
    /// Until it is fully grown.
    pub seconds: f32,
    /// Share of a full pot of water that it uses up in a minute.
    pub thirst: f32,
    /// The water that it likes, from 0 to 1.
    pub comfort: (f32, f32),
    /// The light that it likes.
    pub light: Vec<Light>,
    /// What customers can ask for.
    pub traits: Vec<String>,
    pub from_day: u32,
}

impl Plant {
    pub fn likes(&self, light: Light) -> bool {
        light == Light::Lamp || self.light.contains(&light)
    }

    /// Such as "shade or half shade".
    pub fn light_words(&self) -> String {
        let names: Vec<_> = self.light.iter().map(|light| light.name()).collect();
        names.join(" or ")
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kind {
    pub name: String,
    /// Prefabs.
    pub looks: Vec<String>,
    pub size: f32,
    pub often: f32,
    pub patience: (f32, f32),
    pub pays: (f32, f32),
    pub hints: f32,
    pub from_day: u32,
}

/// A wish that several plants can fulfil.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hint {
    pub text: String,
    pub traits: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Customers {
    pub kinds: Vec<Kind>,
    pub hints: Vec<Hint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub enum Adds {
    Pot,
    /// Whatever waits for it in the layout, see `ForSale`.
    Things,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Upgrade {
    pub id: String,
    pub name: String,
    pub text: String,
    pub price: i32,
    pub adds: Adds,
}

/// How many stars are gained or lost.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reputation {
    pub sale: f32,
    pub neutral_price: f32,
    pub poor_match: f32,
    pub declined: f32,
    pub left: f32,
    pub broken_promise: f32,
}

/// What is different between the modes. Explained in `shop.ron`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModeRules {
    pub hour_seconds: f32,
    pub day_lengths: BTreeMap<String, f32>,
    pub night_growth: f32,
    pub customer_every: (f32, f32),
    pub customers_leave: bool,
    pub any_order: bool,
    pub stars_fall: bool,
    pub rent: i32,
    pub rent_rise: i32,
    pub most_wilt: f32,
    pub can_drown: bool,
    pub gift: Option<String>,
    pub farm_stars: f32,
    pub slip_days: Option<u32>,
    pub frames: u32,
}

/// Explained in `shop.ron`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    modes: BTreeMap<Mode, ModeRules>,
    /// Those of the mode that is played.
    #[serde(skip)]
    pub mode: ModeRules,
    pub save_every: f32,
    pub wakes: f32,
    pub opens: f32,
    pub closes: f32,
    pub start_money: i32,
    pub start_seeds: BTreeMap<String, u32>,
    pub start_reputation: f32,
    pub goal: f32,
    pub reputation: Reputation,
    pub prices: Vec<(String, f32)>,
    pub tip: f32,
    pub poor_match_pays: f32,
    pub refusal: f32,
    pub watering: f32,
    pub sprinkler: f32,
    pub wilt_seconds: f32,
    pub recover_seconds: f32,
    pub wrong_light: f32,
    pub express: f32,
    pub first_customer: f32,
    pub first_wish: String,
    pub first_patience: f32,
    pub rush: f32,
    pub looks_around: (f32, f32),
    pub most_customers: usize,
    pub favour_ready: f32,
}

impl Rules {
    pub fn rent_on(&self, day: u32) -> i32 {
        self.mode.rent + self.mode.rent_rise * (day as i32 - 1)
    }

    /// The lowest price that can be asked for, as a share of the usual one.
    pub fn lowest_price(&self) -> f32 {
        self.prices.iter().map(|p| p.1).fold(f32::MAX, f32::min)
    }

    /// The stars that a sale brings. `share` is the price compared to the usual one.
    pub fn stars_for(&self, share: f32, is_good_match: bool) -> f32 {
        let rules = &self.reputation;
        // 1 at the usual price, 0 at the neutral one, and on along the same line.
        let fairness = (rules.neutral_price - share) / (rules.neutral_price - 1.0);
        let poor = if is_good_match { 0.0 } else { rules.poor_match };
        rules.sale * fairness + poor
    }
}

/// Explained in `farm.ron`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FarmRules {
    pub beds: Vec<Bed>,
    pub bed_prices: Vec<i32>,
    pub slower: f32,
    pub dries: f32,
    pub price: f32,
    pub slips: usize,
    pub promise_pays: f32,
    pub back_every: f32,
    pub liked: usize,
    pub liked_more: f32,
}

#[derive(Debug, Clone)]
pub struct Data {
    pub plants: Vec<Plant>,
    pub customers: Customers,
    pub upgrades: Vec<Upgrade>,
    pub rules: Rules,
    pub farm: FarmRules,
    pub weather: Climate,
}

impl Data {
    pub fn load(mode: Mode) -> Result<Self> {
        let mut rules: Rules = read_asset("data/shop.ron")?;
        let own = rules.modes.get(&mode).cloned();
        rules.mode = own.with_context(|| format!("shop.ron has no mode {mode:?}"))?;
        Ok(Self {
            plants: read_asset("data/plants.ron")?,
            customers: read_asset("data/customers.ron")?,
            upgrades: read_asset("data/upgrades.ron")?,
            rules,
            farm: read_asset("data/farm.ron")?,
            weather: read_asset("data/weather.ron")?,
        })
    }

    pub fn plant(&self, id: &str) -> Option<&Plant> {
        self.plants.iter().find(|plant| plant.id == id)
    }

    /// The plants that are known on a day.
    pub fn plants_on(&self, day: u32) -> impl Iterator<Item = &Plant> {
        self.plants.iter().filter(move |p| p.from_day <= day)
    }

    /// How well a plant would please somebody. Whoever names a plant also takes one that has something in
    /// common with it, but that is not a good match.
    pub fn suits(&self, want: &Want, plant: &Plant) -> Match {
        let is_similar = |id: &str| {
            let named = self.plant(id).map(|named| &named.traits);
            named.is_some_and(|named| named.iter().any(|t| plant.traits.contains(t)))
        };
        match (want.fits(plant), want) {
            (Match::No, Want::Plant(id)) if is_similar(id) => Match::Poor,
            (fits, _) => fits,
        }
    }

    /// Seconds that a plant needs in a bed on the roof, as long as it has water.
    pub fn bed_seconds(&self, plant: &Plant) -> f32 {
        plant.seconds * self.farm.slower
    }

    /// The usual price of a plant from the roof.
    pub fn farm_price(&self, plant: &Plant) -> f32 {
        plant.price as f32 * self.farm.price
    }

    /// What a seed costs in the middle of the day.
    pub fn express_price(&self, plant: &Plant) -> i32 {
        (plant.seed_price as f32 * self.rules.express).ceil() as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_plant_in_the_data_makes_sense() {
        let data = Data::load(Mode::Classic).unwrap();
        assert_eq!(data.plants.len(), 6);
        for plant in &data.plants {
            let (least, most) = plant.comfort;
            let id = &plant.id;
            assert!(plant.price > data.express_price(plant), "{id}");
            assert!(0.0 <= least && least < most && most <= 1.0, "{id}");
            // One watering of a plant that is just thirsty is never too much.
            assert!(least + data.rules.watering <= most + 0.01, "{id}");
            assert!(!plant.light.is_empty(), "{id}");
        }
        let gifts = data.rules.modes.values().filter_map(|m| m.gift.as_ref());
        for id in data.rules.start_seeds.keys().chain(gifts) {
            assert!(data.plant(id).is_some(), "{id}");
        }
    }

    #[test]
    fn every_wish_can_be_fulfilled() {
        let data = Data::load(Mode::Classic).unwrap();
        for hint in &data.customers.hints {
            let wish = Want::Hint(hint.clone());
            let good = data.plants.iter().filter(|p| wish.fits(p) == Match::Good);
            assert!(good.count() > 0, "{}", hint.text);
        }
        for kind in &data.customers.kinds {
            // Everybody can be made happy with the lowest price.
            let lowest = data.rules.prices.iter().map(|p| p.1).fold(9.0, f32::min);
            assert!(kind.pays.0 >= lowest, "{}", kind.name);
        }
    }

    /// The farm is there for emergencies. Growing by hand has to stay worth it for every plant.
    #[test]
    fn a_pot_earns_more_than_a_bed() {
        let data = Data::load(Mode::Cosy).unwrap();
        for plant in &data.plants {
            let by_hand = (plant.price - plant.seed_price) as f32;
            let from_farm = data.farm_price(plant).round();
            assert!(by_hand >= 1.15 * from_farm, "{}", plant.id);
            let minutes = (plant.seconds / 60.0, data.bed_seconds(plant) / 60.0);
            let (hand, farm) = (by_hand / minutes.0, from_farm / minutes.1);
            println!(
                "{}: {hand:.1} a minute by hand, {farm:.1} in a bed",
                plant.name
            );
            assert!(hand >= 2.0 * farm, "{}", plant.id);
        }
    }

    /// Whoever names a plant can be helped with one of the two that grow on the roof from the start.
    #[test]
    fn the_first_beds_have_something_for_every_named_plant() {
        let data = Data::load(Mode::Cosy).unwrap();
        for plant in &data.plants {
            let want = Want::Plant(plant.id.clone());
            let helps = |bed: &Bed| data.suits(&want, data.plant(&bed.plant).unwrap()) != Match::No;
            assert!(data.farm.beds.iter().any(helps), "{}", plant.id);
            assert_eq!(data.suits(&want, plant), Match::Good);
        }
        let (fern, lily) = (
            data.plant("moon_fern").unwrap(),
            Want::Plant("comet_lily".into()),
        );
        assert_eq!(data.suits(&lily, fern), Match::No);
    }

    #[test]
    fn low_prices_and_good_matches_bring_stars() {
        let rules = Data::load(Mode::Classic).unwrap().rules;
        let stars = |share| rules.stars_for(share, true);
        assert!(stars(0.8) > stars(1.0) && stars(1.0) > 0.0);
        assert!(stars(1.25).abs() < 1e-6 && stars(1.6) < 0.0);
        assert!(rules.stars_for(1.0, false) < stars(1.0));
    }
}
