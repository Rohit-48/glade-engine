#include "common.wgsl"

// Only depth is written, so there is no fragment shader.
@vertex
fn vs_main(in: VertexIn) -> @builtin(position) vec4f {
    return frame.shadow_proj * vec4f(world_position(in), 1.0);
}
