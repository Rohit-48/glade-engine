//! The simulated world. For now only the camera, its focus, the wind and the liquid move.

use glam::{Vec2, Vec3};
use winit::keyboard::KeyCode;

use crate::{
    camera::Camera,
    input::Input,
    style::{Liquid, Style},
    time::STEP,
};

/// The focus never comes closer than this.
const NEAREST_FOCUS: f32 = 1.0;

pub struct Sim {
    /// The point that the camera keeps sharp.
    pub subject: Vec3,
    previous_camera: Camera,
    camera: Camera,
    previous_focus: f32,
    focus: f32,
    previous_slosh: Vec2,
    slosh: Slosh,
    steps: u64,
}

/// What the renderer needs to know about one moment in time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snapshot {
    pub camera: Camera,
    /// Distance along the view direction that is sharp.
    pub focus_distance: f32,
    /// How steeply the liquid's surface rises towards +X and +Z.
    pub slosh: Vec2,
    /// Simulated seconds since the start.
    pub time: f32,
}

impl Sim {
    pub fn new(camera: Camera, subject: Vec3) -> Self {
        let focus = distance_ahead(&camera, subject).max(NEAREST_FOCUS);
        Self {
            subject,
            previous_camera: camera,
            camera,
            previous_focus: focus,
            focus,
            previous_slosh: Vec2::ZERO,
            slosh: Slosh::default(),
            steps: 0,
        }
    }

    /// Advances the world by exactly one `time::STEP`.
    pub fn step(&mut self, input: &mut Input, style: &Style) {
        self.previous_camera = self.camera;
        self.camera.fly(input);
        self.previous_focus = self.focus;
        let wanted = distance_ahead(&self.camera, self.subject);
        // Looking away from the subject keeps the last focus.
        if wanted > NEAREST_FOCUS {
            // Closes the same share of the gap every step, so it starts fast and lands softly.
            self.focus += (wanted - self.focus) * (1.0 - (-style.focus.speed * STEP).exp());
        }
        // Milestone 8 replaces these keys with the character bumping into the lantern.
        let pushed = Vec2::X * input.axis(KeyCode::KeyG, KeyCode::KeyF) * 0.35;
        self.previous_slosh = self.slosh.tilt;
        self.slosh.step(pushed, &style.liquid);
        self.steps += 1;
    }

    /// The world between the previous step (alpha 0) and the current one (alpha 1).
    pub fn snapshot(&self, alpha: f32) -> Snapshot {
        Snapshot {
            camera: self.previous_camera.lerp(&self.camera, alpha),
            focus_distance: self.previous_focus + (self.focus - self.previous_focus) * alpha,
            slosh: self.previous_slosh.lerp(self.slosh.tilt, alpha),
            time: (self.steps as f32 + alpha - 1.0) * STEP,
        }
    }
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
    fn step(&mut self, rest: Vec2, style: &Liquid) {
        let swing = std::f32::consts::TAU * style.slosh_speed;
        let pull = (rest - self.tilt) * swing * swing;
        let drag = self.speed * 2.0 * style.slosh_fade * swing;
        // Moving with the new speed instead of the old one keeps the swing from growing by itself.
        self.speed += (pull - drag) * STEP;
        self.tilt += self.speed * STEP;
    }
}

/// How far away a point is along the view direction. This is what depth of field works with, so
/// everything on a plane parallel to the screen is equally sharp.
fn distance_ahead(camera: &Camera, point: Vec3) -> f32 {
    (point - camera.position).dot(camera.forward())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style() -> Style {
        Style::load(&crate::asset_path("style.ron")).unwrap()
    }

    #[test]
    fn liquid_swings_past_level_and_settles() {
        let liquid = Liquid {
            slosh_speed: 1.0,
            slosh_fade: 0.1,
            ..style().liquid
        };
        let mut slosh = Slosh {
            tilt: Vec2::new(0.3, 0.0),
            speed: Vec2::ZERO,
        };
        let mut lowest = f32::MAX;
        for _ in 0..600 {
            slosh.step(Vec2::ZERO, &liquid);
            lowest = lowest.min(slosh.tilt.x);
        }
        assert!((-0.3..-0.15).contains(&lowest), "{lowest}");
        assert!(slosh.tilt.length() < 0.01, "{}", slosh.tilt);
    }

    #[test]
    fn focus_glides_to_a_new_subject() {
        let mut style = style();
        style.focus.speed = 4.0;
        let camera = Camera::looking_at(Vec3::ZERO, Vec3::NEG_Z, 0.6);
        let mut sim = Sim::new(camera, Vec3::new(3.0, 0.0, -10.0));
        let mut focus = || {
            sim.step(&mut Input::default(), &style);
            sim.snapshot(1.0).focus_distance
        };
        assert!((focus() - 10.0).abs() < 1e-4, "sideways doesn't count");

        sim.subject = Vec3::new(0.0, 0.0, -20.0);
        let mut last = 10.0;
        for _ in 0..180 {
            sim.step(&mut Input::default(), &style);
            let now = sim.snapshot(1.0).focus_distance;
            assert!(now >= last && now - last < 1.0, "from {last} to {now}");
            last = now;
        }
        assert!((last - 20.0).abs() < 0.1);

        // Behind the camera.
        sim.subject = Vec3::new(0.0, 0.0, 5.0);
        sim.step(&mut Input::default(), &style);
        assert_eq!(sim.snapshot(1.0).focus_distance, last);
    }
}
