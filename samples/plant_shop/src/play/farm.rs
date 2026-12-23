//! Plays with the farm on the roof and with promises, and takes the time from the moment when somebody
//! asks for something.

use super::*;

/// Nobody should have to wait longer than this for help, in seconds.
const PROMISED: f32 = 20.0;
/// As far from the counter as the keeper can get.
const FAR_END: Vec3 = Vec3::new(-4.4, 0.0, -1.0);

/// What a player does, and what they have seen.
#[derive(Default)]
pub struct Habits {
    pub uses_farm: bool,
    /// They don't grow anything in pots.
    is_lazy: bool,
    steps: u64,
    /// Everybody who has asked for something.
    asked: BTreeSet<Entity>,
    /// Those for whom there was no way to help when they asked.
    helpless: Vec<String>,
    /// How often each kind of help was given.
    helped: std::collections::BTreeMap<&'static str, u32>,
    /// Who the player turned to, and when.
    turned_to: Option<(Entity, f32)>,
    /// Seconds from then until they had what they wanted, with every failed attempt.
    longest: f32,
    kept: u32,
    lost: u32,
    /// What all days brought, in money and in seconds.
    income: i32,
    seconds: f32,
}

impl Player {
    fn with_farm(mode: Mode, seed: u64, is_lazy: bool) -> Self {
        let mut player = match mode {
            Mode::Cosy => Self::cosy(),
            Mode::Classic => Self::new(),
        };
        player.0.ctx.random = Random::new(seed);
        (player.3.uses_farm, player.3.is_lazy) = (true, is_lazy);
        player
    }

    /// Looks at everybody who has just asked for something.
    pub fn watch(&mut self) {
        if !self.3.uses_farm {
            return;
        }
        self.3.steps += 1;
        let shop = self.0.game.shop.as_ref().unwrap();
        let world = &self.0.world;
        let asking = match shop.data.rules.mode.any_order {
            true => shop.line.waiting(world),
            false => shop.line.first(world).into_iter().collect(),
        };
        for entity in asking {
            if self.3.asked.insert(entity) {
                let customer = world.get::<&Customer>(entity).unwrap();
                if !shop.can_be_helped(world, &customer) {
                    let words = format!("day {}: {:?}", shop.books.day, customer.want);
                    self.3.helpless.push(words);
                }
            }
        }
    }

    /// What to know about an attempt that doesn't work.
    fn situation(&self) -> String {
        let shop = self.shop();
        let place = |entity| self.0.world.get::<&Transform>(entity).unwrap().position;
        let mut customers = self.0.world.query::<(Entity, &Customer)>();
        let customers = customers.iter().map(|(e, _)| place(e)).collect::<Vec<_>>();
        let pots = self.pots();
        let ready = pots.iter().filter(|(_, pot)| pot.is_ready());
        let pots = ready.map(|(e, pot)| (pot.plant.clone(), place(*e), self.viewpoint(*e)));
        format!(
            "the keeper is at {} with {:?}, the lift is {:?}, customers {customers:?}, pots {:?}, {:?}",
            self.feet(),
            shop.hands,
            shop.books.lift,
            pots.collect::<Vec<_>>(),
            shop.books.owned,
        )
    }

    /// The time since the start, in seconds.
    fn now(&self) -> f32 {
        self.3.steps as f32 / 60.0
    }

    pub fn turn_with_farm(&mut self) {
        let world = &self.0.world;
        let next = match self.shop().data.rules.mode.any_order {
            true => self.shop().line.waiting(world).first().copied(),
            false => self.shop().line.first(world),
        };
        if let Some(next) = next {
            let now = self.now();
            let (_, start) = match self.3.turned_to {
                Some(turned) if turned.0 == next => turned,
                _ => *self.3.turned_to.insert((next, now)),
            };
            assert!(
                now - start <= PROMISED,
                "no help for {:?}: {}",
                self.0.world.get::<&Customer>(next).map(|c| c.want.clone()),
                self.situation()
            );
            if let Some(how) = self.help(next) {
                self.3.longest = self.3.longest.max(self.now() - start);
                *self.3.helped.entry(how).or_default() += 1;
            }
            return;
        }
        if let Hands::Pot(_) = self.shop().hands {
            return self.free_hands();
        }
        match self.3.is_lazy {
            true => self.wait(0.5),
            false => self.turn(),
        }
    }

