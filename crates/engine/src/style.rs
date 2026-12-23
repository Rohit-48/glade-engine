//! Values that shape the look, loaded from `assets/style.ron` and editable while the program runs.
//! Each plugin and each game adds its own sections. The ones here are always there.

use std::{any::Any, path::Path};

use anyhow::{Context as _, Result};
use glam::Vec3;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    color::Color,
    game::missing,
    menu::MenuStyle,
    ron_fields::{Fields, parse},
};

pub use crate::render::Panel;

/// Written at the top of the file when saving, because saving drops other comments.
const HEADER: &str = "\
// Every value that shapes the look. Colours are sRGB hex, as in any colour picker.
// Values that are left out keep their default.
// \"Save style\" in the F1 panel rewrites this file, so comments added here will be lost.
";

/// One part of the style file: a struct whose fields are the values.
pub trait Section: Clone + PartialEq + Default + Serialize + DeserializeOwned + 'static {
    /// Name in `style.ron`.
    const NAME: &str;
    /// Heading in the F1 panel.
    const TITLE: &str;

    /// Adds one control per value.
    fn sliders(&mut self, panel: &mut Panel);
}

/// Hides which type a section has, so that they fit into one list.
trait AnySection {
    fn name(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn sliders(&mut self, panel: &mut Panel);
    fn parse(&self, text: &str) -> Result<Box<dyn AnySection>>;
    fn to_ron(&self) -> Result<String>;
    fn copy(&self) -> Box<dyn AnySection>;
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<T: Section> AnySection for T {
    fn name(&self) -> &'static str {
        T::NAME
    }

    fn title(&self) -> &'static str {
        T::TITLE
    }

    fn sliders(&mut self, panel: &mut Panel) {
        Section::sliders(self, panel);
    }

    fn parse(&self, text: &str) -> Result<Box<dyn AnySection>> {
        Ok(Box::new(parse::<T>(text)?))
    }

    fn to_ron(&self) -> Result<String> {
        let config = ron::ser::PrettyConfig::new().new_line("\n");
        Ok(ron::ser::to_string_pretty(self, config)?)
    }

    fn copy(&self) -> Box<dyn AnySection> {
        Box::new(self.clone())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// All sections that the game and its plugins have registered.
pub struct Style {
    sections: Vec<Box<dyn AnySection>>,
}

impl Clone for Style {
    fn clone(&self) -> Self {
        Self {
            sections: self.sections.iter().map(|s| (**s).copy()).collect(),
        }
    }
}

impl Default for Style {
    fn default() -> Self {
        let mut style = Self {
            sections: Vec::new(),
        };
        style.add::<Light>();
        style.add::<Fog>();
        style.add::<Wind>();
        style.add::<Grade>();
        style.add::<Vignette>();
        style.add::<MenuStyle>();
        style
    }
}

impl Style {
    pub(crate) fn add<T: Section>(&mut self) {
        self.sections.push(Box::new(T::default()));
    }

    fn find<T: Section>(&self) -> usize {
        let found = self.sections.iter().position(|s| (**s).as_any().is::<T>());
        found.unwrap_or_else(|| panic!("nothing has registered the style section {}", T::NAME))
    }

    /// The values of one section, for example `style.get::<Fog>().density`.
    pub fn get<T: Section>(&self) -> &T {
        let section = (*self.sections[self.find::<T>()]).as_any().downcast_ref();
        section.expect("found by its type")
    }

    pub fn get_mut<T: Section>(&mut self) -> &mut T {
        let index = self.find::<T>();
        let section = (*self.sections[index]).as_any_mut().downcast_mut();
        section.expect("found by its type")
    }

    /// Reads all values again. A game without the file gets the defaults.
    pub(crate) fn load(&mut self, path: &Path) -> Result<()> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => {
                return Err(error).with_context(|| format!("could not read {}", path.display()));
            }
        };
        self.parse(&text)
            .with_context(|| format!("could not use {}", path.display()))
    }

    /// Changes nothing if any value is wrong.
    fn parse(&mut self, text: &str) -> Result<()> {
        let mut new = Self {
            sections: Vec::new(),
        };
        let Fields(mut fields) = parse(text)?;
        for section in &self.sections {
            let name = (**section).name();
            let text = fields.remove(name);
            let text = text.as_ref().map_or("()", |text| text.get_ron());
            let parsed = (**section).parse(text);
            new.sections
                .push(parsed.with_context(|| format!("section {name}"))?);
        }
        if let Some(name) = fields.keys().next() {
            return Err(missing(
                "style section",
                name,
                self.sections.iter().map(|s| (**s).name()),
            ));
        }
        *self = new;
        Ok(())
    }

