//! Grass and moss: the blades, and the surfaces they grow on.

use anyhow::Result;
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use wgpu::util::DeviceExt;

use super::meadow::{Blade, Chunk, Meadow};
use crate::{
    assets::gltf::MaterialKind,
    camera::Frustum,
    color::Color,
    game::{Plugin, Setup},
    render::{
        self, DEPTH_TEST, Feature, GpuScene, MULTISAMPLE, SCENE_FORMAT, Shared, Stage, Uniform,
        View, solid_pipeline, vertex_layouts,
    },
    scene::Scene,
    style::{Panel, Section},
    transform::{Before, Transform, between},
};

/// Grass on `terrain` materials and moss on `moss_rock` materials. The scene file says how many
/// blades there are, in `growth`.
pub struct Grass;

impl Plugin for Grass {
    fn name(&self) -> &'static str {
        "Grass"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        setup.component::<BendsGrass>("bends_grass");
        setup.style::<GrassStyle>();
        setup.style::<Moss>();
        setup
            .features
            .push(Box::new(|shared| Ok(Box::new(GrassFeature::new(shared)?))));
        Ok(())
    }
}

/// Grass makes room for an object with this component. Only one in a scene can have it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BendsGrass {}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GrassStyle {
    /// Colour near the ground, also used for the soil between blades.
    pub root: Color,
    pub tip: Color,
    /// Tip colour of the few tall blades.
    pub pale: Color,
    /// How far the root colour reaches up the blade. 1 is an even blend, higher keeps more dark.
    pub gradient: f32,
    /// Share of the planted blades that is shown, 0 to 1.
    pub amount: f32,
    /// Length and width of an average blade in world units.
    pub height: f32,
    pub width: f32,
    /// How far blades curve over by themselves, in radians from root to tip.
    pub bend: f32,
    /// Distance from the camera where blades start to thin out, and where the last one is gone.
    pub fade_start: f32,
    pub fade_end: f32,
    /// Beyond this distance a blade is a single triangle.
    pub detail_distance: f32,
    /// How far blades next to something with `BendsGrass` lean away from it, in radians, and how far that reaches.
    pub push: f32,
    pub push_radius: f32,
}

impl Default for GrassStyle {
    fn default() -> Self {
        Self {
            root: Color::hex(0x0d2c1a),
            tip: Color::hex(0x5a9434),
            pale: Color::hex(0x9fb868),
            gradient: 2.0,
            amount: 0.75,
            height: 1.1,
            width: 0.12,
            bend: 1.2,
            fade_start: 14.0,
            fade_end: 45.0,
            detail_distance: 16.0,
            push: 2.4,
            push_radius: 1.9,
        }
    }
}

impl Section for GrassStyle {
    const NAME: &str = "grass";
    const TITLE: &str = "Grass";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.color("Root", &mut self.root);
        panel.color("Tip", &mut self.tip);
        panel.color("Tall blades", &mut self.pale);
        panel.slider("Dark roots", &mut self.gradient, 0.2..=4.0);
        panel.slider("Amount", &mut self.amount, 0.0..=1.0);
        panel.slider("Height", &mut self.height, 0.1..=2.0);
        panel.slider("Width", &mut self.width, 0.01..=0.3);
        panel.slider("Bend", &mut self.bend, 0.0..=2.0);
        panel.slider("Makes room", &mut self.push, 0.0..=3.0);
        panel.slider("Room size", &mut self.push_radius, 0.1..=4.0);
        panel.slider("Thins from", &mut self.fade_start, 0.0..=60.0);
        panel.slider("Gone at", &mut self.fade_end, 1.0..=80.0);
        panel.slider("Full detail to", &mut self.detail_distance, 0.0..=60.0);
    }
}

/// Grows on up-facing parts of rocks, and on terrain where green is painted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Moss {
    pub root: Color,
    pub tip: Color,
    /// 0 covers nothing, 1 covers everything that doesn't face down.
    pub coverage: f32,
    /// Width of the fade between moss and rock.
    pub softness: f32,
    pub height: f32,
}

impl Default for Moss {
    fn default() -> Self {
        Self {
            root: Color::hex(0x2c4a16),
            tip: Color::hex(0x73903c),
            coverage: 0.33,
            softness: 0.12,
            height: 0.14,
        }
    }
}

impl Section for Moss {
    const NAME: &str = "moss";
    const TITLE: &str = "Moss";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.color("Root", &mut self.root);
        panel.color("Tip", &mut self.tip);
        panel.slider("Coverage", &mut self.coverage, 0.0..=1.0);
        panel.slider("Edge softness", &mut self.softness, 0.0..=0.5);
        panel.slider("Height", &mut self.height, 0.0..=0.4);
    }
}

const BLADE_SHADER: &str = "grass.wgsl";
const GROUND_SHADER: &str = "ground.wgsl";
/// Vertex numbers for a full blade and for a single triangle, see `vs_main`.
const NEAR_VERTICES: std::ops::Range<u32> = 0..7;
const FAR_VERTICES: std::ops::Range<u32> = 7..10;
/// Must match `SHRINK` in `grass.wgsl`.
const SHRINK: f32 = 0.15;

