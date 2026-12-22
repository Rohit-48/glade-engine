//! Style values, loaded from `assets/style.ron` and editable while the program runs.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::color::Color;

/// Written at the top of the file when saving, because saving drops other comments.
const HEADER: &str = "\
// Every value that shapes the look and the sound. Colours are sRGB hex, as in any colour picker.
// The meaning of each value is documented in src/style.rs.
// \"Save style\" in the F1 panel rewrites this file, so comments added here will be lost.
";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    /// Fills the screen where nothing is drawn.
    pub background: Color,
    /// Turns "how lit is this point" (0 to 1) into a colour that multiplies the surface colour.
    pub ramp: Vec<RampStop>,
    /// Soft light that reaches everywhere, even into shadow.
    pub fill: f32,
    pub sun: Sun,
    pub pool: Pool,
    pub fog: Fog,
    pub grass: Grass,
    pub moss: Moss,
    pub foliage: Foliage,
    pub glass: Glass,
    pub liquid: Liquid,
    pub glow: Glow,
    pub wind: Wind,
    pub focus: Focus,
    pub bloom: Bloom,
    pub grade: Grade,
    pub vignette: Vignette,
    pub sound: Sound,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RampStop {
    pub at: f32,
    pub color: Color,
}

/// Sunlight filtered by the canopy. It also gives the light pool its direction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sun {
    /// Compass direction the light comes from, in degrees. 0 is behind the camera's starting
    /// point, 90 is on its right, 180 is behind the scene.
    pub azimuth: f32,
    /// Degrees above the horizon.
    pub elevation: f32,
    /// How much a sunlit point outside the pool moves up the ramp.
    pub strength: f32,
    /// Width of the edge between the lit and unlit side of an object, from 0 (hard) to 1.
    pub softness: f32,
    /// Radius of the blur at shadow edges, in world units.
    pub shadow_blur: f32,
}

/// The pool of light. Its place and size belong to the scene file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pool {
    /// How much the pool moves a point up the ramp.
    pub strength: f32,
    /// Extra brightness on top of the ramp. This is what pushes the pool beyond white in HDR.
    pub glow: f32,
    /// Width of the fade at the rim, as a fraction of the radius.
    pub edge: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fog {
    pub color: Color,
    /// Thickness at height 0. At distance d along the ground, exp(-density * d) shows through.
    pub density: f32,
    /// How quickly fog thins with height. 0 is the same at every height.
    pub falloff: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grass {
    /// Colour near the ground, also used for the soil between blades.
    pub root: Color,
    pub tip: Color,
    /// Tip colour of the few tall blades.
    pub pale: Color,
    /// How far the root colour reaches up the blade. 1 is an even blend, higher keeps more dark.
    pub gradient: f32,
    /// Share of the planted blades that is shown, 0 to 1.
    pub amount: f32,
    /// Length and width of an average blade in world units.
    pub height: f32,
    pub width: f32,
    /// How far blades curve over by themselves, in radians from root to tip.
    pub bend: f32,
    /// Distance from the camera where blades start to thin out, and where the last one is gone.
    pub fade_start: f32,
    pub fade_end: f32,
    /// Beyond this distance a blade is a single triangle.
    pub detail_distance: f32,
    /// How far blades next to the character bend away from it, in radians, and how far that reaches.
    pub push: f32,
    pub push_radius: f32,
}

/// Brightness of the lantern's markings. Above 1 is brighter than white and feeds the bloom.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Glow {
    pub asleep: f32,
    pub awake: f32,
}

/// Grows on up-facing parts of rocks, and on terrain where green is painted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Moss {
    pub root: Color,
    pub tip: Color,
    /// 0 covers nothing, 1 covers everything that doesn't face down.
    pub coverage: f32,
    /// Width of the fade between moss and rock.
    pub softness: f32,
    pub height: f32,
}

/// Flowers and leaves. Their colours come from the models.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Foliage {
    /// Brightness of the parts that are painted dark, usually near the root.
    pub shade: f32,
    /// How far plants move in the wind, compared to grass.
    pub sway: f32,
    /// How much sunlight shines through to the far side of a leaf, 0 to 1.
    pub through: f32,
    /// Tint of that light.
    pub through_color: Color,
}

/// The lantern's glass. Its tint comes from the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Glass {
    /// Colour of the outline.
    pub edge: Color,
    /// How strong the outline is.
    pub strength: f32,
    /// Higher makes the outline thinner. Real glass is about 5.
    pub power: f32,
    /// How far the glass shifts what is behind it, in world units.
    pub refraction: f32,
    /// Strength of the soft reflection of the sun.
    pub highlight: f32,
}

/// The liquid in the lantern. Its colour comes from the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Liquid {
    /// How quickly it swallows light. 0 is invisible.
    pub density: f32,
    /// How much light from the surface spreads down into it.
    pub scatter: f32,
    /// Strength of the bright line where it touches the glass.
    pub line: f32,
    /// Height of small waves, in world units.
    pub ripple: f32,
    /// How many times per second it sloshes back and forth.
    pub slosh_speed: f32,
    /// How quickly sloshing dies down: 0 never, 1 without swinging back.
    pub slosh_fade: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wind {
    /// Compass direction the wind blows towards, in degrees, as for the sun.
    pub direction: f32,
    /// Bend of a blade in a full gust, in radians.
    pub strength: f32,
    /// How fast gusts travel, in units per second.
    pub speed: f32,
    /// Distance between gusts, roughly.
    pub gust_size: f32,
}