    pub(crate) fn save(&self, path: &Path) -> Result<()> {
        std::fs::write(path, self.to_text()?)
            .with_context(|| format!("could not write {}", path.display()))
    }

    pub(crate) fn to_text(&self) -> Result<String> {
        let mut text = format!("{HEADER}(\n");
        for section in &self.sections {
            let values = (**section).to_ron()?.replace('\n', "\n    ");
            text += &format!("    {}: {values},\n", (**section).name());
        }
        Ok(text + ")\n")
    }

    /// Adds every section to the F1 panel.
    pub(crate) fn sliders(&mut self, panel: &mut Panel) {
        for section in &mut self.sections {
            let title = (**section).title();
            panel.section(title, |panel| (**section).sliders(panel));
        }
    }
}

/// The painterly light: how lit a point is becomes one number, and the ramp gives it a colour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Light {
    /// Turns "how lit is this point" (0 to 1) into a colour that multiplies the surface colour.
    pub ramp: Vec<RampStop>,
    /// Soft light that reaches everywhere, even into shadow.
    pub fill: f32,
    pub sun: Sun,
    pub pool: Pool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RampStop {
    pub at: f32,
    pub color: Color,
}

/// Sunlight filtered by the canopy. It also gives the light pool its direction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sun {
    /// Compass direction the light comes from, in degrees. 0 is behind the camera's starting
    /// point, 90 is on its right, 180 is behind the scene.
    pub azimuth: f32,
    /// Degrees above the horizon.
    pub elevation: f32,
    /// How much a sunlit point outside the pool moves up the ramp.
    pub strength: f32,
    /// The same for points that lie wholly beyond the pool, as if no leaves were above them.
    pub open: f32,
    /// Width of the edge between the lit and unlit side of an object, from 0 (hard) to 1.
    pub softness: f32,
    /// Radius of the blur at shadow edges, in world units.
    pub shadow_blur: f32,
}

/// The pool of light. Its place and size belong to the scene file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pool {
    /// How much the pool moves a point up the ramp.
    pub strength: f32,
    /// Extra brightness on top of the ramp. This is what pushes the pool beyond white in HDR.
    pub glow: f32,
    /// Width of the fade at the rim, as a fraction of the radius.
    pub edge: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Fog {
    pub color: Color,
    /// Fills the screen where nothing is drawn.
    pub background: Color,
    /// Thickness at height 0. At distance d along the ground, exp(-density * d) shows through.
    pub density: f32,
    /// How quickly fog thins with height. 0 is the same at every height.
    pub falloff: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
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

/// Final colour adjustments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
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
#[serde(default, deny_unknown_fields)]
pub struct Vignette {
    /// How dark the corners get, 0 to 1.
    pub strength: f32,
    /// Where it starts: 0 is the centre, 1 is the corners.
    pub size: f32,
}

// The defaults are plain daylight.

impl Default for Light {
    fn default() -> Self {
        let stop = |at, hex| RampStop {
            at,
            color: Color::hex(hex),
        };
        Self {
            ramp: vec![
                stop(0.0, 0x4a5672),
                stop(0.5, 0xb9b9b4),
                stop(1.0, 0xfff6e4),
            ],
            fill: 0.45,
            sun: Sun::default(),
            pool: Pool::default(),
        }
    }
}

impl Default for Sun {
    fn default() -> Self {
        Self {
            azimuth: 40.0,
            elevation: 50.0,
            strength: 0.55,
            open: 0.0,
            softness: 0.3,
            shadow_blur: 0.05,
        }
    }
}

impl Default for Pool {
    fn default() -> Self {
        Self {
            strength: 0.7,
            glow: 2.0,
            edge: 0.5,
        }
    }
}

impl Default for Fog {
    fn default() -> Self {
        Self {
            color: Color::hex(0xa9c4d6),
            background: Color::hex(0xa9c4d6),
            density: 0.01,
            falloff: 0.1,
        }
    }
}

impl Default for Wind {
    fn default() -> Self {
        Self {
            direction: 70.0,
            strength: 0.35,
            speed: 1.6,
            gust_size: 6.0,
        }
    }
}

impl Default for Grade {
    fn default() -> Self {
        Self {
            exposure: 1.0,
            contrast: 1.0,
            saturation: 1.0,
            shadows: Color::hex(0x808080),
            highlights: Color::hex(0x808080),
            shoulder: 0.7,
        }
    }
}

impl Default for Vignette {
    fn default() -> Self {
        Self {
            strength: 0.0,
            size: 0.4,
        }
    }
}

impl Section for Light {
    const NAME: &str = "light";
    const TITLE: &str = "Light";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.ramp(&mut self.ramp);
        let (sun, pool) = (&mut self.sun, &mut self.pool);
        panel.slider("Fill light", &mut self.fill, 0.0..=1.0);
        panel.slider("Sun direction", &mut sun.azimuth, 0.0..=360.0);
        panel.slider("Sun height", &mut sun.elevation, 5.0..=89.0);
        panel.slider("Sun strength", &mut sun.strength, 0.0..=1.0);
        panel.slider("Sun beyond the pool", &mut sun.open, 0.0..=1.0);
        panel.slider("Edge softness", &mut sun.softness, 0.0..=1.0);
        panel.slider("Shadow blur", &mut sun.shadow_blur, 0.0..=0.5);
        panel.slider("Pool strength", &mut pool.strength, 0.0..=1.0);
        panel.slider("Pool glow", &mut pool.glow, 0.0..=10.0);
        panel.slider("Pool rim fade", &mut pool.edge, 0.0..=1.0);
    }
}

