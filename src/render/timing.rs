//! Measures how long the GPU spends on each pass.

use std::sync::mpsc::{self, Receiver};

use anyhow::{Result, ensure};

use super::gpu::Gpu;

/// Every timed pass, in drawing order.
pub const PASSES: [&str; 8] = [
    "shadow",
    "opaque",
    "foliage",
    "grass",
    "glass",
    "dof",
    "bloom",
    "composite",
];

/// Records a timestamp at the start and end of each pass, for a fixed number of frames.
pub struct Timer {
    queries: wgpu::QuerySet,
    warm_up: u32,
    frames: u32,
    frame: u32,
    /// Finished measurements on their way back from the GPU.
    arriving: Option<Arriving>,
}

struct Arriving {
    buffer: wgpu::Buffer,
    ready: Receiver<Result<(), wgpu::BufferAsyncError>>,
}

/// Median milliseconds per pass, and of whole frames.
#[derive(Debug, Clone, Copy)]
pub struct Times {
    pub passes: [f32; PASSES.len()],
    pub total: f32,
}

impl Timer {
    /// Ignores the first `warm_up` frames, because a GPU at rest runs at a low clock speed.
    pub fn new(gpu: &Gpu, warm_up: u32, frames: u32) -> Result<Self> {
        ensure!(
            gpu.device
                .features()
                .contains(wgpu::Features::TIMESTAMP_QUERY),
            "this GPU cannot measure time"
        );
        Ok(Self {
            queries: gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("pass times"),
                ty: wgpu::QueryType::Timestamp,
                count: frames * PASSES.len() as u32 * 2,
            }),
            warm_up,
            frames,
            frame: 0,
            arriving: None,
        })
    }

    pub(super) fn writes(&self, pass: &str) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        self.part(pass, true, true)
    }

    /// For a timed pass that consists of several render passes: marks its first and last one.
    pub(super) fn part(
        &self,
        pass: &str,
        first: bool,
        last: bool,
    ) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let frame = self.frame.checked_sub(self.warm_up)?;
        if frame >= self.frames {
            return None;
        }
        let pass = PASSES.iter().position(|name| *name == pass)? as u32;
        let start = (frame * PASSES.len() as u32 + pass) * 2;
        // wgpu rejects a request that writes nothing.
        (first || last).then_some(wgpu::RenderPassTimestampWrites {
            query_set: &self.queries,
            beginning_of_pass_write_index: first.then_some(start),
            end_of_pass_write_index: last.then_some(start + 1),
        })
    }

    pub(super) fn end_frame(&mut self) {
        self.frame += 1;
    }

    /// Waits for the GPU. Call after all frames are submitted.
    pub fn read(&self, gpu: &Gpu) -> Result<Times> {
        ensure!(
            self.frame >= self.warm_up + self.frames,
            "not all frames were drawn"
        );
        let bytes = gpu.read_buffer(&self.copy_out(gpu))?;
        Ok(self.evaluate(gpu, &bytes))
    }

    /// Never waits. Returns a result once every few frames and then measures again.
    pub(super) fn poll(&mut self, gpu: &Gpu) -> Option<Times> {
        if self.arriving.is_none() && self.frame >= self.warm_up + self.frames {
            let buffer = self.copy_out(gpu);
            let (sender, ready) = mpsc::channel();
            buffer.map_async(wgpu::MapMode::Read, .., move |result| {
                // The receiver is gone if the panel was closed meanwhile.
                let _ = sender.send(result);
            });
            self.arriving = Some(Arriving { buffer, ready });
        }
        let result = self.arriving.as_ref()?.ready.try_recv().ok()?;
        let arrived = self.arriving.take()?;
        self.frame = self.warm_up;
        result.ok()?;
        let bytes = arrived.buffer.get_mapped_range(..).ok()?.to_vec();
        Some(self.evaluate(gpu, &bytes))
    }

    /// Copies all timestamps into a buffer that the CPU can read.
    fn copy_out(&self, gpu: &Gpu) -> wgpu::Buffer {
        let count = self.frames * PASSES.len() as u32 * 2;
        let size = u64::from(count) * size_of::<u64>() as u64;
        let buffer = |usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pass times"),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let resolved = buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC);
        let readable = buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.resolve_query_set(&self.queries, 0..count, &resolved, 0);
        encoder.copy_buffer_to_buffer(&resolved, 0, &readable, 0, size);
        gpu.queue.submit([encoder.finish()]);
        readable
    }

    fn evaluate(&self, gpu: &Gpu, bytes: &[u8]) -> Times {
        let ticks: &[u64] = bytemuck::cast_slice(bytes);
        let to_ms = gpu.queue.get_timestamp_period() / 1_000_000.0;
        let frames: Vec<_> = ticks.as_chunks::<{ PASSES.len() * 2 }>().0.iter().collect();
        let time = |first: usize, last: usize| {
            median(
                frames
                    .iter()
                    .map(|frame| frame[last].saturating_sub(frame[first]) as f32 * to_ms)
                    .collect(),
            )
        };
        Times {
            passes: std::array::from_fn(|pass| time(pass * 2, pass * 2 + 1)),
            total: time(0, PASSES.len() * 2 - 1),
        }
    }
}

/// One slow frame moves an average but not the median.
fn median(mut values: Vec<f32>) -> f32 {
    values.sort_by(f32::total_cmp);
    values[values.len() / 2]
}
