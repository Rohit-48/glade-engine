//! The shopkeeper. For now they only stand at the workbench.

use std::sync::Arc;

use engine::{
    animation::{Pose, Skeleton},
    prelude::*,
};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Keeper {
    /// The clip they play.
    clip: String,
    #[serde(skip)]
    time: f32,
}

pub fn animate(world: &mut World, dt: f32) {
    for (keeper, pose, skeleton) in world.query_mut::<(&mut Keeper, &mut Pose, &Arc<Skeleton>)>() {
        // A model without this clip keeps its rest pose.
        if let Ok(clip) = skeleton.clip(&keeper.clip) {
            keeper.time = (keeper.time + dt) % skeleton.duration(clip);
            *pose = skeleton.sample(clip, keeper.time);
        }
    }
}
