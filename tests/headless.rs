//! Renders real frames, so these tests need a GPU.

use glade::{asset_path, headless, style::Style};
use image::RgbaImage;

fn render(frame: u32) -> RgbaImage {
    let style = Style::load(&asset_path("style.ron")).unwrap();
    // 333 pixels per row is not a multiple of 256 bytes, so this also covers row padding.
    headless::render(&style, frame, 333, 200).unwrap()
}

#[test]
fn same_frame_gives_identical_pixels() {
    let first = render(120);
    assert!(first == render(120), "two runs of frame 120 differ");
    assert!(first != render(150), "the cube does not move");
}

#[test]
fn picture_shows_background_and_object() {
    let picture = render(120);
    // #011a1a from style.ron. It must survive linear rendering and sRGB encoding unchanged.
    for corner in [(0, 0), (332, 0), (0, 199), (332, 199)] {
        assert_eq!(picture.get_pixel(corner.0, corner.1).0, [1, 26, 26, 255]);
    }
    assert_ne!(picture.get_pixel(166, 100).0, [1, 26, 26, 255]);
}
