//! Watches folders and reports what changed, so it can be reloaded while running.

use std::{
    collections::BTreeSet,
    path::{Component, Path, PathBuf},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

use anyhow::Result;
use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};

/// Programs save files in several small steps. We wait until nothing has changed for this long,
/// so that we don't read a file that is only half written.
const QUIET: Duration = Duration::from_millis(150);

pub struct Watcher {
    roots: Vec<PathBuf>,
    events: Receiver<notify::Result<notify::Event>>,
    pending: Pending,
    // Stops watching when dropped.
    _watcher: RecommendedWatcher,
}

impl Watcher {
    pub fn new(roots: Vec<PathBuf>) -> Result<Self> {
        let (sender, events) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(sender)?;
        for root in &roots {
            watcher.watch(root, RecursiveMode::Recursive)?;
        }
        Ok(Self {
            roots,
            events,
            pending: Pending::default(),
            _watcher: watcher,
        })
    }

    /// Names of the changed files and folders directly inside the watched ones. Call it once per
    /// frame.
    pub fn poll(&mut self) -> Option<BTreeSet<String>> {
        let now = Instant::now();
        while let Ok(event) = self.events.try_recv() {
            match event {
                Ok(event) if event.kind.is_access() => {}
                Ok(event) => {
                    for path in &event.paths {
                        let mut roots = self.roots.iter();
                        if let Some(inside) = roots.find_map(|root| path.strip_prefix(root).ok()) {
                            self.pending.add(inside, now);
                        }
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
    changes: BTreeSet<String>,
    last: Option<Instant>,
}

impl Pending {
    /// `path` is relative to a watched folder.
    fn add(&mut self, path: &Path, now: Instant) {
        if let Some(Component::Normal(name)) = path.components().next() {
            self.changes.insert(name.to_string_lossy().into_owned());
            self.last = Some(now);
        }
    }

    fn take_if_quiet(&mut self, now: Instant) -> Option<BTreeSet<String>> {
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
        let expected = ["models".to_owned()].into();
        assert_eq!(pending.take_if_quiet(at(260)), Some(expected));
        assert_eq!(pending.take_if_quiet(at(999)), None);
    }
}
