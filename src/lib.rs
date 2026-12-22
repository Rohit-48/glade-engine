//! Glade: a small stylised 3D engine. See PLAN.md for the architecture.

pub mod animation;
pub mod app;
pub mod assets;
pub mod camera;
pub mod color;
pub mod grass;
pub mod headless;
pub mod input;
pub mod physics;
pub mod reload;
pub mod render;
pub mod scene;
pub mod sim;
pub mod style;
pub mod time;

use std::path::PathBuf;

/// Full path of a file in `assets/`.
pub fn asset_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join(relative)
}
