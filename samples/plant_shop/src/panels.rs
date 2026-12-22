//! Lists to choose from: seeds, prices, and everything in the evening. They work with the mouse, the
//! number keys, and the arrow keys with Enter.

use engine::egui::Align2;
use engine::prelude::*;

use crate::{
    PlantShop,
    customers::{Customer, Match},
    data::Adds,
    day::Phase,
    pots,
};

/// A list that is open during the day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Open {
    Seeds,
    Price,
    Talk,
}

/// What an entry of a list does.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    Seed(String),
    /// A share of the usual price.
    Price(f32),
    Decline,
    Close,
    BuySeed(String),
    BuyUpgrade(String),
    GoShopping,
    NextDay,
    KeepPlaying,
    StartAgain,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tone {
    Normal,
    Good,
    Bad,
}

pub struct Entry {
    text: String,
    note: String,
    enabled: bool,
    pub pick: Pick,
}

pub struct List {
    title: String,
    /// Words on the left, a number on the right.
    lines: Vec<(String, String, Tone)>,
    pub entries: Vec<Entry>,
}

const NUMBERS: [KeyCode; 9] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

fn entry(text: impl Into<String>, pick: Pick) -> Entry {
    Entry {
        text: text.into(),
        note: String::new(),
        enabled: true,
        pick,
    }
}

fn line(words: &str, value: impl ToString, tone: Tone) -> (String, String, Tone) {
    (words.to_owned(), value.to_string(), tone)
}

impl PlantShop {
    pub fn open(&mut self, list: Open) {
        self.open = Some(list);
        // The usual price is the second one.
        self.selected = usize::from(list == Open::Price);
    }

    pub fn close(&mut self) {
        self.open = None;
    }

    /// The list that is open now.
    pub fn list(&self, world: &World) -> Option<List> {
        match (self.books.phase, self.open) {
            (Phase::Open, None) => None,
            (Phase::Open, Some(Open::Seeds)) => Some(self.seed_list(world)),
            (Phase::Open, Some(Open::Price)) => self.price_list(world),
            (Phase::Open, Some(Open::Talk)) => self.talk(world),
            (Phase::Summary, _) => Some(self.summary()),
            (Phase::Shopping, _) => Some(self.evening_shop(world)),
            (Phase::Won, _) => Some(List {
                title: format!("{} stars!", self.data.rules.goal),
                lines: vec![
                    line("Everybody on the station knows your shop.", "", Tone::Good),
                    line("Days that it took", self.books.day, Tone::Normal),
                ],
                entries: vec![entry("Keep playing", Pick::KeepPlaying)],
            }),
            (Phase::Lost, _) => {
                let mut list = self.summary();
                list.title = "Bankrupt".into();
                let missing = line("Missing for the rent", -self.books.money, Tone::Bad);
                list.lines.push(missing);
                list.entries = vec![entry("Start again", Pick::StartAgain)];
                Some(list)
            }
        }
    }

    fn seed_list(&self, world: &World) -> List {
        let gift = self.gift(world);
        let mut entries: Vec<_> = self
            .data
            .plants_on(self.books.day)
            .map(|plant| {
                let left = self.books.seeds.get(&plant.id).copied().unwrap_or(0);
                let price = self.data.express_price(plant);
                let is_gift = gift == Some(plant.id.as_str());
                Entry {
                    text: format!("{}, for {}", plant.name, plant.light_words()),
                    note: match left {
                        0 if is_gift => "a gift for you".into(),
                        0 => format!("buy for {price}"),
                        _ => format!("{left} left"),
                    },
                    enabled: left > 0 || is_gift || price <= self.books.money,
                    pick: Pick::Seed(plant.id.clone()),
                }
            })
            .collect();
        entries.push(entry("Close", Pick::Close));
        List {
            title: "Which seed?".into(),
            lines: Vec::new(),
            entries,
        }
    }

