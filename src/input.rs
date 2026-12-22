//! Keyboard and mouse state, read by the simulation once per step.

use std::collections::HashSet;

use glam::Vec2;
use winit::{
    event::{ElementState, KeyEvent},
    keyboard::{KeyCode, PhysicalKey},
};

#[derive(Default)]
pub struct Input {
    held: HashSet<KeyCode>,
    /// True while the right mouse button is held.
    pub looking: bool,
    look: Vec2,
}

impl Input {
    pub fn key(&mut self, event: &KeyEvent) {
        if let PhysicalKey::Code(code) = event.physical_key {
            match event.state {
                ElementState::Pressed => self.held.insert(code),
                ElementState::Released => self.held.remove(&code),
            };
        }
    }

    pub fn mouse_motion(&mut self, (x, y): (f64, f64)) {
        if self.looking {
            self.look += Vec2::new(x as f32, y as f32);
        }
    }

    /// Mouse movement since the last call. Taking it resets it, so no movement counts twice.
    pub fn take_look(&mut self) -> Vec2 {
        std::mem::take(&mut self.look)
    }

    /// -1, 0 or 1, depending on which of two opposite keys is held.
    pub fn axis(&self, negative: KeyCode, positive: KeyCode) -> f32 {
        let held = |code| f32::from(u8::from(self.held.contains(&code)));
        held(positive) - held(negative)
    }

    /// Forgets everything. A window that loses focus never hears about key releases.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}
