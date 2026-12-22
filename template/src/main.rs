#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use engine::prelude::*;

const SCENE: &str = "start";
/// Name of the saved game.
const SLOT: &str = "save";

struct MyGame;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Spin {
    speed: f32,
}

impl Game for MyGame {
    fn start(&mut self, _: &mut World, ctx: &mut Context) {
        if !ctx.load(SLOT) {
            ctx.load_scene(SCENE);
        }
    }

    fn step(&mut self, world: &mut World, ctx: &mut Context) {
        let turn_around = ctx.input.take_press(KeyCode::Space);
        for (place, spin) in world.query_mut::<(&mut Transform, &mut Spin)>() {
            if turn_around {
                spin.speed = -spin.speed;
                ctx.play("turn", place.position);
            }
            place.rotate_y(spin.speed * ctx.dt());
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &World, ctx: &mut Context) {
        let menu = Menu {
            title: "My game",
            entries: &["New game"],
            can_continue: true,
            pauses: true,
            help: "Space turns the cube the other way",
        };
        if let Some(MenuEvent::Chosen("New game")) = ctx.menu(ui, &menu) {
            ctx.load_scene(SCENE);
        }
    }

    fn closing(&mut self, _: &World, ctx: &mut Context) {
        ctx.save(SLOT);
    }
}

fn main() -> ExitCode {
    App::new("My game")
        .plugins(DefaultPlugins)
        .component::<Spin>("spin")
        .saves::<Spin>()
        .saves::<Transform>()
        .run(MyGame)
}
