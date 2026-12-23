//! Lists to choose from: seeds, prices, orders, and what the day has brought. They work with the mouse, the
//! number keys, and the arrow keys with Enter. E, Q and Escape close them, apart from the last one.

use engine::egui::Align2;
use engine::prelude::*;

use crate::{
    PlantShop,
    customers::{Customer, Match},
    data::Adds,
    day::Phase,
    pots,
};

/// A list that the player has opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Open {
    Seeds,
    Price,
    Talk,
    /// What the lift can bring.
    Roof,
    Beds,
    /// What grows in one of them.
    Bed(usize),
    /// Seeds and things for the shop, while it is closed.
    Shop,
    /// Whether to close early.
    Sign,
    Sleep,
}

/// What an entry of a list does.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    Seed(String),
    /// A share of the usual price.
    Price(f32),
    Decline,
    /// `Plant::id` of something on the roof.
    Fetch(String),
    /// Keep a plant for the customer.
    Promise,
    Beds,
    Bed(usize),
    /// What a bed should grow.
    Grow(usize, String),
    BuyBed,
    Close,
    BuySeed(String),
    BuyUpgrade(String),
    /// Back from the beds.
    Shop,
    CloseShop,
    /// The day is over, and now the evening is free.
    FreeTime,
    Sleep,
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