/// Depth of field. Sizes are shares of the picture height, so the look doesn't depend on the
/// resolution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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

/// Light spilling over from bright areas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bloom {
    /// Share of the light that spills, 0 to 1.
    pub strength: f32,
    /// 0 keeps the glow tight, 1 spreads it very wide.
    pub spread: f32,
}

/// Final colour adjustments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grade {
    /// Multiplies all light.
    pub exposure: f32,
    /// 1 changes nothing, more makes darks darker and brights brighter.
    pub contrast: f32,
    /// 1 changes nothing, 0 is grey.
    pub saturation: f32,
    /// Hue that dark areas lean towards. Any grey changes nothing.
    pub shadows: Color,
    /// Hue that bright areas lean towards.
    pub highlights: Color,
    /// Brightness from which light is compressed to fit the screen, 0 to 1.
    pub shoulder: f32,
}

/// Darker corners.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vignette {
    /// How dark the corners get, 0 to 1.
    pub strength: f32,
    /// Where it starts: 0 is the centre, 1 is the corners.
    pub size: f32,
}

/// Loudness in decibels. 0 plays a file as it is, and every 10 less sounds about half as loud.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sound {
    pub music: f32,
    pub ambience: f32,
    pub steps: f32,
    pub lantern: f32,
    /// How far from the camera steps and lantern have the loudness above. Closer is louder.
    pub distance: f32,
}

impl Style {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("could not read {}", path.display()))?;
        let style: Self =
            ron::from_str(&text).with_context(|| format!("could not parse {}", path.display()))?;
        ensure!(
            !style.ramp.is_empty(),
            "the ramp in {} has no colours",
            path.display()
        );
        Ok(style)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        std::fs::write(path, self.to_text()?)
            .with_context(|| format!("could not write {}", path.display()))
    }

    fn to_text(&self) -> Result<String> {
        let body = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::new().new_line("\n"))?;
        Ok(format!("{HEADER}{body}\n"))
    }
}

impl Sun {
    /// Unit vector pointing towards the sun.
    pub fn direction(&self) -> Vec3 {
        let (azimuth_sin, azimuth_cos) = self.azimuth.to_radians().sin_cos();
        // Straight up would leave the shadow map without a sideways direction.
        let (sin, cos) = self.elevation.clamp(5.0, 89.0).to_radians().sin_cos();
        Vec3::new(azimuth_sin * cos, sin, azimuth_cos * cos)
    }
}

/// Evenly spaced samples of the ramp, blended in linear light. Stops may be in any order.
pub fn bake_ramp<const N: usize>(stops: &[RampStop]) -> [[f32; 3]; N] {
    let mut stops = stops.to_vec();
    stops.sort_by(|a, b| a.at.total_cmp(&b.at));
    std::array::from_fn(|i| {
        let at = i as f32 / (N - 1) as f32;
        let next = stops.partition_point(|stop| stop.at <= at);
        let high = stops[next.min(stops.len() - 1)];
        let low = stops[next.saturating_sub(1)];
        let gap = high.at - low.at;
        let t = if gap > 0.0 { (at - low.at) / gap } else { 0.0 };
        Vec3::from(low.color.0)
            .lerp(Vec3::from(high.color.0), t.clamp(0.0, 1.0))
            .to_array()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_file_survives_saving_and_loading() {
        let style = Style::load(&crate::asset_path("style.ron")).unwrap();
        let path = std::env::temp_dir().join(format!("glade-style-{}.ron", std::process::id()));
        style.save(&path).unwrap();
        let loaded = Style::load(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(loaded.unwrap(), style);
    }

    #[test]
    fn ramp_blends_between_stops_and_holds_at_the_ends() {
        let stop = |at, value| RampStop {
            at,
            color: Color([value; 3]),
        };
        // Out of order on purpose.
        let ramp = bake_ramp::<11>(&[stop(0.8, 1.0), stop(0.2, 0.0)]);
        let expected = [0.0, 0.0, 0.0, 1.0 / 6.0, 2.0 / 6.0, 0.5, 4.0 / 6.0];
        for (sample, expected) in ramp.iter().zip(expected) {
            assert!((sample[0] - expected).abs() < 1e-5);
        }
        assert_eq!(ramp[10], [1.0; 3]);
        assert_eq!(bake_ramp::<4>(&[stop(0.5, 0.3)]), [[0.3; 3]; 4]);
    }

    #[test]
    fn sun_direction_follows_the_compass() {
        let sun = |azimuth, elevation| {
            Sun {
                azimuth,
                elevation,
                strength: 1.0,
                softness: 0.5,
                shadow_blur: 0.0,
            }
            .direction()
        };
        assert!(sun(0.0, 45.0).z > 0.7 && sun(180.0, 45.0).z < -0.7);
        assert!(sun(90.0, 10.0).x > 0.9);
        assert!(sun(90.0, 80.0).y > 0.9);
    }
}
