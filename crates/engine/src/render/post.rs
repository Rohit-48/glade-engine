//! Everything that happens to the picture after the scene is drawn: depth of field, bloom, and
//! the final step that turns linear light into screen colours.

use anyhow::Result;
use bytemuck::{Pod, Zeroable};

use super::{SCENE_FORMAT, View, shader, timing::Timer};
use crate::{
    camera::NEAR,
    color::Color,
    plugins::{BloomStyle, Focus},
    style::{Grade, Vignette},
};

/// Each level is half the size of the one before. The first is half the size of the picture.
const BLOOM_LEVELS: u32 = 6;

/// Which effects are switched on.
#[derive(Debug, Clone, Copy, Default)]
pub struct PostOptions {
    pub depth_of_field: bool,
    pub bloom: bool,
}

/// Must match `Post` in `post.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PostUniform {
    shadow_tint: [f32; 3],
    exposure: f32,
    light_tint: [f32; 3],
    contrast: f32,
    saturation: f32,
    shoulder: f32,
    vignette_strength: f32,
    vignette_size: f32,
    bloom: f32,
    focus_distance: f32,
    blur: f32,
    blur_limit: f32,
    sharp_range: f32,
    near_plane: f32,
    resolution: f32,
    padding: f32,
}

/// What a pass reads. The numbers are the bindings in the shaders.
struct Layouts {
    shared: wgpu::BindGroupLayout,
    setup: wgpu::BindGroupLayout,
    combine: wgpu::BindGroupLayout,
    one: wgpu::BindGroupLayout,
    two: wgpu::BindGroupLayout,
}

struct Pipelines {
    setup: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    combine: wgpu::RenderPipeline,
    shrink: wgpu::RenderPipeline,
    grow: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
}

pub struct PostPasses {
    options: PostOptions,
    layouts: Layouts,
    pipelines: Pipelines,
    uniform: wgpu::Buffer,
    shared: wgpu::BindGroup,
    output_format: wgpu::TextureFormat,
}

/// Textures between the passes, and the bind groups that read them.
pub struct PostTargets {
    focus: Option<FocusTargets>,
    /// Empty without bloom.
    bloom: Vec<wgpu::TextureView>,
    /// The picture that bloom starts from, then each of its levels.
    read_bloom: Vec<wgpu::BindGroup>,
    read_final: wgpu::BindGroup,
}

struct FocusTargets {
    half: wgpu::TextureView,
    far: wgpu::TextureView,
    near: wgpu::TextureView,
    focused: wgpu::TextureView,
    read_scene: wgpu::BindGroup,
    read_half: wgpu::BindGroup,
    read_layers: wgpu::BindGroup,
}

impl PostPasses {
    pub fn new(
        device: &wgpu::Device,
        output_format: wgpu::TextureFormat,
        options: PostOptions,
    ) -> Result<Self> {
        let layouts = Layouts::new(device);
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("post"),
            size: size_of::<PostUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // The default addressing stops at the edge.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("post"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let shared = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post"),
            layout: &layouts.shared,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        Ok(Self {
            options,
            pipelines: Pipelines::new(device, &layouts, output_format)?,
            layouts,
            uniform,
            shared,
            output_format,
        })
    }

    pub fn reload_shaders(&mut self, device: &wgpu::Device) -> Result<()> {
        self.pipelines = Pipelines::new(device, &self.layouts, self.output_format)?;
        Ok(())
    }

