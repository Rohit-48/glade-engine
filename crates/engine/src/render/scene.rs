//! Copies a loaded scene to the GPU.

use std::{ops::Range, sync::Arc};

use glam::Mat4;
use hecs::Entity;
use wgpu::util::{DeviceExt, TextureDataOrder};

use super::{
    Shared, View,
    gpu::Gpu,
    mesh::{IS_HIGHLIGHTED, IS_IN_VIEW, Instance, Mesh, WET_BIT},
};
use crate::{
    animation::{Pose, Skeleton},
    assets::{
        gltf::{MaterialData, MaterialKind},
        texture::{Image, Mask},
    },
    family::in_view,
    plugins::{Glow, Highlight, LitAt, Wet},
    scene::{Hidden, Lighting, OnlyShadow, Scene, Shown, Tint},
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
    ranges: Vec<Instances>,
    items: Vec<DrawItem>,
    /// Models and instances of everything with drops of water on it.
    wet: Vec<(usize, u64)>,
}

/// A row of instances. Those that only cast a shadow come last.
#[derive(Clone, Default)]
struct Instances {
    visible: Range<u32>,
    with_shadow: Range<u32>,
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
    pub fn new(shared: &Shared, maps: [&wgpu::TextureView; 2], scene: &Scene) -> Self {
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
                maps,
                scene.leaf_mask.as_ref(),
            ),
            // Room for some more objects than the layout has.
            instances: instance_buffer(device, scene.objects.len() + 64),
            ranges: vec![Instances::default(); scene.models.len()],
            items,
            wet: Vec::new(),
        }
    }

    /// Collects everything that is visible now. Returns the matrices of all skeletons in a row.
    pub fn place_objects(&mut self, gpu: &Gpu, view: &View) -> Vec<Mat4> {
        type Look<'a> = (
            Option<&'a Glow>,
            Option<&'a Before<Glow>>,
            Option<&'a LitAt>,
            Option<&'a Tint>,
            Option<&'a Highlight>,
            Option<&'a Wet>,
        );
        type Animated<'a> = (&'a Pose, Option<&'a Before<Pose>>, &'a Arc<Skeleton>);
        type Visible<'a> = (
            Entity,
            &'a Shown,
            &'a Start,
            &'a Transform,
            Option<&'a Before<Transform>>,
            Look<'a>,
            Option<Animated<'a>>,
            Option<&'a Hidden>,
            Option<&'a OnlyShadow>,
        );
        // Whoever flies around sees them where they are in the world.
        let in_view = match view.simulated {
            Some(_) => in_view(view.world),
            None => Default::default(),
        };
        let to_picture = view.to_picture();
        let mut joints = Vec::new();
        let mut placed = Vec::new();
        for (entity, shown, start, now, before, look, animated, hidden, only_shadow) in
            view.world.query::<Visible>().iter()
        {
            if hidden.is_some_and(|hidden| hidden.0) {
                continue;
            }
            let place = between(before, now, view.alpha);
            // Most things never move, and those keep the exact matrix from the layout.
            let mut matrix = match place == start.0 {
                true => shown.start,
                false => place.matrix(),
            };
            let is_in_view = in_view.contains(&entity);
            if is_in_view {
                matrix = to_picture * matrix;
            }
            let mut instance = Instance::new(matrix);
            let (glow, glow_before, lit, tint, highlight, wet) = look;
            if let Some(glow) = glow {
                instance.glow = between(glow_before, glow, view.alpha).strength;
            }
            instance.glow *= lit.map_or(1.0, LitAt::glow);
            if glow.is_some_and(|glow| glow.vanishes) {
                // The shader knows it by the sign, also when it is off.
                instance.glow = -instance.glow.max(1e-4);
            }
            if let Some(tint) = tint {
                instance.tint = tint.0.0;
            }
            if highlight.is_some_and(|highlight| highlight.0) {
                instance.flags |= IS_HIGHLIGHTED;
            }
            if is_in_view {
                instance.flags |= IS_IN_VIEW;
            }
            if let Some(Wet(wet)) = wet {
                instance.flags |= ((wet.clamp(0.0, 1.0) * 255.0) as u32) << WET_BIT;
            }
            if let Some((pose, pose_before, skeleton)) = animated {
                instance.first_joint = joints.len() as u32;
                joints.extend(skeleton.matrices(&between(pose_before, pose, view.alpha)));
            }
            let only_shadow = only_shadow.is_some_and(|only| only.0);
            placed.push(((shown.model, only_shadow), shown.order, instance));
        }
        // The world has its own order, which changes when objects get other components.
        placed.sort_unstable_by_key(|(group, order, _)| (*group, *order));
        for (model, instances) in self.ranges.iter_mut().enumerate() {
            let before = |group| placed.partition_point(|(other, ..)| *other < group) as u32;
            let (start, end) = (before((model, false)), before((model + 1, false)));
            instances.visible = start..before((model, true));
            instances.with_shadow = start..end;
        }
        let wet = placed.iter().enumerate();
        let wet = wet.filter(|(_, (.., instance))| instance.flags >> WET_BIT != 0);
        self.wet = wet
            .map(|(index, (group, ..))| (group.0, index as u64))
            .collect();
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
            |instances| &instances.visible,
        );
    }

    /// Draws solid things without materials into the shadow map: either those that follow a skeleton or
    /// the others.
    pub fn draw_depth(&self, pass: &mut wgpu::RenderPass<'_>, skinned: bool) {
        let wanted = |item: &DrawItem| item.kind.is_solid() && item.mesh.is_skinned() == skinned;
        self.draw_items(pass, wanted, |_, _| {}, |instances| &instances.with_shadow);
    }

    /// Draws window panes in the same way.
    pub fn draw_panes(&self, pass: &mut wgpu::RenderPass<'_>) {
        let wanted = |item: &DrawItem| item.kind == MaterialKind::Window && !item.mesh.is_skinned();
        self.draw_items(pass, wanted, |_, _| {}, |instances| &instances.visible);
    }

    pub fn has_wet_things(&self) -> bool {
        !self.wet.is_empty()
    }

    /// Draws drops on wet things that don't follow a skeleton.
    pub fn draw_drops(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        wanted: impl Fn(MaterialKind) -> bool,
    ) {
        for (model, instance) in &self.wet {
            let start = instance * size_of::<Instance>() as u64;
            pass.set_vertex_buffer(1, self.instances.slice(start..));
            for item in &self.items {
                if item.model == *model && wanted(item.kind) && !item.mesh.is_skinned() {
                    item.mesh.draw_drops(pass);
                }
            }
        }
    }

    fn draw_items(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        wanted: impl Fn(&DrawItem) -> bool,
        prepare: impl Fn(&mut wgpu::RenderPass<'_>, &DrawItem),
        which: impl Fn(&Instances) -> &Range<u32>,
    ) {
        if self.items.is_empty() {
            return;
        }
        pass.set_vertex_buffer(1, self.instances.slice(..));
        for item in self.items.iter().filter(|item| wanted(item)) {
            let instances = which(&self.ranges[item.model]).clone();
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
            entry(4, texture(wgpu::TextureSampleType::Depth)),
        ],
    })
}

/// `maps` are what the sun and what the rain reaches.
fn create_light_group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    [shadow_map, cover_map]: [&wgpu::TextureView; 2],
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
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(cover_map),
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
