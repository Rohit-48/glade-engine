//! Draws grass and moss tufts, and resolves the multisampled picture.

use anyhow::Result;
use glam::Vec3;
use wgpu::util::DeviceExt;

use super::{DEPTH_FORMAT, MULTISAMPLE, Targets, scene::GpuScene, shader};
use crate::{
    camera::Frustum,
    grass::{Blade, Chunk, Meadow},
    style::Grass,
};

const SHADER: &str = "grass.wgsl";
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

/// Where the camera is and what it can see.
pub struct View {
    pub frustum: Frustum,
    pub position: Vec3,
}

pub struct GrassPass {
    pipeline: wgpu::RenderPipeline,
    pipeline_layout: wgpu::PipelineLayout,
    output_format: wgpu::TextureFormat,
}

impl GrassPass {
    pub fn new(
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        light_layout: &wgpu::BindGroupLayout,
        output_format: wgpu::TextureFormat,
    ) -> Result<Self> {
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("grass"),
            bind_group_layouts: &[Some(frame_layout), Some(light_layout)],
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

    #[expect(clippy::too_many_arguments, reason = "a pass needs all of its inputs")]
    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        output: &wgpu::TextureView,
        frame: &wgpu::BindGroup,
        scene: Option<&GpuScene>,
        style: &Grass,
        view: &View,
        timestamps: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("grass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &targets.color,
                depth_slice: None,
                resolve_target: Some(output),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: timestamps,
            ..Default::default()
        });
        let Some(scene) = scene else { return };
        let field = &scene.grass;
        if field.chunks.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, frame, &[]);
        pass.set_bind_group(1, &scene.light_group, &[]);
        pass.set_vertex_buffer(0, field.blades.slice(..));
        for chunk in &field.chunks {
            let (vertices, count) = plan(chunk, style, view);
            if count > 0 {
                pass.draw(vertices, chunk.first..chunk.first + count);
            }
        }
    }
}

/// Which vertices to use for a chunk, and how many of its blades to draw.
fn plan(chunk: &Chunk, style: &Grass, view: &View) -> (std::ops::Range<u32>, u32) {
    // Blades reach beyond their roots. The tallest are a bit less than twice the style's height.
    let reach = Vec3::splat(style.height * 2.0);
    if !view.frustum.sees_box(chunk.min - reach, chunk.max + reach) {
        return (NEAR_VERTICES, 0);
    }
    // Measured to the nearest point, so no blade in the chunk is dropped too early.
    let distance = view
        .position
        .distance(view.position.clamp(chunk.min, chunk.max));
    let share = (kept_share(style, distance) * (1.0 + SHRINK)).clamp(0.0, 1.0);
    let vertices = if distance < style.detail_distance {
        NEAR_VERTICES
    } else {
        FAR_VERTICES
    };
    (vertices, (share * chunk.count as f32).ceil() as u32)
}

/// How many blades are left at this distance, 0 to 1. Must match `kept` in `grass.wgsl`.
fn kept_share(style: &Grass, distance: f32) -> f32 {
    let end = style.fade_end.max(style.fade_start + 0.001);
    let t = ((distance - style.fade_start) / (end - style.fade_start)).clamp(0.0, 1.0);
    style.amount * (1.0 - t * t * (3.0 - 2.0 * t))
}

fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    output_format: wgpu::TextureFormat,
) -> Result<wgpu::RenderPipeline> {
    shader::build(device, SHADER, &shader::read(SHADER)?, |module| {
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
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                // Reversed depth: nearer means greater.
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: MULTISAMPLE,
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(output_format.into())],
            }),
            multiview_mask: None,
            cache: None,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{asset_path, camera::Camera, style::Style};

    #[test]
    fn far_chunks_get_fewer_and_simpler_blades() {
        let mut style = Style::load(&asset_path("style.ron")).unwrap().grass;
        (style.amount, style.fade_start, style.fade_end) = (1.0, 10.0, 40.0);
        style.detail_distance = 15.0;
        let camera = Camera::looking_at(Vec3::Y, Vec3::new(0.0, 1.0, -1.0), 0.6);
        let view = View {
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
            plan(&chunk, &style, &view)
        };
        assert_eq!(at(5.0), (NEAR_VERTICES, 1000));
        let (vertices, count) = at(30.0);
        assert_eq!(vertices, FAR_VERTICES);
        assert!((1..800).contains(&count), "{count}");
        assert_eq!(at(50.0).1, 0, "faded out");
        assert_eq!(at(-20.0).1, 0, "behind the camera");
    }
}
