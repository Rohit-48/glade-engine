//! Draws solid objects into the colour and depth targets.

use anyhow::{Context, Result};
use glam::{Mat4, Vec3};
use wgpu::util::{DeviceExt, TextureDataOrder};

use super::{
    DEPTH_FORMAT,
    gpu::Gpu,
    mesh::{self, Instance, Mesh},
    shader,
};
use crate::{sim::Snapshot, style::Style};

pub struct OpaquePass {
    pipeline: wgpu::RenderPipeline,
    frame_uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    instances: wgpu::Buffer,
    cube: Mesh,
    triangle: Mesh,
}

impl OpaquePass {
    pub fn new(gpu: &Gpu, output_format: wgpu::TextureFormat) -> Result<Self> {
        let device = &gpu.device;
        let pipeline = shader::load(device, "basic.wgsl", |module| {
            create_pipeline(device, module, output_format)
        })?;

        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let frame_uniform = buffer(
            "frame uniform",
            size_of::<Mat4>() as u64,
            wgpu::BufferUsages::UNIFORM,
        );
        let instances = buffer(
            "instances",
            2 * size_of::<Instance>() as u64,
            wgpu::BufferUsages::VERTEX,
        );

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear repeat"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("opaque"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: frame_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&load_texture(gpu, "test.png")?),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        Ok(Self {
            pipeline,
            frame_uniform,
            bind_group,
            instances,
            cube: Mesh::new(device, "cube", &mesh::cube()),
            triangle: Mesh::new(device, "triangle", &mesh::triangle()),
        })
    }

    #[expect(clippy::too_many_arguments, reason = "one caller, all needed")]
    pub fn draw(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        aspect: f32,
        style: &Style,
        snapshot: &Snapshot,
    ) {
        let view_proj = snapshot.camera.view_proj(aspect);
        queue.write_buffer(&self.frame_uniform, 0, bytemuck::bytes_of(&view_proj));
        // The triangle stands still and cuts through the cube, which shows the depth test working.
        let instances = [
            Instance {
                model: Mat4::from_rotation_y(snapshot.cube_angle),
            },
            Instance {
                model: Mat4::from_translation(Vec3::new(0.35, 0.1, 0.0)),
            },
        ];
        queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&instances));

        let background = wgpu::Color {
            r: style.background.r.into(),
            g: style.background.g.into(),
            b: style.background.b.into(),
            a: 1.0,
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("opaque"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(background),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    // Depth is reversed, so 0 is infinitely far away.
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(1, self.instances.slice(..));
        self.cube.draw(&mut pass, 0);
        self.triangle.draw(&mut pass, 1);
    }
}

fn create_pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    output_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("opaque"),
        layout: None,
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &mesh::vertex_layouts(),
        },
        primitive: wgpu::PrimitiveState {
            cull_mode: Some(wgpu::Face::Back),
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
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(output_format.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Loads a colour texture from `assets/textures`. The sRGB format makes the GPU convert it to
/// linear light when a shader samples it.
fn load_texture(gpu: &Gpu, file: &str) -> Result<wgpu::TextureView> {
    let path = crate::asset_path("textures").join(file);
    let pixels = image::open(&path)
        .with_context(|| format!("could not load {}", path.display()))?
        .to_rgba8();
    let texture = gpu.device.create_texture_with_data(
        &gpu.queue,
        &wgpu::TextureDescriptor {
            label: Some(file),
            size: wgpu::Extent3d {
                width: pixels.width(),
                height: pixels.height(),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        TextureDataOrder::LayerMajor,
        &pixels,
    );
    Ok(texture.create_view(&Default::default()))
}
