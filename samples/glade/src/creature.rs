//! The creature that the player walks with.

use std::sync::Arc;

use engine::{
    Blend, Start,
    animation::{Pose, Skeleton},
    prelude::*,
    scene::Area,
    time::approach,
};

/// Units per second.
const WALK_SPEED: f32 = 2.8;
/// How quickly the character reaches its speed and turns, see `approach`.
const AGILITY: f32 = 10.0;
const GRAVITY: f32 = 14.0;
/// The lantern reacts after this share of the interact clip.
const TOUCH: f32 = 0.5;
/// Steps are only heard above this share of the walking speed.
const AUDIBLE_WALK: f32 = 0.3;
/// Seconds in which the interact clip takes over from the others, and gives way again.
const CROSSFADE: f32 = 0.15;

const BODY: Walker = Walker {
    radius: 0.36,
    half_height: 0.05,
    step_height: 0.25,
    max_slope_degrees: 52.0,
};

/// From the scene file.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Creature {
    /// How far it gets in one cycle of its walk clip.
    pub stride: f32,
    /// It cannot leave this circle.
    pub walk_area: Area,
}

impl Default for Creature {
    fn default() -> Self {
        Self {
            stride: 0.8,
            walk_area: Area::default(),
        }
    }
}

#[derive(Default)]
struct Motion {
    /// Along the ground.
    velocity: Vec3,
    /// Downwards.
    falling: f32,
    /// Turn around the up axis in radians. 0 faces -Z, like the camera.
    yaw: f32,
}

/// The clips of its skeleton, and how far each has played.
struct Animator {
    idle_clip: usize,
    walk_clip: usize,
    interact_clip: usize,
    /// Seconds.
    idle: f32,
    /// Cycles. It advances with the distance covered instead of with time, so feet don't slide.
    walk: f32,
    /// 0 is standing, 1 is full walking speed.
    walking: f32,
    /// Seconds, while the character is touching the lantern.
    interact: Option<f32>,
}

impl Animator {
    fn new(skeleton: &Skeleton) -> Result<Self> {
        Ok(Self {
            idle_clip: skeleton.clip("idle")?,
            walk_clip: skeleton.clip("walk")?,
            interact_clip: skeleton.clip("interact")?,
            idle: 0.0,
            walk: 0.0,
            walking: 0.0,
            interact: None,
        })
    }

    fn pose(&self, skeleton: &Skeleton) -> Pose {
        let cycle = skeleton.duration(self.idle_clip);
        let idle = skeleton.sample(self.idle_clip, self.idle.rem_euclid(cycle));
        let phase = self.walk.rem_euclid(1.0);
        let walk = skeleton.sample(self.walk_clip, phase * skeleton.duration(self.walk_clip));
        let mut pose = idle.blend(&walk, self.walking);
        if let Some(time) = self.interact {
            let left = skeleton.duration(self.interact_clip) - time;
            let share = (time.min(left) / CROSSFADE).clamp(0.0, 1.0);
            pose = pose.blend(&skeleton.sample(self.interact_clip, time), share);
        }
        pose
    }
}

/// Puts it on the ground. Returns where a new game starts and where it stands now, which is
/// somewhere else in a saved game. None if the scene has no creature.
pub fn prepare(world: &mut World, ctx: &Context) -> Result<Option<(Vec3, Vec3)>> {
    let mut found = None;
    for (entity, start, place, pose, skeleton, creature) in world.query_mut::<(
        Entity,
        &Start,
        &mut Transform,
        Option<&mut Pose>,
        Option<&Arc<Skeleton>>,
        &Creature,
    )>() {
        let to_ground = |place| ctx.physics().drop_to_ground(&BODY, place);
        let home = to_ground(start.0.position);
        place.position = if place.position == start.0.position {
            home
        } else {
            // The scene may have changed since then. Lifted a little, in case the ground rose.
            to_ground(keep_inside(place.position, &creature.walk_area) + Vec3::Y * 0.1)
        };
        let motion = Motion {
            yaw: place.rotation.to_euler(engine::glam::EulerRot::YXZ).0,
            ..Default::default()
        };
        place.rotation = Quat::from_rotation_y(motion.yaw);
        place.scale = Vec3::splat(place.scale.y);
        // A model without a skeleton just glides along.
        let animator = match (skeleton, pose) {
            (Some(skeleton), Some(pose)) => {
                let animator = Animator::new(skeleton)?;
                *pose = animator.pose(skeleton);
                Some(animator)
            }
            _ => None,
        };
        found = Some((entity, (home, place.position), motion, animator));
    }
    let Some((entity, places, motion, animator)) = found else {
        return Ok(None);
    };
    world.insert_one(entity, motion)?;
    if let Some(animator) = animator {
        world.insert_one(entity, animator)?;
    }
    Ok(Some(places))
}

