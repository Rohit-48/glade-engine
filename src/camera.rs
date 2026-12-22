//! Camera maths, the follow camera and the development fly camera.

use glam::{
    Mat4, Vec3, Vec4,
    camera::rh::{proj::directx, view},
};
use winit::keyboard::KeyCode;

use crate::{
    input::Input,
    time::{STEP, approach},
};

/// Anything closer than this is cut off.
pub const NEAR: f32 = 0.05;
const FLY_SPEED: f32 = 3.0;
/// Radians turned per pixel of mouse movement.
const LOOK_SPEED: f32 = 0.003;
/// How quickly the follow camera catches up, see `approach`.
const FOLLOW_SPEED: f32 = 4.0;
/// Height above its feet at which a close camera looks at the character.
const CHARACTER_MIDDLE: f32 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub position: Vec3,
    /// Turn around the up axis in radians. 0 looks along -Z, positive turns left.
    pub yaw: f32,
    /// Look up or down in radians.
    pub pitch: f32,
    /// Vertical field of view in radians.
    pub fov_y: f32,
}

impl Camera {
    pub fn looking_at(position: Vec3, target: Vec3, fov_y: f32) -> Self {
        let direction = (target - position).normalize_or(Vec3::NEG_Z);
        Self {
            position,
            yaw: (-direction.x).atan2(-direction.z),
            pitch: direction.y.asin(),
            fov_y,
        }
    }

    pub fn forward(&self) -> Vec3 {
        let (yaw_sin, yaw_cos) = self.yaw.sin_cos();
        let (pitch_sin, pitch_cos) = self.pitch.sin_cos();
        Vec3::new(-yaw_sin * pitch_cos, pitch_sin, -yaw_cos * pitch_cos)
    }

    /// World space to clip space. wgpu uses DirectX-style clip space on every backend: y points
    /// up and depth runs from 0 to 1. Depth is reversed, so the near plane is 1 and infinity is 0.
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let view = view::look_to_mat4(self.position, self.forward(), Vec3::Y);
        directx::perspective_infinite_reverse(self.fov_y, aspect, NEAR) * view
    }

    /// Blends two camera states. Angles are never wrapped, so a plain blend is correct.
    pub fn lerp(&self, next: &Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self {
            position: self.position.lerp(next.position, t),
            yaw: mix(self.yaw, next.yaw),
            pitch: mix(self.pitch, next.pitch),
            fov_y: mix(self.fov_y, next.fov_y),
        }
    }

    /// One step of free flight: WASD to move, Q and E for down and up, right mouse drag to look.
    pub fn fly(&mut self, input: &mut Input) {
        let look = input.take_look() * LOOK_SPEED;
        self.yaw -= look.x;
        // Straight up or down would make "right" undefined.
        self.pitch = (self.pitch - look.y).clamp(-1.5, 1.5);

        let forward = self.forward();
        let right = forward.cross(Vec3::Y).normalize();
        let movement = forward * input.axis(KeyCode::KeyS, KeyCode::KeyW)
            + right * input.axis(KeyCode::KeyA, KeyCode::KeyD)
            + Vec3::Y * input.axis(KeyCode::KeyQ, KeyCode::KeyE);
        // Normalised, so moving diagonally is not faster.
        self.position += movement.normalize_or_zero() * FLY_SPEED * STEP;
    }
}

/// Limits of the follow camera. The glade is built like a stage, so the camera only leans in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraRig {
    /// What the camera looks at when the character is at its starting point.
    pub look_at: Vec3,
    /// How much of the character's movement the camera copies, 0 to 1.
    pub follow: f32,
    /// How far it can turn to each side, in radians.
    pub orbit: f32,
    /// Lowest and highest angle above the horizon, in radians.
    pub tilt: (f32, f32),
    /// Nearest and furthest distance, compared to the starting distance. The first is below 1.
    pub zoom: (f32, f32),
}

/// Follows the character and lets the player look around a little.
pub struct FollowCamera {
    rig: CameraRig,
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
    pub fn new(start: Camera, rig: CameraRig, home: Vec3) -> Self {
        let back = start.position - rig.look_at;
        let distance = back.length();
        let view = View {
            orbit: 0.0,
            tilt: (back.y / distance).asin(),
            zoom: 1.0,
            center: rig.look_at,
        };
        Self {
            rig,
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
        let (rig, wanted) = (&self.rig, &mut self.wanted);
        wanted.orbit = (wanted.orbit - look.x).clamp(-rig.orbit, rig.orbit);
        wanted.tilt = (wanted.tilt + look.y).clamp(rig.tilt.0, rig.tilt.1);
        wanted.zoom =
            (wanted.zoom * (-0.12 * input.take_scroll()).exp()).clamp(rig.zoom.0, rig.zoom.1);
        // The whole scene from the starting distance, the character itself from close by.
        let overview = rig.look_at + (character - self.home) * rig.follow;
        let close = ((1.0 - wanted.zoom) / (1.0 - rig.zoom.0)).clamp(0.0, 1.0);
        wanted.center = overview.lerp(character + Vec3::Y * CHARACTER_MIDDLE, close);

        let (t, shown) = (approach(FOLLOW_SPEED), &mut self.shown);
        shown.orbit += (wanted.orbit - shown.orbit) * t;
        shown.tilt += (wanted.tilt - shown.tilt) * t;
        shown.zoom += (wanted.zoom - shown.zoom) * t;
        shown.center = shown.center.lerp(wanted.center, t);

        let (yaw_sin, yaw_cos) = (self.start_yaw + shown.orbit).sin_cos();
        let (tilt_sin, tilt_cos) = shown.tilt.sin_cos();
        let back = Vec3::new(yaw_sin * tilt_cos, tilt_sin, yaw_cos * tilt_cos);
        let position = shown.center + back * self.distance * shown.zoom;
        Camera::looking_at(position, shown.center, self.fov_y)
    }
}

/// The part of the world a camera can see. There is no far plane, because depth is infinite.
pub struct Frustum([Vec4; 5]);

impl Frustum {
    pub fn new(view_proj: Mat4) -> Self {
        // A point is visible if -w <= x <= w, and so on. Each of these is a plane in world space
        // whose numbers can be read straight from the rows of the matrix.
        let [x, y, z, w] = [0, 1, 2, 3].map(|row| view_proj.row(row));
        Self([w + x, w - x, w + y, w - y, w - z])
    }