/// Such as "40 s" or "3 min".
pub fn time(seconds: f32) -> String {
    match seconds {
        ..100.0 => format!("{:.0} s", (seconds / 5.0).ceil() * 5.0),
        _ => format!("{:.0} min", (seconds / 60.0).ceil()),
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
        match self.books.phase {
            Phase::Summary => return Some(self.summary()),
            Phase::Won => return Some(self.won()),
            Phase::Lost => return Some(self.bankrupt()),
            Phase::Morning | Phase::Open | Phase::Evening => {}
        }
        match self.open? {
            Open::Seeds => Some(self.seed_list(world)),
            Open::Price => self.price_list(world),
            Open::Talk => self.talk(world),
            Open::Roof => Some(self.roof_list()),
            Open::Beds => Some(self.bed_list()),
            Open::Bed(index) => Some(self.bed_plants(index)),
            Open::Shop => Some(self.orders(world)),
            Open::Sign => Some(self.close_early()),
            Open::Sleep => Some(self.bedtime(world)),
        }
    }

    fn won(&self) -> List {
        List {
            title: format!("{} stars!", self.data.rules.goal),
            lines: vec![
                line("Everybody on the station knows your shop.", "", Tone::Good),
                line("Days that it took", self.books.day, Tone::Normal),
            ],
            entries: vec![entry("Keep playing", Pick::KeepPlaying)],
        }
    }

    fn bankrupt(&self) -> List {
        let mut list = self.summary();
        list.title = "Bankrupt".into();
        let missing = line("Missing for the rent", -self.books.money, Tone::Bad);
        list.lines.push(missing);
        list.entries = vec![entry("Start again", Pick::StartAgain)];
        list
    }

    fn close_early(&self) -> List {
        List {
            title: "Close for today?".into(),
            lines: vec![line(
                "Whoever is in the queue still gets their plant.",
                "",
                Tone::Normal,
            )],
            entries: vec![
                entry("Not yet", Pick::Close),
                entry("Close for today", Pick::CloseShop),
            ],
        }
    }

    fn bedtime(&self, world: &World) -> List {
        let mut lines = Vec::new();
        if self.data.rules.mode.night_growth > 0.0 {
            lines.push(match self.thirsty(world) {
                0 => line("Your plants grow while you sleep.", "", Tone::Good),
                1 => line("One plant is too dry to grow tonight.", "", Tone::Bad),
                dry => line(
                    &format!("{dry} plants are too dry to grow tonight."),
                    "",
                    Tone::Bad,
                ),
            });
        }
        List {
            title: "Sleep until the morning?".into(),
            lines,
            entries: vec![
                entry("Good night", Pick::Sleep),
                entry("Not yet", Pick::Close),
            ],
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
            lines: self.liked_line("People like today", &self.books.liked),
            entries,
        }
    }

    fn liked_line(&self, words: &str, liked: &[String]) -> Vec<(String, String, Tone)> {
        match liked {
            [] => Vec::new(),
            liked => vec![line(words, self.names(liked), Tone::Good)],
        }
    }

    fn roof_list(&self) -> List {
        let ready = self.on_roof().into_iter();
        let mut entries: Vec<_> = ready
            .map(|(plant, count)| Entry {
                text: plant.name.clone(),
                note: format!("{count} ready"),
                enabled: true,
                pick: Pick::Fetch(plant.id.clone()),
            })
            .collect();
        entries.push(entry("Look after the beds", Pick::Beds));
        entries.push(entry("Close", Pick::Close));
        let next = self.books.beds.iter().filter_map(|bed| {
            let plant = self.data.plant(&bed.plant)?;
            let left = format!("in {}", time(self.bed_left(bed)?));
            Some(line(&format!("Next {}", plant.name), left, Tone::Normal))
        });
        List {
            title: "Roof farm".into(),
            lines: next.collect(),
            entries,
        }
    }

    fn bed_list(&self) -> List {
        let mut entries = Vec::new();
        for (index, bed) in self.books.beds.iter().enumerate() {
            let name = self.data.plant(&bed.plant).map_or("", |plant| &plant.name);
            entries.push(Entry {
                text: format!("Bed {}: {name}", index + 1),
                note: match (self.bed_left(bed), bed.ready.len()) {
                    (None, ready) => format!("{ready} ready, full"),
                    (Some(left), ready) => format!("{ready} ready, next in {}", time(left)),
                },
                enabled: true,
                pick: Pick::Bed(index),
            });
        }
        if let Some(price) = self.bed_price() {
            entries.push(Entry {
                text: "One more bed".into(),
                note: price.to_string(),
                enabled: price <= self.books.money,
                pick: Pick::BuyBed,
            });
        }
        entries.push(entry("Back", Pick::Shop));
        List {
            title: "Beds on the roof".into(),
            lines: vec![line("They need no seeds and no water.", "", Tone::Good)],
            entries,
        }
    }

    fn bed_plants(&self, index: usize) -> List {
        let now = self.books.beds.get(index).map(|bed| bed.plant.as_str());
        let mut entries: Vec<_> = self
            .data
            .plants_on(self.books.day)
            .map(|plant| Entry {
                text: plant.name.clone(),
                note: match now == Some(plant.id.as_str()) {
                    true => "grows here".into(),
                    false => format!("{} each", time(self.data.bed_seconds(plant))),
                },
                enabled: true,
                pick: Pick::Grow(index, plant.id.clone()),
            })
            .collect();
        entries.push(entry("Back", Pick::Beds));
        List {
            title: format!("What grows in bed {}?", index + 1),
            lines: vec![line(
                "Finished plants stay until you fetch them.",
                "",
                Tone::Good,
            )],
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
                Match::Good if customer.slip.is_some() => {
                    line("You kept your promise. They pay more", "", Tone::Good)
                }
                Match::Good => line("Just what they want", "", Tone::Good),
                _ => line("Not quite what they asked for", "", Tone::Bad),
            }],
            entries,
        })
    }

    fn talk(&self, world: &World) -> Option<List> {
        let customer = world.get::<&Customer>(self.served(world)?).ok()?;
        let mut entries = Vec::new();
        for (suits, plant) in self.on_roof_for(&customer.want) {
            entries.push(Entry {
                text: format!("Fetch a {} from the roof", plant.name),
                note: match suits {
                    Match::Good => "just right".into(),
                    _ => "similar".into(),
                },
                enabled: true,
                pick: Pick::Fetch(plant.id.clone()),
            });
        }
        if customer.slip.is_some() {
            entries.push(entry("It takes a bit longer", Pick::Promise));
        } else if let Some((plant, left)) = self.to_promise(world, &customer.want) {
            let is_free = self.has_free_slip();
            entries.push(Entry {
                text: format!("I'll keep a {} for you", plant.name),
                note: match left {
                    _ if !is_free => "too many promises".into(),
                    Some(..=0.0) => "ready".into(),
                    Some(left) => format!("in {}", time(left)),
                    None => "plant one".into(),
                },
                enabled: is_free,
                pick: Pick::Promise,
            });
        }
        entries.push(entry("I'll bring it", Pick::Close));
        entries.push(entry("Sorry, not today", Pick::Decline));
        let mut lines = Vec::new();
        if let Some((suits, plant)) = self.in_shop_for(world, &customer.want) {
            let words = match suits {
                Match::Good => format!("A {} is ready in the shop", plant.name),
                _ => format!("The {} in the shop would do", plant.name),
            };
            lines.push(line(&words, "", Tone::Good));
        }
        Some(List {
            title: customer.want.text(&self.data),
            lines: std::iter::once(line(
                &customer.kind,
                match self.data.rules.mode.customers_leave {
                    true => format!("waits {:.0} s more", customer.patience),
                    false => "in no hurry".into(),
                },
                Tone::Normal,
            ))
            .chain(lines)
            .collect(),
            entries,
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
        if ledger.broken > 0 {
            lines.push(line("Promises that you broke", ledger.broken, Tone::Bad));
        }
        lines.push(line("Stars", format!("{change:+.1}"), tone(change >= 0.0)));
        List {
            title: format!("Day {} is over", self.books.day),
            lines,
            entries: vec![entry("Enjoy the evening", Pick::FreeTime)],
        }
    }

    /// What can be ordered while the shop is closed. In the evening it is for the next day.
    fn orders(&self, world: &World) -> List {
        let mut entries = Vec::new();
        let is_evening = self.books.phase == Phase::Evening;
        let day = self.books.day + u32::from(is_evening);
        for plant in self.data.plants_on(day) {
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
        entries.push(Entry {
            text: "Beds on the roof".into(),
            note: format!("{} beds", self.books.beds.len()),
            enabled: true,
            pick: Pick::Beds,
        });
        entries.push(entry("That is all", Pick::Close));
        let rent = self.data.rules.rent_on(day);
        let mut lines = vec![line("Your money", self.books.money, Tone::Normal)];
        if rent > 0 {
            let when = if is_evening {
                "Rent tomorrow"
            } else {
                "Rent tonight"
            };
            lines.push(line(when, rent, Tone::Normal));
        }
        lines.extend(match is_evening {
            true => self.liked_line("People will like", &self.books.liked_tomorrow),
            false => self.liked_line("People like today", &self.books.liked),
        });
        if self.books.day == 1 {
            let words = "Seeds are cheaper now than during the day.";
            lines.push(line(words, "", Tone::Good));
        }
        List {
            title: "Order for the shop".into(),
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
        if self.open.is_some()
            && (input.take_press(KeyCode::KeyE) | input.take_press(KeyCode::KeyQ))
        {
            return self.close();
        }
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
            Pick::Fetch(id) => self.fetch(world, ctx, id),
            Pick::Promise => self.promise(world),
            Pick::Beds => self.open(Open::Beds),
            Pick::Bed(index) => self.open(Open::Bed(*index)),
            Pick::Grow(index, plant) => {
                self.choose_for_bed(*index, plant);
                self.open(Open::Beds);
            }
            Pick::BuyBed => {
                self.buy_bed(ctx);
                // It is empty, so what it grows comes next.
                self.open(Open::Bed(self.books.beds.len() - 1));
            }
            Pick::Close => self.close(),
            Pick::BuySeed(id) => self.buy_seed(ctx, id),
            Pick::BuyUpgrade(id) => self.buy_upgrade(world, ctx, id),
            Pick::Shop => self.open(Open::Shop),
            Pick::CloseShop => self.close_shop(ctx),
            Pick::FreeTime => {
                self.enter(Phase::Evening);
                if self.lesson().is_none() {
                    self.say_for(
                        "The evening is yours. The bunk in the corner ends the day.",
                        8.0,
                    );
                }
            }
            Pick::Sleep => self.go_to_sleep(world, ctx),
            Pick::KeepPlaying => self.enter(Phase::Summary),
            Pick::StartAgain => ctx.load_scene(crate::SCENE),
        }
    }

    pub fn draw_list(&mut self, ui: &Ui, world: &World, style: &PanelStyle) {
        let Some(list) = self.list(world) else {
            return;
        };
        // While somebody waits, the counter and the queue stay visible.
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