    /// Names of the timed passes, in drawing order.
    pub fn passes(&self) -> Vec<&'static str> {
        [
            ("dof", self.options.depth_of_field),
            ("bloom", self.options.bloom),
            ("composite", true),
        ]
        .into_iter()
        .filter_map(|(name, on)| on.then_some(name))
        .collect()
    }

    /// Turns the finished scene behind `targets` into the picture on `output`.
    pub fn draw(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        targets: &PostTargets,
        output: &wgpu::TextureView,
        view: &View,
        timer: Option<&Timer>,
    ) {
        let uniform = PostUniform::new(view, self.options);
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
        let time = |pass, first, last| timer.and_then(|timer| timer.part(pass, first, last));
        let pipelines = &self.pipelines;
        let mut pass = |pipeline, input, outputs: &[_], blend: Option<f32>, timestamps| {
            self.pass(encoder, pipeline, input, outputs, blend, timestamps);
        };

        if let Some(focus) = &targets.focus {
            let layers = [&focus.far, &focus.near];
            let start = time("dof", true, false);
            pass(
                &pipelines.setup,
                &focus.read_scene,
                &[&focus.half],
                None,
                start,
            );
            pass(&pipelines.blur, &focus.read_half, &layers, None, None);
            let end = time("dof", false, true);
            pass(
                &pipelines.combine,
                &focus.read_layers,
                &[&focus.focused],
                None,
                end,
            );
        }

        if self.options.bloom {
            // Shrink step by step, then grow back while mixing in each level. That adds up to a
            // very wide blur without ever reading many pixels at once.
            let levels = targets.bloom.len();
            let sources = targets.read_bloom.iter();
            for (level, (source, target)) in sources.zip(&targets.bloom).enumerate() {
                let start = time("bloom", level == 0, levels == 1);
                pass(&pipelines.shrink, source, &[target], None, start);
            }
            let spread = view.style.get::<BloomStyle>().spread.clamp(0.0, 1.0);
            for level in (0..levels - 1).rev() {
                let source = &targets.read_bloom[level + 2];
                let end = time("bloom", false, level == 0);
                pass(
                    &pipelines.grow,
                    source,
                    &[&targets.bloom[level]],
                    Some(spread),
                    end,
                );
            }
        }

        let all = time("composite", true, true);
        pass(
            &pipelines.composite,
            &targets.read_final,
            &[output],
            None,
            all,
        );
    }

    /// Runs one shader for every pixel of `outputs`. With `blend`, it is mixed into what is there.
    fn pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        input: &wgpu::BindGroup,
        outputs: &[&wgpu::TextureView],
        blend: Option<f32>,
        timestamps: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        let load = match blend {
            Some(_) => wgpu::LoadOp::Load,
            None => wgpu::LoadOp::Clear(wgpu::Color::BLACK),
        };
        let attachments: Vec<_> = outputs
            .iter()
            .map(|view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })
            })
            .collect();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("post"),
            color_attachments: &attachments,
            timestamp_writes: timestamps,
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.shared, &[]);
        pass.set_bind_group(1, input, &[]);
        if let Some(amount) = blend.map(f64::from) {
            pass.set_blend_constant(wgpu::Color {
                r: amount,
                g: amount,
                b: amount,
                a: amount,
            });
        }
        pass.draw(0..3, 0..1);
    }

    pub fn targets(
        &self,
        device: &wgpu::Device,
        size: (u32, u32),
        scene: &wgpu::TextureView,
        depth: &wgpu::TextureView,
    ) -> PostTargets {
        let texture = |label, size: (u32, u32), levels| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: levels,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: SCENE_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let view = |label, size| texture(label, size, 1).create_view(&Default::default());
        let read = |layout, views: &[&wgpu::TextureView]| {
            let entries: Vec<_> = (0..)
                .zip(views)
                .map(|(binding, view)| wgpu::BindGroupEntry {
                    binding,
                    resource: wgpu::BindingResource::TextureView(view),
                })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("post input"),
                layout,
                entries: &entries,
            })
        };

        // Rounded up, so the last row and column of an odd size are not lost.
        let half_size = (size.0.div_ceil(2), size.1.div_ceil(2));
        let layouts = &self.layouts;
        let focus = self.options.depth_of_field.then(|| {
            let half = view("half size", half_size);
            let far = view("far blur", half_size);
            let near = view("near blur", half_size);
            FocusTargets {
                focused: view("focused", size),
                read_scene: read(&layouts.setup, &[scene, depth]),
                read_half: read(&layouts.one, &[&half]),
                read_layers: read(&layouts.combine, &[scene, depth, &far, &near]),
                half,
                far,
                near,
            }
        });
        let picture = focus.as_ref().map_or(scene, |focus| &focus.focused);

        let mut bloom = Vec::new();
        if self.options.bloom {
            // A texture can't have more levels than it takes to shrink it to one pixel.
            let levels = BLOOM_LEVELS.min(half_size.0.max(half_size.1).ilog2() + 1);
            let texture = texture("bloom", half_size, levels);
            bloom.extend((0..levels).map(|level| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            }));
        }
        // wgpu starts textures out black. With a strength of 0, not even that matters.
        let no_bloom = view("no bloom", (1, 1));
        let spill = bloom.first().unwrap_or(&no_bloom);
        PostTargets {
            read_bloom: std::iter::once(picture)
                .chain(&bloom)
                .map(|view| read(&layouts.one, &[view]))
                .collect(),
            read_final: read(&layouts.two, &[picture, spill]),
            focus,
            bloom,
        }
    }
}

