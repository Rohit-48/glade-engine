//! Features that a game switches on with `App::plugins`.

mod audio;
mod contact;
mod daytime;
mod dust;
mod first_person;
mod foliage;
mod glass;
mod grass;
mod lamps;
mod lifts;
mod meadow;
mod outlines;
mod panels;
mod physics;
mod post;
mod streams;
mod weather;

use crate::game::{Plugin, Plugins};

pub use audio::Audio;
pub(crate) use audio::Sounds;
pub use contact::{ContactShade, ContactStyle};
pub use daytime::{Daytime, LitAt, SkyStyle};
pub use dust::{Dust, DustStyle};
pub use first_person::{Eyes, FirstPerson};
pub use foliage::{Foliage, FoliageStyle, Rustles, Wet};
pub use glass::{Filling, FillingStyle, Glass, GlassStyle, Glow, WindowStyle};
pub use grass::{BendsGrass, Grass, GrassStyle, Moss};
pub(crate) use lamps::nearest as nearest_lamps;
pub use lamps::{Lamp, Lamps};
pub use lifts::{Lift, Lifts, Passenger};
pub use outlines::{Highlight, OutlineStyle, Outlines};
pub use panels::{Choice, PanelStyle, Panels};
pub use physics::{Physics, Solids, Walked, Walker};
pub use post::{Bloom, BloomStyle, DepthOfField, Focus};
pub use streams::{Stream, Streams};
pub(crate) use weather::{Passed, Shown};
pub use weather::{ShowWeather, Weather, WeatherStyle};

/// What most games want: physics, sounds, bloom and depth of field.
pub struct DefaultPlugins;

impl Plugins for DefaultPlugins {
    fn add_to(self, list: &mut Vec<Box<dyn Plugin>>) {
        (Physics, Audio, DepthOfField, Bloom).add_to(list);
    }
}

/// The plugin that a component or a style section belongs to, for better error messages.
pub(crate) fn owner(name: &str) -> Option<&'static str> {
    match name {
        "grass" | "moss" | "bends_grass" => Some("Grass"),
        "contact" => Some("ContactShade"),
        "dust" => Some("Dust"),
        "stream" => Some("Streams"),
        "foliage" | "rustles" => Some("Foliage"),
        "glass" | "filling" | "glow" | "window" => Some("Glass"),
        "eyes" => Some("FirstPerson"),
        "lamp" => Some("Lamps"),
        "lift" | "passenger" => Some("Lifts"),
        "sky" | "lit_at" => Some("Daytime"),
        "weather" => Some("ShowWeather"),
        "outlines" | "highlight" => Some("Outlines"),
        "panels" => Some("Panels"),
        "focus" => Some("DepthOfField"),
        "bloom" => Some("Bloom"),
        _ => None,
    }
}
