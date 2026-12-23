//! Plays the sounds that `assets/audio.ron` lists.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::Duration,
};

use anyhow::{Context as _, Result, ensure};
use glam::{Quat, Vec3};
use hecs::World;
use kira::{
    AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Tween,
    sound::static_sound::{StaticSoundData, StaticSoundHandle},
    track::{TrackBuilder, TrackHandle},
};
use serde::Deserialize;

use crate::{
    asset_path,
    camera::Camera,
    files,
    game::{Context, Plugin, Plugins, Setup},
    ron_fields::parse,
    settings::Settings,
};

/// How far a sound at the edge of the view moves into one ear. 1 would silence the other ear.
const WIDTH: f32 = 0.6;
/// Loops start softly over this many seconds.
const FADE_IN: u64 = 2;
/// How long all sound takes to fade out and in again when the game rests, in milliseconds.
const REST_FADE: u64 = 300;
/// Pitches of a sound that is played again and again, as shares of its variation. A fixed list that
/// doesn't seem to follow a pattern is enough.
const PITCHES: [f32; 5] = [0.0, -0.86, 1.0, -0.29, 0.43];

/// Switches on `Context::play`. A computer without a sound device stays silent.
pub struct Audio;

impl Plugins for Audio {
    fn add_to(self, list: &mut Vec<Box<dyn Plugin>>) {
        list.push(Box::new(Player::default()));
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct AudioFile {
    /// Each of these gets a slider in the settings.
    channels: Vec<String>,
    sounds: BTreeMap<String, Entry>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    /// WAV files in `assets/audio`. With several, they take turns.
    files: Vec<String>,
    channel: String,
    /// Loudness in decibels. 0 plays the file as it is, and every 10 less sounds about half as loud.
    #[serde(default)]
    level: f32,
    /// Repeats for ever, once it has been started.
    #[serde(default)]
    looped: bool,
    /// How much higher or lower it may be each time, for example 0.07. Keeps footsteps from
    /// sounding like a machine.
    #[serde(default)]
    pitch: f32,
    /// How far from the camera a sound with a place has the loudness above. Closer is louder.
    #[serde(default = "ten")]
    distance: f32,
}

fn ten() -> f32 {
    10.0
}

/// All sounds of a game, ready to play.
#[derive(Default)]
struct Bank {
    channels: Vec<String>,
    sounds: BTreeMap<String, Sound>,
}

struct Sound {
    entry: Entry,
    clips: Vec<StaticSoundData>,
    /// How often it has been played.
    count: usize,
}

impl Bank {
    /// A game without `audio.ron` has no sounds.
    fn load(assets: &Path) -> Result<Self> {
        let path = assets.join("audio.ron");
        let load = || -> Result<Self> {
            let file: AudioFile = match files::read(&path)? {
                Some(text) => parse(&text)?,
                None => AudioFile::default(),
            };
            let folder = assets.join("audio");
            let mut sounds = BTreeMap::new();
            for (name, entry) in file.sounds {
                let known = file.channels.contains(&entry.channel);
                ensure!(
                    known,
                    "sound {name}: no channel is called {}",
                    entry.channel
                );
                ensure!(!entry.files.is_empty(), "sound {name} has no files");
                let clips = entry.files.iter().map(|file| {
                    let path = folder.join(file);
                    let clip = StaticSoundData::from_file(&path);
                    clip.with_context(|| format!("sound {name}: could not load {}", path.display()))
                });
                let sound = Sound {
                    clips: clips.collect::<Result<_>>()?,
                    entry,
                    count: 0,
                };
                sounds.insert(name, sound);
            }
            Ok(Self {
                channels: file.channels,
                sounds,
            })
        };
        load().with_context(|| format!("could not use {}", path.display()))
    }
}

/// What the game wants to hear, and from where.
#[derive(Default)]
pub(crate) struct Sounds {
    pub asked: Vec<(String, Option<Vec3>)>,
    /// The ones from the last step that exist.
    pub played: Vec<(String, Option<Vec3>)>,
    /// How loud loops are, from 0 to 1. Those that are missing have the level from the list.
    pub loudness: BTreeMap<String, f32>,
}

#[derive(Default)]
struct Player {
    bank: Bank,
    output: Option<Output>,
    /// The sound device is opened in the first step, because tests and screenshots do without.
    tried_to_open: bool,
    /// Names that were asked for and don't exist. Each one is reported once.
    unknown: BTreeSet<String>,
}

impl Plugin for Player {
    fn name(&self) -> &'static str {
        "Audio"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        self.bank = Bank::load(&asset_path(""))?;
        setup.channels = Some(self.bank.channels.clone());
        Ok(())
    }

    fn step(&mut self, _: &mut World, ctx: &mut Context) {
        if ctx.changed.contains("audio") || ctx.changed.contains("audio.ron") {
            let new_files = ctx.changed.contains("audio");
            match Bank::load(&asset_path("")) {
                Ok(bank) => {
                    ctx.settings.channels = bank.channels.clone();
                    self.replace(bank, new_files, &ctx.settings);
                    log::info!("reloaded sounds");
                }
                Err(error) => log::error!("kept the old sounds: {error:#}"),
            }
        }
        if !self.tried_to_open && !ctx.headless {
            self.tried_to_open = true;
            self.output = Output::open(&self.bank.channels, &ctx.settings)
                .inspect_err(|error| log::warn!("no sound: {error:#}"))
                .ok();
        }
        if let Some(output) = &mut self.output {
            output.follow(&ctx.settings);
        }
        let sounds = ctx.sounds.as_mut();
        let sounds = sounds.expect("setup has switched it on");
        if let Some(output) = &mut self.output {
            output.set_loudness(&sounds.loudness, &self.bank);
        }
        sounds.played.clear();
        for (name, place) in sounds.asked.drain(..) {
            let Some(sound) = self.bank.sounds.get_mut(&name) else {
                if !self.unknown.contains(&name) {
                    let known: Vec<_> = self.bank.sounds.keys().map(String::as_str).collect();
                    let known = known.join(", ");
                    log::error!("there is no sound called {name} in audio.ron, only {known}");
                    self.unknown.insert(name);
                }
                continue;
            };
            if let Some(output) = &mut self.output {
                output.play(&name, sound, place, &ctx.shown);
            }
            sounds.played.push((name, place));
        }
    }

    fn rest(&mut self, is_resting: bool) {
        if let Some(output) = &mut self.output {
            output.rest(is_resting);
        }
    }
}

impl Player {
    /// Loops that are playing go on with their new loudness. With new files they start again.
    fn replace(&mut self, bank: Bank, new_files: bool, settings: &Settings) {
        let old = std::mem::replace(&mut self.bank, bank);
        let Some(output) = &mut self.output else {
            return;
        };
        output.add_channels(&self.bank.channels, settings);
        for (name, mut playing) in std::mem::take(&mut output.loops) {
            let new = self.bank.sounds.get_mut(&name).filter(|s| s.entry.looped);
            let before = old.sounds.get(&name).map(|sound| &sound.entry);
            let same = |a: &Entry, b: &Entry| a.files == b.files && a.channel == b.channel;
            match new {
                Some(new) if !new_files && before.is_some_and(|old| same(old, &new.entry)) => {
                    playing.set_level(&new.entry);
                    output.loops.insert(name, playing);
                }
                new => {
                    playing.sound.stop(Tween::default());
                    if let Some(new) = new {
                        output.start_loop(&name, new, playing.loudness);
                    }
                }
            }
        }
    }
}

struct Output {
    /// By name.
    channels: BTreeMap<String, Channel>,
    loops: BTreeMap<String, Loop>,
    /// Loudness for loops that start later.
    loudness: BTreeMap<String, f32>,
    /// Stops all sound when dropped.
    manager: AudioManager,
}

struct Loop {
    sound: StaticSoundHandle,
    /// What the game has asked for, from 0 to 1.
    loudness: f32,
}

impl Loop {
    fn set_level(&mut self, entry: &Entry) {
        let level = loop_level(entry, self.loudness);
        self.sound.set_volume(level, Tween::default());
    }
}

/// Sounds that share a slider in the settings.
struct Channel {
    track: TrackHandle,
    /// The slider as the track last heard it, to only send changes.
    volume: f32,
}

impl Output {
    fn open(channels: &[String], settings: &Settings) -> Result<Self> {
        let mut output = Self {
            channels: BTreeMap::new(),
            loops: BTreeMap::new(),
            loudness: BTreeMap::new(),
            manager: AudioManager::<DefaultBackend>::new(AudioManagerSettings::default())?,
        };
        output.add_channels(channels, settings);
        Ok(output)
    }

