//! Colours. Files store sRGB hex, everything in memory is linear light.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};

/// A colour in linear light.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color(pub [f32; 3]);

impl Color {
    /// From a number like `0xrrggbb`.
    pub fn hex(value: u32) -> Self {
        Self([16, 8, 0].map(|shift| srgb_to_linear(((value >> shift) & 0xff) as f32 / 255.0)))
    }

    /// Parses `#rrggbb`.
    pub fn from_hex(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        Some(Self::hex(u32::from_str_radix(digits, 16).ok()?))
    }

    /// From this colour (0) to another one (1), in linear light, as if two lamps were dimmed against each
    /// other.
    pub fn mix(self, next: Self, t: f32) -> Self {
        Self(std::array::from_fn(|i| {
            self.0[i] + (next.0[i] - self.0[i]) * t
        }))
    }

    pub fn to_srgb8(self) -> [u8; 3] {
        self.0.map(linear_to_srgb8)
    }

    pub fn to_hex(self) -> String {
        let [r, g, b] = self.to_srgb8();
        format!("#{r:02x}{g:02x}{b:02x}")
    }
}

/// For the user interface.
impl From<Color> for egui::Color32 {
    fn from(color: Color) -> Self {
        let [r, g, b] = color.to_srgb8();
        Self::from_rgb(r, g, b)
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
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
pub fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// Applies the sRGB curve and rounds to a byte.
pub fn linear_to_srgb8(value: f32) -> u8 {
    let encoded = if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    };
    // `as` clamps to 0..=255.
    (encoded * 255.0).round() as u8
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
    fn every_byte_survives_a_round_trip() {
        for byte in 0..=255u8 {
            assert_eq!(
                linear_to_srgb8(srgb_to_linear(f32::from(byte) / 255.0)),
                byte
            );
        }
    }

    #[test]
    fn hex_channels_are_in_order() {
        let color = Color::from_hex("#ff8001").unwrap();
        assert!((color.0[0] - 1.0).abs() < 1e-6);
        assert!((color.0[1] - 0.2159).abs() < 1e-3);
        assert_eq!(color.to_hex(), "#ff8001");
    }

    #[test]
    fn bad_hex_is_rejected() {
        for text in ["ff8000", "#ff80", "#gg8000", "#+f8000", ""] {
            assert_eq!(Color::from_hex(text), None, "{text:?}");
        }
    }
}
