//! Draws the scene's depth as seen from the sun. Later passes compare against it: anything
//! further from the sun than the stored depth is in shadow.

use anyhow::Result;

use crate::assets::gltf::MaterialKind;

use super::{
    DEPTH_FORMAT, frame,
    mesh::{skinned_layouts, vertex_layouts},
    scene::GpuScene,
    shader,
};

const SHADER: &str = "shadow.wgsl";

struct Pipelines {
    solid: wgpu::RenderPipeline,
    skinned: wgpu::RenderPipeline,
    /// Leaves need their texture, to cut the shadow to shape.
    foliage: wgpu::RenderPipeline,
}

pub struct ShadowPass {
    pipelines: Pipelines,
    solid_layout: wgpu::PipelineLayout,
    foliage_layout: wgpu::PipelineLayout,
    pub map: wgpu::TextureView,
}

impl ShadowPass {
    pub fn new(
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        material_layout: &wgpu::BindGroupLayout,
    ) -> Result<Self> {
        let layout = |groups: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("shadow"),
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        };
        let solid_layout = layout(&[Some(frame_layout)]);
        // Group 1 holds the shadow map, which can't be read while it is being drawn.
        let foliage_layout = layout(&[Some(frame_layout), None, Some(material_layout)]);
        let map = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow map"),
            size: wgpu::Extent3d {
                width: frame::SHADOW_MAP_SIZE,
                height: frame::SHADOW_MAP_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        Ok(Self {
            pipelines: create_pipelines(device, &solid_layout, &foliage_layout)?,
            solid_layout,
            foliage_layout,
            map: map.create_view(&Default::default()),
        })
    }

    pub fn reload_shader(&mut self, device: &wgpu::Device) -> Result<()> {
        self.pipelines = create_pipelines(device, &self.solid_layout, &self.foliage_layout)?;
        Ok(())
    }

    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &wgpu::BindGroup,
        scene: &GpuScene,
        timestamps: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shadow"),
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.map,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: timestamps,
            ..Default::default()
        });
        pass.set_pipeline(&self.pipelines.solid);
        pass.set_bind_group(0, frame, &[]);
        scene.draw_depth(&mut pass, false);
        pass.set_pipeline(&self.pipelines.skinned);
        scene.draw_depth(&mut pass, true);
        pass.set_pipeline(&self.pipelines.foliage);
        scene.draw_kind(&mut pass, MaterialKind::Foliage);
    }
}

fn create_pipelines(
    device: &wgpu::Device,
    solid_layout: &wgpu::PipelineLayout,
    foliage_layout: &wgpu::PipelineLayout,
) -> Result<Pipelines> {
    shader::build(device, SHADER, &shader::read(SHADER)?, |module| {
        let pipeline = |layout, vertex, buffers: &[_], cull_mode, fragment| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("shadow"),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(true),
                    // Not reversed here. An orthographic depth is evenly spread, so reversing it
                    // would gain nothing.
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    // Pushes steep surfaces away from the sun, against self-shadowing.
                    bias: wgpu::DepthBiasState {
                        constant: 0,
                        slope_scale: 2.0,
                        clamp: 0.0,
                    },
                }),
                multisample: Default::default(),
                fragment,
                multiview_mask: None,
                cache: None,
            })
        };
        Pipelines {
            solid: pipeline(
                solid_layout,
                "vs_main",
                &vertex_layouts(),
                Some(wgpu::Face::Back),
                None,
            ),
            skinned: pipeline(
                solid_layout,
                "vs_skinned",
                &skinned_layouts(),
                Some(wgpu::Face::Back),
                None,
            ),
            foliage: pipeline(
                foliage_layout,
                "vs_foliage",
                &vertex_layouts(),
                None,
                Some(wgpu::FragmentState {
                    module,
                    entry_point: Some("fs_foliage"),
                    compilation_options: Default::default(),
                    targets: &[],
                }),
            ),
        }
    })
}
