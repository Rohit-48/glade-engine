#include "post.wgsl"

@group(1) @binding(0) var source: texture_2d<f32>;

fn tap(uv: vec2f, x: f32, y: f32) -> vec3f {
    let texel = 1.0 / vec2f(textureDimensions(source));
    return textureSampleLevel(source, smooth_sampler, uv + vec2f(x, y) * texel, 0.0).rgb;
}

// Halves the picture. Reading a wide area instead of 2x2 pixels keeps small highlights from
// flickering as they move.
@fragment
fn fs_shrink(in: ScreenOut) -> @location(0) vec4f {
    let uv = in.uv;
    let inner = tap(uv, -1.0, -1.0) + tap(uv, 1.0, -1.0) + tap(uv, -1.0, 1.0) + tap(uv, 1.0, 1.0);
    let sides = tap(uv, -2.0, 0.0) + tap(uv, 2.0, 0.0) + tap(uv, 0.0, -2.0) + tap(uv, 0.0, 2.0);
    let corners = tap(uv, -2.0, -2.0) + tap(uv, 2.0, -2.0) + tap(uv, -2.0, 2.0) + tap(uv, 2.0, 2.0);
    let color = inner * 0.125 + tap(uv, 0.0, 0.0) * 0.125 + sides * 0.0625 + corners * 0.03125;
    return vec4f(color, 1.0);
}

// Doubles the picture with a soft 3x3 filter. The pipeline blends it into the next larger one.
@fragment
fn fs_grow(in: ScreenOut) -> @location(0) vec4f {
    let uv = in.uv;
    let sides = tap(uv, -1.0, 0.0) + tap(uv, 1.0, 0.0) + tap(uv, 0.0, -1.0) + tap(uv, 0.0, 1.0);
    let corners = tap(uv, -1.0, -1.0) + tap(uv, 1.0, -1.0) + tap(uv, -1.0, 1.0) + tap(uv, 1.0, 1.0);
    return vec4f(tap(uv, 0.0, 0.0) * 0.25 + sides * 0.125 + corners * 0.0625, 1.0);
}