/// Where it stands, and its turn around the up axis.
pub fn find(world: &World) -> Option<(Vec3, f32)> {
    let mut query = world.query::<(&Transform, &Motion)>();
    let (place, motion) = query.iter().next()?;
    Some((place.position, motion.yaw))
}

/// Plays the interact clip when `start` is true. Returns true in the step in which the character
/// touches the lantern.
pub fn interact(world: &mut World, start: bool) -> bool {
    let mut query = world
        .query_mut::<(&mut Animator, &Arc<Skeleton>)>()
        .into_iter();
    let Some((animator, skeleton)) = query.next() else {
        return start;
    };
    let playing = &mut animator.interact;
    let Some(time) = *playing else {
        *playing = start.then_some(0.0);
        return false;
    };
    let length = skeleton.duration(animator.interact_clip);
    let next = time + STEP;
    *playing = (next < length).then_some(next);
    let touch = length * TOUCH;
    time < touch && next >= touch
}

pub fn is_interacting(world: &World) -> bool {
    let mut animators = world.query::<&Animator>();
    animators.iter().any(|a| a.interact.is_some())
}

/// Moves it. `wish` is right and forward as seen by the camera. Returns the velocity with which it
/// pushes against the lantern.
pub fn walk(
    world: &mut World,
    ctx: &mut Context,
    wish: Vec2,
    lantern: Option<(Entity, Vec3)>,
) -> Option<Vec3> {
    let mut pushing = None;
    // It stands still and looks at the lantern while touching it.
    let interacting = is_interacting(world);
    let wish = if interacting { Vec2::ZERO } else { wish };
    let forward = Quat::from_rotation_y(ctx.camera.yaw) * Vec3::NEG_Z;
    let right = forward.cross(Vec3::Y);
    // Normalised, so walking diagonally is not faster.
    let wish = (right * wish.x + forward * wish.y).normalize_or_zero() * WALK_SPEED;
    for (place, motion, creature, animator) in world.query_mut::<(
        &mut Transform,
        &mut Motion,
        &Creature,
        Option<(&mut Animator, &mut Pose, &Arc<Skeleton>)>,
    )>() {
        let before = place.position;
        motion.velocity += (wish - motion.velocity) * approach(AGILITY);
        if motion.velocity.length() < 0.01 {
            motion.velocity = Vec3::ZERO;
        }
        motion.falling += GRAVITY * STEP;
        let movement = (motion.velocity + Vec3::NEG_Y * motion.falling) * STEP;
        let walked = ctx.physics().walk(&BODY, before, movement);
        if walked.grounded {
            motion.falling = 0.0;
        }
        place.position = keep_inside(walked.feet, &creature.walk_area);

        if motion.velocity.length() > 0.2 {
            let wanted = (-motion.velocity.x).atan2(-motion.velocity.z);
            motion.yaw += shortest_turn(motion.yaw, wanted) * approach(AGILITY);
            if lantern.is_some_and(|(entity, _)| walked.touched.contains(&entity)) {
                pushing = Some(motion.velocity);
            }
        }
        if interacting && let Some((_, lantern)) = lantern {
            let to = lantern - place.position;
            let wanted = (-to.x).atan2(-to.z);
            motion.yaw += shortest_turn(motion.yaw, wanted) * approach(AGILITY);
        }
        place.rotation = Quat::from_rotation_y(motion.yaw);
        if let Some((animator, pose, skeleton)) = animator {
            // The distance really covered: pushing against a rock is not walking.
            let distance = (place.position - before).with_y(0.0).length();
            animator.idle += STEP;
            let landed = (animator.walk * 2.0).floor();
            animator.walk += distance / creature.stride.max(0.01);
            let walking = (distance / (WALK_SPEED * STEP)).min(1.0);
            animator.walking += (walking - animator.walking) * approach(AGILITY);
            // One foot lands at the start of the walk clip and the other in the middle.
            if (animator.walk * 2.0).floor() > landed && animator.walking > AUDIBLE_WALK {
                ctx.play("step", place.position);
            }
            *pose = animator.pose(skeleton);
        }
    }
    pushing
}

/// Seen from above, moves a point back to the rim of the area if it is outside.
fn keep_inside(point: Vec3, area: &Area) -> Vec3 {
    let from_center = (point - area.center).with_y(0.0);
    (area.center + from_center.clamp_length_max(area.radius)).with_y(point.y)
}

/// Turn from one angle to another, at most half a circle.
fn shortest_turn(from: f32, to: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (to - from + PI).rem_euclid(TAU) - PI
}

#[cfg(test)]
mod tests {
    use engine::{Runner, glam::Mat4};

    use super::*;
    use crate::{app, game::Glade, lantern};

    fn demo() -> Runner<Glade> {
        app().headless(Glade::default(), &[]).unwrap()
    }

