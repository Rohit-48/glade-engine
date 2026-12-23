//! Plays with the farm on the roof and with promises, and takes the time from the moment when somebody
//! asks for something.

use super::*;

/// Nobody should have to wait longer than this for help, in seconds.
const PROMISED: f32 = 20.0;
/// The same if the player has to go up to the roof and back.
const WITH_THE_LIFT: f32 = 45.0;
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
    /// The same with a way to the roof.
    longest_up: f32,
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
        let pots = self.in_shop();
        let ready = pots.iter().filter(|(_, pot)| pot.is_ready());
        let pots = ready.map(|(e, pot)| (pot.plant.clone(), place(*e), self.viewpoint(*e, 1.8)));
        format!(
            "the keeper is at {} with {:?}, looks at {:?}, {:?}, customers {customers:?}, pots {:?}, {:?}",
            self.feet(),
            shop.hands,
            shop.hovered.map(|thing| {
                let what = self.0.world.get::<&Usable>(thing).map(|usable| usable.what);
                (what.ok(), place(thing), shop.action(&self.0.world, thing))
            }),
            shop.cabin,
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
                now - start <= WITH_THE_LIFT,
                "no help for {:?}: {}",
                self.0.world.get::<&Customer>(next).map(|c| c.want.clone()),
                self.situation()
            );
            if let Some(how) = self.help(next) {
                let took = self.now() - start;
                let longest = match how {
                    "from the roof" => &mut self.3.longest_up,
                    _ => &mut self.3.longest,
                };
                *longest = longest.max(took);
                *self.3.helped.entry(how).or_default() += 1;
            }
            return;
        }
        if let Hands::Pot(_) = self.shop().hands {
            return self.put_down();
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
            self.put_down();
        }
        let shop = self.shop();
        let ready = |p: &Self, fits: Match| {
            let suits = |pot: &Pot| {
                let plant = p.shop().data.plant(pot.plant.as_deref()?)?;
                pot.is_ready().then(|| p.shop().data.suits(&wanted, plant))
            };
            p.in_shop()
                .into_iter()
                .find(|(_, pot)| suits(pot) == Some(fits))
        };
        let roof = shop
            .on_roof_for(&self.0.world, &wanted)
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
            _ if let Some((pot, _)) = similar => {
                self.sell_to(customer, pot);
                "with something similar"
            }
            (_, Some((_, id))) => {
                self.fetch_for(customer, &id);
                "from the roof"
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

    /// Takes away everything that came with the shop.
    fn clear_shelves(&mut self) {
        for (pot, _) in self.farmed() {
            self.0.ctx.despawn(pot);
        }
        self.wait(0.1);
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
        if self.harvest(|id| id == plant) {
            self.offer(customer);
        }
    }

    /// Cuts a plant that is ready on the roof. It is in the hands then.
    fn harvest(&mut self, wanted: impl Fn(&str) -> bool) -> bool {
        let plots = self.plots().into_iter();
        let ready = plots.filter(|(_, pot)| pot.is_ready());
        let mut ready = ready.filter(|(_, pot)| wanted(pot.plant.as_deref().unwrap()));
        let Some((plot, _)) = ready.next() else {
            return false;
        };
        self.try_to_use(plot);
        matches!(self.shop().hands, Hands::Pot(_))
    }

    /// How many plants are ready in each bed.
    pub fn ready_in_beds(&self) -> Vec<usize> {
        let sites = crate::farm::sites(&self.0.world).into_iter();
        let is_ready = |plot: &&Entity| self.pot(**plot).is_ready();
        let beds = sites.filter(|site| site.is_built);
        beds.map(|site| site.plots.iter().filter(is_ready).count())
            .collect()
    }

    /// Builds beds, sows what was promised and what there is the least of, waters, and brings a plant down.
    fn look_after_beds(&mut self) {
        // The evening may have come while they brought something down.
        self.put_down();
        self.press(KeyCode::KeyQ);
        let reserve = self.shop().data.rules.rent_on(self.shop().books.day + 1) + 15;
        while let Some(price) = self.shop().bed_price(&self.0.world)
            && self.shop().books.money >= price + reserve
        {
            let built = self.plots().len();
            let boards = self.find(What::Boards);
            self.use_thing(boards);
            self.wait(0.1);
            assert_eq!(self.plots().len(), built + 3);
        }
        let start = self.now();
        let is_too_long = |p: &Self| assert!(p.now() - start < 300.0, "{}", p.situation());
        while let Some((bare, _)) = self
            .plots()
            .into_iter()
            .find(|(_, pot)| pot.plant.is_none())
        {
            is_too_long(self);
            let plots = self.plots();
            let growing = |id: &str| {
                let same = |(_, pot): &&(Entity, Pot)| pot.plant.as_deref() == Some(id);
                plots.iter().filter(same).count()
            };
            let shop = self.shop();
            let mut promised = shop.books.slips.iter().map(|slip| slip.plant.clone());
            let promised = promised.find(|plant| growing(plant) == 0);
            let known = shop.data.plants_on(shop.books.day);
            let fewest = known.min_by_key(|plant| growing(&plant.id)).unwrap();
            let seed = promised.unwrap_or(fewest.id.clone());
            if self.is_upstairs() != is_up(self.place(bare)) {
                self.ride();
            }
            let seeds = self.find_here(What::Seeds);
            self.use_thing(seeds);
            if !self.pick(&Pick::Seed(seed)) {
                self.pick(&Pick::Close);
                break;
            }
            self.use_thing(bare);
        }
        loop {
            is_too_long(self);
            let mut dry = self.plots().into_iter();
            let is_dry = |pot: &Pot| pot.plant.is_some() && !pot.is_ready() && pot.water < 0.9;
            let Some((dry, _)) = dry.find(|(_, pot)| is_dry(pot)) else {
                break;
            };
            if !self.is_upstairs() {
                self.ride();
            }
            if !matches!(self.shop().hands, Hands::Can(_)) {
                let can = self.find_here(What::Can);
                self.use_thing(can);
            }
            self.use_thing(dry);
        }
        self.press(KeyCode::KeyQ);
        let shelves = free_spots(&self.0.world).into_iter();
        let is_shelf = |spot| self.0.world.get::<&Spot>(spot).unwrap().kind == Kind::Shelf;
        if shelves.filter(|(spot, _)| is_shelf(*spot)).count() > 3 && self.harvest(|_| true) {
            self.put_down();
        }
    }

    fn spend_evening_with_farm(&mut self) {
        if self.shop().books.phase == Phase::Lost {
            assert!(self.pick(&Pick::StartAgain));
            return self.wait(0.1);
        }
        self.end_page();
        self.look_after_beds();
        if !self.3.is_lazy {
            self.open_orders();
            self.order();
        }
        self.sleep();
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
        let up = habits.longest_up;
        assert!(up <= WITH_THE_LIFT, "{seed}: {up} s with the lift");
        habits
    };
    let threads: Vec<_> = (0..players)
        .map(|seed| std::thread::spawn(move || play(seed)))
        .collect();
    let (mut asked, mut longest, mut kept, mut lost) = (0, 0.0_f32, 0, 0);
    let mut longest_up = 0.0_f32;
    let (mut income, mut seconds) = (0, 0.0);
    let mut helped = std::collections::BTreeMap::<_, u32>::new();
    for thread in threads {
        let habits = thread.join().unwrap();
        asked += habits.asked.len();
        longest = longest.max(habits.longest);
        longest_up = longest_up.max(habits.longest_up);
        kept += habits.kept;
        lost += habits.lost;
        (income, seconds) = (income + habits.income, seconds + habits.seconds);
        for (how, count) in habits.helped {
            *helped.entry(how).or_default() += count;
        }
    }
    let days = players as u32 * days;
    println!(
        "{mode:?}, {}: {days} days, {asked} asked, longest help {longest:.1} s and {longest_up:.1} s with the lift, {helped:?}, {kept} promises kept, {lost} gave up; \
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
        player.clear_shelves();
        player.3.uses_farm = true;
        if how == "with something similar" {
            let slip = crate::farm::Slip {
                plant: "comet_lily".into(),
                ..Default::default()
            };
            books(&mut player).slips = vec![slip; 3];
        }
        player.walk_to(FAR_END);
        let start = player.now();
        assert_eq!(player.help(customer), Some(how));
        let seconds = player.now() - start;
        println!("{how}: {seconds:.1} s");
        assert!(
            seconds
                <= if how == "from the roof" {
                    WITH_THE_LIFT
                } else {
                    PROMISED
                }
        );
    }
}