impl PostUniform {
    fn new(view: &View, options: PostOptions) -> Self {
        let style = view.style;
        let (grade, vignette) = (style.get::<Grade>(), style.get::<Vignette>());
        // The sections of effects that are off don't exist. Their values are not read then.
        let focus = match options.depth_of_field {
            true => style.get::<Focus>().clone(),
            false => Focus::default(),
        };
        Self {
            shadow_tint: tint(grade.shadows),
            exposure: grade.exposure,
            light_tint: tint(grade.highlights),
            contrast: grade.contrast,
            saturation: grade.saturation,
            shoulder: grade.shoulder,
            vignette_strength: vignette.strength,
            vignette_size: vignette.size,
            bloom: match options.bloom {
                true => style.get::<BloomStyle>().strength,
                false => 0.0,
            },
            focus_distance: view.focus_distance,
            blur: focus.blur,
            blur_limit: focus.limit,
            sharp_range: focus.range,
            near_plane: NEAR,
            resolution: view.resolution,
            padding: 0.0,
        }
    }
}

/// Scales a colour so that multiplying by it changes the hue but not the brightness.
fn tint(color: Color) -> [f32; 3] {
    let [r, g, b] = color.0;
    let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    if luminance > 0.0 {
        color.0.map(|channel| channel / luminance)
    } else {
        [1.0; 3]
    }
}

impl Layouts {
    fn new(device: &wgpu::Device) -> Self {
        let layout = |types: &[wgpu::BindingType]| {
            let entries: Vec<_> = (0..)
                .zip(types)
                .map(|(binding, &ty)| wgpu::BindGroupLayoutEntry {
                    binding,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty,
                    count: None,
                })
                .collect();
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("post"),
                entries: &entries,
            })
        };
        let texture = |sample_type, multisampled| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled,
        };
        let color = texture(wgpu::TextureSampleType::Float { filterable: true }, false);
        let depth = texture(wgpu::TextureSampleType::Depth, true);
        Self {
            shared: layout(&[
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ]),
            setup: layout(&[color, depth]),
            combine: layout(&[color, depth, color, color]),
            one: layout(&[color]),
            two: layout(&[color, color]),
        }
    }
}

impl Pipelines {
    fn new(
        device: &wgpu::Device,
        layouts: &Layouts,
        output_format: wgpu::TextureFormat,
    ) -> Result<Self> {
        let pipeline = |module: &_, entry, input, format: wgpu::TextureFormat, outputs, blend| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(entry),
                bind_group_layouts: &[Some(&layouts.shared), Some(input)],
                immediate_size: 0,
            });
            let target = Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("vs_screen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &vec![target; outputs],
                }),
                multiview_mask: None,
                cache: None,
            })
        };

        let source = shader::read("dof.wgsl")?;
        let (setup, blur, combine) = shader::build(device, "dof.wgsl", &source, |module| {
            (
                pipeline(module, "fs_setup", &layouts.setup, SCENE_FORMAT, 1, None),
                pipeline(module, "fs_blur", &layouts.one, SCENE_FORMAT, 2, None),
                pipeline(
                    module,
                    "fs_combine",
                    &layouts.combine,
                    SCENE_FORMAT,
                    1,
                    None,
                ),
            )
        })?;
        // new * amount + old * (1 - amount)
        let mix = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Constant,
            dst_factor: wgpu::BlendFactor::OneMinusConstant,
            operation: wgpu::BlendOperation::Add,
        };
        let mix = wgpu::BlendState {
            color: mix,
            alpha: mix,
        };
        let source = shader::read("bloom.wgsl")?;
        let (shrink, grow) = shader::build(device, "bloom.wgsl", &source, |module| {
            (
                pipeline(module, "fs_shrink", &layouts.one, SCENE_FORMAT, 1, None),
                pipeline(module, "fs_grow", &layouts.one, SCENE_FORMAT, 1, Some(mix)),
            )
        })?;
        let source = shader::read("composite.wgsl")?;
        let composite = shader::build(device, "composite.wgsl", &source, |module| {
            pipeline(module, "fs_main", &layouts.two, output_format, 1, None)
        })?;
        Ok(Self {
            setup,
            blur,
            combine,
            shrink,
            grow,
            composite,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tint_keeps_brightness() {
        let [r, g, b] = tint(Color([0.1, 0.4, 0.3]));
        assert!((0.2126 * r + 0.7152 * g + 0.0722 * b - 1.0).abs() < 1e-5);
        assert_eq!(tint(Color([0.0; 3])), [1.0; 3]);
    }
}
