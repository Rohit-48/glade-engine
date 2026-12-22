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
    time: f32,
    moss_root: vec3f,
    moss_coverage: f32,
    moss_tip: vec3f,
    moss_softness: f32,
    grass_root: vec3f,
    grass_height: f32,
    grass_tip: vec3f,
    grass_width: f32,
    grass_pale: vec3f,
    grass_bend: f32,
    // Unit vector over the ground: x and z.
    wind_direction: vec2f,
    wind_strength: f32,
    wind_speed: f32,
    gust_size: f32,
    fade_start: f32,
    fade_end: f32,
    grass_amount: f32,
    tuft_height: f32,
    grass_gradient: f32,
    padding_a: f32,
    padding_b: f32,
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
    // Vertex colour. On terrain, red is grass density and green is moss.
    @location(10) paint: vec3f,
}

fn world_position(in: VertexIn) -> vec3f {
    let model = mat4x4f(in.model_x, in.model_y, in.model_z, in.model_w);
    return (model * vec4f(in.position, 1.0)).xyz;
}

fn world_normal(in: VertexIn) -> vec3f {
    return mat3x3f(in.normal_x, in.normal_y, in.normal_z) * in.normal;
}

// Smooth bumps from 0 to 1, about 5 units apart. Not random, but irregular enough not to notice.
fn soft_noise(p: vec2f) -> f32 {
    return 0.5 + 0.25 * (sin(p.x + 1.7 * sin(p.y * 0.6)) + sin(p.y * 1.3 + 1.1 * sin(p.x * 0.8 + 2.0)));
}

// The layer below the tufts. Tufts start in the same colour, so their roots disappear into it.
fn moss_base() -> vec3f {
    return mix(frame.moss_root, frame.moss_tip, 0.35);
}

// How much moss covers a rock at this point. Up-facing surfaces catch rain and light, so moss
// starts there. The noise breaks up the edge.
fn moss_amount(world: vec3f, normal: vec3f) -> f32 {
    let p = world.xz + world.y * vec2f(0.6, -0.8);
    let noise = 0.65 * soft_noise(p * 2.5) + 0.35 * soft_noise(p * 9.0);
    let edge = 1.0 - frame.moss_coverage + (noise - 0.5) * 0.6;
    return smoothstep(edge - frame.moss_softness, edge + frame.moss_softness, normal.y);
}
