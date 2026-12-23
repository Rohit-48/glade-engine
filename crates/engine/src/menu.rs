//! The menu of a game: its own entries, and the ones that every game has.

use egui::{Color32, RichText, vec2};
use serde::{Deserialize, Serialize};

use crate::{
    color::Color,
    settings::Settings,
    style::{Panel, Section},
};

/// What a game's menu contains. The engine adds "Continue", "Settings" and "Quit".
pub struct Menu<'a> {
    pub title: &'a str,
    /// The game's own entries. Choosing one closes the menu.
    pub entries: &'a [&'a str],
    /// There is a game to go back to, with "Continue" or Escape.
    pub can_continue: bool,
    /// The game stands still while the menu is open. Sounds and the wind go on.
    pub pauses: bool,
    /// Small text at the bottom, for example the keys.
    pub help: &'a str,
}

/// What happened in the menu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MenuEvent<'a> {
    /// The player has interrupted the game. A good moment to save.
    Opened,
    /// One of the game's own entries.
    Chosen(&'a str),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MenuStyle {
    pub title: Color,
    pub text: Color,
    pub button: Color,
    /// The button under the mouse, or the one that Enter chooses.
    pub selected: Color,
    pub board: Color,
    /// 0 is invisible, 1 hides the world behind the menu.
    pub board_opacity: f32,
}

impl Default for MenuStyle {
    fn default() -> Self {
        Self {
            title: Color::hex(0xffffff),
            text: Color::hex(0xe4e8ec),
            button: Color::hex(0x36404c),
            selected: Color::hex(0x4f7396),
            board: Color::hex(0x161b21),
            board_opacity: 0.85,
        }
    }
}

impl Section for MenuStyle {
    const NAME: &str = "menu";
    const TITLE: &str = "Menu";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.color("Title", &mut self.title);
        panel.color("Text", &mut self.text);
        panel.color("Button", &mut self.button);
        panel.color("Selected button", &mut self.selected);
        panel.color("Board", &mut self.board);
        panel.slider("Board opacity", &mut self.board_opacity, 0.0..=1.0);
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) enum Page {
    #[default]
    Closed,
    Main,
    Settings,
}

/// What a click means before the game hears of it.
#[derive(Clone, Copy)]
enum Click<'a> {
    Continue,
    Own(&'a str),
    Settings,
    Back,
    Quit,
}

pub(crate) struct Shown<'a> {
    pub event: Option<MenuEvent<'a>>,
    pub quit: bool,
}

impl Page {
    pub fn is_open(self) -> bool {
        self != Self::Closed
    }

    /// Reacts to Escape, draws the menu if it is open, and reacts to clicks.
    pub fn show<'a>(
        &mut self,
        context: &egui::Context,
        menu: &Menu<'a>,
        settings: &mut Settings,
        style: &MenuStyle,
    ) -> Shown<'a> {
        let mut shown = Shown {
            event: None,
            quit: false,
        };
        if context.input(|input| input.key_pressed(egui::Key::Escape)) {
            *self = match self {
                Self::Closed => {
                    shown.event = Some(MenuEvent::Opened);
                    Self::Main
                }
                Self::Main if menu.can_continue => Self::Closed,
                Self::Main | Self::Settings => Self::Main,
            };
        }
        if !self.is_open() {
            return shown;
        }
        let mut click = None;
        let [r, g, b, _] = color(style.board).to_array();
        let opacity = (style.board_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        egui::Area::new(egui::Id::unique("menu"))
            .anchor(egui::Align2::CENTER_CENTER, (0.0, 0.0))
            .show(context, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(r, g, b, opacity))
                    .corner_radius(18)
                    .inner_margin(32)
                    .show(ui, |ui| {
                        ui.set_width(match self {
                            Self::Settings => 330.0,
                            _ => 260.0,
                        });
                        ui.spacing_mut().item_spacing.y = 12.0;
                        let widgets = &mut ui.visuals_mut().widgets;
                        for (widget, fill) in [
                            (&mut widgets.inactive, style.button),
                            (&mut widgets.hovered, style.selected),
                            // Also what the keyboard has selected.
                            (&mut widgets.active, style.selected),
                        ] {
                            (widget.bg_fill, widget.weak_bg_fill) = (color(fill), color(fill));
                        }
                        ui.vertical_centered(|ui| {
                            click = match self {
                                Self::Settings => settings_page(ui, settings, style),
                                _ => {
                                    let has_settings = !settings.channels.is_empty()
                                        || !settings.numbers.is_empty()
                                        || !settings.choices.is_empty();
                                    main_page(ui, menu, has_settings, style)
                                }
                            };
                        });
                    });
            });
        match click {
            None => {}
            Some(Click::Continue) => *self = Self::Closed,
            Some(Click::Own(entry)) => {
                *self = Self::Closed;
                shown.event = Some(MenuEvent::Chosen(entry));
            }
            Some(Click::Settings) => *self = Self::Settings,
            Some(Click::Back) => *self = Self::Main,
            Some(Click::Quit) => shown.quit = true,
        }
        shown
    }
}

