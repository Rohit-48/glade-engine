//! Watches `assets/` and reports what changed, so it can be reloaded while running.

use std::{
    path::{Component, Path, PathBuf},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

use anyhow::Result;
use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};

/// Programs save files in several small steps. We wait until nothing has changed for this long,
/// so that we don't read a file that is only half written.
const QUIET: Duration = Duration::from_millis(150);

/// Groups of files that are reloaded together.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Changes {
    pub shaders: bool,
    pub style: bool,
    /// Scene files, models and textures.
    pub scene: bool,
    pub sounds: bool,
}

pub struct Watcher {
    root: PathBuf,
    events: Receiver<notify::Result<notify::Event>>,
    pending: Pending,
    // Stops watching when dropped.
    _watcher: RecommendedWatcher,
}

impl Watcher {
    pub fn new(root: PathBuf) -> Result<Self> {
        let (sender, events) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(sender)?;
        watcher.watch(&root, RecursiveMode::Recursive)?;
        Ok(Self {
            root,
            events,
            pending: Pending::default(),
            _watcher: watcher,
        })
    }

    /// Returns what needs reloading now, if anything. Call it once per frame.
    pub fn poll(&mut self) -> Option<Changes> {
        let now = Instant::now();
        while let Ok(event) = self.events.try_recv() {
            match event {
                Ok(event) if event.kind.is_access() => {}
                Ok(event) => {
                    for path in &event.paths {
                        let relative = path.strip_prefix(&self.root).unwrap_or(path);
                        self.pending.add(relative, now);
                    }
                }
                Err(error) => log::warn!("file watcher: {error}"),
            }
        }
        self.pending.take_if_quiet(now)
    }
}

/// Collects changes until they stop coming.
#[derive(Default)]
struct Pending {
    changes: Changes,
    last: Option<Instant>,
}

impl Pending {
    /// `path` is relative to the assets folder.
    fn add(&mut self, path: &Path, now: Instant) {
        let folder = match path.components().next() {
            Some(Component::Normal(name)) => name.to_str(),
            _ => None,
        };
        match folder {
            Some("shaders") => self.changes.shaders = true,
            Some("style.ron") => self.changes.style = true,
            Some("scenes" | "models" | "textures") => self.changes.scene = true,
            Some("audio") => self.changes.sounds = true,
            _ => return,
        }
        self.last = Some(now);
    }

    fn take_if_quiet(&mut self, now: Instant) -> Option<Changes> {
        if now.duration_since(self.last?) < QUIET {
            return None;
        }
        self.last = None;
        Some(std::mem::take(&mut self.changes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_quiet_and_reports_once() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut pending = Pending::default();
        assert_eq!(pending.take_if_quiet(at(0)), None);

        pending.add(Path::new("models/rock_a.glb"), at(0));
        pending.add(Path::new("models/rock_a.glb"), at(100));
        assert_eq!(pending.take_if_quiet(at(200)), None, "still being written");

        let expected = Changes {
            scene: true,
            ..Default::default()
        };
        assert_eq!(pending.take_if_quiet(at(260)), Some(expected));
        assert_eq!(pending.take_if_quiet(at(999)), None);
    }

    #[test]
    fn unrelated_files_are_ignored() {
        let now = Instant::now();
        let mut pending = Pending::default();
        pending.add(Path::new("notes.txt"), now);
        assert_eq!(pending.take_if_quiet(now + QUIET), None);
    }
}
