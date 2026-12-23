//! Seeing the world through somebody's eyes, and walking with the keys and the mouse.

use std::f32::consts::{PI, TAU};

use anyhow::Result;
use glam::{Quat, Vec2, Vec3};
use hecs::World;
use serde::Deserialize;
use winit::keyboard::KeyCode;

use super::Walker;
use crate::{
    camera::Camera,
    game::{Context, Plugin, Setup},
    time::STEP,
    transform::Transform,
};

const MOUSE_SPEED: &str = "Mouse speed";
const FIELD_OF_VIEW: &str = "Field of view";
const HEAD_MOVEMENT: &str = "Head movement";
const MOVES: &str = "On";

/// Radians per unit of mouse movement, at a mouse speed of 100 %.
const TURN: f32 = 0.0022;
/// How fast walking starts and stops, and how fast the eyes follow a step up or down, per second.
const QUICKNESS: f32 = 12.0;
const GRAVITY: f32 = 9.81;
/// How far the head moves up and sideways while walking, in units.
const BOB: Vec2 = Vec2::new(0.012, 0.018);

/// Shows the world through the `Eyes` of one object. W, A, S and D or the arrow keys walk, and the mouse
/// looks around. The game has to use the plugin `Physics` too. Players choose the speed of the mouse, the
/// field of view and whether the head moves in the settings.
pub struct FirstPerson;

/// The player sees through the eyes of this object, which faces along its +Z. The mouse is caught and hidden
/// except in menus, and while the eyes are `busy`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Eyes {
    /// Above the feet.
    pub height: f32,
    /// Units per second.
    pub speed: f32,
    /// How far two steps go, one with each foot.
    pub stride: f32,
    /// How wide somebody is, from the middle.
    pub radius: f32,
    /// Highest step that needs no jump.
    pub step_height: f32,
    /// Steepest ground to walk on.
    pub max_slope_degrees: f32,
    /// How far up they look when they arrive somewhere. Less than 0 is down.
    pub first_pitch_degrees: f32,
    /// A sound of `audio.ron` for every step.
    pub footstep: Option<String>,
    /// Set this while the player reads or chooses something: the mouse is free, and nobody walks.
    pub busy: bool,
    #[serde(skip)]
    motion: Motion,
}

/// What changes with every step.
#[derive(Debug, Clone, Default, PartialEq)]
struct Motion {
    /// Units per second along the ground.
    velocity: Vec3,
    /// Units per second downwards.
    falling: f32,
    walked: f32,
    /// Whether there is ground under the feet. It is looked for again as soon as they move.
    is_down: bool,
    /// How far the eyes are still behind after a step up or down.
    behind: f32,
    /// Somebody has put them somewhere else.
    is_moved: bool,
}

impl Default for Eyes {
    fn default() -> Self {
        Self {
            height: 1.6,
            speed: 2.5,
            stride: 1.4,
            radius: 0.25,
            step_height: 0.25,
            max_slope_degrees: 45.0,
            first_pitch_degrees: 0.0,
            footstep: None,
            busy: false,
            motion: Motion::default(),
        }
    }
}

impl Eyes {
    /// Call this after putting somebody somewhere else. They look ahead there, at once.
    pub fn arrive(&mut self) {
        self.motion = Motion {
            is_moved: true,
            ..Default::default()
        };
    }

    /// How much of the full speed somebody walks with, from 0 to 1.
    pub fn pace(&self) -> f32 {
        (self.motion.velocity.length() / self.speed.max(0.01)).min(1.0)
    }

    /// How many strides somebody has walked so far. The part after the point says where the feet are.
    pub fn strides(&self) -> f32 {
        self.motion.walked / self.stride.max(0.01)
    }

    fn walker(&self) -> Walker {
        // The round ends of the capsule are as high as they are wide.
        let half_height = (self.height / 2.0 - self.radius).max(0.01);
        Walker {
            radius: self.radius,
            half_height,
            step_height: self.step_height,
            max_slope_degrees: self.max_slope_degrees,
        }
    }