    /// Makes tracks for channels that have none yet.
    fn add_channels(&mut self, channels: &[String], settings: &Settings) {
        for name in channels {
            if self.channels.contains_key(name) {
                continue;
            }
            let volume = settings.volume(name);
            let track = TrackBuilder::new().volume(slider_level(volume));
            match self.manager.add_sub_track(track) {
                Ok(track) => {
                    let channel = Channel { track, volume };
                    self.channels.insert(name.clone(), channel);
                }
                Err(error) => log::warn!("the channel {name} stays silent: {error}"),
            }
        }
    }

    /// Fades everything out and holds it, or goes on from the same place. This happens on the thread of the
    /// sound device, so the game doesn't have to run meanwhile.
    fn rest(&mut self, is_resting: bool) {
        let fade = Tween {
            duration: Duration::from_millis(REST_FADE),
            ..Default::default()
        };
        for channel in self.channels.values_mut() {
            match is_resting {
                true => channel.track.pause(fade),
                false => channel.track.resume(fade),
            }
        }
    }

    /// Takes over the sliders in the settings.
    fn follow(&mut self, settings: &Settings) {
        for (name, channel) in &mut self.channels {
            let volume = settings.volume(name);
            if channel.volume != volume {
                channel.volume = volume;
                let level = slider_level(volume);
                channel.track.set_volume(level, Tween::default());
            }
        }
    }

