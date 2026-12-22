#include "common.wgsl"

@group(1) @binding(0) var<uniform> material_color: vec4f;
@group(1) @binding(1) var material_texture: texture_2d<f32>;
@group(1) @binding(2) var material_sampler: sampler;

@group(2) @binding(0) var shadow_map: texture_depth_2d;
@group(2) @binding(1) var shadow_sampler: sampler_comparison;
@group(2) @binding(2) var leaf_mask: texture_2d<f32>;
@group(2) @binding(3) var leaf_sampler: sampler;

struct VertexOut {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.world = world_position(in);
    out.clip = frame.view_proj * vec4f(out.world, 1.0);
    out.normal = world_normal(in);
    out.uv = in.uv;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4f {
    let albedo = textureSample(material_texture, material_sampler, in.uv).rgb * material_color.rgb;
    let lit = albedo * ramp_light(in.world, normalize(in.normal));
    return vec4f(apply_fog(lit, in.world), 1.0);
}

// Light is reduced to one number, how lit is this point, and the ramp turns that number into a
// colour. Shadows feed into the number, so they come out in the ramp's cool end, never black.
fn ramp_light(world: vec3f, normal: vec3f) -> vec3f {
    let facing = dot(normal, frame.sun_direction);

    // Half-Lambert: light that has bounced around. It fades gently all the way to the far side.
    let bounce = facing * 0.5 + 0.5;
    let sky = normal.y * 0.5 + 0.5;
    let fill = frame.fill * mix(bounce, sky, 0.5);

    // Direct light. The softness sets how wide the edge between lit and unlit is.
    let direct = smoothstep(0.0, frame.sun_softness, facing) * sun_visibility(world, normal, facing);
    let pool = pool_light(world);

    let amount = fill + direct * (frame.sun_strength + frame.pool_strength * pool);
    return sample_ramp(amount) * (1.0 + direct * pool * frame.pool_glow);
}

fn sample_ramp(amount: f32) -> vec3f {
    let at = clamp(amount, 0.0, 1.0) * f32(RAMP_SIZE - 1);
    let low = u32(at);
    let high = min(low + 1, u32(RAMP_SIZE - 1));
    return mix(frame.ramp[low].rgb, frame.ramp[high].rgb, fract(at));
}

// 1 in the sun, 0 in shadow. Averages 16 comparisons in a disc for a soft edge.
fn sun_visibility(world: vec3f, normal: vec3f, facing: f32) -> f32 {
    // Moving off the surface stops it from shadowing itself. Grazing light needs the most.
    let start = world + normal * frame.shadow_offset * (1.0 - 0.7 * clamp(facing, 0.0, 1.0));
    let clip = frame.shadow_proj * vec4f(start, 1.0);
    let uv = clip.xy * vec2f(0.5, -0.5) + 0.5;
    if any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) {
        return 1.0;
    }
    var sum = 0.0;
    for (var i = 0; i < 16; i++) {
        // A sunflower spiral covers a disc evenly.
        let radius = sqrt((f32(i) + 0.5) / 16.0) * frame.shadow_blur;
        let angle = f32(i) * 2.39996;
        let offset = vec2f(cos(angle), sin(angle)) * radius;
        sum += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + offset, clip.z);
    }
    return sum / 16.0;
}

// The gap in the leaves: a cone of light with the leaf mask projected through it.
fn pool_light(world: vec3f) -> f32 {
    let from_light = world - frame.pool_position;
    let depth = dot(from_light, frame.pool_forward);
    if depth <= 0.0 {
        return 0.0;
    }
    let disc = vec2f(dot(from_light, frame.pool_right), dot(from_light, frame.pool_up)) / depth;
    let rim = 1.0 - smoothstep(1.0 - frame.pool_edge, 1.0, length(disc));
    let leaves = textureSampleLevel(leaf_mask, leaf_sampler, disc * vec2f(0.5, -0.5) + 0.5, 0.0).r;
    return rim * leaves;
}

// Fog that is thickest at the ground and thins out exponentially with height. This is the exact
// amount of fog along the straight line from the camera to the point.
fn apply_fog(color: vec3f, world: vec3f) -> vec3f {
    let ray = world - frame.camera;
    let climb = frame.fog_falloff * ray.y;
    // (1 - exp(-x)) / x, which approaches 1 for level rays, where dividing would fail.
    let average = select((1.0 - exp(-climb)) / climb, 1.0, abs(climb) < 0.001);
    let at_camera = frame.fog_density * exp(-frame.fog_falloff * frame.camera.y);
    let clear = exp(-at_camera * average * length(ray));
    return mix(frame.fog_color, color, clear);
}
