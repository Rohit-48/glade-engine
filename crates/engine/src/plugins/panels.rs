//! Boards, buttons and bars for a game's own user interface, in the colours of its style file.

use anyhow::Result;
use egui::{
    Align2, Color32, CornerRadius, Frame, Margin, Rect, RichText, Sense, Stroke, StrokeKind,
};
use serde::{Deserialize, Serialize};

use crate::{
    color::Color,
    game::{Plugin, Setup},
    style::{Panel, Section},
};

/// Switches on `PanelStyle`, which draws the user interface of a game.
pub struct Panels;

impl Plugin for Panels {
    fn name(&self) -> &'static str {
        "Panels"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        setup.style::<PanelStyle>();
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PanelStyle {
    pub board: Color,
    pub border: Color,
    pub text: Color,
    /// Text that matters less.
    pub faint: Color,
    pub good: Color,
    pub bad: Color,
    pub button: Color,
    /// The button under the mouse, or the one that the keys have selected.
    pub selected: Color,
    /// The empty part of a bar.
    pub empty: Color,
    /// Width of the border, in points.
    pub line: f32,
    /// How round the corners are, in points.
    pub corner: f32,
}

impl Default for PanelStyle {
    fn default() -> Self {
        Self {
            board: Color::hex(0x20262e),
            border: Color::hex(0x55606c),
            text: Color::hex(0xe4e8ec),
            faint: Color::hex(0x98a2ad),
            good: Color::hex(0x7fc46a),
            bad: Color::hex(0xe0705a),
            button: Color::hex(0x36404c),
            selected: Color::hex(0x4f7396),
            empty: Color::hex(0x12161b),
            line: 1.0,
            corner: 6.0,
        }
    }
}

impl Section for PanelStyle {
    const NAME: &str = "panels";
    const TITLE: &str = "Panels";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.color("Board", &mut self.board);
        panel.color("Border", &mut self.border);
        panel.color("Text", &mut self.text);
        panel.color("Faint text", &mut self.faint);
        panel.color("Good", &mut self.good);
        panel.color("Bad", &mut self.bad);
        panel.color("Button", &mut self.button);
        panel.color("Selected button", &mut self.selected);
        panel.color("Empty bar", &mut self.empty);
        panel.slider("Border width", &mut self.line, 0.0..=6.0);
        panel.slider("Round corners", &mut self.corner, 0.0..=30.0);
    }
}

/// One line of a list to choose from.
#[derive(Debug, Clone, Default)]
pub struct Choice<'a> {
    pub text: &'a str,
    /// At the right end, for example a price.
    pub note: &'a str,
    pub selected: bool,
    /// One that is not available is pale, and can't be clicked.
    pub enabled: bool,
}

impl PanelStyle {
    pub fn stroke(&self) -> Stroke {
        Stroke::new(self.line, self.border)
    }

    /// The background of labels and boards.
    pub fn frame(&self) -> Frame {
        Frame::new()
            .fill(self.board.into())
            .stroke(self.stroke())
            .corner_radius(CornerRadius::same(self.corner as u8))
            .inner_margin(Margin::symmetric(12, 7))
    }

