//! The simulated world: the character, the lantern, the camera and time.

use std::sync::Arc;

use anyhow::{Context, Result};
use glam::{Mat4, Quat, Vec2, Vec3};
use hecs::World;
use winit::keyboard::KeyCode;

use crate::{
    animation::{Skeleton, blend},
    camera::{Camera, FollowCamera},
    input::Input,
    physics::Physics,
    save::Progress,
    scene::{Area, LanternShape, Role, Scene},
    style::{Liquid, Style},
    time::{STEP, approach},
};

/// Units per second.
const WALK_SPEED: f32 = 2.8;
/// How quickly the character reaches its speed and turns, see `approach`.
const AGILITY: f32 = 10.0;
const GRAVITY: f32 = 14.0;
/// The lantern reacts to E within this distance from its middle.
const REACH: f32 = 2.4;
const WAKE_SECONDS: f32 = 2.5;
/// The lantern reacts after this share of the interact clip.
const TOUCH: f32 = 0.5;
/// Steps are only heard above this share of the walking speed.
const AUDIBLE_WALK: f32 = 0.3;
/// Seconds in which the interact clip takes over from the others, and gives way again.
const CROSSFADE: f32 = 0.15;
/// The focus never comes closer than this.
const NEAREST_FOCUS: f32 = 1.0;

// Components. Each entity has the ones it needs.

/// Index of the scene object that shows this entity.
struct Drawn(usize);

#[derive(Clone, Copy)]
struct Place {
    feet: Vec3,
    /// Turn around the up axis in radians. 0 faces -Z, like the camera. It keeps counting past a
    /// full turn, so that blending two steps never spins the long way round.
    yaw: f32,
    scale: f32,
}

/// Where the entity was one step ago. Rendering blends the two.
struct Before(Place);

struct Walker {
    /// Along the ground.
    velocity: Vec3,
    /// Downwards.
    falling: f32,
}

struct Animator {
    skeleton: Arc<Skeleton>,
    idle: usize,
    walk: usize,
    interact: usize,
    now: Moves,
    before: Moves,
}

/// How far each clip has played.
#[derive(Clone, Copy, Default)]
struct Moves {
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
    fn new(skeleton: Arc<Skeleton>) -> Result<Self> {
        Ok(Self {
            idle: skeleton.clip("idle")?,
            walk: skeleton.clip("walk")?,
            interact: skeleton.clip("interact")?,
            skeleton,
            now: Moves::default(),
            before: Moves::default(),
        })
    }

    /// One matrix per joint, between the previous step (alpha 0) and the current one (alpha 1).
    fn joints(&self, alpha: f32) -> Vec<Mat4> {
        let mix = |a: f32, b: f32| a + (b - a) * alpha;
        let (skeleton, before, now) = (&self.skeleton, &self.before, &self.now);
        let cycle = skeleton.duration(self.idle);
        let idle = skeleton.sample(self.idle, mix(before.idle, now.idle).rem_euclid(cycle));
        let phase = mix(before.walk, now.walk).rem_euclid(1.0);
        let walk = skeleton.sample(self.walk, phase * skeleton.duration(self.walk));
        let mut pose = blend(&idle, &walk, mix(before.walking, now.walking));
        if let Some(time) = now.interact {
            let time = mix(before.interact.unwrap_or(time), time);
            let left = skeleton.duration(self.interact) - time;
            let share = (time.min(left) / CROSSFADE).clamp(0.0, 1.0);
            pose = blend(&pose, &skeleton.sample(self.interact, time), share);
        }
        skeleton.matrices(&pose)
    }
}

struct Lantern {
    shape: LanternShape,
    awake: bool,
    /// 0 is asleep, 1 is fully awake.
    wake: f32,
    wake_before: f32,
    slosh: Slosh,
    tilt_before: Vec2,
}

