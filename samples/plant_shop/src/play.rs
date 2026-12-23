//! Plays the game without a window, only with the mouse and keys: it turns its head, walks with W, and
//! uses what the dot is on.

mod days;
mod farm;
mod weather;

use std::{
    collections::BTreeSet,
    f32::consts::{PI, TAU},
};

use engine::{Runner, SavedGame, Start, paths::Paths, pick::Ray, prelude::*, random::Random};

use crate::{
    PlantShop, Shop, app,
    cabin::is_up,
    customers::{Customer, Doing, Match, Want},
    data::{Adds, Light, Mode},
    day::{Books, Phase},
    farm::Plot,
    hands::{Hands, REACH, Usable, What},
    lessons::Lesson,
    panels::{Open, Pick},
    people::Person,
    pots::{Held, Kind, Pot, Spot, free_spots},
    weather::Taste,
};

/// How far the view turns per unit of mouse movement.
const RADIANS: f32 = 0.0022;

/// The game, the names of all sounds so far, what may happen in between, and what the player likes to do.
struct Player(Runner<Shop>, BTreeSet<String>, Interruptions, farm::Habits);

/// Something that happens after some steps, chosen by chance.
#[derive(Default)]
struct Interruptions {
    /// Share of the steps.
    often: f32,
    random: Option<Random>,
    kind: Interruption,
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
    keeper: Vec3,
    is_riding: bool,
}

impl Player {
    /// A classic shop that has just opened.
    fn new() -> Self {
        let mut player = Self::morning(Mode::Classic);
        player.open_now();
        player
    }

    /// Before the shop opens for the first time.
    fn morning(mode: Mode) -> Self {
        let flags: &[&'static str] = match mode {
            Mode::Cosy => &["play"],
            Mode::Classic => &["play", "classic"],
        };
        let mut player = Self::start(flags);
        player.wait(0.1);
        player
    }

    fn with(flag: &'static str) -> Self {
        Self::start(&[flag, "classic"])
    }

