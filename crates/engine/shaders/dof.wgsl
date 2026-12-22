#include "post.wgsl"

// Depth of field in three steps: fs_setup shrinks the picture and works out how blurred each pixel
// is, fs_blur spreads the near and far parts, fs_combine lays them over the sharp picture.

const SAMPLES = 64;
const GOLDEN_ANGLE = 2.3999632;

// Signed blur radius as a share of the picture height. Negative is nearer than the focus.
//
// A lens draws a point as a disc whose size grows with 1 - focus / distance. That levels off far
// away but keeps growing towards the camera, so things in front blur faster than things behind.
fn blur_radius(depth: f32) -> f32 {
    // Depth is near_plane / distance, so this also works for the background, where depth is 0.
    let defocus = 1.0 - post.focus_distance * depth / post.near_plane;
    let outside = max(abs(defocus) - post.sharp_range, 0.0);
    return sign(defocus) * min(outside * post.blur, post.blur_limit);
}

fn nearest_depth(depth: texture_depth_multisampled_2d, pixel: vec2i) -> f32 {
    return max(
        max(textureLoad(depth, pixel, 0), textureLoad(depth, pixel, 1)),
        max(textureLoad(depth, pixel, 2), textureLoad(depth, pixel, 3)),
    );
}

// One broken pixel would spread over the whole picture, so nothing extreme gets in.
fn clean(color: vec3f) -> vec3f {
    return clamp(color, vec3f(0.0), vec3f(100.0));
}

@group(1) @binding(0) var scene: texture_2d<f32>;
@group(1) @binding(1) var scene_depth: texture_depth_multisampled_2d;

// Half size. Colour, and in alpha the signed blur radius in half-size pixels.
@fragment
fn fs_setup(in: ScreenOut) -> @location(0) vec4f {
    let last = vec2i(textureDimensions(scene)) - 1;
    let corner = vec2i(in.pixel.xy) * 2;
    var color = vec3f(0.0);
    var depth = 0.0;
    for (var i = 0; i < 4; i++) {
        let pixel = min(corner + vec2i(i & 1, i >> 1u), last);
        color += clean(textureLoad(scene, pixel, 0).rgb) * 0.25;
        depth = max(depth, nearest_depth(scene_depth, pixel));
    }
    return vec4f(color, blur_radius(depth) * f32(last.y + 1) * 0.5);
}

@group(1) @binding(0) var half_size: texture_2d<f32>;

struct Layers {
    @location(0) far: vec4f,
    // Alpha is how much of the pixel the near layer covers.
    @location(1) near: vec4f,
}

@fragment
fn fs_blur(in: ScreenOut) -> Layers {
    let size = vec2i(textureDimensions(half_size));
    let center = textureLoad(half_size, vec2i(in.pixel.xy), 0);
    let near_reach = post.blur_limit * f32(size.y);
    // At least a little, so that sharp objects don't leave their colour in the far layer.
    let far_reach = max(center.a, 2.0);

    var far = vec4f(0.0);
    var near = vec4f(0.0);
    for (var i = 0; i < SAMPLES; i++) {
        // Turning by the golden angle spreads points evenly over a disc.
        let radius = sqrt(f32(i) / f32(SAMPLES));
        let angle = f32(i) * GOLDEN_ANGLE;
        let direction = vec2f(cos(angle), sin(angle)) * radius;

        // A pixel adds light here only if its own disc reaches this far.
        let behind = sample_half(in.pixel.xy + direction * far_reach, size);
        let far_weight = step(0.01, behind.a) * saturate(behind.a - radius * far_reach + 1.0);
        far += vec4f(behind.rgb, 1.0) * far_weight;

        let front = sample_half(in.pixel.xy + direction * near_reach, size);
        let disc = max(-front.a, 1.0);
        // The light of one pixel is shared out over its disc, so big discs are fainter.
        let share = near_reach * near_reach / (f32(SAMPLES) * disc * disc);
        let near_weight = smoothstep(0.25, 0.75, -front.a)
            * saturate(-front.a - radius * near_reach + 1.0) * share;
        near += vec4f(front.rgb, 1.0) * near_weight;
    }
    let far_color = select(center.rgb, far.rgb / max(far.a, 0.001), far.a > 0.001);
    let near_color = near.rgb / max(near.a, 0.001);
    return Layers(vec4f(far_color, 1.0), vec4f(near_color, saturate(near.a)));
}

fn sample_half(position: vec2f, size: vec2i) -> vec4f {
    return textureLoad(half_size, clamp(vec2i(position), vec2i(0), size - 1), 0);
}

@group(1) @binding(2) var far_layer: texture_2d<f32>;
@group(1) @binding(3) var near_layer: texture_2d<f32>;

@fragment
fn fs_combine(in: ScreenOut) -> @location(0) vec4f {
    let pixel = vec2i(in.pixel.xy);
    let sharp = clean(textureLoad(scene, pixel, 0).rgb);
    let height = f32(textureDimensions(scene).y);
    let radius = blur_radius(nearest_depth(scene_depth, pixel)) * height;

    let far = soften(far_layer, in.uv).rgb;
    let near = soften(near_layer, in.uv);
    let color = mix(sharp, far, smoothstep(0.5, 2.0, radius));
    // Near colour was not multiplied by its cover, so average the two separately.
    return vec4f(mix(color, near.rgb, near.a), 1.0);
}

// Averages a few neighbours, which hides the gaps between the samples of the blur.
fn soften(layer: texture_2d<f32>, uv: vec2f) -> vec4f {
    let step = 0.75 / vec2f(textureDimensions(layer));
    var sum = vec4f(0.0);
    for (var i = 0; i < 4; i++) {
        let corner = vec2f(f32(i & 1), f32(i >> 1u)) * 2.0 - 1.0;
        let texel = textureSampleLevel(layer, smooth_sampler, uv + corner * step, 0.0);
        sum += vec4f(texel.rgb * texel.a, texel.a);
    }
    return vec4f(sum.rgb / max(sum.a, 0.001), sum.a * 0.25);
}
