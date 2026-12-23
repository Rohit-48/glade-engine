#include "common.wgsl"
#include "light.wgsl"
#include "shapes.wgsl"

// Flowers and leaves: thin, visible from both sides, moved by the wind and cut out by alpha.

// Must match FoliageUniform in src/plugins/foliage.rs.
struct Foliage {
    // Colour and share of the light that shines through a leaf.
    through_color: vec3f,
    through: f32,
    // Brightness where the vertex colour has no green.
    shade: f32,
    // How far a full gust moves the top of a plant, in units per radian of blade bend.
    sway: f32,
    // How large drops of water on a leaf are.
    drop_size: f32,
    rustler_count: u32,
    rustlers: array<Rustler, MAX_RUSTLERS>,
}

// Somebody whom leaves make room for.
struct Rustler {
    // Where their feet are.
    place: vec3f,
    reach: f32,
    height: f32,
    // How far leaves right next to them move.
    push: f32,
    // From 0, standing still, to 1.
    stir: f32,
}

const MAX_RUSTLERS = 8;

@group(3) @binding(0) var<uniform> foliage: Foliage;

@group(2) @binding(0) var<uniform> material_color: vec4f;
@group(2) @binding(1) var material_texture: texture_2d<f32>;
@group(2) @binding(2) var material_sampler: sampler;

struct VertexOut {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) tint: vec3f,
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.world = swayed_position(in);
    out.clip = screen_position(in, out.world);
    out.normal = world_normal(in);
    out.uv = in.uv;
    out.tint = in.tint_glow.rgb * mix(foliage.shade, 1.0, in.paint.g);
    return out;
}

@fragment
fn fs_main(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let texel = textureSample(material_texture, material_sampler, in.uv);
    // The GPU turns alpha into a share of the pixel's four samples. Making the step from 0 to 1
    // exactly one pixel wide gives a smooth outline at every distance.
    let coverage = (texel.a - 0.5) / max(fwidth(texel.a), 0.001) + 0.5;
    if coverage <= 0.0 {
        discard;
    }
    let normal = normalize(in.normal) * select(-1.0, 1.0, front);
    let albedo = texel.rgb * material_color.rgb * in.tint;
    let light = leaf_light(in.world, normal) + lamp_light(in.world, normal);
    let color = apply_fog(albedo * light, in.world);
    return vec4f(color, saturate(coverage));
}

// Foliage moves with the wind that bends the grass. Its vertex colour says which parts move.
fn swayed_position(in: VertexIn) -> vec3f {
    let origin = in.model_w.xyz;
    let scale = length(in.model_y.xyz);
    // Neighbours get different numbers, so they don't move in step.
    let random = fract(origin.x * 0.73 + origin.z * 0.41);
    let flutter = sin(frame.time * 3.0 + dot(in.position, vec3f(4.0, 5.0, 3.0)) + random * 9.0) * 0.05;
    let push = (wind(origin.xz, random) + flutter * frame.wind_strength)
        * foliage.sway * in.paint.r * scale;
    // The top sinks as it moves aside, like something bending rather than stretching.
    let offset = vec3f(frame.wind_direction.x * push, -0.4 * push * push, frame.wind_direction.y * push);
    let world = world_position(in);
    return world + offset + make_room(world, random) * in.paint.r;
}

// Away from whoever comes near, the more the nearer. While they move, leaves tremble as well.
fn make_room(world: vec3f, random: f32) -> vec3f {
    var sum = vec3f(0.0);
    for (var i = 0u; i < foliage.rustler_count; i++) {
        let rustler = foliage.rustlers[i];
        let away = world - rustler.place;
        let distance = max(length(away.xz), 0.05);
        let near = saturate(1.0 - distance / rustler.reach);
        let level = smoothstep(-0.2, 0.1, away.y) * (1.0 - smoothstep(rustler.height, rustler.height + 0.4, away.y));
        let tremble = sin(frame.time * 11.0 + random * 20.0 + dot(world, vec3f(9.0, 7.0, 8.0))) * 0.3;
        let push = rustler.push * near * near * level * (0.3 + rustler.stir * (0.7 + tremble));
        sum += vec3f(away.x / distance, -0.35, away.z / distance) * push;
    }
    return sum;
}

