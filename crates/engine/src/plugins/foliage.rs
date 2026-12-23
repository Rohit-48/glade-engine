//! Flowers and leaves: thin, moved by the wind and cut out by their texture.

use anyhow::Result;
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use hecs::World;
use serde::{Deserialize, Serialize};

use crate::{
    assets::gltf::MaterialKind,
    color::Color,
    game::{Context, Plugin, Setup},
    render::{
        self, DEPTH_TEST, Feature, GpuScene, MULTISAMPLE, SCENE_FORMAT, Shared, Stage, Uniform,
        View, drop_layouts, shadow_pipeline, shape_pipeline, vertex_layouts,
    },
    style::{Panel, Section},
    time::{STEP, approach},
    transform::{Before, Transform, between},
};

const SHADER: &str = "foliage.wgsl";
/// Must match `foliage.wgsl`.
const MAX_RUSTLERS: usize = 8;

/// Draws `foliage` materials.
pub struct Foliage;

impl Plugin for Foliage {
    fn name(&self) -> &'static str {
        "Foliage"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        setup.style::<FoliageStyle>();
        setup.component::<Rustles>("rustles");
        setup.features.push(Box::new(|shared| {
            Ok(Box::new(FoliageFeature::new(shared)?))
        }));
        Ok(())
    }

    fn step(&mut self, world: &mut World, _: &mut Context) {
        type Moving<'a> = (
            &'a mut Rustles,
            &'a Transform,
            Option<&'a Before<Transform>>,
        );
        for (rustles, now, before) in world.query_mut::<Moving>() {
            let moved = before.map_or(0.0, |before| before.0.position.distance(now.position));
            let pace = (moved / STEP / FULL_PACE).min(1.0);
            // Leaves start to move at once, and take a moment to come to rest.
            let speed = if pace > rustles.stir { 12.0 } else { 2.5 };
            rustles.stir += (pace - rustles.stir) * approach(speed);
        }
    }
}

/// Whoever is this fast moves leaves as much as they can, in units per second.
const FULL_PACE: f32 = 1.5;

/// Leaves near an object with this component make room for it. A picture shows the nearest eight.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rustles {
    /// How far away leaves still feel it, and how high above its origin.
    pub reach: f32,
    pub height: f32,
    /// How far the nearest leaves move, in world units.
    pub push: f32,
    /// How much it moves now, from 0 to 1.
    #[serde(skip)]
    stir: f32,
}

impl Default for Rustles {
    fn default() -> Self {
        Self {
            reach: 0.8,
            height: 1.8,
            push: 0.12,
            stir: 0.0,
        }
    }
}

/// Drops of water on an object, from 0 to 1. They need the plugin `Foliage`, but sit on solid things too.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Wet(pub f32);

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
    /// Radius of a drop on something `Wet`, in world units.
    pub drop_size: f32,
}

impl Default for FoliageStyle {
    fn default() -> Self {
        Self {
            shade: 0.45,
            sway: 0.5,
            through: 0.7,
            through_color: Color::hex(0xe6f07a),
            drop_size: 0.005,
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
        panel.slider("Size of drops", &mut self.drop_size, 0.0..=0.02);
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
    drop_size: f32,
    rustler_count: u32,
    rustlers: [RustlerUniform; MAX_RUSTLERS],
}

/// Must match `Rustler` in `foliage.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct RustlerUniform {
    place: Vec3,
    reach: f32,
    height: f32,
    push: f32,
    stir: f32,
    padding: f32,
}

/// Those that are nearest to the camera.
fn rustlers(view: &View) -> Vec<RustlerUniform> {
    type Rustling<'a> = (&'a Rustles, &'a Transform, Option<&'a Before<Transform>>);
    let mut all = view.world.query::<Rustling>();
    let all = all.iter().map(|(rustles, now, before)| RustlerUniform {
        place: between(before, now, view.alpha).position,
        reach: rustles.reach.max(0.01),
        height: rustles.height,
        push: rustles.push,
        stir: rustles.stir,
        padding: 0.0,
    });
    let mut all: Vec<_> = all.collect();
    let away = |one: &RustlerUniform| one.place.distance_squared(view.camera.position);
    all.sort_by(|a, b| away(a).total_cmp(&away(b)));
    all.truncate(MAX_RUSTLERS);
    all
}

struct Pipelines {
    leaves: wgpu::RenderPipeline,
    /// Leaves need their texture here too, to cut the shadow to shape.
    shadows: wgpu::RenderPipeline,
    shapes: wgpu::RenderPipeline,
    /// On leaves, and on what doesn't move in the wind.
    drops: wgpu::RenderPipeline,
    still_drops: wgpu::RenderPipeline,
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
        let near = rustlers(view);
        let mut slots = [RustlerUniform::default(); MAX_RUSTLERS];
        slots[..near.len()].copy_from_slice(&near);
        let uniform = FoliageUniform {
            through_color: style.through_color.0,
            through: style.through,
            shade: style.shade,
            sway: style.sway,
            drop_size: style.drop_size,
            rustler_count: near.len() as u32,
            rustlers: slots,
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
        if scene.has_wet_things() {
            pass.set_pipeline(&self.pipelines.drops);
            scene.draw_drops(pass, |kind| kind == MaterialKind::Foliage);
            pass.set_pipeline(&self.pipelines.still_drops);
            scene.draw_drops(pass, MaterialKind::is_solid);
        }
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
        let drops = |entry, layout, buffers: &[_]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("drops"),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    buffers,
                    ..vertex(entry)
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    depth_write_enabled: Some(false),
                    ..DEPTH_TEST
                }),
                multisample: MULTISAMPLE,
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some("fs_drop"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: SCENE_FORMAT,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::COLOR,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Pipelines {
            leaves,
            drops: drops("vs_drop", layout, &drop_layouts()),
            still_drops: drops("vs_still_drop", layout, &drop_layouts()),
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
