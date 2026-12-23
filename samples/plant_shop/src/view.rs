//! What the player sees of the keeper: two hands, and what is in them.

use std::f32::consts::{FRAC_PI_2, PI};

use engine::{glam::EulerRot, prelude::*, time::approach};

use crate::hands::{Action, Hands, Plan, What};

/// How quickly the hands come up with something new, and follow when the view turns. See `approach`.
const RAISE: f32 = 9.0;
const FOLLOW: f32 = 14.0;
/// How far they stay behind, in units per radian that the view turns in one step.
const LAG: f32 = 0.55;
/// How far they swing while walking.
const SWING: Vec2 = Vec2::new(0.007, 0.009);

/// The place that everything in the hands belongs to, and how it moves in front of the eyes. Here, +X is
/// right, +Y up and -Z ahead.
pub struct View {
    pub grip: Entity,
    left: Entity,
    right: Entity,
    /// Drops of water below the can.
    pour: Entity,
    /// From 0, below the picture, to 1.
    raised: f32,
    /// What was in the hands in the last step.
    shown: Holds,
    behind: Vec2,
    /// Where the camera looked in the last step.
    looked: Vec2,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Holds {
    Nothing,
    Can,
    Soil,
    Seed,
    Pot,
}

impl From<&Hands> for Holds {
    fn from(hands: &Hands) -> Self {
        match hands {
            Hands::Empty => Self::Nothing,
            Hands::Can(_) => Self::Can,
            Hands::Soil(_) => Self::Soil,
            Hands::Seed(..) => Self::Seed,
            Hands::Pot(_) => Self::Pot,
        }
    }
}

impl Holds {
    /// Where the grip is.
    fn place(self) -> Vec3 {
        match self {
            Self::Nothing => Vec3::new(0.16, -0.38, -0.5),
            Self::Can => Vec3::new(0.25, -0.33, -0.6),
            Self::Soil => Vec3::new(0.22, -0.25, -0.55),
            Self::Seed => Vec3::new(0.2, -0.27, -0.52),
            Self::Pot => Vec3::new(0.23, -0.54, -0.72),
        }
    }

    /// Where the hands are, seen from the grip. None if one is not needed.
    fn hands(self) -> (Option<Transform>, Option<Transform>) {
        let at = |x, y, z, turn: Vec3| Transform {
            position: Vec3::new(x, y, z),
            rotation: Quat::from_euler(EulerRot::YXZ, turn.y, turn.x, turn.z),
            ..Default::default()
        };
        match self {
            Self::Nothing => (None, Some(at(0.0, 0.0, 0.0, Vec3::ZERO))),
            Self::Can => (None, Some(at(0.0, 0.17, 0.17, Vec3::new(0.3, 0.0, 0.2)))),
            Self::Soil => (None, Some(at(0.0, 0.07, 0.2, Vec3::new(0.1, 0.0, 0.3)))),
            Self::Seed => (None, Some(at(0.03, 0.02, 0.05, Vec3::new(0.5, 0.3, 0.0)))),
            Self::Pot => (
                Some(at(-0.19, 0.1, 0.05, Vec3::new(0.35, -0.45, 0.0))),
                Some(at(0.19, 0.1, 0.05, Vec3::new(0.35, 0.45, 0.0))),
            ),
        }
    }
}

/// How the hands move while they do something: where they go, and how they turn, in radians around the
/// axes to the right and ahead.
fn gesture(action: Action, progress: f32) -> (Vec3, Vec2) {
    // Out and back again. The square root makes it stay out for longer.
    let out = (progress * PI).sin().max(0.0).sqrt();
    match action {
        Action::Water | Action::WaterBed => (
            Vec3::new(-0.13, 0.13, -0.16) * out,
            Vec2::new(-0.6, 0.0) * out,
        ),
        Action::AddSoil | Action::EmptyPot => (
            Vec3::new(-0.14, 0.05, -0.2) * out,
            Vec2::new(-1.0, 0.0) * out,
        ),
        Action::Plant => (
            Vec3::new(-0.14, 0.06, -0.2) * out,
            Vec2::new(-1.3, 0.0) * out,
        ),
        // An empty hand reaches out.
        _ => (
            Vec3::new(-0.1, 0.12, -0.25) * out,
            Vec2::new(-0.3, 0.0) * out,
        ),
    }
}

impl View {
    pub fn new(world: &World, ctx: &mut Context) -> Self {
        let below = Transform::at(Vec3::new(0.0, -2.0, 0.0));
        let grip = ctx.spawn(world, "grip", (InView { place: below },));
        let mut hand = |prefab| {
            let parts = (ChildOf::new(grip, Transform::default()), Hidden(true));
            ctx.spawn(world, prefab, parts)
        };
        Self {
            grip,
            left: hand("hand_left"),
            right: hand("hand_right"),
            pour: hand("pour"),
            raised: 0.0,
            shown: Holds::Nothing,
            behind: Vec2::ZERO,
            looked: Vec2::new(ctx.camera.yaw, ctx.camera.pitch),
        }
    }

