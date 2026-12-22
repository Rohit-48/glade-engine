//! The simulated world. For now only the camera moves.

use crate::{camera::Camera, input::Input};

pub struct Sim {
    previous_camera: Camera,
    camera: Camera,
}

/// What the renderer needs to know about one moment in time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snapshot {
    pub camera: Camera,
}

impl Sim {
    pub fn new(camera: Camera) -> Self {
        Self {
            previous_camera: camera,
            camera,
        }
    }

    /// Advances the world by exactly one `time::STEP`.
    pub fn step(&mut self, input: &mut Input) {
        self.previous_camera = self.camera;
        self.camera.fly(input);
    }

    /// The world between the previous step (alpha 0) and the current one (alpha 1).
    pub fn snapshot(&self, alpha: f32) -> Snapshot {
        Snapshot {
            camera: self.previous_camera.lerp(&self.camera, alpha),
        }
    }
}
