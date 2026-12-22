//! Style values, loaded from `assets/style.ron`.

use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Deserializer, de::Error as _};

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Style {
    pub background: Color,
}

impl Style {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("could not read {}", path.display()))?;
        ron::from_str(&text).with_context(|| format!("could not parse {}", path.display()))
    }
}

/// A colour in linear light. Files store sRGB hex, and this is the only place it is converted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

impl Color {
    /// Parses `#rrggbb`.
    pub fn from_hex(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let value = u32::from_str_radix(digits, 16).ok()?;
        let channel = |shift: u32| srgb_to_linear(((value >> shift) & 0xff) as f32 / 255.0);
        Some(Self {
            r: channel(16),
            g: channel(8),
            b: channel(0),
        })
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::from_hex(&text)
            .ok_or_else(|| D::Error::custom(format!("expected a colour like #11aa33, got {text}")))
    }
}

/// Undoes the sRGB curve, so that adding and multiplying values behaves like adding real light.
fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_curve_matches_known_points() {
        assert_eq!(srgb_to_linear(0.0), 0.0);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-6);
        // Mid grey on screen is only about 21% of the light of white.
        assert!((srgb_to_linear(0.5) - 0.2140).abs() < 1e-4);
    }

    #[test]
    fn hex_channels_are_in_order() {
        let color = Color::from_hex("#ff8000").unwrap();
        assert!((color.r - 1.0).abs() < 1e-6);
        assert!((color.g - 0.2159).abs() < 1e-3);
        assert_eq!(color.b, 0.0);
    }

    #[test]
    fn bad_hex_is_rejected() {
        for text in ["ff8000", "#ff80", "#gg8000", "#+f8000", ""] {
            assert_eq!(Color::from_hex(text), None, "{text:?}");
        }
    }

    #[test]
    fn shipped_style_file_loads() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/style.ron");
        Style::load(&path).unwrap();
    }
}