pub struct Sim {
    world: World,
    physics: Physics,
    walk_area: Area,
    lantern_object: Option<usize>,
    lantern_place: Option<Vec3>,
    stride: f32,
    /// What the camera follows and keeps sharp: the character, if there is one.
    subject: Vec3,
    follow: FollowCamera,
    /// Replaces the follow camera while flying around freely.
    flying: Option<Camera>,
    camera: Camera,
    camera_before: Camera,
    focus: f32,
    focus_before: f32,
    /// True when E would do something.
    can_reach_lantern: bool,
    cues: Vec<Cue>,
    steps: u64,
}

/// Something that happened and makes a sound, and where.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cue {
    /// A foot touches the ground.
    Step(Vec3),
    Wake(Vec3),
    Sleep(Vec3),
}

/// What the renderer needs to know about one moment in time.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub camera: Camera,
    /// Distance along the view direction that is sharp.
    pub focus_distance: f32,
    /// Simulated seconds since the start.
    pub time: f32,
    /// Scene objects that are no longer where the layout put them.
    pub moved: Vec<(usize, Mat4)>,
    /// Where the character stands. Grass makes room for it.
    pub player: Option<Vec3>,
    /// How each joint of its skeleton moves the vertices attached to it.
    pub joints: Vec<Mat4>,
    pub lantern: LanternState,
    /// What a key would do right now.
    pub hint: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LanternState {
    /// A point in the middle of the liquid's surface.
    pub surface: Vec3,
    /// How steeply the surface rises towards +X and +Z.
    pub tilt: Vec2,
    /// 0 is asleep, 1 is awake.
    pub wake: f32,
}

impl Sim {
    pub fn new(scene: &Scene) -> Result<Self> {
        let physics = Physics::new(scene)?;
        let mut world = World::new();
        let mut subject = scene.focus;
        if let Some(object) = scene.find(Role::Player) {
            let (scale, rotation, position) = scene.objects[object]
                .transform
                .to_scale_rotation_translation();
            let place = Place {
                feet: physics.drop_to_ground(position),
                yaw: rotation.to_euler(glam::EulerRot::YXZ).0,
                scale: scale.y,
            };
            subject = place.feet;
            let walker = Walker {
                velocity: Vec3::ZERO,
                falling: 0.0,
            };
            let entity = world.spawn((Drawn(object), place, Before(place), walker));
            // A model without a skeleton just glides along.
            if let Some(skeleton) = &scene.models[scene.objects[object].model].skeleton {
                let animator = Animator::new(skeleton.clone()).context("the character's model")?;
                world.insert_one(entity, animator)?;
            }
        }
        if let Some(shape) = scene.lantern_shape() {
            let wake = f32::from(u8::from(scene.awake));
            world.spawn((Lantern {
                shape,
                awake: scene.awake,
                wake,
                wake_before: wake,
                slosh: Slosh::default(),
                tilt_before: Vec2::ZERO,
            },));
        }
        let camera = scene.camera;
        let focus = distance_ahead(&camera, subject).max(NEAREST_FOCUS);
        Ok(Self {
            world,
            physics,
            walk_area: scene.walk_area,
            lantern_object: scene.find(Role::Lantern),
            lantern_place: scene.lantern_shape().map(|shape| shape.bottom),
            stride: scene.stride.max(0.01),
            subject,
            follow: FollowCamera::new(camera, scene.camera_rig, subject),
            flying: None,
            camera,
            camera_before: camera,
            focus,
            focus_before: focus,
            can_reach_lantern: false,
            cues: Vec::new(),
            steps: 0,
        })
    }

