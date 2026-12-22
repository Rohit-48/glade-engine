//! Plays the game without a window, only with the mouse and keys.

mod farm;

use std::collections::BTreeSet;

use engine::{Runner, SavedGame, Start, Unsaved, prelude::*, random::Random};

use crate::{
    PlantShop, Shop, app,
    customers::{Customer, Doing, Match, Want},
    data::{Adds, Light, Mode},
    day::{Books, Phase},
    hands::{Hands, Usable, What},
    lessons::Lesson,
    panels::{Open, Pick},
    people::Person,
    pots::{Held, Pot, Spot, free_spots},
};

/// The game, the names of all sounds so far, what may happen in between, and what the player likes to do.
struct Player(Runner<Shop>, BTreeSet<String>, Interruptions, farm::Habits);

/// Something that happens after some steps, chosen by chance.
#[derive(Default)]
struct Interruptions {
    /// Share of the steps.
    often: f32,
    random: Option<Random>,
    kind: Interruption,
    /// Where the player points, which the window says again when it is back.
    pointer: Option<Vec2>,
    count: usize,
    moments: Vec<Moment>,
}

#[derive(Default, PartialEq)]
enum Interruption {
    /// The window loses the focus and gets it back.
    #[default]
    Rest,
    /// Only notes what a saved game would contain.
    Save,
}

/// A saved game, and what the shop looked like then.
struct Moment {
    game: SavedGame,
    books: Books,
    pots: Vec<Pot>,
    customers: Vec<Customer>,
}

impl Player {
    fn new() -> Self {
        let mut player = Self::with("play");
        player.wait(0.1);
        player
    }

    fn with(flag: &'static str) -> Self {
        let game = app().headless(Shop::default(), &[flag, "classic"]);
        Self(
            game.unwrap(),
            BTreeSet::new(),
            Interruptions::default(),
            farm::Habits::default(),
        )
    }

    fn cosy() -> Self {
        let game = app().headless(Shop::default(), &["play"]).unwrap();
        let mut player = Self(
            game,
            BTreeSet::new(),
            Interruptions::default(),
            farm::Habits::default(),
        );
        player.wait(0.1);
        player
    }

    fn shop(&self) -> &PlantShop {
        self.0.game.shop.as_ref().unwrap()
    }

    fn wait(&mut self, seconds: f32) {
        for _ in 0..(seconds * 60.0) as u32 {
            self.0.step().unwrap();
            let played = self.0.ctx.played().iter();
            self.1.extend(played.map(|(name, _)| name.clone()));
            self.watch();
            // Full hands are rare, and the most likely moment to lose something.
            let shop = self.shop();
            let is_holding = matches!(shop.hands, Hands::Pot(_)) || shop.books.lift.is_some();
            let often = self.2.often * if is_holding { 6.0 } else { 1.0 };
            let random = self.2.random.as_mut();
            if random.is_some_and(|random| random.unit() < often) {
                self.interrupt();
            }
        }
    }

    /// Lets something happen after about this share of all steps.
    fn interrupt_often(&mut self, often: f32, kind: Interruption) {
        (self.2.often, self.2.kind) = (often, kind);
        self.2.random = Some(Random::new(7));
    }

    fn interrupt(&mut self) {
        self.2.count += 1;
        if self.2.kind == Interruption::Save {
            let moment = self.moment();
            return self.2.moments.push(moment);
        }
        self.0.rest().unwrap();
        self.0.wake();
        self.0.ctx.input.point_at(self.2.pointer);
    }

    fn moment(&self) -> Moment {
        let mut books = self.shop().books.clone();
        if let Hands::Seed(id, _) = &self.shop().hands {
            *books.seeds.entry(id.clone()).or_default() += 1;
        }
        if let Some(plant) = self.shop().just_fetched(&self.0.world) {
            crate::farm::give_back(&mut books.beds, plant);
        }
        let customers = self.customers();
        // A pot that somebody carries out is sold, and what has just come from the roof is back there.
        let pots = self.0.world.query::<(&Pot, Option<&ChildOf>)>();
        let mut pots = pots.without::<&Unsaved>();
        let is_here =
            |child: Option<&ChildOf>| child.is_none_or(|child| child.parent == self.shop().keeper);
        let pots = pots.iter().filter(|(_, child)| is_here(*child));
        let mut pots: Vec<_> = pots.map(|(pot, _)| pot.clone()).collect();
        sort_pots(&mut pots);
        Moment {
            game: self.0.saved_game().unwrap(),
            books,
            pots,
            customers,
        }
    }

    /// Everybody who is not on the way out, in a fixed order.
    fn customers(&self) -> Vec<Customer> {
        let mut all = self.0.world.query::<&Customer>();
        let here = all.iter().filter(|c| c.doing != Doing::Leaving);
        let mut here: Vec<_> = here.cloned().collect();
        here.sort_by(|a, b| a.longest.total_cmp(&b.longest));
        here
    }

    /// Waits until something is true. Fails if that takes too long.
    fn wait_for(&mut self, what: &str, seconds: f32, is_true: impl Fn(&Self) -> bool) {
        for _ in 0..(seconds * 10.0) as u32 {
            if is_true(self) {
                return;
            }
            self.wait(0.1);
        }
        panic!("{what} did not happen within {seconds} s");
    }

    fn place(&self, entity: Entity) -> Vec3 {
        self.0.world.get::<&Transform>(entity).unwrap().position
    }

