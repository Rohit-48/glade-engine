//! Draws flowers and leaves.

use anyhow::Result;

use super::{DEPTH_FORMAT, MULTISAMPLE, Targets, mesh::vertex_layouts, scene::GpuScene, shader};
use crate::assets::gltf::MaterialKind;

const SHADER: &str = "foliage.wgsl";

pub struct FoliagePass {
    pipeline: wgpu::RenderPipeline,
    pipeline_layout: wgpu::PipelineLayout,
    output_format: wgpu::TextureFormat,
}

impl FoliagePass {
    pub fn new(
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        light_layout: &wgpu::BindGroupLayout,
        material_layout: &wgpu::BindGroupLayout,
        output_format: wgpu::TextureFormat,
    ) -> Result<Self> {
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("foliage"),
            bind_group_layouts: &[
                Some(frame_layout),
                Some(light_layout),
                Some(material_layout),
            ],
            immediate_size: 0,
        });
        Ok(Self {
            pipeline: create_pipeline(device, &pipeline_layout, output_format)?,
            pipeline_layout,
            output_format,
        })
    }

    pub fn reload_shader(&mut self, device: &wgpu::Device) -> Result<()> {
        self.pipeline = create_pipeline(device, &self.pipeline_layout, self.output_format)?;
        Ok(())
    }

    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        frame: &wgpu::BindGroup,
        scene: Option<&GpuScene>,
        timestamps: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("foliage"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &targets.color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: timestamps,
            ..Default::default()
        });
        if let Some(scene) = scene {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, frame, &[]);
            pass.set_bind_group(1, &scene.light_group, &[]);
            scene.draw_kind(&mut pass, MaterialKind::Foliage);
        }
    }
}

fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    output_format: wgpu::TextureFormat,
) -> Result<wgpu::RenderPipeline> {
    shader::build(device, SHADER, &shader::read(SHADER)?, |module| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("foliage"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &vertex_layouts(),
            },
            // Leaves are visible from both sides.
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                // Reversed depth: nearer means greater.
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                alpha_to_coverage_enabled: true,
                ..MULTISAMPLE
            },
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: output_format,
                    blend: None,
                    // Alpha only chooses samples. Writing it would make the picture see-through.
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    })
}
