//! How a game appears on the screen: how often and how finely it is drawn, and where its window is.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// How the game is shown. A game that wants something else than the defaults sets this, usually from
/// what the player has chosen, see `App::choice`.
#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    /// The most pictures per second. None draws as many as the screen can show.
    pub frame_limit: Option<u32>,
    /// Size of the world's picture compared to the window, from 0.25 to 1. Smaller is quicker to draw
    /// and less sharp. Text always stays sharp.
    pub resolution: f32,
    /// Keeps the window in front of all others.
    pub on_top: bool,
}

impl Default for Screen {
    fn default() -> Self {
        Self {
            frame_limit: None,
            resolution: 1.0,
            on_top: false,
        }
    }
}

impl Screen {
    /// The size of the world's picture in a window of this size.
    pub(crate) fn scaled((width, height): (u32, u32), resolution: f32) -> (u32, u32) {
        let scale = |pixels: u32| ((pixels as f32 * resolution).round() as u32).max(1);
        (scale(width), scale(height))
    }

    pub(crate) fn resolution(&self) -> f32 {
        // Something that is no number can't be drawn either.
        match self.resolution.is_nan() {
            true => 1.0,
            false => self.resolution.clamp(0.25, 1.0),
        }
    }
}

/// Spreads frames evenly when there is a limit.
pub(crate) struct Pace {
    next: Instant,
}

impl Pace {
    pub fn new(now: Instant) -> Self {
        Self { next: now }
    }

    /// When the next frame is due. None means now.
    pub fn wait(&mut self, now: Instant, limit: Option<u32>) -> Option<Instant> {
        let period = Duration::from_secs(1) / limit?.max(1);
        if now < self.next {
            return Some(self.next);
        }
        // A frame that is a little late doesn't shift the ones after it. After a long break it starts anew.
        self.next += period;
        if self.next <= now {
            self.next = now + period;
        }
        None
    }
}

/// Where the window was, in pixels of the whole desktop.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Place {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

impl Place {
    /// Whether its title bar can be grabbed on one of the monitors. One of them may be gone since the last
    /// time.
    pub fn is_reachable(&self, mut monitors: impl Iterator<Item = Place>) -> bool {
        const SMALLEST: u32 = 160;
        // Where the middle of the title bar is, more or less.
        let (x, y) = (
            i64::from(self.x) + i64::from(self.width / 2),
            i64::from(self.y) + 12,
        );
        let holds = |monitor: Place| {
            let (left, top) = (i64::from(monitor.x), i64::from(monitor.y));
            (left..left + i64::from(monitor.width)).contains(&x)
                && (top..top + i64::from(monitor.height)).contains(&y)
        };
        self.width >= SMALLEST && self.height >= SMALLEST && monitors.any(holds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_limit_holds_on_a_faster_screen() {
        let start = Instant::now();
        let mut pace = Pace::new(start);
        // The loop looks 1000 times per second whether a frame is due.
        let mut frames = Vec::new();
        for ms in 0..2000 {
            let now = start + Duration::from_millis(ms);
            match pace.wait(now, Some(30)) {
                None => frames.push(ms),
                Some(next) => assert!(next > now),
            }
        }
        assert!((60..=61).contains(&frames.len()), "{}", frames.len());
        assert!(frames.windows(2).all(|pair| pair[1] - pair[0] >= 33));

        // It doesn't catch up after a break.
        let later = start + Duration::from_secs(60);
        assert_eq!(pace.wait(later, Some(30)), None);
        assert!(pace.wait(later, Some(30)).is_some());
        assert_eq!(pace.wait(later, None), None);
    }

    #[test]
    fn a_window_only_returns_to_a_place_that_can_be_seen() {
        let monitor = |x| Place {
            x,
            width: 1920,
            height: 1080,
            ..Default::default()
        };
        let window = |x, y| Place {
            x,
            y,
            width: 960,
            height: 540,
            maximized: false,
        };
        let both = [monitor(0), monitor(-1920)];
        let is_reachable = |place: Place, count| place.is_reachable(both.into_iter().take(count));
        assert!(is_reachable(window(100, 100), 1));
        assert!(is_reachable(window(-1500, 0), 2));
        // The second monitor is gone.
        assert!(!is_reachable(window(-1500, 0), 1));
        assert!(!is_reachable(window(100, -300), 1));
        assert!(!is_reachable(window(100, 1075), 1));
        assert!(!is_reachable(Place::default(), 1));
    }
}
