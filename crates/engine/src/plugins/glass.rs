//! Glass vessels with something inside, and things that glow.

use anyhow::Result;
use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::{
    assets::gltf::MaterialKind,
    color::Color,
    game::{Plugin, Setup},
    render::{
        self, Attached, DEPTH_TEST, Feature, GpuScene, MULTISAMPLE, SCENE_FORMAT, Shared, Stage,
        Uniform, View, vertex_layouts,
    },
    scene::{Placed, Scene},
    style::{Panel, Section, mix},
    transform::{Before, Blend, between},
};

const SHADER: &str = "glass.wgsl";

/// Draws `glass`, `filling`, `glow` and `window` materials. A scene can have one vessel with a
/// `Filling`.
pub struct Glass;

impl Plugin for Glass {
    fn name(&self) -> &'static str {
        "Glass"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        setup.component::<Filling>("filling");
        setup.component::<Glow>("glow");
        setup.blend::<Filling>();
        setup.blend::<Glow>();
        setup.style::<GlassStyle>();
        setup.style::<FillingStyle>();
        setup.style::<WindowStyle>();
        setup
            .features
            .push(Box::new(|shared| Ok(Box::new(GlassFeature::new(shared)?))));
        Ok(())
    }
}

/// How full a glass vessel is. A game can change it while it runs.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Filling {
    /// 0 is empty, 1 is full.
    pub level: f32,
    /// How steeply the surface rises towards +X and +Z.
    pub tilt: Vec2,
}

impl Default for Filling {
    fn default() -> Self {
        Self {
            level: 0.5,
            tilt: Vec2::ZERO,
        }
    }
}

impl Blend for Filling {
    fn blend(&self, next: &Self, t: f32) -> Self {
        Self {
            level: self.level + (next.level - self.level) * t,
            tilt: self.tilt.lerp(next.tilt, t),
        }
    }
}

/// Brightness of an object's `glow` materials. Above 1 is brighter than white and feeds the bloom.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Glow {
    pub strength: f32,
    /// Lets through what is behind it while it hardly glows, such as light in a window. Anything else is dark
    /// then.
    pub vanishes: bool,
}

impl Default for Glow {
    fn default() -> Self {
        Self {
            strength: 1.0,
            vanishes: false,
        }
    }
}

impl Blend for Glow {
    fn blend(&self, next: &Self, t: f32) -> Self {
        Self {
            strength: self.strength + (next.strength - self.strength) * t,
            vanishes: next.vanishes,
        }
    }
}

/// See-through surfaces. Their tint comes from the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GlassStyle {
    /// Colour of the outline.
    pub edge: Color,
    /// How strong the outline is.
    pub strength: f32,
    /// Higher makes the outline thinner. Real glass is about 5.
    pub power: f32,
    /// How far the glass shifts what is behind it, in world units.
    pub refraction: f32,
    /// Strength of the soft reflection of the sun.
    pub highlight: f32,
}

impl Default for GlassStyle {
    fn default() -> Self {
        Self {
            edge: Color::hex(0xdff5ee),
            strength: 1.2,
            power: 3.0,
            refraction: 0.3,
            highlight: 0.5,
        }
    }
}

impl Section for GlassStyle {
    const NAME: &str = "glass";
    const TITLE: &str = "Glass";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.color("Edge", &mut self.edge);
        panel.slider("Edge strength", &mut self.strength, 0.0..=3.0);
        panel.slider("Edge thinness", &mut self.power, 0.5..=8.0);
        panel.slider("Refraction", &mut self.refraction, 0.0..=1.0);
        panel.slider("Highlight", &mut self.highlight, 0.0..=2.0);
    }
}

/// What is inside a glass vessel. Its colour comes from the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FillingStyle {
    /// How quickly it swallows light. 0 is invisible.
    pub density: f32,
    /// How much light from the surface spreads down into it.
    pub scatter: f32,
    /// Strength of the bright line where it touches the glass.
    pub line: f32,
    /// Height of small waves, in world units.
    pub ripple: f32,
}