#[test]
fn a_plant_is_cut_on_the_roof_and_sold_in_the_shop() {
    let (mut player, customer) = with_a_customer(Mode::Classic, "moon_fern");
    player.clear_shelves();
    let pots = player.pots().len();
    assert_eq!(player.ready_in_beds(), [3, 2]);
    let is_fern = |(_, pot): &(Entity, Pot)| pot.plant.as_deref() == Some("moon_fern");
    let (plot, _) = player.plots().into_iter().find(is_fern).unwrap();
    // Nobody loses their patience while the keeper is on the roof.
    let patience = |p: &Player| p.0.world.get::<&Customer>(customer).unwrap().patience;
    assert!(!player.is_upstairs());
    player.use_thing(plot);
    assert!(player.is_upstairs());
    player.wait(0.1);
    assert!(matches!(player.shop().hands, Hands::Pot(_)));
    assert_eq!(player.ready_in_beds(), [2, 2]);
    assert_eq!((player.pots().len(), player.farmed().len()), (pots, 1));
    assert_eq!(player.pot(plot).plant, None);
    assert!(player.pot(plot).soil);

    let before = patience(&player);
    player.wait(10.0);
    assert_eq!(patience(&player), before);
    player.ride();
    assert!(!player.is_upstairs());
    player.wait(0.1);
    assert!(patience(&player) < before);

    // It costs less than one from a pot, brings half the stars, and its pot is not the shop's.
    let (money, stars) = (player.shop().books.money, player.shop().books.stars);
    player.use_thing(customer);
    assert!(player.pick(&Pick::Price(1.0)));
    assert_eq!(player.shop().books.money, money + 8 + 1);
    assert!((player.shop().books.stars - stars - 0.05).abs() < 1e-4);
    player.wait_for("leaving", 20.0, |p| !p.0.world.contains(customer));
    assert_eq!((player.pots().len(), player.farmed().len()), (pots, 0));
}

