#include "common.wgsl"
#include "light.wgsl"

// Flowers and leaves: thin, visible from both sides, moved by the wind and cut out by alpha.

@group(2) @binding(0) var<uniform> material_color: vec4f;
@group(2) @binding(1) var material_texture: texture_2d<f32>;
@group(2) @binding(2) var material_sampler: sampler;

struct VertexOut {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) brightness: f32,
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.world = swayed_position(in);
    out.clip = frame.view_proj * vec4f(out.world, 1.0);
    out.normal = world_normal(in);
    out.uv = in.uv;
    out.brightness = mix(frame.foliage_shade, 1.0, in.paint.g);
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
    let albedo = texel.rgb * material_color.rgb * in.brightness;
    let color = apply_fog(albedo * leaf_light(in.world, normal), in.world);
    return vec4f(color, saturate(coverage));
}