    fn press(&mut self, key: KeyCode) {
        self.0.ctx.input.press(key);
        self.wait(0.05);
        self.0.ctx.input.release(key);
    }

    fn point_at(&mut self, place: Vec3) {
        let pointer = self.0.ctx.on_screen(place);
        self.2.pointer = pointer;
        self.0.ctx.input.point_at(pointer);
        self.wait(0.05);
    }

    fn click(&mut self) {
        self.0.ctx.input.click();
        self.wait(0.05);
    }

    /// Clicks on something and waits until the keeper is done with it.
    #[track_caller]
    fn use_thing(&mut self, thing: Entity) {
        self.point_at_thing(thing);
        let hovered = self.shop().hovered;
        let hit = hovered.map(|e| self.0.world.get::<&Usable>(e).unwrap().what);
        assert_eq!(hovered, Some(thing), "{hit:?} is in the way");
        self.click();
        self.wait_for("using it", 12.0, Self::is_done);
    }

    /// The same, but somebody may be in the way, or the customer may have left.
    fn try_to_use(&mut self, thing: Entity) {
        if self.0.world.contains(thing) {
            self.point_at_thing(thing);
            if self.shop().hovered == Some(thing) {
                self.click();
                self.wait_for("using it", 15.0, Self::is_done);
                return;
            }
        }
        self.wait(0.3);
    }

    fn is_done(&self) -> bool {
        let keeper = self.0.world.get::<&Person>(self.shop().keeper).unwrap();
        self.shop().plan.is_none() && keeper.is_idle()
    }

    /// Leaves of the plant next to it may hide the middle, so it looks for a part that can be seen.
    fn point_at_thing(&mut self, thing: Entity) {
        for aside in [0.0, -0.1, 0.1] {
            for higher in [0.0, 0.08, 0.2] {
                // A customer may have left in the meantime.
                if !self.0.world.contains(thing) {
                    return;
                }
                self.point_beside(thing, Vec3::new(aside, higher, 0.0));
                if self.shop().hovered == Some(thing) {
                    return;
                }
            }
        }
    }

    fn point_beside(&mut self, thing: Entity, offset: Vec3) {
        let height = match self.0.world.get::<&Usable>(thing).unwrap().what {
            What::Pot => 0.1,
            What::Spot => 0.005,
            What::Can => 0.08,
            What::Customer => 1.4,
            What::Lift => 1.9,
            _ => 0.6,
        };
        self.point_at(self.place(thing) + Vec3::Y * height + offset);
    }

    /// Chooses from the open list with the arrow keys and Enter. False if that can't be chosen.
    fn pick(&mut self, wanted: &Pick) -> bool {
        let list = |p: &Self| p.shop().list(&p.0.world);
        let Some(open) = list(self) else {
            return false;
        };
        let Some(index) = open.entries.iter().position(|e| e.pick == *wanted) else {
            return false;
        };
        for _ in 0..open.entries.len() {
            if self.shop().selected == index {
                self.press(KeyCode::Enter);
                return true;
            }
            self.press(KeyCode::ArrowDown);
        }
        false
    }

    fn find(&self, what: What) -> Entity {
        let mut all = self.0.world.query::<(Entity, &Usable)>();
        all.iter()
            .find(|(_, usable)| usable.what == what)
            .unwrap()
            .0
    }

    fn pots(&self) -> Vec<(Entity, Pot)> {
        let mut pots: Vec<_> = self
            .0
            .world
            .query::<(Entity, &Pot)>()
            .iter()
            .map(|(entity, pot)| (entity, pot.clone()))
            .collect();
        pots.sort_by(|a, b| self.place(a.0).x.total_cmp(&self.place(b.0).x));
        pots
    }

    fn pot(&self, entity: Entity) -> Pot {
        Pot::clone(&self.0.world.get::<&Pot>(entity).unwrap())
    }

    fn water(&mut self, pot: Entity) {
        let can = self.find(What::Can);
        if self.shop().hands != Hands::Can(can) {
            self.use_thing(can);
        }
        let before = self.pot(pot).water;
        self.use_thing(pot);
        assert!(self.pot(pot).water > before + 0.2);
    }

    fn everybody_is_easy(&mut self) {
        for customer in self.0.world.query_mut::<&mut Customer>() {
            (customer.patience, customer.longest) = (500.0, 500.0);
            customer.pays = 1.3;
        }
    }

    /// Makes everybody who comes want the same plant.
    fn everybody_wants(&mut self, plant: &str) {
        for customer in self.0.world.query_mut::<&mut Customer>() {
            customer.want = Want::Plant(plant.into());
        }
    }
}

#[test]
fn a_customer_can_be_told_that_there_is_nothing_for_them() {
    let mut player = Player::new();
    player.wait_for("a customer", 60.0, |p| {
        p.shop().line.first(&p.0.world).is_some()
    });
    let customer = player.shop().line.first(&player.0.world).unwrap();
    let stars = player.shop().books.stars;
    player.use_thing(customer);
    assert!(player.pick(&Pick::Decline));
    let lost = stars - player.shop().books.stars;
    assert!(lost > 0.0 && lost < 0.1, "{lost}");
    player.wait_for("leaving", 20.0, |p| !p.0.world.contains(customer));
}

