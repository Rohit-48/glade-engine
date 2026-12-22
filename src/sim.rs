//! The simulated world. For now only the camera, its focus and the wind move.

use glam::Vec3;

use crate::{camera::Camera, input::Input, time::STEP};

/// The focus never comes closer than this.
const NEAREST_FOCUS: f32 = 1.0;

pub struct Sim {
    /// The point that the camera keeps sharp.
    pub subject: Vec3,
    previous_camera: Camera,
    camera: Camera,
    previous_focus: f32,
    focus: f32,
    steps: u64,
}

/// What the renderer needs to know about one moment in time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snapshot {
    pub camera: Camera,
    /// Distance along the view direction that is sharp.
    pub focus_distance: f32,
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
            steps: 0,
        }
    }

    /// Advances the world by exactly one `time::STEP`. The higher `focus_speed`, the sooner the
    /// focus catches up with the subject.
    pub fn step(&mut self, input: &mut Input, focus_speed: f32) {
        self.previous_camera = self.camera;
        self.camera.fly(input);
        self.previous_focus = self.focus;
        let wanted = distance_ahead(&self.camera, self.subject);
        // Looking away from the subject keeps the last focus.
        if wanted > NEAREST_FOCUS {
            // Closes the same share of the gap every step, so it starts fast and lands softly.
            self.focus += (wanted - self.focus) * (1.0 - (-focus_speed * STEP).exp());
        }
        self.steps += 1;
    }

    /// The world between the previous step (alpha 0) and the current one (alpha 1).
    pub fn snapshot(&self, alpha: f32) -> Snapshot {
        Snapshot {
            camera: self.previous_camera.lerp(&self.camera, alpha),
            focus_distance: self.previous_focus + (self.focus - self.previous_focus) * alpha,
            time: (self.steps as f32 + alpha - 1.0) * STEP,
        }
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

    #[test]
    fn focus_glides_to_a_new_subject() {
        let camera = Camera::looking_at(Vec3::ZERO, Vec3::NEG_Z, 0.6);
        let mut sim = Sim::new(camera, Vec3::new(3.0, 0.0, -10.0));
        let mut focus = || {
            sim.step(&mut Input::default(), 4.0);
            sim.snapshot(1.0).focus_distance
        };
        assert!((focus() - 10.0).abs() < 1e-4, "sideways doesn't count");

        sim.subject = Vec3::new(0.0, 0.0, -20.0);
        let mut last = 10.0;
        for _ in 0..180 {
            sim.step(&mut Input::default(), 4.0);
            let now = sim.snapshot(1.0).focus_distance;
            assert!(now >= last && now - last < 1.0, "from {last} to {now}");
            last = now;
        }
        assert!((last - 20.0).abs() < 0.1);

        // Behind the camera.
        sim.subject = Vec3::new(0.0, 0.0, 5.0);
        sim.step(&mut Input::default(), 4.0);
        assert_eq!(sim.snapshot(1.0).focus_distance, last);
    }
}