#[test]
fn the_lift_only_goes_with_the_keeper_inside() {
    let mut player = Player::cosy();
    let button = player.find(What::Button);
    let cabin = player.place(button).with_y(0.0);
    let can = |p: &Player| p.shop().can_ride(&p.0.world);
    assert_eq!(can(&player), Err("Step in first"));
    // Whoever steps out again stays where they are.
    let (inside, front) = (Vec3::new(0.6, 0.0, -3.6), Vec3::new(0.72, 0.0, -2.27));
    player.walk_to(front);
    player.wait(0.7);
    player.walk_along(vec![inside]);
    assert_eq!(can(&player), Ok(()), "{} {cabin}", player.feet());
    player.look_at(player.eyes(front));
    player.0.game.shop.as_mut().unwrap().ride();
    player.step();
    assert_eq!(can(&player), Err("It is on its way"));
    player.walk_along(vec![front]);
    player.wait(2.0);
    assert!(!player.is_upstairs() && !player.shop().cabin.is_moving);
    assert_eq!(can(&player), Err("Step in first"));
    // Up and down, and out again each time.
    player.ride();
    assert!(player.is_upstairs());
    player.ride();
    assert!(!player.is_upstairs());
    for sound in ["door", "lift", "arrive"] {
        assert!(player.1.contains(sound), "{sound} in {:?}", player.1);
    }
}

#[test]
fn a_plant_from_the_roof_can_stand_in_the_shop() {
    let mut player = Player::cosy();
    let stock = player.farmed().len();
    assert!(player.harvest(|id| id == "star_cactus"));
    player.wait(0.1);
    let Hands::Pot(pot) = player.shop().hands else {
        panic!("no plant")
    };
    player.put_down();
    assert_eq!(player.shop().hands, Hands::Empty);
    assert!(!player.is_upstairs());
    let back = {
        let game = player.0.saved_game().unwrap();
        let mut back = Player::cosy();
        back.0.load_game(game).unwrap();
        back.wait(0.1);
        back
    };
    assert_eq!(back.farmed().len(), stock + 1);
    assert_eq!(back.ready_in_beds(), [3, 1]);
    // The compost takes it with its pot.
    player.use_thing(pot);
    let compost = player.find(What::Compost);
    player.use_thing(compost);
    player.wait(0.1);
    assert!(!player.0.world.contains(pot));
    assert_eq!(player.shop().hands, Hands::Empty);
}

