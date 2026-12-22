//! Loads and compiles WGSL.

use anyhow::{Context, Result, anyhow};

/// Reads a file from `assets/shaders`. Lines like `#include "other.wgsl"` pull in other
/// files, one level deep.
///
/// The included text goes at the end, because WGSL does not care about order. That way line
/// numbers in error messages still match the file you are editing.
pub fn read(file: &str) -> Result<String> {
    let mut source = read_file(file)?;
    let includes: Vec<String> = source.lines().filter_map(included_file).collect();
    for include in includes {
        source = source.replace(&format!("#include \"{include}\""), "");
        source.push_str(&read_file(&include)?);
    }
    Ok(source)
}

fn included_file(line: &str) -> Option<String> {
    let name = line.trim().strip_prefix("#include \"")?.strip_suffix('"')?;
    Some(name.to_owned())
}

fn read_file(file: &str) -> Result<String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn includes_do_not_move_line_numbers() {
        let on_disk = read_file("ramp.wgsl").unwrap();
        let expanded = read("ramp.wgsl").unwrap();
        assert!(expanded.contains("struct Frame"));
        assert!(!expanded.contains("#include \""));
        let line_of = |text: &str| text.lines().position(|l| l.starts_with("fn fs_main"));
        assert_eq!(line_of(&expanded), line_of(&on_disk));
    }
}