    /// Does whatever is best for a customer. None if they have left in the meantime.
    fn help(&mut self, customer: Entity) -> Option<&'static str> {
        let want = |p: &Self| {
            let customer = p.0.world.get::<&Customer>(customer).ok()?;
            customer.place()?;
            Some((customer.want.clone(), customer.slip.is_some()))
        };
        let (wanted, has_slip) = want(self)?;
        if self.shop().hands == Hands::Empty && self.shop().books.lift.is_some() {
            // Something from the roof is still in the lift, and nothing else can come down.
            self.take_from_lift();
        }
        if let Hands::Pot(pot) = self.shop().hands {
            // What they hold may be just right.
            let pot = self.pot(pot);
            let plant = pot
                .plant
                .as_deref()
                .and_then(|id| self.shop().data.plant(id));
            let suits = plant.map(|plant| self.shop().data.suits(&wanted, plant));
            if pot.is_ready() && suits.is_some_and(|suits| suits != Match::No) {
                self.offer(customer);
                return want(self).is_none().then_some("at the second try");
            }
            self.free_hands();
        }
        let shop = self.shop();
        let ready = |p: &Self, fits: Match| {
            let suits = |pot: &Pot| {
                let plant = p.shop().data.plant(pot.plant.as_deref()?)?;
                pot.is_ready().then(|| p.shop().data.suits(&wanted, plant))
            };
            p.pots()
                .into_iter()
                .find(|(_, pot)| suits(pot) == Some(fits))
        };
        let roof = shop
            .on_roof_for(&wanted)
            .first()
            .map(|(m, plant)| (*m, plant.id.clone()));
        let can_promise = !has_slip && shop.has_free_slip();
        let similar = ready(self, Match::Poor);
        let how = match (ready(self, Match::Good), roof) {
            (Some((pot, _)), _) => {
                self.sell_to(customer, pot);
                "from a pot"
            }
            (_, Some((Match::Good, id))) => {
                self.fetch_for(customer, &id);
                "from the roof"
            }
            _ if can_promise => {
                self.talk(customer, &Pick::Promise);
                "with a promise"
            }
            (_, Some((_, id))) => {
                self.fetch_for(customer, &id);
                "with something similar"
            }
            _ if let Some((pot, _)) = similar => {
                self.sell_to(customer, pot);
                "with something similar"
            }
            _ if has_slip => {
                self.talk(customer, &Pick::Promise);
                "later"
            }
            _ => {
                // Somebody else got it. They stay until something is ready.
                self.wait(0.5);
                return None;
            }
        };
        // They may have moved up just when they were clicked, so it can take another try.
        let is_gone = want(self).is_none();
        self.3.kept += u32::from(is_gone && has_slip && how != "later");
        is_gone.then_some(how)
    }

    /// Puts a pot down, or sends it back to where it has just come from.
    fn free_hands(&mut self) {
        if self.shop().just_fetched(&self.0.world).is_some() {
            let lift = self.find(What::Lift);
            return self.try_to_use(lift);
        }
        self.put_down();
    }

    fn sell_to(&mut self, customer: Entity, pot: Entity) {
        self.press(KeyCode::KeyQ);
        self.try_to_use(pot);
        self.offer(customer);
    }

    fn offer(&mut self, customer: Entity) {
        self.try_to_use(customer);
        for price in [1.0, 0.8] {
            self.pick(&Pick::Price(price));
        }
        self.pick(&Pick::Close);
    }

    fn talk(&mut self, customer: Entity, pick: &Pick) {
        self.try_to_use(customer);
        self.pick(pick);
    }

    fn fetch_for(&mut self, customer: Entity, plant: &str) {
        self.press(KeyCode::KeyQ);
        self.talk(customer, &Pick::Fetch(plant.into()));
        self.take_from_lift();
        self.offer(customer);
    }

    /// Buys beds, and lets them grow what was promised.
    fn look_after_beds(&mut self) {
        self.pick(&Pick::Beds);
        let shop = self.shop();
        let reserve = shop.data.rules.rent_on(shop.books.day + 1) + 15;
        if shop
            .bed_price()
            .is_some_and(|price| shop.books.money >= price + reserve)
        {
            assert!(self.pick(&Pick::BuyBed));
            let known: Vec<_> = self.shop().data.plants_on(self.shop().books.day).collect();
            let index = self.shop().books.beds.len() - 1;
            let plant = known[index % known.len()].id.clone();
            assert!(self.pick(&Pick::Grow(index, plant)));
        }
        for slip in self.shop().books.slips.clone() {
            let grows = |p: &Self| {
                p.shop()
                    .books
                    .beds
                    .iter()
                    .any(|bed| bed.plant == slip.plant)
            };
            if !grows(self) {
                let index = self.shop().books.beds.len() - 1;
                assert!(self.pick(&Pick::Bed(index)));
                assert!(self.pick(&Pick::Grow(index, slip.plant)));
            }
        }
        assert!(self.pick(&Pick::Shop));
    }

    fn spend_evening_with_farm(&mut self) {
        if self.shop().books.phase == Phase::Lost {
            assert!(self.pick(&Pick::StartAgain));
            return self.wait(0.1);
        }
        self.end_page();
        self.open_orders();
        self.look_after_beds();
        match self.3.is_lazy {
            true => {
                self.pick(&Pick::Close);
                self.sleep();
            }
            false => self.order_and_sleep(),
        }
    }

    /// Waits next to the lift until the plant is down, and takes it.
    fn take_from_lift(&mut self) {
        let lift = self.find(What::Lift);
        if self.shop().books.lift.is_some() && self.go_to(lift) {
            self.wait_for("the lift", 15.0, |p| !p.shop().is_lift_moving());
            self.press(KeyCode::KeyE);
        }
    }
}