const BLADE_ATTRIBUTES: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm16x2, 2 => Snorm8x4, 3 => Unorm8x4];

/// All blades of a scene on the GPU.
pub struct GrassField {
    blades: wgpu::Buffer,
    chunks: Vec<Chunk>,
}

impl GrassField {
    pub fn new(device: &wgpu::Device, meadow: Meadow) -> Self {
        log::info!(
            "{} blades in {} chunks",
            meadow.blades.len(),
            meadow.chunks.len()
        );
        Self {
            blades: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("blades"),
                contents: bytemuck::cast_slice(&meadow.blades),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            chunks: meadow.chunks,
        }
    }
}

/// Must match `Growth` in `growth.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GrowthUniform {
    moss_root: [f32; 3],
    moss_coverage: f32,
    moss_tip: [f32; 3],
    moss_softness: f32,
    grass_root: [f32; 3],
    grass_height: f32,
    grass_tip: [f32; 3],
    grass_width: f32,
    grass_pale: [f32; 3],
    grass_bend: f32,
    fade_start: f32,
    fade_end: f32,
    grass_amount: f32,
    tuft_height: f32,
    pusher: Vec3,
    push: f32,
    push_radius: f32,
    grass_gradient: f32,
    padding: [f32; 2],
}

impl GrowthUniform {
    fn new(view: &View) -> Self {
        let (grass, moss) = (view.style.get::<GrassStyle>(), view.style.get::<Moss>());
        type Pusher<'a> = (&'a BendsGrass, &'a Transform, Option<&'a Before<Transform>>);
        let mut pushers = view.world.query::<Pusher>();
        let pusher = pushers
            .iter()
            .next()
            .map(|(_, now, before)| between(before, now, view.alpha).position);
        Self {
            moss_root: moss.root.0,
            moss_coverage: moss.coverage,
            moss_tip: moss.tip.0,
            // smoothstep needs a width above zero.
            moss_softness: moss.softness.max(0.001),
            grass_root: grass.root.0,
            grass_height: grass.height,
            grass_tip: grass.tip.0,
            grass_width: grass.width,
            grass_pale: grass.pale.0,
            grass_bend: grass.bend,
            fade_start: grass.fade_start,
            fade_end: grass.fade_end.max(grass.fade_start + 0.001),
            grass_amount: grass.amount,
            tuft_height: moss.height,
            pusher: pusher.unwrap_or_default(),
            push: pusher.map_or(0.0, |_| grass.push),
            push_radius: grass.push_radius.max(0.01),
            grass_gradient: grass.gradient.max(0.01),
            padding: [0.0; 2],
        }
    }
}

/// Where the camera is and what it can see.
struct Eye {
    frustum: Frustum,
    position: Vec3,
}

/// One draw call: which vertices, and which blades.
type Draw = (std::ops::Range<u32>, std::ops::Range<u32>);

struct GrassFeature {
    blades: wgpu::RenderPipeline,
    blade_layout: wgpu::PipelineLayout,
    ground: Ground,
    ground_layout: wgpu::PipelineLayout,
    uniform: Uniform,
    field: Option<GrassField>,
    /// What to draw in this frame.
    draws: Vec<Draw>,
}

struct Ground {
    terrain: wgpu::RenderPipeline,
    moss_rock: wgpu::RenderPipeline,
}

impl GrassFeature {
    fn new(shared: &Shared) -> Result<Self> {
        let device = &shared.gpu.device;
        let uniform = Uniform::new(device, "growth", &[0; size_of::<GrowthUniform>()]);
        let own = Some(&uniform.layout);
        let blade_layout = shared.pipeline_layout("grass", None, own);
        let ground_layout = shared.pipeline_layout("ground", Some(&shared.material_layout), own);
        Ok(Self {
            blades: create_blades(device, &blade_layout)?,
            blade_layout,
            ground: create_ground(device, &ground_layout)?,
            ground_layout,
            uniform,
            field: None,
            draws: Vec::new(),
        })
    }
}