    /// Something at a fixed place on the screen: `anchor` is a corner, an edge or the middle, `offset`
    /// the distance from it. The mouse goes through it if nothing in it can be clicked.
    pub fn board<R>(
        &self,
        ui: &egui::Ui,
        id: &'static str,
        (anchor, offset): (Align2, [f32; 2]),
        clickable: bool,
        contents: impl FnOnce(&mut egui::Ui) -> R,
    ) -> R {
        let margin = if clickable { 22 } else { 12 };
        egui::Area::new(egui::Id::unique(("board", id)))
            .anchor(anchor, offset)
            .interactable(clickable)
            .show(ui.ctx(), |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                let frame = self
                    .frame()
                    .inner_margin(Margin::symmetric(margin, margin * 2 / 3));
                frame.show(ui, contents).inner
            })
            .inner
    }

    pub fn text(&self, words: impl Into<String>, size: f32) -> RichText {
        RichText::new(words).size(size).color(self.text)
    }

    pub fn title(&self, words: impl Into<String>, size: f32) -> RichText {
        self.text(words, size).strong()
    }

    /// A button as wide as the others in its list. True when it was clicked.
    pub fn choice(&self, ui: &mut egui::Ui, choice: &Choice, width: f32) -> bool {
        let sense = match choice.enabled {
            true => Sense::click(),
            false => Sense::hover(),
        };
        let (place, button) = ui.allocate_exact_size([width, 34.0].into(), sense);
        let lit = choice.enabled && (choice.selected || button.hovered());
        let fill = if lit { self.selected } else { self.button };
        let border = match choice.selected {
            true => self.stroke(),
            false => Stroke::NONE,
        };
        let pale = |color: Color| match choice.enabled {
            true => Color32::from(color),
            false => Color32::from(color).gamma_multiply(0.5),
        };
        let painter = ui.painter();
        let corner = (self.corner * 0.6) as u8;
        painter.rect(place, corner, pale(fill), border, StrokeKind::Inside);
        let inner = place.shrink2([12.0, 0.0].into());
        for (at, anchor, words, color) in [
            (
                inner.left_center(),
                Align2::LEFT_CENTER,
                choice.text,
                self.text,
            ),
            (
                inner.right_center(),
                Align2::RIGHT_CENTER,
                choice.note,
                self.faint,
            ),
        ] {
            painter.text(
                at,
                anchor,
                words,
                egui::FontId::proportional(17.0),
                pale(color),
            );
        }
        button.clicked()
    }

    /// A bar that is full at 1. `marked` is a part of it with another background.
    pub fn bar(
        &self,
        ui: &mut egui::Ui,
        size: [f32; 2],
        share: f32,
        fill: Color,
        marked: Option<(f32, f32)>,
    ) {
        let (bar, _) = ui.allocate_exact_size(size.into(), Sense::hover());
        let part = |from: f32, to: f32| {
            let x = |share: f32| egui::lerp(bar.x_range(), share.clamp(0.0, 1.0));
            Rect::from_x_y_ranges(x(from)..=x(to), bar.y_range())
        };
        let corner = (size[1] * 0.4) as u8;
        let painter = ui.painter();
        painter.rect_filled(bar, corner, self.empty);
        let mut inner = part(0.0, share);
        if let Some((from, to)) = marked {
            painter.rect_filled(
                part(from, to),
                0,
                Color32::from(self.good).gamma_multiply(0.5),
            );
            inner = inner.shrink2([0.0, size[1] * 0.25].into());
        }
        painter.rect_filled(inner, corner / 2, fill);
        let border = Stroke::new(self.line * 0.75, self.border);
        painter.rect_stroke(bar, corner, border, StrokeKind::Outside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws a list of one available and one unavailable choice, and clicks on a place.
    fn click(at: [f32; 2]) -> Vec<bool> {
        let context = egui::Context::default();
        let style = PanelStyle::default();
        let press = |pressed| egui::Event::PointerButton {
            pos: at.into(),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let moved = egui::Event::PointerMoved(at.into());
        let mut clicked = vec![false; 2];
        // Areas need a frame to find out how large they are.
        for events in [vec![], vec![moved], vec![press(true)], vec![press(false)]] {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let place = (Align2::LEFT_TOP, [0.0; 2]);
            let mut output = context.run_ui(input, |ui| {
                style.board(ui, "test", place, true, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for (index, enabled) in [(0, true), (1, false)] {
                        let choice = Choice {
                            text: "Something",
                            enabled,
                            ..Default::default()
                        };
                        clicked[index] |= style.choice(ui, &choice, 200.0);
                    }
                });
            });
            output.textures_delta.clear();
        }
        clicked
    }

    #[test]
    fn only_available_choices_can_be_clicked() {
        assert_eq!(click([100.0, 30.0]), [true, false]);
        assert_eq!(click([100.0, 70.0]), [false, false]);
        assert_eq!(click([500.0, 30.0]), [false, false]);
    }
}