    fn start(flags: &[&'static str]) -> Self {
        let game = app().headless(Shop::default(), flags);
        Self(
            game.unwrap(),
            BTreeSet::new(),
            Interruptions::default(),
            farm::Habits::default(),
        )
    }

    fn cosy() -> Self {
        let mut player = Self::morning(Mode::Cosy);
        player.open_now();
        player
    }

    /// Opens the shop without walking to the sign.
    fn open_now(&mut self) {
        let shop = self.0.game.shop.as_mut().unwrap();
        shop.open_shop(&mut self.0.ctx);
        self.step();
    }

    fn phase(&self) -> Phase {
        self.shop().books.phase
    }

    /// Turns the sign.
    fn open(&mut self) {
        assert_eq!(self.phase(), Phase::Morning);
        let sign = self.find(What::Sign);
        self.use_thing(sign);
        assert_eq!(self.phase(), Phase::Open);
    }

    /// Goes on from the summary, if it is there.
    fn end_page(&mut self) {
        self.pick(&Pick::KeepPlaying);
        self.pick(&Pick::FreeTime);
        assert_eq!(self.phase(), Phase::Evening);
    }

    fn open_orders(&mut self) {
        let register = self.find(What::Register);
        self.use_thing(register);
        assert_eq!(self.shop().open, Some(Open::Shop));
    }

    /// Goes to the bunk, and sleeps until the next morning.
    fn sleep(&mut self) {
        let day = self.shop().books.day;
        let bunk = self.find(What::Bunk);
        self.use_thing(bunk);
        assert!(self.pick(&Pick::Sleep));
        self.wait_for("the morning", 8.0, |p| p.shop().asleep.is_none());
        let books = &self.shop().books;
        assert_eq!((books.day, books.phase), (day + 1, Phase::Morning));
    }

    fn shop(&self) -> &PlantShop {
        self.0.game.shop.as_ref().unwrap()
    }

    fn wait(&mut self, seconds: f32) {
        for _ in 0..(seconds * 60.0) as u32 {
            let before = self.feet();
            self.0.step().unwrap();
            let played = self.0.ctx.played().iter();
            self.1.extend(played.map(|(name, _)| name.clone()));
            self.watch();
            let feet = self.feet();
            assert!(
                (feet.y - before.y).abs() < 0.3 || self.phase() == Phase::Morning,
                "they fall from {before} to {feet}"
            );
            // Full hands are rare, and the most likely moment to lose something.
            let shop = self.shop();
            let is_holding = matches!(shop.hands, Hands::Pot(_)) || shop.cabin.is_moving;
            let often = self.2.often * if is_holding { 15.0 } else { 1.0 };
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
        // The keys are up then. Whoever comes back goes on with what they did.
        let input = std::mem::take(&mut self.0.ctx.input);
        self.0.rest().unwrap();
        self.0.wake();
        self.0.ctx.input = input;
    }

    fn moment(&self) -> Moment {
        let mut books = self.shop().books.clone();
        if let Hands::Seed(id, _) = &self.shop().hands {
            *books.seeds.entry(id.clone()).or_default() += 1;
        }
        let customers = self.customers();
        // A pot that somebody carries out is sold.
        let mut pots = self.0.world.query::<(&Pot, Option<&ChildOf>)>();
        let is_here = |child: Option<&ChildOf>| {
            child.is_none_or(|child| child.parent == self.shop().view.grip)
        };
        let pots = pots.iter().filter(|(_, child)| is_here(*child));
        let mut pots: Vec<_> = pots.map(|(pot, _)| pot.clone()).collect();
        sort_pots(&mut pots);
        Moment {
            game: self.0.saved_game().unwrap(),
            books,
            pots,
            customers,
            keeper: self.feet(),
            is_riding: self.shop().cabin.is_moving,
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

    fn step(&mut self) {
        self.wait(1.5 / 60.0);
    }

    fn feet(&self) -> Vec3 {
        self.place(self.shop().keeper)
    }

    fn is_upstairs(&self) -> bool {
        is_up(self.feet())
    }

    /// Where they can walk on the floor that they are on.
    fn paths(&self) -> &Paths {
        match self.is_upstairs() {
            true => self.shop().deck.as_ref().unwrap(),
            false => &self.shop().paths,
        }
    }

    /// Takes the lift to the other floor.
    fn ride(&mut self) {
        let was_up = self.is_upstairs();
        let cabin = |p: &Self| {
            let mut lifts = p.0.world.query::<(&Lift, &Transform)>();
            lifts.iter().next().unwrap().1.position
        };
        let is_interrupted = |p: &Self| p.shop().list(&p.0.world).is_some();
        let front = Vec3::Z * 1.35;
        let there = cabin(self) + front;
        self.walk_to(there);
        self.wait(0.6);
        let inside = cabin(self) + Vec3::new(-0.12, 0.0, 0.02);
        self.walk_along(vec![inside]);
        let button = self.find(What::Button);
        let there = self.place(button) + Vec3::Y * 0.1;
        self.look_at(there);
        if is_interrupted(self) {
            return;
        }
        assert_eq!(self.shop().hovered, Some(button), "at {}", self.feet());
        self.press(KeyCode::KeyE);
        self.wait_for("the ride", 9.0, |p| {
            is_interrupted(p) || p.is_upstairs() != was_up && !p.shop().cabin.is_moving
        });
        if is_interrupted(self) {
            return;
        }
        let there = cabin(self) + front;
        self.look_at(self.eyes(there));
        self.wait(0.4);
        self.walk_along(vec![there]);
    }

    /// Where the eyes are above a place on the floor.
    fn eyes(&self, feet: Vec3) -> Vec3 {
        let eyes = self.0.world.get::<&Eyes>(self.shop().keeper).unwrap();
        feet + Vec3::Y * eyes.height
    }

    /// Moves the mouse a bit, so that the dot gets closer to a place. Returns how far it was off, in radians.
    fn turn_towards(&mut self, place: Vec3) -> f32 {
        let camera = self.0.ctx.camera;
        let wanted = Camera::looking_at(camera.position, place, camera.fov_y);
        let mut left = Vec2::new(camera.yaw - wanted.yaw, camera.pitch - wanted.pitch);
        left.x = (left.x + PI).rem_euclid(TAU) - PI;
        // Nobody turns around faster than that.
        let turn = left.clamp_length_max(400_f32.to_radians() / 60.0) / RADIANS;
        let input = &mut self.0.ctx.input;
        input.mouse_motion((turn.x.into(), turn.y.into()));
        left.length()
    }

    fn look_at(&mut self, place: Vec3) {
        for _ in 0..90 {
            if self.turn_towards(place) < 1e-3 {
                break;
            }
            self.step();
        }
        // The game sees where the dot is one step later.
        self.step();
    }

    /// Walks around everything that is in the way.
    fn walk_to(&mut self, place: Vec3) {
        self.follow(place, None);
    }

    /// Walks from point to point, whatever is in the way.
    fn walk_along(&mut self, mut points: Vec<Vec3>) {
        points.reverse();
        self.follow(points[0], Some(points));
    }

    fn follow(&mut self, place: Vec3, fixed: Option<Vec<Vec3>>) {
        let is_fixed = fixed.is_some();
        let mut way = fixed.unwrap_or_default();
        for tries in 0.. {
            if self.shop().list(&self.0.world).is_some() {
                // The evening has come, and there is something to read.
                self.0.ctx.input.release(KeyCode::KeyW);
                return;
            }
            assert!(tries < 1800, "stuck at {} before {place}", self.feet());
            if tries % 40 == 0 && !is_fixed {
                // Somebody may have pushed them off their way.
                way = self.paths().find(self.feet(), place);
                way.reverse();
            }
            let Some(point) = way.last() else {
                break;
            };
            let left = (*point - self.feet()).with_y(0.0).length();
            // They don't stop at once.
            if left < if way.len() == 1 { 0.16 } else { 0.1 } {
                way.pop();
                continue;
            }
            let ahead = self.eyes(*point).with_y(self.0.ctx.camera.position.y);
            match self.turn_towards(ahead) < 0.4 {
                true => self.0.ctx.input.press(KeyCode::KeyW),
                false => self.0.ctx.input.release(KeyCode::KeyW),
            }
            self.step();
        }
        self.0.ctx.input.release(KeyCode::KeyW);
        self.step();
    }

    /// Walks to something, looks at it, and uses it.
    #[track_caller]
    fn use_thing(&mut self, thing: Entity) {
        assert!(
            self.go_to(thing),
            "it can't be seen from anywhere: {:?} at {}, from {}",
            self.0.world.get::<&Usable>(thing).map(|usable| usable.what),
            self.place(thing),
            self.feet()
        );
        self.press(KeyCode::KeyE);
        self.wait_for("using it", 12.0, Self::is_done);
    }

    /// The same, but the customer may have left, or walk away.
    fn try_to_use(&mut self, thing: Entity) {
        // Somebody may have carried it out.
        match self.0.world.contains(thing) && self.go_to(thing) {
            true => {
                self.press(KeyCode::KeyE);
                self.wait_for("using it", 15.0, Self::is_done);
            }
            false => self.wait(0.3),
        }
    }

    fn is_done(&self) -> bool {
        self.shop().plan.is_none()
    }

    /// Goes where something can be seen and reached, and puts the dot on it. Takes the lift if it has to.
    fn go_to(&mut self, thing: Entity) -> bool {
        if self.shop().open.is_some() {
            self.press(KeyCode::KeyQ);
        }
        // A page may have opened after the button was pressed.
        self.wait_for("the lift", 6.0, |p| !p.shop().cabin.is_busy());
        if is_up(self.place(thing)) != self.is_upstairs() {
            self.ride();
        }
        // If the first place was too far away after all, they go nearer.
        for (tries, farthest) in [1.8, 1.4, 1.2, 1.0, 1.8].into_iter().enumerate() {
            let feet = self.feet();
            let nearer = || self.viewpoint(thing, farthest);
            let from_here = self.aim(thing, feet).filter(|_| tries < 2);
            let (stand, aim) = match from_here {
                Some(aim) => (feet, aim),
                None => match nearer().or_else(|| self.viewpoint(thing, 1.8)) {
                    Some(there) => there,
                    None => return false,
                },
            };
            if stand != feet {
                self.walk_to(stand);
            }
            self.look_at(aim);
            if self.shop().list(&self.0.world).is_some() {
                return false;
            }
            if self.shop().hovered == Some(thing) {
                return true;
            }
        }
        false
    }

    /// The nearest place from where something can be used, and where to look from there.
    fn viewpoint(&self, thing: Entity, farthest: f32) -> Option<(Vec3, Vec3)> {
        let paths = self.paths();
        let (feet, there) = (
            self.feet(),
            self.0.world.get::<&Transform>(thing).ok()?.position,
        );
        let mut stands = Vec::new();
        let distances = [0.6, 0.8, 1.0, 1.2, 1.4, 1.6, 1.8].into_iter();
        for distance in distances.filter(|distance| *distance <= farthest) {
            for n in 0..16 {
                let angle = TAU * n as f32 / 16.0;
                let stand =
                    there.with_y(feet.y) + Vec3::new(angle.sin(), 0.0, angle.cos()) * distance;
                // From where they are it can't be seen, so a small step doesn't help either.
                if stand.distance(feet) > 0.25 && paths.is_free(stand) {
                    stands.push((stand.distance(feet), stand));
                }
            }
        }
        stands.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut seen = stands.into_iter();
        seen.find_map(|(_, stand)| {
            let aim = self.aim(thing, stand)?;
            (!paths.find(feet, stand).is_empty()).then_some((stand, aim))
        })
    }

    /// A part of something that can be seen and reached from a place on the floor.
    fn aim(&self, thing: Entity, feet: Vec3) -> Option<Vec3> {
        let world = &self.0.world;
        let what = world.get::<&Usable>(thing).ok()?.what;
        let place = world.get::<&Transform>(thing).ok()?.position;
        let heights = match what {
            What::Pot => [0.12, 0.2, 0.05],
            What::Spot => [0.1, 0.15, 0.03],
            What::Plot => [0.02, 0.1, 0.0],
            What::Boards => [0.1, 0.05, 0.13],
            What::Can => [0.1, 0.05, 0.15],
            What::Customer => [1.3, 1.1, 1.45],
            What::Counter => [0.7, 0.9, 0.4],
            What::Sign => [-0.28, -0.2, -0.35],
            What::Register => [0.12, 0.2, 0.06],
            What::Bunk => [0.4, 0.35, 0.3],
            _ => [0.5, 0.4, 0.7],
        };
        let eyes = self.eyes(feet);
        let across = (place - eyes)
            .with_y(0.0)
            .normalize_or_zero()
            .cross(Vec3::Y);
        // Soil between two large plants shows best at the front.
        let ahead = across.cross(Vec3::Y);
        for (height, nearer) in heights.map(|h| (h, 0.0)).into_iter().chain([(0.0, 0.2)]) {
            for aside in [0.0, -0.08, 0.08, 0.15, -0.15] {
                let aim = place + Vec3::Y * height + across * aside + ahead * nearer;
                // A small step back must not be too far.
                if eyes.distance(aim) > REACH - 0.1 {
                    continue;
                }
                // A gap between two leaves is too small to aim at.
                let is_clear = [0.0, -0.02, 0.02].into_iter().all(|off| {
                    let ray = Ray {
                        origin: eyes,
                        direction: (aim + across * off - eyes).normalize(),
                    };
                    self.shop().look(world, &ray) == Some(thing)
                });
                if is_clear {
                    return Some(aim);
                }
            }
        }
        None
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

    /// The first thing of a kind, in the shop if there are some on the roof too.
    fn find(&self, what: What) -> Entity {
        crate::find(&self.0.world, what).unwrap()
    }

    /// The nearest thing of a kind on this floor.
    fn find_here(&self, what: What) -> Entity {
        let feet = self.feet();
        let mut all = self.0.world.query::<(Entity, &Usable, &Transform)>();
        let all = all.iter().filter(|(_, usable, _)| usable.what == what);
        let away = |place: &Transform| place.position.distance(feet);
        let nearest = all.min_by(|a, b| away(a.2).total_cmp(&away(b.2)));
        nearest.unwrap().0
    }

    /// Everything with soil or a plant in it, from the left to the right.
    fn all_pots(&self, wanted: impl Fn(&Pot, bool) -> bool) -> Vec<(Entity, Pot)> {
        let mut pots = self.0.world.query::<(Entity, &Pot, Option<&Plot>)>();
        let pots = pots
            .iter()
            .filter(|(_, pot, plot)| wanted(pot, plot.is_some()));
        let mut pots: Vec<_> = pots.map(|(entity, pot, _)| (entity, pot.clone())).collect();
        pots.sort_by(|a, b| self.place(a.0).x.total_cmp(&self.place(b.0).x));
        pots
    }

    /// The shop's own pots, which the player grows plants in.
    fn pots(&self) -> Vec<(Entity, Pot)> {
        self.all_pots(|pot, is_plot| !is_plot && !pot.is_farmed)
    }

    /// Plants that came with the shop or from the roof.
    fn farmed(&self) -> Vec<(Entity, Pot)> {
        self.all_pots(|pot, is_plot| !is_plot && pot.is_farmed)
    }

    /// The places in the beds that have been built.
    fn plots(&self) -> Vec<(Entity, Pot)> {
        self.all_pots(|pot, is_plot| is_plot && pot.soil)
    }

    /// Every pot in the shop, those of the player first.
    fn in_shop(&self) -> Vec<(Entity, Pot)> {
        let mut pots = self.pots();
        pots.extend(self.farmed());
        pots.retain(|(pot, _)| {
            // What a customer carries is not for sale any more.
            let child = self.0.world.get::<&ChildOf>(*pot);
            let is_here = child.map_or(true, |child| child.parent == self.shop().view.grip);
            is_here && !is_up(self.place(*pot))
        });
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
    let mut free = free_spots(&player.0.world);
    free.retain(|(spot, _)| {
        let spot = player.0.world.get::<&Spot>(*spot).unwrap();
        matches!(spot.kind, Kind::Bench | Kind::Counter)
    });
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
fn the_keeper_walks_where_they_look_but_not_through_things() {
    let mut player = Player::new();
    let start = player.feet();
    // The sound of the first step comes after half a stride.
    player.walk_to(Vec3::new(2.4, 0.0, 0.4));
    assert!(player.1.contains("step"));
    assert!(player.feet().distance(Vec3::new(2.4, 0.0, 0.4)) < 0.15);
    assert!(player.feet().distance(start) > 3.0);

    // Straight ahead is the back wall.
    let ahead = |p: &Player| p.eyes(p.feet()) + Vec3::NEG_Z;
    let wall = ahead(&player);
    player.look_at(wall);
    player.0.ctx.input.press(KeyCode::KeyW);
    player.wait(4.0);
    let there = player.feet();
    assert!(there.z < -1.0 && there.z > -2.6, "{there}");
    player.0.ctx.input.release(KeyCode::KeyW);
    player.wait(0.5);
    assert!(player.feet().distance(there) < 0.05);

    // D goes to the right of where they look, and backwards is slower for nobody.
    player.0.ctx.input.press(KeyCode::KeyS);
    player.wait(0.5);
    player.0.ctx.input.release(KeyCode::KeyS);
    player.wait(0.5);
    let before = player.feet();
    assert!(before.z > there.z + 0.8, "{before}");
    player.0.ctx.input.press(KeyCode::KeyD);
    player.wait(0.3);
    player.0.ctx.input.release(KeyCode::KeyD);
    let moved = player.feet() - before;
    // They step over the edge of the rug there, which may push them aside a little.
    let right = Quat::from_rotation_y(player.0.ctx.camera.yaw) * Vec3::X;
    assert!(moved.dot(right) > 0.3, "{moved}");
    assert!(moved.reject_from(right).length() < 0.06, "{moved}");
}

#[test]
fn a_list_frees_the_mouse_and_the_menu_too() {
    let mut player = Player::new();
    let is_caught = |p: &Player| p.0.ctx.input.is_caught();
    assert!(is_caught(&player));
    let cabinet = player.find(What::Seeds);
    for key in [KeyCode::KeyE, KeyCode::KeyQ] {
        player.use_thing(cabinet);
        assert_eq!(player.shop().open, Some(Open::Seeds));
        // The last step ends, and the eyes come to rest.
        player.wait(1.0);
        assert!(!is_caught(&player));
        // Nobody walks or turns around while they read.
        let (feet, camera) = (player.feet(), player.0.ctx.camera);
        player.0.ctx.input.press(KeyCode::KeyS);
        player.0.ctx.input.mouse_motion((300.0, 0.0));
        player.wait(0.5);
        player.0.ctx.input.release(KeyCode::KeyS);
        assert_eq!((player.feet(), player.0.ctx.camera), (feet, camera));
        player.press(key);
        assert_eq!((player.shop().open, is_caught(&player)), (None, true));
    }
    player.0.ctx.open_menu();
    engine::headless::render_with_ui(&mut player.0, 64, 36).unwrap();
    player.step();
    assert!(!is_caught(&player));
}

#[test]
fn things_out_of_reach_stay_where_they_are() {
    let mut player = Player::new();
    let (cactus, _) = player.pots()[0];
    player.walk_to(Vec3::new(2.4, 0.0, 0.4));
    let there = player.place(cactus) + Vec3::Y * 0.1;
    player.look_at(there);
    assert_eq!(player.shop().hovered, None);
    player.press(KeyCode::KeyE);
    assert_eq!(player.shop().hands, Hands::Empty);

    // Whoever walks away while they work has done nothing.
    let soil = player.find(What::Soil);
    assert!(player.go_to(soil));
    player.press(KeyCode::KeyE);
    assert!(player.shop().plan.is_some());
    let far = Vec3::new(2.4, 0.0, 0.4);
    let start = player.0.world.get::<&Transform>(soil).unwrap().position;
    player
        .0
        .world
        .get::<&mut Transform>(player.shop().keeper)
        .unwrap()
        .position = far;
    assert!(far.distance(start) > 3.0);
    player.wait_for("the end", 2.0, Player::is_done);
    assert_eq!(player.shop().hands, Hands::Empty);
}

#[test]
fn the_settings_of_the_eyes_count() {
    let mut player = Player::new();
    let turned = |player: &mut Player| {
        let before = player.0.ctx.camera.yaw;
        player.0.ctx.input.mouse_motion((-100.0, 0.0));
        player.step();
        player.0.ctx.camera.yaw - before
    };
    let normal = turned(&mut player);
    assert!((normal - 100.0 * RADIANS).abs() < 1e-5);
    player.0.ctx.settings.set_number("Mouse speed", 200.0);
    assert!((turned(&mut player) - 2.0 * normal).abs() < 1e-5);

    let narrow = player.0.ctx.camera.fov_y;
    player.0.ctx.settings.set_number("Field of view", 110.0);
    player.step();
    assert!(player.0.ctx.camera.fov_y > narrow + 0.2);

    // The eyes stay level, unless the player wants to feel each step.
    for (choice, moves) in [("Off", false), ("On", true)] {
        player.0.ctx.settings.choose("Head movement", choice);
        let middle = player.eyes(player.feet()) + Vec3::X;
        player.look_at(middle);
        player.0.ctx.input.press(KeyCode::KeyW);
        let mut heights = Vec::new();
        for _ in 0..50 {
            player.step();
            heights.push(player.0.ctx.camera.position.y);
        }
        player.0.ctx.input.release(KeyCode::KeyW);
        let lowest = heights.iter().copied().fold(f32::MAX, f32::min);
        let highest = heights.iter().copied().fold(f32::MIN, f32::max);
        assert_eq!(highest - lowest > 0.03, moves, "{lowest} {highest}");
        player.walk_to(Vec3::new(-1.75, 0.0, -0.98));
    }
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
        if self.phase() == Phase::Morning {
            self.open();
        }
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
        if let Some(customer) = self.hopeless_customer(&self.in_shop()) {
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
        let pots = self.in_shop();
        let find = |wanted| pots.iter().find(|(_, pot)| fits(pot) == Some(wanted));
        find(Match::Good).or(find(Match::Poor)).map(|(pot, _)| *pot)
    }

    /// Anywhere but on the counter, because customers stand in front of that. What has to grow goes on a bench.
    fn put_down(&mut self) {
        let kind = |e| self.0.world.get::<&Spot>(e).unwrap().kind;
        let is_farmed = match self.shop().hands {
            Hands::Pot(pot) => self.pot(pot).is_farmed,
            _ => return,
        };
        let spots = free_spots(&self.0.world).into_iter().map(|(e, _)| e);
        let spots = spots.filter(|e| matches!(kind(*e), Kind::Bench | Kind::Shelf));
        let spot = spots.min_by_key(|e| (kind(*e) == Kind::Shelf) != is_farmed);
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
        self.end_page();
        self.open_orders();
        self.order_and_sleep();
    }

    /// Buys upgrades and seeds, and goes to bed.
    fn order_and_sleep(&mut self) {
        self.order();
        self.sleep();
    }

    fn order(&mut self) {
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
        assert!(self.pick(&Pick::Close));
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
        (day + 1, Phase::Morning)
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
            player.end_page();
            player.sleep();
            player.open_now();
        }
    }
    assert!(player.shop().books.money < 0);
    assert!(player.pick(&Pick::StartAgain));
    let shop = player.shop();
    assert_eq!((shop.books.day, shop.books.phase), (1, Phase::Morning));
    assert_eq!(shop.books.money, shop.data.rules.start_money);
}

#[test]
fn upgrades_appear_and_work() {
    let mut player = Player::with("evening");
    player.0.game.shop.as_mut().unwrap().books.money = 1000;
    player.end_page();
    player.open_orders();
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
    player.pick(&Pick::Close);
    player.sleep();
    player.open_now();

    // The new stand is in the way.
    let stand = Vec3::new(-2.4, 0.0, 1.15);
    assert!(!player.shop().paths.is_free(stand));
    let mut pots = player.pots();
    let (cactus, _) = pots.remove(0);
    player.use_thing(cactus);
    let lit = |light| {
        let mut all = player.0.world.query::<(Entity, &Spot)>();
        let spot = all
            .iter()
            .find(|(_, spot)| spot.light == light && spot.kind == Kind::Bench);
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
    let mut player = Player::morning(Mode::Classic);
    let money = player.shop().books.money;
    let mut lessons = Vec::new();
    // Does nothing but what the tutorial says.
    for _ in 0..600 {
        let lesson = player.shop().lesson();
        if lesson.is_some() && lessons.last() != lesson.as_ref() {
            lessons.extend(lesson);
        }
        if player.shop().books.phase == Phase::Summary {
            player.end_page();
        }
        let Some(advice) = player.shop().advice(&player.0.world) else {
            if lesson.is_none() {
                break;
            }
            // Until the evening there is nothing more to learn. Those who are left can go.
            let shop = player.0.game.shop.as_mut().unwrap();
            shop.books.is_closed = true;
            match shop.line.waiting(&player.0.world).first().copied() {
                Some(customer) => {
                    player.try_to_use(customer);
                    player.pick(&Pick::Decline);
                }
                None => player.wait(1.0),
            }
            continue;
        };
        assert!(!advice.text.is_empty());
        let shop = player.shop();
        if shop.open == Some(Open::Seeds) {
            assert!(player.pick(&Pick::Seed("moon_fern".into())));
        } else if shop.open == Some(Open::Price) {
            assert!(player.pick(&Pick::Price(1.0)));
        } else if shop.open == Some(Open::Sleep) {
            assert!(player.pick(&Pick::Sleep));
            player.wait(5.0);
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
    assert_eq!((books.day, books.phase), (2, Phase::Morning));
    assert!(books.money > money - 15 - 1, "the rent is paid");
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
    let pots = player.all_pots(|_, _| true).into_iter();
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
    player.end_page();
    player.open_orders();
    for id in ["sunny_stand_a", "sprinkler_bench", "pot"] {
        assert!(player.pick(&Pick::BuyUpgrade(id.into())), "{id}");
    }
    assert!(player.pick(&Pick::BuySeed("moon_fern".into())));
    player.pick(&Pick::Close);
    // The watering can always goes back to its place.
    player.press(KeyCode::KeyQ);
    assert_eq!(player.shop().hands, Hands::Empty);
    let spots = |p: &Player| p.0.world.query::<&Spot>().iter().count();
    let things = |p: &Player| p.0.world.query::<&ChildOf>().iter().count();
    let is_free = |p: &Player| p.shop().paths.is_free(Vec3::new(-2.4, 0.0, 1.15));
    let before = (all_pots(&player), spots(&player), things(&player));
    let mut books = player.shop().books.clone();
    assert!(!is_free(&player));

    let game = player.0.saved_game().unwrap();
    let mut again = Player::new();
    again.0.load_game(game.clone()).unwrap();
    again.wait(0.1);
    // Only the clock and the weather have gone on.
    assert!((again.shop().books.hour - books.hour - 0.005).abs() < 0.001);
    books.hour = again.shop().books.hour;
    assert_eq!(again.shop().books.sky.kind, books.sky.kind);
    books.sky.clone_from(&again.shop().books.sky);
    assert_eq!(again.shop().books, books);
    assert_eq!((all_pots(&again), spots(&again), things(&again)), before);
    assert!(!is_free(&again), "the new stand is not solid");
    // Saving that gives the same again.
    let now = |p: &Player| p.0.saved_game().unwrap();
    let mut third = Player::new();
    third.0.load_game(now(&again)).unwrap();
    assert_eq!(now(&third), now(&again));

    // The game goes on.
    again.sleep();
    again.play_day();
    assert_eq!(again.shop().books.day, 2);
    assert_ne!(again.shop().books.phase, Phase::Open);
}

/// The file comes from the version that still looked at the shop from above.
#[test]
fn a_shop_from_before_first_person_goes_on() {
    let text = include_str!("play/old_saves/view_from_above.ron");
    let mut player = Player::cosy();
    player
        .0
        .load_game(SavedGame::from_text(text).unwrap())
        .unwrap();
    // The keeper stands where they stood, and looks where they looked.
    let camera = player.0.ctx.camera;
    let there = Vec3::new(-1.334_869_7, 1.6, -1.796_707_3);
    assert!(camera.position.distance(there) < 0.01, "{camera:?}");
    let ahead = Quat::from_xyzw(0.0, 0.971_745_9, 0.0, 0.236_029_6) * Vec3::Z;
    let looks = Quat::from_rotation_y(camera.yaw) * Vec3::NEG_Z;
    assert!(ahead.distance(looks) < 0.01, "{ahead} {looks}");

    let books = &player.shop().books;
    assert_eq!((books.money, books.door.came), (30, 2));
    assert_eq!(player.ready_in_beds(), [3, 2]);
    assert_eq!(player.customers().len(), 2);
    player.play_day();
    assert!(player.shop().books.ledger.sold > 0);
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
        let by_plant = by_plant.then(a.is_farmed.cmp(&b.is_farmed));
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
    player.wait_for("three customers", 240.0, |p| {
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
fn cosy_days_go_by_the_clock_and_cost_nothing() {
    let mut player = Player::cosy();
    for day in 1..4 {
        let before = player.shop().books.money;
        player.play_day();
        println!("{}", player.report());
        let books = &player.shop().books;
        assert_eq!(books.day, day);
        assert!((9..24).contains(&books.door.came), "{}", books.door.came);
        assert!((20.0..21.5).contains(&books.hour), "{}", books.hour);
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
    for (entity, _) in player.farmed() {
        player.0.ctx.despawn(entity);
    }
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
        player.open();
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
    // Short days with many customers, so that a lot happens between two moments.
    let rules = &mut player.0.game.shop.as_mut().unwrap().data.rules.mode;
    (rules.hour_seconds, rules.customer_every) = (20.0, (18.0, 30.0));
    if player.3.uses_farm {
        // With all the plants on the shelves nobody would need a promise or a way to the roof.
        for (pot, _) in player.farmed() {
            player.0.ctx.despawn(pot);
        }
        player.wait(0.1);
    }
    player.interrupt_often(0.005, Interruption::Save);
    player.play_day();
    player.spend_evening();
    player.open();
    player.wait(30.0);
    println!("{} moments", player.2.moments.len());
    let (mut count, mut hands) = (0, 0);
    let uses_farm = player.3.uses_farm;
    let (mut rides, mut slips) = (0, 0);
    // A hundred of them, from the whole time.
    let moments = std::mem::take(&mut player.2.moments);
    let apart = (moments.len() / 100).max(1);
    for moment in moments.into_iter().step_by(apart) {
        count += 1;
        player.2.often = 0.0;
        rides += usize::from(moment.is_riding);
        slips += usize::from(!moment.books.slips.is_empty());
        player.0.load_game(moment.game).unwrap();
        let shop = player.shop();
        assert_eq!((&shop.books, &shop.hands), (&moment.books, &Hands::Empty));
        let sorted = |customers: Vec<Customer>| {
            let words = customers.iter().map(|one| format!("{one:?}"));
            words.collect::<BTreeSet<_>>()
        };
        assert_eq!(sorted(player.customers()), sorted(moment.customers));
        assert!(player.feet().distance(moment.keeper) < 0.3);
        let pots = player.all_pots(|_, _| true).into_iter();
        let mut pots: Vec<_> = pots.map(|(_, pot)| pot).collect();
        sort_pots(&mut pots);
        // Where it stands is not a part of what is in it.
        let contents = |pots: &[Pot]| -> Vec<_> {
            let pots = pots.iter().cloned();
            pots.map(|pot| Pot {
                light: Light::Half,
                rests: false,
                ..pot
            })
            .collect()
        };
        let (now, then) = (contents(&pots), contents(&moment.pots));
        assert_eq!(now.len(), then.len());
        for (now, then) in now.iter().zip(&then) {
            assert_eq!(now, then);
        }
        let mut held = player.0.world.query::<&Held>();
        hands += held.iter().count();
        drop(held);

        // Every pot has a place of its own, the can stands on the floor, and the game goes on.
        player.wait(0.1);
        let spots = |p: &Player| p.0.world.query::<&Spot>().iter().count();
        let standing = player.pots().len() + player.farmed().len();
        assert_eq!(free_spots(&player.0.world).len() + standing, spots(&player));
        assert_eq!(player.0.world.query::<&Held>().iter().count(), 0);
        let can = player.find(What::Can);
        let start = player.0.world.get::<&Start>(can).unwrap().0;
        assert_eq!(player.place(can), start.position);
        player.wait(1.0);
    }
    assert!(count >= 50, "only {count} moments");
    println!("{hands} with a pot in the hands, {rides} in the moving lift, {slips} with a promise");
    assert!(hands > 3, "only {hands} times with a pot in the hands");
    assert!(!uses_farm || rides > 3 && slips > 3, "{rides} {slips}");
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

/// Writes pictures of what the keeper sees into `target`. Run with `--ignored`.
#[test]
#[ignore = "only writes pictures"]
fn pictures_through_the_eyes() {
    let mut player = Player::cosy();
    let shoot = |player: &mut Player, name: &str| {
        // The first one only measures the text.
        for _ in 0..2 {
            let picture = engine::headless::render_with_ui(&mut player.0, 1280, 720).unwrap();
            let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target");
            picture.save(format!("{folder}/eyes_{name}.png")).unwrap();
        }
    };
    shoot(&mut player, "start");
    let look = |player: &mut Player, from: [f32; 2], at: [f32; 3]| {
        player.walk_to(Vec3::new(from[0], 0.0, from[1]));
        player.look_at(Vec3::from(at));
        player.wait(0.5);
    };
    for (name, from, at) in [
        ("shop", [-4.2, -0.9], [2.0, 1.0, 0.2]),
        ("shop_back", [3.9, 0.2], [-2.0, 1.1, -0.3]),
        ("ceiling", [0.0, -1.0], [0.3, 4.0, 0.2]),
        ("window", [2.6, 0.6], [2.8, 1.2, 6.0]),
        ("door", [2.6, -0.4], [3.05, 1.2, -2.6]),
        ("back", [-1.0, 0.9], [-1.4, 1.2, -2.3]),
        ("end", [-2.9, 0.6], [-5.2, 1.0, -0.4]),
    ] {
        look(&mut player, from, at);
        shoot(&mut player, name);
    }

    // A plant that came with the shop, near the lift.
    let near_lift = Vec3::new(0.0, 1.2, -2.3);
    let stock = player.farmed().into_iter().map(|(plant, _)| plant);
    let near = |plant: &Entity| (player.place(*plant).distance(near_lift) * 1000.0) as u32;
    let shown = stock.min_by_key(near).unwrap();
    assert!(player.go_to(shown));
    shoot(&mut player, "shelf");

    // Everything that can be in the hands, at rest and in the middle of the work.
    let middle = |player: &mut Player, thing: Entity, name: &str| {
        assert!(player.go_to(thing));
        shoot(player, &format!("{name}_before"));
        player.press(KeyCode::KeyE);
        let half = |p: &Player| {
            p.shop()
                .plan
                .as_ref()
                .is_none_or(|plan| plan.progress() > 0.45)
        };
        player.wait_for("the middle", 5.0, half);
        shoot(player, name);
        player.wait_for("the end", 5.0, Player::is_done);
        player.wait(0.5);
    };
    let (empty, _) = player.pots().pop().unwrap();
    *player.0.world.get::<&mut Pot>(empty).unwrap() = Pot::default();
    let soil = player.find(What::Soil);
    middle(&mut player, soil, "hand_scoop");
    middle(&mut player, empty, "hand_soil");
    let seeds = player.find(What::Seeds);
    player.use_thing(seeds);
    shoot(&mut player, "list");
    player.pick(&Pick::Seed("moon_fern".into()));
    middle(&mut player, empty, "hand_seed");
    let can = player.find(What::Can);
    middle(&mut player, can, "hand_take");
    middle(&mut player, empty, "hand_water");
    player.press(KeyCode::KeyQ);
    let (pot, _) = player.pots()[0];
    middle(&mut player, pot, "hand_pot");
    player.wait_for("customers", 200.0, |p| {
        p.shop().line.waiting(&p.0.world).len() >= 2
    });
    let first = player.shop().line.waiting(&player.0.world)[0];
    assert!(player.go_to(first));
    shoot(&mut player, "customer");
    player.press(KeyCode::KeyE);
    player.wait(0.2);
    shoot(&mut player, "sale");
}
