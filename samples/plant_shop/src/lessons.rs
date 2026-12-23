//! The tutorial of the first day. It looks at what the player has in their hands and says what comes next,
//! so nobody can get lost by doing things in another order.

use engine::prelude::*;

use crate::{
    PlantShop,
    cabin::is_up,
    customers::{Customer, Match},
    day::Phase,
    farm::Plot,
    find,
    hands::{Hands, What},
    panels::Open,
    pots::Pot,
};

/// How long the last words stay, in seconds.
const GOODBYE: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Lesson {
    Fill,
    Sow,
    Water,
    Sell,
    Goodbye,
    Open,
    Sleep,
}

pub const LESSONS: [Lesson; 7] = [
    Lesson::Fill,
    Lesson::Sow,
    Lesson::Water,
    Lesson::Open,
    Lesson::Sell,
    Lesson::Goodbye,
    Lesson::Sleep,
];

/// What to do now, and the thing to do it with.
pub struct Advice {
    pub title: String,
    pub text: String,
    pub target: Option<Entity>,
}

impl PlantShop {
    /// The first one that the player hasn't done yet. None after the first day.
    pub fn lesson(&self) -> Option<Lesson> {
        let open = |lesson: &Lesson| !self.books.learnt.contains(lesson);
        LESSONS
            .into_iter()
            .find(open)
            .filter(|_| self.books.day == 1)
    }

    pub fn learn(&mut self, lesson: Lesson) {
        self.books.learnt.insert(lesson);
    }

    pub fn skip_lessons(&mut self) {
        self.books.learnt.extend(LESSONS);
    }

    /// Ends the lessons that nothing has to be done for.
    pub fn step_lessons(&mut self, ctx: &mut Context) {
        if self.books.phase == Phase::Open {
            self.learn(Lesson::Open);
        }
        if ctx.input.take_press(KeyCode::KeyT) && self.lesson().is_some() {
            self.skip_lessons();
        }
        if self.lesson() == Some(Lesson::Goodbye) {
            self.goodbye += ctx.dt();
            if self.goodbye > GOODBYE {
                self.learn(Lesson::Goodbye);
            }
        }
    }

    pub fn advice(&self, world: &World) -> Option<Advice> {
        let lesson = match (self.lesson()?, self.books.phase) {
            // Nothing to learn until then.
            (Lesson::Sleep, Phase::Open) => return None,
            // Whatever is left has time until tomorrow, or for ever.
            (_, Phase::Evening) => Lesson::Sleep,
            (lesson, _) => lesson,
        };
        let (title, (text, target)) = match lesson {
            Lesson::Fill => ("Fill a pot", self.how_to_fill(world)),
            Lesson::Sow => ("Plant a seed", self.how_to_sow(world)),
            Lesson::Water => ("Water it", self.how_to_water(world)),
            Lesson::Open => (
                "Open the shop",
                (
                    "No hurry: the clock waits until you open. Turn the sign next to the door when you are ready.",
                    find(world, What::Sign),
                ),
            ),
            Lesson::Sell => ("Sell a plant", self.how_to_sell(world)),
            Lesson::Sleep => ("End the day", self.how_to_end(world)),
            Lesson::Goodbye => {
                let text = match self.data.rules.mode.rent {
                    0 => {
                        "All the small plants on the shelves are for sale too. The lift in the back wall takes you \
                         to the farm on the roof. Nobody is in a hurry, and you can leave at any time."
                    }
                    _ => {
                        "All the small plants on the shelves are for sale too. The lift in the back wall takes you \
                         to the farm on the roof. The rent is due every evening."
                    }
                };
                return Some(Advice {
                    title: "Well done!".into(),
                    text: text.into(),
                    target: None,
                });
            }
        };
        // The last words of the day are not something to do.
        let mut steps = LESSONS.iter().filter(|l| **l != Lesson::Goodbye);
        let number = 1 + steps.position(|l| *l == lesson)?;
        Some(Advice {
            title: format!("{number} of {}: {title}", LESSONS.len() - 1),
            text: text.into(),
            target,
        })
    }

    fn how_to_fill(&self, world: &World) -> (&'static str, Option<Entity>) {
        match self.hands {
            Hands::Soil(_) => (
                "Look at an empty pot and press E to put the soil in.",
                find_pot(world, |pot| !pot.soil && !pot.is_farmed),
            ),
            Hands::Pot(_) => PUT_DOWN,
            _ => (
                "The mouse looks around, and W, A, S and D walk. Follow the arrow to the box of soil. Put \
                 the dot on it and press E, or click.",
                find(world, What::Soil),
            ),
        }
    }