/// Every small plant that stands in the shop is for sale, and its place stays empty then.
#[test]
fn the_plants_that_came_with_the_shop_can_be_sold() {
    let (mut player, customer) = with_a_customer(Mode::Cosy, "creeping_ivy");
    let stock = player.farmed();
    assert!(stock.len() > 40, "{}", stock.len());
    assert!(stock.iter().all(|(_, pot)| pot.is_ready() && pot.rests));
    let is_ivy = |(_, pot): &(Entity, Pot)| pot.plant.as_deref() == Some("creeping_ivy");
    let (ivy, _) = stock.iter().find(|one| is_ivy(one)).unwrap().clone();
    let place = player.place(ivy);
    let (money, free) = (player.shop().books.money, free_spots(&player.0.world).len());
    player.use_thing(ivy);
    player.use_thing(customer);
    assert!(player.pick(&Pick::Price(1.0)));
    // 60 % of 21, and a tenth as a tip.
    assert_eq!(player.shop().books.money, money + 13 + 2);
    player.wait_for("leaving", 20.0, |p| !p.0.world.contains(customer));
    let is_free = |p: &Player| {
        let mut free = free_spots(&p.0.world).into_iter();
        free.any(|(_, spot)| spot.distance(place) < 0.05)
    };
    assert_eq!(free_spots(&player.0.world).len(), free + 1);
    // It is still empty on the next day and in a saved game, and nothing else has gone.
    until_the_next_day(&mut player);
    assert!(is_free(&player));
    let game = player.0.saved_game().unwrap();
    let mut back = Player::cosy();
    back.0.load_game(game).unwrap();
    back.wait(0.1);
    assert!(is_free(&back));
    assert_eq!(back.farmed().len(), stock.len() - 1);
    // Something else can stand there, and needs no care as long as it does.
    let (cactus, _) = player.pots()[0];
    player.use_thing(cactus);
    let spot = free_spots(&player.0.world).into_iter();
    let spot = spot.min_by(|a, b| a.1.distance(place).total_cmp(&b.1.distance(place)));
    player.use_thing(spot.unwrap().0);
    let water = player.pot(cactus).water;
    player.wait(20.0);
    let pot = player.pot(cactus);
    assert!(pot.rests && pot.water == water, "{pot:?}");
}

/// Every plant can be taken from its place and put back, from the lowest shelf to the highest.
#[test]
fn every_place_can_be_reached() {
    let mut player = Player::cosy();
    books(&mut player).door.next = 1e6;
    let mut unseen = Vec::new();
    for (pot, _) in player.farmed() {
        let place = player.place(pot);
        if !player.go_to(pot) {
            unseen.push(format!("the plant at {place}"));
            continue;
        }
        player.use_thing(pot);
        let free = free_spots(&player.0.world).into_iter();
        let nearest = free.min_by(|a, b| a.1.distance(place).total_cmp(&b.1.distance(place)));
        let (spot, _) = nearest.unwrap();
        match player.go_to(spot) {
            true => player.use_thing(spot),
            false => {
                unseen.push(format!("the empty place at {place}"));
                player.0.ctx.despawn(pot);
                player.wait(0.1);
                player.press(KeyCode::KeyQ);
                player.0.game.shop.as_mut().unwrap().hands = Hands::Empty;
            }
        }
    }
    assert!(unseen.is_empty(), "{unseen:#?}");
}

fn until_the_next_day(player: &mut Player) {
    let shop = books(player);
    (shop.hour, shop.door.next) = (19.95, 1e6);
    player.wait_for("the evening", 40.0, |p| {
        matches!(p.phase(), Phase::Summary | Phase::Evening)
    });
    player.end_page();
    player.sleep();
}

