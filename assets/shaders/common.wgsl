// Shared by every scene shader through #include. Must match FrameUniform in src/render/frame.rs.
struct Frame {
    view_proj: mat4x4f,
    // World space to shadow map: xy from -1 to 1, z is depth from 0 to 1.
    shadow_proj: mat4x4f,
    camera: vec3f,
    fog_falloff: f32,
    // Points towards the sun.
    sun_direction: vec3f,
    sun_softness: f32,
    fog_color: vec3f,
    fog_density: f32,
    fill: f32,
    sun_strength: f32,
    // In shadow map widths.
    shadow_blur: f32,
    // In world units.
    shadow_offset: f32,
    pool_position: vec3f,
    pool_edge: f32,
    // These two are scaled so that the rim of the pool has length 1.
    pool_right: vec3f,
    pool_strength: f32,
    pool_up: vec3f,
    pool_glow: f32,
    pool_forward: vec3f,
    padding: f32,
    ramp: array<vec4f, RAMP_SIZE>,
}

const RAMP_SIZE = 64;

@group(0) @binding(0) var<uniform> frame: Frame;

struct VertexIn {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    // Matrices arrive one column per attribute. They advance once per instance, not per vertex.
    @location(3) model_x: vec4f,
    @location(4) model_y: vec4f,
    @location(5) model_z: vec4f,
    @location(6) model_w: vec4f,
    @location(7) normal_x: vec3f,
    @location(8) normal_y: vec3f,
    @location(9) normal_z: vec3f,
}

fn world_position(in: VertexIn) -> vec3f {
    let model = mat4x4f(in.model_x, in.model_y, in.model_z, in.model_w);
    return (model * vec4f(in.position, 1.0)).xyz;
}

fn world_normal(in: VertexIn) -> vec3f {
    return mat3x3f(in.normal_x, in.normal_y, in.normal_z) * in.normal;
}