    /// Switches to an edited scene. The character and the lantern keep their state.
    pub fn set_scene(&mut self, scene: &Scene) -> Result<()> {
        let mut new = Self::new(scene)?;
        let places = new.world.query_mut::<(&mut Place, &mut Before)>();
        for (old, new) in self.world.query_mut::<&Place>().into_iter().zip(places) {
            // Lifted a little, in case the ground rose.
            new.0.feet = old.feet + Vec3::Y * 0.1;
            new.0.yaw = old.yaw;
            new.1.0 = *new.0;
        }
        let animators = new.world.query_mut::<&mut Animator>();
        for (old, new) in self
            .world
            .query_mut::<&Animator>()
            .into_iter()
            .zip(animators)
        {
            (new.now, new.before) = (old.now, old.now);
        }
        let lanterns = new.world.query_mut::<&mut Lantern>();
        for (old, new) in self.world.query_mut::<&Lantern>().into_iter().zip(lanterns) {
            (new.awake, new.wake, new.wake_before) = (old.awake, old.wake, old.wake);
        }
        new.follow.keep_view(&self.follow);
        new.flying = self.flying;
        (new.camera, new.camera_before) = (self.camera, self.camera);
        (new.focus, new.focus_before) = (self.focus, self.focus);
        new.steps = self.steps;
        *self = new;
        Ok(())
    }

    /// What a save file needs to know. None without a character.
    pub fn progress(&self) -> Option<Progress> {
        let mut places = self.world.query::<(&Place, &Walker)>();
        let (place, _) = places.iter().next()?;
        let mut lanterns = self.world.query::<&Lantern>();
        Some(Progress {
            feet: place.feet,
            yaw: place.yaw,
            lantern_awake: lanterns.iter().any(|lantern| lantern.awake),
        })
    }

    /// Puts the character and the lantern of a new game where a save file had them.
    pub fn restore(&mut self, saved: &Progress) {
        for (place, before, _) in self
            .world
            .query_mut::<(&mut Place, &mut Before, &mut Walker)>()
        {
            // The scene may have changed since then. Lifted a little, in case the ground rose.
            let feet = keep_inside(saved.feet, &self.walk_area) + Vec3::Y * 0.1;
            place.feet = self.physics.drop_to_ground(feet);
            place.yaw = saved.yaw;
            before.0 = *place;
            self.subject = place.feet;
        }
        for lantern in self.world.query_mut::<&mut Lantern>() {
            lantern.awake = saved.lantern_awake;
            lantern.wake = f32::from(u8::from(saved.lantern_awake));
            lantern.wake_before = lantern.wake;
        }
        self.camera = self.follow.jump(self.subject);
        self.camera_before = self.camera;
        self.focus = distance_ahead(&self.camera, self.subject).max(NEAREST_FOCUS);
        self.focus_before = self.focus;
    }

    /// Everything that made a sound since the last call.
    pub fn take_cues(&mut self) -> Vec<Cue> {
        std::mem::take(&mut self.cues)
    }

    /// Advances the world by exactly one `time::STEP`.
    pub fn step(&mut self, input: &mut Input, style: &Style) {
        if input.take_press(KeyCode::F2) {
            self.flying = match self.flying {
                Some(_) => None,
                None => Some(self.camera),
            };
        }
        // While flying, the same keys steer the camera instead.
        let wish = match self.flying {
            Some(_) => Vec2::ZERO,
            None => Vec2::new(
                input.axis(KeyCode::KeyA, KeyCode::KeyD),
                input.axis(KeyCode::KeyS, KeyCode::KeyW),
            ),
        };
        let touched = self.interact(input.take_press(KeyCode::KeyE));
        let pushing = self.walk(wish);
        self.update_lantern(touched, pushing, &style.liquid);

        self.camera_before = self.camera;
        self.camera = match &mut self.flying {
            Some(camera) => {
                camera.fly(input);
                input.take_scroll();
                *camera
            }
            None => self.follow.step(input, self.subject),
        };
        self.focus_before = self.focus;
        let wanted = distance_ahead(&self.camera, self.subject);
        // Looking away from the subject keeps the last focus.
        if wanted > NEAREST_FOCUS {
            self.focus += (wanted - self.focus) * approach(style.focus.speed);
        }
        self.steps += 1;
    }