#[test]
fn a_promise_brings_somebody_back_who_pays_more() {
    let (mut player, customer) = with_a_customer(Mode::Cosy, "creeping_ivy");
    player.clear_shelves();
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
    player.clear_shelves();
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
fn a_bed_is_built_sown_and_watered_by_hand() {
    let mut player = Player::new();
    let shop = books(&mut player);
    (shop.money, shop.door.next, shop.hour) = (45, 1e6, 8.0);
    let boards = player.find(What::Boards);
    player.use_thing(boards);
    player.wait(0.1);
    assert!(!player.0.world.contains(boards));
    assert_eq!(player.shop().books.money, 5);
    assert_eq!(player.plots().len(), 9);
    // The second one costs more than what is left.
    let boards = player.find(What::Boards);
    assert!(player.go_to(boards));
    let reason = player.shop().action(&player.0.world, boards);
    assert_eq!(reason, Err("You can't afford that yet".into()));

    books(&mut player).seeds.insert("star_cactus".into(), 1);
    let bare = |p: &Player| {
        let plots = p.plots().into_iter();
        let feet = p.feet();
        plots
            .filter(|(_, pot)| pot.plant.is_none())
            .map(|(plot, _)| plot)
            .min_by(|a, b| {
                p.place(*a)
                    .distance(feet)
                    .total_cmp(&p.place(*b).distance(feet))
            })
            .unwrap()
    };
    let seeds = player.find_here(What::Seeds);
    assert!(is_up(player.place(seeds)));
    player.use_thing(seeds);
    assert!(player.pick(&Pick::Seed("star_cactus".into())));
    let plot = bare(&player);
    player.use_thing(plot);
    assert_eq!(player.shop().hands, Hands::Empty);
    // Nothing grows without water, and nothing dies.
    player.wait(60.0);
    let pot = player.pot(plot);
    assert_eq!((pot.water, pot.growth, pot.wilt), (0.0, 0.0, 0.0));
    let can = player.find_here(What::Can);
    player.use_thing(can);
    player.use_thing(plot);
    assert!(player.pot(plot).water > 0.98);
    books(&mut player).hour = 8.0;
    player.wait(170.0);
    let growth = player.pot(plot).growth;
    assert!((growth - 0.5).abs() < 0.01, "{growth}");
    player.press(KeyCode::KeyQ);
    assert_eq!(player.phase(), Phase::Open);

    // All of it is still there in a saved game.
    let game = player.0.saved_game().unwrap();
    let mut back = Player::new();
    back.0.load_game(game).unwrap();
    back.wait(0.1);
    assert!(back.is_upstairs());
    assert_eq!((back.plots().len(), back.ready_in_beds().len()), (9, 3));
    assert_eq!(back.shop().bed_price(&back.0.world), Some(60));
}

#[test]
fn a_shop_from_before_the_farm_gets_one() {
    let mut player = Player::cosy();
    for (_, plot) in player.0.world.query_mut::<(&Plot, &mut Pot)>() {
        *plot = Pot::default();
    }
    books(&mut player).beds.clear();
    let game = player.0.saved_game().unwrap();
    let mut again = Player::cosy();
    again.0.load_game(game).unwrap();
    again.wait(0.1);
    assert_eq!(again.ready_in_beds(), [3, 2]);
}

/// These come from the version whose farm was a list, one in the middle of a day with a plant in the small lift
/// and one on the counter, and one from the evening.
#[test]
fn shops_from_before_the_walk_on_the_roof_go_on() {
    let load = |text| {
        let mut player = Player::cosy();
        let game = SavedGame::from_text(text).unwrap();
        player.0.load_game(game).unwrap();
        player.wait(0.1);
        player
    };
    let mut player = load(include_str!("old_saves/roof_menu_day.ron"));
    let books = player.shop().books.clone();
    assert_eq!((books.day, books.phase, books.money), (4, Phase::Open, 136));
    assert_eq!(player.plots().len(), 15);
    assert_eq!(player.ready_in_beds().iter().sum::<usize>(), 1 + 3 + 3 + 2);
    assert_eq!(player.pots().len(), 13);
    // The two from the roof, and what came with the shop is on the shelves now.
    let fresh = Player::cosy().farmed().len();
    assert_eq!(player.farmed().len(), fresh + 2);
    let places: Vec<_> = {
        let mut spots = player.0.world.query::<(&Spot, &Transform)>();
        spots.iter().map(|(_, place)| place.position).collect()
    };
    let (own, farmed) = (player.pots(), player.farmed());
    for (pot, _) in own.iter().chain(&farmed) {
        let place = player.place(*pot);
        assert!(
            places.iter().any(|spot| spot.distance(place) < 0.05),
            "{place}"
        );
    }
    player.play_day();
    assert!(player.shop().books.ledger.sold > 0);

    let mut player = load(include_str!("old_saves/roof_menu_evening.ron"));
    let books = player.shop().books.clone();
    assert_eq!(
        (books.day, books.phase, books.money),
        (3, Phase::Evening, 155)
    );
    assert_eq!((player.plots().len(), books.slips.len()), (12, 2));
    assert_eq!(player.pots().len(), 8);
    player.open_orders();
    player.order_and_sleep();
    player.play_day();
    assert_eq!(player.shop().books.day, 4);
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

/// Writes pictures of the way to the roof into `target`. Run with `--ignored`.
#[test]
#[ignore = "only writes pictures"]
fn pictures_of_the_roof() {
    let mut player = Player::cosy();
    player.press(KeyCode::KeyT);
    let shoot = |player: &mut Player, name: &str, at: [f32; 3]| {
        player.look_at(Vec3::from(at));
        player.wait(0.5);
        for _ in 0..2 {
            let picture = engine::headless::render_with_ui(&mut player.0, 1280, 720).unwrap();
            let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target");
            picture.save(format!("{folder}/roof_{name}.png")).unwrap();
        }
    };
    player.walk_to(Vec3::new(1.6, 0.0, -1.2));
    shoot(&mut player, "wall", [0.6, 1.3, -3.2]);
    player.walk_to(Vec3::new(0.72, 0.0, -2.0));
    shoot(&mut player, "open", [0.72, 1.2, -3.6]);
    player.walk_along(vec![Vec3::new(0.6, 0.0, -3.6)]);
    let button = player.find(What::Button);
    let there = player.place(button) + Vec3::Y * 0.1;
    shoot(&mut player, "button", there.into());
    shoot(&mut player, "inside", [0.72, 1.4, 0.0]);
    player.look_at(there);
    player.press(KeyCode::KeyE);
    player.wait(3.0);
    shoot(&mut player, "ride", [0.72, 3.5, 0.0]);
    player.wait_for("the roof", 9.0, |p| {
        p.is_upstairs() && !p.shop().cabin.is_moving
    });
    player.wait(0.7);
    shoot(&mut player, "arrived", [0.72, 4.9, 0.0]);
    player.walk_along(vec![Vec3::new(0.72, 3.5, -2.3)]);
    // A farm that somebody has looked after for a while.
    books(&mut player).money = 1000;
    for number in 0..3 {
        let boards = player.find(What::Boards);
        player.use_thing(boards);
        player.wait(0.1);
        let plants = ["comet_lily", "creeping_ivy", "ribbon_palm"];
        let bare = player
            .plots()
            .into_iter()
            .filter(|(_, pot)| pot.plant.is_none());
        for (n, (plot, _)) in bare.enumerate() {
            let mut pot = player.0.world.get::<&mut Pot>(plot).unwrap();
            pot.plant = Some(plants[number].into());
            (pot.growth, pot.water) = (1.0 - 0.3 * n as f32, 0.8);
        }
    }
    for (name, from, at) in [
        ("beds", [0.4, -1.8], [-3.0, 3.9, -3.9]),
        ("back", [-2.4, -4.1], [2.5, 4.3, -2.6]),
        ("boards", [1.6, -2.2], [3.45, 3.7, -3.3]),
        ("table", [2.0, -2.35], [2.9, 4.2, -1.5]),
        ("street", [1.8, -1.9], [1.0, 3.4, 9.0]),
        ("behind", [1.2, -5.2], [-3.0, 4.6, -20.0]),
        ("bed", [-1.98, -2.45], [-1.98, 3.9, -3.3]),
    ] {
        player.walk_to(Vec3::new(from[0], 3.5, from[1]));
        shoot(&mut player, name, at);
    }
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
    let is_ready = |p: &Player| p.plots().iter().any(|(_, pot)| pot.is_ready());
    player.wait_for("a plant on the roof", 300.0, is_ready);
    assert!(player.harvest(|_| true));
    player.wait(0.5);
    shoot(&mut player, "harvest");

    let mut player = Player::with("evening");
    books(&mut player).money = 200;
    shoot(&mut player, "summary");
    player.end_page();
    player.open_orders();
    shoot(&mut player, "evening");
}
