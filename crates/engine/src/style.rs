//! Values that shape the look, loaded from `assets/style.ron` and editable while the program runs.
//! Each plugin and each game adds its own sections. The ones here are always there.

use std::{any::Any, path::Path};

use anyhow::{Context as _, Result, ensure};
use glam::Vec3;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    color::Color,
    game::missing,
    menu::MenuStyle,
    ron_fields::{Fields, merge_all, parse, patch_between},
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

    /// From this look (0) to the next one (1), for a file with looks for several times of the day. Without
    /// this, one jumps to the other half-way.
    fn blend(&self, next: &Self, t: f32) -> Self {
        if t < 0.5 { self.clone() } else { next.clone() }
    }
}

/// Hides which type a section has, so that they fit into one list.
trait AnySection {
    fn name(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn sliders(&mut self, panel: &mut Panel);
    fn parse(&self, text: &str) -> Result<Box<dyn AnySection>>;
    fn to_ron(&self) -> Result<String>;
    fn copy(&self) -> Box<dyn AnySection>;
    /// `next` has to be of the same type.
    fn between(&self, next: &dyn AnySection, t: f32) -> Box<dyn AnySection>;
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

    fn between(&self, next: &dyn AnySection, t: f32) -> Box<dyn AnySection> {
        match next.as_any().downcast_ref::<T>() {
            Some(next) => Box::new(self.blend(next, t)),
            None => self.copy(),
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// The looks of certain hours.
#[derive(Default)]
struct Times {
    /// In the order of their hours.
    looks: Vec<Look>,
    /// What the file says without any time, for the sections that `looks` change. In the style itself they
    /// are what is shown now.
    base: Vec<Box<dyn AnySection>>,
    /// The hour of the day, from 0 to 24.
    hour: Option<f32>,
    /// The look that the F1 panel shows and changes, whatever the hour is.
    chosen: Option<usize>,
}

struct Look {
    hour: f32,
    /// Complete ones, but only those that are mentioned.
    sections: Vec<Box<dyn AnySection>>,
}

/// A smaller step in time than this doesn't change the look yet, in hours.
const HOUR_STEP: f32 = 0.001;

fn copies(sections: &[Box<dyn AnySection>]) -> Vec<Box<dyn AnySection>> {
    sections.iter().map(|section| (**section).copy()).collect()
}

fn named<'a>(sections: &'a [Box<dyn AnySection>], name: &str) -> Option<&'a dyn AnySection> {
    let mut sections = sections.iter().map(|section| &**section);
    sections.find(|section| section.name() == name)
}

impl Clone for Times {
    fn clone(&self) -> Self {
        let looks = self.looks.iter().map(|look| Look {
            hour: look.hour,
            sections: copies(&look.sections),
        });
        Self {
            looks: looks.collect(),
            base: copies(&self.base),
            ..*self
        }
    }
}

impl Times {
    /// How a section looks at an hour: between the last look before and the first one after. After the last
    /// look of a day comes the first one of the next.
    fn section_at(&self, name: &str, hour: f32) -> Option<Box<dyn AnySection>> {
        let looks = self.looks.iter();
        let looks: Vec<_> = looks
            .filter_map(|look| Some((look.hour, named(&look.sections, name)?)))
            .collect();
        let after = looks.partition_point(|(at, _)| *at <= hour);
        let (last, next) = (
            looks.get((after + looks.len()).checked_sub(1)? % looks.len())?,
            looks.get(after % looks.len())?,
        );
        // Around midnight, the clock starts again. Two looks for the same hour would be 0 apart.
        let length = (next.0 - last.0).rem_euclid(24.0);
        let passed = (hour - last.0).rem_euclid(24.0);
        let t = if length > 0.0 { passed / length } else { 0.0 };
        Some(last.1.between(next.1, t))
    }
}

/// All sections that the game and its plugins have registered.
///
/// The file can also have `times`: a list of looks, each with its `hour` and only the values that are
/// different then. Between two of them the look changes gradually, see `set_hour`.
pub struct Style {
    sections: Vec<Box<dyn AnySection>>,
    times: Times,
}

impl Clone for Style {
    fn clone(&self) -> Self {
        Self {
            sections: copies(&self.sections),
            times: self.times.clone(),
        }
    }
}

impl Default for Style {
    fn default() -> Self {
        let mut style = Self {
            sections: Vec::new(),
            times: Times::default(),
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

    fn place_of<T: Section>(&self) -> usize {
        let found = self.sections.iter().position(|s| (**s).as_any().is::<T>());
        found.unwrap_or_else(|| panic!("nothing has registered the style section {}", T::NAME))
    }

    /// The values of one section, for example `style.get::<Fog>().density`.
    pub fn get<T: Section>(&self) -> &T {
        let section = (*self.sections[self.place_of::<T>()])
            .as_any()
            .downcast_ref();
        section.expect("found by its type")
    }

    /// None if no plugin or game has registered it.
    pub(crate) fn find<T: Section>(&self) -> Option<&T> {
        let mut sections = self.sections.iter().map(|section| (**section).as_any());
        sections.find_map(|section| section.downcast_ref())
    }

    pub fn get_mut<T: Section>(&mut self) -> &mut T {
        let index = self.place_of::<T>();
        let section = (*self.sections[index]).as_any_mut().downcast_mut();
        section.expect("found by its type")
    }

    /// Shows how everything looks at this hour of the day, from 0 to 24. Only what the file mentions in
    /// `times` changes.
    pub fn set_hour(&mut self, hour: f32) {
        let hour = hour.rem_euclid(24.0);
        let is_same = |now: f32| (now - hour).abs() < HOUR_STEP;
        if !self.times.hour.is_some_and(is_same) {
            self.times.hour = Some(hour);
            self.show_hour();
        }
    }

    /// None if the game has no clock.
    pub fn hour(&self) -> Option<f32> {
        self.times.hour
    }

    fn show_hour(&mut self) {
        let chosen = self
            .times
            .chosen
            .and_then(|index| self.times.looks.get(index));
        let Some(hour) = chosen.map(|look| look.hour).or(self.times.hour) else {
            return;
        };
        for section in &mut self.sections {
            if let Some(now) = self.times.section_at((**section).name(), hour) {
                *section = now;
            }
        }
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
            times: Times {
                hour: self.times.hour,
                chosen: self.times.chosen,
                ..Default::default()
            },
        };
        let Fields(mut fields) = parse(text)?;
        let looks = fields.remove("times");
        for section in &self.sections {
            let name = (**section).name();
            let text = fields.remove(name);
            let text = text.as_ref().map_or("()", |text| text.get_ron());
            let parsed = (**section).parse(text);
            new.sections
                .push(parsed.with_context(|| format!("section {name}"))?);
        }
        if let Some(name) = fields.keys().next() {
            return Err(self.unknown(name));
        }
        if let Some(looks) = looks {
            new.times.looks = new.parse_looks(looks.get_ron()).context("times")?;
        }
        for section in &new.sections {
            let name = (**section).name();
            let mut looks = new.times.looks.iter();
            if looks.any(|look| named(&look.sections, name).is_some()) {
                new.times.base.push((**section).copy());
            }
        }
        new.show_hour();
        *self = new;
        Ok(())
    }

    fn unknown(&self, name: &str) -> anyhow::Error {
        let known = self.sections.iter().map(|section| (**section).name());
        missing("style section", name, known)
    }

    fn parse_looks(&self, text: &str) -> Result<Vec<Look>> {
        let mut looks = Vec::new();
        for Fields(fields) in parse::<Vec<Fields>>(text)? {
            let hour = fields.get("hour").context("each time needs an hour")?;
            let hour: f32 = parse(hour.get_ron())?;
            ensure!(
                (0.0..24.0).contains(&hour),
                "there is no hour {hour}, only 0 to 24"
            );
            let mut sections = Vec::new();
            for (name, patch) in fields.iter().filter(|(name, _)| *name != "hour") {
                let base = named(&self.sections, name).ok_or_else(|| self.unknown(name))?;
                let whole = merge_all(&base.to_ron()?, patch.get_ron());
                let section = base.parse(&whole);
                sections.push(section.with_context(|| format!("hour {hour}, section {name}"))?);
            }
            looks.push(Look { hour, sections });
        }
        looks.sort_by(|a, b| a.hour.total_cmp(&b.hour));
        Ok(looks)
    }

    pub(crate) fn save(&self, path: &Path) -> Result<()> {
        std::fs::write(path, self.to_text()?)
            .with_context(|| format!("could not write {}", path.display()))
    }

    pub(crate) fn to_text(&self) -> Result<String> {
        let mut text = format!("{HEADER}(\n");
        for section in &self.sections {
            let name = (**section).name();
            let section = named(&self.times.base, name).unwrap_or(&**section);
            let values = section.to_ron()?.replace('\n', "\n    ");
            text += &format!("    {name}: {values},\n");
        }
        if !self.times.looks.is_empty() {
            text += "    // Only what is different at these hours. In between, everything changes gradually.\n";
            text += "    times: [\n";
            for look in &self.times.looks {
                text += &format!("        (\n            hour: {:?},\n", look.hour);
                for section in &look.sections {
                    let name = (**section).name();
                    let base = named(&self.times.base, name).context("a section without base")?;
                    // Without a difference it is still written, because it holds for this hour.
                    let patch = patch_between(&base.to_ron()?, &(**section).to_ron()?);
                    let patch = patch.unwrap_or_else(|| "()".into());
                    text += &format!("            {name}: {patch},\n");
                }
                text += "        ),\n";
            }
            text += "    ],\n";
        }
        Ok(text + ")\n")
    }

    /// The hours that have a look of their own.
    pub(crate) fn hours(&self) -> Vec<f32> {
        self.times.looks.iter().map(|look| look.hour).collect()
    }

    pub(crate) fn chosen(&self) -> Option<usize> {
        self.times.chosen
    }

    /// Stops the clock for the eyes, to change one of the looks in the F1 panel. None goes on.
    pub(crate) fn choose(&mut self, look: Option<usize>) {
        if self.times.chosen != look {
            self.times.chosen = look;
            self.show_hour();
        }
    }

    /// Adds every section to the F1 panel.
    pub(crate) fn sliders(&mut self, panel: &mut Panel) {
        for section in &mut self.sections {
            let (title, name) = ((**section).title(), (**section).name());
            if named(&self.times.base, name).is_none() {
                panel.section(title, |panel| (**section).sliders(panel));
                continue;
            }
            // It belongs to certain hours, so there is only something to change at one of them.
            let look = self.times.chosen.and_then(|i| self.times.looks.get_mut(i));
            let own = look.and_then(|look| {
                let mut sections = look.sections.iter_mut();
                sections.find(|section| (***section).name() == name)
            });
            panel.section(title, |panel| match own {
                Some(own) => {
                    (**own).sliders(panel);
                    *section = (**own).copy();
                }
                None => panel.note("Changes with the clock.\nChoose an hour that has it."),
            });
        }
    }
}

/// From a (0) to b (1).
pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// The same for directions in degrees, the shorter way round.
fn mix_degrees(a: f32, b: f32, t: f32) -> f32 {
    let way = (b - a + 180.0).rem_euclid(360.0) - 180.0;
    (a + way * t).rem_euclid(360.0)
}

/// A ramp with the stops of both, each with the colour in between.
fn mix_ramps(a: &[RampStop], b: &[RampStop], t: f32) -> Vec<RampStop> {
    let mut stops: Vec<_> = a.iter().chain(b).map(|stop| stop.at).collect();
    stops.sort_by(f32::total_cmp);
    stops.dedup();
    let color = |ramp: &[RampStop], at| Color(ramp_color(ramp, at).into());
    let stops = stops.into_iter();
    stops
        .map(|at| RampStop {
            at,
            color: color(a, at).mix(color(b, at), t),
        })
        .collect()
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
    /// At the edge of a shadow the light passes through every colour of the ramp, which shows as a rim
    /// if they are very different. At 1 it mixes only the two sides instead.
    pub clean_edges: f32,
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
            clean_edges: 0.0,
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
        panel.slider("Sun height", &mut sun.elevation, -20.0..=89.0);
        panel.slider("Sun strength", &mut sun.strength, 0.0..=1.0);
        panel.slider("Sun beyond the pool", &mut sun.open, 0.0..=1.0);
        panel.slider("Edge softness", &mut sun.softness, 0.0..=1.0);
        panel.slider("Shadow blur", &mut sun.shadow_blur, 0.0..=0.5);
        panel.slider("Clean shadow edges", &mut sun.clean_edges, 0.0..=1.0);
        panel.slider("Pool strength", &mut pool.strength, 0.0..=1.0);
        panel.slider("Pool glow", &mut pool.glow, 0.0..=10.0);
        panel.slider("Pool rim fade", &mut pool.edge, 0.0..=1.0);
    }

    fn blend(&self, next: &Self, t: f32) -> Self {
        let ((sun, next_sun), (pool, next_pool)) =
            ((&self.sun, &next.sun), (&self.pool, &next.pool));
        Self {
            ramp: mix_ramps(&self.ramp, &next.ramp, t),
            fill: mix(self.fill, next.fill, t),
            sun: Sun {
                azimuth: mix_degrees(sun.azimuth, next_sun.azimuth, t),
                elevation: mix(sun.elevation, next_sun.elevation, t),
                strength: mix(sun.strength, next_sun.strength, t),
                open: mix(sun.open, next_sun.open, t),
                softness: mix(sun.softness, next_sun.softness, t),
                shadow_blur: mix(sun.shadow_blur, next_sun.shadow_blur, t),
                clean_edges: mix(sun.clean_edges, next_sun.clean_edges, t),
            },
            pool: Pool {
                strength: mix(pool.strength, next_pool.strength, t),
                glow: mix(pool.glow, next_pool.glow, t),
                edge: mix(pool.edge, next_pool.edge, t),
            },
        }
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

    fn blend(&self, next: &Self, t: f32) -> Self {
        Self {
            color: self.color.mix(next.color, t),
            background: self.background.mix(next.background, t),
            density: mix(self.density, next.density, t),
            falloff: mix(self.falloff, next.falloff, t),
        }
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

    fn blend(&self, next: &Self, t: f32) -> Self {
        Self {
            exposure: mix(self.exposure, next.exposure, t),
            contrast: mix(self.contrast, next.contrast, t),
            saturation: mix(self.saturation, next.saturation, t),
            shadows: self.shadows.mix(next.shadows, t),
            highlights: self.highlights.mix(next.highlights, t),
            shoulder: mix(self.shoulder, next.shoulder, t),
        }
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
    /// Unit vector pointing to where the light comes from.
    pub fn direction(&self) -> Vec3 {
        // Straight up would leave the shadow map without a sideways direction.
        self.towards(self.elevation.clamp(5.0, 89.0))
    }

    /// Unit vector pointing to where it can be seen, which may be below the horizon.
    pub fn place(&self) -> Vec3 {
        self.towards(self.elevation)
    }

    fn towards(&self, elevation: f32) -> Vec3 {
        let (azimuth_sin, azimuth_cos) = self.azimuth.to_radians().sin_cos();
        let (sin, cos) = elevation.to_radians().sin_cos();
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
    std::array::from_fn(|i| ramp_color(&stops, i as f32 / (N - 1) as f32).to_array())
}

/// The colour at one place of a ramp whose stops are in order.
fn ramp_color(stops: &[RampStop], at: f32) -> Vec3 {
    let next = stops.partition_point(|stop| stop.at <= at);
    let Some(low) = stops.get(next.saturating_sub(1)) else {
        return Vec3::ONE;
    };
    let high = stops[next.min(stops.len() - 1)];
    let gap = high.at - low.at;
    let t = if gap > 0.0 { (at - low.at) / gap } else { 0.0 };
    Vec3::from(low.color.0).lerp(Vec3::from(high.color.0), t.clamp(0.0, 1.0))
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

    const DAY: &str = "(
        fog: (density: 0.1),
        times: [
            (hour: 18.0, fog: (color: \"#ff0000\"), light: (sun: (azimuth: 350.0))),
            (hour: 6.0, fog: (color: \"#0000ff\", density: 0.3), light: (sun: (azimuth: 30.0))),
            (hour: 12.0, light: (fill: 0.9)),
        ],
    )";

    #[test]
    fn looks_blend_around_the_clock() {
        let mut style = Style::default();
        style.parse(DAY).unwrap();
        let fog = |style: &Style| (style.get::<Fog>().density, style.get::<Fog>().color.0);
        // Without a clock, the times count for nothing.
        assert_eq!(fog(&style).0, 0.1);
        for (hour, density, red) in [
            (6.0, 0.3, 0.0),
            (12.0, 0.2, 0.5),
            (18.0, 0.1, 1.0),
            (0.0, 0.2, 0.5),
            (3.0, 0.25, 0.25),
            (24.0 + 6.0, 0.3, 0.0),
        ] {
            style.set_hour(hour);
            let (now, color) = fog(&style);
            assert!((now - density).abs() < 1e-5, "{hour}: {now}");
            assert!((color[0] - red).abs() < 1e-5, "{hour}: {color:?}");
        }
        // The shorter way from 350 to 30 degrees leads through 0.
        style.set_hour(0.0);
        let azimuth = style.get::<Light>().sun.azimuth;
        assert!((azimuth - 10.0).abs() < 1e-3, "{azimuth}");
        // What no time mentions stays free for the game.
        style.get_mut::<Wind>().speed = 9.0;
        style.set_hour(1.0);
        assert_eq!(style.get::<Wind>().speed, 9.0);
    }

    #[test]
    fn looks_survive_saving_and_reloading() {
        let mut style = Style::default();
        style.parse(DAY).unwrap();
        style.set_hour(9.0);
        let shown = style.get::<Fog>().clone();
        let text = style.to_text().unwrap();
        // Only what differs is written for each hour.
        assert!(text.contains("light: (sun: (azimuth: 350.0))"), "{text}");
        let mut again = Style::default();
        again.set_hour(9.0);
        again.parse(&text).unwrap();
        assert_eq!(again.get::<Fog>(), &shown);
        assert_eq!(again.to_text().unwrap(), text);
        // The panel shows one look, whatever time it is.
        style.choose(Some(0));
        assert_eq!(style.get::<Fog>().density, 0.3);
        style.set_hour(20.0);
        assert_eq!(style.get::<Fog>().density, 0.3);
        style.choose(None);
        assert!(style.get::<Fog>().density < 0.2);
    }

    #[test]
    fn mistakes_are_explained_and_change_nothing() {
        for (text, expected) in [
            ("(fog: (densty: 0.5))", "densty"),
            ("(fgo: ())", "fgo"),
            ("(fog: (density: 0.7), grass: ())", "plugin Grass"),
            ("(times: [(fog: ())])", "needs an hour"),
            ("(times: [(hour: 25.0)])", "no hour 25"),
            ("(times: [(hour: 5.0, grass: ())])", "plugin Grass"),
            ("(times: [(hour: 5.0, fog: (densty: 1.0))])", "densty"),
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