/// Many days, played by several players at the same time. Prints what they did.
fn play_days(mode: Mode, is_lazy: bool, players: u64, days: u32) {
    let play = move |seed| {
        let mut player = Player::with_farm(mode, seed, is_lazy);
        for _ in 0..days {
            player.play_day();
            let books = player.shop().books.clone();
            player.3.lost += books.ledger.lost;
            player.3.income += books.ledger.income + books.ledger.tips;
            player.3.seconds += books.time;
            player.spend_evening_with_farm();
        }
        let habits = std::mem::take(&mut player.3);
        assert!(habits.helpless.is_empty(), "{seed}: {:?}", habits.helpless);
        assert!(habits.longest <= PROMISED, "{seed}: {} s", habits.longest);
        habits
    };
    let threads: Vec<_> = (0..players)
        .map(|seed| std::thread::spawn(move || play(seed)))
        .collect();
    let (mut asked, mut longest, mut kept, mut lost) = (0, 0.0_f32, 0, 0);
    let (mut income, mut seconds) = (0, 0.0);
    let mut helped = std::collections::BTreeMap::<_, u32>::new();
    for thread in threads {
        let habits = thread.join().unwrap();
        asked += habits.asked.len();
        longest = longest.max(habits.longest);
        kept += habits.kept;
        lost += habits.lost;
        (income, seconds) = (income + habits.income, seconds + habits.seconds);
        for (how, count) in habits.helped {
            *helped.entry(how).or_default() += count;
        }
    }
    let days = players as u32 * days;
    println!(
        "{mode:?}, {}: {days} days, {asked} asked, longest help {longest:.1} s, {helped:?}, {kept} promises kept, {lost} gave up; \
         a day has {:.0} s and brings {}",
        if is_lazy {
            "farm only"
        } else {
            "pots and farm"
        },
        seconds / days as f32,
        income / days as i32,
    );
}

#[test]
fn everybody_can_be_helped_in_a_cosy_shop_with_pots() {
    play_days(Mode::Cosy, false, 2, 5);
}

