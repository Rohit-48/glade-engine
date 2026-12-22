//! Values that are the same for everything drawn in one frame.

use bytemuck::{Pod, Zeroable};
use glam::{
    Mat4, Vec3,
    camera::rh::{proj::directx, view},
};

use crate::{
    animation::MAX_JOINTS,
    scene::{Area, Lighting},
    sim::Snapshot,
    style::{Style, bake_ramp},
};

const RAMP_SIZE: usize = 64;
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
    moss_root: [f32; 3],
    moss_coverage: f32,
    moss_tip: [f32; 3],
    moss_softness: f32,
    grass_root: [f32; 3],
    grass_height: f32,
    grass_tip: [f32; 3],
    grass_width: f32,
    grass_pale: [f32; 3],
    grass_bend: f32,
    wind_direction: [f32; 2],
    wind_strength: f32,
    wind_speed: f32,
    gust_size: f32,
    fade_start: f32,
    fade_end: f32,
    grass_amount: f32,
    tuft_height: f32,
    grass_gradient: f32,
    foliage_shade: f32,
    foliage_sway: f32,
    through_color: [f32; 3],
    through: f32,
    liquid_surface: Vec3,
    liquid_density: f32,
    liquid_normal: Vec3,
    liquid_line: f32,
    glass_edge: [f32; 3],
    glass_power: f32,
    glass_strength: f32,
    glass_highlight: f32,
    refraction: f32,
    liquid_ripple: f32,
    glow: f32,
    liquid_scatter: f32,
    push: f32,
    padding: f32,
    player: Vec3,
    push_radius: f32,
    ramp: [[f32; 4]; RAMP_SIZE],
}

impl FrameUniform {
    fn new(aspect: f32, style: &Style, snapshot: &Snapshot, lighting: &Lighting) -> Self {
        let sun = style.sun.direction();
        let shadow = &lighting.shadow_area;
        let shadow_width = shadow.radius * 2.0;
        let pool = PoolCone::new(&lighting.pool, sun);
        let (grass, moss, wind) = (&style.grass, &style.moss, &style.wind);
        let (foliage, glass, liquid) = (&style.foliage, &style.glass, &style.liquid);
        let lantern = &snapshot.lantern;
        let (wind_x, wind_z) = wind.direction.to_radians().sin_cos();
        Self {
            view_proj: snapshot.camera.view_proj(aspect).to_cols_array_2d(),
            shadow_proj: shadow_proj(shadow, sun).to_cols_array_2d(),
            camera: snapshot.camera.position,
            fog_falloff: style.fog.falloff,
            sun_direction: sun,
            // smoothstep needs a width above zero.
            sun_softness: style.sun.softness.max(0.001),
            fog_color: style.fog.color.0,
            fog_density: style.fog.density,
            fill: style.fill,
            sun_strength: style.sun.strength,
            shadow_blur: style.sun.shadow_blur / shadow_width,
            // A wider blur looks further sideways, so it needs to start further off the surface.
            shadow_offset: style.sun.shadow_blur + 2.0 * shadow_width / SHADOW_MAP_SIZE as f32,
            pool_position: pool.position,
            pool_edge: style.pool.edge.max(0.001),
            pool_right: pool.right,
            pool_strength: style.pool.strength,
            pool_up: pool.up,
            pool_glow: style.pool.glow,
            pool_forward: pool.forward,
            time: snapshot.time,
            moss_root: moss.root.0,
            moss_coverage: moss.coverage,
            moss_tip: moss.tip.0,
            moss_softness: moss.softness.max(0.001),
            grass_root: grass.root.0,
            grass_height: grass.height,
            grass_tip: grass.tip.0,
            grass_width: grass.width,
            grass_pale: grass.pale.0,
            grass_bend: grass.bend,
            wind_direction: [wind_x, wind_z],
            wind_strength: wind.strength,
            wind_speed: wind.speed,
            gust_size: wind.gust_size.max(0.1),
            fade_start: grass.fade_start,
            fade_end: grass.fade_end.max(grass.fade_start + 0.001),
            grass_amount: grass.amount,
            tuft_height: moss.height,
            grass_gradient: grass.gradient.max(0.01),
            foliage_shade: foliage.shade,
            foliage_sway: foliage.sway,
            through_color: foliage.through_color.0,
            through: foliage.through,
            liquid_surface: lantern.surface,
            liquid_density: liquid.density,
            liquid_normal: Vec3::new(-lantern.tilt.x, 1.0, -lantern.tilt.y).normalize(),
            liquid_line: liquid.line,
            glass_edge: glass.edge.0,
            glass_power: glass.power,
            glass_strength: glass.strength,
            glass_highlight: glass.highlight,
            refraction: glass.refraction,
            liquid_ripple: liquid.ripple,
            glow: style.glow.asleep + (style.glow.awake - style.glow.asleep) * lantern.wake,
            liquid_scatter: liquid.scatter,
            push: snapshot.player.map_or(0.0, |_| grass.push),
            padding: 0.0,
            player: snapshot.player.unwrap_or_default(),
            push_radius: grass.push_radius.max(0.01),
            ramp: bake_ramp::<RAMP_SIZE>(&style.ramp).map(|[r, g, b]| [r, g, b, 1.0]),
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

/// The uniform buffers and their bind group, used as group 0 by every scene shader.
pub struct Frame {
    buffer: wgpu::Buffer,
    /// One matrix per joint of the character's skeleton.
    joints: wgpu::Buffer,
    pub layout: wgpu::BindGroupLayout,
    pub group: wgpu::BindGroup,
}

impl Frame {
    pub fn new(device: &wgpu::Device) -> Self {
        let entry = |binding, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame"),
            entries: &[
                entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                entry(1, wgpu::ShaderStages::VERTEX),
            ],
        });
        let buffer = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let joints = buffer("joints", MAX_JOINTS * size_of::<Mat4>());
        let buffer = buffer("frame", size_of::<FrameUniform>());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: joints.as_entire_binding(),
                },
            ],
        });
        Self {
            buffer,
            joints,
            layout,
            group,
        }
    }

    pub fn update(
        &self,
        queue: &wgpu::Queue,
        aspect: f32,
        style: &Style,
        snapshot: &Snapshot,
        lighting: &Lighting,
    ) {
        let uniform = FrameUniform::new(aspect, style, snapshot, lighting);
        queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&uniform));
        queue.write_buffer(&self.joints, 0, bytemuck::cast_slice(&snapshot.joints));
    }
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
