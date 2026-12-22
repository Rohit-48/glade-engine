//! Small files that a game writes: settings and saved games.

use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Error, Result};

/// The folder for everything a game writes. The one it is installed in can be read-only.
pub fn folder(app_name: &str) -> PathBuf {
    match std::env::var_os("APPDATA") {
        Some(data) => PathBuf::from(data).join(app_name),
        None => PathBuf::from("."),
    }
}

/// None if there is no such file.
pub fn read(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Writes a second file first and then swaps them, so a crash halfway never costs the old one.
pub fn write(path: &Path, text: &str) -> Result<()> {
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

/// Renames a file that can't be used, so that nothing overwrites it.
pub fn set_aside(path: &Path, why: &Error) {
    let aside = path.with_extension("damaged.ron");
    let (from, to) = (path.display(), aside.display());
    log::error!("{from} can't be used and is now {to}: {why:#}");
    if let Err(error) = std::fs::rename(path, &aside) {
        log::error!("could not rename it: {error}");
    }
}

/// A folder of its own for each test, removed afterwards.
#[cfg(test)]
pub struct TestFolder(pub PathBuf);

#[cfg(test)]
impl TestFolder {
    pub fn new(name: &str) -> Self {
        let name = format!("engine-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

#[cfg(test)]
impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