#[test]
fn plant_grow_and_sell_a_fern() {
    let mut player = Player::new();
    let money = player.shop().books.money;
    let (pot, before) = player.pots().pop().unwrap();
    assert_eq!(before, Pot::default(), "the last pot should be empty");

    let soil = player.find(What::Soil);
    player.use_thing(soil);
    assert!(matches!(player.shop().hands, Hands::Soil(_)));
    player.use_thing(pot);
    assert!(player.pot(pot).soil);
    assert_eq!(player.shop().hands, Hands::Empty);

    let cabinet = player.find(What::Seeds);
    player.use_thing(cabinet);
    assert_eq!(player.shop().books.seeds["moon_fern"], 3);
    player.press(KeyCode::Digit1);
    assert_eq!(player.shop().books.seeds["moon_fern"], 2);
    // Putting it away gives it back, and a kind that has run out can be bought.
    player.press(KeyCode::KeyQ);
    assert_eq!(player.shop().books.seeds["moon_fern"], 3);
    player.use_thing(cabinet);
    player.press(KeyCode::Digit2);
    assert_eq!(player.shop().books.money, money - 11);
    player.use_thing(cabinet);
    player.press(KeyCode::Digit1);
    assert_eq!(player.shop().books.seeds["star_cactus"], 1);
    player.use_thing(pot);
    assert_eq!(player.pot(pot).plant.as_deref(), Some("moon_fern"));

    let mut waited = 0.0;
    while !player.pot(pot).is_ready() {
        if player.pot(pot).water < 0.3 {
            player.water(pot);
        }
        player.wait(1.0);
        waited += 1.0;
        assert!(waited < 130.0, "{:?}", player.pot(pot));
    }
    // The model of the last stage stands in the pot.
    player.wait(0.1);
    let children = player.0.world.query_mut::<&ChildOf>().into_iter();
    assert_eq!(children.filter(|child| child.parent == pot).count(), 2);

    player.everybody_wants("moon_fern");
    player.wait_for("a customer", 60.0, |p| {
        p.shop().line.first(&p.0.world).is_some()
    });
    player.everybody_wants("moon_fern");
    player.press(KeyCode::KeyQ);
    player.use_thing(pot);
    assert_eq!(player.shop().hands, Hands::Pot(pot));
    let pots = player.pots().len();
    let customer = player.shop().line.first(&player.0.world).unwrap();
    player.use_thing(customer);
    // The highest price is too much, but the usual one brings a tip and stars.
    player.everybody_is_easy();
    let stars = player.shop().books.stars;
    player.press(KeyCode::Digit4);
    assert_eq!(player.shop().hands, Hands::Pot(pot));
    assert_eq!(player.shop().books.stars, stars);
    // Too much stays too much, so this does nothing.
    player.press(KeyCode::Digit4);
    player.press(KeyCode::Digit2);
    assert_eq!(player.shop().books.money, money - 11 + 14 + 2);
    assert!((player.shop().books.stars - stars - 0.1).abs() < 1e-5);
    assert_eq!(player.shop().hands, Hands::Empty);

    // The customer carries it out, and there is a new empty pot.
    player.wait_for("leaving", 20.0, |p| !p.0.world.contains(customer));
    assert!(!player.0.world.contains(pot), "it went with the customer");
    assert_eq!(player.pots().len(), pots);
}

#[test]
fn wrong_uses_change_nothing_and_say_why() {
    let mut player = Player::new();
    let pots = player.pots();
    let (cactus, fern, empty) = (pots[0].0, pots[1].0, pots[4].0);
    // Seeds and water need soil.
    let can = player.find(What::Can);
    player.use_thing(can);
    player.use_thing(empty);
    assert_eq!(player.pot(empty), Pot::default());
    assert!(player.shop().notice.is_some());
    // A pot can be put anywhere that is free, and not into full hands.
    player.press(KeyCode::KeyQ);
    let back = player.place(can);
    assert_eq!(player.shop().hands, Hands::Empty);
    player.use_thing(cactus);
    player.use_thing(fern);
    assert_eq!(player.shop().hands, Hands::Pot(cactus));
    assert_eq!(player.place(can), back);
    let free = crate::pots::free_spots(&player.0.world);
    assert_eq!(free.len(), 3);
    let (spot, place) = free
        .into_iter()
        .max_by(|a, b| a.1.x.total_cmp(&b.1.x))
        .unwrap();
    player.use_thing(spot);
    assert_eq!(player.place(cactus), place);

    // The compost empties a pot.
    player.use_thing(fern);
    let compost = player.find(What::Compost);
    player.use_thing(compost);
    assert_eq!(player.pot(fern), Pot::default());
}

#[test]
fn the_keeper_walks_with_keys_and_clicks_but_not_through_things() {
    let mut player = Player::new();
    let keeper = player.shop().keeper;
    let floor = Vec3::new(2.4, 0.0, 0.4);
    player.point_at(floor);
    player.click();
    player.wait(6.0);
    assert!(
        player.place(keeper).distance(floor) < 0.1,
        "{}",
        player.place(keeper)
    );

    // Straight ahead is the back wall.
    player.0.ctx.input.press(KeyCode::KeyW);
    player.wait(4.0);
    let there = player.place(keeper);
    assert!(there.z < -1.0 && there.z > -2.6, "{there}");
    player.0.ctx.input.release(KeyCode::KeyW);
    player.wait(0.5);
    assert!(player.place(keeper).distance(there) < 0.05);
}

