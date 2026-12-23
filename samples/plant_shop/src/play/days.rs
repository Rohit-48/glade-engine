//! Plays whole days, from the morning until the keeper sleeps.

use super::*;

fn books(player: &mut Player) -> &mut Books {
    &mut player.0.game.shop.as_mut().unwrap().books
}

/// Nobody comes any more, and the evening is there.
fn until_the_evening(player: &mut Player) {
    books(player).door.next = 1e6;
    let everybody = |p: &Player| p.0.world.query::<&Customer>().iter().count();
    if everybody(player) == 0 {
        books(player).hour = 19.99;
    }
    player.wait_for("the summary", 5.0, |p| p.phase() == Phase::Summary);
    player.end_page();
}

#[test]
fn a_day_from_the_morning_to_the_next() {
    let mut player = Player::morning(Mode::Cosy);
    let before = player.shop().books.clone();
    assert_eq!((before.phase, before.hour), (Phase::Morning, 7.5));
    // The clock waits, and so does everything else. But there is time to look after things.
    let (cactus, fern) = (player.pots()[0].0, player.pots()[1].0);
    let growth = player.pot(fern).growth;
    let grown = |p: &Player| p.plots().iter().map(|(_, pot)| pot.growth).sum::<f32>();
    let beds = grown(&player);
    player.wait(60.0);
    player.water(fern);
    player.press(KeyCode::KeyQ);
    let now = player.shop().books.clone();
    assert_eq!((now.hour, now.time, grown(&player)), (7.5, 0.0, beds));
    assert_eq!(player.pot(fern).growth, growth);
    assert!(player.customers().is_empty());
    // Nobody can sleep again right away.
    let bunk = player.find(What::Bunk);
    player.use_thing(bunk);
    assert_eq!(player.shop().open, None);

    let sign = player.find(What::Sign);
    let faces = |p: &Player| {
        let place = *p.0.world.get::<&Transform>(sign).unwrap();
        (place.rotation * Vec3::Z).z
    };
    assert!(faces(&player) > 0.99);
    player.open();
    player.wait(3.0);
    assert!(faces(&player) < -0.99, "the open side is in front");
    assert!((8.0..8.1).contains(&player.shop().books.hour));
    assert!(player.pot(fern).growth > growth);
    player.wait(60.0);
    let hour = player.shop().books.hour;
    assert!((9.0..9.1).contains(&hour), "{hour}");

    // Closing asks first, and can be undone.
    player.use_thing(sign);
    assert_eq!(player.shop().open, Some(Open::Sign));
    assert!(player.pick(&Pick::Close));
    assert!(player.shop().is_open());
    player.use_thing(sign);
    assert!(player.pick(&Pick::CloseShop));
    assert!(!player.shop().is_open());
    player.use_thing(sign);
    assert!(player.shop().is_open());

    // Whoever is in the queue at eight in the evening is still served, however long it takes.
    player.wait_for("a customer", 60.0, |p| {
        !p.shop().line.waiting(&p.0.world).is_empty()
    });
    let customer = player.shop().line.waiting(&player.0.world)[0];
    player.0.world.get::<&mut Customer>(customer).unwrap().want = Want::Plant("star_cactus".into());
    (books(&mut player).hour, books(&mut player).door.next) = (19.95, 1e6);
    player.wait(20.0);
    // Everybody else goes home without a plant.
    for other in player.shop().line.waiting(&player.0.world) {
        if other != customer {
            player.use_thing(other);
            player.pick(&Pick::Decline);
        }
    }
    assert_eq!(player.phase(), Phase::Open);
    assert!(!player.shop().is_open());
    for thing in [bunk, sign] {
        player.use_thing(thing);
        assert_eq!(player.shop().open, None);
    }
    player.use_thing(cactus);
    player.use_thing(customer);
    assert!(player.pick(&Pick::Price(0.8)));
    player.wait_for("the summary", 20.0, |p| p.phase() == Phase::Summary);
    player.end_page();

    // The evening goes on until midnight, and then the clock stands still.
    let hour = player.shop().books.hour;
    player.wait(60.0);
    assert!((player.shop().books.hour - hour - 1.0).abs() < 0.05);
    player.wait(240.0);
    assert_eq!(player.shop().books.hour, 24.0);
    assert_eq!(player.phase(), Phase::Evening);
    player.sleep();
    assert_eq!(player.shop().books.hour, 7.5);
    assert_eq!(player.shop().books.ledger.sold, 0);
    player.play_day();
}