    /// Plays the interact clip when E is pressed near the lantern. Returns true in the step in which
    /// the character touches it.
    fn interact(&mut self, pressed: bool) -> bool {
        let start = pressed && self.can_reach_lantern;
        let Some(animator) = self.world.query_mut::<&mut Animator>().into_iter().next() else {
            return start;
        };
        animator.before = animator.now;
        let playing = &mut animator.now.interact;
        let Some(time) = *playing else {
            *playing = start.then_some(0.0);
            return false;
        };
        let length = animator.skeleton.duration(animator.interact);
        let next = time + STEP;
        *playing = (next < length).then_some(next);
        let touch = length * TOUCH;
        time < touch && next >= touch
    }

    fn is_interacting(&self) -> bool {
        let mut animators = self.world.query::<&Animator>();
        animators.iter().any(|a| a.now.interact.is_some())
    }

    /// Moves the character. `wish` is right and forward as seen by the camera. Returns the
    /// velocity with which it pushes against the lantern.
    fn walk(&mut self, wish: Vec2) -> Option<Vec3> {
        let mut pushing = None;
        // It stands still and looks at the lantern while touching it.
        let interacting = self.is_interacting();
        let wish = if interacting { Vec2::ZERO } else { wish };
        let forward = Quat::from_rotation_y(self.camera.yaw) * Vec3::NEG_Z;
        let right = forward.cross(Vec3::Y);
        // Normalised, so walking diagonally is not faster.
        let wish = (right * wish.x + forward * wish.y).normalize_or_zero() * WALK_SPEED;
        for (place, before, walker, animator) in
            self.world
                .query_mut::<(&mut Place, &mut Before, &mut Walker, Option<&mut Animator>)>()
        {
            before.0 = *place;
            walker.velocity += (wish - walker.velocity) * approach(AGILITY);
            if walker.velocity.length() < 0.01 {
                walker.velocity = Vec3::ZERO;
            }
            walker.falling += GRAVITY * STEP;
            let movement = (walker.velocity + Vec3::NEG_Y * walker.falling) * STEP;
            let walked = self.physics.walk(place.feet, movement);
            if walked.grounded {
                walker.falling = 0.0;
            }
            place.feet = keep_inside(walked.feet, &self.walk_area);

            if walker.velocity.length() > 0.2 {
                let wanted = (-walker.velocity.x).atan2(-walker.velocity.z);
                place.yaw += shortest_turn(place.yaw, wanted) * approach(AGILITY);
                if walked
                    .touched
                    .iter()
                    .any(|&o| Some(o) == self.lantern_object)
                {
                    pushing = Some(walker.velocity);
                }
            }
            if interacting && let Some(lantern) = self.lantern_place {
                let to = lantern - place.feet;
                let wanted = (-to.x).atan2(-to.z);
                place.yaw += shortest_turn(place.yaw, wanted) * approach(AGILITY);
            }
            if let Some(animator) = animator {
                // The distance really covered: pushing against a rock is not walking.
                let distance = (place.feet - before.0.feet).with_y(0.0).length();
                let now = &mut animator.now;
                now.idle += STEP;
                let landed = (now.walk * 2.0).floor();
                now.walk += distance / self.stride;
                let walking = (distance / (WALK_SPEED * STEP)).min(1.0);
                now.walking += (walking - now.walking) * approach(AGILITY);
                // One foot lands at the start of the walk clip and the other in the middle.
                if (now.walk * 2.0).floor() > landed && now.walking > AUDIBLE_WALK {
                    self.cues.push(Cue::Step(place.feet));
                }
            }
            self.subject = place.feet;
        }
        pushing
    }