fn main_page<'a>(
    ui: &mut egui::Ui,
    menu: &Menu<'a>,
    has_settings: bool,
    style: &MenuStyle,
) -> Option<Click<'a>> {
    title(ui, menu.title, style);
    let mut entries = Vec::new();
    if menu.can_continue {
        entries.push(("Continue", Click::Continue));
    }
    entries.extend(menu.entries.iter().map(|entry| (*entry, Click::Own(entry))));
    if has_settings {
        entries.push(("Settings", Click::Settings));
    }
    entries.push(("Quit", Click::Quit));
    let click = buttons(ui, &entries, style);
    let help = RichText::new(menu.help).size(13.0);
    ui.label(help.color(color(style.text).gamma_multiply(0.7)));
    click
}

fn settings_page(
    ui: &mut egui::Ui,
    settings: &mut Settings,
    style: &MenuStyle,
) -> Option<Click<'static>> {
    title(ui, "Settings", style);
    // In a small window the list scrolls. The title and the button always fit.
    let room = ui.ctx().content_rect().height() - 230.0;
    let list = egui::ScrollArea::vertical().max_height(room.max(80.0));
    list.show(ui, |ui| {
        egui::Grid::new("volumes").show(ui, |ui| {
            ui.spacing_mut().slider_width = 160.0;
            // The part up to the knob is filled, and a line makes the knob stand out on any board.
            ui.visuals_mut().selection.bg_fill = color(style.selected);
            let widgets = &mut ui.visuals_mut().widgets;
            for widget in [
                &mut widgets.inactive,
                &mut widgets.hovered,
                &mut widgets.active,
            ] {
                widget.fg_stroke = egui::Stroke::new(1.5, color(style.text));
            }
            for channel in settings.channels.clone() {
                let name = RichText::new(&channel).size(16.0);
                ui.label(name.color(color(style.text)));
                let mut volume = settings.volume(&channel);
                let slider = egui::Slider::new(&mut volume, 0.0..=1.0);
                ui.add(slider.show_value(false).trailing_fill(true));
                settings.set_volume(&channel, volume);
                ui.end_row();
            }
            for number in settings.numbers.clone() {
                let name = RichText::new(number.name).size(16.0);
                ui.label(name.color(color(style.text)));
                let mut value = settings.number(number.name);
                let slider = egui::Slider::new(&mut value, number.least..=number.most);
                let slider = slider.step_by(number.step.into()).show_value(false);
                ui.add(slider.trailing_fill(true));
                settings.set_number(number.name, value);
                // Rounding hides what is left over from calculating with steps.
                let shown = (value * 100.0).round() / 100.0;
                let shown = RichText::new(format!("{shown}{}", number.unit)).size(14.0);
                ui.label(shown.color(color(style.text)));
                ui.end_row();
            }
            for choice in settings.choices.clone() {
                let name = RichText::new(choice.name).size(16.0);
                ui.label(name.color(color(style.text)));
                let option = RichText::new(settings.choice(choice.name)).size(16.0);
                let button = egui::Button::new(option.color(color(style.text)));
                // As wide as the sliders. A click goes on to the next option.
                if ui.add(button.min_size(vec2(160.0, 28.0))).clicked() {
                    settings.choose_next(choice);
                }
                ui.end_row();
            }
        });
    });
    buttons(ui, &[("Back", Click::Back)], style)
}

fn title(ui: &mut egui::Ui, text: &str, style: &MenuStyle) {
    ui.label(RichText::new(text).size(44.0).color(color(style.title)));
}

fn buttons<'a>(
    ui: &mut egui::Ui,
    entries: &[(&str, Click<'a>)],
    style: &MenuStyle,
) -> Option<Click<'a>> {
    let mut click = None;
    for (index, (text, meaning)) in entries.iter().enumerate() {
        let text = RichText::new(*text).size(20.0).color(color(style.text));
        let button = ui.add(egui::Button::new(text).min_size(vec2(220.0, 42.0)));
        // Something is always selected, so that Enter works without the mouse.
        if index == 0 && ui.memory(|memory| memory.focused().is_none()) {
            button.request_focus();
        }
        if button.clicked() {
            click = Some(*meaning);
        }
    }
    click
}

