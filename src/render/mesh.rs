//! Vertex layouts and the built-in test shapes.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3};
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub position: Vec3,
    pub uv: Vec2,
    /// Linear colour multiplied with the texture.
    pub tint: Vec3,
}

/// Per-object data. Every object is drawn as an instance, even when there is only one.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Instance {
    pub model: Mat4,
}

const VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x3];
const INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4];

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

pub struct Mesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
}

impl Mesh {
    pub fn new(device: &wgpu::Device, label: &str, (vertices, indices): &Shape) -> Self {
        let buffer = |contents, usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        Self {
            vertices: buffer(bytemuck::cast_slice(vertices), wgpu::BufferUsages::VERTEX),
            indices: buffer(bytemuck::cast_slice(indices), wgpu::BufferUsages::INDEX),
            index_count: indices.len() as u32,
        }
    }

    /// Draws one instance. The instance buffer must already be bound to slot 1.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, instance: u32) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
        pass.draw_indexed(0..self.index_count, 0, instance..instance + 1);
    }
}

pub type Shape = (Vec<Vertex>, Vec<u16>);

/// A cube with sides of length 1 around the origin. Corners are not shared between faces, because
/// each face needs its own texture coordinates.
pub fn cube() -> Shape {
    // For each face, right x up points outwards, which makes the triangles counter-clockwise.
    let faces = [
        (Vec3::X, Vec3::Y),
        (Vec3::NEG_X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::Y),
        (Vec3::Z, Vec3::Y),
        (Vec3::X, Vec3::NEG_Z),
        (Vec3::X, Vec3::Z),
    ];
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for (right, up) in faces {
        let first = vertices.len() as u16;
        let center = right.cross(up) * 0.5;
        // Texture v runs downwards, so the bottom corners have v = 1.
        for (x, y) in [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)] {
            vertices.push(Vertex {
                position: center + right * (x - 0.5) + up * (0.5 - y),
                uv: Vec2::new(x, y),
                tint: Vec3::ONE,
            });
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
    (vertices, indices)
}

/// One triangle, visible from both sides, with a different colour at each corner.
pub fn triangle() -> Shape {
    let corner = |x: f32, y: f32, tint: Vec3| Vertex {
        position: Vec3::new(x, y, 0.0),
        uv: Vec2::new(x * 0.5 + 0.5, 0.5 - y * 0.5),
        tint,
    };
    let vertices = vec![
        corner(-1.0, -0.6, Vec3::new(2.5, 0.6, 0.6)),
        corner(1.0, -0.6, Vec3::new(2.2, 1.4, 0.5)),
        corner(0.0, 1.0, Vec3::new(0.6, 1.4, 3.0)),
    ];
    (vertices, vec![0, 1, 2, 0, 2, 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_faces_point_outwards() {
        let (vertices, indices) = cube();
        assert_eq!((vertices.len(), indices.len()), (24, 36));
        for corners in indices.as_chunks::<3>().0 {
            let [a, b, c] = corners.map(|i| vertices[i as usize].position);
            assert!((b - a).cross(c - a).dot(a + b + c) > 0.0);
        }
    }
}