    /// False only if the box is completely outside.
    pub fn sees_box(&self, min: Vec3, max: Vec3) -> bool {
        self.0.iter().all(|plane| {
            // If even the corner furthest along the plane's direction is behind it, all are.
            let corner = Vec3::select(plane.truncate().cmpge(Vec3::ZERO), max, min);
            plane.dot(corner.extend(1.0)) >= 0.0
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follow_camera_starts_at_the_scene_camera_and_respects_its_limits() {
        let look_at = Vec3::new(1.0, 1.0, 0.0);
        let start = Camera::looking_at(Vec3::new(2.0, 4.0, 10.0), look_at, 0.6);
        let rig = CameraRig {
            look_at,
            follow: 0.5,
            orbit: 0.4,
            tilt: (0.1, 0.8),
            zoom: (0.5, 1.2),
        };
        let mut follow = FollowCamera::new(start, rig, Vec3::ZERO);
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
        assert!((back.y / back.length()).asin() - 0.8 < 0.001);
        assert!((back.x.atan2(back.z) - (1.0f32.atan2(10.0) + 0.4)).abs() < 0.01);
    }

    #[test]
    fn frustum_keeps_visible_boxes_only() {
        // Looks along -Z from (1, 2, 3).
        let frustum = Frustum::new(CAMERA.view_proj(1.5));
        let sees = |center: Vec3, size| frustum.sees_box(center - size, center + size);
        let ahead = CAMERA.position - Vec3::Z * 10.0;
        assert!(sees(ahead, Vec3::ONE));
        assert!(!sees(CAMERA.position + Vec3::Z * 10.0, Vec3::ONE), "behind");
        for side in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y] {
            assert!(!sees(ahead + side * 30.0, Vec3::ONE), "{side}");
            assert!(sees(ahead + side * 30.0, Vec3::ONE * 28.0), "reaches in");
        }
        assert!(sees(CAMERA.position, Vec3::ONE * 100.0), "camera inside");
    }

    const CAMERA: Camera = Camera {
        position: Vec3::new(1.0, 2.0, 3.0),
        yaw: 0.0,
        pitch: 0.0,
        fov_y: 1.0,
    };

    fn project(camera: &Camera, point: Vec3) -> Vec3 {
        camera.view_proj(1.5).project_point3(point)
    }

    #[test]
    fn depth_is_reversed() {
        let at = |distance: f32| project(&CAMERA, CAMERA.position - Vec3::Z * distance).z;
        assert!((at(NEAR) - 1.0).abs() < 1e-5);
        assert!(at(1.0) > at(2.0));
        assert!(at(1e6) > 0.0 && at(1e6) < 1e-6);
    }

    #[test]
    fn screen_axes_point_right_and_up() {
        let ahead = CAMERA.position - Vec3::Z * 5.0;
        assert!(project(&CAMERA, ahead).truncate().length() < 1e-5);
        assert!(project(&CAMERA, ahead + Vec3::X).x > 0.0);
        assert!(project(&CAMERA, ahead + Vec3::Y).y > 0.0);
    }

    #[test]
    fn field_of_view_reaches_the_screen_edge() {
        let up = (CAMERA.fov_y / 2.0).tan();
        let edge = project(&CAMERA, CAMERA.position + Vec3::new(0.0, up, -1.0));
        assert!((edge.y - 1.0).abs() < 1e-5);
    }

    #[test]
    fn looking_at_faces_the_target() {
        for target in [
            Vec3::ZERO,
            Vec3::new(9.0, 3.0, 1.0),
            Vec3::new(1.0, 0.0, 8.0),
        ] {
            let camera = Camera::looking_at(CAMERA.position, target, 1.0);
            let wanted = (target - CAMERA.position).normalize();
            assert!((camera.forward() - wanted).length() < 1e-5);
        }
    }

    #[test]
    fn positive_yaw_turns_left_and_positive_pitch_looks_up() {
        assert!(Camera { yaw: 0.1, ..CAMERA }.forward().x < 0.0);
        let up = Camera {
            pitch: 0.1,
            ..CAMERA
        };
        assert!(up.forward().y > 0.0);
    }
}