#[test]
fn customers_queue_and_move_up() {
    let mut player = Player::with("busy");
    let everybody = |p: &Player| {
        let mut all = p.0.world.query::<(&Customer, &Person)>();
        all.iter().filter(|(_, person)| person.is_idle()).count()
    };
    player.wait_for("a full queue", 25.0, |p| everybody(p) == 8);
    let mut places: Vec<_> = player
        .0
        .world
        .query_mut::<(&Customer, &Transform)>()
        .into_iter()
        .map(|(customer, place)| (customer.place().unwrap(), place.position))
        .collect();
    places.sort_by_key(|(place, _)| *place);
    for pair in places.windows(2) {
        assert_eq!(pair[0].0 + 1, pair[1].0);
        assert!(pair[0].1.distance(pair[1].1) > 0.4, "{pair:?}");
    }
}

/// Somebody who looks after everything, sells for the usual price, and saves for the next upgrade.
impl Player {
    fn play_day(&mut self) {
        while self.shop().books.phase == Phase::Open {
            match self.3.uses_farm {
                true => self.turn_with_farm(),
                false => self.turn(),
            }
            let (shop, time) = (self.shop(), self.shop().books.time);
            assert!(
                time < 1500.0,
                "the day never ends: {:?} {:?} {:?}",
                shop.hands,
                self.customers(),
                self.pots()
            );
        }
    }

    fn turn(&mut self) {
        // Without patience, whoever finds the lowest price too high would stand there for ever.
        let first = self.shop().line.first(&self.0.world);
        let is_too_much = |customer: &Customer| customer.refused.is_some_and(|share| share <= 0.8);
        if !self.shop().data.rules.mode.customers_leave
            && let Some(first) = first
            && is_too_much(&self.0.world.get::<&Customer>(first).unwrap())
        {
            if let Hands::Pot(_) = self.shop().hands {
                return self.put_down();
            }
            self.try_to_use(first);
            self.pick(&Pick::Decline);
            return;
        }
        if let Some(pot) = self.pot_for_customer() {
            return self.serve(pot);
        }
        if let Hands::Pot(_) = self.shop().hands {
            return self.put_down();
        }
        let pots = self.pots();
        if let Some(customer) = self.hopeless_customer(&pots) {
            self.press(KeyCode::KeyQ);
            self.try_to_use(customer);
            self.pick(&Pick::Decline);
            return;
        }
        let dry = |pot: &Pot| {
            let plant = pot
                .plant
                .as_deref()
                .and_then(|id| self.shop().data.plant(id));
            plant.is_some_and(|plant| !pot.is_dead() && pot.water < plant.comfort.0 + 0.08)
        };
        if let Some((dead, _)) = pots.iter().find(|(_, pot)| pot.is_dead()) {
            self.try_to_use(*dead);
            let compost = self.find(What::Compost);
            self.try_to_use(compost);
        } else if let Some((thirsty, _)) = pots.iter().find(|(_, pot)| dry(pot)) {
            let can = self.find(What::Can);
            if self.shop().hands != Hands::Can(can) {
                self.try_to_use(can);
            }
            self.try_to_use(*thirsty);
        } else if let Some((bare, _)) = pots.iter().find(|(_, pot)| !pot.soil) {
            let soil = self.find(What::Soil);
            self.try_to_use(soil);
            self.try_to_use(*bare);
        } else if let Some((empty, seed)) = self.next_seed(&pots) {
            let cabinet = self.find(What::Seeds);
            self.try_to_use(cabinet);
            if self.pick(&Pick::Seed(seed)) {
                self.try_to_use(empty);
            }
        } else {
            self.wait(0.5);
        }
    }

    /// Whoever is first, if nothing that they want will be ready in time.
    fn hopeless_customer(&self, pots: &[(Entity, Pot)]) -> Option<Entity> {
        let first = self.shop().line.first(&self.0.world)?;
        let customer = self.0.world.get::<&Customer>(first).ok()?;
        let in_time = |(_, pot): &(Entity, Pot)| {
            let plant = pot
                .plant
                .as_deref()
                .and_then(|id| self.shop().data.plant(id));
            plant.is_some_and(|plant| {
                let left = (1.0 - pot.growth) * plant.seconds;
                customer.want.fits(plant) != Match::No && left < customer.patience - 10.0
            })
        };
        (!pots.iter().any(in_time)).then_some(first)
    }

    /// The pot that the first customer likes best.
    fn pot_for_customer(&self) -> Option<Entity> {
        let first = self.shop().line.first(&self.0.world)?;
        let customer = self.0.world.get::<&Customer>(first).ok()?;
        let fits = |pot: &Pot| {
            let plant = self.shop().data.plant(pot.plant.as_deref()?)?;
            pot.is_ready().then(|| customer.want.fits(plant))
        };
        let pots = self.pots();
        let find = |wanted| pots.iter().find(|(_, pot)| fits(pot) == Some(wanted));
        find(Match::Good).or(find(Match::Poor)).map(|(pot, _)| *pot)
    }

    /// Anywhere but on the counter, because customers stand in front of that.
    fn put_down(&mut self) {
        let spots = free_spots(&self.0.world).into_iter();
        let on_counter = |e| self.0.world.get::<&Spot>(e).unwrap().counter;
        let spot = spots.map(|(e, _)| e).find(|e| !on_counter(*e));
        self.try_to_use(spot.unwrap());
    }

