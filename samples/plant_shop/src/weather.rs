//! Which weather there is, and what it does to the shop. How it looks is up to the engine.

use engine::{prelude::*, random::Random};

use crate::{PlantShop, cabin, farm::Plot, pots::Pot};

/// Names in `audio.ron`.
pub const RAIN: &str = "rain";
pub const WIND: &str = "wind";
/// What can be chosen in the settings.
pub const STRENGTHS: [&str; 3] = ["Normal", "Gentle", "Always sunny"];
pub const CLOUD_CHOICES: [&str; 3] = ["With shadows", "Without shadows", "None"];
/// It doesn't rain from a sky with fewer clouds than this.
const RAIN_CLOUDS: f32 = 0.6;

/// Explained in `weather.ron`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Climate {
    first: f32,
    changes_in: f32,
    waters: f32,
    inside: f32,
    kinds: Vec<Kind>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Kind {
    name: String,
    often: f32,
    seconds: (f32, f32),
    hours: Option<(f32, f32)>,
    clouds: f32,
    rain: f32,
    wind: f32,
    mist: f32,
}

impl Kind {
    fn comes_at(&self, hour: f32) -> bool {
        self.hours
            .is_none_or(|(from, to)| (from..to).contains(&hour))
    }
}

/// The weather as a saved game remembers it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sky {
    /// `Kind::name`. Empty until there has been any.
    pub kind: String,
    /// Seconds until the next one.
    left: f32,
    /// How many there have been, and a number that is different in each game. Together they decide what comes
    /// next, so loading a game again doesn't change it.
    count: u32,
    seed: u32,
    /// What there is now. It follows `kind` slowly.
    clouds: f32,
    rain: f32,
    wind: f32,
    mist: f32,
}

impl Sky {
    /// Gives a new game its first weather, and one from before there was any too.
    pub fn begin(&mut self, climate: &Climate, hour: f32, random: &mut Random) {
        if !self.kind.is_empty() {
            return;
        }
        self.seed = (random.unit() * 1e6) as u32;
        if let Some(first) = climate.kinds.iter().find(|kind| kind.comes_at(hour)) {
            self.kind.clone_from(&first.name);
            self.left = climate.first;
            self.arrive(first);
        }
    }

    /// Nobody has seen how the weather changed at night.
    pub fn new_day(&mut self, climate: &Climate, hour: f32) {
        self.change(climate, hour);
        if let Some(kind) = climate.kinds.iter().find(|kind| kind.name == self.kind) {
            self.arrive(kind);
        }
    }

    fn arrive(&mut self, kind: &Kind) {
        (self.clouds, self.rain) = (kind.clouds, kind.rain);
        (self.wind, self.mist) = (kind.wind, kind.mist);
    }

    /// The next one is never the same again.
    fn change(&mut self, climate: &Climate, hour: f32) {
        self.count += 1;
        let mut random = Random::new(u64::from(self.seed) << 32 | u64::from(self.count));
        let often = |kind: &Kind| match kind.name != self.kind && kind.comes_at(hour) {
            true => kind.often,
            false => 0.0,
        };
        if let Some(next) = random.weighted(&climate.kinds, often) {
            self.left = random.range(next.seconds.0..next.seconds.1);
            self.kind.clone_from(&next.name);
        }
    }

    fn step(&mut self, climate: &Climate, hour: f32, dt: f32) {
        self.left -= dt;
        let find = |name: &str| climate.kinds.iter().find(|kind| kind.name == name);
        if self.left <= 0.0 || find(&self.kind).is_none_or(|kind| !kind.comes_at(hour)) {
            self.change(climate, hour);
        }
        let Some(kind) = find(&self.kind) else {
            return;
        };
        let most = dt / climate.changes_in.max(0.1);
        let follow = |now: &mut f32, goal: f32| *now += (goal - *now).clamp(-most, most);
        // Clouds come first, and leave last.
        let needed = match self.rain > 0.0 {
            true => RAIN_CLOUDS + (1.0 - RAIN_CLOUDS) * self.rain,
            false => 0.0,
        };
        follow(&mut self.clouds, kind.clouds.max(needed));
        let possible = (self.clouds - RAIN_CLOUDS) / (1.0 - RAIN_CLOUDS);
        follow(&mut self.rain, kind.rain.min(possible.max(0.0)));
        follow(&mut self.wind, kind.wind);
        follow(&mut self.mist, kind.mist);
    }
}

/// How much of the weather the player wants to see.
#[derive(Debug, Clone, Copy)]
pub struct Taste {
    strength: f32,
    clouds: &'static str,
}