/// Whoever stays up has the same plants in the morning as somebody who goes to bed at once.
#[test]
fn going_to_bed_early_or_late_makes_no_difference() {
    let night = |awake: f32| {
        let mut player = Player::cosy();
        // One has water, and one is dry.
        let pots = player.pots();
        let set = |n: usize, plant: &str, water: f32| {
            let mut pot = player.0.world.get::<&mut Pot>(pots[n].0).unwrap();
            *pot = Pot {
                soil: true,
                plant: Some(plant.into()),
                water,
                ..Default::default()
            };
        };
        set(1, "comet_lily", 0.6);
        set(2, "moon_fern", 0.05);
        until_the_evening(&mut player);
        player.wait(awake);
        player.sleep();
        let pots: Vec<_> = player.pots().into_iter().map(|(_, pot)| pot).collect();
        let beds: Vec<_> = player.plots().into_iter().map(|(_, pot)| pot).collect();
        (pots, beds)
    };
    let ((early, early_beds), (late, late_beds)) = (night(0.0), night(200.0));
    for (a, b) in early.iter().zip(&late) {
        assert_eq!(a.plant, b.plant);
        assert!((a.growth - b.growth).abs() < 0.02, "{a:?} {b:?}");
        assert!((a.water - b.water).abs() < 0.02, "{a:?} {b:?}");
    }
    for (a, b) in early_beds.iter().zip(&late_beds) {
        assert_eq!(a.plant, b.plant);
        assert!((a.growth - b.growth).abs() < 0.02, "{a:?} {b:?}");
    }
    assert!(early[1].growth > 0.9, "{:?}", early[1]);
    assert!(early[2].growth < 0.1, "a dry one waits: {:?}", early[2]);
}

#[test]
fn a_classic_shop_grows_nothing_at_night() {
    let mut player = Player::new();
    let (fern, before) = player.pots()[1].clone();
    until_the_evening(&mut player);
    player.sleep();
    assert!(player.pot(fern).growth - before.growth < 0.05);
}

/// Whoever leaves while the keeper falls asleep finds either the evening or the morning.
#[test]
fn a_game_saved_during_the_night_goes_on() {
    let mut player = Player::cosy();
    until_the_evening(&mut player);
    let bunk = player.find(What::Bunk);
    player.use_thing(bunk);
    assert!(player.pick(&Pick::Sleep));
    let mut found = BTreeSet::new();
    while player.shop().asleep.is_some() {
        let game = player.0.saved_game().unwrap();
        let mut again = Player::cosy();
        again.0.load_game(game).unwrap();
        again.wait(0.1);
        let books = &again.shop().books;
        found.insert((books.day, books.phase == Phase::Morning));
        assert_eq!(again.shop().asleep, None);
        match books.phase {
            Phase::Evening => again.sleep(),
            _ => again.open(),
        }
        player.wait(0.4);
    }
    assert_eq!(found, BTreeSet::from([(1, false), (2, true)]));
}

#[test]
fn the_length_of_a_day_can_be_chosen_in_a_cosy_shop() {
    for (mode, length, seconds) in [
        (Mode::Cosy, "Normal", 60.0),
        (Mode::Cosy, "Calm", 90.0),
        (Mode::Cosy, "Short", 40.2),
        (Mode::Classic, "Calm", 20.0),
    ] {
        let mut player = Player::morning(mode);
        player.0.ctx.settings.choose(crate::DAY_LENGTH, length);
        engine::headless::render_with_ui(&mut player.0, 64, 36).unwrap();
        let hour = player.shop().hour_seconds();
        assert!((hour - seconds).abs() < 0.01, "{mode:?} {length}: {hour}");
    }
    // Every choice has a number.
    let rules = crate::data::Data::load(Mode::Cosy).unwrap().rules;
    for length in crate::DAY_LENGTHS {
        assert!(rules.mode.day_lengths.contains_key(length), "{length}");
    }
}

fn load(text: &str) -> Player {
    let mut player = Player::cosy();
    let game = SavedGame::from_text(text).unwrap();
    player.0.load_game(game).unwrap();
    player
}

