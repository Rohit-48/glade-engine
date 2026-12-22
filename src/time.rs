//! Fixed timestep: the simulation always advances in equal steps, whatever the frame rate.

/// Length of one simulation step in seconds.
pub const STEP: f32 = 1.0 / 60.0;

/// Longest frame we try to catch up on. After a long stall (a breakpoint, a dragged window) the
/// simulation slows down instead of running hundreds of steps at once.
const MAX_FRAME: f64 = 0.25;

/// Share of the remaining distance to cover in one step when something glides to a goal.
///
/// It closes the same share of the gap every step, so it starts fast and lands softly. The
/// exponential makes the result independent of the length of a step. At a speed of 3 it covers 95%
/// of the way in a second.
pub fn approach(speed: f32) -> f32 {
    1.0 - (-speed * STEP).exp()
}

#[derive(Default)]
pub struct FixedStep {
    /// Real time not yet simulated. Always less than one step after `advance`.
    leftover: f64,
}

impl FixedStep {
    /// Adds real time and returns how many steps to run now.
    pub fn advance(&mut self, elapsed: f64) -> u32 {
        self.leftover += elapsed.min(MAX_FRAME);
        let steps = (self.leftover / f64::from(STEP)).floor();
        self.leftover -= steps * f64::from(STEP);
        steps as u32
    }

    /// How far we are into the next step, from 0 to 1. Rendering blends the last two states by it.
    pub fn alpha(&self) -> f32 {
        (self.leftover / f64::from(STEP)) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_rate_does_not_depend_on_frame_rate() {
        for fps in [24.0, 60.0, 120.0, 144.0] {
            let mut clock = FixedStep::default();
            let frames = (fps * 10.0) as u32;
            let steps: u32 = (0..frames).map(|_| clock.advance(1.0 / fps)).sum();
            assert!((599..=600).contains(&steps), "{steps} steps at {fps} fps");
            assert!((0.0..=1.0).contains(&clock.alpha()));
        }
    }

    #[test]
    fn long_stall_is_capped() {
        assert!(FixedStep::default().advance(60.0) <= 15);
    }
}
