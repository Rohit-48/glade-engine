//! Dust that floats in rooms and shows where the sun shines in.

use anyhow::Result;
use bytemuck::{Pod, Zeroable};
use serde::{Deserialize, Serialize};

use crate::{
    color::Color,
    game::{Plugin, Setup},
    render::{
        self, DEPTH_TEST, Feature, GpuScene, MULTISAMPLE, SCENE_FORMAT, Shared, Stage, Uniform,
        View,
    },
    style::{Panel, Section, mix},
};

const SHADER: &str = "dust.wgsl";

/// Shows dust in the light pool, wherever there is a roof above.
pub struct Dust;

impl Plugin for Dust {
    fn name(&self) -> &'static str {
        "Dust"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        setup.style::<DustStyle>();
        setup
            .features
            .push(Box::new(|shared| Ok(Box::new(DustFeature::new(shared)?))));
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DustStyle {
    pub color: Color,
    /// How visible it is, from 0 to 1.
    pub opacity: f32,
    /// How many motes there are around the camera. Only those in the sun can be seen.
    pub amount: f32,
    /// Radius of one, in world units.
    pub size: f32,
    pub speed: f32,
}

impl Default for DustStyle {
    fn default() -> Self {
        Self {
            color: Color::hex(0xfff3d6),
            opacity: 0.8,
            amount: 1500.0,
            size: 0.0025,
            speed: 0.5,
        }
    }
}

impl Section for DustStyle {
    const NAME: &str = "dust";
    const TITLE: &str = "Dust in the sun";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.color("Colour", &mut self.color);
        panel.slider("Opacity", &mut self.opacity, 0.0..=1.0);
        panel.slider("Amount", &mut self.amount, 0.0..=8000.0);
        panel.slider("Size", &mut self.size, 0.0005..=0.02);
        panel.slider("Speed", &mut self.speed, 0.0..=3.0);
    }

    fn blend(&self, next: &Self, t: f32) -> Self {
        Self {
            color: self.color.mix(next.color, t),
            opacity: mix(self.opacity, next.opacity, t),
            amount: mix(self.amount, next.amount, t),
            size: mix(self.size, next.size, t),
            speed: self.speed,
        }
    }
}

/// Must match `Dust` in `dust.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DustUniform {
    color: [f32; 3],
    opacity: f32,
    size: f32,
    speed: f32,
    padding: [f32; 2],
}

struct DustFeature {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::PipelineLayout,
    uniform: Uniform,
    motes: u32,
}

impl DustFeature {
    fn new(shared: &Shared) -> Result<Self> {
        let device = &shared.gpu.device;
        let uniform = Uniform::new(device, "dust", &[0; size_of::<DustUniform>()]);
        let layout = shared.pipeline_layout("dust", None, Some(&uniform.layout));
        Ok(Self {
            pipeline: create_pipeline(device, &layout)?,
            layout,
            uniform,
            motes: 0,
        })
    }
}

impl Feature for DustFeature {
    fn name(&self) -> &'static str {
        "dust"
    }

    fn stage(&self) -> Stage {
        Stage::SeeThrough
    }

    fn needs_cover(&self) -> bool {
        true
    }

    fn reload_shaders(&mut self, device: &wgpu::Device) -> Result<()> {
        self.pipeline = create_pipeline(device, &self.layout)?;
        Ok(())
    }

    fn prepare(&mut self, queue: &wgpu::Queue, view: &View) {
        let style: &DustStyle = view.style.get();
        self.motes = style.amount.max(0.0) as u32;
        let uniform = DustUniform {
            color: style.color.0,
            opacity: style.opacity,
            size: style.size,
            speed: style.speed,
            padding: [0.0; 2],
        };
        queue.write_buffer(&self.uniform.buffer, 0, bytemuck::bytes_of(&uniform));
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, _: &GpuScene) {
        if self.motes > 0 {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(3, &self.uniform.group, &[]);
            pass.draw(0..6, 0..self.motes);
        }
    }
}

fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
) -> Result<wgpu::RenderPipeline> {
    render::build(device, SHADER, &render::read(SHADER)?, |module| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("dust"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs_dust"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                depth_write_enabled: Some(false),
                ..DEPTH_TEST
            }),
            multisample: MULTISAMPLE,
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("fs_dust"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: SCENE_FORMAT,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    })
}