    fn price_list(&self, world: &World) -> Option<List> {
        let (customer, fits, usual) = self.deal(world)?;
        let customer = world.get::<&Customer>(customer).ok()?;
        let mut entries: Vec<_> = self
            .data
            .rules
            .prices
            .iter()
            .map(|(name, share)| {
                let refused = customer.refused.is_some_and(|refused| *share >= refused);
                let price = (usual as f32 * share).round();
                Entry {
                    text: name.clone(),
                    note: match refused {
                        true => format!("{price}, too much"),
                        false => price.to_string(),
                    },
                    enabled: !refused,
                    pick: Pick::Price(*share),
                }
            })
            .collect();
        entries.push(entry("Not yet", Pick::Close));
        Some(List {
            title: "What does it cost?".into(),
            lines: vec![match fits {
                Match::Good => line("Just what they want", "", Tone::Good),
                _ => line("Not quite what they asked for", "", Tone::Bad),
            }],
            entries,
        })
    }

    fn talk(&self, world: &World) -> Option<List> {
        let customer = world.get::<&Customer>(self.served(world)?).ok()?;
        Some(List {
            title: customer.want.text(&self.data),
            lines: vec![line(
                &customer.kind,
                match self.data.rules.mode.customers_leave {
                    true => format!("waits {:.0} s more", customer.patience),
                    false => "in no hurry".into(),
                },
                Tone::Normal,
            )],
            entries: vec![
                entry("I'll bring it", Pick::Close),
                entry("Sorry, not today", Pick::Decline),
            ],
        })
    }

    fn summary(&self) -> List {
        let ledger = &self.books.ledger;
        let change = self.books.stars - ledger.stars_before;
        let tone = |good: bool| if good { Tone::Good } else { Tone::Bad };
        let mut lines = vec![
            line("Plants sold", ledger.sold, Tone::Normal),
            line("Income", format!("+{}", ledger.income), Tone::Good),
            line("Tips", format!("+{}", ledger.tips), Tone::Good),
        ];
        if ledger.express > 0 {
            let seeds = format!("-{}", ledger.express);
            lines.push(line("Seeds bought in a hurry", seeds, Tone::Bad));
        }
        if ledger.rent > 0 {
            lines.push(line("Rent", format!("-{}", ledger.rent), Tone::Bad));
        }
        if ledger.lost > 0 {
            lines.push(line("Customers who gave up", ledger.lost, Tone::Bad));
        }
        lines.push(line("Stars", format!("{change:+.1}"), tone(change >= 0.0)));
        List {
            title: format!("Day {} is over", self.books.day),
            lines,
            entries: vec![entry("Go shopping", Pick::GoShopping)],
        }
    }

    fn evening_shop(&self, world: &World) -> List {
        let mut entries = Vec::new();
        for plant in self.data.plants_on(self.books.day + 1) {
            let left = self.books.seeds.get(&plant.id).copied().unwrap_or(0);
            let have = match left {
                0 => String::new(),
                _ => format!(" ({left} left)"),
            };
            entries.push(Entry {
                text: format!("{} seed{have}, for {}", plant.name, plant.light_words()),
                note: plant.seed_price.to_string(),
                enabled: plant.seed_price <= self.books.money,
                pick: Pick::BuySeed(plant.id.clone()),
            });
        }
        for upgrade in &self.data.upgrades {
            let is_there = self.is_for_sale(world, upgrade);
            if !is_there && upgrade.adds == Adds::Things {
                continue;
            }
            let (used, room) = pots::room(world);
            let text = match upgrade.adds {
                Adds::Pot => format!("{} ({used} of {room} places used)", upgrade.name),
                Adds::Things => format!("{}: {}", upgrade.name, upgrade.text),
            };
            entries.push(Entry {
                text,
                note: match is_there {
                    true => upgrade.price.to_string(),
                    false => "no room".into(),
                },
                enabled: is_there && upgrade.price <= self.books.money,
                pick: Pick::BuyUpgrade(upgrade.id.clone()),
            });
        }
        entries.push(entry(
            format!("Open the shop for day {}", self.books.day + 1),
            Pick::NextDay,
        ));
        let rent = self.data.rules.rent_on(self.books.day + 1);
        let mut lines = vec![line("Your money", self.books.money, Tone::Normal)];
        if rent > 0 {
            lines.push(line("Rent tomorrow", rent, Tone::Normal));
        }
        if self.books.day == 1 {
            let words = "Seeds are cheaper now than during the day.";
            lines.push(line(words, "", Tone::Good));
        }
        List {
            title: "Evening shop".into(),
            lines,
            entries,
        }
    }

