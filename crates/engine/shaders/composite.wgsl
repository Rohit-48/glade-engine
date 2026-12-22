#include "post.wgsl"

@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var bloom: texture_2d<f32>;

// Middle grey. Contrast pushes values away from it.
const PIVOT = 0.18;

// Turns linear light of any brightness into the final 8-bit colour.
@fragment
fn fs_main(in: ScreenOut) -> @location(0) vec4f {
    var color: vec3f;
    if post.resolution < 1.0 {
        // Stretched, with soft steps between the larger pixels.
        color = textureSampleLevel(picture, smooth_sampler, in.uv, 0.0).rgb;
    } else {
        color = textureLoad(picture, vec2i(in.pixel.xy), 0).rgb;
    }
    color = mix(color, textureSampleLevel(bloom, smooth_sampler, in.uv, 0.0).rgb, post.bloom);
    color *= post.exposure * vignette(in.uv);
    color = to_srgb(tonemap(grade(color)));
    // 8 bits are too few for smooth dark gradients. Noise smaller than one step hides the bands.
    return vec4f(color + (noise(in.pixel.xy) - 0.5) / 255.0, 1.0);
}

fn vignette(uv: vec2f) -> f32 {
    // 0 in the centre, 1 in the corners.
    let distance = length(uv - 0.5) * sqrt(2.0);
    return 1.0 - post.vignette_strength * smoothstep(post.vignette_size, 1.0, distance);
}

fn grade(color: vec3f) -> vec3f {
    let tint = mix(post.shadow_tint, post.light_tint, smoothstep(0.0, 0.5, luminance(color)));
    let tinted = color * tint;
    let saturated = max(mix(vec3f(luminance(tinted)), tinted, post.saturation), vec3f(0.0));
    // A power curve through the pivot. Unlike a straight line it never goes below black.
    return PIVOT * pow(saturated / PIVOT, vec3f(post.contrast));
}

// Leaves everything below the shoulder alone, then bends towards 1 without ever reaching it.
fn tonemap(color: vec3f) -> vec3f {
    let room = max(1.0 - post.shoulder, 0.001);
    let over = max(color - post.shoulder, vec3f(0.0));
    return min(color, vec3f(post.shoulder)) + room * (1.0 - exp(-over / room));
}

fn to_srgb(color: vec3f) -> vec3f {
    let curve = 1.055 * pow(color, vec3f(1.0 / 2.4)) - 0.055;
    return select(curve, color * 12.92, color <= vec3f(0.0031308));
}

// Interleaved gradient noise: looks even, and is the same in every frame.
fn noise(pixel: vec2f) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2f(0.06711056, 0.00583715))));
}
