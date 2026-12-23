//! Values that are the same for everything drawn in one frame.

use bytemuck::{Pod, Zeroable};
use glam::{
    Mat4, Vec3,
    camera::rh::{proj::directx, view},
};

use crate::{
    plugins::nearest_lamps,
    render::{Gpu, View},
    scene::{Area, Lighting},
    style::{Fog, Light, Wind, bake_ramp},
};

const RAMP_SIZE: usize = 64;
const MAX_LAMPS: usize = 16;
pub const SHADOW_MAP_SIZE: u32 = 2048;

/// Must match `Frame` in `common.wgsl`. Each Vec3 is followed by an f32, because WGSL aligns
/// vectors to 16 bytes.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameUniform {
    view_proj: [[f32; 4]; 4],
    shadow_proj: [[f32; 4]; 4],
    camera: Vec3,
    fog_falloff: f32,
    sun_direction: Vec3,
    sun_softness: f32,
    fog_color: [f32; 3],
    fog_density: f32,
    fill: f32,
    sun_strength: f32,
    shadow_blur: f32,
    shadow_offset: f32,
    pool_position: Vec3,
    pool_edge: f32,
    pool_right: Vec3,
    pool_strength: f32,
    pool_up: Vec3,
    pool_glow: f32,
    pool_forward: Vec3,
    time: f32,
    wind_direction: [f32; 2],
    wind_strength: f32,
    wind_speed: f32,
    gust_size: f32,
    lamp_count: u32,
    sun_open: f32,
    padding: f32,
    ramp: [[f32; 4]; RAMP_SIZE],
    lamps: [LampUniform; MAX_LAMPS],
}

/// Must match `Lamp` in `common.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct LampUniform {
    position: Vec3,
    range: f32,
    color: Vec3,
    padding: f32,
}

impl FrameUniform {
    fn new(view: &View, lighting: &Lighting) -> Self {
        let style = view.style;
        let (light, fog, wind) = (
            style.get::<Light>(),
            style.get::<Fog>(),
            style.get::<Wind>(),
        );
        let sun = light.sun.direction();
        let shadow = &lighting.shadow_area;
        let shadow_width = shadow.radius * 2.0;
        // Without a pool its strength is 0, so its place doesn't matter.
        let pool = PoolCone::new(&lighting.pool.unwrap_or_default(), sun);
        let pool_on = f32::from(u8::from(lighting.pool.is_some()));
        let (wind_x, wind_z) = wind.direction.to_radians().sin_cos();
        let mut lamps = [LampUniform::default(); MAX_LAMPS];
        let shining = nearest_lamps(view.world, view.alpha, view.camera.position, MAX_LAMPS);
        for (slot, (position, lamp)) in lamps.iter_mut().zip(&shining) {
            *slot = LampUniform {
                position: *position,
                range: lamp.range,
                color: Vec3::from(lamp.color.0) * lamp.strength,
                padding: 0.0,
            };
        }
        Self {
            view_proj: view.camera.view_proj(view.aspect).to_cols_array_2d(),
            shadow_proj: shadow_proj(shadow, sun).to_cols_array_2d(),
            camera: view.camera.position,
            fog_falloff: fog.falloff,
            sun_direction: sun,
            // smoothstep needs a width above zero.
            sun_softness: light.sun.softness.max(0.001),
            fog_color: fog.color.0,
            fog_density: fog.density,
            fill: light.fill,
            sun_strength: light.sun.strength,
            shadow_blur: light.sun.shadow_blur / shadow_width,
            // A wider blur looks further sideways, so it needs to start further off the surface.
            shadow_offset: light.sun.shadow_blur + 2.0 * shadow_width / SHADOW_MAP_SIZE as f32,
            pool_position: pool.position,
            pool_edge: light.pool.edge.max(0.001),
            pool_right: pool.right,
            pool_strength: light.pool.strength * pool_on,
            pool_up: pool.up,
            pool_glow: light.pool.glow * pool_on,
            pool_forward: pool.forward,
            time: view.time,
            wind_direction: [wind_x, wind_z],
            wind_strength: wind.strength,
            wind_speed: wind.speed,
            gust_size: wind.gust_size.max(0.1),
            lamp_count: shining.len() as u32,
            sun_open: light.sun.open,
            padding: 0.0,
            ramp: bake_ramp::<RAMP_SIZE>(&light.ramp).map(|[r, g, b]| [r, g, b, 1.0]),
            lamps,
        }
    }
}

/// Looks at the area from the sun. The sun is so far away that its rays are parallel, so this is
/// an orthographic projection: no perspective, everything keeps its size.
///
/// The area is fixed instead of following the camera, so shadow edges never shimmer.
fn shadow_proj(area: &Area, sun: Vec3) -> Mat4 {
    let r = area.radius;
    let view = view::look_to_mat4(area.center + sun * r, -sun, Vec3::Y);
    directx::orthographic(-r, r, -r, r, 0.0, 2.0 * r) * view
}

