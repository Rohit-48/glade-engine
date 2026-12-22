//! Draws the lantern: glass, liquid and glowing markings.

use anyhow::Result;

use super::{
    DEPTH_FORMAT, MULTISAMPLE, SCENE_FORMAT, Targets, mesh::vertex_layouts, scene::GpuScene, shader,
};
use crate::assets::gltf::MaterialKind;

const SHADER: &str = "glass.wgsl";

/// One pipeline per layer, from back to front. See-through things can't be sorted by the depth
/// buffer, but with one lantern the order is always the same.
type Pipelines = [(MaterialKind, wgpu::RenderPipeline); 5];

pub struct GlassPass {
    pipelines: Pipelines,
    pipeline_layout: wgpu::PipelineLayout,
    behind_layout: wgpu::BindGroupLayout,
}

impl GlassPass {
    pub fn new(
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        light_layout: &wgpu::BindGroupLayout,
        material_layout: &wgpu::BindGroupLayout,
    ) -> Result<Self> {
        let behind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("behind glass"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glass"),
            bind_group_layouts: &[
                Some(frame_layout),
                Some(light_layout),
                Some(material_layout),
                Some(&behind_layout),
            ],
            immediate_size: 0,
        });
        Ok(Self {
            pipelines: create_pipelines(device, &pipeline_layout)?,
            pipeline_layout,
            behind_layout,
        })
    }

    pub fn reload_shader(&mut self, device: &wgpu::Device) -> Result<()> {
        self.pipelines = create_pipelines(device, &self.pipeline_layout)?;
        Ok(())
    }

    /// Lets the glass read the picture that it bends.
    pub fn read_behind(
        &self,
        device: &wgpu::Device,
        behind: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("behind glass"),
            layout: &self.behind_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(behind),
            }],
        })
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
            label: Some("glass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &targets.color,
                depth_slice: None,
                resolve_target: Some(&targets.resolved),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Discard,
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
            pass.set_bind_group(0, frame, &[]);
            pass.set_bind_group(1, &scene.light_group, &[]);
            pass.set_bind_group(3, &targets.behind_glass, &[]);
            for (kind, pipeline) in &self.pipelines {
                pass.set_pipeline(pipeline);
                scene.draw_kind(&mut pass, *kind);
            }
        }
    }
}

fn create_pipelines(device: &wgpu::Device, layout: &wgpu::PipelineLayout) -> Result<Pipelines> {
    shader::build(device, SHADER, &shader::read(SHADER)?, |module| {
        let pipeline = |fragment, cull_mode, writes_depth| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &vertex_layouts(),
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(writes_depth),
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
                    targets: &[Some(wgpu::ColorTargetState {
                        format: SCENE_FORMAT,
                        // The shaders multiply colour by cover themselves. That lets a highlight
                        // add light without hiding what is behind it.
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let (front, back) = (Some(wgpu::Face::Front), Some(wgpu::Face::Back));
        [
            (MaterialKind::Glass, pipeline("fs_back", front, false)),
            // Writes depth, so that its inside only shows where the near side was cut away.
            (MaterialKind::Liquid, pipeline("fs_liquid", back, true)),
            (MaterialKind::Liquid, pipeline("fs_surface", front, false)),
            (MaterialKind::Glow, pipeline("fs_glow", None, false)),
            // Depth of field should blur the lantern by its own distance, not by the wall's.
            (MaterialKind::Glass, pipeline("fs_front", back, true)),
        ]
    })
}