impl Default for FillingStyle {
    fn default() -> Self {
        Self {
            density: 1.3,
            scatter: 1.0,
            line: 0.5,
            ripple: 0.012,
        }
    }
}

impl Section for FillingStyle {
    const NAME: &str = "filling";
    const TITLE: &str = "Filling";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.slider("Density", &mut self.density, 0.0..=4.0);
        panel.slider("Light inside", &mut self.scatter, 0.0..=2.0);
        panel.slider("Line at the glass", &mut self.line, 0.0..=2.0);
        panel.slider("Ripples", &mut self.ripple, 0.0..=0.1);
    }
}

/// Thin panes. They only reflect, so what is behind them stays easy to see.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WindowStyle {
    /// Colour of what the pane mirrors.
    pub sky: Color,
    /// How strongly it mirrors at a glancing angle, 0 to 1.
    pub edges: f32,
    /// How bright the slanted streaks are, 0 to 1.
    pub streaks: f32,
    /// Width of the streaks, as a share of the mirrored sky.
    pub streak_size: f32,
}

impl Default for WindowStyle {
    fn default() -> Self {
        Self {
            sky: Color::hex(0xdcecf0),
            edges: 0.35,
            streaks: 0.08,
            streak_size: 0.25,
        }
    }
}

impl Section for WindowStyle {
    const NAME: &str = "window";
    const TITLE: &str = "Window panes";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.color("Mirrored sky", &mut self.sky);
        panel.slider("At the edges", &mut self.edges, 0.0..=1.0);
        panel.slider("Streaks", &mut self.streaks, 0.0..=1.0);
        panel.slider("Streak size", &mut self.streak_size, 0.02..=1.0);
    }

    fn blend(&self, next: &Self, t: f32) -> Self {
        Self {
            sky: self.sky.mix(next.sky, t),
            edges: mix(self.edges, next.edges, t),
            streaks: mix(self.streaks, next.streaks, t),
            streak_size: mix(self.streak_size, next.streak_size, t),
        }
    }
}

/// Must match `Glass` in `glass.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GlassUniform {
    surface: Vec3,
    density: f32,
    surface_normal: Vec3,
    line: f32,
    edge: [f32; 3],
    power: f32,
    strength: f32,
    highlight: f32,
    refraction: f32,
    ripple: f32,
    scatter: f32,
    window_edges: f32,
    streaks: f32,
    streak_size: f32,
    sky: [f32; 3],
    padding: f32,
}

/// The inside of a vessel.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Vessel {
    /// The middle of its floor.
    bottom: Vec3,
    height: f32,
}

impl Vessel {
    /// Measured by the mesh of the filling, which fills the whole inside.
    fn measure(scene: &Scene, object: usize) -> Option<Self> {
        let object = &scene.objects[object];
        let model = &scene.models[object.model?];
        let filling = model
            .meshes
            .iter()
            .find(|mesh| model.materials[mesh.material].kind == MaterialKind::Filling)?;
        let points = || {
            let place = |p: &Vec3| object.transform.transform_point3(*p);
            filling.positions.iter().map(place)
        };
        let low = points().reduce(Vec3::min)?;
        let high = points().reduce(Vec3::max)?;
        Some(Self {
            bottom: low.midpoint(high).with_y(low.y),
            height: high.y - low.y,
        })
    }

    /// Middle of the filling's surface.
    fn surface(&self, level: f32) -> Vec3 {
        self.bottom + Vec3::Y * self.height * level
    }
}

/// One pipeline per layer, from back to front. See-through things can't be sorted by the depth
/// buffer, but with one vessel the order is always the same.
type Pipelines = [(MaterialKind, wgpu::RenderPipeline); 6];

