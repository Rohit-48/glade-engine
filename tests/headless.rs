//! Renders real frames, so these tests need a GPU.

use glade::{asset_path, headless, scene::Scene, style::Style};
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
fn picture_shows_background_above_and_scene_below() {
    let picture = render(0);
    let background = Style::load(&asset_path("style.ron")).unwrap().background;
    // The colour must survive linear rendering and sRGB encoding unchanged.
    let hex = |x, y| {
        let [r, g, b, _] = picture.get_pixel(x, y).0;
        format!("#{r:02x}{g:02x}{b:02x}")
    };
    for corner in [(0, 0), (332, 0)] {
        assert_eq!(hex(corner.0, corner.1), background.to_hex());
    }
    for ground in [(0, 199), (166, 199), (332, 199)] {
        assert_ne!(hex(ground.0, ground.1), background.to_hex());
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
    for name in ["shadow", "opaque", "grass", "total"] {
        assert!(report.contains(name), "{report}");
    }
}