/// These files come from the version before there was a clock, one in the middle of a day, and one from the
/// evening, which was only a list then.
#[test]
fn shops_from_before_the_clock_go_on() {
    let mut player = load(include_str!("old_saves/first_person_day.ron"));
    let books = player.shop().books.clone();
    assert_eq!((books.day, books.phase, books.money), (2, Phase::Open, 16));
    // 70 seconds after opening.
    assert!((9.1..9.2).contains(&books.hour), "{}", books.hour);
    assert_eq!(player.customers().len(), 3);
    player.play_day();
    assert!(player.shop().books.ledger.sold > 0);

    let mut player = load(include_str!("old_saves/first_person_evening.ron"));
    let books = player.shop().books.clone();
    assert_eq!(
        (books.day, books.phase, books.hour),
        (1, Phase::Evening, 20.0)
    );
    assert_eq!((books.money, books.seeds["moon_fern"]), (64, 1));
    player.wait(0.1);
    player.open_orders();
    player.order_and_sleep();
    player.play_day();
    assert_eq!(player.shop().books.day, 2);
}

/// Writes a picture of every hour into `target`. Run with `--ignored`.
#[test]
#[ignore = "only writes pictures"]
fn pictures_of_every_hour() {
    let mut player = Player::cosy();
    let shoot = |player: &mut Player, name: &str| {
        for _ in 0..2 {
            let picture = engine::headless::render_with_ui(&mut player.0, 1280, 720).unwrap();
            let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target");
            picture.save(format!("{folder}/hour_{name}.png")).unwrap();
        }
    };
    for (view, from, at) in [
        ("shop", [-4.0, -0.75], [2.0, 1.25, 0.1]),
        ("window", [0.4, -0.7], [-1.5, 2.2, 5.0]),
    ] {
        player.walk_to(Vec3::new(from[0], 0.0, from[1]));
        player.look_at(Vec3::from(at));
        for half in 15..=48 {
            let hour = half as f32 / 2.0;
            if half > 17 && half < 34 && half % 4 != 0 {
                continue;
            }
            let books = books(&mut player);
            (books.hour, books.door.next) = (hour, 1e6);
            books.phase = match hour {
                ..8.0 => Phase::Morning,
                8.0..20.0 => Phase::Open,
                _ => Phase::Evening,
            };
            player.wait(1.0);
            shoot(&mut player, &format!("{view}_{half:02}"));
        }
        let books = books(&mut player);
        (books.hour, books.phase) = (12.0, Phase::Open);
    }
}

/// Writes pictures of the new things into `target`. Run with `--ignored`.
#[test]
#[ignore = "only writes pictures"]
fn pictures_of_a_day() {
    let mut player = Player::morning(Mode::Cosy);
    let shoot = |player: &mut Player, name: &str| {
        for _ in 0..2 {
            let picture = engine::headless::render_with_ui(&mut player.0, 1280, 720).unwrap();
            let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target");
            picture.save(format!("{folder}/day_{name}.png")).unwrap();
        }
    };
    player.press(KeyCode::KeyT);
    let sign = player.find(What::Sign);
    assert!(player.go_to(sign));
    shoot(&mut player, "1_sign_closed");
    player.press(KeyCode::KeyE);
    player.wait(2.0);
    shoot(&mut player, "2_sign_open");
    player.press(KeyCode::KeyE);
    player.wait(0.2);
    shoot(&mut player, "3_close_early");
    player.pick(&Pick::Close);
    player.walk_to(Vec3::new(1.5, 0.0, -0.9));
    player.look_at(Vec3::new(1.55, 1.9, -2.6));
    shoot(&mut player, "4_clock");
    until_the_evening(&mut player);
    books(&mut player).hour = 21.0;
    player.walk_to(Vec3::new(-3.4, 0.0, 0.6));
    player.look_at(Vec3::new(-4.9, 0.6, 0.9));
    shoot(&mut player, "5_bunk");
    player.open_orders();
    shoot(&mut player, "6_orders");
    player.pick(&Pick::Close);
    let bunk = player.find(What::Bunk);
    player.use_thing(bunk);
    player.wait(0.2);
    shoot(&mut player, "7_bedtime");
    player.pick(&Pick::Sleep);
    player.wait(0.8);
    shoot(&mut player, "8_falling_asleep");
    player.wait(1.0);
    shoot(&mut player, "9_night");
    player.wait_for("the morning", 8.0, |p| p.shop().asleep.is_none());
    player.wait(0.3);
    shoot(&mut player, "a_morning");
}
