//! What is drawn over the shop: money, hints, and bubbles above things.

use engine::egui::{self, Align2, Color32, CornerRadius, Frame, RichText, Stroke};
use engine::prelude::*;

use crate::{
    PlantShop,
    customers::Customer,
    data::Plant,
    hands::{Hands, Usable, What},
    pots::Pot,
};

const PAPER: Color32 = Color32::from_rgb(0xf7, 0xf0, 0xe2);
const INK: Color32 = Color32::from_rgb(0x2a, 0x24, 0x30);
const FAINT: Color32 = Color32::from_rgb(0x7d, 0x74, 0x78);
const GOOD: Color32 = Color32::from_rgb(0x4d, 0x83, 0x3f);
const BAD: Color32 = Color32::from_rgb(0xb8, 0x4a, 0x36);
const WATER: Color32 = Color32::from_rgb(0x4f, 0x86, 0xa3);

fn paper() -> Frame {
    Frame::new()
        .fill(PAPER)
        .stroke(Stroke::new(2.0, INK))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(12, 7))
}

fn text(words: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(words).size(size).color(color)
}

impl PlantShop {
    pub fn draw(&mut self, ui: &Ui, world: &World, ctx: &mut Context) {
        self.money(ui);
        self.hint(ui);
        self.wish(ui, world, ctx);
        self.label(ui, world, ctx);
        if self.choosing {
            self.seeds(ui);
        }
    }