/// The same for much longer. Run with `--ignored`.
#[test]
#[ignore = "takes a minute"]
fn many_days_in_a_cosy_shop_with_pots() {
    play_days(Mode::Cosy, false, 8, 7);
}

#[test]
fn everybody_can_be_helped_in_a_cosy_shop_with_the_farm_alone() {
    play_days(Mode::Cosy, true, 2, 5);
}

/// The same for much longer. Run with `--ignored`.
#[test]
#[ignore = "takes a minute"]
fn many_days_in_a_cosy_shop_with_the_farm_alone() {
    play_days(Mode::Cosy, true, 8, 7);
}

#[test]
fn everybody_can_be_helped_in_a_classic_shop_with_pots() {
    play_days(Mode::Classic, false, 2, 10);
}

/// The same for much longer. Run with `--ignored`.
#[test]
#[ignore = "takes a minute"]
fn many_days_in_a_classic_shop_with_pots() {
    play_days(Mode::Classic, false, 5, 40);
}

#[test]
fn everybody_can_be_helped_in_a_classic_shop_with_the_farm_alone() {
    play_days(Mode::Classic, true, 2, 10);
}

/// The same for much longer. Run with `--ignored`.
#[test]
#[ignore = "takes a minute"]
fn many_days_in_a_classic_shop_with_the_farm_alone() {
    play_days(Mode::Classic, true, 5, 40);
}

/// Somebody waits at the counter and wants a plant, and nobody else comes.
fn with_a_customer(mode: Mode, plant: &str) -> (Player, Entity) {
    let mut player = match mode {
        Mode::Cosy => Player::cosy(),
        Mode::Classic => Player::new(),
    };
    player.wait_for("a customer", 60.0, |p| {
        p.shop().line.first(&p.0.world).is_some()
    });
    let shop = books(&mut player);
    // Every plant is known by then, and there is enough for the rent.
    (shop.door.next, shop.day, shop.money) = (1e6, 3, 500);
    let customer = player.shop().line.first(&player.0.world).unwrap();
    let mut one = player.0.world.get::<&mut Customer>(customer).unwrap();
    (one.want, one.pays) = (Want::Plant(plant.into()), 1.1);
    drop(one);
    (player, customer)
}

fn books(player: &mut Player) -> &mut Books {
    &mut player.0.game.shop.as_mut().unwrap().books
}

/// The longest ways there are: from the far end of the shop to the plant or the lift, and to the counter.
#[test]
fn help_from_the_far_end_is_quick_enough() {
    for (how, plant) in [
        ("from a pot", "star_cactus"),
        ("from the roof", "moon_fern"),
        ("with a promise", "comet_lily"),
        ("with something similar", "ribbon_palm"),
    ] {
        let (mut player, customer) = with_a_customer(Mode::Cosy, plant);
        player.3.uses_farm = true;
        if how == "with something similar" {
            let slip = crate::farm::Slip {
                plant: "comet_lily".into(),
                ..Default::default()
            };
            books(&mut player).slips = vec![slip; 3];
            let (cactus, _) = player.pots()[0];
            *player.0.world.get::<&mut Pot>(cactus).unwrap() = Pot::default();
        }
        player.walk_to(FAR_END);
        let start = player.now();
        assert_eq!(player.help(customer), Some(how));
        let seconds = player.now() - start;
        println!("{how}: {seconds:.1} s");
        assert!(seconds <= PROMISED);
    }
}

