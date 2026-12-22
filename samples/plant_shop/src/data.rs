//! What can be changed without writing Rust: plants and the rules of the shop, from `assets/data`.

use engine::{prelude::*, read_asset};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plant {
    /// Its prefabs are called like this, with the growth stage at the end.
    pub id: String,
    pub name: String,
    pub seed_price: u32,
    pub price: u32,
    /// Until it is fully grown.
    pub seconds: f32,
    /// Share of a full pot of water that it uses up in a minute.
    pub thirst: f32,
    /// The water that it likes, from 0 to 1.
    pub comfort: (f32, f32),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub start_money: u32,
    pub watering: f32,
    pub wilt_seconds: f32,
    pub recover_seconds: f32,
    pub first_customer: f32,
    pub customer_every: (f32, f32),
    pub most_customers: usize,
    /// Prefabs.
    pub customers: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Data {
    pub plants: Vec<Plant>,
    pub rules: Rules,
}

impl Data {
    pub fn load() -> Result<Self> {
        Ok(Self {
            plants: read_asset("data/plants.ron")?,
            rules: read_asset("data/shop.ron")?,
        })
    }

    pub fn plant(&self, id: &str) -> Option<&Plant> {
        self.plants.iter().find(|plant| plant.id == id)
    }
}
