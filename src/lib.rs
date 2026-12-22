//! Glade: a small stylised 3D engine. See PLAN.md for the architecture.

pub mod animation;
pub mod app;
pub mod assets;
pub mod audio;
pub mod camera;
pub mod color;
pub mod grass;
pub mod headless;
pub mod input;
pub mod menu;
pub mod physics;
pub mod reload;
pub mod render;
pub mod save;
pub mod scene;
pub mod sim;
pub mod style;
pub mod time;

use std::{path::PathBuf, sync::LazyLock};

/// A packaged game has its assets next to the program. `cargo run` uses the ones in the repository.
static ASSETS: LazyLock<PathBuf> = LazyLock::new(|| {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("assets")))
        .filter(|folder| folder.is_dir())
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"))
});

/// Full path of a file in `assets/`.
pub fn asset_path(relative: &str) -> PathBuf {
    ASSETS.join(relative)
}