#[test]
fn the_lift_brings_plants_and_takes_them_back() {
    let (mut player, customer) = with_a_customer(Mode::Classic, "moon_fern");
    let lift = player.find(What::Lift);
    let ready = |p: &Player| -> Vec<_> {
        let beds = p.shop().books.beds.iter();
        beds.map(|bed| bed.ready.len()).collect()
    };
    let pots = player.pots().len();
    assert_eq!(ready(&player), [3, 2]);
    player.use_thing(lift);
    assert_eq!(player.shop().open, Some(Open::Roof));
    assert!(player.pick(&Pick::Fetch("moon_fern".into())));
    // Nobody loses their patience while it is on its way.
    player.wait_for("the lift", 5.0, |p| p.shop().is_lift_moving());
    let patience = |p: &Player| p.0.world.get::<&Customer>(customer).unwrap().patience;
    let before = patience(&player);
    player.wait(1.5);
    assert!(player.shop().is_lift_moving());
    assert_eq!(patience(&player), before);
    player.take_from_lift();
    assert!(matches!(player.shop().hands, Hands::Pot(_)));
    player.wait(0.1);
    assert!(patience(&player) < before);
    assert_eq!(ready(&player), [2, 2]);

    // Up again, and then down a second time.
    player.use_thing(lift);
    assert_eq!(player.shop().hands, Hands::Empty);
    assert_eq!(ready(&player), [3, 2]);
    assert_eq!(player.pots().len(), pots);
    player.use_thing(customer);
    assert!(player.pick(&Pick::Fetch("moon_fern".into())));
    // It starts right away, wherever the keeper is.
    player.wait(0.1);
    assert!(player.shop().is_lift_moving());
    player.take_from_lift();

    // It costs less than one from a pot, brings half the stars, and its pot is not the shop's.
    let (money, stars) = (player.shop().books.money, player.shop().books.stars);
    player.wait(0.1);
    player.use_thing(customer);
    assert!(player.pick(&Pick::Price(1.0)));
    assert_eq!(player.shop().books.money, money + 8 + 1);
    assert!((player.shop().books.stars - stars - 0.05).abs() < 1e-4);
    player.wait_for("leaving", 20.0, |p| !p.0.world.contains(customer));
    assert_eq!(player.pots().len(), pots);
}

#[test]
fn a_plant_from_the_roof_can_stand_in_the_shop() {
    let mut player = Player::cosy();
    let lift = player.find(What::Lift);
    player.use_thing(lift);
    assert!(player.pick(&Pick::Fetch("star_cactus".into())));
    player.take_from_lift();
    player.wait(0.1);
    let Hands::Pot(pot) = player.shop().hands else {
        panic!("no plant")
    };
    // The workbench is full, but there is room on the counter.
    let (spot, _) = free_spots(&player.0.world)[0];
    player.use_thing(spot);
    assert_eq!(player.shop().hands, Hands::Empty);
    let back = {
        let game = player.0.saved_game().unwrap();
        let mut back = Player::cosy();
        back.0.load_game(game).unwrap();
        back.wait(0.1);
        back
    };
    let farmed = back.pots().into_iter().filter(|(_, pot)| pot.is_farmed);
    assert_eq!(farmed.count(), 1);
    assert_eq!(back.shop().books.beds[1].ready.len(), 1);
    // The compost takes it with its pot.
    player.use_thing(pot);
    let compost = player.find(What::Compost);
    player.use_thing(compost);
    player.wait(0.1);
    assert!(!player.0.world.contains(pot));
    assert_eq!(player.shop().hands, Hands::Empty);
}

