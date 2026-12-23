//! What is drawn over the shop: money, stars, the clock, hints, and bubbles above things.

use std::f32::consts::{PI, TAU};

use engine::egui::{self, Align2, Color32, Mesh, Shape, Stroke, pos2, vec2};
use engine::prelude::*;

use crate::{
    PlantShop,
    clock::time_of_day,
    customers::{Customer, Doing, Match},
    day::Phase,
    hands::{Hands, Usable, What},
    panels::time,
    people::Person,
    pots::{Pot, Spot},
};

const GOLD: u32 = 0xe6b54a;
const WATER: u32 = 0x4f86a3;
/// Above the head of a customer as tall as the model.
const OVERHEAD: f32 = 1.85;

impl PlantShop {
    pub fn draw(&mut self, ui: &Ui, world: &World, ctx: &mut Context) {
        let style = ctx.style.get::<PanelStyle>().clone();
        self.status(ui, &style);
        self.slips(ui, world, &style);
        self.waiting(ui, world, &style);
        if ctx.is_menu_open() {
            return;
        }
        if !self.books.phase.is_page() && self.asleep.is_none() {
            self.hint(ui, world, &style);
            // From the roof they would only be words on the floor.
            if self.is_downstairs(world) {
                self.bubbles(ui, world, ctx, &style);
            }
            if self.open.is_none() {
                self.arrow(ui, world, ctx, &style);
                self.dot(ui, world, &style);
                self.label(ui, world, &style);
            }
        }
        self.draw_list(ui, world, &style);
        self.night(ui, &style);
    }

