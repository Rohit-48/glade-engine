//! Copies a loaded scene to the GPU.

use std::{ops::Range, sync::Arc};

use glam::Mat4;
use wgpu::util::{DeviceExt, TextureDataOrder};

use super::{
    Shared, View,
    gpu::Gpu,
    mesh::{Instance, Mesh},
};
use crate::{
    animation::{Pose, Skeleton},
    assets::{
        gltf::{MaterialData, MaterialKind},
        texture::{Image, Mask},
    },
    plugins::{Glow, Highlight},
    scene::{Hidden, Lighting, Scene, Shown, Tint},
    transform::{Before, Start, Transform, between},
};

/// A scene on the GPU, ready to draw.
pub struct GpuScene {
    pub lighting: Lighting,
    /// Shadow map and leaf mask, group 1 in `light.wgsl`.
    pub light_group: wgpu::BindGroup,
    /// One per visible object. Objects that share a model sit next to each other, so one draw call
    /// covers them all.
    instances: wgpu::Buffer,
    /// Which instances belong to each model.
    ranges: Vec<Range<u32>>,
    items: Vec<DrawItem>,
}

/// One mesh with one material, drawn once for every object that uses it.
struct DrawItem {
    mesh: Mesh,
    material: wgpu::BindGroup,
    kind: MaterialKind,
    /// Index into `Scene::models`.
    model: usize,
}

impl GpuScene {
    pub fn new(shared: &Shared, shadow_map: &wgpu::TextureView, scene: &Scene) -> Self {
        let gpu = &shared.gpu;
        let device = &gpu.device;
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("material"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            // Keeps the ground sharp when seen from a low angle.
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let white = upload_image(
            gpu,
            &Image {
                width: 1,
                height: 1,
                pixels: vec![255; 4],
            },
        );

        let mut items = Vec::new();
        for (index, model) in scene.models.iter().enumerate() {
            let images: Vec<_> = model.images.iter().map(|i| upload_image(gpu, i)).collect();
            let materials: Vec<_> = model
                .materials
                .iter()
                .map(|material| {
                    let texture = material.image.map_or(&white, |image| &images[image]);
                    create_material(device, &shared.material_layout, material, texture, &sampler)
                })
                .collect();
            items.extend(model.meshes.iter().map(|mesh| DrawItem {
                mesh: Mesh::new(device, mesh),
                material: materials[mesh.material].clone(),
                kind: model.materials[mesh.material].kind,
                model: index,
            }));
        }

        Self {
            lighting: scene.lighting,
            light_group: create_light_group(
                gpu,
                &shared.light_layout,
                shadow_map,
                scene.leaf_mask.as_ref(),
            ),
            // Room for some more objects than the layout has.
            instances: instance_buffer(device, scene.objects.len() + 64),
            ranges: vec![0..0; scene.models.len()],
            items,
        }
    }

    /// Collects everything that is visible now. Returns the matrices of all skeletons in a row.
    pub fn place_objects(&mut self, gpu: &Gpu, view: &View) -> Vec<Mat4> {
        type Look<'a> = (
            Option<&'a Glow>,
            Option<&'a Before<Glow>>,
            Option<&'a Tint>,
            Option<&'a Highlight>,
        );
        type Animated<'a> = (&'a Pose, Option<&'a Before<Pose>>, &'a Arc<Skeleton>);
        type Visible<'a> = (
            &'a Shown,
            &'a Start,
            &'a Transform,
            Option<&'a Before<Transform>>,
            Look<'a>,
            Option<Animated<'a>>,
            Option<&'a Hidden>,
        );
        let mut joints = Vec::new();
        let mut placed = Vec::new();
        for (shown, start, now, before, look, animated, hidden) in
            view.world.query::<Visible>().iter()
        {
            if hidden.is_some_and(|hidden| hidden.0) {
                continue;
            }
            let place = between(before, now, view.alpha);
            // Most things never move, and those keep the exact matrix from the layout.
            let mut instance = Instance::new(match place == start.0 {
                true => shown.start,
                false => place.matrix(),
            });
            let (glow, glow_before, tint, highlight) = look;
            if let Some(glow) = glow {
                instance.glow = between(glow_before, glow, view.alpha).strength;
            }
            if let Some(tint) = tint {
                instance.tint = tint.0.0;
            }
            instance.highlight = highlight.is_some_and(|highlight| highlight.0).into();
            if let Some((pose, pose_before, skeleton)) = animated {
                instance.first_joint = joints.len() as u32;
                joints.extend(skeleton.matrices(&between(pose_before, pose, view.alpha)));
            }
            placed.push((shown.model, shown.order, instance));
        }
        // The world has its own order, which changes when objects get other components.
        placed.sort_unstable_by_key(|(model, order, _)| (*model, *order));
        for (model, range) in self.ranges.iter_mut().enumerate() {
            let start = placed.partition_point(|(other, ..)| *other < model) as u32;
            let end = placed.partition_point(|(other, ..)| *other <= model) as u32;
            *range = start..end;
        }
        let instances: Vec<_> = placed.into_iter().map(|(.., instance)| instance).collect();
        if size_of_val(instances.as_slice()) as u64 > self.instances.size() {
            self.instances = instance_buffer(&gpu.device, instances.len() * 2);
        }
        gpu.queue
            .write_buffer(&self.instances, 0, bytemuck::cast_slice(&instances));
        joints
    }

    /// Draws everything of one kind with the current pipeline: either things that follow a skeleton
    /// or the others. Materials are bound to group 2.
    pub fn draw_kind(&self, pass: &mut wgpu::RenderPass<'_>, kind: MaterialKind, skinned: bool) {
        self.draw_items(
            pass,
            |item| item.kind == kind && item.mesh.is_skinned() == skinned,
            |pass, item| {
                pass.set_bind_group(2, &item.material, &[]);
            },
        );
    }

    /// Draws solid things without materials: either those that follow a skeleton or the others.
    pub fn draw_depth(&self, pass: &mut wgpu::RenderPass<'_>, skinned: bool) {
        let wanted = |item: &DrawItem| item.kind.is_solid() && item.mesh.is_skinned() == skinned;
        self.draw_items(pass, wanted, |_, _| {});
    }

    fn draw_items(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        wanted: impl Fn(&DrawItem) -> bool,
        prepare: impl Fn(&mut wgpu::RenderPass<'_>, &DrawItem),
    ) {
        if self.items.is_empty() {
            return;
        }
        pass.set_vertex_buffer(1, self.instances.slice(..));
        for item in self.items.iter().filter(|item| wanted(item)) {
            let instances = self.ranges[item.model].clone();
            if !instances.is_empty() {
                prepare(pass, item);
                item.mesh.draw(pass, instances);
            }
        }
    }
}

