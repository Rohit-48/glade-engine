//! The simulated world. For now that is a camera and one spinning cube.

use glam::Vec3;

use crate::{camera::Camera, input::Input, time::STEP};

/// Radians per second.
const SPIN: f32 = 0.5;

pub struct Sim {
    steps: u32,
    previous_camera: Camera,
    camera: Camera,
}

/// What the renderer needs to know about one moment in time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snapshot {
    pub camera: Camera,
    pub cube_angle: f32,
}

impl Default for Sim {
    fn default() -> Self {
        let camera = Camera {
            position: Vec3::new(0.0, 1.3, 3.6),
            yaw: 0.0,
            pitch: -0.34,
            fov_y: 40f32.to_radians(),
        };
        Self {
            steps: 0,
            previous_camera: camera,
            camera,
        }
    }
}

impl Sim {
    /// Advances the world by exactly one `STEP`.
    pub fn step(&mut self, input: &mut Input) {
        self.steps += 1;
        self.previous_camera = self.camera;
        self.camera.fly(input);
    }

    /// The world between the previous step (alpha 0) and the current one (alpha 1).
    pub fn snapshot(&self, alpha: f32) -> Snapshot {
        let steps = (self.steps as f32 - 1.0 + alpha).max(0.0);
        Snapshot {
            camera: self.previous_camera.lerp(&self.camera, alpha),
            cube_angle: steps * STEP * SPIN,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_join_up_between_steps() {
        let (mut sim, mut input) = (Sim::default(), Input::default());
        sim.step(&mut input);
        let end_of_step = sim.snapshot(1.0);
        sim.step(&mut input);
        assert_eq!(end_of_step, sim.snapshot(0.0));
    }
}
