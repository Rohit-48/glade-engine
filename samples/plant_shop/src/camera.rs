//! The view into the shop. It turns and zooms a little, but always looks through the window.

use engine::{camera::Camera, prelude::*, time::approach};

/// Radians turned per pixel of mouse movement.
const LOOK_SPEED: f32 = 0.003;
/// How quickly the camera glides to where it should be, see `approach`.
const GLIDE: f32 = 6.0;

/// Limits of the camera, from the scene file.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ShopCamera {
    /// How far the right mouse button turns it to each side.
    pub orbit_degrees: f32,
    /// How far up and down.
    pub tilt_degrees: f32,
    /// Nearest and furthest distance, compared to the start.
    pub zoom: (f32, f32),
}

impl Default for ShopCamera {
    fn default() -> Self {
        Self {
            orbit_degrees: 14.0,
            tilt_degrees: 7.0,
            zoom: (0.6, 1.1),
        }
    }
}

/// Where the camera is, compared to the start: turned, tilted and zoomed.
type Offset = Vec3;
const START: Offset = Vec3::new(0.0, 0.0, 1.0);

pub struct View {
    limits: ShopCamera,
    start: Camera,
    look_at: Vec3,
    wanted: Offset,
    shown: Offset,
}

impl View {
    pub fn new(start: Camera, look_at: Vec3, limits: ShopCamera) -> Self {
        Self {
            limits,
            start,
            look_at,
            wanted: START,
            shown: START,
        }
    }

    pub fn step(&mut self, input: &mut Input) -> Camera {
        let look = input.take_look() * LOOK_SPEED;
        let zoom = (-0.12 * input.take_scroll()).exp();
        let (orbit, tilt) = (
            self.limits.orbit_degrees.to_radians(),
            self.limits.tilt_degrees.to_radians(),
        );
        let (nearest, furthest) = self.limits.zoom;
        self.wanted = Vec3::new(
            (self.wanted.x - look.x).clamp(-orbit, orbit),
            (self.wanted.y + look.y).clamp(-tilt, tilt),
            (self.wanted.z * zoom).clamp(nearest, furthest),
        );
        self.shown = self.shown.lerp(self.wanted, approach(GLIDE));
        self.camera()
    }

    fn camera(&self) -> Camera {
        if self.shown == START {
            return self.start;
        }
        let back = self.start.position - self.look_at;
        // Turns around the up axis, then tilts around the axis that points to the right.
        let turn = Quat::from_rotation_y(self.shown.x);
        let right = Vec3::Y.cross(back).normalize();
        let tilt = Quat::from_axis_angle(right, -self.shown.y);
        let position = self.look_at + turn * tilt * back * self.shown.z;
        Camera::looking_at(position, self.look_at, self.start.fov_y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_stays_within_its_limits() {
        let limits = ShopCamera::default();
        let start = Camera::looking_at(Vec3::new(-5.0, 12.0, 10.0), Vec3::ZERO, 0.5);
        let mut view = View::new(start, Vec3::ZERO, limits.clone());
        assert_eq!(view.step(&mut Input::default()), start);

        for (wanted, expected) in [(100.0, limits.zoom.1), (0.01, limits.zoom.0)] {
            view.wanted = Vec3::new(9.0, 9.0, wanted);
            for _ in 0..600 {
                view.step(&mut Input::default());
            }
            let camera = view.camera();
            let share = camera.position.length() / start.position.length();
            assert!((share - expected).abs() < 0.01, "{share}");
            let turned = (camera.yaw - start.yaw).abs().to_degrees();
            assert!((turned - limits.orbit_degrees).abs() < 0.1, "{turned}");
            let tilted = (camera.pitch - start.pitch).abs().to_degrees();
            assert!((tilted - limits.tilt_degrees).abs() < 0.1, "{tilted}");
        }
    }
}
