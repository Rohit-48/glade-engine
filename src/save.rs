//! Remembers the game and the settings between runs.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Raise this when old files can no longer be read as they are, and convert them in `parse`.
const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Save {
    version: u32,
    pub volumes: Volumes,
    /// None until a game was started.
    pub game: Option<Progress>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    /// Where the character stands.
    pub feet: Vec3,
    pub yaw: f32,
    pub lantern_awake: bool,
}

/// The sliders in the menu, from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Volumes {
    pub music: f32,
    pub ambience: f32,
    pub effects: f32,
}

impl Default for Volumes {
    fn default() -> Self {
        Self {
            music: 0.8,
            ambience: 0.8,
            effects: 0.8,
        }
    }
}

impl Default for Save {
    fn default() -> Self {
        Self::new(Volumes::default(), None)
    }
}

/// Where the program may write. The folder it is installed in can be read-only.
pub fn folder() -> PathBuf {
    match std::env::var_os("APPDATA") {
        Some(data) => PathBuf::from(data).join("Glade"),
        None => PathBuf::from("."),
    }
}

impl Save {
    pub fn new(volumes: Volumes, game: Option<Progress>) -> Self {
        Self {
            version: VERSION,
            volumes,
            game,
        }
    }

    /// A missing file is a first start. A damaged one is set aside instead of overwritten.
    pub fn load(path: &Path) -> Self {
        let loaded = match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Self::default(),
            Err(error) => Err(error.into()),
        };
        loaded.unwrap_or_else(|error| {
            let aside = path.with_extension("damaged.ron");
            log::error!(
                "starting fresh, the old save is now {}: {error:#}",
                aside.display()
            );
            if let Err(error) = std::fs::rename(path, &aside) {
                log::error!("could not set the old save aside: {error}");
            }
            Self::default()
        })
    }

    fn parse(text: &str) -> Result<Self> {
        /// The rest of the file may look different in another version, so this is read first.
        #[derive(Deserialize)]
        struct Header {
            version: u32,
        }
        let Header { version } = ron::from_str(text)?;
        anyhow::ensure!(
            version == VERSION,
            "it has version {version}, but this game reads version {VERSION}"
        );
        let mut save: Self = ron::from_str(text)?;
        let volumes = &mut save.volumes;
        for volume in [
            &mut volumes.music,
            &mut volumes.ambience,
            &mut volumes.effects,
        ] {
            anyhow::ensure!(volume.is_finite(), "a volume is not a number");
            *volume = volume.clamp(0.0, 1.0);
        }
        if let Some(game) = save.game {
            anyhow::ensure!(
                game.feet.is_finite() && game.yaw.is_finite(),
                "the position is not a number"
            );
        }
        Ok(save)
    }

    /// Writes a second file first and then swaps them, so a crash halfway never costs the old save.
    pub fn store(&self, path: &Path) -> Result<()> {
        let text = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::new().new_line("\n"))?;
        let write = || {
            if let Some(folder) = path.parent() {
                std::fs::create_dir_all(folder)?;
            }
            let new = path.with_extension("new.ron");
            std::fs::write(&new, text)?;
            std::fs::rename(&new, path)
        };
        write().with_context(|| format!("could not write {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for each test, removed afterwards.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("glade-save-{name}-{}", std::process::id()));
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn saving_and_loading_gives_the_same_back() {
        let folder = Folder::new("same");
        let path = folder.0.join("save.ron");
        assert_eq!(Save::load(&path), Save::default());
        for music in [0.25, 0.5] {
            let volumes = Volumes {
                music,
                ..Default::default()
            };
            let progress = Progress {
                feet: Vec3::new(1.5, -0.25, 3.0),
                yaw: -2.0,
                lantern_awake: true,
            };
            let save = Save::new(volumes, Some(progress));
            save.store(&path).unwrap();
            assert_eq!(Save::load(&path), save);
        }
    }

    #[test]
    fn a_damaged_save_is_kept_aside() {
        let folder = Folder::new("damaged");
        std::fs::create_dir_all(&folder.0).unwrap();
        let path = folder.0.join("save.ron");
        for text in [
            "(version: 1, volu",
            "(version: 1, volumes: (music: NaN, ambience: 1.0, effects: 1.0), game: None)",
            // From a newer game, and from before there were versions.
            "(version: 2, something: \"new\")",
            "(volume: 0.8, game: None)",
        ] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(Save::load(&path), Save::default());
            let aside = std::fs::read_to_string(folder.0.join("save.damaged.ron"));
            assert_eq!(aside.unwrap(), text);
        }
    }

    #[test]
    fn extreme_volumes_are_limited() {
        let text = "(version: 1, volumes: (music: 7.0, ambience: -1.0, effects: 0.5), game: None)";
        let expected = Volumes {
            music: 1.0,
            ambience: 0.0,
            effects: 0.5,
        };
        assert_eq!(Save::parse(text).unwrap().volumes, expected);
    }
}