struct GlassFeature {
    pipelines: Pipelines,
    pipeline_layout: wgpu::PipelineLayout,
    uniform: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    /// The values, and the picture that the glass bends. None until its size is known.
    group: Option<wgpu::BindGroup>,
    /// One per object of the scene. None if it has no filling.
    vessels: Vec<Option<Vessel>>,
}

impl GlassFeature {
    fn new(shared: &Shared) -> Result<Self> {
        let device = &shared.gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass"),
            entries: &[
                Uniform::ENTRY,
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout =
            shared.pipeline_layout("glass", Some(&shared.material_layout), Some(&layout));
        Ok(Self {
            pipelines: create_pipelines(device, &pipeline_layout)?,
            pipeline_layout,
            uniform: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("glass"),
                size: size_of::<GlassUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            layout,
            group: None,
            vessels: Vec::new(),
        })
    }
}

impl Feature for GlassFeature {
    fn name(&self) -> &'static str {
        "glass"
    }

    fn stage(&self) -> Stage {
        Stage::SeeThrough
    }

    fn reload_shaders(&mut self, device: &wgpu::Device) -> Result<()> {
        self.pipelines = create_pipelines(device, &self.pipeline_layout)?;
        Ok(())
    }

    fn set_scene(&mut self, _: &Shared, scene: &Scene) {
        let objects = 0..scene.objects.len();
        self.vessels = objects
            .map(|object| Vessel::measure(scene, object))
            .collect();
    }

    fn resize(&mut self, device: &wgpu::Device, attached: &Attached) {
        self.group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(attached.behind),
                },
            ],
        }));
    }

    fn prepare(&mut self, queue: &wgpu::Queue, view: &View) {
        type Filled<'a> = (&'a Placed, &'a Filling, Option<&'a Before<Filling>>);
        let mut filled = view.world.query::<Filled>();
        let filling = filled.iter().find_map(|(placed, now, before)| {
            let vessel = self.vessels.get(placed.object).copied().flatten()?;
            Some((vessel, between(before, now, view.alpha)))
        });
        let (surface, tilt) = filling.map_or_else(Default::default, |(vessel, filling)| {
            (vessel.surface(filling.level), filling.tilt)
        });
        let (glass, inside, window) = (
            view.style.get::<GlassStyle>(),
            view.style.get::<FillingStyle>(),
            view.style.get::<WindowStyle>(),
        );
        let uniform = GlassUniform {
            surface,
            density: inside.density,
            surface_normal: Vec3::new(-tilt.x, 1.0, -tilt.y).normalize(),
            line: inside.line,
            edge: glass.edge.0,
            power: glass.power,
            strength: glass.strength,
            highlight: glass.highlight,
            refraction: glass.refraction,
            ripple: inside.ripple,
            scatter: inside.scatter,
            window_edges: window.edges,
            streaks: window.streaks,
            streak_size: window.streak_size.max(0.01),
            sky: window.sky.0,
            padding: 0.0,
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, scene: &GpuScene) {
        pass.set_bind_group(3, &self.group, &[]);
        for (kind, pipeline) in &self.pipelines {
            pass.set_pipeline(pipeline);
            scene.draw_kind(pass, *kind, false);
        }
    }
}

fn create_pipelines(device: &wgpu::Device, layout: &wgpu::PipelineLayout) -> Result<Pipelines> {
    render::build(device, SHADER, &render::read(SHADER)?, |module| {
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
                    depth_write_enabled: Some(writes_depth),
                    ..DEPTH_TEST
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
            (MaterialKind::Filling, pipeline("fs_filling", back, true)),
            (MaterialKind::Filling, pipeline("fs_surface", front, false)),
            (MaterialKind::Glow, pipeline("fs_glow", None, false)),
            // Depth of field should blur the vessel by its own distance, not by the wall's.
            (MaterialKind::Glass, pipeline("fs_front", back, true)),
            (MaterialKind::Window, pipeline("fs_window", None, false)),
        ]
    })
}
