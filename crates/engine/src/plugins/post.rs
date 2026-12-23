//! Effects on the finished picture.

use anyhow::Result;
use hecs::World;
use serde::{Deserialize, Serialize};

use crate::{
    game::{Context, Plugin, Setup},
    runner::NEAREST_FOCUS,
    style::{Panel, Section, mix},
    time::approach,
};

/// Blurs what is nearer or further than `Context::focus`.
pub struct DepthOfField;

impl Plugin for DepthOfField {
    fn name(&self) -> &'static str {
        "DepthOfField"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        setup.post.depth_of_field = true;
        setup.style::<Focus>();
        Ok(())
    }

    fn step(&mut self, _: &mut World, ctx: &mut Context) {
        let wanted = ctx.shown.distance_ahead(ctx.focus);
        // Looking away from the subject keeps the last focus.
        if wanted > NEAREST_FOCUS {
            let speed = ctx.style.get::<Focus>().speed;
            ctx.focus_distance += (wanted - ctx.focus_distance) * approach(speed);
        }
    }
}

/// Light spills over from bright areas.
pub struct Bloom;

impl Plugin for Bloom {
    fn name(&self) -> &'static str {
        "Bloom"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        setup.post.bloom = true;
        setup.style::<BloomStyle>();
        Ok(())
    }
}

/// Depth of field. Sizes are shares of the picture height, so the look doesn't depend on the
/// resolution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Focus {
    /// Blur radius of something infinitely far away.
    pub blur: f32,
    /// The blur radius never gets larger than this.
    pub limit: f32,
    /// Depth of the zone that stays sharp, compared to the distance of the subject.
    pub range: f32,
    /// How quickly the focus follows the subject. At 3 it covers 95% of the way in a second.
    pub speed: f32,
}

impl Default for Focus {
    fn default() -> Self {
        Self {
            blur: 0.01,
            limit: 0.02,
            range: 0.12,
            speed: 3.0,
        }
    }
}

impl Section for Focus {
    const NAME: &str = "focus";
    const TITLE: &str = "Depth of field";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.slider("Blur", &mut self.blur, 0.0..=0.05);
        panel.slider("Largest blur", &mut self.limit, 0.0..=0.05);
        panel.slider("Sharp zone", &mut self.range, 0.0..=0.5);
        panel.slider("Focus speed", &mut self.speed, 0.5..=10.0);
    }
}

/// Light spilling over from bright areas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BloomStyle {
    /// Share of the light that spills, 0 to 1.
    pub strength: f32,
    /// 0 keeps the glow tight, 1 spreads it very wide.
    pub spread: f32,
}

impl Default for BloomStyle {
    fn default() -> Self {
        Self {
            strength: 0.08,
            spread: 0.65,
        }
    }
}

impl Section for BloomStyle {
    const NAME: &str = "bloom";
    const TITLE: &str = "Bloom";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.slider("Strength", &mut self.strength, 0.0..=0.5);
        panel.slider("Spread", &mut self.spread, 0.0..=1.0);
    }

    fn blend(&self, next: &Self, t: f32) -> Self {
        Self {
            strength: mix(self.strength, next.strength, t),
            spread: mix(self.spread, next.spread, t),
        }
    }
}