fn color(color: Color) -> Color32 {
    color.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A menu on a screen of its own.
    struct Screen {
        context: egui::Context,
        page: Page,
        settings: Settings,
        can_continue: bool,
    }

    impl Screen {
        fn new(page: Page, can_continue: bool) -> Self {
            let mut settings = Settings::default();
            settings.channels = vec!["Music".into()];
            Self {
                context: egui::Context::default(),
                page,
                settings,
                can_continue,
            }
        }

        fn draw(
            &mut self,
            events: Vec<egui::Event>,
        ) -> (Option<MenuEvent<'static>>, bool, egui::FullOutput) {
            let menu = Menu {
                title: "Test",
                entries: &["New game"],
                can_continue: self.can_continue,
                pauses: false,
                help: "",
            };
            let (mut event, mut quit) = (None, false);
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let style = MenuStyle::default();
            let mut output = self.context.run_ui(input, |ui| {
                let shown = self.page.show(ui.ctx(), &menu, &mut self.settings, &style);
                event = shown.event.or(event);
                quit |= shown.quit;
            });
            output.textures_delta.clear();
            (event, quit, output)
        }

        fn wait(&mut self, frames: usize) {
            for _ in 0..frames {
                let (event, quit, _) = self.draw(vec![]);
                assert_eq!((event, quit), (None, false));
            }
        }

        fn press(&mut self, key: egui::Key) -> (Option<MenuEvent<'static>>, bool) {
            self.wait(3);
            let press = egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            };
            let (event, quit, _) = self.draw(vec![press]);
            (event, quit)
        }
    }

    #[test]
    fn the_selected_entry_is_highlighted() {
        let mut screen = Screen::new(Page::Main, true);
        // The menu fades in first.
        screen.wait(30);
        let selected = color(MenuStyle::default().selected);
        let filled =
            |shape: &egui::Shape| matches!(shape, egui::Shape::Rect(rect) if rect.fill == selected);
        let output = screen.draw(vec![]).2;
        let highlighted = output.shapes.iter().filter(|s| filled(&s.shape)).count();
        assert_eq!(highlighted, 1);
    }

    #[test]
    fn enter_chooses_the_first_entry() {
        let mut screen = Screen::new(Page::Main, false);
        // Escape makes egui forget what was selected, and there is no game to go back to.
        assert_eq!(screen.press(egui::Key::Escape), (None, false));
        let chosen = Some(MenuEvent::Chosen("New game"));
        assert_eq!(screen.press(egui::Key::Enter), (chosen, false));
        assert_eq!(screen.page, Page::Closed);

        let mut screen = Screen::new(Page::Main, true);
        assert_eq!(screen.press(egui::Key::Enter), (None, false));
        assert_eq!(screen.page, Page::Closed);
    }

    #[test]
    fn escape_opens_goes_back_and_closes() {
        let mut screen = Screen::new(Page::Closed, true);
        let opened = Some(MenuEvent::Opened);
        assert_eq!(screen.press(egui::Key::Escape), (opened, false));
        assert_eq!(screen.page, Page::Main);
        screen.page = Page::Settings;
        assert_eq!(screen.press(egui::Key::Escape), (None, false));
        assert_eq!(screen.page, Page::Main);
        assert_eq!(screen.press(egui::Key::Escape), (None, false));
        assert_eq!(screen.page, Page::Closed);
    }

    #[test]
    fn the_keyboard_reaches_every_page() {
        let mut screen = Screen::new(Page::Main, true);
        // Continue, New game, Settings, Quit.
        for _ in 0..2 {
            screen.press(egui::Key::ArrowDown);
        }
        screen.press(egui::Key::Enter);
        assert_eq!(screen.page, Page::Settings);
        // Looking at the sliders changes nothing.
        screen.wait(3);
        assert_eq!(
            screen.settings.volume("Music"),
            Settings::default().volume("Music")
        );
        screen.press(egui::Key::ArrowUp);
        screen.press(egui::Key::ArrowLeft);
        let volume = screen.settings.volume("Music");
        assert!(volume < Settings::default().volume("Music"), "{volume}");
        screen.press(egui::Key::Escape);
        for _ in 0..3 {
            screen.press(egui::Key::ArrowDown);
        }
        assert_eq!(screen.press(egui::Key::Enter), (None, true));
    }
}
