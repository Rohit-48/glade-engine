//! Shade where things touch, or nearly do.

use anyhow::Result;
use bytemuck::{Pod, Zeroable};
use serde::{Deserialize, Serialize};

use crate::{
    color::Color,
    game::{Plugin, Setup},
    render::{
        self, Attached, DEPTH_TEST, Feature, GpuScene, MULTISAMPLE, SCENE_FORMAT, Shared, Stage,
        Uniform, View,
    },
    style::{Panel, Section, mix},
};

const SHADER: &str = "contact.wgsl";
/// One number per pixel is enough.
const SHADE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

/// Darkens corners, and the ground under things, where less light finds its way in. Put it before
/// `Outlines` in the list of plugins, so that lines stay as they are.
pub struct ContactShade;

impl Plugin for ContactShade {
    fn name(&self) -> &'static str {
        "ContactShade"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        setup.style::<ContactStyle>();
        setup.features.push(Box::new(|shared| {
            Ok(Box::new(ContactFeature::new(shared)?))
        }));
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ContactStyle {
    /// What the darkest places are multiplied by.
    pub color: Color,
    /// 0 is none. Above 1, more places get as dark as `color`.
    pub strength: f32,
    /// How near things have to be, in world units.
    pub reach: f32,
    /// How far from the camera it is gone.
    pub fades: f32,
}

impl Default for ContactStyle {
    fn default() -> Self {
        Self {
            color: Color::hex(0x7d7396),
            strength: 1.0,
            reach: 0.25,
            fades: 14.0,
        }
    }
}

impl Section for ContactStyle {
    const NAME: &str = "contact";
    const TITLE: &str = "Shade where things touch";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.color("Colour", &mut self.color);
        panel.slider("Strength", &mut self.strength, 0.0..=2.0);
        panel.slider("Reach", &mut self.reach, 0.02..=1.0);
        panel.slider("Gone at", &mut self.fades, 1.0..=40.0);
    }

    fn blend(&self, next: &Self, t: f32) -> Self {
        Self {
            color: self.color.mix(next.color, t),
            strength: mix(self.strength, next.strength, t),
            reach: mix(self.reach, next.reach, t),
            fades: mix(self.fades, next.fades, t),
        }
    }
}

/// Must match `Contact` in `contact.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ContactUniform {
    color: [f32; 3],
    strength: f32,
    to_world: [[f32; 4]; 4],
    reach: f32,
    size: f32,
    fades: f32,
    padding: f32,
}

struct Pipelines {
    find: wgpu::RenderPipeline,
    shade: wgpu::RenderPipeline,
}

/// What depends on the size of the picture.
struct Sized {
    /// Half the size of the picture.
    shade: wgpu::TextureView,
    find: wgpu::BindGroup,
    spread: wgpu::BindGroup,
}

struct ContactFeature {
    pipelines: Pipelines,
    find_layout: wgpu::PipelineLayout,
    shade_layout: wgpu::PipelineLayout,
    uniform: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    /// In place of the shade while that is drawn.
    nothing: wgpu::TextureView,
    sized: Option<Sized>,
}

fn shade_texture(device: &wgpu::Device, (width, height): (u32, u32)) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("contact shade"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: SHADE_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    texture.create_view(&Default::default())
}

impl ContactFeature {
    fn new(shared: &Shared) -> Result<Self> {
        let device = &shared.gpu.device;
        let texture = |binding, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("contact"),
            entries: &[
                Uniform::ENTRY,
                texture(1, wgpu::TextureSampleType::Uint),
                texture(2, wgpu::TextureSampleType::Depth),
                texture(3, wgpu::TextureSampleType::Float { filterable: false }),
            ],
        });
        let find_layout = shared.shadow_layout("contact", None, Some(&layout));
        let shade_layout = shared.pipeline_layout("contact shade", None, Some(&layout));
        Ok(Self {
            pipelines: create_pipelines(device, &find_layout, &shade_layout)?,
            find_layout,
            shade_layout,
            uniform: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("contact"),
                size: size_of::<ContactUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            layout,
            nothing: shade_texture(device, (1, 1)),
            sized: None,
        })
    }
}