    /// Where the eyes are, seen from the feet: straight up, and moving a little with each step if asked for.
    fn place(&self, yaw: f32, moves: bool) -> Vec3 {
        let mut place = Vec3::Y * (self.height - self.motion.behind);
        if moves {
            // The body swings from one foot to the other once per stride. It is lowest when a foot touches
            // the ground, which happens twice.
            let angle = self.strides() * TAU;
            let bob = Vec2::new(angle.sin(), -(2.0 * angle).cos()) * BOB * self.pace();
            place += Quat::from_rotation_y(yaw) * bob.extend(0.0);
        }
        place
    }
}

impl Plugin for FirstPerson {
    fn name(&self) -> &'static str {
        "FirstPerson"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        setup.component::<Eyes>("eyes");
        setup.number(MOUSE_SPEED, (20.0, 300.0, 100.0), 5.0, " %");
        setup.number(FIELD_OF_VIEW, (60.0, 110.0, 85.0), 1.0, "°");
        setup.choice(HEAD_MOVEMENT, &["Off", MOVES]);
        Ok(())
    }

    fn loaded(&mut self, world: &mut World, ctx: &mut Context) {
        for (eyes, place) in world.query_mut::<(&Eyes, &Transform)>() {
            ctx.camera = straight_ahead(eyes, place, field_of_view(ctx));
        }
    }

    fn step(&mut self, world: &mut World, ctx: &mut Context) {
        let turn = TURN * ctx.settings.number(MOUSE_SPEED) / 100.0;
        let mut is_caught = false;
        for (eyes, place) in world.query_mut::<(&mut Eyes, &mut Transform)>() {
            // Whoever has opened a menu sees what they change there at once.
            ctx.camera.fov_y = field_of_view(ctx);
            if std::mem::take(&mut eyes.motion.is_moved) {
                ctx.camera = straight_ahead(eyes, place, ctx.camera.fov_y);
                ctx.cut();
            }
            if !ctx.flying {
                is_caught = !eyes.busy && !ctx.paused && !ctx.needs_mouse;
                if is_caught {
                    let look = ctx.input.take_look();
                    ctx.camera.turn(look * turn);
                }
            }
            if !ctx.paused {
                walk(eyes, place, ctx, is_caught);
            }
            let moves = ctx.settings.choice(HEAD_MOVEMENT) == MOVES;
            ctx.camera.position = place.position + eyes.place(ctx.camera.yaw, moves);
            if !ctx.flying {
                ctx.shown = ctx.camera;
            }
        }
        ctx.input.caught = is_caught;
        ctx.quick_look = is_caught.then_some(turn);
    }
}

/// What somebody sees who has just appeared.
fn straight_ahead(eyes: &Eyes, place: &Transform, fov_y: f32) -> Camera {
    let ahead = place.rotation * Vec3::Z;
    Camera {
        position: place.position + eyes.place(0.0, false),
        yaw: (-ahead.x).atan2(-ahead.z),
        pitch: eyes.first_pitch_degrees.to_radians(),
        fov_y,
    }
}

/// The settings talk about the width of the view, as most games do, on a screen of 16:9. The camera needs its
/// height. Half of either is the far side of a right triangle, whose other side is the distance to the screen.
fn field_of_view(ctx: &Context) -> f32 {
    let half_width = (ctx.settings.number(FIELD_OF_VIEW).to_radians() / 2.0).tan();
    2.0 * (half_width * 9.0 / 16.0).atan()
}