    fn update_lantern(&mut self, touched: bool, pushing: Option<Vec3>, liquid: &Liquid) {
        self.can_reach_lantern = false;
        let busy = self.flying.is_some() || self.is_interacting();
        for lantern in self.world.query_mut::<&mut Lantern>() {
            let away = (lantern.shape.bottom - self.subject).with_y(0.0);
            self.can_reach_lantern = away.length() < REACH && !busy;
            lantern.wake_before = lantern.wake;
            lantern.tilt_before = lantern.slosh.tilt;
            if touched {
                lantern.awake = !lantern.awake;
                let place = lantern.shape.bottom;
                self.cues.push(match lantern.awake {
                    true => Cue::Wake(place),
                    false => Cue::Sleep(place),
                });
                let nudge = away.normalize_or_zero();
                lantern.slosh.speed += Vec2::new(nudge.x, nudge.z) * 1.2;
            }
            let step = STEP / WAKE_SECONDS;
            lantern.wake += if lantern.awake { step } else { -step };
            lantern.wake = lantern.wake.clamp(0.0, 1.0);
            // Leaning on the lantern tips it slightly, and letting go sets the liquid swinging.
            let rest = pushing.map_or(Vec2::ZERO, |v| Vec2::new(v.x, v.z) * 0.06);
            lantern.slosh.step(rest, liquid);
        }
    }

    /// The world between the previous step (alpha 0) and the current one (alpha 1).
    pub fn snapshot(&self, alpha: f32) -> Snapshot {
        let mix = |a: f32, b: f32| a + (b - a) * alpha;
        let mut moved = Vec::new();
        let mut player = None;
        for (drawn, place, Before(before)) in &mut self.world.query::<(&Drawn, &Place, &Before)>() {
            let feet = before.feet.lerp(place.feet, alpha);
            player = Some(feet);
            let turn = Quat::from_rotation_y(mix(before.yaw, place.yaw));
            let transform =
                Mat4::from_scale_rotation_translation(Vec3::splat(place.scale), turn, feet);
            moved.push((drawn.0, transform));
        }
        let joints = match self.world.query::<&Animator>().iter().next() {
            Some(animator) => animator.joints(alpha),
            None => Vec::new(),
        };
        let mut state = LanternState::default();
        let mut hint = None;
        for lantern in &mut self.world.query::<&Lantern>() {
            let wake = mix(lantern.wake_before, lantern.wake);
            state = LanternState {
                surface: lantern.shape.surface(wake),
                tilt: lantern.tilt_before.lerp(lantern.slosh.tilt, alpha),
                wake,
            };
            if self.can_reach_lantern {
                hint = Some(match lantern.awake {
                    true => "E   Let the lantern sleep",
                    false => "E   Wake the lantern",
                });
            }
        }
        Snapshot {
            camera: self.camera_before.lerp(&self.camera, alpha),
            focus_distance: mix(self.focus_before, self.focus),
            time: (self.steps as f32 + alpha - 1.0) * STEP,
            moved,
            player,
            joints,
            lantern: state,
            hint,
        }
    }
}

/// The liquid's surface as a weight on a spring: it always pulls back to level, overshoots, and
/// loses a little speed all the time.
#[derive(Debug, Default)]
struct Slosh {
    tilt: Vec2,
    speed: Vec2,
}

impl Slosh {
    /// `rest` is the tilt at which the spring stops pulling.
    fn step(&mut self, rest: Vec2, style: &Liquid) {
        let swing = std::f32::consts::TAU * style.slosh_speed;
        let pull = (rest - self.tilt) * swing * swing;
        let drag = self.speed * 2.0 * style.slosh_fade * swing;
        // Moving with the new speed instead of the old one keeps the swing from growing by itself.
        self.speed += (pull - drag) * STEP;
        self.tilt += self.speed * STEP;
    }
}

