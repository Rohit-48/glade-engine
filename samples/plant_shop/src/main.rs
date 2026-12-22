//! A plant shop inside a parked spacecraft. So far it is only a look: nothing can be played yet.

// The packaged game opens no console next to its window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod camera;
mod keeper;
#[cfg(test)]
mod pictures;

use engine::prelude::*;

use camera::{ShopCamera, View};

const SCENE: &str = "shop";

#[derive(Default)]
struct PlantShop {
    view: Option<View>,
}

impl Game for PlantShop {
    fn start(&mut self, _: &mut World, ctx: &mut Context) {
        ctx.load_scene(SCENE);
    }

    fn loaded(&mut self, world: &mut World, ctx: &mut Context) -> Result<()> {
        let limits = world.query::<&ShopCamera>().iter().next().cloned();
        self.view = Some(View::new(ctx.camera, ctx.focus, limits.unwrap_or_default()));
        Ok(())
    }

    fn step(&mut self, world: &mut World, ctx: &mut Context) {
        keeper::animate(world, ctx.dt());
        if let Some(view) = &mut self.view {
            ctx.camera = view.step(&mut ctx.input);
        }
    }
}

fn app() -> App {
    App::new("Plant shop")
        .plugins((Bloom, Foliage, Glass, Lamps, Outlines))
        .component::<ShopCamera>("shop_camera")
        .component::<keeper::Keeper>("keeper")
}

fn main() -> ExitCode {
    app().run(PlantShop::default())
}