    fn how_to_sow(&self, world: &World) -> (&'static str, Option<Entity>) {
        match self.hands {
            _ if self.open == Some(Open::Seeds) => {
                ("Choose a seed. You have three moon ferns.", None)
            }
            Hands::Seed(..) => (
                "Look at a pot with soil in it and press E.",
                find_pot(world, |pot| pot.soil && pot.plant.is_none()),
            ),
            Hands::Pot(_) => PUT_DOWN,
            _ => (
                "The seeds are in the white cabinet.",
                find(world, What::Seeds),
            ),
        }
    }

    fn how_to_water(&self, world: &World) -> (&'static str, Option<Entity>) {
        match self.hands {
            Hands::Can(_) => {
                let mut pots = world.query::<(Entity, &Pot)>().without::<&Plot>();
                let planted = pots
                    .iter()
                    .filter(|(_, pot)| pot.plant.is_some() && !pot.is_dead() && !pot.is_farmed);
                let driest = planted.min_by(|a, b| a.1.water.total_cmp(&b.1.water));
                (
                    "Water the pot with the new seed. The mark on its blue bar shows how much water it likes.",
                    driest.map(|(entity, _)| entity),
                )
            }
            Hands::Pot(_) => PUT_DOWN,
            _ => ("Take the watering can.", find(world, What::Can)),
        }
    }

    fn how_to_end(&self, world: &World) -> (&'static str, Option<Entity>) {
        match self.open {
            Some(Open::Shop) => ("Seeds are cheaper now than during the day.", None),
            Some(Open::Sleep) => ("The next day waits for you.", None),
            _ => (
                "The evening is yours. The register on the counter orders seeds and things for the shop. The bunk \
                 in the corner takes you to the next morning.",
                find(world, What::Bunk),
            ),
        }
    }

    fn how_to_sell(&self, world: &World) -> (&'static str, Option<Entity>) {
        if self.open == Some(Open::Talk) {
            return (
                "Bring them a plant, promise to keep one, or let them wait.",
                None,
            );
        }
        let Some(first) = self.line.first(world) else {
            return (
                "Somebody will come to the counter soon. Look after your plants until then.",
                None,
            );
        };
        if self.open == Some(Open::Price) {
            let customer = world.get::<&Customer>(first);
            let text = match customer.is_ok_and(|customer| customer.refused.is_some()) {
                true => "That was too much for them. Choose a lower price.",
                false => "Choose a price. A fair one makes them happy, and that brings stars.",
            };
            return (text, None);
        }
        let fits = |pot: &Pot| {
            let plant = pot.plant.as_deref().and_then(|id| self.data.plant(id));
            let customer = world.get::<&Customer>(first);
            pot.is_ready()
                && plant.is_some_and(|plant| {
                    customer
                        .is_ok_and(|customer| self.data.suits(&customer.want, plant) != Match::No)
                })
        };
        let is_held = |held: Entity| world.get::<&Pot>(held).is_ok_and(|pot| fits(&pot));
        match (&self.hands, find_pot(world, fits)) {
            (Hands::Pot(held), _) if is_held(*held) => (
                "Give it to the customer: look at them and press E.",
                Some(first),
            ),
            (Hands::Pot(_), _) => PUT_DOWN,
            (_, None) => (
                "Nothing for this customer is ready in the shop. Talk to them: you can promise one.",
                Some(first),
            ),
            (Hands::Empty, wanted) => (
                "This customer wants a plant that is ready. Pick it up.",
                wanted,
            ),
            _ => ("Press Q to empty your hands.", None),
        }
    }
}

const PUT_DOWN: (&str, Option<Entity>) = ("Put the pot down on a free place first.", None);

/// The first one from the left in the shop.
fn find_pot(world: &World, fits: impl Fn(&Pot) -> bool) -> Option<Entity> {
    let mut all = world
        .query::<(Entity, &Pot, &Transform)>()
        .without::<&ChildOf>();
    let fitting = all
        .iter()
        .filter(|(_, pot, place)| fits(pot) && !is_up(place.position));
    let first = fitting.min_by(|a, b| a.2.position.x.total_cmp(&b.2.position.x));
    first.map(|(entity, ..)| entity)
}