#[test]
fn a_promise_brings_somebody_back_who_pays_more() {
    let (mut player, customer) = with_a_customer(Mode::Cosy, "creeping_ivy");
    let look = player
        .0
        .world
        .get::<&Customer>(customer)
        .unwrap()
        .look
        .clone();
    player.use_thing(customer);
    assert!(player.pick(&Pick::Promise));
    player.wait_for("leaving", 20.0, |p| !p.0.world.contains(customer));
    let slip = player.shop().books.slips[0].clone();
    assert_eq!(
        (slip.plant.as_str(), slip.until, slip.is_here),
        ("creeping_ivy", None, false)
    );
    // Nothing happens for as long as it takes.
    player.wait(60.0);
    assert!(player.customers().is_empty());
    assert_eq!(player.shop().slip_times(&player.0.world), [None]);

    let (fern, _) = player.pots()[1];
    let ivy = |growth| Pot {
        soil: true,
        plant: Some("creeping_ivy".into()),
        growth,
        water: 0.6,
        ..Default::default()
    };
    *player.0.world.get::<&mut Pot>(fern).unwrap() = ivy(0.5);
    let times = player.shop().slip_times(&player.0.world);
    assert!(times[0].is_some_and(|left| left >= 65.0), "{times:?}");
    *player.0.world.get::<&mut Pot>(fern).unwrap() = ivy(1.0);
    player.wait_for("the customer", 20.0, |p| {
        p.shop().line.first(&p.0.world).is_some()
    });
    let back = player.shop().line.first(&player.0.world).unwrap();
    let one = player.customers()[0].clone();
    assert_eq!((&one.look, one.slip), (&look, Some(slip.id)));
    let (money, came) = (player.shop().books.money, player.shop().books.door.came);
    // They can be asked to come again, without a new slip.
    player.use_thing(back);
    assert!(player.pick(&Pick::Promise));
    assert_eq!(player.shop().books.slips.len(), 1);
    player.wait_for("the customer", 40.0, |p| {
        p.shop()
            .line
            .first(&p.0.world)
            .is_some_and(|first| first != back)
    });
    let back = player.shop().line.first(&player.0.world).unwrap();
    player.use_thing(fern);
    player.use_thing(back);
    assert!(player.pick(&Pick::Price(1.0)));
    // 21, a fifth more for the promise, and a tenth as a tip.
    assert_eq!(player.shop().books.money, money + 25 + 3);
    player.wait(0.1);
    assert!(player.shop().books.slips.is_empty());
    assert_eq!(player.shop().books.door.came, came);
}

#[test]
fn a_promise_in_a_classic_shop_runs_out_the_next_evening() {
    let (mut player, customer) = with_a_customer(Mode::Classic, "comet_lily");
    player.use_thing(customer);
    assert!(player.pick(&Pick::Promise));
    books(&mut player).stars = 2.0;
    for (day, slips, broken) in [(3, 1, 0), (4, 0, 1)] {
        // The clock is nearly at the end, and nobody else comes in.
        let shop = books(&mut player);
        (shop.hour, shop.door.next) = (19.95, 1e6);
        player.wait_for("the evening", 40.0, |p| {
            p.shop().books.phase == Phase::Summary
        });
        let shop = &player.shop().books;
        assert_eq!(
            (shop.day, shop.slips.len(), shop.ledger.broken),
            (day, slips, broken)
        );
        if day == 3 {
            assert_eq!(shop.stars, 2.0);
            player.end_page();
            player.sleep();
            player.open_now();
        }
    }
    assert!((player.shop().books.stars - 1.9).abs() < 1e-4);
}

#[test]
fn beds_can_be_bought_and_changed_in_the_evening() {
    let mut player = Player::with("evening");
    books(&mut player).money = 45;
    player.end_page();
    player.open_orders();
    assert_eq!(player.shop().books.liked_tomorrow.len(), 2);
    let liked = player.shop().books.liked_tomorrow.clone();
    assert!(player.pick(&Pick::Beds));
    assert!(player.pick(&Pick::BuyBed));
    assert!(player.pick(&Pick::Grow(2, "star_cactus".into())));
    // The finished ferns stay where they are.
    assert!(player.pick(&Pick::Bed(0)));
    assert!(player.pick(&Pick::Grow(0, "star_cactus".into())));
    let beds = &player.shop().books.beds;
    assert_eq!(
        (beds.len(), beds[0].ready.len(), beds[0].ready[0].as_str()),
        (3, 3, "moon_fern")
    );
    assert_eq!(player.shop().books.money, 5);
    // The second one costs more than what is left.
    assert!(!player.pick(&Pick::BuyBed));
    assert!(player.pick(&Pick::Shop));
    assert!(player.pick(&Pick::Close));
    player.sleep();
    player.open_now();
    assert_eq!(player.shop().books.liked, liked);
    // The new bed can be seen, and the plant in it comes in time.
    player.wait(0.1);
    let mut shown = player.0.world.query::<(&crate::BedPlace, &Hidden)>();
    assert_eq!(shown.iter().filter(|(_, hidden)| !hidden.0).count(), 3);
    drop(shown);
    player.wait(170.0);
    let growth = player.shop().books.beds[2].growth;
    assert!((growth - 0.5).abs() < 0.01, "{growth}");
}

