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
    // Unit vector over the ground: x and z.
    wind_direction: vec2f,
    wind_strength: f32,
    wind_speed: f32,
    gust_size: f32,
    lamp_count: u32,
    sun_open: f32,
    ramp: array<vec4f, RAMP_SIZE>,
    lamps: array<Lamp, MAX_LAMPS>,
}

struct Lamp {
    position: vec3f,
    range: f32,
    color: vec3f,
}

const RAMP_SIZE = 64;
const MAX_LAMPS = 16;

// Bits of `first_joint_flags.y`. Must match src/render/mesh.rs.
const IS_HIGHLIGHTED = 1u;
const IS_IN_VIEW = 2u;
// Things in view count as this many times nearer than they are, so nothing in the world hides them.
const IN_VIEW_NEARER = 4.0;

@group(0) @binding(0) var<uniform> frame: Frame;

// Each one moves vertices from where they were modelled to where that joint is now. The matrices of
// all skeletons follow each other.
@group(0) @binding(1) var<storage, read> joints: array<mat4x4f>;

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
    // Multiplies the object's colours. The fourth number is the brightness of its glowing parts.
    @location(13) tint_glow: vec4f,
    // Its first matrix in `joints`, and what is special about it, see IS_HIGHLIGHTED and IS_IN_VIEW.
    @location(14) first_joint_flags: vec2u,
}

// Which joints move a vertex, and how much each one counts.
struct Influence {
    @location(11) joints: vec4u,
    @location(12) weights: vec4f,
}

// Skinning: the weighted average of where each joint would put the vertex.
fn skinned(in: VertexIn, by: Influence) -> VertexIn {
    let j = by.joints + in.first_joint_flags.x;
    let m = joints[j.x] * by.weights.x + joints[j.y] * by.weights.y
        + joints[j.z] * by.weights.z + joints[j.w] * by.weights.w;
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

// Where a point of an object is on the screen. Its depth there is near_plane / distance. Multiplying only
// the depth moves something in front of other things without changing how large it looks.
fn screen_position(in: VertexIn, world: vec3f) -> vec4f {
    var clip = frame.view_proj * vec4f(world, 1.0);
    if (in.first_joint_flags.y & IS_IN_VIEW) != 0u {
        clip.z *= IN_VIEW_NEARER;
    }
    return clip;
}

fn world_normal(in: VertexIn) -> vec3f {
    return mat3x3f(in.normal_x, in.normal_y, in.normal_z) * in.normal;
}

// Smooth bumps from 0 to 1, about 5 units apart. Not random, but irregular enough not to notice.
fn soft_noise(p: vec2f) -> f32 {
    return 0.5 + 0.25 * (sin(p.x + 1.7 * sin(p.y * 0.6)) + sin(p.y * 1.3 + 1.1 * sin(p.x * 0.8 + 2.0)));
}

// Gusts are a noise pattern that scrolls over the meadow. Each blade also trembles by itself.
fn wind(position: vec2f, random: f32) -> f32 {
    let scrolled = position - frame.wind_direction * frame.wind_speed * frame.time;
    let gust = soft_noise(scrolled / frame.gust_size * 3.0);
    let tremble = sin(frame.time * (2.0 + random * 2.0) + random * 40.0) * 0.12;
    return frame.wind_strength * (0.25 + gust + tremble);
}
