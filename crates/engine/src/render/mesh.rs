//! Vertex layouts and GPU mesh buffers.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3};
use wgpu::util::DeviceExt;

use crate::assets::gltf::{Influence, MeshData, normal_matrix};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: Vec3,
    normal: Vec3,
    uv: Vec2,
    paint: Vec3,
}

/// Its outline should stand out. These must match `common.wgsl`.
pub const IS_HIGHLIGHTED: u32 = 1;
/// Nothing in the world is in front of it.
pub const IS_IN_VIEW: u32 = 2;
/// How wet it is, from 0 to 255, starts at this bit.
pub const WET_BIT: u32 = 8;
/// Every so many vertices, something wet has a drop.
const DROP_EVERY: u32 = 7;

/// Per-object data. Every object is drawn as an instance, even when there is only one.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Instance {
    model: [[f32; 4]; 4],
    normal: [[f32; 3]; 3],
    /// Multiplies its colours.
    pub tint: [f32; 3],
    /// Brightness of its `Glow` materials. Below 0 if it vanishes when it goes out.
    pub glow: f32,
    /// Where the matrices of its skeleton start.
    pub first_joint: u32,
    /// `IS_HIGHLIGHTED`, `IS_IN_VIEW` and how wet it is.
    pub flags: u32,
}

impl Instance {
    pub fn new(transform: Mat4) -> Self {
        Self {
            model: transform.to_cols_array_2d(),
            normal: normal_matrix(transform).to_cols_array_2d(),
            tint: [1.0; 3],
            glow: 1.0,
            first_joint: 0,
            flags: 0,
        }
    }
}

const VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 10 => Float32x3];
const INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 9] = wgpu::vertex_attr_array![
    3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4,
    7 => Float32x3, 8 => Float32x3, 9 => Float32x3, 13 => Float32x4, 14 => Uint32x2
];

pub fn vertex_layouts() -> [Option<wgpu::VertexBufferLayout<'static>>; 2] {
    [
        Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &VERTEX_ATTRIBUTES,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Instance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE_ATTRIBUTES,
        }),
    ]
}

/// The other way round: each instance is a drop that sits on one vertex of the mesh, and all of them belong
/// to one object. A stride of 0 reads the same object again and again.
pub fn drop_layouts() -> [Option<wgpu::VertexBufferLayout<'static>>; 2] {
    let [vertex, instance] = vertex_layouts();
    [
        vertex.map(|layout| wgpu::VertexBufferLayout {
            array_stride: layout.array_stride * u64::from(DROP_EVERY),
            step_mode: wgpu::VertexStepMode::Instance,
            ..layout
        }),
        instance.map(|layout| wgpu::VertexBufferLayout {
            array_stride: 0,
            ..layout
        }),
    ]
}

/// For meshes that follow a skeleton. Must match `Influence` in `common.wgsl`.
pub fn skinned_layouts() -> [Option<wgpu::VertexBufferLayout<'static>>; 3] {
    const ATTRIBUTES: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![11 => Uint8x4, 12 => Float32x4];
    let [vertex, instance] = vertex_layouts();
    let influence = wgpu::VertexBufferLayout {
        array_stride: size_of::<Influence>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRIBUTES,
    };
    [vertex, instance, Some(influence)]
}

pub struct Mesh {
    vertices: wgpu::Buffer,
    influences: Option<wgpu::Buffer>,
    indices: wgpu::Buffer,
    index_count: u32,
    vertex_count: u32,
}

impl Mesh {
    pub fn new(device: &wgpu::Device, data: &MeshData) -> Self {
        let vertices: Vec<_> = data
            .positions
            .iter()
            .zip(&data.normals)
            .zip(&data.uvs)
            .zip(&data.colors)
            .map(|(((&position, &normal), &uv), &paint)| Vertex {
                position,
                normal,
                uv,
                paint,
            })
            .collect();
        let buffer = |label, contents, usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        Self {
            vertices: buffer(
                "vertices",
                bytemuck::cast_slice(&vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            influences: data.influences.as_ref().map(|influences| {
                buffer(
                    "influences",
                    bytemuck::cast_slice(influences),
                    wgpu::BufferUsages::VERTEX,
                )
            }),
            indices: buffer(
                "indices",
                bytemuck::cast_slice(&data.indices),
                wgpu::BufferUsages::INDEX,
            ),
            index_count: data.indices.len() as u32,
            vertex_count: vertices.len() as u32,
        }
    }

    pub fn is_skinned(&self) -> bool {
        self.influences.is_some()
    }

    /// Draws drops on it with `drop_layouts`. The object must already be bound to slot 1.
    pub fn draw_drops(&self, pass: &mut wgpu::RenderPass<'_>) {
        // The last one must still be a whole vertex away from the end.
        let drops = self.vertex_count / DROP_EVERY;
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.draw(0..6, 0..drops);
    }

    /// Draws a range of instances. The instance buffer must already be bound to slot 1.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, instances: std::ops::Range<u32>) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        if let Some(influences) = &self.influences {
            pass.set_vertex_buffer(2, influences.slice(..));
        }
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.index_count, 0, instances);
    }
}
