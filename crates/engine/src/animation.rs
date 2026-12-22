//! Skeletons and their clips: turns "0.3 seconds into the walk" into one matrix per joint.

use std::collections::HashMap;

use anyhow::{Context, Result, bail, ensure};
use glam::{Mat4, Quat, Vec3};
use gltf::animation::{Interpolation, util::ReadOutputs};

use crate::transform::Blend;

/// Must match `MAX_JOINTS` in `common.wgsl`.
pub const MAX_JOINTS: usize = 64;

/// A joint's place relative to its parent. Kept in three parts because matrices don't blend well:
/// halfway between two rotation matrices is usually not a rotation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trs {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Trs {
    fn of(node: &gltf::Node<'_>) -> Self {
        let (translation, rotation, scale) = node.transform().decomposed();
        Self {
            translation: translation.into(),
            rotation: Quat::from_array(rotation),
            scale: scale.into(),
        }
    }

    /// Moves in a straight line, and turns at an even speed along the shortest way.
    fn blend(&self, other: &Self, t: f32) -> Self {
        Self {
            translation: self.translation.lerp(other.translation, t),
            rotation: self.rotation.slerp(other.rotation, t),
            scale: self.scale.lerp(other.scale, t),
        }
    }

    fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

/// How a skeleton stands: one `Trs` per joint. Objects whose model has a skeleton have this
/// component next to their `Arc<Skeleton>`, and a game animates them by changing it.
#[derive(Debug, Clone, PartialEq)]
pub struct Pose(pub Vec<Trs>);

impl Blend for Pose {
    fn blend(&self, next: &Self, t: f32) -> Self {
        Self(
            self.0
                .iter()
                .zip(&next.0)
                .map(|(a, b)| a.blend(b, t))
                .collect(),
        )
    }
}

#[derive(Debug)]
struct Joint {
    /// Always comes earlier in the list.
    parent: Option<usize>,
    /// Where a joint without a parent is attached. Identity for all others.
    base: Mat4,
    /// Moves a vertex from the model's space into the space of the joint at rest.
    inverse_bind: Mat4,
    rest: Trs,
}

#[derive(Debug)]
pub struct Skeleton {
    joints: Vec<Joint>,
    clips: Vec<Clip>,
}

#[derive(Debug)]
pub struct Clip {
    name: String,
    /// Seconds.
    pub duration: f32,
    channels: Vec<Channel>,
}

/// Keyframes of one property of one joint.
#[derive(Debug)]
struct Channel {
    joint: usize,
    times: Vec<f32>,
    keys: Keys,
    /// Holds each key until the next one instead of blending.
    steps: bool,
}

#[derive(Debug)]
enum Keys {
    Translation(Vec<Vec3>),
    Rotation(Vec<Quat>),
    Scale(Vec<Vec3>),
}

