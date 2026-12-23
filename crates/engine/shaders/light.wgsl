// Light, shadow and fog, for shaders that also include common.wgsl.

@group(1) @binding(0) var shadow_map: texture_depth_2d;
@group(1) @binding(1) var shadow_sampler: sampler_comparison;
@group(1) @binding(2) var leaf_mask: texture_2d<f32>;
@group(1) @binding(3) var leaf_sampler: sampler;
// Depth seen from straight above: what is further down than this lies under a roof.
@group(1) @binding(4) var cover_map: texture_depth_2d;

// Light is reduced to one number, how lit is this point, and the ramp turns that number into a
// colour. Shadows feed into the number, so they come out in the ramp's cool end, never black.
fn ramp_light(world: vec3f, normal: vec3f) -> vec3f {
    let facing = dot(normal, frame.sun_direction);

    // Half-Lambert: light that has bounced around. It fades gently all the way to the far side.
    let bounce = facing * 0.5 + 0.5;
    let sky = normal.y * 0.5 + 0.5;
    let fill = frame.fill * mix(bounce, sky, 0.5);

    // Direct light. The softness sets how wide the edge between lit and unlit is.
    let direct = smoothstep(0.0, frame.sun_softness, facing);
    return combine_light(fill, direct, sun_visibility(world, normal, facing), pool_light(world));
}

// `direct` says how much a surface faces the sun, `visible` how much of the sun it sees.
fn combine_light(fill: f32, direct: f32, visible: f32, pool: Pool) -> vec3f {
    let sun = frame.sun_strength + frame.pool_strength * pool.light + frame.sun_open * pool.beyond;
    let glow = 1.0 + direct * visible * pool.light * frame.pool_glow;
    let through_ramp = sample_ramp(fill + direct * visible * sun) * glow;
    if frame.clean_edges <= 0.0 {
        return through_ramp;
    }
    // At the edge of a shadow, the way through the ramp shows every colour in between as a rim. The direct
    // way is a plain mix of the two sides.
    let full = frame.sun_strength + frame.pool_strength * (1.0 - pool.beyond) + frame.sun_open * pool.beyond;
    let share = visible * sun / max(full, 0.001);
    let straight = mix(sample_ramp(fill), sample_ramp(fill + direct * full), share) * glow;
    return mix(through_ramp, straight, frame.clean_edges);
}

fn sample_ramp(amount: f32) -> vec3f {
    let at = clamp(amount, 0.0, 1.0) * f32(RAMP_SIZE - 1);
    let low = u32(at);
    let high = min(low + 1, u32(RAMP_SIZE - 1));
    return mix(frame.ramp[low].rgb, frame.ramp[high].rgb, fract(at));
}

// 1 in the sun, 0 in shadow.
fn sun_visibility(world: vec3f, normal: vec3f, facing: f32) -> f32 {
    return things_in_the_sun(world, normal, facing) * clouds_in_the_sun(world);
}

// The shadow of a cloud: is there one where somebody at this point sees the sun?
fn clouds_in_the_sun(world: vec3f) -> f32 {
    if frame.cloud_shade <= 0.0 || frame.sun_direction.y <= 0.0 {
        return 1.0;
    }
    let at = cloud_place(world, frame.sun_direction);
    // The large bumps of the clouds in sky.wgsl. The smallest ones would only be noise on the ground.
    let thick = 0.55 * bumps(at) + 0.28 * bumps(at * 2.1 + 7.0) + 0.085;
    let edge = cloud_edge();
    return 1.0 - frame.cloud_shade * smoothstep(edge - 0.03, edge + 0.07, thick);
}

// 1 under the open sky, 0 under a roof. Works for vertices too.
fn open_to_rain(world: vec3f) -> f32 {
    let clip = frame.cover_proj * vec4f(world + vec3f(0.0, 0.04, 0.0), 1.0);
    let uv = clip.xy * vec2f(0.5, -0.5) + 0.5;
    if any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) {
        return 1.0;
    }
    return textureSampleCompareLevel(cover_map, shadow_sampler, uv, clip.z);
}

// Averages 16 comparisons in a disc for a soft edge.
fn things_in_the_sun(world: vec3f, normal: vec3f, facing: f32) -> f32 {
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

struct Pool {
    light: f32,
    // 1 where the leaves don't reach.
    beyond: f32,
}

// The gap in the leaves: a cone of light with the leaf mask projected through it.
fn pool_light(world: vec3f) -> Pool {
    let from_light = world - frame.pool_position;
    let depth = dot(from_light, frame.pool_forward);
    if depth <= 0.0 {
        return Pool(0.0, 1.0);
    }
    let disc = vec2f(dot(from_light, frame.pool_right), dot(from_light, frame.pool_up)) / depth;
    let rim = 1.0 - smoothstep(1.0 - frame.pool_edge, 1.0, length(disc));
    let leaves = textureSampleLevel(leaf_mask, leaf_sampler, disc * vec2f(0.5, -0.5) + 0.5, 0.0).r;
    return Pool(rim * leaves, 1.0 - rim);
}

// Light of the small lamps around a point. It comes on top of the ramp.
fn lamp_light(world: vec3f, normal: vec3f) -> vec3f {
    var sum = vec3f(0.0);
    for (var i = 0u; i < frame.lamp_count; i++) {
        let lamp = frame.lamps[i];
        let to_lamp = lamp.position - world;
        let distance = length(to_lamp);
        // Real light spreads out and thins with the square of the distance, but never quite ends.
        // This curve looks alike and reaches exactly 0 at the lamp's range.
        let near = saturate(1.0 - pow(distance / lamp.range, 2.0));
        // Half-Lambert again, because a strip of light also reaches a little around corners.
        let facing = dot(normal, to_lamp) / max(distance, 0.001) * 0.5 + 0.5;
        sum += lamp.color * near * near * facing;
    }
    return sum;
}