    /// Reacts to the keys and to what was clicked in the last picture.
    pub fn choose(&mut self, world: &mut World, ctx: &mut Context) {
        let input = &mut ctx.input;
        let number = NUMBERS.into_iter().position(|key| input.take_press(key));
        let down = input.take_press(KeyCode::ArrowDown);
        let up = input.take_press(KeyCode::ArrowUp);
        let enter = input.take_press(KeyCode::Enter);
        let clicked = self.clicked.take();
        let Some(list) = self.list(world) else {
            // The customer has left, for example.
            return self.close();
        };
        let entries = &list.entries;
        let count = entries.len();
        self.selected = self.selected.min(count - 1);
        for _ in 0..count {
            let step = match (down, up) {
                (true, _) => 1,
                (_, true) => count - 1,
                // Something that has run out can't stay selected.
                _ if !entries[self.selected].enabled => 1,
                _ => break,
            };
            self.selected = (self.selected + step) % count;
            if entries[self.selected].enabled {
                break;
            }
        }
        let chosen = number.or(clicked).or(enter.then_some(self.selected));
        let chosen = chosen.and_then(|index| entries.get(index));
        if let Some(entry) = chosen.filter(|entry| entry.enabled) {
            self.carry_out(world, ctx, &entry.pick);
        }
    }

    fn carry_out(&mut self, world: &mut World, ctx: &mut Context, pick: &Pick) {
        match pick {
            Pick::Seed(id) => {
                self.close();
                self.choose_seed(world, ctx, id);
            }
            Pick::Price(share) => self.sell(world, ctx, *share),
            Pick::Decline => self.decline(world),
            Pick::Close => self.close(),
            Pick::BuySeed(id) => self.buy_seed(ctx, id),
            Pick::BuyUpgrade(id) => self.buy_upgrade(world, ctx, id),
            Pick::GoShopping => self.enter(Phase::Shopping),
            Pick::NextDay => self.next_day(world),
            Pick::KeepPlaying => self.enter(Phase::Summary),
            Pick::StartAgain => ctx.load_scene(crate::SCENE),
        }
    }

    pub fn draw_list(&mut self, ui: &Ui, world: &World, style: &PanelStyle) {
        let Some(list) = self.list(world) else {
            return;
        };
        // During the day the counter and the queue stay visible.
        let place = match self.books.phase {
            Phase::Open => (Align2::RIGHT_CENTER, [-30.0, 40.0]),
            _ => (Align2::CENTER_CENTER, [0.0, 0.0]),
        };
        let width = 420.0;
        style.board(ui, "list", place, true, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(style.title(&list.title, 26.0));
            for (words, value, tone) in &list.lines {
                let color = match tone {
                    Tone::Normal => style.text,
                    Tone::Good => style.good,
                    Tone::Bad => style.bad,
                };
                ui.horizontal(|ui| {
                    ui.set_width(width);
                    let has_value = !value.is_empty();
                    let words = style.text(words, 17.0);
                    ui.label(if has_value { words } else { words.color(color) });
                    let right = engine::egui::Layout::right_to_left(engine::egui::Align::Center);
                    ui.with_layout(right, |ui| {
                        ui.label(style.title(value, 17.0).color(color));
                    });
                });
            }
            ui.add_space(4.0);
            for (index, entry) in list.entries.iter().enumerate() {
                let choice = Choice {
                    text: &entry.text,
                    note: &entry.note,
                    selected: index == self.selected,
                    enabled: entry.enabled,
                };
                if style.choice(ui, &choice, width) {
                    self.clicked = Some(index);
                }
            }
        });
    }
}
