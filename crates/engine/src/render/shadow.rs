//! Draws the scene's depth as seen from the sun. Later passes compare against it: anything
//! further from the sun than the stored depth is in shadow.

use anyhow::Result;

use super::{
    DEPTH_FORMAT, Shared, frame,
    mesh::{skinned_layouts, vertex_layouts},
    scene::GpuScene,
    shader,
};

const SHADER: &str = "shadow.wgsl";

struct Pipelines {
    solid: wgpu::RenderPipeline,
    skinned: wgpu::RenderPipeline,
}

pub struct ShadowPass {
    pipelines: Pipelines,
    layout: wgpu::PipelineLayout,
    pub map: wgpu::TextureView,
}

impl ShadowPass {
    pub fn new(shared: &Shared) -> Result<Self> {
        let device = &shared.gpu.device;
        let layout = shared.shadow_layout("shadow", None, None);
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
            pipelines: create_pipelines(device, &layout)?,
            layout,
            map: map.create_view(&Default::default()),
        })
    }

    pub fn reload_shader(&mut self, device: &wgpu::Device) -> Result<()> {
        self.pipelines = create_pipelines(device, &self.layout)?;
        Ok(())
    }

    /// Starts the pass. Features may add their own shadows to it.
    pub fn begin<'a>(
        &self,
        encoder: &'a mut wgpu::CommandEncoder,
        timestamps: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) -> wgpu::RenderPass<'a> {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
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
        })
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, scene: &GpuScene) {
        pass.set_pipeline(&self.pipelines.solid);
        scene.draw_depth(pass, false);
        pass.set_pipeline(&self.pipelines.skinned);
        scene.draw_depth(pass, true);
    }
}

/// How everything is drawn into the shadow map. Without a fragment shader it only writes depth.
pub fn shadow_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    vertex: wgpu::VertexState<'_>,
    cull_mode: Option<wgpu::Face>,
    fragment: Option<wgpu::FragmentState<'_>>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("shadow"),
        layout: Some(layout),
        vertex,
        primitive: wgpu::PrimitiveState {
            cull_mode,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            // Not reversed here. An orthographic depth is evenly spread, so reversing it would
            // gain nothing.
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
}

fn create_pipelines(device: &wgpu::Device, layout: &wgpu::PipelineLayout) -> Result<Pipelines> {
    shader::build(device, SHADER, &shader::read(SHADER)?, |module| {
        let pipeline = |vertex, buffers: &[_]| {
            let vertex = wgpu::VertexState {
                module,
                entry_point: Some(vertex),
                compilation_options: Default::default(),
                buffers,
            };
            shadow_pipeline(device, layout, vertex, Some(wgpu::Face::Back), None)
        };
        Pipelines {
            solid: pipeline("vs_main", &vertex_layouts()),
            skinned: pipeline("vs_skinned", &skinned_layouts()),
        }
    })
}
