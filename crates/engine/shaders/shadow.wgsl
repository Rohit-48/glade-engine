#include "common.wgsl"

// Solid objects only write depth, so they need no fragment shader.
@vertex
fn vs_main(in: VertexIn) -> @builtin(position) vec4f {
    return frame.shadow_proj * vec4f(world_position(in), 1.0);
}

@vertex
fn vs_skinned(in: VertexIn, by: Influence) -> @builtin(position) vec4f {
    return frame.shadow_proj * vec4f(world_position(skinned(in, by)), 1.0);
}
