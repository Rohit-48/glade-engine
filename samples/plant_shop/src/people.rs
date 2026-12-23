//! Everybody who walks around in the shop, and the door that opens for them.

use std::{collections::VecDeque, f32::consts::PI, sync::Arc};

use engine::{
    Start,
    animation::{ClipPlayer, Pose, Skeleton},
    paths::Paths,
    prelude::*,
    time::approach,
};

/// The space that somebody needs.
pub const BODY: Walker = Walker {
    radius: 0.24,
    half_height: 0.55,
    step_height: 0.12,
    max_slope_degrees: 40.0,
};
/// How quickly people turn, see `approach`.
const TURN: f32 = 12.0;
/// How close somebody can come to the player, and how quickly the player steps back.
const PERSONAL_SPACE: f32 = 0.55;
const GIVE_WAY: f32 = 0.8;
/// The door notices people who are closer than this.
const DOOR_REACH: f32 = 1.2;

/// Somebody who walks. The game says where to go, `step` does the rest.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Person {
    /// Units per second.
    pub speed: f32,
    /// How far they get in one cycle of the walk clip.
    pub stride: f32,
    /// The points that are still ahead.
    #[serde(skip)]
    pub way: VecDeque<Vec3>,
    /// What they look at while they stand.
    #[serde(skip)]
    pub look_at: Option<Vec3>,
    /// Both hands are around something.
    #[serde(skip)]
    pub carries: bool,
    /// A clip that they play instead of walking on, and the seconds left.
    #[serde(skip)]
    pub busy: Option<(&'static str, f32)>,
    /// A clip that they play while they stand, and the seconds left. It keeps them from nothing.
    #[serde(skip)]
    pub gesture: Option<(&'static str, f32)>,
    #[serde(skip)]
    clips: ClipPlayer,
}

impl Default for Person {
    fn default() -> Self {
        Self {
            speed: 1.5,
            stride: 1.1,
            way: VecDeque::new(),
            look_at: None,
            carries: false,
            busy: None,
            gesture: None,
            clips: ClipPlayer::default(),
        }
    }
}

impl Person {
    /// Whether they stand still and have nothing to do.
    pub fn is_idle(&self) -> bool {
        self.way.is_empty() && self.busy.is_none()
    }

    pub fn go(&mut self, paths: &Paths, from: Vec3, to: Vec3) {
        self.way = paths.find(from, to).into();
        self.look_at = None;
    }
}

pub fn step(world: &mut World, ctx: &mut Context) {
    let dt = ctx.dt();
    type Someone<'a> = (
        &'a mut Person,
        &'a mut Transform,
        &'a mut Pose,
        &'a Arc<Skeleton>,
        Option<&'a Eyes>,
    );
    for (person, place, pose, skeleton, eyes) in world.query_mut::<Someone>() {
        if let Some(eyes) = eyes {
            // The player moves them. What is left is their shadow, which should walk too.
            person.busy = person.busy.filter(|(_, left)| *left > dt);
            person.busy.iter_mut().for_each(|(_, left)| *left -= dt);
            let moved = eyes.pace() * eyes.speed * dt;
            animate(person, pose, skeleton, moved, dt);
            continue;
        }
        let before = place.position;
        match &mut person.busy {
            Some((_, left)) if *left > dt => *left -= dt,
            Some(_) => person.busy = None,
            None => follow(&mut person.way, &mut place.position, person.speed * dt),
        }
        let moved = (place.position - before).with_y(0.0);
        let ahead = match person.look_at {
            _ if moved.length() > 1e-4 => moved,
            Some(point) => (point - place.position).with_y(0.0),
            None => Vec3::ZERO,
        };
        if ahead.length() > 1e-4 {
            turn_towards(place, ahead);
        }
        animate(person, pose, skeleton, moved.length(), dt);
        // One foot lands after a quarter of the walk clip and the other after three.
        if moved.length() > 1e-4 && (person.clips.passed(0.25) || person.clips.passed(0.75)) {
            ctx.play("step", place.position);
        }
    }
    keep_distance(world, ctx);
}

