//! Runs a game without a window. The same frame number always gives the same picture.

use std::time::Instant;

use anyhow::{Context as _, Result, ensure};
use image::RgbaImage;

use crate::{
    game::Game,
    render::{Painter, Renderer, Timer, Times, create_instance, median, ui_zoom},
    runner::Runner,
};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const BYTES_PER_PIXEL: u32 = 4;

/// Draws what a game shows right now, without its user interface.
pub fn render<G: Game>(runner: &Runner<G>, width: u32, height: u32) -> Result<RgbaImage> {
    let mut stage = Stage::new(runner, width, height)?;
    let encoder = stage.draw(runner);
    stage.read(encoder)
}

/// The same with `Game::ui` on top.
pub fn render_with_ui<G: Game>(
    runner: &mut Runner<G>,
    width: u32,
    height: u32,
) -> Result<RgbaImage> {
    let mut stage = Stage::new(runner, width, height)?;
    let mut encoder = stage.draw(runner);
    let view = runner.view(1.0, width as f32 / height as f32);
    (runner.ctx.drawn, runner.ctx.aspect) = (view.camera, view.aspect);
    let mut painter = Painter::new(stage.renderer.gpu(), FORMAT);
    let context = painter.context.clone();
    let zoom = ui_zoom(height as f32);
    context.options_mut(|options| options.zoom_factor = zoom);
    let mut textures = egui::TexturesDelta::default();
    let mut frame = |number: u32| {
        let screen = egui::vec2(width as f32, height as f32) / zoom;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)),
            time: Some(f64::from(number) / 60.0),
            ..Default::default()
        };
        context.run_ui(input, |ui| {
            runner.game.ui(ui, &runner.world, &mut runner.ctx);
        })
    };
    // egui needs some frames to find the size of things and to fade them in.
    for number in 0..30 {
        textures.append(std::mem::take(&mut frame(number).textures_delta));
    }
    let mut output = frame(30);
    textures.append(std::mem::take(&mut output.textures_delta));
    output.textures_delta = textures;
    let target = stage.target.create_view(&Default::default());
    let gpu = stage.renderer.gpu();
    painter.paint(gpu, &mut encoder, &target, (width, height), output);
    stage.read(encoder)
}

/// Draws the same frame many times and reports the median GPU time of each pass. Then lets the
/// game run on and reports how long the CPU needs for one step.
pub fn timings<G: Game>(runner: &mut Runner<G>, width: u32, height: u32) -> Result<String> {
    const WARM_UP: u32 = 300;
    const STEPS: usize = 600;
    const SAVES: usize = 40;
    let mut stage = Stage::new(runner, width, height)?;
    let passes = stage.renderer.passes();
    // Each pass takes two timestamps per frame, and wgpu limits how many there can be.
    let measured = (wgpu::QUERY_SET_MAX_QUERIES / 2 / passes.len() as u32).min(200);
    let timer = Timer::new(stage.renderer.gpu(), passes, WARM_UP, measured)?;
    stage.renderer.timer = Some(timer);
    for _ in 0..WARM_UP + measured {
        // Not waiting for each frame keeps the GPU busy, so its clock speed stays up.
        let commands = stage.draw(runner).finish();
        let gpu = stage.renderer.gpu();
        gpu.queue.submit([commands]);
        gpu.device.poll(wgpu::PollType::Poll)?;
    }
    let timer = stage.renderer.timer.take().context("the timer is gone")?;
    let Times { passes, total } = timer.read(stage.renderer.gpu())?;

    let mut report = format!("GPU time at {width}x{height}, median of {measured} frames:");
    for (name, ms) in passes {
        report += &format!("\n  {name:<10}{ms:6.2} ms");
    }
    report += &format!("\n  {:<10}{total:6.2} ms", "total");

    let mut steps = Vec::with_capacity(STEPS);
    for _ in 0..STEPS {
        let start = Instant::now();
        runner.step()?;
        steps.push(start.elapsed().as_secs_f32() * 1000.0);
    }
    let slowest = steps.iter().copied().fold(0.0, f32::max);
    // This much is done between two steps when a game saves. The rest happens on another thread.
    let mut saves = Vec::with_capacity(SAVES);
    for _ in 0..SAVES {
        let start = Instant::now();
        runner.saved_game()?;
        saves.push(start.elapsed().as_secs_f32() * 1000.0);
    }
    let first_save = saves[0];
    report += &format!(
        "\nCPU time per step, median of {STEPS} steps:\n  {:<10}{:6.3} ms\n  {:<10}{slowest:6.3} ms",
        "step",
        median(steps),
        "slowest"
    );
    report += &format!(
        "\nCPU time per save, median of {SAVES}:\n  {:<10}{:6.3} ms\n  {:<10}{first_save:6.3} ms",
        "save",
        median(saves),
        "first"
    );
    Ok(report)
}

/// A renderer with a texture in place of a window.
struct Stage {
    renderer: Renderer,
    target: wgpu::Texture,
}

impl Stage {
    fn new<G: Game>(runner: &Runner<G>, width: u32, height: u32) -> Result<Self> {
        let mut renderer = Renderer::new(create_instance(), None, FORMAT, &runner.setup)?;
        renderer.set_scene(&runner.scene);
        let device = &renderer.gpu().device;
        let target = device.create_texture(&wgpu::TextureDescriptor {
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
        Ok(Self { renderer, target })
    }

    fn draw<G: Game>(&mut self, runner: &Runner<G>) -> wgpu::CommandEncoder {
        let device = &self.renderer.gpu().device;
        let mut encoder = device.create_command_encoder(&Default::default());
        let target = self.target.create_view(&Default::default());
        let size = (self.target.width(), self.target.height());
        let view = runner.view(1.0, size.0 as f32 / size.1 as f32);
        self.renderer.draw(&mut encoder, &target, size, &view);
        encoder
    }

    /// Runs the commands and copies the picture out of the GPU.
    fn read(&self, mut encoder: wgpu::CommandEncoder) -> Result<RgbaImage> {
        let (width, height) = (self.target.width(), self.target.height());
        let gpu = self.renderer.gpu();
        let stride = padded_stride(width);
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("screenshot readback"),
            size: u64::from(stride) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            self.target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            self.target.size(),
        );
        gpu.queue.submit([encoder.finish()]);

        let errors = gpu.error_count();
        ensure!(errors == 0, "{errors} wgpu errors, see the log");
        // Drop the padding at the end of every row.
        let row_bytes = (width * BYTES_PER_PIXEL) as usize;
        let pixels = gpu
            .read_buffer(&buffer)?
            .chunks_exact(stride as usize)
            .flat_map(|row| &row[..row_bytes])
            .copied()
            .collect();
        RgbaImage::from_raw(width, height, pixels).context("screenshot has the wrong size")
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
