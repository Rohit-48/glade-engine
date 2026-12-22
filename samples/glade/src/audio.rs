//! Plays the music, the ambience and the sounds of the character and the lantern.

use std::time::Duration;

use anyhow::{Context as _, Result};
use engine::{
    asset_path,
    camera::Camera,
    glam::{Quat, Vec3},
    style::{Panel, Section},
};
use kira::{
    AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Tween,
    sound::static_sound::{StaticSoundData, StaticSoundHandle},
    track::{TrackBuilder, TrackHandle},
};
use serde::{Deserialize, Serialize};

use crate::save::Volumes;

/// How far a sound at the edge of the view moves into one ear. 1 would silence the other ear.
const WIDTH: f32 = 0.6;

/// Something that happened and makes a sound, and where.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cue {
    /// A foot touches the ground.
    Step(Vec3),
    Wake(Vec3),
    Sleep(Vec3),
}

/// Loudness in decibels. 0 plays a file as it is, and every 10 less sounds about half as loud.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sound {
    pub music: f32,
    pub ambience: f32,
    pub steps: f32,
    pub lantern: f32,
    /// How far from the camera steps and lantern have the loudness above. Closer is louder.
    pub distance: f32,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            music: -20.0,
            ambience: -8.0,
            steps: -14.0,
            lantern: -6.0,
            distance: 11.0,
        }
    }
}

impl Section for Sound {
    const NAME: &str = "sound";
    const TITLE: &str = "Sound";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.slider("Music", &mut self.music, -60.0..=6.0);
        panel.slider("Ambience", &mut self.ambience, -60.0..=6.0);
        panel.slider("Steps", &mut self.steps, -60.0..=6.0);
        panel.slider("Lantern", &mut self.lantern, -60.0..=6.0);
        panel.slider("Natural distance", &mut self.distance, 1.0..=30.0);
    }
}

pub struct Audio {
    /// None on a computer without a sound device. The game is silent then.
    output: Option<Output>,
    clips: Clips,
    steps: usize,
}

struct Output {
    /// Stops all sound when dropped.
    _manager: AudioManager,
    music: Channel,
    ambience: Channel,
    effects: Channel,
}

/// Sounds that share a slider in the menu.
struct Channel {
    track: TrackHandle,
    /// The slider as the track last heard it, to only send changes.
    volume: f32,
    /// A sound that repeats for ever, and its level in the style.
    looping: Option<(StaticSoundHandle, f32)>,
}

struct Clips {
    music: StaticSoundData,
    ambience: StaticSoundData,
    steps: [StaticSoundData; 3],
    wake: StaticSoundData,
    sleep: StaticSoundData,
}

impl Clips {
    fn load() -> Result<Self> {
        let load = |name: &str| {
            let path = asset_path("audio").join(format!("{name}.wav"));
            StaticSoundData::from_file(&path)
                .with_context(|| format!("could not load {}", path.display()))
        };
        Ok(Self {
            music: load("music")?.loop_region(..),
            ambience: load("ambience")?.loop_region(..),
            steps: [
                load("footstep_1")?,
                load("footstep_2")?,
                load("footstep_3")?,
            ],
            wake: load("lantern_wake")?,
            sleep: load("lantern_sleep")?,
        })
    }
}

impl Output {
    fn open(volumes: Volumes) -> Result<Self> {
        let mut manager = AudioManager::<DefaultBackend>::new(AudioManagerSettings::default())?;
        let mut channel = |volume| -> Result<Channel> {
            let track = manager.add_sub_track(TrackBuilder::new().volume(slider_level(volume)))?;
            Ok(Channel {
                track,
                volume,
                looping: None,
            })
        };
        Ok(Self {
            music: channel(volumes.music)?,
            ambience: channel(volumes.ambience)?,
            effects: channel(volumes.effects)?,
            _manager: manager,
        })
    }

    fn start_loops(&mut self, clips: &Clips, style: &Sound) {
        self.music.start_loop(&clips.music, style.music);
        self.ambience.start_loop(&clips.ambience, style.ambience);
    }
}

impl Channel {
    fn play(&mut self, clip: StaticSoundData) -> Option<StaticSoundHandle> {
        self.track
            .play(clip)
            .inspect_err(|error| log::warn!("could not play a sound: {error}"))
            .ok()
    }

    fn start_loop(&mut self, clip: &StaticSoundData, level: f32) {
        if let Some((mut old, _)) = self.looping.take() {
            old.stop(Tween::default());
        }
        let fade = Tween {
            duration: Duration::from_secs(2),
            ..Default::default()
        };
        let sound = self.play(clip.volume(level).fade_in_tween(fade));
        self.looping = sound.map(|sound| (sound, level));
    }

