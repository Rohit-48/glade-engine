#include "common.wgsl"

@group(2) @binding(1) var material_texture: texture_2d<f32>;
@group(2) @binding(2) var material_sampler: sampler;

// Solid objects only write depth, so they need no fragment shader.
@vertex
fn vs_main(in: VertexIn) -> @builtin(position) vec4f {
    return frame.shadow_proj * vec4f(world_position(in), 1.0);
}

@vertex
fn vs_skinned(in: VertexIn, by: Influence) -> @builtin(position) vec4f {
    return frame.shadow_proj * vec4f(world_position(skinned(in, by)), 1.0);
}

struct FoliageOut {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vs_foliage(in: VertexIn) -> FoliageOut {
    return FoliageOut(frame.shadow_proj * vec4f(swayed_position(in), 1.0), in.uv);
}

// Cuts the shadow to the outline of the leaf.
@fragment
fn fs_foliage(in: FoliageOut) {
    if textureSample(material_texture, material_sampler, in.uv).a < 0.5 {
        discard;
    }
}
