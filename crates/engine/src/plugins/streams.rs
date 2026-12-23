//! Water that pours from one place to another.

use anyhow::Result;
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use hecs::{Entity, World};
use serde::Deserialize;

use crate::{
    color::Color,
    family::in_view,
    game::{Context, Plugin, Setup},
    render::{
        self, DEPTH_TEST, Feature, GpuScene, MULTISAMPLE, SCENE_FORMAT, Shared, Stage, Uniform,
        View, shape_pipeline,
    },
    time::STEP,
    transform::{Before, Transform, between},
};

const SHADER: &str = "streams.wgsl";
/// These must match `streams.wgsl`.
const MAX_STREAMS: usize = 4;
const RINGS: u32 = 24;
const SIDES: u32 = 7;
const SPLASHES: u32 = 12;
const GRAVITY: f32 = 9.8;

/// Lets water fall from objects with a `Stream`.
pub struct Streams;

impl Plugin for Streams {
    fn name(&self) -> &'static str {
        "Streams"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        setup.component::<Stream>("stream");
        setup
            .features
            .push(Box::new(|shared| Ok(Box::new(StreamFeature::new(shared)?))));
        Ok(())
    }

    fn step(&mut self, world: &mut World, ctx: &mut Context) {
        if ctx.paused {
            return;
        }
        for (stream, place) in world.query_mut::<(&mut Stream, &Transform)>() {
            stream.step(place.position);
        }
    }
}

/// Water falls in an arc from where the object is to `to`, and splashes there. A picture shows up to four.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Stream {
    pub color: Color,
    /// Of the stream where it starts, in world units.
    pub radius: f32,
    /// Where it lands.
    #[serde(skip)]
    pub to: Vec3,
    /// Whether more water comes. What has left already still falls.
    #[serde(skip)]
    pub flows: bool,
    /// How many seconds the first and the last drop have been falling. Before anything flows, both are 0.
    #[serde(skip)]
    head: f32,
    #[serde(skip)]
    tail: f32,
}

impl Default for Stream {
    fn default() -> Self {
        Self {
            color: Color::hex(0xa9dbe8),
            radius: 0.008,
            to: Vec3::ZERO,
            flows: false,
            head: 0.0,
            tail: 0.0,
        }
    }
}

impl Stream {
    /// Seconds that a drop falls, and its speed at the start.
    ///
    /// A height h takes sqrt(2h / g) seconds without any push. With a little more time, the water first goes
    /// up a bit. In the time t it has to get from here to there while gravity pulls it down by g t² / 2, so
    /// v = (there - here) / t + g t / 2 upwards.
    fn throw(&self, from: Vec3) -> (f32, Vec3) {
        let way = self.to - from;
        let aside = way.with_y(0.0).length();
        let falls = (2.0 * (-way.y).max(0.02) / GRAVITY).sqrt() + 0.09 * aside;
        (falls, way / falls + Vec3::Y * GRAVITY * falls / 2.0)
    }

    fn step(&mut self, from: Vec3) {
        let (lands, _) = self.throw(from);
        if self.flows {
            // The last water has not landed, but more comes.
            if self.tail > 0.0 {
                (self.head, self.tail) = (0.0, 0.0);
            }
            self.head = (self.head + STEP).min(lands);
        } else if self.head > 0.0 {
            self.head = (self.head + STEP).min(lands);
            self.tail += STEP;
            if self.tail >= self.head {
                (self.head, self.tail) = (0.0, 0.0);
            }
        }
    }

    /// Whether the water reaches `to`.
    pub fn has_landed(&self, from: Vec3) -> bool {
        self.head > 0.0 && self.head >= self.throw(from).0
    }
}

/// Must match `Stream` in `streams.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct StreamUniform {
    from: Vec3,
    radius: f32,
    velocity: Vec3,
    head: f32,
    color: [f32; 3],
    tail: f32,
    to: Vec3,
    lands: f32,
}

struct Pipelines {
    water: wgpu::RenderPipeline,
    splashes: wgpu::RenderPipeline,
    shapes: wgpu::RenderPipeline,
}

struct StreamFeature {
    pipelines: Pipelines,
    layout: wgpu::PipelineLayout,
    shape_layout: wgpu::PipelineLayout,
    uniform: Uniform,
    count: u32,
}

