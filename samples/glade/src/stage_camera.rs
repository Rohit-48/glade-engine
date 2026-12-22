//! A camera that only leans in. The glade is built like a stage, seen from one side.

use engine::{camera::Camera, prelude::*, time::approach};

/// Radians turned per pixel of mouse movement.
const LOOK_SPEED: f32 = 0.003;
/// How quickly the camera glides to where it should be, see `approach`.
const FOLLOW_SPEED: f32 = 4.0;
/// Up close, the camera looks at this height above the character's feet.
const CHARACTER_MIDDLE: f32 = 0.5;

/// Limits of the camera, from the scene file. It belongs to the object that the camera follows.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StageCamera {
    /// Share of the character's movement that the camera copies.
    pub follow: f32,
    /// How far the right mouse button turns it to each side.
    pub orbit_degrees: f32,
    /// Lowest and highest angle above the horizon.
    pub tilt_degrees: (f32, f32),
    /// Nearest and furthest distance, compared to the starting distance. The first is below 1.
    pub zoom: (f32, f32),
}

impl Default for StageCamera {
    fn default() -> Self {
        Self {
            follow: 0.5,
            orbit_degrees: 24.0,
            tilt_degrees: (10.0, 34.0),
            zoom: (0.5, 1.1),
        }
    }
}

/// Follows the character and lets the player look around a little.
pub struct FollowCamera {
    limits: StageCamera,
    /// What the camera looks at when the character is at its starting point.
    look_at: Vec3,
    /// The starting distance and view.
    distance: f32,
    start_yaw: f32,
    fov_y: f32,
    /// Where the character started.
    home: Vec3,
    /// What the player asked for, and what the camera shows on its way there.
    wanted: View,
    shown: View,
}

#[derive(Clone, Copy)]
struct View {
    /// Compared to the start.
    orbit: f32,
    tilt: f32,
    zoom: f32,
    center: Vec3,
}

impl FollowCamera {
    pub fn new(start: Camera, look_at: Vec3, limits: StageCamera, home: Vec3) -> Self {
        let back = start.position - look_at;
        let distance = back.length();
        let view = View {
            orbit: 0.0,
            tilt: (back.y / distance).asin(),
            zoom: 1.0,
            center: look_at,
        };
        Self {
            limits,
            look_at,
            distance,
            start_yaw: back.x.atan2(back.z),
            fov_y: start.fov_y,
            home,
            wanted: view,
            shown: view,
        }
    }

    /// Takes over how the player had turned another camera.
    pub fn keep_view(&mut self, other: &Self) {
        (self.wanted, self.shown) = (other.wanted, other.shown);
    }

    /// Goes to a character that is suddenly somewhere else, without gliding there.
    pub fn jump(&mut self, character: Vec3) -> Camera {
        self.step(&mut Input::default(), character);
        self.shown = self.wanted;
        self.step(&mut Input::default(), character)
    }

    /// Right mouse drag turns, the wheel zooms.
    pub fn step(&mut self, input: &mut Input, character: Vec3) -> Camera {
        let look = input.take_look() * LOOK_SPEED;
        let (limits, wanted) = (&self.limits, &mut self.wanted);
        let orbit = limits.orbit_degrees.to_radians();
        let tilt = limits.tilt_degrees;
        let tilt = (tilt.0.to_radians(), tilt.1.to_radians());
        wanted.orbit = (wanted.orbit - look.x).clamp(-orbit, orbit);
        wanted.tilt = (wanted.tilt + look.y).clamp(tilt.0, tilt.1);
        wanted.zoom =
            (wanted.zoom * (-0.12 * input.take_scroll()).exp()).clamp(limits.zoom.0, limits.zoom.1);
        // The whole scene from the starting distance, the character itself from close by.
        let overview = self.look_at + (character - self.home) * limits.follow;
        let close = ((1.0 - wanted.zoom) / (1.0 - limits.zoom.0)).clamp(0.0, 1.0);
        wanted.center = overview.lerp(character + Vec3::Y * CHARACTER_MIDDLE, close);

        let (t, shown) = (approach(FOLLOW_SPEED), &mut self.shown);
        shown.orbit += (wanted.orbit - shown.orbit) * t;
        shown.tilt += (wanted.tilt - shown.tilt) * t;
        shown.zoom += (wanted.zoom - shown.zoom) * t;
        shown.center = shown.center.lerp(wanted.center, t);
        self.camera()
    }

    /// What it shows right now.
    pub fn camera(&self) -> Camera {
        let shown = &self.shown;
        let (yaw_sin, yaw_cos) = (self.start_yaw + shown.orbit).sin_cos();
        let (tilt_sin, tilt_cos) = shown.tilt.sin_cos();
        let back = Vec3::new(yaw_sin * tilt_cos, tilt_sin, yaw_cos * tilt_cos);
        let position = shown.center + back * self.distance * shown.zoom;
        Camera::looking_at(position, shown.center, self.fov_y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follow_camera_starts_at_the_scene_camera_and_respects_its_limits() {
        let look_at = Vec3::new(1.0, 1.0, 0.0);
        let start = Camera::looking_at(Vec3::new(2.0, 4.0, 10.0), look_at, 0.6);
        let limits = StageCamera {
            follow: 0.5,
            orbit_degrees: 23.0,
            tilt_degrees: (6.0, 46.0),
            zoom: (0.5, 1.2),
        };
        let mut follow = FollowCamera::new(start, look_at, limits, Vec3::ZERO);
        let still = follow.step(&mut Input::default(), Vec3::ZERO);
        assert!(still.position.distance(start.position) < 1e-4);
        assert!(still.forward().distance(start.forward()) < 1e-4);

        // Pull hard at everything while the character walks away.
        let mut end = still;
        for _ in 0..600 {
            let mut input = Input::default();
            input.looking = true;
            input.mouse_motion((-500.0, 500.0));
            input.mouse_wheel(5.0);
            end = follow.step(&mut input, Vec3::X * 4.0);
        }
        let center = Vec3::new(4.0, CHARACTER_MIDDLE, 0.0);
        let back = end.position - center;
        assert!((back.length() - start.position.distance(look_at) * 0.5).abs() < 0.01);
        assert!((back.y / back.length()).asin() - 46f32.to_radians() < 0.001);
        assert!((back.x.atan2(back.z) - (1.0f32.atan2(10.0) + 23f32.to_radians())).abs() < 0.01);
    }
}
