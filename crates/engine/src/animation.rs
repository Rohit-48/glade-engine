//! Skeletons and their clips: turns "0.3 seconds into the walk" into one matrix per joint.

use std::collections::HashMap;

use anyhow::{Context, Result, bail, ensure};
use glam::{Mat4, Quat, Vec3};
use gltf::animation::{Interpolation, util::ReadOutputs};

use crate::{time::approach, transform::Blend};

/// Vertices store the number of a joint in one byte.
const MAX_JOINTS: usize = 256;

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
    name: String,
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

#[derive(Debug, Clone)]
pub struct Clip {
    name: String,
    /// Seconds.
    pub duration: f32,
    channels: Vec<Channel>,
}

/// Keyframes of one property of one joint.
#[derive(Debug, Clone)]
struct Channel {
    joint: usize,
    times: Vec<f32>,
    keys: Keys,
    /// Holds each key until the next one instead of blending.
    steps: bool,
}

#[derive(Debug, Clone)]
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
                name: node.name().unwrap_or("unnamed").to_owned(),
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

    /// Finds a joint by the name of its bone in Blender.
    pub fn joint(&self, name: &str) -> Result<usize> {
        let found = self.joints.iter().position(|joint| joint.name == name);
        found.with_context(|| {
            let names: Vec<_> = self.joints.iter().map(|j| j.name.as_str()).collect();
            format!("there is no bone called {name}, only {names:?}")
        })
    }

    /// Where a joint is, seen from the origin of the model.
    pub fn place(&self, pose: &Pose, joint: usize) -> Mat4 {
        let (this, own) = (&self.joints[joint], pose.0[joint].matrix());
        let parent = this.parent.map(|parent| self.place(pose, parent));
        parent.unwrap_or(this.base) * own
    }

    /// Takes over the clips of a skeleton whose bones have the same names, so that several bodies
    /// need to be animated only once.
    pub(crate) fn use_clips_of(&mut self, other: &Self) -> Result<()> {
        for clip in &other.clips {
            let mut clip = clip.clone();
            for channel in &mut clip.channels {
                channel.joint = self.joint(&other.joints[channel.joint].name)?;
            }
            // A clip of its own wins.
            if self.clip(&clip.name).is_err() {
                self.clips.push(clip);
            }
        }
        Ok(())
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

/// Plays the clips of a skeleton and lets one flow into the next.
#[derive(Debug, Clone)]
pub struct ClipPlayer {
    /// How quickly a new clip takes over, see `time::approach`.
    pub agility: f32,
    clip: String,
    /// Seconds since the clip has started. It counts on when a clip repeats.
    time: f32,
    before: f32,
    duration: f32,
}

impl Default for ClipPlayer {
    fn default() -> Self {
        Self {
            agility: 12.0,
            clip: String::new(),
            time: 0.0,
            before: 0.0,
            duration: 1.0,
        }
    }
}

impl ClipPlayer {
    /// Starts another clip. One that is already playing goes on.
    pub fn play(&mut self, clip: &str) {
        if self.clip != clip {
            self.time = 0.0;
            self.vary(clip);
        }
    }

    /// Changes to a variant of the same movement without missing a beat, for example from walking to
    /// walking with something in the hands.
    pub fn vary(&mut self, clip: &str) {
        if self.clip != clip {
            clip.clone_into(&mut self.clip);
        }
    }

    /// What is playing.
    pub fn clip(&self) -> &str {
        &self.clip
    }

    /// Goes on by some seconds, and moves the pose towards the clip. Each step covers the same share of
    /// what is left, so any pose flows into any clip, also in the middle of another change. A model
    /// without this clip stands still.
    pub fn step(&mut self, seconds: f32, skeleton: &Skeleton, pose: &mut Pose) {
        let Ok(clip) = skeleton.clip(&self.clip) else {
            return;
        };
        self.duration = skeleton.duration(clip);
        (self.before, self.time) = (self.time, self.time + seconds);
        let wanted = skeleton.sample(clip, self.time % self.duration);
        *pose = pose.blend(&wanted, approach(self.agility));
    }

    /// Whether the last step went past this share of the clip, for a sound or anything else that belongs
    /// to one moment of it. 0 is the start and 1 the end.
    pub fn passed(&self, share: f32) -> bool {
        let rounds = |time: f32| (time / self.duration - share).floor();
        rounds(self.time) > rounds(self.before)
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
            name: format!("joint {height}"),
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
    fn clips_flow_into_each_other_and_report_moments() {
        let mut skeleton = arm();
        let mut still = skeleton.clips[0].clone();
        still.name = "still".into();
        still.channels.clear();
        skeleton.clips.push(still);
        let mut pose = skeleton.rest();
        let mut player = ClipPlayer::default();
        player.play("bend");
        let mut heard = Vec::new();
        for step in 1..=300 {
            let before = pose.clone();
            player.step(1.0 / 60.0, &skeleton, &mut pose);
            let turned = before.0[1].rotation.angle_between(pose.0[1].rotation);
            // Even when the clip jumps back to its start, the pose doesn't.
            assert!(turned < 0.35, "{turned}");
            if player.passed(0.25) {
                heard.push(step);
            }
        }
        // After 0.5 seconds, and once more in each round of 2 seconds.
        assert_eq!(heard.len(), 3);
        assert!((30..=31).contains(&heard[0]) && (150..=151).contains(&heard[1]));

        // Playing it again changes nothing, a variant goes on from here, another clip starts.
        player.play("bend");
        player.vary("still");
        assert!(player.time > 4.9);
        player.play("bend");
        assert_eq!(player.time, 0.0);
        player.play("no such clip");
        let before = pose.clone();
        player.step(1.0, &skeleton, &mut pose);
        assert_eq!(pose, before);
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
    fn places_of_joints_follow_the_pose() {
        let skeleton = arm();
        let upper = skeleton.joint("joint 2").unwrap();
        let mut pose = skeleton.rest();
        let place = |pose: &Pose| skeleton.place(pose, upper).w_axis.truncate();
        assert_eq!(place(&pose), Vec3::Y * 2.0);
        // The lower joint falls over and takes the upper one with it.
        pose.0[0].rotation = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        assert!(place(&pose).distance(Vec3::new(0.0, 1.0, 1.0)) < 1e-5);
    }

    #[test]
    fn clips_can_be_shared_by_bodies_with_the_same_bones() {
        let mut body = arm();
        body.clips.clear();
        // The same bones in another order.
        body.joints.swap(0, 1);
        body.use_clips_of(&arm()).unwrap();
        assert_eq!(body.clips[0].channels[0].joint, 0);
        body.joints[0].name = "tail".into();
        assert!(body.use_clips_of(&arm()).is_err());
    }

    #[test]
    fn missing_clips_are_reported_by_name() {
        let error = arm().clip("jump").unwrap_err().to_string();
        assert!(error.contains("jump") && error.contains("bend"), "{error}");
    }
}
