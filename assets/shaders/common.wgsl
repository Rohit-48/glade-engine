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
    // Brightness of foliage where its vertex colour has no green.
    foliage_shade: f32,
    // How far a full gust moves the top of a plant, in units per radian of blade bend.
    foliage_sway: f32,
    through_color: vec3f,
    through: f32,
    // A point in the middle of the liquid's surface.
    liquid_surface: vec3f,
    liquid_density: f32,
    // Points away from the liquid. Straight up when it is at rest.
    liquid_normal: vec3f,
    liquid_line: f32,
    glass_edge: vec3f,
    glass_power: f32,
    glass_strength: f32,
    glass_highlight: f32,
    refraction: f32,
    liquid_ripple: f32,
    glow: f32,
    liquid_scatter: f32,
    // How far grass bends away from the character, in radians.
    push: f32,
    // Where the character stands.
    player: vec3f,
    push_radius: f32,
    ramp: array<vec4f, RAMP_SIZE>,
}

const RAMP_SIZE = 64;

@group(0) @binding(0) var<uniform> frame: Frame;

// Must match MAX_JOINTS in src/animation.rs.
const MAX_JOINTS = 64;
// Each one moves vertices from where they were modelled to where that joint is now. There is one
// set, because only the character has a skeleton.
@group(0) @binding(1) var<uniform> joints: array<mat4x4f, MAX_JOINTS>;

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
    // Vertex colour. On terrain, red is grass density and green is moss. On foliage, red is how
    // much it sways and green is brightness.
    @location(10) paint: vec3f,
}

// Which joints move a vertex, and how much each one counts.
struct Influence {
    @location(11) joints: vec4u,
    @location(12) weights: vec4f,
}

// Skinning: the weighted average of where each joint would put the vertex.
fn skinned(in: VertexIn, by: Influence) -> VertexIn {
    let m = joints[by.joints.x] * by.weights.x + joints[by.joints.y] * by.weights.y
        + joints[by.joints.z] * by.weights.z + joints[by.joints.w] * by.weights.w;
    var out = in;
    out.position = (m * vec4f(in.position, 1.0)).xyz;
    // The columns of the inverse transpose, up to a factor. It keeps normals at right angles to the
    // surface when a joint squashes it.
    let normals = mat3x3f(cross(m[1].xyz, m[2].xyz), cross(m[2].xyz, m[0].xyz), cross(m[0].xyz, m[1].xyz));
    out.normal = normalize(normals * in.normal);
    return out;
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

// Gusts are a noise pattern that scrolls over the meadow. Each blade also trembles by itself.
fn wind(position: vec2f, random: f32) -> f32 {
    let scrolled = position - frame.wind_direction * frame.wind_speed * frame.time;
    let gust = soft_noise(scrolled / frame.gust_size * 3.0);
    let tremble = sin(frame.time * (2.0 + random * 2.0) + random * 40.0) * 0.12;
    return frame.wind_strength * (0.25 + gust + tremble);
}

// Foliage moves with the wind that bends the grass. Its vertex colour says which parts move.
fn swayed_position(in: VertexIn) -> vec3f {
    let origin = in.model_w.xyz;
    let scale = length(in.model_y.xyz);
    // Neighbours get different numbers, so they don't move in step.
    let random = fract(origin.x * 0.73 + origin.z * 0.41);
    let flutter = sin(frame.time * 3.0 + dot(in.position, vec3f(4.0, 5.0, 3.0)) + random * 9.0) * 0.05;
    let push = (wind(origin.xz, random) + flutter * frame.wind_strength)
        * frame.foliage_sway * in.paint.r * scale;
    // The top sinks as it moves aside, like something bending rather than stretching.
    let offset = vec3f(frame.wind_direction.x * push, -0.4 * push * push, frame.wind_direction.y * push);
    return world_position(in) + offset;
}
