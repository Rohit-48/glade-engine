//! Renders real frames, so these tests need a GPU.

use engine::{
    Runner,
    assets::gltf::MaterialKind,
    camera::Camera,
    color::Color,
    headless,
    image::RgbaImage,
    prelude::*,
    style::{Fog, Grade, Light, Style, Vignette, Wind},
};

use crate::{app, game::Glade, lantern::LanternStyle};

fn glade() -> Runner<Glade> {
    app().headless(Glade::default(), &[]).unwrap()
}

/// The game after some steps.
fn at(frame: u32) -> Runner<Glade> {
    let mut game = glade();
    for _ in 0..frame {
        game.step().unwrap();
    }
    game
}

fn shoot(game: &Runner<Glade>, width: u32, height: u32) -> RgbaImage {
    headless::render(game, width, height).unwrap()
}

/// 333 pixels per row is not a multiple of 256 bytes, so this also covers row padding.
fn render(frame: u32) -> RgbaImage {
    shoot(&at(frame), 333, 200)
}

/// Sum of all green values.
fn brightness(picture: &RgbaImage) -> u64 {
    picture.pixels().map(|p| u64::from(p.0[1])).sum()
}

#[test]
fn same_frame_gives_identical_pixels() {
    assert!(render(120) == render(120), "two runs of frame 120 differ");
}

/// Blender exports only the active colour layer, so the paint is easily lost.
#[test]
fn terrain_has_painted_grass_density() {
    let mut least = f32::MAX;
    glade()
        .edit_scene(|scene| {
            for model in &scene.models {
                let ground = |i: usize| model.materials[i].kind == MaterialKind::Terrain;
                for mesh in model.meshes.iter().filter(|mesh| ground(mesh.material)) {
                    least = mesh.colors.iter().map(|c| c.x).fold(least, f32::min);
                }
            }
        })
        .unwrap();
    assert!(least < 0.8, "{least}");
}

#[test]
fn empty_scene_shows_the_exact_background_colour() {
    let mut game = glade();
    game.edit_scene(|scene| scene.objects.clear()).unwrap();
    let grey = Color([0.5; 3]);
    *game.ctx.style.get_mut::<Grade>() = Grade {
        exposure: 1.0,
        contrast: 1.0,
        saturation: 1.0,
        shadows: grey,
        highlights: grey,
        shoulder: 0.8,
    };
    game.ctx.style.get_mut::<Vignette>().strength = 0.0;
    let picture = shoot(&game, 333, 200);
    let background = game.ctx.style.get::<Fog>().background;
    // With a neutral grade, the colour must survive every pass unchanged.
    let hex = |x, y| {
        let [r, g, b, _] = picture.get_pixel(x, y).0;
        format!("#{r:02x}{g:02x}{b:02x}")
    };
    for (x, y) in [(0, 0), (332, 0), (166, 100), (0, 199), (332, 199)] {
        assert_eq!(hex(x, y), background.to_hex());
    }
}

#[test]
fn light_pool_brightens_the_picture() {
    let mut game = glade();
    let with_pool = brightness(&shoot(&game, 320, 180));
    let pool = &mut game.ctx.style.get_mut::<Light>().pool;
    (pool.strength, pool.glow) = (0.0, 0.0);
    assert!(with_pool > brightness(&shoot(&game, 320, 180)));
}

#[test]
fn wind_moves_the_grass() {
    assert!(render(0) != render(120));
}

#[test]
fn everything_is_timed() {
    let report = headless::timings(&mut glade(), 320, 180).unwrap();
    for name in [
        "shadow",
        "opaque",
        "foliage",
        "grass",
        "glass",
        "dof",
        "bloom",
        "composite",
        "total",
        "step",
    ] {
        assert!(report.contains(name), "{report}");
    }
}

#[test]
fn leaves_do_not_make_the_picture_see_through() {
    assert!(render(0).pixels().all(|pixel| pixel.0[3] == 255));
}

#[test]
fn leaves_glow_when_the_sun_is_behind_them() {
    let mut game = glade();
    let light = game.ctx.style.get_mut::<Light>();
    (light.sun.elevation, light.sun.strength) = (20.0, 1.0);
    let toward_sun = light.sun.direction();
    // One flower on its own, seen from the side that faces away from the sun.
    game.edit_scene(|scene| {
        let is_leaf = |m: &engine::assets::gltf::MaterialData| m.kind == MaterialKind::Foliage;
        let mut models = scene.models.iter();
        let flower = models.position(|model| model.materials.iter().any(is_leaf));
        scene.objects.retain(|object| Some(object.model) == flower);
        scene.objects.truncate(1);
        let place = scene.objects[0].transform.w_axis.truncate() + Vec3::Y;
        scene.camera = Camera::looking_at(place - toward_sun * 5.0, place, 0.6);
    })
    .unwrap();

    let mut brightness = |through| {
        game.ctx.style.get_mut::<FoliageStyle>().through = through;
        brightness(&shoot(&game, 160, 160))
    };
    assert!(brightness(1.0) > brightness(0.0));
}

