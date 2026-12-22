//! The simulated world. For now only the camera and the wind move.

use crate::{camera::Camera, input::Input, time::STEP};

pub struct Sim {
    previous_camera: Camera,
    camera: Camera,
    steps: u64,
}

/// What the renderer needs to know about one moment in time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snapshot {
    pub camera: Camera,
    /// Simulated seconds since the start.
    pub time: f32,
}

impl Sim {
    pub fn new(camera: Camera) -> Self {
        Self {
            previous_camera: camera,
            camera,
            steps: 0,
        }
    }

    /// Advances the world by exactly one `time::STEP`.
    pub fn step(&mut self, input: &mut Input) {
        self.previous_camera = self.camera;
        self.camera.fly(input);
        self.steps += 1;
    }

    /// The world between the previous step (alpha 0) and the current one (alpha 1).
    pub fn snapshot(&self, alpha: f32) -> Snapshot {
        Snapshot {
            camera: self.previous_camera.lerp(&self.camera, alpha),
            time: (self.steps as f32 + alpha - 1.0) * STEP,
        }
    }
}