impl Section for Fog {
    const NAME: &str = "fog";
    const TITLE: &str = "Fog";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.color("Fog colour", &mut self.color);
        panel.color("Background", &mut self.background);
        panel.slider("Density", &mut self.density, 0.0..=0.3);
        panel.slider("Height falloff", &mut self.falloff, 0.0..=1.0);
    }
}

impl Section for Wind {
    const NAME: &str = "wind";
    const TITLE: &str = "Wind";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.slider("Direction", &mut self.direction, 0.0..=360.0);
        panel.slider("Strength", &mut self.strength, 0.0..=1.5);
        panel.slider("Speed", &mut self.speed, 0.0..=8.0);
        panel.slider("Gust size", &mut self.gust_size, 1.0..=20.0);
    }
}

impl Section for Grade {
    const NAME: &str = "grade";
    const TITLE: &str = "Colour grade";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.slider("Exposure", &mut self.exposure, 0.0..=3.0);
        panel.slider("Contrast", &mut self.contrast, 0.5..=2.0);
        panel.slider("Saturation", &mut self.saturation, 0.0..=2.0);
        panel.color("Shadow hue", &mut self.shadows);
        panel.color("Highlight hue", &mut self.highlights);
        panel.slider("Compress from", &mut self.shoulder, 0.0..=1.0);
    }
}

impl Section for Vignette {
    const NAME: &str = "vignette";
    const TITLE: &str = "Vignette";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.slider("Strength", &mut self.strength, 0.0..=1.0);
        panel.slider("Start", &mut self.size, 0.0..=1.0);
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
    if stops.is_empty() {
        return [[1.0; 3]; N];
    }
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

    /// Written so that nothing is a default.
    fn edited() -> Style {
        let mut style = Style::default();
        style.get_mut::<Fog>().density = 0.125;
        style.get_mut::<Light>().ramp.pop();
        style.get_mut::<Grade>().shadows = Color::hex(0x123456);
        style
    }

    #[test]
    fn saving_and_loading_gives_the_same_back() {
        let (style, mut loaded) = (edited(), Style::default());
        loaded.parse(&style.to_text().unwrap()).unwrap();
        assert_eq!(loaded.get::<Fog>(), style.get::<Fog>());
        assert_eq!(loaded.get::<Light>(), style.get::<Light>());
        assert_eq!(loaded.get::<Grade>(), style.get::<Grade>());
    }

    #[test]
    fn values_that_are_left_out_keep_their_default() {
        let mut style = edited();
        style.parse("(fog: (falloff: 0.5))").unwrap();
        let fog = Fog {
            falloff: 0.5,
            ..Default::default()
        };
        assert_eq!(style.get::<Fog>(), &fog);
        assert_eq!(style.get::<Light>(), &Light::default());
    }

    #[test]
    fn mistakes_are_explained_and_change_nothing() {
        for (text, expected) in [
            ("(fog: (densty: 0.5))", "densty"),
            ("(fgo: ())", "fgo"),
            ("(fog: (density: 0.7), grass: ())", "plugin Grass"),
        ] {
            let mut style = edited();
            let error = format!("{:#}", style.parse(text).unwrap_err());
            assert!(error.contains(expected), "{error}");
            assert_eq!(style.get::<Fog>().density, 0.125);
        }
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
        assert_eq!(bake_ramp::<2>(&[]), [[1.0; 3]; 2]);
    }

    #[test]
    fn sun_direction_follows_the_compass() {
        let sun = |azimuth, elevation| {
            Sun {
                azimuth,
                elevation,
                ..Sun::default()
            }
            .direction()
        };
        assert!(sun(0.0, 45.0).z > 0.7 && sun(180.0, 45.0).z < -0.7);
        assert!(sun(90.0, 10.0).x > 0.9);
        assert!(sun(90.0, 80.0).y > 0.9);
    }
}