    /// Puts something in the hands.
    pub fn held(&self, what: What) -> ChildOf {
        let mut place = Transform::default();
        match what {
            // Its spout points along -X, and the scoop's handle along +X.
            What::Can | What::Soil => place.rotate_y(-FRAC_PI_2),
            // The label is on the front.
            What::Seeds => place.rotate_y(0.35),
            _ => {}
        }
        ChildOf::new(self.grip, place)
    }

    pub fn step(
        &mut self,
        world: &mut World,
        ctx: &Context,
        keeper: Entity,
        hands: &Hands,
        plan: Option<&Plan>,
    ) {
        let holds = Holds::from(hands);
        if holds != self.shown {
            (self.shown, self.raised) = (holds, 0.0);
        }
        self.raised += (1.0 - self.raised) * approach(RAISE);

        // Whoever turns quickly leaves their hands behind for a moment.
        let looks = Vec2::new(ctx.camera.yaw, ctx.camera.pitch);
        let turned = (looks - self.looked).clamp_length_max(0.1);
        self.looked = looks;
        let wanted = Vec2::new(turned.x, -turned.y) * LAG;
        self.behind = self.behind.lerp(wanted, approach(FOLLOW));

        let mut place = holds.place() + self.behind.extend(0.0);
        place.y -= (1.0 - self.raised) * 0.4;
        if let Ok(eyes) = world.get::<&Eyes>(keeper) {
            // Up and down twice per stride, once with each foot.
            let angle = eyes.strides() * 2.0 * PI;
            let swing = Vec2::new(angle.sin(), (2.0 * angle).cos()) * SWING * eyes.pace();
            place += swing.extend(0.0);
        }
        let mut turn = Vec2::ZERO;
        if let Some(plan) = plan {
            let (offset, tilt) = gesture(plan.action, plan.progress());
            (place, turn) = (place + offset, tilt);
        }
        if let Ok(mut view) = world.get::<&mut InView>(self.grip) {
            view.place.position = place;
            view.place.rotation = Quat::from_rotation_x(turn.x) * Quat::from_rotation_z(turn.y);
        }

        let (left, mut right) = holds.hands();
        // The wrist bends, so the arm stays low while the thing in the hand is tipped.
        if let Some(right) = &mut right {
            right.rotation = Quat::from_rotation_x(-0.9 * turn.x) * right.rotation;
        }
        if holds == Holds::Nothing && plan.is_none() {
            right = None;
        }
        // While the can is tilted, water falls from its spout.
        let pours = plan.filter(|plan| matches!(plan.action, Action::Water | Action::WaterBed));
        let pour = pours
            .map(Plan::progress)
            .filter(|p| (0.2..0.85).contains(p));
        let pour = pour.map(|_| Transform {
            position: Vec3::new(0.0, 0.21, -0.27),
            rotation: Quat::from_rotation_x(-turn.x),
            ..Default::default()
        });
        for (entity, place) in [(self.left, left), (self.right, right), (self.pour, pour)] {
            let parts = world.query_one_mut::<(&mut Hidden, &mut ChildOf)>(entity);
            if let Ok((hidden, child)) = parts {
                hidden.0 = place.is_none();
                child.place = place.unwrap_or(child.place);
            }
        }
    }
}