/// Nobody wants a face right in front of their eyes, so the player gives way to others. They can still push
/// past somebody, only slower.
fn keep_distance(world: &mut World, ctx: &Context) {
    let mut people = world
        .query::<&Transform>()
        .with::<&Person>()
        .without::<&Eyes>();
    let others: Vec<_> = people.iter().map(|place| place.position).collect();
    drop(people);
    for (_, place) in world.query_mut::<(&Eyes, &mut Transform)>() {
        for other in &others {
            let away = (place.position - other).with_y(0.0);
            let missing = PERSONAL_SPACE - away.length();
            if missing > 0.0 {
                let push = away.normalize_or(Vec3::X) * missing.min(GIVE_WAY * ctx.dt());
                place.position = ctx.physics().walk(&BODY, place.position, push).feet;
            }
        }
    }
}

/// Goes on along a way, around as many corners as the step reaches.
fn follow(way: &mut VecDeque<Vec3>, position: &mut Vec3, mut left: f32) {
    while let Some(next) = way.front() {
        let distance = position.distance(*next);
        if distance > left {
            *position += (*next - *position) / distance * left;
            return;
        }
        (*position, left) = (*next, left - distance);
        way.pop_front();
    }
}

fn turn_towards(place: &mut Transform, ahead: Vec3) {
    let now = place.rotation * Vec3::Z;
    // Models look along +Z. The shorter way round is never more than half a turn.
    let left = ahead.x.atan2(ahead.z) - now.x.atan2(now.z);
    let left = (left + PI).rem_euclid(2.0 * PI) - PI;
    place.rotate_y(left * approach(TURN));
}

fn animate(person: &mut Person, pose: &mut Pose, skeleton: &Skeleton, moved: f32, dt: f32) {
    let walks = moved > 1e-4;
    if let Some((_, left)) = &mut person.gesture {
        *left -= dt;
        if *left < 0.0 || walks {
            person.gesture = None;
        }
    }
    let clip = match (person.busy.or(person.gesture), walks, person.carries) {
        (Some((clip, _)), ..) => clip,
        (None, true, false) => "walk",
        (None, true, true) => "carry_walk",
        (None, false, false) => "idle",
        (None, false, true) => "carry_idle",
    };
    // Picking something up doesn't interrupt the legs.
    match clip.strip_prefix("carry_") {
        Some(plain) if person.clips.clip() == plain => person.clips.vary(clip),
        None if person.clips.clip().strip_prefix("carry_") == Some(clip) => person.clips.vary(clip),
        _ => person.clips.play(clip),
    }
    // Walking advances with the distance instead of with time, so feet don't slide.
    let seconds = match (walks, skeleton.clip(clip)) {
        (true, Ok(walk)) => moved / person.stride * skeleton.duration(walk),
        _ => dt,
    };
    person.clips.step(seconds, skeleton, pose);
}

/// One half of the door.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Slide {
    /// How far it moves to open.
    by: Vec3,
    #[serde(skip)]
    is_open: bool,
}

pub fn open_doors(world: &mut World, ctx: &mut Context) {
    let mut people = Vec::new();
    for (_, place) in world.query_mut::<(&Person, &Transform)>() {
        people.push(place.position);
    }
    let mut opened = None;
    for (slide, start, place) in world.query_mut::<(&mut Slide, &Start, &mut Transform)>() {
        let shut = start.0.position;
        let near = |person: &Vec3| person.distance(shut) < DOOR_REACH;
        let is_open = people.iter().any(near);
        if is_open && !slide.is_open {
            opened = Some(shut);
        }
        slide.is_open = is_open;
        let wanted = if is_open { shut + slide.by } else { shut };
        place.position = place.position.lerp(wanted, approach(9.0));
    }
    // Both halves together make one sound.
    if let Some(door) = opened {
        ctx.play("door", door);
    }
}
