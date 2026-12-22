//! Renders one frame without a window. The same frame number always gives the same picture.

use anyhow::{Context, Result, ensure};
use image::RgbaImage;

use crate::{input::Input, render::Renderer, scene::Scene, sim::Sim, style::Style};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const BYTES_PER_PIXEL: u32 = 4;

/// Runs `frame` simulation steps with no input, then renders the result.
pub fn render(
    style: &Style,
    scene: &Scene,
    frame: u32,
    width: u32,
    height: u32,
) -> Result<RgbaImage> {
    let (mut sim, mut input) = (Sim::new(scene.camera), Input::default());
    for _ in 0..frame {
        sim.step(&mut input);
    }

    let mut renderer = Renderer::new(crate::render::create_instance(), None, FORMAT)?;
    renderer.set_scene(scene);
    let device = renderer.gpu.device.clone();
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("screenshot"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });

    let mut encoder = device.create_command_encoder(&Default::default());
    let view = target.create_view(&Default::default());
    renderer.draw(
        &mut encoder,
        &view,
        (width, height),
        style,
        &sim.snapshot(1.0),
    );

    let stride = padded_stride(width);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("screenshot readback"),
        size: u64::from(stride) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: None,
            },
        },
        size,
    );
    renderer.gpu.queue.submit([encoder.finish()]);

    let (sender, receiver) = std::sync::mpsc::channel();
    buffer.map_async(wgpu::MapMode::Read, .., move |result| {
        // The receiver is only gone if we already failed.
        let _ = sender.send(result);
    });
    device.poll(wgpu::PollType::wait_indefinitely())?;
    let errors = renderer.gpu.error_count();
    ensure!(errors == 0, "{errors} wgpu error(s), see the log above");
    receiver.recv()??;

    // Drop the padding at the end of every row.
    let mapped = buffer.get_mapped_range(..)?;
    let row_bytes = (width * BYTES_PER_PIXEL) as usize;
    let pixels = mapped
        .chunks_exact(stride as usize)
        .flat_map(|row| &row[..row_bytes])
        .copied()
        .collect();
    RgbaImage::from_raw(width, height, pixels).context("screenshot has the wrong size")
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
