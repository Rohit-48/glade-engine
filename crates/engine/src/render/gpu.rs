//! GPU device setup and error reporting.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use anyhow::{Context, Result, ensure};

pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    errors: Arc<AtomicUsize>,
}

pub fn create_instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
}

impl Gpu {
    pub async fn new(
        instance: wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Self> {
        // Laptops often have two GPUs, and the slow one usually drives the screen.
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: surface,
                ..Default::default()
            })
            .await
            .context("no Vulkan GPU found")?;
        let info = adapter.get_info();
        log::info!(
            "GPU: {} ({:?}, driver {})",
            info.name,
            info.device_type,
            info.driver_info
        );
        if info.device_type != wgpu::DeviceType::DiscreteGpu {
            log::warn!("not running on a discrete GPU, expect low frame rates");
        }

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("engine"),
                // Only used to measure, so a GPU without it still works.
                required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
                ..Default::default()
            })
            .await
            .context("could not open the GPU")?;

        let errors = Arc::new(AtomicUsize::new(0));
        let counter = errors.clone();
        // Without a handler, wgpu panics on the first validation error.
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            counter.fetch_add(1, Ordering::Relaxed);
            log::error!("wgpu: {error}");
        }));

        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            errors,
        })
    }

    /// Waits for the GPU and copies a mappable buffer back. Fails if any wgpu error was logged.
    pub fn read_buffer(&self, buffer: &wgpu::Buffer) -> Result<Vec<u8>> {
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |result| {
            // The receiver is only gone if we already failed.
            let _ = sender.send(result);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely())?;
        let errors = self.error_count();
        ensure!(errors == 0, "{errors} wgpu error(s), see the log above");
        receiver.recv()??;
        Ok(buffer.get_mapped_range(..)?.to_vec())
    }

    pub fn error_count(&self) -> usize {
        self.errors.load(Ordering::Relaxed)
    }
}
