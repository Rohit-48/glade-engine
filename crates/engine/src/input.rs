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
    /// Keys that went down since they were last asked for.
    pressed: HashSet<KeyCode>,
    /// True while the right mouse button is held.
    pub looking: bool,
    look: Vec2,
    scroll: f32,
}

impl Input {
    pub fn key(&mut self, event: &KeyEvent) {
        if let PhysicalKey::Code(code) = event.physical_key {
            match event.state {
                ElementState::Pressed => self.press(code),
                ElementState::Released => {
                    self.held.remove(&code);
                }
            }
        }
    }

    pub fn press(&mut self, code: KeyCode) {
        // Holding a key makes the system send it again and again. Only the first one counts.
        if self.held.insert(code) {
            self.pressed.insert(code);
        }
    }

    /// True once for every time the key goes down.
    pub fn take_press(&mut self, code: KeyCode) -> bool {
        self.pressed.remove(&code)
    }

    /// Turns of the mouse wheel. Positive is away from you.
    pub fn mouse_wheel(&mut self, turns: f32) {
        self.scroll += turns;
    }

    pub fn take_scroll(&mut self) -> f32 {
        std::mem::take(&mut self.scroll)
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
