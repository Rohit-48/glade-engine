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
    pointer: Option<Vec2>,
    clicked: bool,
    /// Where the mouse was at that click, which may be over before the game looks.
    clicked_at: Option<Vec2>,
    /// The mouse is on a button or panel, which gets it instead of the game.
    pub(crate) pointer_on_ui: bool,
    /// The mouse turns the view instead of pointing at things, see `FirstPerson`.
    pub(crate) caught: bool,
}

impl Input {
    pub fn key(&mut self, event: &KeyEvent) {
        if let PhysicalKey::Code(code) = event.physical_key {
            match event.state {
                ElementState::Pressed => self.press(code),
                ElementState::Released => self.release(code),
            }
        }
    }

    pub fn press(&mut self, code: KeyCode) {
        // Holding a key makes the system send it again and again. Only the first one counts.
        if self.held.insert(code) {
            self.pressed.insert(code);
        }
    }

    pub fn release(&mut self, code: KeyCode) {
        self.held.remove(&code);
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
        if self.looking || self.caught {
            self.look += Vec2::new(x as f32, y as f32);
        }
    }

    /// Mouse movement since the last call. Taking it resets it, so no movement counts twice.
    pub fn take_look(&mut self) -> Vec2 {
        std::mem::take(&mut self.look)
    }

    /// Mouse movement that nobody has taken yet.
    pub(crate) fn look(&self) -> Vec2 {
        self.look
    }

    /// Whether the mouse turns the view. It is hidden then, and always points at the middle of the picture.
    pub fn is_caught(&self) -> bool {
        self.caught
    }

    /// Moves the mouse to a place on the screen, in the units of `Camera::project`.
    pub fn point_at(&mut self, place: Option<Vec2>) {
        self.pointer = place;
    }

    /// Where the mouse is, in the units of `Camera::project`. None while it is outside the window or
    /// on something of the user interface. `Context::pointer_ray` turns it into a line of sight. Until
    /// `take_click` it stays where a click was, so ask for it first.
    pub fn pointer(&self) -> Option<Vec2> {
        if self.caught {
            return Some(Vec2::ZERO);
        }
        let pointer = self.pointer.filter(|_| !self.pointer_on_ui);
        self.clicked_at.or(pointer)
    }

    /// Presses the left mouse button.
    pub fn click(&mut self) {
        (self.clicked, self.clicked_at) = (true, self.pointer);
    }

    /// True once for every click with the left mouse button.
    pub fn take_click(&mut self) -> bool {
        self.clicked_at = None;
        std::mem::take(&mut self.clicked)
    }

    /// -1, 0 or 1, depending on which of two opposite keys is held.
    pub fn axis(&self, negative: KeyCode, positive: KeyCode) -> f32 {
        let held = |code| f32::from(u8::from(self.held.contains(&code)));
        held(positive) - held(negative)
    }

    /// Forgets all keys and the mouse. A window that loses focus never hears about key releases.
    pub fn clear(&mut self) {
        *self = Self {
            // That is up to the game, and the window lets go of the mouse anyway without the focus.
            caught: self.caught,
            ..Default::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_stays_where_it_was_until_it_is_taken() {
        let mut input = Input::default();
        input.point_at(Some(Vec2::X));
        input.click();
        input.point_at(None);
        assert_eq!(input.pointer(), Some(Vec2::X));
        assert!(input.take_click());
        assert_eq!(input.pointer(), None);
        assert!(!input.take_click());
    }

    #[test]
    fn a_caught_mouse_turns_the_view_and_points_at_the_middle() {
        let mut input = Input::default();
        input.point_at(Some(Vec2::X));
        input.mouse_motion((5.0, 0.0));
        assert_eq!(input.take_look(), Vec2::ZERO);
        input.caught = true;
        input.mouse_motion((5.0, -2.0));
        assert_eq!(input.pointer(), Some(Vec2::ZERO));
        assert_eq!(input.take_look(), Vec2::new(5.0, -2.0));
        input.mouse_motion((1.0, 0.0));
        input.clear();
        assert_eq!((input.is_caught(), input.take_look()), (true, Vec2::ZERO));
    }
}
