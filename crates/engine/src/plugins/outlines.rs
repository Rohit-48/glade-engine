//! Dark lines around objects, between colours and along sharp edges, as in an ink drawing.

use anyhow::Result;
use bytemuck::{Pod, Zeroable};
use serde::{Deserialize, Serialize};

use crate::{
    assets::gltf::MaterialKind,
    color::Color,
    game::{Plugin, Setup},
    render::{
        self, Attached, DEPTH_TEST, Feature, GpuScene, MULTISAMPLE, SCENE_FORMAT, Shared, Stage,
        Uniform, View, shape_pipeline, skinned_layouts, vertex_layouts,
    },
    style::{Panel, Section},
};

const SHADER: &str = "outlines.wgsl";

/// Draws lines where one object, colour or side of an object ends and the next begins.
pub struct Outlines;

impl Plugin for Outlines {
    fn name(&self) -> &'static str {
        "Outlines"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        setup.style::<OutlineStyle>();
        setup.component::<Highlight>("highlight");
        setup.features.push(Box::new(|shared| {
            Ok(Box::new(OutlineFeature::new(shared)?))
        }));
        Ok(())
    }
}

/// While this is true, the border of an object is drawn in `OutlineStyle::highlight`. Highlighted
/// objects that touch get one border together.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Highlight(pub bool);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OutlineStyle {
    pub color: Color,
    /// Share of the picture height, so lines look the same at every resolution.
    pub width: f32,
    /// How dark the lines between objects and colours are, 0 to 1.
    pub edges: f32,
    /// How dark the lines inside an object are, 0 to 1.
    pub creases: f32,
    /// A bend of more degrees than this counts as a sharp edge.
    pub angle: f32,
    /// A step in depth within one object gets a line if it is larger than this share of the
    /// distance to the camera.
    pub step: f32,
    /// Colour of the border around things with a `Highlight`.
    pub highlight: Color,
}

impl Default for OutlineStyle {
    fn default() -> Self {
        Self {
            color: Color::hex(0x2a2430),
            width: 0.0024,
            edges: 0.9,
            creases: 0.6,
            angle: 40.0,
            step: 0.004,
            highlight: Color::hex(0xfff2a8),
        }
    }
}

impl Section for OutlineStyle {
    const NAME: &str = "outlines";
    const TITLE: &str = "Outlines";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.color("Ink", &mut self.color);
        panel.slider("Width", &mut self.width, 0.0..=0.01);
        panel.slider("Around objects", &mut self.edges, 0.0..=1.0);
        panel.slider("Inside objects", &mut self.creases, 0.0..=1.0);
        panel.slider("Sharp from degrees", &mut self.angle, 5.0..=90.0);
        panel.slider("Depth step", &mut self.step, 0.0..=0.05);
        panel.color("Highlight", &mut self.highlight);
    }
}

/// Must match `Outlines` in `outlines.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct OutlineUniform {
    color: [f32; 3],
    width: f32,
    edges: f32,
    creases: f32,
    /// Cosine of the angle.
    bend: f32,
    step: f32,
    highlight: [f32; 3],
    padding: f32,
    to_world: [[f32; 4]; 4],
}

struct Pipelines {
    still: wgpu::RenderPipeline,
    skinned: wgpu::RenderPipeline,
    lines: wgpu::RenderPipeline,
}

struct OutlineFeature {
    pipelines: Pipelines,
    shape_layout: wgpu::PipelineLayout,
    line_layout: wgpu::PipelineLayout,
    uniform: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    /// The values, and the shapes to look for edges in. None until their size is known.
    group: Option<wgpu::BindGroup>,
}

impl OutlineFeature {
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
            label: Some("outlines"),
            entries: &[
                Uniform::ENTRY,
                texture(1, wgpu::TextureSampleType::Uint),
                texture(2, wgpu::TextureSampleType::Depth),
            ],
        });
        let shape_layout = shared.shadow_layout("shapes", Some(&shared.material_layout), None);
        let line_layout = shared.pipeline_layout("outlines", None, Some(&layout));
        Ok(Self {
            pipelines: create_pipelines(device, &shape_layout, &line_layout)?,
            shape_layout,
            line_layout,
            uniform: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("outlines"),
                size: size_of::<OutlineUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            layout,
            group: None,
        })
    }
}

impl Feature for OutlineFeature {
    fn name(&self) -> &'static str {
        "outlines"
    }

    fn stage(&self) -> Stage {
        Stage::OverSolid
    }

    fn needs_shapes(&self) -> bool {
        true
    }

    fn reload_shaders(&mut self, device: &wgpu::Device) -> Result<()> {
        self.pipelines = create_pipelines(device, &self.shape_layout, &self.line_layout)?;
        Ok(())
    }

    fn resize(&mut self, device: &wgpu::Device, attached: &Attached) {
        let shapes = attached.shapes.expect("needs_shapes asks for them");
        self.group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("outlines"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&shapes.color),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&shapes.depth),
                },
            ],
        }));
    }

    fn prepare(&mut self, queue: &wgpu::Queue, view: &View) {
        let style: &OutlineStyle = view.style.get();
        let to_screen = view.camera.view_proj(view.aspect);
        let uniform = OutlineUniform {
            color: style.color.0,
            width: style.width,
            edges: style.edges,
            creases: style.creases,
            bend: style.angle.to_radians().cos(),
            step: style.step,
            highlight: style.highlight.0,
            padding: 0.0,
            to_world: to_screen.inverse().to_cols_array_2d(),
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
    }

    fn draw_shapes(&self, pass: &mut wgpu::RenderPass<'_>, scene: &GpuScene) {
        for (skinned, pipeline) in [
            (false, &self.pipelines.still),
            (true, &self.pipelines.skinned),
        ] {
            pass.set_pipeline(pipeline);
            for kind in MaterialKind::SOLID {
                scene.draw_kind(pass, kind, skinned);
            }
        }
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, _: &GpuScene) {
        pass.set_pipeline(&self.pipelines.lines);
        pass.set_bind_group(3, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn create_pipelines(
    device: &wgpu::Device,
    shape_layout: &wgpu::PipelineLayout,
    line_layout: &wgpu::PipelineLayout,
) -> Result<Pipelines> {
    render::build(device, SHADER, &render::read(SHADER)?, |module| {
        let shapes = |vertex, buffers: &[_]| {
            let back = Some(wgpu::Face::Back);
            shape_pipeline(device, shape_layout, module, vertex, buffers, back)
        };
        Pipelines {
            still: shapes("vs_shape", &vertex_layouts()),
            skinned: shapes("vs_shape_skinned", &skinned_layouts()),
            lines: device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("outlines"),
                layout: Some(line_layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("vs_screen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                // The shader compares depths itself.
                depth_stencil: Some(wgpu::DepthStencilState {
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    ..DEPTH_TEST
                }),
                multisample: MULTISAMPLE,
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some("fs_lines"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: SCENE_FORMAT,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::COLOR,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            }),
        }
    })
}
