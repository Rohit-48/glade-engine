//! Renders real frames, so these tests need a GPU.

use glade::{
    asset_path, assets::gltf::MaterialKind, camera::Camera, headless, scene::Scene, style::Style,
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
    let style = Style::load(&asset_path("style.ron")).unwrap();
    let mut scene = Scene::load("demo").unwrap();
    scene.objects.clear();
    let picture = headless::render(&style, &scene, 0, 333, 200).unwrap();
    let background = style.background;
    // The colour must survive linear rendering and sRGB encoding unchanged.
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
    for name in ["shadow", "opaque", "foliage", "grass", "total"] {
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
