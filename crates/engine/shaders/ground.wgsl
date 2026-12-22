#include "common.wgsl"
#include "light.wgsl"
#include "surface.wgsl"
#include "growth.wgsl"

// The surfaces that grass and moss grow on.

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    return vertex_out(in);
}

// Ground: dark soil where grass grows, because little light reaches it, and moss where painted.
@fragment
fn fs_terrain(in: VertexOut) -> @location(0) vec4f {
    let covered = in.paint.r * growth.grass_amount;
    let soil = mix(surface_color(in), growth.grass_root, covered);
    return shade(in, mix(soil, growth.moss_root, in.paint.g * (1.0 - covered)));
}

// Rock with moss on every surface that faces up.
@fragment
fn fs_moss_rock(in: VertexOut) -> @location(0) vec4f {
    let normal = normalize(in.normal);
    return shade(in, mix(surface_color(in), moss_base(), moss_amount(in.world, normal)));
}
