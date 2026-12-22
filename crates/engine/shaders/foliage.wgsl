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
}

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
    out.clip = frame.view_proj * vec4f(out.world, 1.0);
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
    return world_position(in) + offset;
}

// Leaves are so thin that the side facing away from the sun lights up too, in a warmer green.
fn leaf_light(world: vec3f, normal: vec3f) -> vec3f {
    let facing = dot(normal, frame.sun_direction);
    let fill = frame.fill * mix(facing * 0.5 + 0.5, normal.y * 0.5 + 0.5, 0.5);
    let sunny_side = normal * select(-1.0, 1.0, facing > 0.0);
    let visible = sun_visibility(world, sunny_side, abs(facing));
    let front = smoothstep(0.0, frame.sun_softness, facing) * visible;
    let through = smoothstep(0.0, frame.sun_softness, -facing) * visible * foliage.through;
    let light = combine_light(fill, front + through, pool_light(world));
    return light * mix(vec3f(1.0), foliage.through_color, through);
}

struct ShapeOut {
    @builtin(position) clip: vec4f,
    @location(0) normal: vec3f,
    @location(1) uv: vec2f,
    @location(2) @interpolate(flat) object: u32,
}

@vertex
fn vs_shape(in: VertexIn, @builtin(instance_index) index: u32) -> ShapeOut {
    let clip = frame.view_proj * vec4f(swayed_position(in), 1.0);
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