    /// Returns the names and places of all sounds on the way.
    fn run(game: &mut Runner<Glade>, steps: u32) -> Vec<(String, Option<Vec3>)> {
        let mut heard = Vec::new();
        for _ in 0..steps {
            game.step().unwrap();
            heard.extend_from_slice(game.ctx.played());
        }
        heard
    }

    fn feet(game: &Runner<Glade>) -> Vec3 {
        find(&game.world).unwrap().0
    }

    fn put(game: &mut Runner<Glade>, feet: Vec3) {
        let feet = game.ctx.physics().drop_to_ground(&BODY, feet);
        for (place, _) in game.world.query_mut::<(&mut Transform, &Motion)>() {
            place.position = feet;
        }
    }

    /// Cycles walked, and the share of the walk clip.
    fn moves(game: &Runner<Glade>) -> (f32, f32) {
        let mut animators = game.world.query::<&Animator>();
        let animator = animators.iter().next().unwrap();
        (animator.walk, animator.walking)
    }

    #[test]
    fn turns_take_the_short_way() {
        assert!((shortest_turn(3.0, -3.0) - 0.283).abs() < 0.001);
        assert!((shortest_turn(-3.0 + 12.0 * std::f32::consts::PI, 3.0) + 0.283).abs() < 0.001);
    }

    #[test]
    fn stands_still_until_told_to_walk() {
        let mut game = demo();
        let (start, camera) = (feet(&game), game.ctx.camera);
        run(&mut game, 120);
        assert!(start.distance(feet(&game)) < 0.03);
        assert!(camera.position.distance(game.ctx.camera.position) < 0.03);
    }

    #[test]
    fn never_leaves_the_glade() {
        for key in [KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD] {
            let mut game = demo();
            let mut creatures = game.world.query::<&Creature>();
            let area = creatures.iter().next().unwrap().walk_area;
            drop(creatures);
            game.ctx.input.press(key);
            run(&mut game, 600);
            let end = feet(&game);
            let distance = (end - area.center).with_y(0.0).length();
            assert!(distance <= area.radius + 0.001, "{key:?}: {end}");
            assert!((-1.0..4.0).contains(&end.y), "{key:?}: {end}");
        }
    }

    #[test]
    fn slab_leads_back_up_to_the_lit_rock() {
        let mut game = demo();
        let top = feet(&game);
        put(&mut game, Vec3::new(-2.0, 3.0, 3.6));
        for _ in 0..180 {
            walk(&mut game.world, &mut game.ctx, Vec2::Y, None);
            if feet(&game).y > top.y - 0.3 {
                return;
            }
        }
        panic!("stuck at {}, the top is {top}", feet(&game));
    }

    #[test]
    fn the_lantern_is_solid() {
        let mut game = demo();
        let (_, lantern) = lantern::find(&game.world).unwrap();
        put(&mut game, lantern + Vec3::new(0.0, 3.0, 4.0));
        assert!((feet(&game).y - lantern.y).abs() < 0.6);
        let found = lantern::find(&game.world);
        let mut pushed = false;
        for _ in 0..120 {
            pushed |= walk(&mut game.world, &mut game.ctx, Vec2::Y, found).is_some();
        }
        assert!(pushed);
        assert!(feet(&game).z > lantern.z + 0.6, "inside: {}", feet(&game));
    }

    #[test]
    fn walking_to_the_lantern_and_pressing_e_wakes_it() {
        let mut game = demo();
        // Too far away.
        game.ctx.input.press(KeyCode::KeyE);
        run(&mut game, 1);
        assert_eq!(
            (game.game.hint, lantern::is_awake(&game.world)),
            (None, false)
        );
        let level = |game: &Runner<Glade>| {
            let mut fillings = game.world.query::<&Filling>();
            fillings.iter().next().unwrap().level
        };
        let asleep = level(&game);

        let (_, bottom) = lantern::find(&game.world).unwrap();
        // Steers like a player would, by looking at where the lantern is.
        for _ in 0..900 {
            if game.game.hint.is_some() {
                break;
            }
            let to = bottom - feet(&game);
            let input = &mut game.ctx.input;
            input.clear();
            if to.x.abs() > 0.3 {
                input.press(if to.x > 0.0 {
                    KeyCode::KeyD
                } else {
                    KeyCode::KeyA
                });
            }
            if to.z.abs() > 0.3 {
                input.press(if to.z > 0.0 {
                    KeyCode::KeyS
                } else {
                    KeyCode::KeyW
                });
            }
            run(&mut game, 1);
        }
        assert!(game.game.hint.is_some(), "stuck at {}", feet(&game));

        game.ctx.input.clear();
        game.ctx.input.press(KeyCode::KeyE);
        run(&mut game, 5);
        assert_eq!((game.game.hint, level(&game)), (None, asleep));
        let heard = run(&mut game, 240);
        assert_eq!(heard, [("wake".to_owned(), Some(bottom))]);
        assert!(level(&game) > asleep + 0.4);
    }