/// How far away a point is along the view direction. This is what depth of field works with, so
/// everything on a plane parallel to the screen is equally sharp.
fn distance_ahead(camera: &Camera, point: Vec3) -> f32 {
    (point - camera.position).dot(camera.forward())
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
    use super::*;

    fn style() -> Style {
        Style::load(&crate::asset_path("style.ron")).unwrap()
    }

    fn demo() -> Sim {
        Sim::new(&Scene::load("demo").unwrap()).unwrap()
    }

    fn run(sim: &mut Sim, input: &mut Input, steps: u32) -> Snapshot {
        let style = style();
        for _ in 0..steps {
            sim.step(input, &style);
        }
        sim.snapshot(1.0)
    }

    #[test]
    fn liquid_swings_past_level_and_settles() {
        let liquid = Liquid {
            slosh_speed: 1.0,
            slosh_fade: 0.1,
            ..style().liquid
        };
        let mut slosh = Slosh {
            tilt: Vec2::new(0.3, 0.0),
            speed: Vec2::ZERO,
        };
        let mut lowest = f32::MAX;
        for _ in 0..600 {
            slosh.step(Vec2::ZERO, &liquid);
            lowest = lowest.min(slosh.tilt.x);
        }
        assert!((-0.3..-0.15).contains(&lowest), "{lowest}");
        assert!(slosh.tilt.length() < 0.01, "{}", slosh.tilt);
    }

    #[test]
    fn turns_take_the_short_way() {
        assert!((shortest_turn(3.0, -3.0) - 0.283).abs() < 0.001);
        assert!((shortest_turn(-3.0 + 12.0 * std::f32::consts::PI, 3.0) + 0.283).abs() < 0.001);
    }

    #[test]
    fn character_stands_still_until_told_to_walk() {
        let mut sim = demo();
        let start = sim.snapshot(1.0);
        let later = run(&mut sim, &mut Input::default(), 120);
        assert!(start.player.unwrap().distance(later.player.unwrap()) < 0.03);
        assert!(start.camera.position.distance(later.camera.position) < 0.03);
    }

    #[test]
    fn character_never_leaves_the_glade() {
        let area = Scene::load("demo").unwrap().walk_area;
        for key in [KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD] {
            let mut sim = demo();
            let mut input = Input::default();
            input.press(key);
            let end = run(&mut sim, &mut input, 600).player.unwrap();
            let distance = (end - area.center).with_y(0.0).length();
            assert!(distance <= area.radius + 0.001, "{key:?}: {end}");
            assert!((-1.0..4.0).contains(&end.y), "{key:?}: {end}");
        }
    }

    #[test]
    fn slab_leads_back_up_to_the_lit_rock() {
        let mut sim = demo();
        let top = sim.subject;
        for place in sim.world.query_mut::<&mut Place>() {
            place.feet = sim.physics.drop_to_ground(Vec3::new(-2.0, 3.0, 3.6));
        }
        for _ in 0..180 {
            sim.walk(Vec2::Y);
            if sim.subject.y > top.y - 0.3 {
                return;
            }
        }
        panic!("stuck at {}, the top is {top}", sim.subject);
    }

    #[test]
    fn walking_to_the_lantern_and_pressing_e_wakes_it() {
        let mut sim = demo();
        let mut input = Input::default();
        // Too far away.
        input.press(KeyCode::KeyE);
        let asleep = run(&mut sim, &mut input, 1);
        assert_eq!((asleep.hint, asleep.lantern.wake), (None, 0.0));

        let bottom = Scene::load("demo").unwrap().lantern_shape().unwrap().bottom;
        // Steers like a player would, by looking at where the lantern is.
        for _ in 0..900 {
            let now = sim.snapshot(1.0);
            if now.hint.is_some() {
                break;
            }
            let to = bottom - now.player.unwrap();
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
            run(&mut sim, &mut input, 1);
        }
        let near = sim.snapshot(1.0);
        assert!(near.hint.is_some(), "stuck at {:?}", near.player);

        input.clear();
        input.press(KeyCode::KeyE);
        let touching = run(&mut sim, &mut input, 5);
        assert_eq!((touching.hint, touching.lantern.wake), (None, 0.0));
        sim.take_cues();
        let awake = run(&mut sim, &mut input, 240);
        assert_eq!(sim.take_cues(), [Cue::Wake(bottom)]);
        assert_eq!(awake.lantern.wake, 1.0);
        assert!(awake.lantern.surface.y > asleep.lantern.surface.y + 0.3);
    }

    #[test]
    fn walking_moves_the_legs_and_standing_stops_them() {
        let mut sim = demo();
        let mut input = Input::default();
        let moves = |sim: &Sim| sim.world.query::<&Animator>().iter().next().unwrap().now;
        run(&mut sim, &mut input, 30);
        assert!(moves(&sim).walk < 0.05, "{}", moves(&sim).walk);

        let start = sim.subject;
        input.press(KeyCode::KeyS);
        run(&mut sim, &mut input, 40);
        let (covered, now) = (sim.subject.distance(start), moves(&sim));
        assert!(now.walking > 0.6, "{}", now.walking);
        let cycles = covered / sim.stride;
        assert!(
            (cycles * 0.7..cycles * 1.1).contains(&now.walk),
            "{}",
            now.walk
        );
        let heard = sim.take_cues().len() as f32;
        assert!((heard - 2.0 * now.walk).abs() <= 1.0, "{heard} steps");

        input.clear();
        run(&mut sim, &mut input, 60);
        assert!(moves(&sim).walking < 0.02);
    }

    #[test]
    fn animation_never_jumps() {
        let mut sim = demo();
        let mut input = Input::default();
        sim.can_reach_lantern = true;
        input.press(KeyCode::KeyE);
        let point = Vec3::new(0.1, 0.7, -0.2);
        let places = |s: &Snapshot| -> Vec<Vec3> {
            s.joints.iter().map(|j| j.transform_point3(point)).collect()
        };
        let mut last = places(&sim.snapshot(1.0));
        for step in 0..200 {
            if step == 100 {
                input.press(KeyCode::KeyS);
            }
            let now = places(&run(&mut sim, &mut input, 1));
            // Rendering starts each step where the last one ended.
            for (a, b) in last.iter().zip(places(&sim.snapshot(0.0))) {
                assert!(a.distance(b) < 1e-3, "step {step}: {a} {b}");
            }
            // A swinging foot is quick, but a clip that starts or stops without a crossfade is worse.
            for (a, b) in last.iter().zip(&now) {
                assert!(a.distance(*b) < 0.16, "step {step}: {a} {b}");
            }
            last = now;
        }
    }

    #[test]
    fn a_saved_game_continues_in_the_same_place() {
        let mut sim = demo();
        let mut input = Input::default();
        input.press(KeyCode::KeyS);
        run(&mut sim, &mut input, 90);
        input.clear();
        let old = run(&mut sim, &mut input, 300);
        let saved = Progress {
            lantern_awake: true,
            ..sim.progress().unwrap()
        };

        let mut sim = demo();
        sim.restore(&saved);
        let new = run(&mut sim, &mut input, 1);
        assert!(old.player.unwrap().distance(new.player.unwrap()) < 0.05);
        assert!(old.camera.position.distance(new.camera.position) < 0.1);
        assert!((old.focus_distance - new.focus_distance).abs() < 0.1);
        assert_eq!(new.lantern.wake, 1.0);
        // The world starts out moving normally, without a jolt.
        let later = run(&mut sim, &mut input, 60);
        assert!(new.player.unwrap().distance(later.player.unwrap()) < 0.03);
    }

    #[test]
    fn a_save_from_far_away_ends_up_inside_the_glade() {
        let mut sim = demo();
        let saved = Progress {
            feet: Vec3::new(900.0, 1.0, 0.0),
            yaw: 0.0,
            lantern_awake: false,
        };
        sim.restore(&saved);
        let end = run(&mut sim, &mut Input::default(), 60).player.unwrap();
        assert!((-1.0..4.0).contains(&end.y), "{end}");
    }

    #[test]
    fn editing_the_scene_keeps_the_game_going() {
        let mut sim = demo();
        let mut input = Input::default();
        input.press(KeyCode::KeyS);
        let before = run(&mut sim, &mut input, 90);
        sim.set_scene(&Scene::load("demo").unwrap()).unwrap();
        let after = sim.snapshot(1.0);
        assert!(before.player.unwrap().distance(after.player.unwrap()) < 0.2);
        assert_eq!(before.camera, after.camera);
    }
}
