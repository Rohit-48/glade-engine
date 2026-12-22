//! GPU device setup and error reporting.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use anyhow::{Context, Result};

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
                label: Some("glade"),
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

    pub fn error_count(&self) -> usize {
        self.errors.load(Ordering::Relaxed)
    }
}
