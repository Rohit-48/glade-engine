//! Draws solid objects into the colour and depth targets.

use anyhow::Result;

use super::{
    DEPTH_FORMAT, MULTISAMPLE, Targets,
    mesh::{skinned_layouts, vertex_layouts},
    scene::{GpuScene, light_layout, material_layout},
    shader,
};
use crate::{assets::gltf::MaterialKind, color::Color};

const SHADER: &str = "ramp.wgsl";

/// One pipeline per material kind. They only differ in their fragment shader.
#[derive(Clone, PartialEq)]
struct Pipelines {
    ramp: wgpu::RenderPipeline,
    /// The ramp material on something that follows a skeleton.
    skinned: wgpu::RenderPipeline,
    terrain: wgpu::RenderPipeline,
    moss_rock: wgpu::RenderPipeline,
}

pub struct OpaquePass {
    pipelines: Pipelines,
    // Layouts are fixed, so bind groups stay valid when the shader is reloaded.
    pipeline_layout: wgpu::PipelineLayout,
    pub material_layout: wgpu::BindGroupLayout,
    pub light_layout: wgpu::BindGroupLayout,
    output_format: wgpu::TextureFormat,
}

impl OpaquePass {
    pub fn new(
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        output_format: wgpu::TextureFormat,
    ) -> Result<Self> {
        let material_layout = material_layout(device);
        let light_layout = light_layout(device);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("opaque"),
            bind_group_layouts: &[
                Some(frame_layout),
                Some(&light_layout),
                Some(&material_layout),
            ],
            immediate_size: 0,
        });
        let pipelines = create_pipelines(
            device,
            &pipeline_layout,
            output_format,
            &shader::read(SHADER)?,
        )?;
        Ok(Self {
            pipelines,
            pipeline_layout,
            material_layout,
            light_layout,
            output_format,
        })
    }

    pub fn reload_shader(&mut self, device: &wgpu::Device) -> Result<()> {
        self.set_shader(device, &shader::read(SHADER)?)
    }

    /// Swaps in a new shader. If it doesn't compile, the old one stays.
    fn set_shader(&mut self, device: &wgpu::Device, source: &str) -> Result<()> {
        self.pipelines =
            create_pipelines(device, &self.pipeline_layout, self.output_format, source)?;
        Ok(())
    }

    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        background: Color,
        frame: &wgpu::BindGroup,
        scene: Option<&GpuScene>,
        timestamps: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        let [r, g, b] = background.0.map(f64::from);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("opaque"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &targets.color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth,
                depth_ops: Some(wgpu::Operations {
                    // Depth is reversed, so 0 is infinitely far away.
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: timestamps,
            ..Default::default()
        });
        if let Some(scene) = scene {
            pass.set_bind_group(0, frame, &[]);
            pass.set_bind_group(1, &scene.light_group, &[]);
            scene.draw(&mut pass, |kind, skinned| match kind {
                MaterialKind::Ramp if skinned => &self.pipelines.skinned,
                MaterialKind::Ramp => &self.pipelines.ramp,
                MaterialKind::Terrain => &self.pipelines.terrain,
                MaterialKind::MossRock => &self.pipelines.moss_rock,
                _ => unreachable!("{kind:?} has its own pass"),
            });
        }
    }
}

fn create_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    output_format: wgpu::TextureFormat,
    source: &str,
) -> Result<Pipelines> {
    shader::build(device, SHADER, source, |module| {
        let pipeline = |vertex, buffers: &[_], fragment| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("opaque"),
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
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(true),
                    // Reversed depth: nearer means greater.
                    depth_compare: Some(wgpu::CompareFunction::Greater),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: MULTISAMPLE,
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(output_format.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Pipelines {
            ramp: pipeline("vs_main", &vertex_layouts(), "fs_ramp"),
            skinned: pipeline("vs_skinned", &skinned_layouts(), "fs_ramp"),
            terrain: pipeline("vs_main", &vertex_layouts(), "fs_terrain"),
            moss_rock: pipeline("vs_main", &vertex_layouts(), "fs_moss_rock"),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{
        frame::Frame,
        gpu::{Gpu, create_instance},
    };

    #[test]
    fn broken_shader_keeps_the_old_pipeline() {
        let gpu = pollster::block_on(Gpu::new(create_instance(), None)).unwrap();
        let mut pass = OpaquePass::new(
            &gpu.device,
            &Frame::new(&gpu.device).layout,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        )
        .unwrap();
        let good = shader::read(SHADER).unwrap();
        let before = pass.pipelines.clone();

        // One that doesn't parse, and one that parses but doesn't fit the pipeline.
        for broken in [
            good.replace("return out;", "return oops;"),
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
