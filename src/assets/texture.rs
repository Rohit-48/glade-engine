//! Texture pixels and mipmaps.

use std::path::Path;

use anyhow::{Context, Result};

use crate::color::{linear_to_srgb8, srgb_to_linear};

/// One byte per pixel. The values are plain fractions, not colours.
#[derive(Debug, Clone, PartialEq)]
pub struct Mask {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Mask {
    pub fn load(path: &Path) -> Result<Self> {
        let image = image::open(path)
            .with_context(|| format!("could not load texture {}", path.display()))?
            .to_luma8();
        Ok(Self {
            width: image.width(),
            height: image.height(),
            pixels: image.into_raw(),
        })
    }
}

/// An sRGB image with four bytes per pixel.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Image {
    /// This image followed by every smaller version, each half the size, down to 1x1. Returns the
    /// pixels of all levels in one block, and the number of levels.
    pub fn with_mipmaps(&self) -> (Vec<u8>, u32) {
        let to_linear: Vec<f32> = (0..=255u8)
            .map(|byte| srgb_to_linear(f32::from(byte) / 255.0))
            .collect();
        let mut all = self.pixels.clone();
        let mut levels = 1;
        let mut level = self.clone();
        let opaque_share = self.opaque_share();
        while level.width > 1 || level.height > 1 {
            level = level.half_size(&to_linear);
            all.extend(level.with_opaque_share(opaque_share).pixels);
            levels += 1;
        }
        (all, levels)
    }

    /// Share of the pixels that an alpha test keeps, 0 to 1.
    fn opaque_share(&self) -> f32 {
        let pixels = self.pixels.as_chunks::<4>().0;
        pixels.iter().filter(|pixel| pixel[3] > 127).count() as f32 / pixels.len() as f32
    }

    /// Scales alpha so that an alpha test keeps this share of the pixels. Averaging blurs thin
    /// parts to below the limit, so without this, leaves would shrink with distance.
    fn with_opaque_share(&self, share: f32) -> Self {
        let mut result = self.clone();
        let mut alphas: Vec<u8> = self.pixels.iter().skip(3).step_by(4).copied().collect();
        alphas.sort_unstable_by(|a, b| b.cmp(a));
        let keep = (share * alphas.len() as f32).round() as usize;
        // The faintest pixel that should survive has to end up just above the limit.
        let Some(&faintest) = keep.checked_sub(1).and_then(|last| alphas.get(last)) else {
            return result;
        };
        if faintest == 0 || faintest == 255 {
            return result;
        }
        let scale = 128.0 / f32::from(faintest);
        for alpha in result.pixels.iter_mut().skip(3).step_by(4) {
            *alpha = (f32::from(*alpha) * scale).round().min(255.0) as u8;
        }
        result
    }

    /// Averages each 2x2 block. The average is taken in linear light: averaging sRGB bytes would
    /// make distant textures too dark.
    fn half_size(&self, to_linear: &[f32]) -> Self {
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let block = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| {
                    let px = (x * 2 + dx).min(self.width - 1);
                    let py = (y * 2 + dy).min(self.height - 1);
                    ((py * self.width + px) * 4) as usize
                });
                for channel in 0..3 {
                    let sum: f32 = block
                        .iter()
                        .map(|&at| to_linear[usize::from(self.pixels[at + channel])])
                        .sum();
                    pixels.push(linear_to_srgb8(sum / 4.0));
                }
                // Alpha is a plain fraction, not a colour.
                let alpha: u32 = block.iter().map(|&at| u32::from(self.pixels[at + 3])).sum();
                pixels.push((alpha / 4) as u8);
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_and_white_average_to_half_the_light() {
        let image = Image {
            width: 2,
            height: 2,
            pixels: [[0, 0, 0, 255], [255; 4], [255; 4], [0, 0, 0, 255]].concat(),
        };
        let (pixels, levels) = image.with_mipmaps();
        assert_eq!(levels, 2);
        // Half the light is 188 in sRGB. Averaging the bytes would give 127.
        assert_eq!(pixels[16..], [188, 188, 188, 255]);
    }

    #[test]
    fn thin_leaves_stay_as_large_in_small_mipmaps() {
        // One spike in every 8 columns, 1 pixel wide at the top and 4 at the bottom.
        let size = 64;
        let mut level = Image {
            width: size,
            height: size,
            pixels: (0..size * size)
                .flat_map(|i| {
                    let (x, y) = (i % size, i / size);
                    let spike = 1.0 + 3.0 * y as f32 / size as f32;
                    let alpha = (spike - (x % 8) as f32).clamp(0.0, 1.0);
                    [40, 90, 40, (alpha * 255.0) as u8]
                })
                .collect(),
        };
        let wanted = level.opaque_share();
        let to_linear = [0.0; 256];
        for _ in 0..3 {
            level = level.half_size(&to_linear);
        }
        assert!(level.opaque_share() < 0.1, "averaging alone loses them");
        let kept = level.with_opaque_share(wanted).opaque_share();
        assert!((kept - wanted).abs() < 0.07, "{kept} instead of {wanted}");
    }

    #[test]
    fn odd_sizes_shrink_to_one_pixel() {
        let image = Image {
            width: 5,
            height: 3,
            pixels: vec![200; 5 * 3 * 4],
        };
        let (pixels, levels) = image.with_mipmaps();
        // 5x3, 2x1, 1x1
        assert_eq!((pixels.len(), levels), ((15 + 2 + 1) * 4, 3));
    }
}
