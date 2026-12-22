//! Draws solid objects with the painterly material.

use anyhow::Result;

use super::{
    DEPTH_FORMAT, MULTISAMPLE, SCENE_FORMAT, Shared,
    mesh::{skinned_layouts, vertex_layouts},
    scene::GpuScene,
    shader,
};
use crate::assets::gltf::MaterialKind;

const SHADER: &str = "ramp.wgsl";

#[derive(Clone, PartialEq)]
struct Pipelines {
    still: wgpu::RenderPipeline,
    /// For things that follow a skeleton.
    skinned: wgpu::RenderPipeline,
}

pub struct OpaquePass {
    pipelines: Pipelines,
    // The layout is fixed, so bind groups stay valid when the shader is reloaded.
    layout: wgpu::PipelineLayout,
}

impl OpaquePass {
    pub fn new(shared: &Shared) -> Result<Self> {
        let layout = shared.pipeline_layout("opaque", Some(&shared.material_layout), None);
        Ok(Self {
            pipelines: create_pipelines(&shared.gpu.device, &layout, &shader::read(SHADER)?)?,
            layout,
        })
    }

    pub fn reload_shader(&mut self, device: &wgpu::Device) -> Result<()> {
        self.set_shader(device, &shader::read(SHADER)?)
    }

    /// Swaps in a new shader. If it doesn't compile, the old one stays.
    fn set_shader(&mut self, device: &wgpu::Device, source: &str) -> Result<()> {
        self.pipelines = create_pipelines(device, &self.layout, source)?;
        Ok(())
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, scene: &GpuScene) {
        for (skinned, pipeline) in [
            (false, &self.pipelines.still),
            (true, &self.pipelines.skinned),
        ] {
            pass.set_pipeline(pipeline);
            scene.draw_kind(pass, MaterialKind::Ramp, skinned);
        }
    }
}

/// How every solid material is drawn, whichever shader it uses.
pub fn solid_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    vertex: &str,
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
    fragment: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fragment),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vertex),
            compilation_options: Default::default(),
            buffers,
        },
        primitive: wgpu::PrimitiveState {
            cull_mode: Some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(DEPTH_TEST),
        multisample: MULTISAMPLE,
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fragment),
            compilation_options: Default::default(),
            targets: &[Some(SCENE_FORMAT.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Keeps what is nearest. Depth is reversed, so nearer means greater.
pub const DEPTH_TEST: wgpu::DepthStencilState = wgpu::DepthStencilState {
    format: DEPTH_FORMAT,
    depth_write_enabled: Some(true),
    depth_compare: Some(wgpu::CompareFunction::Greater),
    stencil: wgpu::StencilState {
        front: wgpu::StencilFaceState::IGNORE,
        back: wgpu::StencilFaceState::IGNORE,
        read_mask: 0,
        write_mask: 0,
    },
    bias: wgpu::DepthBiasState {
        constant: 0,
        slope_scale: 0.0,
        clamp: 0.0,
    },
};

fn create_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    source: &str,
) -> Result<Pipelines> {
    shader::build(device, SHADER, source, |module| Pipelines {
        still: solid_pipeline(
            device,
            layout,
            module,
            "vs_main",
            &vertex_layouts(),
            "fs_ramp",
        ),
        skinned: solid_pipeline(
            device,
            layout,
            module,
            "vs_skinned",
            &skinned_layouts(),
            "fs_ramp",
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::gpu::{Gpu, create_instance};

    #[test]
    fn broken_shader_keeps_the_old_pipeline() {
        let gpu = pollster::block_on(Gpu::new(create_instance(), None)).unwrap();
        let shared = Shared::new(gpu);
        let (gpu, mut pass) = (&shared.gpu, OpaquePass::new(&shared).unwrap());
        let good = shader::read(SHADER).unwrap();
        let before = pass.pipelines.clone();

        // One that doesn't parse, and one that parses but doesn't fit the pipeline.
        for broken in [
            good.replace("return vertex_out(in);", "return oops;"),
            good.replace("fn vs_main", "fn other_name"),
        ] {
            assert_ne!(broken, good);
            assert!(pass.set_shader(&gpu.device, &broken).is_err());
            assert!(pass.pipelines == before);
        }
        assert_eq!(gpu.error_count(), 0, "errors must be caught, not leaked");

        pass.set_shader(&gpu.device, &good).unwrap();
        assert!(pass.pipelines != before);
    }
}
