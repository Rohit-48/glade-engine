//! Renders real frames, so these tests need a GPU.

use std::f32::consts::FRAC_PI_2;

use engine::{Runner, headless, image::RgbaImage, prelude::*};

use crate::{Shop, app, pots::Pot};

/// A shop that has just opened.
fn shop() -> Runner<Shop> {
    open(&["play"])
}

fn open(flags: &[&'static str]) -> Runner<Shop> {
    let mut game = app().headless(Shop::default(), flags).unwrap();
    let shop = game.game.shop.as_mut().unwrap();
    shop.open_shop(&mut game.ctx);
    game
}

fn shoot(game: &Runner<Shop>) -> RgbaImage {
    headless::render(game, 640, 360).unwrap()
}

/// How many pixels differ.
fn changed(a: &RgbaImage, b: &RgbaImage) -> usize {
    a.pixels().zip(b.pixels()).filter(|(a, b)| a != b).count()
}

fn brightness(picture: &RgbaImage) -> u64 {
    picture.pixels().map(|p| u64::from(p.0[1])).sum()
}

#[test]
fn every_part_of_the_look_shows() {
    let mut game = shop();
    // Along the shop: the window is on the right then, and the lamps are on the left.
    (game.ctx.camera.yaw, game.ctx.camera.pitch) = (-FRAC_PI_2, 0.0);
    for _ in 0..2 {
        game.step().unwrap();
    }
    let normal = shoot(&game);
    assert!(
        shoot(&game) == normal,
        "two pictures of the same moment differ"
    );

    // Ink is dark, so without it the picture gets brighter.
    let ink = game.ctx.style.get::<OutlineStyle>().clone();
    for (edges, creases) in [(0.0, ink.creases), (ink.edges, 0.0)] {
        let style = game.ctx.style.get_mut::<OutlineStyle>();
        (style.edges, style.creases) = (edges, creases);
        assert!(brightness(&shoot(&game)) > brightness(&normal));
    }
    *game.ctx.style.get_mut::<OutlineStyle>() = ink;

    let glass = game.ctx.style.get::<WindowStyle>().clone();
    let window = game.ctx.style.get_mut::<WindowStyle>();
    (window.edges, window.streaks) = (0.0, 0.0);
    let clear = shoot(&game);
    assert!(changed(&clear, &normal) > 1000);
    // The glass never hides the game: no pixel changes by more than a fifth.
    let largest = clear.pixels().zip(normal.pixels());
    let largest = largest.map(|(a, b)| a.0[1].abs_diff(b.0[1])).max();
    assert!(largest < Some(51), "{largest:?}");
    *game.ctx.style.get_mut::<WindowStyle>() = glass;

    for lamp in game.world.query_mut::<&mut Lamp>() {
        lamp.strength = 0.0;
    }
    let dark = shoot(&game);
    assert!(brightness(&dark) < brightness(&normal));
    // Each object has its own glow. Turning off one leaves the others on.
    // Only the lights in this room can be seen, not those on the roof or in the city.
    let is_here = |place: &Transform| place.position.y > 0.0 && place.position.y < 2.6;
    let glows = game
        .world
        .query_mut::<(&mut Glow, &Transform)>()
        .into_iter();
    let mut glows = glows.filter(|(glow, place)| !glow.vanishes && is_here(place));
    glows.next().unwrap().0.strength = 0.0;
    assert!(glows.next().is_some());
    let one_off = shoot(&game);
    for glow in game.world.query_mut::<&mut Glow>() {
        glow.strength = 0.0;
    }
    assert!(brightness(&one_off) < brightness(&dark));
    assert!(brightness(&shoot(&game)) < brightness(&one_off));
}

#[test]
fn people_move_and_the_ui_shows() {
    let mut game = shop();
    let empty = shoot(&game);
    for _ in 0..60 * 12 {
        game.step().unwrap();
    }
    let visited = shoot(&game);
    assert!(changed(&empty, &visited) > 200, "a customer came in");
    let with_ui = headless::render_with_ui(&mut game, 640, 360).unwrap();
    let covered = changed(&visited, &with_ui);
    assert!((2000..80_000).contains(&covered), "{covered}");
}

#[test]
fn the_menu_holds_the_game() {
    let mut game = open(&[]);
    let time = |game: &Runner<Shop>| game.game.shop.as_ref().unwrap().books.time;
    let with_menu = headless::render_with_ui(&mut game, 640, 360).unwrap();
    let before = time(&game);
    for _ in 0..60 {
        game.step().unwrap();
    }
    assert_eq!(time(&game), before);

    // The same with nothing on top.
    let mut game = shop();
    let without = headless::render_with_ui(&mut game, 640, 360).unwrap();
    assert!(changed(&with_menu, &without) > 5000);
    for _ in 0..60 {
        game.step().unwrap();
    }
    assert!(time(&game) > 0.9);
}

/// What the shop relies on when it marks things, shows wet soil, and puts plants away.
#[test]
fn objects_can_be_highlighted_tinted_and_hidden() {
    let mut game = shop();
    game.step().unwrap();
    let pots = game.world.query_mut::<(Entity, &Pot)>().into_iter();
    let pots: Vec<_> = pots.map(|(entity, _)| entity).collect();
    let normal = shoot(&game);
    let mut look = |change: &mut dyn FnMut(&mut World, Entity)| {
        for pot in &pots {
            change(&mut game.world, *pot);
        }
        shoot(&game)
    };
    let highlighted = look(&mut |world, pot| world.insert_one(pot, Highlight(true)).unwrap());
    let tinted = look(&mut |world, pot| {
        world
            .insert(pot, (Highlight(false), Tint(Color([0.2; 3]))))
            .unwrap();
    });
    let hidden =
        look(&mut |world, pot| world.insert(pot, (Tint::default(), Hidden(true))).unwrap());
    for picture in [&highlighted, &tinted, &hidden] {
        assert!(changed(&normal, picture) > 100);
    }
    assert!(brightness(&highlighted) > brightness(&normal));
    assert!(brightness(&tinted) < brightness(&normal));
    let back = look(&mut |world, pot| world.insert_one(pot, Hidden(false)).unwrap());
    assert!(back == normal);
}

#[test]
fn there_are_enough_plants_to_measure() {
    let mut plants = 0;
    shop()
        .edit_scene(|scene| {
            let is_plant = |name: &str| {
                let kinds = ["stock_", "rooted_", "grow_pot"];
                kinds.iter().any(|kind| name.starts_with(kind))
            };
            let objects = scene.objects.iter();
            plants = objects.filter(|o| is_plant(&o.name)).count();
        })
        .unwrap();
    assert!(plants >= 60, "{plants}");
}

/// Fewer pixels for the scene, but the words stay sharp.
#[test]
fn a_lower_resolution_shows_the_same_shop() {
    let mut game = shop();
    let full = shoot(&game);
    game.ctx.screen.resolution = 0.5;
    let half = shoot(&game);
    assert_eq!((half.width(), half.height()), (full.width(), full.height()));
    assert!(changed(&full, &half) > 500);
    // A little brighter, because the thinnest outlines get lost.
    let (a, b) = (brightness(&full), brightness(&half));
    assert!(a.abs_diff(b) < a / 25, "{a} {b}");
    game.ctx.screen.resolution = 1.0;
    assert!(shoot(&game) == full);
}
