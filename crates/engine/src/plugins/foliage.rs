//! Flowers and leaves: thin, moved by the wind and cut out by their texture.

use anyhow::Result;
use bytemuck::{Pod, Zeroable};
use serde::{Deserialize, Serialize};

use crate::{
    assets::gltf::MaterialKind,
    color::Color,
    game::{Plugin, Setup},
    render::{
        self, DEPTH_TEST, Feature, GpuScene, MULTISAMPLE, SCENE_FORMAT, Shared, Stage, Uniform,
        View, shadow_pipeline, shape_pipeline, vertex_layouts,
    },
    style::{Panel, Section},
};

const SHADER: &str = "foliage.wgsl";

/// Draws `foliage` materials.
pub struct Foliage;

impl Plugin for Foliage {
    fn name(&self) -> &'static str {
        "Foliage"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        setup.style::<FoliageStyle>();
        setup.features.push(Box::new(|shared| {
            Ok(Box::new(FoliageFeature::new(shared)?))
        }));
        Ok(())
    }
}

/// Flowers and leaves. Their colours come from the models.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FoliageStyle {
    /// Brightness of the parts that are painted dark, usually near the root.
    pub shade: f32,
    /// How far plants move in the wind, compared to grass.
    pub sway: f32,
    /// How much sunlight shines through to the far side of a leaf, 0 to 1.
    pub through: f32,
    /// Tint of that light.
    pub through_color: Color,
}

impl Default for FoliageStyle {
    fn default() -> Self {
        Self {
            shade: 0.45,
            sway: 0.5,
            through: 0.7,
            through_color: Color::hex(0xe6f07a),
        }
    }
}

impl Section for FoliageStyle {
    const NAME: &str = "foliage";
    const TITLE: &str = "Flowers and leaves";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.slider("Dark parts", &mut self.shade, 0.0..=1.0);
        panel.slider("Sway", &mut self.sway, 0.0..=2.0);
        panel.slider("Light through", &mut self.through, 0.0..=1.0);
        panel.color("Tint of that light", &mut self.through_color);
    }
}

/// Must match `Foliage` in `foliage.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FoliageUniform {
    through_color: [f32; 3],
    through: f32,
    shade: f32,
    sway: f32,
    padding: [f32; 2],
}

struct Pipelines {
    leaves: wgpu::RenderPipeline,
    /// Leaves need their texture here too, to cut the shadow to shape.
    shadows: wgpu::RenderPipeline,
    shapes: wgpu::RenderPipeline,
}

struct FoliageFeature {
    pipelines: Pipelines,
    layout: wgpu::PipelineLayout,
    shadow_layout: wgpu::PipelineLayout,
    uniform: Uniform,
}

impl FoliageFeature {
    fn new(shared: &Shared) -> Result<Self> {
        let device = &shared.gpu.device;
        let uniform = Uniform::new(device, "foliage", &[0; size_of::<FoliageUniform>()]);
        let (material, own) = (Some(&shared.material_layout), Some(&uniform.layout));
        let layout = shared.pipeline_layout("foliage", material, own);
        let shadow_layout = shared.shadow_layout("foliage shadow", material, own);
        Ok(Self {
            pipelines: create_pipelines(device, &layout, &shadow_layout)?,
            layout,
            shadow_layout,
            uniform,
        })
    }
}

impl Feature for FoliageFeature {
    fn name(&self) -> &'static str {
        "foliage"
    }

    fn stage(&self) -> Stage {
        Stage::Solid
    }

    fn reload_shaders(&mut self, device: &wgpu::Device) -> Result<()> {
        self.pipelines = create_pipelines(device, &self.layout, &self.shadow_layout)?;
        Ok(())
    }

    fn prepare(&mut self, queue: &wgpu::Queue, view: &View) {
        let style: &FoliageStyle = view.style.get();
        let uniform = FoliageUniform {
            through_color: style.through_color.0,
            through: style.through,
            shade: style.shade,
            sway: style.sway,
            padding: [0.0; 2],
        };
        queue.write_buffer(&self.uniform.buffer, 0, bytemuck::bytes_of(&uniform));
    }

    fn draw_shadows(&self, pass: &mut wgpu::RenderPass<'_>, scene: &GpuScene) {
        pass.set_pipeline(&self.pipelines.shadows);
        pass.set_bind_group(3, &self.uniform.group, &[]);
        scene.draw_kind(pass, MaterialKind::Foliage, false);
    }

    fn draw_shapes(&self, pass: &mut wgpu::RenderPass<'_>, scene: &GpuScene) {
        pass.set_pipeline(&self.pipelines.shapes);
        pass.set_bind_group(3, &self.uniform.group, &[]);
        scene.draw_kind(pass, MaterialKind::Foliage, false);
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, scene: &GpuScene) {
        pass.set_pipeline(&self.pipelines.leaves);
        pass.set_bind_group(3, &self.uniform.group, &[]);
        scene.draw_kind(pass, MaterialKind::Foliage, false);
    }
}

fn create_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shadow_layout: &wgpu::PipelineLayout,
) -> Result<Pipelines> {
    render::build(device, SHADER, &render::read(SHADER)?, |module| {
        let buffers = vertex_layouts();
        let vertex = |entry| wgpu::VertexState {
            module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            buffers: &buffers,
        };
        let cut_out = wgpu::FragmentState {
            module,
            entry_point: Some("fs_shadow"),
            compilation_options: Default::default(),
            targets: &[],
        };
        let leaves = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("foliage"),
            layout: Some(layout),
            vertex: vertex("vs_main"),
            // Leaves are visible from both sides.
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(DEPTH_TEST),
            multisample: wgpu::MultisampleState {
                alpha_to_coverage_enabled: true,
                ..MULTISAMPLE
            },
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: SCENE_FORMAT,
                    blend: None,
                    // Alpha only chooses samples. Writing it would make the picture see-through.
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Pipelines {
            leaves,
            shapes: shape_pipeline(device, shadow_layout, module, "vs_shape", &buffers, None),
            shadows: shadow_pipeline(
                device,
                shadow_layout,
                vertex("vs_shadow"),
                None,
                Some(cut_out),
            ),
        }
    })
}
