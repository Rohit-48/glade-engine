//! What happens in the glade, from start to saving.

use engine::{
    egui::{self, RichText},
    prelude::*,
};

use crate::{
    creature, lantern,
    stage_camera::{FollowCamera, StageCamera},
};

pub const SCENE: &str = "demo";
/// Name of the only saved game.
const SLOT: &str = "save";
const KEYS: &str =
    "WASD walks, E wakes the lantern\nRight mouse turns, wheel zooms\nEsc opens this menu";

#[derive(Default)]
pub struct Glade {
    /// There is a game to go back to, and to save.
    has_game: bool,
    follow: Option<FollowCamera>,
    /// What E would do right now.
    pub hint: Option<&'static str>,
}

impl Game for Glade {
    fn start(&mut self, _: &mut World, ctx: &mut Context) {
        self.has_game = ctx.load(SLOT);
        if !self.has_game {
            ctx.load_scene(SCENE);
        }
        ctx.open_menu();
        ctx.play("music", None);
        ctx.play("ambience", None);
    }

    fn loaded(&mut self, world: &mut World, ctx: &mut Context) -> Result<()> {
        lantern::prepare(world, ctx);
        let creature = creature::prepare(world, ctx)?;
        let limits = world.query::<&StageCamera>().iter().next().cloned();
        let old = self.follow.take().filter(|_| ctx.scene_edited());
        if let (Some((home, feet)), Some(limits)) = (creature, limits) {
            let mut follow = FollowCamera::new(ctx.camera, ctx.focus, limits, home);
            if let Some(old) = old {
                follow.keep_view(&old);
                ctx.camera = follow.camera();
            } else if feet != home {
                // A new game starts with the camera of the scene file, a saved one doesn't.
                ctx.camera = follow.jump(feet);
            }
            self.follow = Some(follow);
        }
        if let Some((_, feet)) = creature {
            ctx.focus = feet;
        }
        Ok(())
    }

    fn step(&mut self, world: &mut World, ctx: &mut Context) {
        let wish = Vec2::new(
            ctx.input.axis(KeyCode::KeyA, KeyCode::KeyD),
            ctx.input.axis(KeyCode::KeyS, KeyCode::KeyW),
        );
        let pressed = ctx.input.take_press(KeyCode::KeyE) && self.hint.is_some();
        let touched = creature::interact(world, pressed);
        let lantern = lantern::find(world);
        let pushing = creature::walk(world, ctx, wish, lantern);
        if let Some((feet, _)) = creature::find(world) {
            ctx.focus = feet;
        }
        lantern::update(world, ctx, touched, pushing);
        let busy = ctx.is_flying() || creature::is_interacting(world);
        self.hint = lantern::hint(world, ctx.focus).filter(|_| !busy);
        if let Some(follow) = &mut self.follow {
            ctx.camera = follow.step(&mut ctx.input, ctx.focus);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &World, ctx: &mut Context) {
        let menu = Menu {
            title: "Glade",
            entries: if self.has_game {
                &["New game"]
            } else {
                &["Start"]
            },
            can_continue: self.has_game,
            pauses: false,
            help: KEYS,
        };
        match ctx.menu(ui, &menu) {
            Some(MenuEvent::Opened) => ctx.save(SLOT),
            // Either of the two entries.
            Some(MenuEvent::Chosen(_)) => {
                self.has_game = true;
                ctx.load_scene(SCENE);
            }
            None => {}
        }
        if let Some(hint) = self.hint.filter(|_| !ctx.is_menu_open()) {
            show_hint(ui.ctx(), hint);
        }
    }

    fn closing(&mut self, _: &World, ctx: &mut Context) {
        if self.has_game {
            ctx.save(SLOT);
        }
    }
}

/// One line at the bottom of the screen that says which key does something here.
fn show_hint(context: &egui::Context, hint: &str) {
    egui::Area::new(egui::Id::unique("hint"))
        .anchor(egui::Align2::CENTER_BOTTOM, (0.0, -36.0))
        .interactable(false)
        .show(context, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(hint).size(18.0)).extend());
            });
        });
}
