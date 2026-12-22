#include "common.wgsl"
#include "light.wgsl"
#include "surface.wgsl"

// The painterly material: light goes through the ramp.

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    return vertex_out(in);
}

@vertex
fn vs_skinned(in: VertexIn, by: Influence) -> VertexOut {
    return vertex_out(skinned(in, by));
}

@fragment
fn fs_ramp(in: VertexOut) -> @location(0) vec4f {
    return shade(in, surface_color(in));
}
