//! Lets it rain on the shop.

use super::*;

fn weather(player: &mut Player, name: &str) {
    player.0.game.shop.as_mut().unwrap().set_weather(name);
}

fn water(player: &Player, pots: &[(Entity, Pot)]) -> Vec<f32> {
    let water = |(pot, _): &(Entity, Pot)| player.pot(*pot).water;
    pots.iter().map(water).collect()
}

#[test]
fn rain_waters_the_roof_and_not_the_shop() {
    let mut player = Player::cosy();
    let (plots, pots) = (player.plots(), player.pots());
    assert!(!plots.is_empty() && !pots.is_empty());
    for (pot, _) in plots.iter().chain(&pots) {
        player.0.world.get::<&mut Pot>(*pot).unwrap().water = 0.0;
    }
    weather(&mut player, "Cloudy");
    player.wait(5.0);
    assert!(water(&player, &plots).iter().all(|water| *water == 0.0));

    weather(&mut player, "Rain");
    player.wait(10.0);
    let some = water(&player, &plots);
    assert!(some.iter().all(|water| (0.1..0.5).contains(water)));
    assert!(water(&player, &pots).iter().all(|water| *water == 0.0));
    player.wait(60.0);
    let full = water(&player, &plots);
    assert!(full.iter().all(|water| (0.95..=1.0).contains(water)));
}

#[test]
fn whoever_wants_only_sun_gets_it() {
    let mut player = Player::cosy();
    weather(&mut player, "Rain");
    player.wait(0.1);
    assert_eq!(player.0.ctx.weather.rain, 1.0);
    let taste = |player: &mut Player, clouds, strength| {
        player.0.game.shop.as_mut().unwrap().taste = Taste::chosen(clouds, strength);
        player.wait(0.1);
        player.0.ctx.weather
    };
    let gentle = taste(&mut player, "With shadows", "Gentle");
    assert_eq!(gentle.rain, 0.5);
    assert!(!gentle.no_clouds && !gentle.no_cloud_shadows);
    let sunny = taste(&mut player, "None", "Always sunny");
    assert_eq!((sunny.rain, sunny.clouds, sunny.wind), (0.0, 0.0, 0.0));
    assert!(sunny.no_clouds);
}

/// Writes pictures of every weather into `target`. Run with `--ignored`.
#[test]
#[ignore = "only writes pictures"]
fn pictures_of_every_weather() {
    let mut player = Player::cosy();
    let views = [
        ("window", [0.4, -0.7], [-1.5, 2.2, 5.0]),
        ("room", [-4.0, -0.75], [2.0, 1.25, 0.1]),
        ("beds", [0.4, -1.8], [-3.0, 3.9, -3.9]),
        ("street", [1.8, -1.9], [1.0, 4.4, 9.0]),
        ("behind", [1.2, -5.2], [-3.0, 5.0, -20.0]),
    ];
    for (view, from, at) in views {
        if view == "beds" {
            player.ride();
        }
        let up = if player.is_upstairs() { 3.5 } else { 0.0 };
        player.walk_to(Vec3::new(from[0], up, from[1]));
        player.look_at(Vec3::from(at));
        player.0.ctx.random = Random::new(3);
        for (kind, hour) in [
            ("Sunny", 11.0),
            ("Cloudy", 11.0),
            ("Windy", 15.0),
            ("Rain", 13.0),
            ("Fog", 7.8),
            ("Sunny", 18.8),
            ("Rain", 21.5),
            ("Sunny", 21.5),
        ] {
            weather(&mut player, kind);
            let shop = player.0.game.shop.as_mut().unwrap();
            (shop.books.hour, shop.books.door.next) = (hour, 1e6);
            shop.books.phase = match hour {
                ..20.0 => Phase::Open,
                _ => Phase::Evening,
            };
            player.wait(if kind == "Rain" { 14.0 } else { 0.5 });
            for _ in 0..2 {
                let picture = engine::headless::render_with_ui(&mut player.0, 1280, 720).unwrap();
                let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target");
                let name = format!("{folder}/weather_{view}_{kind}_{}.png", hour as u32);
                picture.save(name).unwrap();
            }
        }
    }
}