    /// Eyes that are closed, and what day it is when they open.
    fn night(&self, ui: &Ui, style: &PanelStyle) {
        let darkness = self.darkness();
        if darkness == 0.0 {
            return;
        }
        let screen = ui.ctx().content_rect();
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("night"));
        let painter = ui.ctx().layer_painter(layer);
        let smooth = darkness * darkness * (3.0 - 2.0 * darkness);
        let color = Color32::from_black_alpha((smooth * 255.0) as u8);
        painter.rect_filled(screen, 0.0, color);
        if self.books.phase == Phase::Morning {
            let words = style.title(format!("Day {}", self.books.day), 44.0);
            let color = Color32::from(style.board).gamma_multiply(smooth);
            egui::Area::new(egui::Id::unique("new day"))
                .order(egui::Order::Tooltip)
                .anchor(Align2::CENTER_CENTER, [0.0; 2])
                .interactable(false)
                .fade_in(false)
                .show(ui.ctx(), |ui| ui.label(words.color(color)));
        }
    }

    /// Money, the clock and the stars, along the upper edge.
    fn status(&self, ui: &Ui, style: &PanelStyle) {
        let rent = self.data.rules.rent_on(self.books.day);
        style.board(ui, "money", (Align2::LEFT_TOP, [20.0; 2]), false, |ui| {
            ui.horizontal(|ui| {
                let (coin, _) = ui.allocate_exact_size([20.0; 2].into(), egui::Sense::hover());
                let gold = Color::hex(GOLD);
                ui.painter()
                    .circle(coin.center(), 9.0, gold, style.stroke());
                ui.label(style.title(self.books.money.to_string(), 24.0));
                if !self.books.phase.is_page() && self.books.phase != Phase::Evening && rent > 0 {
                    ui.label(
                        style
                            .text(format!("rent tonight {rent}"), 15.0)
                            .color(style.faint),
                    );
                }
            });
        });
        let place = (Align2::CENTER_TOP, [0.0, 20.0]);
        style.board(ui, "clock", place, false, |ui| {
            ui.horizontal(|ui| {
                ui.label(style.title(format!("Day {}", self.books.day), 20.0));
                ui.label(style.title(time_of_day(self.books.hour), 20.0));
                let (words, color) = match self.books.phase {
                    Phase::Open if !self.is_open() => ("closing", style.bad),
                    // The last two hours.
                    Phase::Open if self.left() < 2.0 => ("open", style.bad),
                    Phase::Open => ("open", style.good),
                    _ => ("closed", style.faint),
                };
                ui.label(style.text(words, 17.0).color(color));
            });
        });
        let place = (Align2::RIGHT_TOP, [-20.0, 20.0]);
        style.board(ui, "stars", place, false, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for n in 0..self.data.rules.goal as u32 {
                    star(ui, style, self.books.stars - n as f32);
                }
            });
        });
    }

    /// Tells whoever is on the roof that somebody is in the shop.
    fn waiting(&self, ui: &Ui, world: &World, style: &PanelStyle) {
        let words = match self.waiting_below(world) {
            0 => return,
            1 => "Somebody waits in the shop".to_owned(),
            waiting => format!("{waiting} people wait in the shop"),
        };
        let place = (Align2::CENTER_TOP, [0.0, 78.0]);
        style.board(ui, "waiting", place, false, |ui| {
            ui.label(style.text(words, 16.0));
        });
    }

    /// The open promises, below the money.
    fn slips(&self, ui: &Ui, world: &World, style: &PanelStyle) {
        if self.books.slips.is_empty() {
            return;
        }
        let place = (Align2::LEFT_TOP, [20.0, 84.0]);
        style.board(ui, "slips", place, false, |ui| {
            ui.set_width(196.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(style.text("Promised", 15.0).color(style.faint));
            for (slip, left) in self.books.slips.iter().zip(self.slip_times(world)) {
                let name = self.data.plant(&slip.plant).map_or("", |plant| &plant.name);
                ui.add_space(4.0);
                ui.label(style.title(name, 18.0));
                let (state, color) = match left {
                    _ if slip.is_here => ("is here for it".into(), style.good),
                    Some(..=0.0) => ("ready".into(), style.good),
                    Some(left) => (format!("ready in {}", time(left)), style.text),
                    None => ("nothing grows for it".into(), style.bad),
                };
                ui.label(
                    style
                        .text(format!("{}: {state}", slip.kind), 15.0)
                        .color(color),
                );
                if let Some(last) = slip.until {
                    let day = match last.saturating_sub(self.books.day) {
                        0 => "until this evening",
                        _ => "until tomorrow evening",
                    };
                    ui.label(style.text(day, 14.0).color(style.faint));
                }
            }
        });
    }

    /// What helps somebody the quickest, in a few words.
    fn help(&self, world: &World, customer: &Customer) -> String {
        let shop = self.in_shop_for(world, &customer.want);
        let roof = self.on_roof_for(world, &customer.want).into_iter().next();
        match (shop, roof) {
            (Some((Match::Good, _)), _) => "ready in the shop".into(),
            (_, Some((Match::Good, _))) => "ready on the roof".into(),
            (Some((_, plant)), _) => format!("or a {}, in the shop", plant.name),
            (_, Some((_, plant))) => format!("or a {}, on the roof", plant.name),
            _ if self.has_free_slip() || customer.slip.is_some() => "promise to keep one".into(),
            _ => String::new(),
        }
    }

    /// What the player could do with what they hold, or a message for a moment.
    fn hint(&self, ui: &Ui, world: &World, style: &PanelStyle) {
        let place = (Align2::CENTER_BOTTOM, [0.0, -24.0]);
        let advice = self.advice(world).filter(|_| self.notice.is_none());
        if let Some(advice) = advice {
            // In the corner, because the hands are in the middle and on the right.
            let corner = (Align2::LEFT_BOTTOM, [20.0, -20.0]);
            style.board(ui, "advice", corner, false, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(330.0);
                    ui.label(style.title(advice.title, 21.0));
                    ui.add(egui::Label::new(style.text(advice.text, 18.0)).wrap());
                    let skip = style.text("T skips the tutorial", 14.0);
                    ui.label(skip.color(style.faint));
                });
            });
            return;
        }
        // The lists in the evening are in the middle, and they are long.
        if self.open.is_some() && self.books.phase != Phase::Open {
            return;
        }
        let hint = match (&self.notice, &self.hands) {
            (Some((notice, _)), _) => notice.clone(),
            (_, Hands::Empty) => return,
            (_, Hands::Can(_)) => "Watering can: water a pot or a bed. Q puts it away".into(),
            (_, Hands::Soil(_)) => "Soil: fill an empty pot. Q puts it away".into(),
            (_, Hands::Seed(id, _)) => {
                let name = self.data.plant(id).map_or(id, |plant| &plant.name);
                format!("{name} seed: plant it in a pot or a bed with soil. Q puts it away")
            }
            (_, Hands::Pot(_)) => "Put the pot on a free place, or take it to the counter".into(),
        };
        style.board(ui, "hint", place, false, |ui| {
            ui.label(style.text(hint, 18.0));
        });
    }

    /// The middle of the picture, which is where the player points. It is larger on something useful, and
    /// a ring around it fills up while the keeper is doing something.
    fn dot(&self, ui: &Ui, world: &World, style: &PanelStyle) {
        let middle = ui.ctx().content_rect().center();
        let painter = ui.ctx().layer_painter(egui::LayerId::background());
        let is_useful = self
            .hovered
            .is_some_and(|target| self.action(world, target).is_ok());
        let (size, color) = match is_useful {
            true => (5.0, Color::hex(GOLD).into()),
            false => (3.0, Color32::from_white_alpha(220)),
        };
        painter.circle(middle, size, color, Stroke::new(1.5, style.border));
        if let Some(plan) = &self.plan {
            let ring = |share: f32| {
                let points = (0..=32).map(|n| {
                    let angle = TAU * share * n as f32 / 32.0 - PI / 2.0;
                    middle + 17.0 * vec2(angle.cos(), angle.sin())
                });
                points.collect::<Vec<_>>()
            };
            painter.add(Shape::line(ring(1.0), Stroke::new(6.0, style.border)));
            let gold = Stroke::new(3.0, Color::hex(GOLD));
            painter.add(Shape::line(ring(plan.progress()), gold));
        }
    }

    /// Bounces above what the tutorial talks about. If that is somewhere else, the arrow is at the edge of
    /// the picture and points to where the player has to turn.
    fn arrow(&self, ui: &Ui, world: &World, ctx: &Context, style: &PanelStyle) {
        let target = self.advice(world).and_then(|advice| advice.target);
        // They have found it, or it is on another floor.
        let target =
            target.filter(|target| self.hovered != Some(*target) && self.is_downstairs(world));
        let Some(target) = target else {
            return;
        };
        let (Ok(usable), Ok(place)) = (
            world.get::<&Usable>(target),
            world.get::<&Transform>(target),
        ) else {
            return;
        };
        let height = match usable.what {
            What::Pot => 0.5,
            What::Customer => 2.25,
            What::Seeds => 1.6,
            What::Sign | What::Register => 0.4,
            What::Bunk => 0.9,
            What::Can => 0.35,
            _ => 0.95,
        };
        let place = place.position + Vec3::Y * height;
        let bounce = 6.0 * (self.age * 5.0).sin();
        let screen = ui.ctx().content_rect();
        // Leaves room for the boards along the edges.
        let room = screen.shrink2(vec2(60.0, 110.0));
        let seen = ctx
            .on_screen(place)
            .map(|at| screen.center() + vec2(at.x, -at.y) * screen.size() / 2.0)
            .filter(|at| room.contains(*at));
        let (tip, down) = match seen {
            Some(at) => (at + vec2(0.0, bounce), vec2(0.0, 1.0)),
            None => {
                // Seen from the camera: right and up. Something behind is always to the left or right.
                let there = ctx.camera.matrix().inverse().transform_point3(place);
                let way = match there.z < 0.0 {
                    true => vec2(there.x, -there.y),
                    false => vec2(there.x.signum(), 0.0),
                };
                let way = way.normalized();
                // As far as the edges allow.
                let half = room.size() / 2.0;
                let far = (half.x / way.x.abs().max(1e-3)).min(half.y / way.y.abs().max(1e-3));
                (room.center() + way * (far + bounce), way)
            }
        };
        let across = vec2(-down.y, down.x) * 17.0;
        let back = tip - down * 28.0;
        let corners = vec![back + across, back - across, tip];
        let ink = Stroke::new(2.5, style.border);
        let arrow = Shape::convex_polygon(corners, Color::hex(GOLD), ink);
        let layer = egui::LayerId::background();
        ui.ctx().layer_painter(layer).add(arrow);
    }

    /// What customers want, what they say, and how long they will still wait.
    fn bubbles(&self, ui: &Ui, world: &World, ctx: &Context, style: &PanelStyle) {
        let mode = &self.data.rules.mode;
        let first = self.line.first(world);
        let mut all = world.query::<(Entity, &Customer, &Transform, &Person)>();
        let mut all: Vec<_> = all.iter().collect();
        // The smaller the window, the larger the words are next to the people.
        let small = (1080.0 / ui.ctx().content_rect().height() - 1.0).clamp(0.0, 2.0);
        // Large bubbles go on top of the small ones.
        all.sort_by_key(|(entity, ..)| first == Some(*entity) || self.hovered == Some(*entity));
        for (entity, customer, place, _) in all {
            let asks = customer.place().is_some()
                && (first == Some(entity) || self.hovered == Some(entity));
            let is_queuing = matches!(customer.doing, Doing::Queuing(_));
            let waits = is_queuing && mode.customers_leave;
            if !is_queuing && customer.says.is_none() {
                continue;
            }
            let mut over = place.position + Vec3::Y * OVERHEAD * place.scale.y;
            if let (Doing::Queuing(place @ 1..), false, false) = (&customer.doing, asks, waits) {
                // Everybody's wish is above the one of the person in front of them.
                over.y += 0.25 + 0.5 * small + 0.18 * *place as f32;
            }
            ctx.label(ui, entity, over, |ui| {
                style.frame().show(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    ui.vertical_centered(|ui| {
                        if let Some((words, _)) = &customer.says {
                            ui.label(style.text(words, 18.0));
                        } else if asks {
                            ui.label(style.title(customer.want.text(&self.data), 19.0));
                            let help = self.help(world, customer);
                            if !help.is_empty() {
                                ui.label(style.text(help, 15.0).color(style.good));
                            }
                        } else if !waits {
                            // They stand close together, so the words are small and in several rows.
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                            ui.set_max_width(104.0);
                            ui.label(style.text(customer.want.text(&self.data), 14.0));
                        }
                        if waits {
                            let share = customer.patience / customer.longest;
                            let color = match share {
                                0.5.. => style.good,
                                0.25.. => Color::hex(GOLD),
                                _ => style.bad,
                            };
                            let width = if asks { 110.0 } else { 40.0 };
                            style.bar(ui, [width, 7.0], share, color, None);
                        }
                    });
                });
            });
        }
    }

    /// What the dot is on, and what using it would do. Always right below the dot, where the eyes are.
    fn label(&self, ui: &Ui, world: &World, style: &PanelStyle) {
        // While the hands are at work, there is something better to look at.
        let Some(target) = self.hovered.filter(|_| self.plan.is_none()) else {
            return;
        };
        let Ok(usable) = world.get::<&Usable>(target) else {
            return;
        };
        let light = world.get::<&Spot>(target).ok().map(|spot| spot.light);
        let title = match usable.what {
            What::Pot => "Empty pot",
            What::Spot => "",
            What::Soil => "Soil",
            What::Seeds => "Seeds",
            What::Can => "Watering can",
            What::Compost => "Compost",
            What::Counter => "Counter",
            What::Button => "Lift",
            What::Plot => "Bare soil",
            What::Boards => "Room for a bed",
            What::Rooted => "It belongs to the ship",
            What::Sign => match self.is_open() {
                true => "The shop is open",
                false => "The shop is closed",
            },
            What::Register => "Register",
            What::Bunk => "Bunk",
            What::Customer => "Customer",
        };
        let pot = world.get::<&Pot>(target).ok();
        let (verb, color) = match self.action(world, target) {
            Ok(action) => {
                let price = self
                    .bed_price(world)
                    .filter(|_| usable.what == What::Boards);
                let price = price.map_or(String::new(), |price| format!(" for {price}"));
                (format!("E   {}{price}", action.text()), style.good)
            }
            Err(reason) => (reason, style.bad),
        };
        let below = ui.ctx().content_rect().center() + vec2(0.0, 30.0);
        egui::Area::new(egui::Id::unique("hovered"))
            .order(egui::Order::Background)
            .fixed_pos(below)
            .pivot(Align2::CENTER_TOP)
            .interactable(false)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                style.frame().show(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    ui.vertical_centered(|ui| {
                        match (&pot, light) {
                            (Some(pot), _)
                                if pot.plant.is_some() || usable.what == What::Pot && pot.soil =>
                            {
                                self.about(ui, pot, usable.what == What::Plot, style);
                            }
                            (_, Some(light)) => {
                                ui.label(style.text(light.name(), 16.0).color(style.faint));
                            }
                            _ => _ = ui.label(style.title(title, 18.0)),
                        }
                        if !verb.is_empty() {
                            ui.label(style.text(verb, 16.0).color(color));
                        }
                    });
                });
            });
    }

    /// Name, price and state of a plant.
    fn about(&self, ui: &mut Ui, pot: &Pot, is_in_bed: bool, style: &PanelStyle) {
        let plant = pot.plant.as_deref().and_then(|id| self.data.plant(id));
        let Some(plant) = plant else {
            ui.label(style.title("Pot with soil", 18.0));
            return;
        };
        ui.label(style.title(&plant.name, 18.0));
        let (usual, farmed) = (plant.price, self.data.farm_price(plant).round());
        if pot.is_farmed || is_in_bed {
            let words = format!("Price {farmed}. Raised in your own pot: {usual}");
            ui.label(style.text(words, 15.0));
        } else if !pot.is_dead() {
            ui.label(style.text(format!("Price {usual}"), 15.0));
        }
        let grown = pot.growth * 100.0;
        let (state, color) = match pot {
            _ if pot.is_dead() => ("Dead. The compost takes it".into(), style.bad),
            _ if pot.rests => ("Ready to sell".into(), style.good),
            _ if is_in_bed && pot.is_ready() => ("Ready".into(), style.good),
            _ if is_in_bed && pot.water == 0.0 => {
                (format!("Grown {grown:.0} %. It waits for water"), style.bad)
            }
            _ if is_in_bed => (format!("Grown {grown:.0} %"), style.faint),
            _ if pot.water < plant.comfort.0 && self.data.rules.mode.most_wilt < 1.0 => {
                ("Sleepy. Some water wakes it up".into(), style.bad)
            }
            _ if pot.water < plant.comfort.0 => ("Too dry".into(), style.bad),
            _ if pot.water > plant.comfort.1 => ("Too wet".into(), style.bad),
            _ if pot.is_ready() => ("Ready to sell".into(), style.good),
            _ if !plant.likes(pot.light) => {
                let wish = plant.light_words();
                (
                    format!("Grown {grown:.0} %, slowly: it likes {wish}"),
                    style.bad,
                )
            }
            _ => (format!("Grown {grown:.0} %"), style.faint),
        };
        ui.label(style.text(state, 15.0).color(color));
        if pot.rests || is_in_bed && pot.is_ready() {
            // It needs nothing any more.
            return;
        }
        // The part that the plant likes is marked.
        style.bar(
            ui,
            [120.0, 11.0],
            pot.water,
            Color::hex(WATER),
            (!is_in_bed).then_some(plant.comfort),
        );
    }
}