/// A spotlight above the pool, in line with the sun so that the sun's shadow map fits it too.
struct PoolCone {
    position: Vec3,
    /// Sideways and up, scaled so that the rim has length 1 at any distance from the light.
    right: Vec3,
    up: Vec3,
    forward: Vec3,
}

impl PoolCone {
    fn new(pool: &Area, sun: Vec3) -> Self {
        // Far enough away for the light to spread only a little.
        const DISTANCE_IN_RADII: f32 = 5.0;
        let forward = -sun;
        let right = forward.cross(Vec3::Y).normalize();
        Self {
            position: pool.center + sun * pool.radius * DISTANCE_IN_RADII,
            right: right * DISTANCE_IN_RADII,
            up: right.cross(forward) * DISTANCE_IN_RADII,
            forward,
        }
    }
}

/// The buffers and their bind group, used as group 0 by every scene shader.
pub struct Frame {
    buffer: wgpu::Buffer,
    /// The matrices of all skeletons, one after another.
    joints: wgpu::Buffer,
    pub layout: wgpu::BindGroupLayout,
    pub group: wgpu::BindGroup,
}

impl Frame {
    pub fn new(device: &wgpu::Device) -> Self {
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        // A uniform buffer has a fixed size, so the joints of any number of skeletons need storage.
        let storage = wgpu::BufferBindingType::Storage { read_only: true };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame"),
            entries: &[
                entry(
                    0,
                    wgpu::ShaderStages::VERTEX_FRAGMENT,
                    wgpu::BufferBindingType::Uniform,
                ),
                entry(1, wgpu::ShaderStages::VERTEX, storage),
            ],
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame"),
            size: size_of::<FrameUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let joints = joint_buffer(device, 64);
        Self {
            group: create_group(device, &layout, &buffer, &joints),
            buffer,
            joints,
            layout,
        }
    }

    pub fn update(&mut self, gpu: &Gpu, view: &View, lighting: &Lighting, joints: &[Mat4]) {
        let uniform = FrameUniform::new(view, lighting);
        gpu.queue
            .write_buffer(&self.buffer, 0, bytemuck::bytes_of(&uniform));
        if size_of_val(joints) as u64 > self.joints.size() {
            self.joints = joint_buffer(&gpu.device, joints.len() * 2);
            self.group = create_group(&gpu.device, &self.layout, &self.buffer, &self.joints);
        }
        gpu.queue
            .write_buffer(&self.joints, 0, bytemuck::cast_slice(joints));
    }
}

fn joint_buffer(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("joints"),
        size: (count * size_of::<Mat4>()) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn create_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    frame: &wgpu::Buffer,
    joints: &wgpu::Buffer,
) -> wgpu::BindGroup {
    fn entry(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
        wgpu::BindGroupEntry {
            binding,
            resource: buffer.as_entire_binding(),
        }
    }
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("frame"),
        layout,
        entries: &[entry(0, frame), entry(1, joints)],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Area = Area {
        center: Vec3::new(3.0, 1.0, -2.0),
        radius: 6.0,
    };

    fn sun() -> Vec3 {
        Vec3::new(0.4, 0.8, -0.5).normalize()
    }

    #[test]
    fn shadow_map_covers_its_area() {
        let proj = shadow_proj(&AREA, sun());
        assert!(proj.project_point3(AREA.center).truncate().length() < 1e-5);
        for direction in [Vec3::X, Vec3::Y, Vec3::Z, sun(), -sun(), Vec3::NEG_ONE] {
            let point = proj.project_point3(AREA.center + direction.normalize() * 5.99);
            assert!(point.x.abs() <= 1.0 && point.y.abs() <= 1.0, "{point}");
            assert!((0.0..=1.0).contains(&point.z), "{point}");
        }
        // Nearer to the sun means a smaller depth.
        let depth = |p| proj.project_point3(p).z;
        assert!(depth(AREA.center + sun()) < depth(AREA.center));
    }

    #[test]
    fn pool_rim_is_one_radius_from_the_centre() {
        let cone = PoolCone::new(&AREA, sun());
        // The same steps as pool_light in ramp.wgsl.
        let disc = |world: Vec3| {
            let v = world - cone.position;
            glam::vec2(v.dot(cone.right), v.dot(cone.up)) / v.dot(cone.forward)
        };
        assert!(disc(AREA.center).length() < 1e-5);
        let sideways = cone.right.normalize() * AREA.radius;
        assert!((disc(AREA.center + sideways).length() - 1.0).abs() < 1e-5);
    }
}
