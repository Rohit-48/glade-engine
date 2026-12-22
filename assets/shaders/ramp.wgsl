#include "common.wgsl"
#include "light.wgsl"

// One fragment shader per material kind. src/render/opaque.rs picks one by material name.

@group(2) @binding(0) var<uniform> material_color: vec4f;
@group(2) @binding(1) var material_texture: texture_2d<f32>;
@group(2) @binding(2) var material_sampler: sampler;

struct VertexOut {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) paint: vec3f,
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    return vertex_out(in);
}

@vertex
fn vs_skinned(in: VertexIn, by: Influence) -> VertexOut {
    return vertex_out(skinned(in, by));
}

fn vertex_out(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.world = world_position(in);
    out.clip = frame.view_proj * vec4f(out.world, 1.0);
    out.normal = world_normal(in);
    out.uv = in.uv;
    out.paint = in.paint;
    return out;
}

@fragment
fn fs_ramp(in: VertexOut) -> @location(0) vec4f {
    return shade(in, surface_color(in));
}

// Ground: dark soil where grass grows, because little light reaches it, and moss where painted.
@fragment
fn fs_terrain(in: VertexOut) -> @location(0) vec4f {
    let covered = in.paint.r * frame.grass_amount;
    let soil = mix(surface_color(in), frame.grass_root, covered);
    return shade(in, mix(soil, frame.moss_root, in.paint.g * (1.0 - covered)));
}

// Rock with moss on every surface that faces up.
@fragment
fn fs_moss_rock(in: VertexOut) -> @location(0) vec4f {
    let normal = normalize(in.normal);
    return shade(in, mix(surface_color(in), moss_base(), moss_amount(in.world, normal)));
}

fn surface_color(in: VertexOut) -> vec3f {
    return textureSample(material_texture, material_sampler, in.uv).rgb * material_color.rgb;
}

fn shade(in: VertexOut, albedo: vec3f) -> vec4f {
    let lit = albedo * ramp_light(in.world, normalize(in.normal));
    return vec4f(apply_fog(lit, in.world), 1.0);
}
