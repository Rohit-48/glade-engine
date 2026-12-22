//! Renders real frames, so these tests need a GPU.

use engine::{Runner, headless, image::RgbaImage, prelude::*};

use crate::{PlantShop, app, keeper::Keeper};

fn shop() -> Runner<PlantShop> {
    app().headless(PlantShop::default(), &[]).unwrap()
}

fn shoot(game: &Runner<PlantShop>) -> RgbaImage {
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
    let mut glows = game.world.query_mut::<&mut Glow>().into_iter();
    glows.next().unwrap().strength = 0.0;
    assert!(glows.next().is_some());
    let one_off = shoot(&game);
    for glow in game.world.query_mut::<&mut Glow>() {
        glow.strength = 0.0;
    }
    assert!(brightness(&one_off) < brightness(&dark));
    assert!(brightness(&shoot(&game)) < brightness(&one_off));
}

#[test]
fn the_shopkeeper_works() {
    let mut game = shop();
    game.step().unwrap();
    let count = game.world.query_mut::<&Keeper>().into_iter().count();
    assert_eq!(count, 1);
    let before = shoot(&game);
    for _ in 0..45 {
        game.step().unwrap();
    }
    assert!(changed(&before, &shoot(&game)) > 20);
}

#[test]
fn there_are_enough_plants_to_measure() {
    let mut plants = 0;
    shop()
        .edit_scene(|scene| {
            let grown = |name: &str| {
                let name = name.split('.').next().unwrap();
                let (_, stage) = name.rsplit_once('_')?;
                stage.parse::<u32>().ok()
            };
            plants = scene
                .objects
                .iter()
                .filter(|o| grown(&o.name).is_some())
                .count();
        })
        .unwrap();
    assert!(plants >= 60, "{plants}");
}
