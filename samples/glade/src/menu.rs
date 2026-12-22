//! The menu: start, continue, volume and quit.

use engine::egui::{self, Color32, RichText, vec2};

use crate::save::Volumes;

const TITLE: Color32 = Color32::from_rgb(226, 240, 160);
const TEXT: Color32 = Color32::from_rgb(214, 228, 206);
const BUTTON: Color32 = Color32::from_rgb(28, 58, 44);
const SELECTED: Color32 = Color32::from_rgb(66, 112, 62);
const BOARD: Color32 = Color32::from_rgba_premultiplied(5, 20, 17, 215);

#[derive(Default)]
pub struct Menu {
    pub open: bool,
    /// There is a game to go back to.
    pub has_game: bool,
    pub volumes: Volumes,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Choice {
    Continue,
    NewGame,
    Quit,
}

impl Menu {
    pub fn new(has_game: bool, volumes: Volumes) -> Self {
        Self {
            open: true,
            has_game,
            volumes,
        }
    }

    /// Draws the menu and returns what was clicked.
    pub fn show(&mut self, context: &egui::Context) -> Option<Choice> {
        let mut choice = None;
        egui::Area::new(egui::Id::unique("menu"))
            .anchor(egui::Align2::CENTER_CENTER, (0.0, 0.0))
            .show(context, |ui| {
                egui::Frame::new()
                    .fill(BOARD)
                    .corner_radius(18)
                    .inner_margin(32)
                    .show(ui, |ui| {
                        ui.set_width(260.0);
                        ui.spacing_mut().item_spacing.y = 12.0;
                        ui.vertical_centered(|ui| self.contents(ui, &mut choice));
                    });
            });
        choice
    }

    fn contents(&mut self, ui: &mut egui::Ui, choice: &mut Option<Choice>) {
        let widgets = &mut ui.visuals_mut().widgets;
        for (widget, color) in [
            (&mut widgets.inactive, BUTTON),
            (&mut widgets.hovered, SELECTED),
            // Also what the keyboard has selected.
            (&mut widgets.active, SELECTED),
        ] {
            (widget.weak_bg_fill, widget.bg_fill) = (color, color);
        }
        ui.label(RichText::new("Glade").size(44.0).color(TITLE));
        let entries: &[_] = if self.has_game {
            &[
                ("Continue", Choice::Continue),
                ("New game", Choice::NewGame),
                ("Quit", Choice::Quit),
            ]
        } else {
            &[("Start", Choice::NewGame), ("Quit", Choice::Quit)]
        };
        for (index, (text, meaning)) in entries.iter().enumerate() {
            let text = RichText::new(*text).size(20.0).color(TEXT);
            let button = ui.add(egui::Button::new(text).min_size(vec2(220.0, 42.0)));
            // Something is always selected, so that Enter works without the mouse.
            if index == 0 && ui.memory(|memory| memory.focused().is_none()) {
                button.request_focus();
            }
            if button.clicked() {
                *choice = Some(*meaning);
            }
        }
        egui::Grid::new("volumes").show(ui, |ui| {
            ui.spacing_mut().slider_width = 160.0;
            for (name, volume) in [
                ("Music", &mut self.volumes.music),
                ("Ambience", &mut self.volumes.ambience),
                ("Effects", &mut self.volumes.effects),
            ] {
                ui.label(RichText::new(name).size(16.0).color(TEXT));
                ui.add(egui::Slider::new(volume, 0.0..=1.0).show_value(false));
                ui.end_row();
            }
        });
        let keys =
            "WASD walks, E wakes the lantern\nRight mouse turns, wheel zooms\nEsc opens this menu";
        ui.label(
            RichText::new(keys)
                .size(13.0)
                .color(TEXT.gamma_multiply(0.7)),
        );
    }
}

/// One line at the bottom of the screen that says which key does something here.
pub fn show_hint(context: &egui::Context, hint: &str) {
    egui::Area::new(egui::Id::unique("hint"))
        .anchor(egui::Align2::CENTER_BOTTOM, (0.0, -36.0))
        .interactable(false)
        .show(context, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(hint).size(18.0)).extend());
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(context: &egui::Context, menu: &mut Menu, events: Vec<egui::Event>) -> Option<Choice> {
        let mut choice = None;
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut output = context.run_ui(input, |ui| {
            choice = menu.show(ui.ctx()).or(choice);
        });
        output.textures_delta.clear();
        choice
    }

    fn press(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }
    }

    #[test]
    fn the_selected_entry_is_highlighted() {
        let context = egui::Context::default();
        let mut menu = Menu::new(true, Volumes::default());
        let mut highlighted = 0;
        // The menu fades in first.
        for _ in 0..30 {
            let mut output = context.run_ui(Default::default(), |ui| {
                menu.show(ui.ctx());
            });
            output.textures_delta.clear();
            let filled = |shape: &egui::Shape| matches!(shape, egui::Shape::Rect(rect) if rect.fill == SELECTED);
            highlighted = output.shapes.iter().filter(|s| filled(&s.shape)).count();
        }
        assert_eq!(highlighted, 1);
    }

    #[test]
    fn enter_chooses_the_first_entry() {
        for (has_game, expected) in [(false, Choice::NewGame), (true, Choice::Continue)] {
            let context = egui::Context::default();
            let mut menu = Menu::new(has_game, Volumes::default());
            for _ in 0..3 {
                assert_eq!(frame(&context, &mut menu, vec![]), None);
            }
            // Escape makes egui forget what was selected.
            assert_eq!(
                frame(&context, &mut menu, vec![press(egui::Key::Escape)]),
                None
            );
            for _ in 0..2 {
                assert_eq!(frame(&context, &mut menu, vec![]), None);
            }
            let chosen = frame(&context, &mut menu, vec![press(egui::Key::Enter)]);
            assert_eq!(chosen, Some(expected));
            assert_eq!(menu.volumes, Volumes::default());
        }
    }
}