    fn serve(&mut self, pot: Entity) {
        if self.shop().hands != Hands::Pot(pot) {
            if let Hands::Pot(_) = self.shop().hands {
                self.put_down();
            }
            self.press(KeyCode::KeyQ);
            self.try_to_use(pot);
        }
        let Some(customer) = self.shop().line.first(&self.0.world) else {
            return;
        };
        self.try_to_use(customer);
        for price in [1.0, 0.8] {
            self.pick(&Pick::Price(price));
        }
        self.pick(&Pick::Close);
    }

    /// An empty pot, and what suits its place. Grows a bit of everything.
    fn next_seed(&self, pots: &[(Entity, Pot)]) -> Option<(Entity, String)> {
        let shop = self.shop();
        let (entity, pot) = pots.iter().find(|(_, pot)| pot.plant.is_none())?;
        let growing = |id: &str| {
            let same = |(_, pot): &&(Entity, Pot)| pot.plant.as_deref() == Some(id);
            pots.iter().filter(same).count()
        };
        let can_have = |id: &str| {
            let price = shop.data.express_price(shop.data.plant(id).unwrap());
            shop.books.seeds.get(id).is_some_and(|left| *left > 0) || price <= shop.books.money
        };
        let known = shop.data.plants_on(shop.books.day);
        let plant = known
            .filter(|plant| plant.likes(pot.light) && can_have(&plant.id))
            .min_by_key(|plant| growing(&plant.id))?;
        Some((*entity, plant.id.clone()))
    }

    fn spend_evening(&mut self) {
        self.pick(&Pick::KeepPlaying);
        assert!(self.pick(&Pick::GoShopping));
        self.shop_and_open();
    }

    /// Buys upgrades and seeds, and starts the next day.
    fn shop_and_open(&mut self) {
        let reserve = self.shop().data.rules.rent_on(self.shop().books.day + 1) + 15;
        for upgrade in self.shop().data.upgrades.clone() {
            let id = upgrade.id;
            while self.shop().books.money >= reserve + upgrade.price {
                let money = self.shop().books.money;
                let again = self.pick(&Pick::BuyUpgrade(id.clone()));
                if !again || self.shop().books.money == money || upgrade.adds == Adds::Things {
                    break;
                }
            }
        }
        for plant in self.shop().data.plants.clone() {
            let has = |p: &Self| p.shop().books.seeds.get(&plant.id).copied().unwrap_or(0);
            while has(self) < 3 && self.shop().books.money >= reserve + plant.seed_price {
                if !self.pick(&Pick::BuySeed(plant.id.clone())) {
                    break;
                }
            }
        }
        assert!(self.pick(&Pick::NextDay));
    }

    fn report(&self) -> String {
        let (shop, day) = (self.shop(), &self.shop().books.ledger);
        format!(
            "day {}: sold {}, lost {}, income {}, tips {}, express {}, rent {}, money {}, stars {:.1}, pots {}",
            shop.books.day,
            day.sold,
            day.lost,
            day.income,
            day.tips,
            day.express,
            day.rent,
            shop.books.money,
            shop.books.stars,
            self.pots().len()
        )
    }
}

#[test]
fn a_careful_shopkeeper_wins() {
    let mut player = Player::new();
    while player.shop().books.phase != Phase::Won {
        let before = player.shop().books.money;
        player.play_day();
        println!("{}", player.report());
        let (shop, day) = (player.shop(), &player.shop().books.ledger);
        assert_ne!(shop.books.phase, Phase::Lost);
        let booked = day.income + day.tips - day.express - day.rent;
        assert_eq!(shop.books.money, before + booked);
        assert!(shop.books.day < 15, "it takes too long");
        if shop.books.phase != Phase::Won {
            player.spend_evening();
        }
    }
    assert!(player.shop().books.day >= 4, "it is too easy");
    // The game goes on after that, and only celebrates once.
    let day = player.shop().books.day;
    player.spend_evening();
    assert_eq!(
        (player.shop().books.day, player.shop().books.phase),
        (day + 1, Phase::Open)
    );
    player.play_day();
    assert_eq!(player.shop().books.phase, Phase::Summary);
}

#[test]
fn a_lazy_shopkeeper_goes_bankrupt_and_can_start_again() {
    let mut player = Player::new();
    while player.shop().books.phase != Phase::Lost {
        player.wait_for("the evening", 500.0, |p| {
            p.shop().books.phase != Phase::Open
        });
        println!("{}", player.report());
        assert!(player.shop().books.ledger.lost > 0);
        assert_eq!(player.shop().books.stars, 0.0);
        assert!(player.shop().books.day < 6);
        if player.shop().books.phase == Phase::Summary {
            player.pick(&Pick::GoShopping);
            player.pick(&Pick::NextDay);
        }
    }
    assert!(player.shop().books.money < 0);
    assert!(player.pick(&Pick::StartAgain));
    let shop = player.shop();
    assert_eq!((shop.books.day, shop.books.phase), (1, Phase::Open));
    assert_eq!(shop.books.money, shop.data.rules.start_money);
}