impl Default for Taste {
    fn default() -> Self {
        Self::chosen(CLOUD_CHOICES[0], STRENGTHS[0])
    }
}

impl Taste {
    pub fn chosen(clouds: &'static str, strength: &str) -> Self {
        let strength = match strength {
            "Gentle" => 0.5,
            "Always sunny" => 0.0,
            _ => 1.0,
        };
        Self { strength, clouds }
    }
}

impl PlantShop {
    /// The weather that the player sees.
    fn weather(&self) -> Weather {
        let (sky, taste) = (&self.books.sky, &self.taste);
        // Rain needs its clouds, but half of them are enough for a gentle one.
        Weather {
            clouds: sky.clouds * taste.strength.sqrt(),
            rain: sky.rain * taste.strength,
            wind: sky.wind * taste.strength,
            mist: sky.mist * taste.strength,
            no_clouds: taste.clouds == "None",
            no_cloud_shadows: taste.clouds == "Without shadows",
        }
    }

    /// Lets the weather go on, and the rain water the beds on the roof.
    pub fn run_weather(&mut self, world: &mut World, dt: f32) {
        let climate = &self.data.weather;
        self.books.sky.step(climate, self.books.hour, dt);
        let water = self.weather().rain * climate.waters * dt;
        if water > 0.0 {
            for (pot, _) in world.query_mut::<(&mut Pot, &Plot)>() {
                pot.water = (pot.water + water).min(1.0).max(pot.water);
            }
        }
    }

    /// Hands the weather over to the engine, with its sounds.
    pub fn show_weather(&self, world: &World, ctx: &mut Context) {
        ctx.weather = self.weather();
        let ears = world.get::<&Transform>(self.keeper);
        let loud = match ears.is_ok_and(|place| cabin::is_up(place.position)) {
            true => 1.0,
            false => self.data.weather.inside,
        };
        ctx.set_loudness(RAIN, ctx.weather.rain * loud);
        ctx.set_loudness(WIND, ctx.weather.wind * loud);
    }

    /// For trying things out: this weather is there at once and stays for long.
    pub fn set_weather(&mut self, name: &str) {
        let kinds = &self.data.weather.kinds;
        let kind = kinds.iter().find(|kind| kind.name == name);
        let kind = kind.unwrap_or_else(|| panic!("weather.ron has no {name}"));
        let sky = &mut self.books.sky;
        sky.kind.clone_from(&kind.name);
        sky.left = f32::INFINITY;
        sky.arrive(kind);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Data, Mode};

    fn climate() -> Climate {
        Data::load(Mode::Cosy).unwrap().weather
    }

    #[test]
    fn a_new_game_is_sunny_and_weather_changes_slowly() {
        let climate = climate();
        let mut sky = Sky::default();
        sky.begin(&climate, 7.5, &mut Random::new(1));
        assert_eq!((sky.kind.as_str(), sky.clouds), ("Sunny", 0.0));
        let dt = 0.1;
        let (mut seen, mut fogs) = (std::collections::BTreeSet::new(), 0);
        let mut before = sky.clone();
        // Forty days, with the clock at its usual speed.
        for step in 0..40 * 12 * 600 {
            let hour = 8.0 + (step as f32 * dt / 60.0) % 12.0;
            sky.step(&climate, hour, dt);
            if sky.kind != before.kind {
                fogs += usize::from(sky.kind == "Fog");
                assert!(sky.kind != "Fog" || hour < 9.2, "fog at {hour}");
            }
            for (now, then) in [
                (sky.clouds, before.clouds),
                (sky.rain, before.rain),
                (sky.wind, before.wind),
                (sky.mist, before.mist),
            ] {
                assert!((0.0..=1.0).contains(&now));
                assert!((now - then).abs() <= 1.01 * dt / climate.changes_in);
            }
            assert!(sky.rain == 0.0 || sky.clouds > 0.5, "rain without clouds");
            seen.insert(sky.kind.clone());
            before.clone_from(&sky);
        }
        assert_eq!(seen.len(), climate.kinds.len(), "{seen:?}");
        assert!(fogs > 3);
    }

    #[test]
    fn loading_a_game_brings_the_same_weather() {
        let climate = climate();
        let mut sky = Sky::default();
        sky.begin(&climate, 7.5, &mut Random::new(9));
        let mut again = sky.clone();
        for sky in [&mut sky, &mut again] {
            for _ in 0..20_000 {
                sky.step(&climate, 12.0, 0.1);
            }
        }
        assert_eq!(sky, again);
        assert!(sky.count > 5);
    }
}
