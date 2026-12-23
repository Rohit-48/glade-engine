//! Camera maths and the development fly camera.

use glam::{
    Mat4, Vec2, Vec3, Vec4,
    camera::rh::{proj::directx, view},
};
use winit::keyboard::KeyCode;

use crate::{input::Input, pick::Ray, time::STEP};

/// Anything closer than this is cut off.
pub const NEAR: f32 = 0.05;
/// Units per second.
const FLY_SPEED: f32 = 3.0;
/// Radians turned per pixel of mouse movement.
const LOOK_SPEED: f32 = 0.003;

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

    /// Turns points as the camera sees them, with +X to the right, +Y up and -Z ahead, into points of the world.
    pub fn matrix(&self) -> Mat4 {
        Mat4::from_translation(self.position)
            * Mat4::from_rotation_y(self.yaw)
            * Mat4::from_rotation_x(self.pitch)
    }

    /// World space to clip space. wgpu uses DirectX-style clip space on every backend: y points
    /// up and depth runs from 0 to 1. Depth is reversed, so the near plane is 1 and infinity is 0.
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let view = view::look_to_mat4(self.position, self.forward(), Vec3::Y);
        directx::perspective_infinite_reverse(self.fov_y, aspect, NEAR) * view
    }

    /// Where a point is on the screen: x from -1 (left) to 1 (right), y from -1 (bottom) to 1 (top).
    /// None if it is behind the camera.
    pub fn project(&self, point: Vec3, aspect: f32) -> Option<Vec2> {
        let ahead = self.distance_ahead(point) > NEAR;
        ahead.then(|| self.view_proj(aspect).project_point3(point).truncate())
    }

    /// The line of sight through a point of the screen, the opposite of `project`.
    ///
    /// One unit in front of the camera, the picture is a rectangle that is 2 tan(fov / 2) high. The
    /// ray goes from the camera through a point of that rectangle.
    pub fn ray(&self, screen: Vec2, aspect: f32) -> Ray {
        let forward = self.forward();
        let right = forward.cross(Vec3::Y).normalize();
        let up = right.cross(forward);
        let half_height = (self.fov_y / 2.0).tan();
        let sideways = right * screen.x * half_height * aspect + up * screen.y * half_height;
        Ray {
            origin: self.position,
            direction: (forward + sideways).normalize(),
        }
    }

    /// How far away a point is along the view direction. This is what depth of field works with, so
    /// everything on a plane parallel to the screen is equally sharp.
    pub fn distance_ahead(&self, point: Vec3) -> f32 {
        (point - self.position).dot(self.forward())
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

    /// Turns the view by the way that the mouse has moved, in radians: +X to the right, +Y down.
    pub fn turn(&mut self, look: Vec2) {
        self.yaw -= look.x;
        // Straight up or down would make "right" undefined.
        self.pitch = (self.pitch - look.y).clamp(-1.5, 1.5);
    }

    /// One step of free flight: WASD to move, Q and E for down and up, right mouse drag to look.
    pub fn fly(&mut self, input: &mut Input) {
        self.turn(input.take_look() * LOOK_SPEED);
        let forward = self.forward();
        let right = forward.cross(Vec3::Y).normalize();
        let movement = forward * input.axis(KeyCode::KeyS, KeyCode::KeyW)
            + right * input.axis(KeyCode::KeyA, KeyCode::KeyD)
            + Vec3::Y * input.axis(KeyCode::KeyQ, KeyCode::KeyE);
        // Normalised, so moving diagonally is not faster.
        self.position += movement.normalize_or_zero() * FLY_SPEED * STEP;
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
    fn a_ray_goes_through_what_is_seen_there() {
        let camera = Camera::looking_at(CAMERA.position, Vec3::new(4.0, 0.0, -3.0), 0.8);
        for point in [Vec3::new(3.0, 1.0, -2.0), Vec3::new(5.0, 0.0, 0.5)] {
            let ray = camera.ray(camera.project(point, 1.5).unwrap(), 1.5);
            let nearest = ray.at((point - ray.origin).dot(ray.direction));
            assert!(nearest.distance(point) < 1e-3, "{nearest} {point}");
        }
        let behind = camera.position - camera.forward();
        assert_eq!(camera.project(behind, 1.5), None);
    }

    #[test]
    fn the_matrix_puts_things_where_the_camera_sees_them() {
        let camera = Camera::looking_at(CAMERA.position, Vec3::new(4.0, 0.0, -3.0), 0.8);
        let ahead = camera.matrix().transform_point3(Vec3::NEG_Z * 3.0);
        assert!(ahead.distance(camera.position + camera.forward() * 3.0) < 1e-5);
        let right_above = camera.matrix().transform_point3(Vec3::new(0.5, 0.2, -3.0));
        let seen = camera.project(right_above, 1.5).unwrap();
        assert!(seen.x > 0.0 && seen.y > 0.0, "{seen}");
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
