//! What happens in the glade, from start to saving.

use std::path::PathBuf;

use engine::{egui, prelude::*};

use crate::{
    audio::{Audio, Cue, Sound},
    creature, lantern,
    menu::{Choice, Menu, show_hint},
    save::{Progress, Save},
    stage_camera::{FollowCamera, StageCamera},
};

const SCENE: &str = "demo";

#[derive(Default)]
pub struct Glade {
    menu: Menu,
    /// None in tests and screenshots, which are silent and save nothing.
    audio: Option<Audio>,
    save_path: Option<PathBuf>,
    /// Where the next scene to appear continues.
    saved: Option<Progress>,
    /// The state after the last step. None without a creature.
    progress: Option<Progress>,
    follow: Option<FollowCamera>,
    /// What E would do right now.
    pub hint: Option<&'static str>,
    pub cues: Vec<Cue>,
}

impl Glade {
    #[cfg(test)]
    pub fn continuing(saved: Progress) -> Self {
        Self {
            saved: Some(saved),
            ..Default::default()
        }
    }

    #[cfg(test)]
    pub fn progress(&self) -> Option<Progress> {
        self.progress
    }

    fn save(&self) {
        let Some(path) = &self.save_path else { return };
        let game = self.progress.filter(|_| self.menu.has_game);
        match Save::new(self.menu.volumes, game).store(path) {
            Ok(()) => log::info!("saved the game"),
            Err(error) => log::error!("{error:#}"),
        }
    }

    fn choose(&mut self, choice: Choice, ctx: &mut Context) {
        match choice {
            Choice::Continue => self.menu.open = false,
            Choice::NewGame => {
                self.saved = None;
                self.menu.has_game = true;
                self.menu.open = false;
                ctx.load_scene(SCENE);
            }
            Choice::Quit => ctx.quit(),
        }
    }

    /// Escape goes back and forth between the game and the menu.
    fn toggle_menu(&mut self) {
        if !self.menu.open {
            self.menu.open = true;
            self.save();
        } else if self.menu.has_game {
            self.menu.open = false;
        }
    }
}

impl Game for Glade {
    fn start(&mut self, _: &mut World, ctx: &mut Context) {
        if !ctx.is_headless() {
            let path = ctx.folder().join("save.ron");
            let save = Save::load(&path);
            self.menu = Menu::new(save.game.is_some(), save.volumes);
            self.saved = save.game;
            self.save_path = Some(path);
            ctx.ui_takes_input = true;
        }
        ctx.load_scene(SCENE);
    }

    fn loaded(&mut self, world: &mut World, ctx: &mut Context) -> Result<()> {
        if self.audio.is_none() && !ctx.is_headless() {
            let sound = ctx.style.get::<Sound>();
            self.audio = Some(Audio::new(sound, self.menu.volumes)?);
        }
        let edited = ctx.scene_edited();
        let mut restore = if edited { self.progress } else { self.saved };
        if let Some(saved) = &mut restore
            && !edited
        {
            saved.lantern_awake |= ctx.flag("awake");
        }
        let awake = restore.map_or(ctx.flag("awake"), |saved| saved.lantern_awake);
        lantern::prepare(world, ctx, awake);

        let home = creature::prepare(world, ctx)?;
        let limits = world.query::<&StageCamera>().iter().next().cloned();
        let mut follow = home
            .zip(limits)
            .map(|(home, limits)| FollowCamera::new(ctx.camera, ctx.focus, limits, home));
        if let Some(saved) = &restore {
            creature::restore(world, ctx, saved);
        }
        let now = creature::find(world);
        if let (Some(follow), Some((feet, _))) = (&mut follow, now) {
            match &self.follow {
                Some(old) if edited => {
                    follow.keep_view(old);
                    ctx.camera = follow.camera();
                }
                _ if restore.is_some() => ctx.camera = follow.jump(feet),
                // A new game starts with the camera of the scene file.
                _ => {}
            }
        }
        if let Some((feet, yaw)) = now {
            ctx.focus = feet;
            self.progress = Some(Progress {
                feet,
                yaw,
                lantern_awake: awake,
            });
        }
        self.saved = None;
        self.follow = follow;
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
        let pushing = creature::walk(world, ctx, wish, lantern, &mut self.cues);
        let now = creature::find(world);
        if let Some((feet, _)) = now {
            ctx.focus = feet;
        }
        lantern::update(world, ctx, touched, pushing, &mut self.cues);
        let busy = ctx.is_flying() || creature::is_interacting(world);
        self.hint = lantern::hint(world, ctx.focus).filter(|_| !busy);
        if let Some(follow) = &mut self.follow {
            ctx.camera = follow.step(&mut ctx.input, ctx.focus);
        }
        self.progress = now.map(|(feet, yaw)| Progress {
            feet,
            yaw,
            lantern_awake: lantern::is_awake(world),
        });

        if let Some(audio) = &mut self.audio {
            let sound = ctx.style.get::<Sound>();
            for cue in self.cues.drain(..) {
                audio.play(cue, &ctx.camera, sound);
            }
            if ctx.folder_changed("audio") {
                match audio.reload(sound) {
                    Ok(()) => log::info!("reloaded sounds"),
                    Err(error) => log::error!("kept the old sounds: {error:#}"),
                }
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &World, ctx: &mut Context) {
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.toggle_menu();
        }
        if self.menu.open {
            if let Some(choice) = self.menu.show(ui.ctx()) {
                self.choose(choice, ctx);
            }
        } else if let Some(hint) = self.hint {
            show_hint(ui.ctx(), hint);
        }
        ctx.ui_takes_input = self.menu.open;
        if let Some(audio) = &mut self.audio {
            audio.adjust(ctx.style.get::<Sound>(), self.menu.volumes);
        }
    }

    fn closing(&mut self, _: &World, _: &mut Context) {
        self.save();
    }
}