#[test]
fn upgrades_appear_and_work() {
    let mut player = Player::with("evening");
    player.0.game.shop.as_mut().unwrap().books.money = 1000;
    player.pick(&Pick::GoShopping);
    let spots = |p: &Player| p.0.world.query::<&Spot>().iter().count();
    let before = spots(&player);
    for id in [
        "sunny_stand_a",
        "shady_shelf",
        "sprinkler_bench",
        "sprinkler_window",
        "pot",
    ] {
        assert!(player.pick(&Pick::BuyUpgrade(id.into())), "{id}");
        // Nothing but pots can be bought twice.
        assert_eq!(
            player.pick(&Pick::BuyUpgrade(id.into())),
            id == "pot",
            "{id}"
        );
    }
    assert_eq!(spots(&player), before + 8);
    let bought = [40, 40, 70, 110, 8, 8].iter().sum::<i32>();
    assert_eq!(player.shop().books.money, 1000 - bought);
    player.pick(&Pick::NextDay);

    // The new stand is in the way, so the keeper walks around it to a pot that stands on it.
    let stand = Vec3::new(-2.4, 0.0, 1.15);
    assert!(!player.shop().paths.is_free(stand));
    let mut pots = player.pots();
    let (cactus, _) = pots.remove(0);
    player.use_thing(cactus);
    let lit = |light| {
        let mut all = player.0.world.query::<(Entity, &Spot)>();
        let spot = all.iter().find(|(_, spot)| spot.light == light);
        spot.unwrap().0
    };
    let (sunny, shady) = (lit(Light::Sun), lit(Light::Shade));
    player.use_thing(sunny);
    assert_eq!(player.pot(cactus).light, Light::Sun);
    player.use_thing(cactus);
    player.use_thing(shady);
    assert_eq!(player.pot(cactus).light, Light::Shade);

    // The sprinkler keeps the fern on the bench alive without any help.
    let is_fern = |(_, pot): &(Entity, Pot)| pot.plant.as_deref() == Some("moon_fern");
    let fern = pots.into_iter().find(is_fern).unwrap().0;
    player.wait(100.0);
    let pot = player.pot(fern);
    assert!(
        pot.water > 0.4 && pot.wilt == 0.0 && pot.is_ready(),
        "{pot:?}"
    );

    // Under the lamp every plant feels well.
    let shop = player.0.game.shop.as_mut().unwrap();
    shop.build(&player.0.world, &mut player.0.ctx, "grow_lamp");
    player.wait(0.1);
    assert_eq!(player.pot(fern).light, Light::Lamp);
}

#[test]
fn the_tutorial_leads_to_the_first_sale() {
    let mut player = Player::new();
    let money = player.shop().books.money;
    let mut lessons = Vec::new();
    // Does nothing but what the tutorial says.
    for _ in 0..200 {
        let lesson = player.shop().lesson();
        if lesson.is_some() && lessons.last() != lesson.as_ref() {
            lessons.extend(lesson);
        }
        let Some(advice) = player.shop().advice(&player.0.world) else {
            break;
        };
        assert!(!advice.text.is_empty());
        let shop = player.shop();
        if shop.open == Some(Open::Seeds) {
            assert!(player.pick(&Pick::Seed("moon_fern".into())));
        } else if shop.open == Some(Open::Price) {
            assert!(player.pick(&Pick::Price(1.0)));
        } else if advice.text.starts_with("Press Q") {
            player.press(KeyCode::KeyQ);
        } else if let Some(target) = advice.target {
            player.try_to_use(target);
        } else {
            player.wait(1.0);
        }
    }
    assert_eq!(lessons, crate::lessons::LESSONS);
    let books = &player.shop().books;
    assert_eq!((books.day, books.ledger.sold, books.ledger.lost), (1, 1, 0));
    assert!(books.money > money);
    for sound in [
        "music", "step", "door", "water", "soil", "seed", "pot", "coins", "welcome",
    ] {
        assert!(player.1.contains(sound), "{sound} in {:?}", player.1);
    }

    // It doesn't come back, and it can be skipped.
    assert_eq!(player.shop().lesson(), None);
    let mut player = Player::new();
    assert_eq!(player.shop().lesson(), Some(Lesson::Fill));
    player.press(KeyCode::KeyT);
    assert_eq!(player.shop().lesson(), None);
}

/// Pots with their places, sorted.
fn all_pots(player: &Player) -> Vec<(String, Pot)> {
    let pots = player.pots().into_iter();
    let mut pots: Vec<_> = pots
        .map(|(entity, pot)| (format!("{:.2}", player.place(entity)), pot))
        .collect();
    pots.sort_by(|a, b| a.0.cmp(&b.0));
    pots
}

#[test]
fn a_saved_shop_comes_back_as_it_was() {
    let mut player = Player::new();
    player.play_day();
    let sold = player.shop().books.ledger.sold;
    assert!(
        sold > 0,
        "nothing was sold, so no pot of the layout is gone"
    );
    player.0.game.shop.as_mut().unwrap().books.money = 500;
    player.pick(&Pick::GoShopping);
    for id in ["sunny_stand_a", "sprinkler_bench", "pot"] {
        assert!(player.pick(&Pick::BuyUpgrade(id.into())), "{id}");
    }
    assert!(player.pick(&Pick::BuySeed("moon_fern".into())));
    player.wait(0.1);
    let spots = |p: &Player| p.0.world.query::<&Spot>().iter().count();
    let things = |p: &Player| p.0.world.query::<&ChildOf>().iter().count();
    let is_free = |p: &Player| p.shop().paths.is_free(Vec3::new(-2.4, 0.0, 1.15));
    let before = (all_pots(&player), spots(&player), things(&player));
    let books = player.shop().books.clone();
    assert!(!is_free(&player));

    let game = player.0.saved_game().unwrap();
    let mut again = Player::new();
    again.0.load_game(game.clone()).unwrap();
    again.wait(0.1);
    assert_eq!(again.shop().books, books);
    assert_eq!((all_pots(&again), spots(&again), things(&again)), before);
    assert!(!is_free(&again), "the new stand is not solid");
    // Saving that gives the same again.
    assert_eq!(again.0.saved_game().unwrap(), game);

    // The game goes on.
    assert!(again.pick(&Pick::NextDay));
    again.play_day();
    assert_eq!(again.shop().books.day, 2);
    assert_ne!(again.shop().books.phase, Phase::Open);
}

