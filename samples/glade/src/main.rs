//! The glade: a creature, a lantern and a lot of grass. The first sample of the engine.

// The packaged game opens no console next to its window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod creature;
mod game;
mod lantern;
mod menu;
#[cfg(test)]
mod pictures;
mod save;
mod stage_camera;

use engine::prelude::*;

use game::Glade;

fn app() -> App {
    App::new("Glade")
        .plugins((DefaultPlugins, Foliage, Grass, Glass))
        .component::<creature::Creature>("creature")
        .component::<lantern::Lantern>("lantern")
        .component::<stage_camera::StageCamera>("stage_camera")
        .style::<lantern::LanternStyle>()
        .style::<audio::Sound>()
        // Starts with the lantern awake.
        .flag("awake")
}

fn main() -> ExitCode {
    app().run(Glade::default())
}