impl Feature for GrassFeature {
    fn name(&self) -> &'static str {
        "grass"
    }

    fn stage(&self) -> Stage {
        Stage::Solid
    }

    fn reload_shaders(&mut self, device: &wgpu::Device) -> Result<()> {
        let blades = create_blades(device, &self.blade_layout)?;
        self.ground = create_ground(device, &self.ground_layout)?;
        self.blades = blades;
        Ok(())
    }

    fn set_scene(&mut self, shared: &Shared, scene: &Scene) {
        let meadow = Meadow::grow(scene);
        // The GPU has no empty buffers.
        self.field =
            (!meadow.blades.is_empty()).then(|| GrassField::new(&shared.gpu.device, meadow));
    }

    fn prepare(&mut self, queue: &wgpu::Queue, view: &View) {
        let uniform = GrowthUniform::new(view);
        queue.write_buffer(&self.uniform.buffer, 0, bytemuck::bytes_of(&uniform));
        let eye = Eye {
            frustum: Frustum::new(view.camera.view_proj(view.aspect)),
            position: view.camera.position,
        };
        let style = view.style.get();
        let chunks = self.field.iter().flat_map(|field| &field.chunks);
        self.draws.clear();
        self.draws.extend(chunks.filter_map(|chunk| {
            let (vertices, count) = plan(chunk, style, &eye);
            (count > 0).then(|| (vertices, chunk.first..chunk.first + count))
        }));
    }

    fn draw_surfaces(&self, pass: &mut wgpu::RenderPass<'_>, scene: &GpuScene) {
        pass.set_bind_group(3, &self.uniform.group, &[]);
        // Rocks first, so that the ground behind them is not shaded for nothing.
        pass.set_pipeline(&self.ground.moss_rock);
        scene.draw_kind(pass, MaterialKind::MossRock, false);
        pass.set_pipeline(&self.ground.terrain);
        scene.draw_kind(pass, MaterialKind::Terrain, false);
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, _: &GpuScene) {
        let Some(field) = &self.field else { return };
        pass.set_pipeline(&self.blades);
        pass.set_bind_group(3, &self.uniform.group, &[]);
        pass.set_vertex_buffer(0, field.blades.slice(..));
        for (vertices, blades) in &self.draws {
            pass.draw(vertices.clone(), blades.clone());
        }
    }
}

/// Which vertices to use for a chunk, and how many of its blades to draw.
fn plan(chunk: &Chunk, style: &GrassStyle, eye: &Eye) -> (std::ops::Range<u32>, u32) {
    // Blades reach beyond their roots. The tallest are a bit less than twice the style's height.
    let reach = Vec3::splat(style.height * 2.0);
    if !eye.frustum.sees_box(chunk.min - reach, chunk.max + reach) {
        return (NEAR_VERTICES, 0);
    }
    // Measured to the nearest point, so no blade in the chunk is dropped too early.
    let nearest = eye.position.clamp(chunk.min, chunk.max);
    let distance = eye.position.distance(nearest);
    let share = (kept_share(style, distance) * (1.0 + SHRINK)).clamp(0.0, 1.0);
    let vertices = if distance < style.detail_distance {
        NEAR_VERTICES
    } else {
        FAR_VERTICES
    };
    (vertices, (share * chunk.count as f32).ceil() as u32)
}

/// How many blades are left at this distance, 0 to 1. Must match `kept` in `grass.wgsl`.
fn kept_share(style: &GrassStyle, distance: f32) -> f32 {
    let end = style.fade_end.max(style.fade_start + 0.001);
    let t = ((distance - style.fade_start) / (end - style.fade_start)).clamp(0.0, 1.0);
    style.amount * (1.0 - t * t * (3.0 - 2.0 * t))
}

fn create_ground(device: &wgpu::Device, layout: &wgpu::PipelineLayout) -> Result<Ground> {
    let source = render::read(GROUND_SHADER)?;
    render::build(device, GROUND_SHADER, &source, |module| {
        let pipeline = |fragment| {
            solid_pipeline(
                device,
                layout,
                module,
                "vs_main",
                &vertex_layouts(),
                fragment,
            )
        };
        Ground {
            terrain: pipeline("fs_terrain"),
            moss_rock: pipeline("fs_moss_rock"),
        }
    })
}

fn create_blades(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
) -> Result<wgpu::RenderPipeline> {
    let source = render::read(BLADE_SHADER)?;
    render::build(device, BLADE_SHADER, &source, |module| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("grass"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Blade>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &BLADE_ATTRIBUTES,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                // Blades are visible from both sides.
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(DEPTH_TEST),
            multisample: MULTISAMPLE,
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(SCENE_FORMAT.into())],
            }),
            multiview_mask: None,
            cache: None,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Camera;

    #[test]
    fn far_chunks_get_fewer_and_simpler_blades() {
        let style = GrassStyle {
            amount: 1.0,
            fade_start: 10.0,
            fade_end: 40.0,
            detail_distance: 15.0,
            ..Default::default()
        };
        let camera = Camera::looking_at(Vec3::Y, Vec3::new(0.0, 1.0, -1.0), 0.6);
        let eye = Eye {
            frustum: Frustum::new(camera.view_proj(1.5)),
            position: camera.position,
        };
        let at = |z: f32| {
            let chunk = Chunk {
                first: 0,
                count: 1000,
                min: Vec3::new(-2.0, 0.0, -z - 2.0),
                max: Vec3::new(2.0, 0.0, -z + 2.0),
            };
            plan(&chunk, &style, &eye)
        };
        assert_eq!(at(5.0), (NEAR_VERTICES, 1000));
        let (vertices, count) = at(30.0);
        assert_eq!(vertices, FAR_VERTICES);
        assert!((1..800).contains(&count), "{count}");
        assert_eq!(at(50.0).1, 0, "faded out");
        assert_eq!(at(-20.0).1, 0, "behind the camera");
    }
}