#[test]
fn changing_the_layout_does_not_restart_the_day() {
    let mut player = Player::new();
    player.wait(20.0);
    let (cactus, _) = player.pots()[0];
    player.use_thing(cactus);
    assert!(matches!(player.shop().hands, Hands::Pot(_)));
    let books = player.shop().books.clone();
    player.0.reload_scene().unwrap();
    player.wait(0.1);
    let now = &player.shop().books;
    assert!((now.time - books.time - 0.1).abs() < 0.05);
    assert_eq!((now.day, now.money), (books.day, books.money));
    // What was in the hands stands on a free place.
    let spots: Vec<_> = {
        let mut all = player.0.world.query::<(&Spot, &Transform)>();
        all.iter().map(|(_, place)| place.position).collect()
    };
    for (pot, _) in player.pots() {
        let place = player.place(pot);
        assert!(spots.iter().any(|s| s.distance(place) < 0.1), "{place}");
    }
}

fn sort_pots(pots: &mut [Pot]) {
    pots.sort_by(|a, b| {
        let by_plant = a.plant.cmp(&b.plant).then(a.soil.cmp(&b.soil));
        by_plant
            .then(a.growth.total_cmp(&b.growth))
            .then(a.water.total_cmp(&b.water))
    });
}

#[test]
fn a_cosy_shop_waits_for_its_keeper() {
    let mut player = Player::cosy();
    let books = player.shop().books.clone();
    assert_eq!(books.mode, Mode::Cosy);
    // Ten minutes in which nobody does anything.
    player.wait(600.0);
    let now = player.shop().books.clone();
    assert_eq!(now.phase, Phase::Open);
    assert_eq!((now.money, now.stars), (books.money, books.stars));
    assert_eq!(now.ledger.lost, 0);
    let waiting = player.shop().line.waiting(&player.0.world);
    assert_eq!(waiting.len(), player.shop().data.rules.most_customers);
    let pots = player.pots();
    let sleepy = pots.iter().find(|(_, pot)| pot.wilt > 0.0).unwrap().0;
    assert!(pots.iter().all(|(_, pot)| !pot.is_dead()));

    // One watering is enough for every plant.
    let can = player.find(What::Can);
    player.use_thing(can);
    player.use_thing(sleepy);
    player.wait(15.0);
    let pot = player.pot(sleepy);
    assert!(pot.wilt == 0.0, "{pot:?}");

    // Saying no costs nothing, and anybody can be served.
    player.press(KeyCode::KeyQ);
    let last = *waiting.last().unwrap();
    player.use_thing(last);
    assert!(player.pick(&Pick::Decline));
    player.wait_for("leaving", 20.0, |p| !p.0.world.contains(last));
    assert_eq!(player.shop().books.stars, books.stars);
}

#[test]
fn cosy_customers_can_be_served_in_any_order() {
    let mut player = Player::cosy();
    player.wait_for("three customers", 120.0, |p| {
        p.shop().line.waiting(&p.0.world).len() == 3
    });
    let waiting = player.shop().line.waiting(&player.0.world);
    let (cactus, pot) = player.pots()[0].clone();
    assert!(pot.is_ready());
    for (entity, plant) in waiting
        .iter()
        .zip(["moon_fern", "moon_fern", "star_cactus"])
    {
        let mut customer = player.0.world.get::<&mut Customer>(*entity).unwrap();
        (customer.want, customer.pays) = (Want::Plant(plant.into()), 1.1);
    }
    let money = player.shop().books.money;
    player.use_thing(cactus);
    // The first one wants something else, but the counter knows who it is for.
    let counter = player.find(What::Counter);
    let guest = |player: &Player, target| player.shop().guest(&player.0.world, target);
    assert_eq!(guest(&player, counter), Some(waiting[2]));
    assert_eq!(guest(&player, waiting[1]), Some(waiting[1]));
    player.use_thing(waiting[2]);
    assert_eq!(player.shop().served(&player.0.world), Some(waiting[2]));
    assert!(player.pick(&Pick::Price(1.0)));
    assert!(player.shop().books.money > money);
    player.wait_for("leaving", 20.0, |p| !p.0.world.contains(waiting[2]));
    assert_eq!(
        player.shop().line.waiting(&player.0.world)[..2],
        waiting[..2]
    );
}

#[test]
fn cosy_days_end_after_six_customers_and_cost_nothing() {
    let mut player = Player::cosy();
    for day in 1..4 {
        let before = player.shop().books.money;
        player.play_day();
        println!("{}", player.report());
        let books = &player.shop().books;
        assert_eq!((books.day, books.door.came), (day, 6));
        let ledger = &books.ledger;
        assert_eq!((ledger.rent, ledger.lost), (0, 0));
        assert_eq!(
            books.money,
            before + ledger.income + ledger.tips - ledger.express
        );
        assert!(ledger.sold > 0);
        player.spend_evening();
    }
}

