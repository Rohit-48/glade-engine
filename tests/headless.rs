//! Renders real frames, so these tests need a GPU.

use glade::{
    asset_path,
    assets::gltf::MaterialKind,
    camera::Camera,
    color::Color,
    headless,
    render::PASSES,
    scene::{Role, Scene},
    style::{Grade, Style},
};
use glam::Vec3;
use image::RgbaImage;

fn render(frame: u32) -> RgbaImage {
    let style = Style::load(&asset_path("style.ron")).unwrap();
    let scene = Scene::load("demo").unwrap();
    // 333 pixels per row is not a multiple of 256 bytes, so this also covers row padding.
    headless::render(&style, &scene, frame, 333, 200).unwrap()
}

#[test]
fn same_frame_gives_identical_pixels() {
    assert!(render(120) == render(120), "two runs of frame 120 differ");
}

#[test]
fn empty_scene_shows_the_exact_background_colour() {
    let mut style = Style::load(&asset_path("style.ron")).unwrap();
    let grey = Color([0.5; 3]);
    style.grade = Grade {
        exposure: 1.0,
        contrast: 1.0,
        saturation: 1.0,
        shadows: grey,
        highlights: grey,
        shoulder: 0.8,
    };
    style.vignette.strength = 0.0;
    let mut scene = Scene::load("demo").unwrap();
    scene.objects.clear();
    let picture = headless::render(&style, &scene, 0, 333, 200).unwrap();
    let background = style.background;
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
    let scene = Scene::load("demo").unwrap();
    let brightness = |style: &Style| -> u64 {
        let picture = headless::render(style, &scene, 0, 320, 180).unwrap();
        picture.pixels().map(|p| u64::from(p.0[1])).sum()
    };
    let mut style = Style::load(&asset_path("style.ron")).unwrap();
    let with_pool = brightness(&style);
    style.pool.strength = 0.0;
    style.pool.glow = 0.0;
    assert!(with_pool > brightness(&style));
}

#[test]
fn wind_moves_the_grass() {
    assert!(render(0) != render(120));
}

#[test]
fn every_pass_is_timed() {
    let style = Style::load(&asset_path("style.ron")).unwrap();
    let scene = Scene::load("demo").unwrap();
    let report = headless::timings(&style, &scene, 0, 320, 180).unwrap();
    for name in PASSES.into_iter().chain(["total"]) {
        assert!(report.contains(name), "{report}");
    }
}

#[test]
fn leaves_do_not_make_the_picture_see_through() {
    assert!(render(0).pixels().all(|pixel| pixel.0[3] == 255));
}

#[test]
fn leaves_glow_when_the_sun_is_behind_them() {
    let mut style = Style::load(&asset_path("style.ron")).unwrap();
    let mut scene = Scene::load("demo").unwrap();
    // One flower on its own, seen from the side that faces away from the sun.
    let flower = scene
        .models
        .iter()
        .position(|model| {
            model
                .materials
                .iter()
                .any(|m| m.kind == MaterialKind::Foliage)
        })
        .unwrap();
    scene.objects.retain(|object| object.model == flower);
    scene.objects.truncate(1);
    let place = scene.objects[0].transform.w_axis.truncate() + Vec3::Y;
    style.sun.elevation = 20.0;
    let toward_sun = style.sun.direction();
    scene.camera = Camera::looking_at(place - toward_sun * 5.0, place, 0.6);
    style.sun.strength = 1.0;

    let mut brightness = |through| -> u64 {
        style.foliage.through = through;
        let picture = headless::render(&style, &scene, 0, 160, 160).unwrap();
        picture.pixels().map(|p| u64::from(p.0[1])).sum()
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
    let mut style = Style::load(&asset_path("style.ron")).unwrap();
    let scene = Scene::load("demo").unwrap();
    style.bloom.strength = 0.0;
    let mut render = |blur| {
        style.focus.blur = blur;
        headless::render(&style, &scene, 0, 960, 540).unwrap()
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
    let mut style = Style::load(&asset_path("style.ron")).unwrap();
    let scene = Scene::load("demo").unwrap();
    let mut darkest = |strength| {
        style.bloom.strength = strength;
        let picture = headless::render(&style, &scene, 0, 480, 270).unwrap();
        let mut greens: Vec<u8> = picture.pixels().map(|p| p.0[1]).collect();
        greens.sort_unstable();
        greens[greens.len() / 50]
    };
    assert!(darkest(0.4) > darkest(0.0));
}

#[test]
fn every_part_of_the_lantern_shows() {
    let style = Style::load(&asset_path("style.ron")).unwrap();
    let mut scene = Scene::load("demo").unwrap();
    scene.awake = true;
    let render =
        |style: &Style, scene: &Scene| headless::render(style, scene, 0, 480, 270).unwrap();
    let normal = render(&style, &scene);
    type Edit = fn(&mut Style);
    let edits: [(&str, Edit); 5] = [
        ("edge", |s| s.glass.strength = 0.0),
        ("refraction", |s| s.glass.refraction = 0.0),
        ("highlight", |s| s.glass.highlight = 0.0),
        ("liquid", |s| s.liquid.density = 0.0),
        ("markings", |s| s.glow.awake = 0.0),
    ];
    for (part, edit) in edits {
        let mut changed = style.clone();
        edit(&mut changed);
        assert!(render(&changed, &scene) != normal, "{part}");
    }
    scene.awake = false;
    assert!(render(&style, &scene) != normal, "asleep");
}

#[test]
fn grass_makes_room_for_the_character() {
    let mut style = Style::load(&asset_path("style.ron")).unwrap();
    let mut scene = Scene::load("demo").unwrap();
    let player = scene.find(Role::Player).unwrap();
    // Onto open ground in front of the rocks.
    scene.objects[player].transform.w_axis = Vec3::new(0.5, 3.0, 3.0).extend(1.0);
    let bent = headless::render(&style, &scene, 0, 480, 270).unwrap();
    style.grass.push = 0.0;
    assert!(bent != headless::render(&style, &scene, 0, 480, 270).unwrap());
}

#[test]
fn skeleton_moves_the_creature_and_its_shadow() {
    let mut style = Style::load(&asset_path("style.ron")).unwrap();
    // Without wind and ripples, nothing else moves.
    style.wind.strength = 0.0;
    style.liquid.ripple = 0.0;
    let scene = Scene::load("demo").unwrap();
    let render = |frame| headless::render(&style, &scene, frame, 960, 540).unwrap();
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
    let style = Style::load(&asset_path("style.ron")).unwrap();
    let scene = Scene::load("demo").unwrap();
    for (width, height) in [(1, 1), (7, 1), (3, 201)] {
        headless::render(&style, &scene, 0, width, height).unwrap();
    }
}