fn instance_buffer(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("instances"),
        size: (count * size_of::<Instance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Must match group 1 in `light.wgsl`.
pub fn light_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        // Grass is lit per vertex.
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty,
        count: None,
    };
    let texture = |sample_type| wgpu::BindingType::Texture {
        sample_type,
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("light"),
        entries: &[
            entry(0, texture(wgpu::TextureSampleType::Depth)),
            entry(
                1,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
            ),
            entry(
                2,
                texture(wgpu::TextureSampleType::Float { filterable: true }),
            ),
            entry(
                3,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ],
    })
}

fn create_light_group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    shadow_map: &wgpu::TextureView,
    leaf_mask: Option<&Mask>,
) -> wgpu::BindGroup {
    // Without a mask, nothing holds back the light.
    let clear = Mask {
        width: 1,
        height: 1,
        pixels: vec![255],
    };
    let leaf_mask = leaf_mask.unwrap_or(&clear);
    // Filtering a comparison sampler blends four yes/no answers, not four depths.
    let shadow_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("shadow"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        compare: Some(wgpu::CompareFunction::LessEqual),
        ..Default::default()
    });
    let leaf_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("leaf mask"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let mask = gpu.device.create_texture_with_data(
        &gpu.queue,
        &wgpu::TextureDescriptor {
            label: Some("leaf mask"),
            size: wgpu::Extent3d {
                width: leaf_mask.width,
                height: leaf_mask.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        TextureDataOrder::LayerMajor,
        &leaf_mask.pixels,
    );
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("light"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(shadow_map),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&shadow_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(
                    &mask.create_view(&Default::default()),
                ),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(&leaf_sampler),
            },
        ],
    })
}

/// Must match group 2 in `surface.wgsl`.
pub fn material_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("material"),
        entries: &[
            entry(
                0,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
            entry(
                1,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                2,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ],
    })
}

fn create_material(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    material: &MaterialData,
    texture: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    let [r, g, b] = material.color;
    let color = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("material colour"),
        contents: bytemuck::bytes_of(&[r, g, b, 1.0]),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("material"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: color.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(texture),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

/// The sRGB format makes the GPU convert colours to linear light when a shader reads them.
fn upload_image(gpu: &Gpu, image: &Image) -> wgpu::TextureView {
    let (pixels, mip_level_count) = image.with_mipmaps();
    let texture = gpu.device.create_texture_with_data(
        &gpu.queue,
        &wgpu::TextureDescriptor {
            label: Some("material"),
            size: wgpu::Extent3d {
                width: image.width,
                height: image.height,
                depth_or_array_layers: 1,
            },
            mip_level_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        TextureDataOrder::LayerMajor,
        &pixels,
    );
    texture.create_view(&Default::default())
}