    fn money(&self, ui: &Ui) {
        egui::Area::new(egui::Id::unique("money"))
            .anchor(Align2::LEFT_TOP, (20.0, 20.0))
            .interactable(false)
            .show(ui.ctx(), |ui| {
                paper().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (coin, _) =
                            ui.allocate_exact_size([20.0; 2].into(), egui::Sense::hover());
                        let gold = Color32::from_rgb(0xe6, 0xb5, 0x4a);
                        let rim = Stroke::new(2.0, INK);
                        ui.painter().circle(coin.center(), 9.0, gold, rim);
                        ui.label(text(self.money.to_string(), 24.0, INK).strong());
                    });
                });
            });
    }

    /// What the keeper holds and what the player could do next, or a message for a moment.
    fn hint(&self, ui: &Ui) {
        let name = |id: &str| {
            self.data
                .plant(id)
                .map_or(id, |plant| &plant.name)
                .to_owned()
        };
        let hint = match (&self.notice, &self.hands) {
            (Some((notice, _)), _) => notice.clone(),
            (_, Hands::Empty) => "Click things to use them, or the floor to walk".into(),
            (_, Hands::Can(_)) => "Watering can: water a pot. Q puts it away".into(),
            (_, Hands::Soil(_)) => "Soil: fill an empty pot. Q puts it away".into(),
            (_, Hands::Seed(id, _)) => {
                format!(
                    "{} seed: plant it in a pot with soil. Q gives it back",
                    name(id)
                )
            }
            (_, Hands::Pot(_)) => "Put the pot on a free place, or take it to the counter".into(),
        };
        egui::Area::new(egui::Id::unique("hint"))
            .anchor(Align2::CENTER_BOTTOM, (0.0, -24.0))
            .interactable(false)
            .show(ui.ctx(), |ui| {
                paper().show(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    ui.label(text(hint, 18.0, INK));
                });
            });
    }

    /// The bubble above whoever stands at the counter.
    fn wish(&self, ui: &Ui, world: &World, ctx: &Context) {
        let Some(first) = self.line.first(world) else {
            return;
        };
        let (Ok(customer), Ok(place)) = (
            world.get::<&Customer>(first),
            world.get::<&Transform>(first),
        ) else {
            return;
        };
        let Some(plant) = self.data.plant(&customer.wants) else {
            return;
        };
        ctx.label(ui, first, place.position + Vec3::Y * 1.85, |ui| {
            paper().show(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                ui.vertical_centered(|ui| {
                    ui.label(text(&plant.name, 20.0, INK).strong());
                    ui.label(text(format!("for {}", plant.price), 15.0, FAINT));
                });
            });
        });
    }

    /// What the mouse is on, and what a click would do.
    fn label(&self, ui: &Ui, world: &World, ctx: &Context) {
        let Some(target) = self.hovered else {
            return;
        };
        let (Ok(usable), Ok(place)) = (
            world.get::<&Usable>(target),
            world.get::<&Transform>(target),
        ) else {
            return;
        };
        let (title, height) = match usable.what {
            What::Pot => ("Empty pot", 0.75),
            What::Spot => ("", 0.3),
            What::Soil => ("Soil", 0.95),
            What::Seeds => ("Seeds", 1.6),
            What::Can => ("Watering can", 0.4),
            What::Compost => ("Compost", 0.8),
            What::Counter => ("Counter", 1.4),
            // The bubble is there already.
            What::Customer => return,
        };
        let pot = world.get::<&Pot>(target).ok();
        let (verb, color) = match self.action(world, target) {
            Ok(action) => (action.text().to_owned(), GOOD),
            Err(reason) => (reason, BAD),
        };
        ctx.label(ui, "hovered", place.position + Vec3::Y * height, |ui| {
            paper().show(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                ui.vertical_centered(|ui| {
                    match &pot {
                        Some(pot) if pot.soil => self.about(ui, pot),
                        _ if title.is_empty() => {}
                        _ => _ = ui.label(text(title, 18.0, INK).strong()),
                    }
                    if !verb.is_empty() {
                        ui.label(text(verb, 15.0, color));
                    }
                });
            });
        });
    }

    fn about(&self, ui: &mut Ui, pot: &Pot) {
        let plant = pot.plant.as_deref().and_then(|id| self.data.plant(id));
        let Some(plant) = plant else {
            ui.label(text("Pot with soil", 18.0, INK).strong());
            return;
        };
        ui.label(text(&plant.name, 18.0, INK).strong());
        let (state, color) = match pot {
            _ if pot.is_dead() => ("Dead. The compost takes it".into(), BAD),
            _ if pot.water < plant.comfort.0 => ("Too dry".into(), BAD),
            _ if pot.water > plant.comfort.1 => ("Too wet".into(), BAD),
            _ if pot.is_ready() => ("Ready to sell".into(), GOOD),
            _ => (format!("Grown {:.0} %", pot.growth * 100.0), FAINT),
        };
        ui.label(text(state, 15.0, color));
        water_bar(ui, pot.water, plant);
    }

    /// The cabinet's drawers. The number keys work too.
    fn seeds(&mut self, ui: &Ui) {
        let mut open = true;
        egui::Area::new(egui::Id::unique("seeds"))
            .anchor(Align2::CENTER_CENTER, (0.0, 0.0))
            .show(ui.ctx(), |ui| {
                paper().inner_margin(20).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.label(text("Which seed?", 24.0, INK).strong());
                    for (number, plant) in (1..).zip(&self.data.plants) {
                        let words = format!(
                            "{number}   {}   costs {}, sells for {}",
                            plant.name, plant.seed_price, plant.price
                        );
                        let enabled = plant.seed_price <= self.money;
                        let button = egui::Button::new(text(words, 18.0, INK))
                            .fill(Color32::from_rgb(0xea, 0xdc, 0xbf))
                            .min_size([360.0, 36.0].into());
                        if ui.add_enabled(enabled, button).clicked() {
                            self.chosen = Some(plant.id.clone());
                        }
                    }
                    let close = egui::Button::new(text("Close", 16.0, FAINT)).frame(false);
                    open = !ui.add(close).clicked();
                });
            });
        self.choosing &= open;
    }
}

/// The water in a pot. The part that the plant likes is marked.
fn water_bar(ui: &mut Ui, water: f32, plant: &Plant) {
    let (bar, _) = ui.allocate_exact_size([120.0, 10.0].into(), egui::Sense::hover());
    let part = |from: f32, to: f32| {
        let x = |share: f32| egui::lerp(bar.x_range(), share);
        egui::Rect::from_x_y_ranges(x(from)..=x(to), bar.y_range())
    };
    let painter = ui.painter();
    painter.rect_filled(bar, 4, Color32::from_rgb(0xd8, 0xcc, 0xb8));
    let (least, most) = plant.comfort;
    painter.rect_filled(part(least, most), 0, Color32::from_rgb(0xb5, 0xd3, 0x9c));
    painter.rect_filled(part(0.0, water).shrink2([0.0, 2.5].into()), 2, WATER);
    painter.rect_stroke(bar, 4, Stroke::new(1.5, INK), egui::StrokeKind::Outside);
}
