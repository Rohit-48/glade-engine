//! Loads WGSL files.

use anyhow::{Context, Result, anyhow};

/// Runs `build`, which should create a shader and its pipeline, and turns any wgpu validation
/// error into a normal error. `file` is relative to `assets/shaders`.
pub fn load<T>(
    device: &wgpu::Device,
    file: &str,
    build: impl FnOnce(&wgpu::ShaderModule) -> T,
) -> Result<T> {
    let path = crate::asset_path("shaders").join(file);
    let source = std::fs::read_to_string(&path)
        .with_context(|| format!("could not read {}", path.display()))?;

    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(file),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let built = build(&module);
    match pollster::block_on(scope.pop()) {
        Some(error) => Err(anyhow!("shader {file} failed: {error}")),
        None => Ok(built),
    }
}
