//! Compiles WGSL.

use anyhow::{Context, Result, anyhow};

/// Reads a file from `assets/shaders`.
pub fn read(file: &str) -> Result<String> {
    let path = crate::asset_path("shaders").join(file);
    std::fs::read_to_string(&path).with_context(|| format!("could not read {}", path.display()))
}

/// Compiles `source` and runs `build`, which should create the pipeline that uses it. Any wgpu
/// validation error on the way becomes a normal error, so the caller can keep what it had.
pub fn build<T>(
    device: &wgpu::Device,
    label: &str,
    source: &str,
    build: impl FnOnce(&wgpu::ShaderModule) -> T,
) -> Result<T> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let built = build(&module);
    match pollster::block_on(scope.pop()) {
        Some(error) => Err(anyhow!("shader {label} failed: {error}")),
        None => Ok(built),
    }
}