    #[test]
    fn walking_moves_the_legs_and_standing_stops_them() {
        let mut game = demo();
        run(&mut game, 30);
        assert!(moves(&game).0 < 0.05, "{}", moves(&game).0);

        let start = feet(&game);
        game.ctx.input.press(KeyCode::KeyS);
        let heard = run(&mut game, 40);
        let (walk, walking) = moves(&game);
        assert!(walking > 0.6, "{walking}");
        let cycles = feet(&game).distance(start) / 0.8;
        assert!((cycles * 0.7..cycles * 1.1).contains(&walk), "{walk}");
        assert!(heard.iter().all(|(name, _)| name == "step"));
        let heard = heard.len() as f32;
        assert!((heard - 2.0 * walk).abs() <= 1.0, "{heard} steps");

        game.ctx.input.clear();
        run(&mut game, 60);
        assert!(moves(&game).1 < 0.02);
    }

    #[test]
    fn animation_never_jumps() {
        let mut game = demo();
        interact(&mut game.world, true);
        let places = |game: &Runner<Glade>| -> Vec<Vec3> {
            let mut poses = game.world.query::<(&Pose, &Arc<Skeleton>)>();
            let (pose, skeleton) = poses.iter().next().unwrap();
            let point = Vec3::new(0.1, 0.7, -0.2);
            let joints: Vec<Mat4> = skeleton.matrices(pose);
            joints.iter().map(|j| j.transform_point3(point)).collect()
        };
        let mut last = places(&game);
        for step in 0..200 {
            if step == 100 {
                game.ctx.input.press(KeyCode::KeyS);
            }
            run(&mut game, 1);
            let now = places(&game);
            // A swinging foot is quick, but a clip that starts or stops without a crossfade is worse.
            for (a, b) in last.iter().zip(&now) {
                assert!(a.distance(*b) < 0.16, "step {step}: {a} {b}");
            }
            last = now;
        }
    }

    #[test]
    fn clips_loop_without_a_jump() {
        let game = demo();
        let mut animators = game.world.query::<(&Animator, &Arc<Skeleton>)>();
        let (animator, skeleton) = animators.iter().next().unwrap();
        for clip in [animator.idle_clip, animator.walk_clip] {
            let length = skeleton.duration(clip);
            let places = |time| -> Vec<Vec3> {
                let joints = skeleton.matrices(&skeleton.sample(clip, time));
                let point = Vec3::new(0.2, 0.5, -0.2);
                joints.iter().map(|j| j.transform_point3(point)).collect()
            };
            let farthest = |other: Vec<Vec3>| {
                let pairs = places(0.0).into_iter().zip(other);
                pairs.map(|(a, b)| a.distance(b)).fold(0.0, f32::max)
            };
            assert!(farthest(places(length)) < 1e-3);
            assert!(farthest(places(length * 0.3)) > 0.01);
        }
    }

    #[test]
    fn a_saved_game_continues_in_the_same_place() {
        let mut game = app().headless(Glade::default(), &["awake"]).unwrap();
        game.ctx.input.press(KeyCode::KeyS);
        run(&mut game, 90);
        game.ctx.input.clear();
        run(&mut game, 300);
        let mut new = demo();
        new.load_game(game.saved_game().unwrap()).unwrap();
        run(&mut new, 1);
        let start = feet(&new);
        assert!(feet(&game).distance(start) < 0.05);
        assert!(game.ctx.camera.position.distance(new.ctx.camera.position) < 0.1);
        assert!(lantern::is_awake(&new.world));
        // The world starts out moving normally, without a jolt.
        run(&mut new, 60);
        assert!(start.distance(feet(&new)) < 0.03);
    }

    #[test]
    fn a_save_from_far_away_ends_up_inside_the_glade() {
        let mut saved = engine::SavedGame::new("demo");
        let place = Transform {
            position: Vec3::new(900.0, 1.0, 0.0),
            ..Default::default()
        };
        saved.set("creature", "transform", &place).unwrap();
        let mut game = demo();
        game.load_game(saved).unwrap();
        run(&mut game, 60);
        assert!((-1.0..4.0).contains(&feet(&game).y), "{}", feet(&game));
    }

    #[test]
    fn editing_the_scene_keeps_the_game_going() {
        let mut game = demo();
        game.ctx.input.press(KeyCode::KeyS);
        run(&mut game, 90);
        let (before, camera) = (feet(&game), game.ctx.camera);
        game.reload_scene().unwrap();
        assert!(before.distance(feet(&game)) < 0.2);
        assert!(camera.position.distance(game.ctx.camera.position) < 1e-4);
    }
}