    /// Changes the loops whose loudness is a new one. Steps this small can't be heard.
    fn set_loudness(&mut self, loudness: &BTreeMap<String, f32>, bank: &Bank) {
        for (name, &loudness) in loudness {
            self.loudness.insert(name.clone(), loudness);
            let playing = self.loops.get_mut(name);
            let is_new = |playing: &Loop| {
                (playing.loudness - loudness).abs() > 0.004
                    || (loudness == 0.0 && playing.loudness > 0.0)
            };
            if let Some(playing) = playing.filter(|playing| is_new(playing))
                && let Some(sound) = bank.sounds.get(name)
            {
                playing.loudness = loudness;
                playing.set_level(&sound.entry);
            }
        }
    }

    /// Plays a sound as heard from the camera. A loop that is already playing just goes on.
    fn play(&mut self, name: &str, sound: &mut Sound, place: Option<Vec3>, camera: &Camera) {
        if sound.entry.looped {
            if !self.loops.contains_key(name) {
                let loudness = self.loudness.get(name).copied().unwrap_or(1.0);
                self.start_loop(name, sound, loudness);
            }
            return;
        }
        sound.count += 1;
        let (entry, count) = (&sound.entry, sound.count);
        let pitch = 1.0 + entry.pitch * PITCHES[count % PITCHES.len()];
        let mut clip = sound.clips[count % sound.clips.len()].playback_rate(f64::from(pitch));
        let mut level = entry.level;
        if let Some(place) = place {
            level += distance_level(place.distance(camera.position), entry.distance);
            clip = clip.panning(side(camera, place));
        }
        self.start(&entry.channel, clip.volume(level));
    }

    fn start_loop(&mut self, name: &str, sound: &Sound, loudness: f32) {
        let fade = Tween {
            duration: Duration::from_secs(FADE_IN),
            ..Default::default()
        };
        let clip = sound.clips[0].loop_region(..).fade_in_tween(fade);
        let level = loop_level(&sound.entry, loudness);
        if let Some(sound) = self.start(&sound.entry.channel, clip.volume(level)) {
            self.loops.insert(name.to_owned(), Loop { sound, loudness });
        }
    }

