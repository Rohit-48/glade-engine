#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use engine::prelude::*;

struct MyGame;

#[derive(Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Spin {
    speed: f32,
}

impl Game for MyGame {
    fn start(&mut self, _: &mut World, ctx: &mut Context) {
        ctx.load_scene("start");
    }

    fn step(&mut self, world: &mut World, ctx: &mut Context) {
        for (place, spin) in world.query_mut::<(&mut Transform, &Spin)>() {
            place.rotate_y(spin.speed * ctx.dt());
        }
    }
}

fn main() -> ExitCode {
    App::new("My game")
        .plugins(DefaultPlugins)
        .component::<Spin>("spin")
        .run(MyGame)
}