/// A star that is full at 1.
fn star(ui: &mut Ui, style: &PanelStyle, share: f32) {
    let (place, _) = ui.allocate_exact_size([26.0; 2].into(), egui::Sense::hover());
    let middle = place.center();
    let rim: Vec<_> = (0..10)
        .map(|n| {
            let angle = TAU * n as f32 / 10.0 - PI / 2.0;
            let radius = if n % 2 == 0 { 12.0 } else { 5.5 };
            middle + radius * vec2(angle.cos(), angle.sin())
        })
        .collect();
    let fan = |color: Color32| {
        let mut mesh = Mesh::default();
        mesh.colored_vertex(middle, color);
        for n in 0..10 {
            mesh.colored_vertex(rim[n as usize], color);
            mesh.add_triangle(0, 1 + n, 1 + (n + 1) % 10);
        }
        Shape::mesh(mesh)
    };
    let painter = ui.painter();
    painter.add(fan(style.empty.into()));
    let edge = egui::lerp(place.x_range(), share.clamp(0.0, 1.0));
    let filled = egui::Rect::from_min_max(place.min, pos2(edge, place.max.y));
    painter
        .with_clip_rect(filled)
        .add(fan(Color::hex(GOLD).into()));
    let ink = Stroke::new(1.5, style.border);
    painter.add(Shape::closed_line(rim, ink));
}
