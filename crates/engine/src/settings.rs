//! What the player has chosen. It lives in its own file, so that deleting saved games keeps it.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use crate::{files, ron_fields::parse};

const DEFAULT_VOLUME: f32 = 0.8;
/// Dragging a slider changes a setting in every frame. It is written after this many quiet steps.
const QUIET_STEPS: u32 = 30;

/// Everything here is remembered between runs.
#[derive(Default)]
pub struct Settings {
    values: Values,
    /// The audio channels, in the order of the game's `audio.ron`.
    pub(crate) channels: Vec<String>,
    /// None in tests and screenshots, which must not depend on what someone has chosen.
    path: Option<PathBuf>,
    /// What the file contains.
    written: Values,
    /// The values one step ago, and for how long they have been like that.
    before: Values,
    quiet: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Values {
    /// Sliders from 0 to 1, by the name of the audio channel.
    volumes: BTreeMap<String, f32>,
}

impl Settings {
    pub(crate) fn load(folder: &Path) -> Self {
        let path = folder.join("settings.ron");
        let read = || match files::read(&path)? {
            Some(text) => Values::parse(&text),
            None => Ok(Values::default()),
        };
        let values = read().unwrap_or_else(|error| {
            files::set_aside(&path, &error);
            Values::default()
        });
        Self {
            written: values.clone(),
            before: values.clone(),
            values,
            path: Some(path),
            ..Default::default()
        }
    }

    /// The slider of an audio channel, from 0 to 1.
    pub fn volume(&self, channel: &str) -> f32 {
        let volume = self.values.volumes.get(channel);
        volume.copied().unwrap_or(DEFAULT_VOLUME)
    }

    pub fn set_volume(&mut self, channel: &str, volume: f32) {
        // An unusable number, from a damaged file for example, changes nothing.
        if volume.is_finite() && volume != self.volume(channel) {
            let volume = volume.clamp(0.0, 1.0);
            self.values.volumes.insert(channel.to_owned(), volume);
        }
    }

    /// Once per step: writes the file when a change is over.
    pub(crate) fn step(&mut self) {
        if self.values != self.before {
            self.before = self.values.clone();
            self.quiet = 0;
        } else if self.values != self.written {
            self.quiet += 1;
            if self.quiet >= QUIET_STEPS {
                self.write();
            }
        }
    }

    /// Writes the file if anything has changed.
    pub(crate) fn write(&mut self) {
        let Some(path) = &self.path else { return };
        if self.values == self.written {
            return;
        }
        // Not trying again in every step if this fails.
        self.written = self.values.clone();
        let config = ron::ser::PrettyConfig::new().new_line("\n");
        let text = ron::ser::to_string_pretty(&self.values, config).map_err(Into::into);
        match text.and_then(|text| files::write(path, &text)) {
            Ok(()) => log::info!("saved the settings"),
            Err(error) => log::error!("{error:#}"),
        }
    }
}

impl Values {
    fn parse(text: &str) -> Result<Self> {
        let mut values: Self = parse(text)?;
        for (channel, volume) in &mut values.volumes {
            ensure!(
                volume.is_finite(),
                "the volume of {channel} is not a number"
            );
            *volume = volume.clamp(0.0, 1.0);
        }
        Ok(values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::TestFolder;

    #[test]
    fn changes_are_written_once_they_are_over() {
        let folder = TestFolder::new("settings");
        let mut settings = Settings::load(&folder.0);
        assert_eq!(settings.volume("Music"), DEFAULT_VOLUME);
        let file = folder.0.join("settings.ron");
        for step in 0..100 {
            settings.set_volume("Music", step as f32 / 100.0);
            settings.step();
        }
        assert!(!file.exists(), "the slider is still moving");
        for _ in 0..=QUIET_STEPS {
            settings.step();
        }
        assert_eq!(Settings::load(&folder.0).volume("Music"), 0.99);

        // Closing the game doesn't wait.
        settings.set_volume("Music", 7.0);
        settings.write();
        assert_eq!(Settings::load(&folder.0).volume("Music"), 1.0);
    }

    #[test]
    fn a_damaged_file_is_kept_aside() {
        let folder = TestFolder::new("damaged-settings");
        for text in ["(volumes: {\"Mus", "(volumes: {\"Music\": NaN})"] {
            std::fs::write(folder.0.join("settings.ron"), text).unwrap();
            let settings = Settings::load(&folder.0);
            assert_eq!(settings.volume("Music"), DEFAULT_VOLUME);
            let aside = std::fs::read_to_string(folder.0.join("settings.damaged.ron"));
            assert_eq!(aside.unwrap(), text);
        }
    }

    #[test]
    fn without_a_file_nothing_is_written() {
        let mut settings = Settings::default();
        settings.set_volume("Music", 0.1);
        settings.write();
        assert_eq!(settings.volume("Music"), 0.1);
    }
}