    fn adjust(&mut self, volume: f32, level: f32) {
        if self.volume != volume {
            self.volume = volume;
            self.track
                .set_volume(slider_level(volume), Tween::default());
        }
        if let Some((sound, old)) = &mut self.looping
            && *old != level
        {
            *old = level;
            sound.set_volume(level, Tween::default());
        }
    }
}

impl Audio {
    pub fn new(style: &Sound, volumes: Volumes) -> Result<Self> {
        let clips = Clips::load()?;
        let mut output = Output::open(volumes)
            .inspect_err(|error| log::warn!("no sound: {error:#}"))
            .ok();
        if let Some(output) = &mut output {
            output.start_loops(&clips, style);
        }
        Ok(Self {
            output,
            clips,
            steps: 0,
        })
    }

    /// Loads all sounds again. If one fails, the old ones stay.
    pub fn reload(&mut self, style: &Sound) -> Result<()> {
        self.clips = Clips::load()?;
        if let Some(output) = &mut self.output {
            output.start_loops(&self.clips, style);
        }
        Ok(())
    }

    /// Follows the sliders in the menu and in the panel.
    pub fn adjust(&mut self, style: &Sound, volumes: Volumes) {
        if let Some(output) = &mut self.output {
            output.music.adjust(volumes.music, style.music);
            output.ambience.adjust(volumes.ambience, style.ambience);
            // Effects get their level when they start.
            output.effects.adjust(volumes.effects, 0.0);
        }
    }

    /// Plays the sound for something that just happened, as heard from the camera.
    pub fn play(&mut self, cue: Cue, camera: &Camera, style: &Sound) {
        let Some(output) = &mut self.output else {
            return;
        };
        let (clip, level, place) = match cue {
            Cue::Step(place) => {
                self.steps += 1;
                let clip = &self.clips.steps[self.steps % self.clips.steps.len()];
                // Slightly different pitches keep steps from sounding like a machine.
                let pitch = [1.0, 0.94, 1.07, 0.98, 1.03][self.steps % 5];
                (clip.playback_rate(pitch), style.steps, place)
            }
            Cue::Wake(place) => (self.clips.wake.clone(), style.lantern, place),
            Cue::Sleep(place) => (self.clips.sleep.clone(), style.lantern, place),
        };
        let level = level + distance_level(place.distance(camera.position), style.distance);
        output
            .effects
            .play(clip.volume(level).panning(side(camera, place)));
    }
}

/// Change in decibels at a distance, compared to `natural`. Sound spreads over a sphere, so twice
/// the distance halves the pressure, which is 6 dB less.
fn distance_level(distance: f32, natural: f32) -> f32 {
    // Right at the source it would become infinitely loud.
    let ratio = (distance / natural.max(0.1)).max(0.25);
    -20.0 * ratio.log10()
}

/// Hearing works in ratios: about 10 dB less sounds half as loud. A slider that scaled the wave
/// directly would do almost nothing in its upper half, so this one squares it first.
fn slider_level(slider: f32) -> Decibels {
    if slider <= 0.0 {
        return Decibels::SILENCE;
    }
    Decibels(20.0 * (slider * slider).log10())
}

/// -1 is fully left, 1 is fully right.
fn side(camera: &Camera, place: Vec3) -> f32 {
    let right = Quat::from_rotation_y(camera.yaw) * Vec3::X;
    (place - camera.position).normalize_or_zero().dot(right) * WIDTH
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_sounds_load() {
        let clips = Clips::load().unwrap();
        assert!(clips.ambience.duration().as_secs() > 5);
    }

    #[test]
    fn twice_as_far_is_six_decibels_less() {
        assert_eq!(distance_level(11.0, 11.0), 0.0);
        assert!((distance_level(22.0, 11.0) + 6.02).abs() < 0.01);
        assert!((distance_level(0.0, 11.0) - 12.04).abs() < 0.01);
    }

    #[test]
    fn slider_goes_from_silence_to_unchanged() {
        assert_eq!(slider_level(0.0), Decibels::SILENCE);
        assert_eq!(slider_level(1.0), Decibels(0.0));
        assert!((slider_level(0.5).0 + 12.04).abs() < 0.01);
    }

    #[test]
    fn sounds_come_from_the_side_they_are_on() {
        let camera = Camera::looking_at(Vec3::new(0.0, 2.0, 10.0), Vec3::ZERO, 0.6);
        assert!(side(&camera, Vec3::new(4.0, 0.0, 0.0)) > 0.1);
        assert!(side(&camera, Vec3::new(-4.0, 0.0, 0.0)) < -0.1);
        assert!(side(&camera, Vec3::ZERO).abs() < 0.001);
    }
}