#[test]
fn a_cosy_shop_never_ends_with_empty_hands() {
    let mut player = Player::cosy();
    for pot in player.0.world.query_mut::<&mut Pot>() {
        *pot = Pot::default();
    }
    let shop = player.0.game.shop.as_mut().unwrap();
    (shop.books.money, shop.books.seeds) = (3, Default::default());
    let cabinet = player.find(What::Seeds);
    player.use_thing(cabinet);
    assert!(!player.pick(&Pick::Seed("star_cactus".into())));
    assert!(player.pick(&Pick::Seed("moon_fern".into())));
    assert!(matches!(player.shop().hands, Hands::Seed(..)));
    assert_eq!(player.shop().books.money, 3);
    // One is enough.
    assert_eq!(player.shop().gift(&player.0.world), None);
}

#[test]
fn a_hundred_focus_changes_change_nothing() {
    let play = |often| {
        let mut player = Player::cosy();
        player.interrupt_often(often, Interruption::Rest);
        for _ in 0..2 {
            player.play_day();
            player.spend_evening();
        }
        player.wait(20.0);
        player
    };
    let (calm, restless) = (play(0.0), play(0.01));
    println!("{} focus changes", restless.2.count);
    assert!(restless.2.count >= 100);
    let end = |player: &Player| (player.shop().books.clone(), player.0.saved_game().unwrap());
    assert!(end(&calm) == end(&restless), "{}", restless.report());
}

/// Loads the game that was saved at many moments, with full hands or in the middle of a sale too.
fn load_many_moments(mut player: Player) {
    player.interrupt_often(0.005, Interruption::Save);
    player.play_day();
    player.spend_evening();
    player.wait(30.0);
    println!("{} moments", player.2.moments.len());
    let (mut count, mut hands) = (0, 0);
    let uses_farm = player.3.uses_farm;
    let (mut lifts, mut slips) = (0, 0);
    for moment in std::mem::take(&mut player.2.moments) {
        count += 1;
        player.2.often = 0.0;
        lifts += usize::from(moment.books.lift.is_some());
        slips += usize::from(!moment.books.slips.is_empty());
        player.0.load_game(moment.game).unwrap();
        let shop = player.shop();
        assert_eq!((&shop.books, &shop.hands), (&moment.books, &Hands::Empty));
        assert_eq!(
            format!("{:?}", player.customers()),
            format!("{:?}", moment.customers)
        );
        let mut pots: Vec<_> = player.pots().into_iter().map(|(_, pot)| pot).collect();
        sort_pots(&mut pots);
        // Where it stands is not a part of what is in it.
        let contents = |pots: &[Pot]| -> Vec<_> {
            let pots = pots.iter().cloned();
            pots.map(|pot| Pot {
                light: Light::Half,
                ..pot
            })
            .collect()
        };
        assert_eq!(contents(&pots), contents(&moment.pots));
        let mut held = player.0.world.query::<&Held>();
        hands += held.iter().count();
        drop(held);

        // Every pot has a place of its own, the can stands on the floor, and the game goes on.
        player.wait(0.1);
        let spots = |p: &Player| p.0.world.query::<&Spot>().iter().count();
        assert_eq!(
            free_spots(&player.0.world).len() + pots.len(),
            spots(&player)
        );
        assert_eq!(player.0.world.query::<&Held>().iter().count(), 0);
        let can = player.find(What::Can);
        let start = player.0.world.get::<&Start>(can).unwrap().0;
        assert_eq!(player.place(can), start.position);
        player.wait(1.0);
    }
    assert!(count >= 50, "only {count} moments");
    println!(
        "{hands} with a pot in the hands, {lifts} with one in the lift, {slips} with a promise"
    );
    assert!(hands > 3, "only {hands} times with a pot in the hands");
    assert!(!uses_farm || lifts > 3 && slips > 3, "{lifts} {slips}");
}

#[test]
fn nothing_is_lost_whenever_a_cosy_shop_was_saved() {
    load_many_moments(Player::cosy());
}

#[test]
fn nothing_is_lost_whenever_a_classic_shop_was_saved() {
    load_many_moments(Player::new());
}

#[test]
fn both_modes_can_be_chosen_in_the_settings() {
    let mut player = Player::cosy();
    let mode = |player: &Player| player.shop().books.mode;
    let choose = |player: &mut Player, mode| {
        player.0.ctx.settings.choose(crate::MODE, mode);
        // The first picture asks for the other shop, and the second one shows it.
        for _ in 0..2 {
            engine::headless::render_with_ui(&mut player.0, 64, 36).unwrap();
            player.wait(0.1);
        }
    };
    choose(&mut player, "Classic");
    assert_eq!(
        (mode(&player), player.0.ctx.screen.frame_limit),
        (Mode::Classic, Some(60))
    );
    assert_eq!(player.shop().data.rules.mode.rent, 15);
    choose(&mut player, "Cosy");
    player.0.ctx.settings.choose(crate::RESOLUTION, "75 %");
    player.0.ctx.settings.choose(crate::FRAMES, "No limit");
    choose(&mut player, "Cosy");
    assert_eq!(mode(&player), Mode::Cosy);
    let screen = &player.0.ctx.screen;
    assert_eq!((screen.frame_limit, screen.resolution), (None, 0.75));
}