#[test]
fn a_shop_from_before_the_farm_gets_one() {
    let mut player = Player::cosy();
    books(&mut player).beds.clear();
    player.wait(0.1);
    let game = player.0.saved_game().unwrap();
    let mut again = Player::cosy();
    again.0.load_game(game).unwrap();
    again.wait(0.1);
    let ready: Vec<_> = again
        .shop()
        .books
        .beds
        .iter()
        .map(|bed| bed.ready.len())
        .collect();
    assert_eq!(ready, [3, 2]);
}

/// The farm is no way around the game: it still takes some days to win.
#[test]
fn a_classic_shop_with_a_farm_is_not_won_too_early() {
    let mut player = Player::with_farm(Mode::Classic, 1, false);
    while player.shop().books.phase != Phase::Won {
        player.play_day();
        println!("{}", player.report());
        assert_ne!(player.shop().books.phase, Phase::Lost);
        assert!(player.shop().books.day < 15);
        if player.shop().books.phase != Phase::Won {
            player.spend_evening_with_farm();
        }
    }
    assert!(player.shop().books.day >= 4, "it is too easy");
}

#[test]
fn focus_changes_change_nothing_with_a_farm() {
    let play = |often| {
        let mut player = Player::with_farm(Mode::Cosy, 3, false);
        player.interrupt_often(often, Interruption::Rest);
        for _ in 0..2 {
            player.play_day();
            player.spend_evening_with_farm();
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

#[test]
fn nothing_is_lost_whenever_a_cosy_shop_with_a_farm_was_saved() {
    load_many_moments(Player::with_farm(Mode::Cosy, 2, false));
}

#[test]
fn nothing_is_lost_whenever_a_classic_shop_with_a_farm_was_saved() {
    load_many_moments(Player::with_farm(Mode::Classic, 2, false));
}

/// Writes pictures of the lift and the slips into `target`. Run with `--ignored`.
#[test]
#[ignore = "only writes pictures"]
fn pictures_of_the_farm() {
    let mut player = Player::with_farm(Mode::Cosy, 4, false);
    for _ in 0..3 {
        player.play_day();
        player.spend_evening_with_farm();
    }
    let shoot = |player: &mut Player, name: &str| {
        let (width, height) = match name.contains("small") {
            true => (960, 540),
            false => (1920, 1080),
        };
        // The first one only measures the text.
        for _ in 0..2 {
            let picture = engine::headless::render_with_ui(&mut player.0, width, height).unwrap();
            let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target");
            picture.save(format!("{folder}/farm_{name}.png")).unwrap();
        }
    };
    player.open();
    let queue = |p: &Player| p.shop().line.waiting(&p.0.world);
    for _ in 0..2 {
        player.wait_for("a customer", 200.0, |p| !queue(p).is_empty());
        let first = queue(&player)[0];
        player.use_thing(first);
        player.pick(&Pick::Promise);
        player.wait(2.0);
    }
    player.wait_for("two customers", 300.0, |p| queue(p).len() >= 2);
    let first = queue(&player)[0];
    player.use_thing(first);
    shoot(&mut player, "talk");
    shoot(&mut player, "talk_small");
    player.pick(&Pick::Close);
    let lift = player.find(What::Lift);
    player.use_thing(lift);
    shoot(&mut player, "list");
    player.wait_for("a plant on the roof", 300.0, |p| {
        !p.shop().on_roof().is_empty()
    });
    let (plant, _) = player.shop().on_roof()[0];
    let plant = plant.id.clone();
    player.pick(&Pick::Fetch(plant));
    player.wait_for("the lift", 5.0, |p| p.shop().is_lift_moving());
    player.wait(1.75);
    shoot(&mut player, "lift");

    let mut player = Player::with("evening");
    books(&mut player).money = 200;
    shoot(&mut player, "summary");
    player.end_page();
    player.open_orders();
    shoot(&mut player, "evening");
    player.pick(&Pick::Beds);
    shoot(&mut player, "beds");
    player.pick(&Pick::Bed(0));
    shoot(&mut player, "bed");
}