fn walk(eyes: &mut Eyes, place: &mut Transform, ctx: &mut Context, may_walk: bool) {
    let yaw = ctx.camera.yaw;
    // The camera looks along -Z, and people face along +Z.
    let rotation = Quat::from_rotation_y(yaw + PI);
    // `q` and `-q` are the same direction. Whoever didn't turn keeps their exact numbers, so that a saved game
    // doesn't change by being loaded. The dot product of two rotations is the cosine of half the angle between
    // them, so this is 0.16 degrees.
    if place.rotation.dot(rotation).abs() < 1.0 - 1e-6 {
        place.rotation = rotation;
    }
    let input = &ctx.input;
    let wanted = match may_walk {
        true => Vec3::new(
            input.axis(KeyCode::KeyA, KeyCode::KeyD)
                + input.axis(KeyCode::ArrowLeft, KeyCode::ArrowRight),
            0.0,
            input.axis(KeyCode::KeyW, KeyCode::KeyS)
                + input.axis(KeyCode::ArrowUp, KeyCode::ArrowDown),
        ),
        false => Vec3::ZERO,
    };
    // Walking diagonally is not faster.
    let wanted = Quat::from_rotation_y(yaw) * wanted.clamp_length_max(1.0) * eyes.speed;
    // The same share of what is missing is made up for in every step. That is fast at first and then gentle.
    let share = 1.0 - (-QUICKNESS * STEP).exp();
    let motion = &mut eyes.motion;
    motion.velocity = motion.velocity.lerp(wanted, share);
    if wanted == Vec3::ZERO && motion.velocity.length() < 0.01 {
        motion.velocity = Vec3::ZERO;
    }
    let stands = motion.velocity == Vec3::ZERO;
    if stands && motion.is_down {
        motion.behind *= 1.0 - share;
        return;
    }
    motion.falling += GRAVITY * STEP;

    let movement = (motion.velocity - Vec3::Y * motion.falling) * STEP;
    let before = place.position;
    let walker = eyes.walker();
    let walked = ctx.physics().walk(&walker, before, movement);
    let motion = &mut eyes.motion;
    motion.is_down = walked.grounded;
    let mut moved = walked.feet - before;
    // The physics keeps a small gap to everything, and would push the feet around in it for ever.
    if stands && walked.grounded && moved.length() < 1e-3 {
        moved = Vec3::ZERO;
    }
    place.position = before + moved;

    motion.behind *= 1.0 - share;
    if walked.grounded {
        motion.falling = 0.0;
        // The feet are up at once, and the eyes glide after them.
        motion.behind += moved.y;
    }
    // Along a wall, only the part of the speed that goes along it is left.
    let flat = Vec3::new(moved.x, 0.0, moved.z);
    motion.velocity = (flat / STEP).clamp_length_max(motion.velocity.length());
    let steps_before = (motion.walked / eyes.stride * 2.0).floor();
    motion.walked += flat.length();
    let steps = (motion.walked / eyes.stride * 2.0).floor();
    if steps > steps_before
        && walked.grounded
        && ctx.has_sounds()
        && let Some(sound) = &eyes.footstep
    {
        ctx.play(sound, place.position);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eyes(walked: f32, pace: f32) -> Eyes {
        let mut eyes = Eyes::default();
        eyes.motion.walked = walked * eyes.stride;
        eyes.motion.velocity = Vec3::X * pace * eyes.speed;
        eyes
    }

    #[test]
    fn the_head_moves_only_while_walking_and_only_if_asked_for() {
        let still = Vec3::Y * Eyes::default().height;
        assert_eq!(eyes(0.3, 0.0).place(1.0, true), still);
        assert_eq!(eyes(0.3, 1.0).place(1.0, false), still);
        // Lowest when a foot is put down, which happens twice per stride, and highest in between.
        let height = |strides| eyes(strides, 1.0).place(0.0, true).y - still.y;
        for (strides, expected) in [(0.0, -BOB.y), (0.25, BOB.y), (0.5, -BOB.y), (0.75, BOB.y)] {
            assert!((height(strides) - expected).abs() < 1e-5, "{strides}");
        }
        // To the right first, then to the left, seen from wherever somebody looks.
        for (strides, side) in [(0.25, 1.0), (0.75, -1.0)] {
            let quarter_left = eyes(strides, 1.0).place(PI / 2.0, true);
            assert!(
                (quarter_left.z + side * BOB.x).abs() < 1e-5,
                "{quarter_left}"
            );
        }
    }
}