impl Skeleton {
    /// Reads the file's only skin. Also returns where each of the skin's joints ended up in our
    /// list, because vertices refer to the skin's order.
    pub(crate) fn read(
        document: &gltf::Document,
        buffers: &[gltf::buffer::Data],
        nodes: &[(gltf::Node<'_>, Mat4)],
    ) -> Result<Option<(Self, Vec<u8>)>> {
        ensure!(
            document.skins().count() <= 1,
            "the file contains more than one skeleton"
        );
        let Some(skin) = document.skins().next() else {
            return Ok(None);
        };
        let count = skin.joints().count();
        ensure!(
            count <= MAX_JOINTS,
            "the skeleton has {count} bones, the limit is {MAX_JOINTS}"
        );
        // Blender adds this bone to hold vertices that have no weights.
        ensure!(
            skin.joints().all(|j| j.name() != Some("neutral_bone")),
            "some vertices follow no bone, give every vertex a weight in Blender"
        );
        let binds: Vec<Mat4> = skin
            .reader(|buffer| Some(&buffers[buffer.index()]))
            .read_inverse_bind_matrices()
            .context("the skeleton has no inverse bind matrices")?
            .map(|matrix| Mat4::from_cols_array_2d(&matrix))
            .collect();
        ensure!(binds.len() == count, "the skeleton's data is incomplete");

        // `nodes` lists parents before their children, and so will we.
        let in_skin: HashMap<usize, usize> = skin
            .joints()
            .enumerate()
            .map(|(place, joint)| (joint.index(), place))
            .collect();
        let parents: HashMap<usize, usize> = document
            .nodes()
            .flat_map(|node| node.children().map(move |c| (c.index(), node.index())))
            .collect();
        let world: HashMap<usize, Mat4> = nodes.iter().map(|(n, m)| (n.index(), *m)).collect();
        let mut joints = Vec::with_capacity(count);
        let mut ours: HashMap<usize, usize> = HashMap::new();
        for (node, _) in nodes {
            let Some(&place) = in_skin.get(&node.index()) else {
                continue;
            };
            let above = parents.get(&node.index());
            let parent = above.and_then(|node| ours.get(node)).copied();
            let base = match (parent, above) {
                (None, Some(node)) => world[node],
                _ => Mat4::IDENTITY,
            };
            ours.insert(node.index(), joints.len());
            joints.push(Joint {
                parent,
                base,
                inverse_bind: binds[place],
                rest: Trs::of(node),
            });
        }
        ensure!(joints.len() == count, "some bones are not in the scene");

        let clips = document
            .animations()
            .map(|animation| {
                let name = animation.name().unwrap_or("unnamed");
                Clip::read(&animation, buffers, &ours).with_context(|| format!("clip {name}"))
            })
            .collect::<Result<_>>()?;
        let order = skin.joints().map(|j| ours[&j.index()] as u8).collect();
        Ok(Some((Self { joints, clips }, order)))
    }

    /// Finds a clip by name. The error lists what the file has instead.
    pub fn clip(&self, name: &str) -> Result<usize> {
        let found = self.clips.iter().position(|clip| clip.name == name);
        found.with_context(|| {
            let names: Vec<_> = self.clips.iter().map(|c| c.name.as_str()).collect();
            format!("there is no clip called {name}, only {names:?}")
        })
    }

    /// How the skeleton stands without any clip.
    pub fn rest(&self) -> Pose {
        Pose(self.joints.iter().map(|joint| joint.rest).collect())
    }

    pub fn duration(&self, clip: usize) -> f32 {
        self.clips[clip].duration
    }

    /// The pose at a time in seconds. Before the start and after the end, the clip stands still.
    pub fn sample(&self, clip: usize, time: f32) -> Pose {
        let mut pose = self.rest();
        for channel in &self.clips[clip].channels {
            channel.apply(time, &mut pose.0[channel.joint]);
        }
        pose
    }

    /// The matrices that move vertices from where they were modelled to where the pose puts them.
    ///
    /// Each joint's place in the model is its parent's place times its own. The inverse bind matrix
    /// first undoes the place that the joint had when the mesh was attached to it, so a skeleton at
    /// rest moves nothing.
    pub fn matrices(&self, pose: &Pose) -> Vec<Mat4> {
        let mut places: Vec<Mat4> = Vec::with_capacity(pose.0.len());
        for (joint, trs) in self.joints.iter().zip(&pose.0) {
            let parent = joint.parent.map_or(joint.base, |parent| places[parent]);
            places.push(parent * trs.matrix());
        }
        let joints = self.joints.iter().zip(places);
        joints
            .map(|(joint, place)| place * joint.inverse_bind)
            .collect()
    }
}

impl Clip {
    fn read(
        animation: &gltf::Animation<'_>,
        buffers: &[gltf::buffer::Data],
        joints: &HashMap<usize, usize>,
    ) -> Result<Self> {
        let mut channels = Vec::new();
        for channel in animation.channels() {
            let node = channel.target().node();
            let name = node.name().unwrap_or("unnamed");
            let Some(&joint) = joints.get(&node.index()) else {
                log::warn!("a clip moves {name}, which is not a bone. Ignored.");
                continue;
            };
            let steps = match channel.sampler().interpolation() {
                Interpolation::Linear => false,
                Interpolation::Step => true,
                Interpolation::CubicSpline => {
                    bail!("bone {name} uses curves, turn on Sampling Animations in the export")
                }
            };
            let reader = channel.reader(|buffer| Some(&buffers[buffer.index()]));
            let times: Vec<f32> = reader.read_inputs().context("missing times")?.collect();
            let keys = match reader.read_outputs().context("missing keys")? {
                ReadOutputs::Translations(keys) => {
                    Keys::Translation(keys.map(Vec3::from).collect())
                }
                ReadOutputs::Rotations(keys) => {
                    Keys::Rotation(keys.into_f32().map(Quat::from_array).collect())
                }
                ReadOutputs::Scales(keys) => Keys::Scale(keys.map(Vec3::from).collect()),
                ReadOutputs::MorphTargetWeights(_) => bail!("shape keys are not supported"),
            };
            let count = match &keys {
                Keys::Translation(keys) | Keys::Scale(keys) => keys.len(),
                Keys::Rotation(keys) => keys.len(),
            };
            ensure!(
                count == times.len() && count > 0,
                "bone {name} has {} times for {count} keys",
                times.len()
            );
            channels.push(Channel {
                joint,
                times,
                keys,
                steps,
            });
        }
        // Clips that start later on Blender's timeline still begin at 0 here.
        let all = || channels.iter().flat_map(|c| &c.times).copied();
        let start = all().reduce(f32::min).context("it moves no bones")?;
        let duration = all().fold(start, f32::max) - start;
        for channel in &mut channels {
            channel.times.iter_mut().for_each(|time| *time -= start);
        }
        ensure!(duration > 0.0, "it is only one frame long");
        Ok(Self {
            name: animation.name().unwrap_or("unnamed").to_owned(),
            duration,
            channels,
        })
    }
}

impl Channel {
    fn apply(&self, time: f32, joint: &mut Trs) {
        let next = self.times.partition_point(|&t| t <= time);
        let from = next.saturating_sub(1);
        let to = next.min(self.times.len() - 1);
        let span = self.times[to] - self.times[from];
        let t = if self.steps || span <= 0.0 {
            0.0
        } else {
            (time - self.times[from]) / span
        };
        match &self.keys {
            Keys::Translation(keys) => joint.translation = keys[from].lerp(keys[to], t),
            Keys::Rotation(keys) => joint.rotation = keys[from].slerp(keys[to], t),
            Keys::Scale(keys) => joint.scale = keys[from].lerp(keys[to], t),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STRAIGHT: Trs = Trs {
        translation: Vec3::Y,
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    };

    /// Two joints on top of each other. The clip "bend" turns the upper one by 90 degrees.
    fn arm() -> Skeleton {
        let quarter = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        let joint = |parent, height: f32| Joint {
            parent,
            base: Mat4::IDENTITY,
            inverse_bind: Mat4::from_translation(Vec3::Y * -height),
            rest: STRAIGHT,
        };
        Skeleton {
            joints: vec![joint(None, 1.0), joint(Some(0), 2.0)],
            clips: vec![Clip {
                name: "bend".into(),
                duration: 2.0,
                channels: vec![Channel {
                    joint: 1,
                    times: vec![0.0, 2.0],
                    keys: Keys::Rotation(vec![Quat::IDENTITY, quarter]),
                    steps: false,
                }],
            }],
        }
    }

    #[test]
    fn skeleton_at_rest_moves_nothing() {
        let skeleton = arm();
        for matrix in skeleton.matrices(&skeleton.rest()) {
            assert!(matrix.abs_diff_eq(Mat4::IDENTITY, 1e-4), "{matrix}");
        }
    }

    #[test]
    fn a_clip_moves_what_hangs_on_its_joints() {
        let skeleton = arm();
        let clip = skeleton.clip("bend").unwrap();
        let bent = skeleton.sample(clip, skeleton.duration(clip));
        // The tip, one unit above the upper joint, now points sideways.
        let tip = skeleton.matrices(&bent)[1].transform_point3(Vec3::Y * 3.0);
        assert!(tip.distance(Vec3::new(0.0, 2.0, 1.0)) < 1e-4, "{tip}");
        let halfway = skeleton.rest().blend(&bent, 0.5);
        let tip = skeleton.matrices(&halfway)[1].transform_point3(Vec3::Y * 3.0);
        assert!((tip.y - 2.0 - 0.5f32.sqrt()).abs() < 1e-4, "{tip}");
    }

    #[test]
    fn poses_between_keys_are_blended() {
        let quarter = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let mut channel = Channel {
            joint: 0,
            times: vec![1.0, 3.0],
            keys: Keys::Rotation(vec![Quat::IDENTITY, quarter]),
            steps: false,
        };
        let turn = |channel: &Channel, time| {
            let mut joint = STRAIGHT;
            channel.apply(time, &mut joint);
            joint.rotation.to_axis_angle().1.to_degrees()
        };
        for (time, degrees) in [(0.0, 0.0), (1.5, 22.5), (2.0, 45.0), (9.0, 90.0)] {
            assert!((turn(&channel, time) - degrees).abs() < 0.01, "{time}");
        }
        channel.steps = true;
        assert_eq!(turn(&channel, 2.0), 0.0);
    }

    #[test]
    fn missing_clips_are_reported_by_name() {
        let error = arm().clip("jump").unwrap_err().to_string();
        assert!(error.contains("jump") && error.contains("bend"), "{error}");
    }
}