impl Feature for ContactFeature {
    fn name(&self) -> &'static str {
        "contact shade"
    }

    fn stage(&self) -> Stage {
        Stage::OverSolid
    }

    fn needs_shapes(&self) -> bool {
        true
    }

    fn first_pass(&self) -> Option<&'static str> {
        Some("contact")
    }

    fn reload_shaders(&mut self, device: &wgpu::Device) -> Result<()> {
        self.pipelines = create_pipelines(device, &self.find_layout, &self.shade_layout)?;
        Ok(())
    }

    fn resize(&mut self, device: &wgpu::Device, attached: &Attached) {
        let shapes = attached.shapes.expect("needs_shapes asks for them");
        let size = shapes.color.texture().size();
        let half = |length: u32| length.div_ceil(2);
        let shade = shade_texture(device, (half(size.width), half(size.height)));
        let group = |shade| {
            let view = |binding, view| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::TextureView(view),
            };
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("contact"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.uniform.as_entire_binding(),
                    },
                    view(1, &shapes.color),
                    view(2, &shapes.depth),
                    view(3, shade),
                ],
            })
        };
        self.sized = Some(Sized {
            find: group(&self.nothing),
            spread: group(&shade),
            shade,
        });
    }

    fn prepare(&mut self, queue: &wgpu::Queue, view: &View) {
        let style: &ContactStyle = view.style.get();
        // Half the picture is as high as this at distance 1.
        let half = (view.camera.fov_y / 2.0).tan();
        let uniform = ContactUniform {
            color: style.color.0,
            strength: style.strength,
            to_world: view
                .camera
                .view_proj(view.aspect)
                .inverse()
                .to_cols_array_2d(),
            reach: style.reach.max(0.001),
            size: style.reach / (2.0 * half),
            fades: style.fades.max(0.01),
            padding: 0.0,
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
    }

    fn draw_first(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &wgpu::BindGroup,
        time: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        let Some(sized) = &self.sized else { return };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("contact"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &sized.shade,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            timestamp_writes: time,
            ..Default::default()
        });
        pass.set_pipeline(&self.pipelines.find);
        pass.set_bind_group(0, frame, &[]);
        pass.set_bind_group(3, &sized.find, &[]);
        pass.draw(0..3, 0..1);
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, _: &GpuScene) {
        let Some(sized) = &self.sized else { return };
        pass.set_pipeline(&self.pipelines.shade);
        pass.set_bind_group(3, &sized.spread, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn create_pipelines(
    device: &wgpu::Device,
    find_layout: &wgpu::PipelineLayout,
    shade_layout: &wgpu::PipelineLayout,
) -> Result<Pipelines> {
    render::build(device, SHADER, &render::read(SHADER)?, |module| {
        let pipeline = |layout, entry, target, depth_stencil, multisample| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("contact"),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("vs_screen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil,
                multisample,
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(target)],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let multiply = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Dst,
            dst_factor: wgpu::BlendFactor::Zero,
            operation: wgpu::BlendOperation::Add,
        };
        let over = wgpu::ColorTargetState {
            format: SCENE_FORMAT,
            blend: Some(wgpu::BlendState {
                color: multiply,
                alpha: multiply,
            }),
            write_mask: wgpu::ColorWrites::COLOR,
        };
        let depth = wgpu::DepthStencilState {
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            ..DEPTH_TEST
        };
        Pipelines {
            find: pipeline(
                find_layout,
                "fs_find",
                SHADE_FORMAT.into(),
                None,
                Default::default(),
            ),
            shade: pipeline(shade_layout, "fs_shade", over, Some(depth), MULTISAMPLE),
        }
    })
}