impl StreamFeature {
    fn new(shared: &Shared) -> Result<Self> {
        let device = &shared.gpu.device;
        let size = MAX_STREAMS * size_of::<StreamUniform>();
        let uniform = Uniform::new(device, "streams", &vec![0; size]);
        let own = Some(&uniform.layout);
        let layout = shared.pipeline_layout("streams", None, own);
        let shape_layout = shared.shadow_layout("stream shapes", None, own);
        Ok(Self {
            pipelines: create_pipelines(device, &layout, &shape_layout)?,
            layout,
            shape_layout,
            uniform,
            count: 0,
        })
    }
}

impl Feature for StreamFeature {
    fn name(&self) -> &'static str {
        "streams"
    }

    fn stage(&self) -> Stage {
        Stage::Solid
    }

    fn reload_shaders(&mut self, device: &wgpu::Device) -> Result<()> {
        self.pipelines = create_pipelines(device, &self.layout, &self.shape_layout)?;
        Ok(())
    }

    fn prepare(&mut self, queue: &wgpu::Queue, view: &View) {
        let mut slots = [StreamUniform::default(); MAX_STREAMS];
        self.count = 0;
        type Falling<'a> = (
            Entity,
            &'a Stream,
            &'a Transform,
            Option<&'a Before<Transform>>,
        );
        let mut all = view.world.query::<Falling>();
        let falling = all.iter().filter(|(_, stream, ..)| stream.head > 0.0);
        for (slot, (entity, stream, now, before)) in slots.iter_mut().zip(falling) {
            let mut from = between(before, now, view.alpha).position;
            if view.simulated.is_some() && in_view(view.world).contains(&entity) {
                from = view.to_picture().transform_point3(from);
            }
            let (lands, velocity) = stream.throw(from);
            *slot = StreamUniform {
                from,
                radius: stream.radius,
                velocity,
                head: stream.head.min(lands),
                color: stream.color.0,
                tail: stream.tail.min(lands),
                to: stream.to,
                lands: stream.throw(now.position).0.min(lands),
            };
            self.count += 1;
        }
        if self.count > 0 {
            queue.write_buffer(&self.uniform.buffer, 0, bytemuck::cast_slice(&slots));
        }
    }

    fn draw_shapes(&self, pass: &mut wgpu::RenderPass<'_>, _: &GpuScene) {
        if self.count > 0 {
            pass.set_pipeline(&self.pipelines.shapes);
            pass.set_bind_group(3, &self.uniform.group, &[]);
            pass.draw(0..RINGS * SIDES * 6, 0..self.count);
        }
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, _: &GpuScene) {
        if self.count > 0 {
            pass.set_bind_group(3, &self.uniform.group, &[]);
            pass.set_pipeline(&self.pipelines.water);
            pass.draw(0..RINGS * SIDES * 6, 0..self.count);
            pass.set_pipeline(&self.pipelines.splashes);
            pass.draw(0..6, 0..SPLASHES * self.count);
        }
    }
}

fn create_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shape_layout: &wgpu::PipelineLayout,
) -> Result<Pipelines> {
    render::build(device, SHADER, &render::read(SHADER)?, |module| {
        let pipeline = |vertex, fragment| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("streams"),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(DEPTH_TEST),
                multisample: MULTISAMPLE,
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(SCENE_FORMAT.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Pipelines {
            water: pipeline("vs_water", "fs_water"),
            splashes: pipeline("vs_splash", "fs_splash"),
            shapes: shape_pipeline(device, shape_layout, module, "vs_shape", &[], None),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_lands_where_it_should() {
        for to in [Vec3::new(0.8, -0.5, 0.3), Vec3::new(0.0, -1.0, 0.0)] {
            let stream = Stream {
                to,
                ..Default::default()
            };
            let (t, v) = stream.throw(Vec3::ZERO);
            let lands = v * t - Vec3::Y * GRAVITY * t * t / 2.0;
            assert!(lands.distance(to) < 1e-4, "{lands} {to}");
        }
    }

    #[test]
    fn a_stream_starts_at_the_top_and_ends_at_the_bottom() {
        let mut stream = Stream {
            to: Vec3::NEG_Y,
            flows: true,
            ..Default::default()
        };
        stream.step(Vec3::ZERO);
        assert!(!stream.has_landed(Vec3::ZERO));
        for _ in 0..60 {
            stream.step(Vec3::ZERO);
        }
        assert!(stream.has_landed(Vec3::ZERO));
        stream.flows = false;
        stream.step(Vec3::ZERO);
        assert!(stream.has_landed(Vec3::ZERO), "the last water still falls");
        for _ in 0..60 {
            stream.step(Vec3::ZERO);
        }
        assert_eq!((stream.head, stream.tail), (0.0, 0.0));
    }
}