// Leaves are so thin that the side facing away from the sun lights up too, in a warmer green.
fn leaf_light(world: vec3f, normal: vec3f) -> vec3f {
    let facing = dot(normal, frame.sun_direction);
    let fill = frame.fill * mix(facing * 0.5 + 0.5, normal.y * 0.5 + 0.5, 0.5);
    let sunny_side = normal * select(-1.0, 1.0, facing > 0.0);
    let visible = sun_visibility(world, sunny_side, abs(facing));
    let front = smoothstep(0.0, frame.sun_softness, facing);
    let through = smoothstep(0.0, frame.sun_softness, -facing) * foliage.through;
    let light = combine_light(fill, front + through, visible, pool_light(world));
    return light * mix(vec3f(1.0), foliage.through_color, through * visible);
}

struct ShapeOut {
    @builtin(position) clip: vec4f,
    @location(0) normal: vec3f,
    @location(1) uv: vec2f,
    @location(2) @interpolate(flat) object: u32,
}

@vertex
fn vs_shape(in: VertexIn, @builtin(instance_index) index: u32) -> ShapeOut {
    let clip = screen_position(in, swayed_position(in));
    return ShapeOut(clip, world_normal(in), in.uv, shape_number(in, index));
}

@fragment
fn fs_shape(in: ShapeOut, @builtin(front_facing) front: bool) -> @location(0) vec2u {
    if textureSample(material_texture, material_sampler, in.uv).a < 0.5 {
        discard;
    }
    let normal = normalize(in.normal) * select(-1.0, 1.0, front);
    return pack_shape(in.object, material_color.rgb, normal);
}

struct ShadowOut {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vs_shadow(in: VertexIn) -> ShadowOut {
    return ShadowOut(frame.shadow_proj * vec4f(swayed_position(in), 1.0), in.uv);
}

// Cuts the shadow to the outline of the leaf.
@fragment
fn fs_shadow(in: ShadowOut) {
    if textureSample(material_texture, material_sampler, in.uv).a < 0.5 {
        discard;
    }
}

// Drops of water on something that has just got wet. Every seventh vertex of its mesh gets one.

struct WetOut {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    // From -1 to 1.
    @location(1) at: vec2f,
}

fn drop_at(in: VertexIn, base: vec3f, vertex: u32, index: u32) -> WetOut {
    // How wet it is, from 0 to 255, is above the other flags. Drops dry one after the other.
    let amount = f32((in.first_joint_flags.y >> 8u) & 255u) / 255.0;
    let luck = cell_random(vec2f(f32(index), 3.0 + f32(index % 7u)));
    let left = saturate((amount * 1.25 - luck) * 4.0);
    var corners = array(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0));
    let corner = corners[vertex];
    let to_eye = normalize(frame.camera - base);
    let right = normalize(cross(vec3f(0.0, 1.0, 0.0), to_eye));
    let up = cross(to_eye, right);
    let size = foliage.drop_size * (0.6 + 0.8 * luck) * left;
    var out: WetOut;
    // In front of the leaf, whichever side is seen.
    out.world = base + to_eye * foliage.drop_size + (right * corner.x + up * corner.y) * size;
    out.clip = screen_position(in, out.world);
    out.at = corner;
    return out;
}

@vertex
fn vs_drop(in: VertexIn, @builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> WetOut {
    return drop_at(in, swayed_position(in), vertex, index);
}

@vertex
fn vs_still_drop(in: VertexIn, @builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> WetOut {
    return drop_at(in, world_position(in), vertex, index);
}

// A pale ball with a bright spot above and light collected at its lower side.
@fragment
fn fs_drop(in: WetOut) -> @location(0) vec4f {
    let from_middle = length(in.at);
    let soft = fwidth(from_middle);
    let cover = 1.0 - smoothstep(1.0 - soft, 1.0, from_middle);
    let spot = 1.0 - smoothstep(0.2, 0.35, distance(in.at, vec2f(-0.3, 0.4)));
    let below = smoothstep(0.3, 1.0, from_middle) * smoothstep(0.1, -0.6, in.at.y);
    let light = ramp_light(in.world, vec3f(0.0, 1.0, 0.0)) + lamp_light(in.world, vec3f(0.0, 1.0, 0.0));
    let color = mix(vec3f(0.62, 0.82, 0.88), vec3f(1.15), saturate(spot + 0.6 * below));
    let alpha = cover * mix(0.55, 1.0, saturate(spot + below));
    return vec4f(apply_fog(color * light, in.world), alpha);
}
