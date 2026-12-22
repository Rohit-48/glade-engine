//! A small 3D game engine. A game implements `Game` and starts it with `App`. See
//! docs/ENGINE_PLAN.md for the design, and `template/` for the smallest possible game.

pub mod animation;
mod app;
pub mod assets;
pub mod camera;
pub mod color;
mod files;
mod game;
pub mod headless;
pub mod input;
mod logging;
mod menu;
pub mod plugins;
mod reload;
mod render;
mod ron_fields;
mod runner;
mod save;
pub mod scene;
mod settings;
pub mod style;
pub mod time;
mod transform;

pub use app::App;
pub use game::{Component, Context, Game, Plugin, Plugins, Setup};
pub use menu::{Menu, MenuEvent, MenuStyle};
pub use runner::Runner;
pub use save::{Convert, SavedGame};
pub use settings::Settings;
pub use transform::{Blend, Start, Transform};

// Games use these through the engine, so that there is only one version of each.
pub use {egui, glam, hecs, image};

/// What nearly every game needs.
pub mod prelude {
    pub use std::process::ExitCode;

    pub use anyhow::Result;
    pub use glam::{Mat4, Quat, Vec2, Vec3};
    pub use hecs::{Entity, World};
    pub use serde::{Deserialize, Serialize};
    pub use winit::keyboard::KeyCode;

    pub use crate::{
        App, Context, Game, Menu, MenuEvent, Plugin, Setup, Transform, camera::Camera, egui::Ui,
        input::Input, plugins::*, time::STEP,
    };
}

use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};

/// A packaged game has its assets next to the program. Cargo tells programs it runs where their
/// package is, so no path of this computer ends up in the program.
static ASSETS: LazyLock<PathBuf> = LazyLock::new(|| {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("assets")));
    let package = std::env::var_os("CARGO_MANIFEST_DIR").map(|p| Path::new(&p).join("assets"));
    [beside, package]
        .into_iter()
        .flatten()
        .find(|folder| folder.is_dir())
        .unwrap_or_else(|| PathBuf::from("assets"))
});

/// Full path of a file in the game's `assets/`.
pub fn asset_path(relative: &str) -> PathBuf {
    ASSETS.join(relative)
}