/// Sum of differences between neighbouring pixels in a part of the picture. Blur lowers it.
fn detail(picture: &RgbaImage, columns: std::ops::Range<u32>, rows: std::ops::Range<u32>) -> u64 {
    let green = |x, y| i64::from(picture.get_pixel(x, y).0[1]);
    rows.flat_map(|y| columns.clone().map(move |x| (x, y)))
        .map(|(x, y)| (green(x, y) - green(x + 1, y)).unsigned_abs())
        .sum()
}

#[test]
fn depth_of_field_blurs_only_what_is_out_of_focus() {
    let mut game = glade();
    game.ctx.style.get_mut::<BloomStyle>().strength = 0.0;
    let mut render = |blur| {
        game.ctx.style.get_mut::<Focus>().blur = blur;
        shoot(&game, 960, 540)
    };
    let (sharp, blurred) = (render(0.0), render(0.03));
    // Share of the detail that is left.
    let left = |columns: std::ops::Range<u32>, rows: std::ops::Range<u32>| {
        detail(&blurred, columns.clone(), rows.clone()) as f32
            / detail(&sharp, columns, rows) as f32
    };
    let (middle, front, back) = (
        left(250..440, 190..270),
        left(0..959, 480..540),
        left(0..959, 0..60),
    );
    assert!(middle > 0.9, "subject: {middle}");
    assert!(front < 0.5, "front: {front}");
    assert!(back < 0.7, "back: {back}");
}

#[test]
fn bloom_spills_light_into_the_dark() {
    let mut game = glade();
    let mut darkest = |strength| {
        game.ctx.style.get_mut::<BloomStyle>().strength = strength;
        let picture = shoot(&game, 480, 270);
        let mut greens: Vec<u8> = picture.pixels().map(|p| p.0[1]).collect();
        greens.sort_unstable();
        greens[greens.len() / 50]
    };
    assert!(darkest(0.4) > darkest(0.0));
}

#[test]
fn every_part_of_the_lantern_shows() {
    let render = |awake: bool, edit: fn(&mut Style)| {
        let flags: &[_] = if awake { &["awake"] } else { &[] };
        let mut game = app().headless(Glade::default(), flags).unwrap();
        edit(&mut game.ctx.style);
        // The lantern takes its glow from the style when a scene starts and in every step.
        game.edit_scene(|_| ()).unwrap();
        shoot(&game, 480, 270)
    };
    let normal = render(true, |_| ());
    type Edit = fn(&mut Style);
    let edits: [(&str, Edit); 5] = [
        ("edge", |s| s.get_mut::<GlassStyle>().strength = 0.0),
        ("refraction", |s| s.get_mut::<GlassStyle>().refraction = 0.0),
        ("highlight", |s| s.get_mut::<GlassStyle>().highlight = 0.0),
        ("liquid", |s| s.get_mut::<FillingStyle>().density = 0.0),
        ("markings", |s| s.get_mut::<LanternStyle>().glow_awake = 0.0),
    ];
    for (part, edit) in edits {
        assert!(render(true, edit) != normal, "{part}");
    }
    assert!(render(false, |_| ()) != normal, "asleep");
}

#[test]
fn grass_makes_room_for_the_character() {
    let mut game = glade();
    for (place, _) in game.world.query_mut::<(&mut Transform, &BendsGrass)>() {
        // Onto open ground in front of the rocks.
        place.position = Vec3::new(0.5, 0.0, 3.0);
    }
    let bent = shoot(&game, 480, 270);
    game.ctx.style.get_mut::<GrassStyle>().push = 0.0;
    assert!(bent != shoot(&game, 480, 270));
}

#[test]
fn skeleton_moves_the_creature_and_its_shadow() {
    let render = |frame| {
        let mut game = at(frame);
        // Without wind and ripples, nothing else moves.
        game.ctx.style.get_mut::<Wind>().strength = 0.0;
        game.ctx.style.get_mut::<FillingStyle>().ripple = 0.0;
        shoot(&game, 960, 540)
    };
    // A quarter of the idle clip apart.
    let (inhale, exhale) = (render(37), render(112));
    let creature = 250..340;
    let changed = |rows: std::ops::Range<u32>| {
        let differs = |x, y| inhale.get_pixel(x, y) != exhale.get_pixel(x, y);
        rows.flat_map(|y| creature.clone().map(move |x| (x, y)))
            .filter(|&(x, y)| differs(x, y))
            .count()
    };
    assert!(changed(120..220) > 100);
    // The shadow falls on the moss in front of the feet.
    assert!(changed(226..260) > 20);
}

#[test]
fn tiny_and_odd_sizes_work() {
    let game = glade();
    for (width, height) in [(1, 1), (7, 1), (3, 201)] {
        shoot(&game, width, height);
    }
}