    fn start(&mut self, channel: &str, clip: StaticSoundData) -> Option<StaticSoundHandle> {
        let track = &mut self.channels.get_mut(channel)?.track;
        track
            .play(clip)
            .inspect_err(|error| log::warn!("could not play a sound: {error}"))
            .ok()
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

/// The level from the list, turned down as a slider would do it.
fn loop_level(entry: &Entry, loudness: f32) -> Decibels {
    match loudness <= 0.0 {
        true => Decibels::SILENCE,
        false => Decibels(entry.level + slider_level(loudness).0),
    }
}

/// -1 is fully left, 1 is fully right.
fn side(camera: &Camera, place: Vec3) -> f32 {
    let right = Quat::from_rotation_y(camera.yaw) * Vec3::X;
    (place - camera.position).normalize_or_zero().dot(right) * WIDTH
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::TestFolder;

    /// A game's `assets` folder with one short sound and this list.
    fn load(list: &str) -> Result<Bank> {
        let folder = TestFolder::new("audio");
        let samples = [0u8; 200];
        let rate = 8000u32;
        // The smallest WAV header: one channel with 16 bits per sample.
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + samples.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        wav.extend(rate.to_le_bytes());
        wav.extend((rate * 2).to_le_bytes());
        wav.extend(b"\x02\0\x10\0data");
        wav.extend((samples.len() as u32).to_le_bytes());
        wav.extend(samples);
        std::fs::create_dir_all(folder.0.join("audio")).unwrap();
        std::fs::write(folder.0.join("audio/beep.wav"), wav).unwrap();
        std::fs::write(folder.0.join("audio.ron"), list).unwrap();
        Bank::load(&folder.0)
    }

    #[test]
    fn the_list_is_loaded_and_mistakes_name_the_sound() {
        let good = "(channels: [\"Effects\"], sounds: {\"beep\": (files: [\"beep.wav\"], channel: \"Effects\")})";
        let bank = load(good).unwrap();
        assert_eq!(bank.channels, ["Effects"]);
        let beep = &bank.sounds["beep"];
        assert_eq!((beep.clips.len(), beep.entry.distance), (1, 10.0));
        for (from, to, expected) in [
            ("beep.wav", "boop.wav", "boop.wav"),
            ("\"beep.wav\"", "", "no files"),
            ("channel: \"Effects\"", "channel: \"Efects\"", "Efects"),
            (")})", ", lvl: 3)})", "lvl"),
        ] {
            let error = format!("{:#}", load(&good.replace(from, to)).err().unwrap());
            assert!(error.contains(expected), "{error}");
        }
    }

    #[test]
    fn a_game_without_a_list_has_no_sounds() {
        let folder = TestFolder::new("silence");
        assert!(Bank::load(&folder.0).unwrap().sounds.is_empty());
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
    fn a_loop_is_turned_down_from_its_own_level() {
        let entry = Entry {
            files: Vec::new(),
            channel: String::new(),
            level: -8.0,
            looped: true,
            pitch: 0.0,
            distance: 1.0,
        };
        assert_eq!(loop_level(&entry, 1.0), Decibels(-8.0));
        assert!((loop_level(&entry, 0.5).0 + 20.0).abs() < 0.1);
        assert_eq!(loop_level(&entry, 0.0), Decibels::SILENCE);
    }

    #[test]
    fn sounds_come_from_the_side_they_are_on() {
        let camera = Camera::looking_at(Vec3::new(0.0, 2.0, 10.0), Vec3::ZERO, 0.6);
        assert!(side(&camera, Vec3::new(4.0, 0.0, 0.0)) > 0.1);
        assert!(side(&camera, Vec3::new(-4.0, 0.0, 0.0)) < -0.1);
        assert!(side(&camera, Vec3::ZERO).abs() < 0.001);
    }

    /// Needs a sound device. Nothing is played.
    #[test]
    fn sound_fades_out_while_the_game_rests() {
        use kira::track::TrackPlaybackState as State;
        let Ok(mut output) = Output::open(&["Effects".into()], &Settings::default()) else {
            return eprintln!("there is no sound device");
        };
        let waits_for = |output: &mut Output, wanted: State| {
            let began = std::time::Instant::now();
            while output.channels["Effects"].track.state() != wanted {
                assert!(began.elapsed().as_secs() < 5, "never {wanted:?}");
                std::thread::sleep(Duration::from_millis(5));
            }
            began.elapsed()
        };
        output.rest(true);
        let fade = waits_for(&mut output, State::Paused);
        assert!(fade >= Duration::from_millis(REST_FADE / 2), "{fade:?}");
        output.rest(false);
        waits_for(&mut output, State::Playing);
    }
}
