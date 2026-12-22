//! Copies a loaded scene to the GPU.

use wgpu::util::{DeviceExt, TextureDataOrder};

use super::{
    Shared, View,
    gpu::Gpu,
    mesh::{Instance, Mesh},
};
use crate::{
    assets::{
        gltf::{MaterialData, MaterialKind},
        texture::{Image, Mask},
    },
    plugins::Glow,
    scene::{Lighting, Scene, Shown},
    transform::{Before, Start, Transform, between},
};

/// A scene on the GPU, ready to draw.
pub struct GpuScene {
    pub lighting: Lighting,
    /// Shadow map and leaf mask, group 1 in `light.wgsl`.
    pub light_group: wgpu::BindGroup,
    instances: wgpu::Buffer,
    /// Where each scene object sits in `instances`.
    slots: Vec<usize>,
    /// Which objects are no longer where the layout put them.
    moved: Vec<bool>,
    items: Vec<DrawItem>,
}

/// One mesh with one material, drawn once for every object that uses it.
struct DrawItem {
    mesh: Mesh,
    material: wgpu::BindGroup,
    kind: MaterialKind,
    instances: std::ops::Range<u32>,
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

        let mut instances = Vec::new();
        let mut items = Vec::new();
        let mut slots = vec![0; scene.objects.len()];
        for (index, model) in scene.models.iter().enumerate() {
            // Objects that share a model sit next to each other, so one draw call covers them all.
            let first = instances.len() as u32;
            for (object, slot) in scene.objects.iter().zip(&mut slots) {
                if object.model == index {
                    *slot = instances.len();
                    instances.push(Instance::new(object.transform));
                }
            }
            let range = first..instances.len() as u32;
            if range.is_empty() {
                continue;
            }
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
                instances: range.clone(),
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
            instances: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("instances"),
                contents: bytemuck::cast_slice(&instances),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            }),
            moved: vec![false; slots.len()],
            slots,
            items,
        }
    }

    /// Puts objects where their entities are, and lets them glow.
    pub fn move_objects(&mut self, queue: &wgpu::Queue, view: &View) {
        type Moving<'a> = (
            &'a Shown,
            &'a Start,
            &'a Transform,
            Option<&'a Before<Transform>>,
        );
        for (shown, start, now, before) in view.world.query::<Moving>().iter() {
            let place = between(before, now, view.alpha);
            // Most things never move, and those keep the exact matrix from the layout.
            let moved = &mut self.moved[shown.object];
            *moved |= place != start.0;
            if *moved {
                let offset = self.slots[shown.object] * size_of::<Instance>();
                let instance = Instance::new(place.matrix());
                queue.write_buffer(&self.instances, offset as u64, instance.place());
            }
        }
        type Glowing<'a> = (&'a Shown, &'a Glow, Option<&'a Before<Glow>>);
        for (shown, now, before) in view.world.query::<Glowing>().iter() {
            let strength = between(before, now, view.alpha).strength;
            let offset = self.slots[shown.object] * size_of::<Instance>() + Instance::GLOW_OFFSET;
            let bytes = bytemuck::bytes_of(&strength);
            queue.write_buffer(&self.instances, offset as u64, bytes);
        }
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
            prepare(pass, item);
            item.mesh.draw(pass, item.instances.clone());
        }
    }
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
