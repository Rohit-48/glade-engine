//! The lantern: asleep or awake, with a liquid that swings when it is pushed.

use engine::{
    prelude::*,
    style::{Panel, Section},
};

/// It reacts to E within this distance from its middle.
const REACH: f32 = 2.4;
const WAKE_SECONDS: f32 = 2.5;

/// From the scene file, and part of a saved game.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Lantern {
    /// How full it is, from 0 to 1.
    asleep: f32,
    awake: f32,
    /// Whether it is awake right now.
    lit: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LanternStyle {
    /// Brightness of the markings.
    pub glow_asleep: f32,
    pub glow_awake: f32,
    /// Swings per second.
    pub slosh_speed: f32,
    /// How quickly the swinging dies down. At 1 it stops without swinging back.
    pub slosh_fade: f32,
}

impl Default for LanternStyle {
    fn default() -> Self {
        Self {
            glow_asleep: 0.12,
            glow_awake: 2.5,
            slosh_speed: 1.1,
            slosh_fade: 0.12,
        }
    }
}

impl Section for LanternStyle {
    const NAME: &str = "lantern";
    const TITLE: &str = "Lantern";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.slider("Markings asleep", &mut self.glow_asleep, 0.0..=10.0);
        panel.slider("Markings awake", &mut self.glow_awake, 0.0..=10.0);
        panel.slider("Slosh speed", &mut self.slosh_speed, 0.2..=4.0);
        panel.slider("Slosh fade", &mut self.slosh_fade, 0.0..=1.0);
    }
}

/// How far it is on its way to being awake or asleep.
#[derive(Default)]
struct State {
    /// 0 is asleep, 1 is fully awake.
    wake: f32,
    slosh: Slosh,
}

/// The liquid's surface as a weight on a spring: it always pulls back to level, overshoots, and
/// loses a little speed all the time.
#[derive(Debug, Default)]
struct Slosh {
    tilt: Vec2,
    speed: Vec2,
}

impl Slosh {
    /// `rest` is the tilt at which the spring stops pulling.
    fn step(&mut self, rest: Vec2, style: &LanternStyle) {
        let swing = std::f32::consts::TAU * style.slosh_speed;
        let pull = (rest - self.tilt) * swing * swing;
        let drag = self.speed * 2.0 * style.slosh_fade * swing;
        // Moving with the new speed instead of the old one keeps the swing from growing by itself.
        self.speed += (pull - drag) * STEP;
        self.tilt += self.speed * STEP;
    }
}

impl State {
    /// Shows the state in the components that the engine draws.
    fn show(
        &self,
        lantern: &Lantern,
        style: &LanternStyle,
        filling: &mut Filling,
        glow: &mut Glow,
    ) {
        let wake = self.wake;
        // Starts and stops gently.
        let eased = wake * wake * (3.0 - 2.0 * wake);
        filling.level = lantern.asleep + (lantern.awake - lantern.asleep) * eased;
        filling.tilt = self.slosh.tilt;
        glow.strength = style.glow_asleep + (style.glow_awake - style.glow_asleep) * wake;
    }
}

/// Gives the lantern of a new scene its state.
pub fn prepare(world: &mut World, ctx: &Context) {
    let Some((entity, _)) = find(world) else {
        return;
    };
    let mut state = State::default();
    let style = ctx.style.get::<LanternStyle>();
    for (lantern, filling, glow) in world.query_mut::<(&mut Lantern, &mut Filling, &mut Glow)>() {
        // While the scene is edited, the player's choice counts.
        lantern.lit |= ctx.flag("awake") && !ctx.scene_edited();
        state.wake = f32::from(u8::from(lantern.lit));
        state.show(lantern, style, filling, glow);
    }
    // It was there a moment ago.
    let _ = world.insert_one(entity, state);
}

/// The lantern and the middle of its floor.
pub fn find(world: &World) -> Option<(Entity, Vec3)> {
    let mut lanterns = world.query::<(Entity, &Transform, &Lantern)>();
    let (entity, place, _) = lanterns.iter().next()?;
    Some((entity, place.position))
}

#[cfg(test)]
pub fn is_awake(world: &World) -> bool {
    world.query::<&Lantern>().iter().any(|lantern| lantern.lit)
}

/// What E would do for someone who stands there.
pub fn hint(world: &World, feet: Vec3) -> Option<&'static str> {
    let mut lanterns = world.query::<(&Transform, &Lantern)>();
    let (place, lantern) = lanterns.iter().next()?;
    let away = (place.position - feet).with_y(0.0).length();
    (away < REACH).then_some(match lantern.lit {
        true => "E   Let the lantern sleep",
        false => "E   Wake the lantern",
    })
}

/// `touched` switches between asleep and awake. `pushing` is the velocity of someone who leans on it.
pub fn update(world: &mut World, ctx: &mut Context, touched: bool, pushing: Option<Vec3>) {
    let style = ctx.style.get::<LanternStyle>().clone();
    for (place, lantern, state, filling, glow) in world.query_mut::<(
        &Transform,
        &mut Lantern,
        &mut State,
        &mut Filling,
        &mut Glow,
    )>() {
        if touched {
            lantern.lit = !lantern.lit;
            ctx.play(if lantern.lit { "wake" } else { "sleep" }, place.position);
            let away = (place.position - ctx.focus).with_y(0.0);
            let nudge = away.normalize_or_zero();
            state.slosh.speed += Vec2::new(nudge.x, nudge.z) * 1.2;
        }
        let step = STEP / WAKE_SECONDS;
        state.wake += if lantern.lit { step } else { -step };
        state.wake = state.wake.clamp(0.0, 1.0);
        // Leaning on the lantern tips it slightly, and letting go sets the liquid swinging.
        let rest = pushing.map_or(Vec2::ZERO, |v| Vec2::new(v.x, v.z) * 0.06);
        state.slosh.step(rest, &style);
        state.show(lantern, &style, filling, glow);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liquid_swings_past_level_and_settles() {
        let style = LanternStyle {
            slosh_speed: 1.0,
            slosh_fade: 0.1,
            ..Default::default()
        };
        let mut slosh = Slosh {
            tilt: Vec2::new(0.3, 0.0),
            speed: Vec2::ZERO,
        };
        let mut lowest = f32::MAX;
        for _ in 0..600 {
            slosh.step(Vec2::ZERO, &style);
            lowest = lowest.min(slosh.tilt.x);
        }
        assert!((-0.3..-0.15).contains(&lowest), "{lowest}");
        assert!(slosh.tilt.length() < 0.01, "{}", slosh.tilt);
    }
}
