//! Renders one frame without a window. The same frame number always gives the same picture.

use anyhow::{Context, Result, ensure};
use image::RgbaImage;

use crate::{
    input::Input,
    render::{PASSES, Renderer, Timer},
    scene::Scene,
    sim::{Sim, Snapshot},
    style::Style,
};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const BYTES_PER_PIXEL: u32 = 4;

/// Runs `frame` simulation steps with no input, then renders the result.
pub fn render(
    style: &Style,
    scene: &Scene,
    frame: u32,
    width: u32,
    height: u32,
) -> Result<RgbaImage> {
    let mut stage = Stage::new(style, scene, frame, width, height)?;
    let mut encoder = stage.draw(style);
    let device = &stage.renderer.gpu.device;
    let stride = padded_stride(width);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("screenshot readback"),
        size: u64::from(stride) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        stage.target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: None,
            },
        },
        stage.target.size(),
    );
    stage.renderer.gpu.queue.submit([encoder.finish()]);

    let errors = stage.renderer.gpu.error_count();
    ensure!(errors == 0, "{errors} wgpu errors, see the log");
    // Drop the padding at the end of every row.
    let row_bytes = (width * BYTES_PER_PIXEL) as usize;
    let pixels = stage
        .renderer
        .gpu
        .read_buffer(&buffer)?
        .chunks_exact(stride as usize)
        .flat_map(|row| &row[..row_bytes])
        .copied()
        .collect();
    RgbaImage::from_raw(width, height, pixels).context("screenshot has the wrong size")
}

/// Draws the same frame many times and reports the median GPU time of each pass.
pub fn timings(
    style: &Style,
    scene: &Scene,
    frame: u32,
    width: u32,
    height: u32,
) -> Result<String> {
    const WARM_UP: u32 = 300;
    // wgpu allows 4096 timestamps, and each pass takes two per frame.
    const MEASURED: u32 = 250;
    let mut stage = Stage::new(style, scene, frame, width, height)?;
    stage.renderer.timer = Some(Timer::new(&stage.renderer.gpu, WARM_UP, MEASURED)?);
    for _ in 0..WARM_UP + MEASURED {
        // Not waiting for each frame keeps the GPU busy, so its clock speed stays up.
        let commands = stage.draw(style).finish();
        stage.renderer.gpu.queue.submit([commands]);
        stage.renderer.gpu.device.poll(wgpu::PollType::Poll)?;
    }
    let timer = stage.renderer.timer.take().context("the timer is gone")?;
    let (passes, total) = timer.read(&stage.renderer.gpu)?;

    let mut report = format!("GPU time at {width}x{height}, median of {MEASURED} frames:");
    for (name, ms) in PASSES.iter().zip(passes) {
        report += &format!("\n  {name:<10}{ms:6.2} ms");
    }
    report += &format!("\n  {:<10}{total:6.2} ms", "total");
    Ok(report)
}

/// A renderer with a texture in place of a window, and a world at a fixed moment.
struct Stage {
    renderer: Renderer,
    target: wgpu::Texture,
    snapshot: Snapshot,
}

impl Stage {
    fn new(style: &Style, scene: &Scene, frame: u32, width: u32, height: u32) -> Result<Self> {
        let (mut sim, mut input) = (Sim::new(scene.camera, scene.focus), Input::default());
        for _ in 0..frame {
            sim.step(&mut input, style.focus.speed);
        }
        let mut renderer = Renderer::new(crate::render::create_instance(), None, FORMAT)?;
        renderer.set_scene(scene);
        let target = renderer
            .gpu
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("screenshot"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
        Ok(Self {
            renderer,
            target,
            snapshot: sim.snapshot(1.0),
        })
    }

    fn draw(&mut self, style: &Style) -> wgpu::CommandEncoder {
        let mut encoder = self
            .renderer
            .gpu
            .device
            .create_command_encoder(&Default::default());
        let view = self.target.create_view(&Default::default());
        let size = (self.target.width(), self.target.height());
        self.renderer
            .draw(&mut encoder, &view, size, style, &self.snapshot);
        encoder
    }
}

/// GPU copies need every row to start at a multiple of 256 bytes.
fn padded_stride(width: u32) -> u32 {
    (width * BYTES_PER_PIXEL).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_padded_to_256_bytes() {
        assert_eq!(padded_stride(64), 256);
        assert_eq!(padded_stride(65), 512);
        assert_eq!(padded_stride(1920), 7680);
    }
}
