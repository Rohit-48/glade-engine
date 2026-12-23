#include "common.wgsl"

// The sky behind everything: a gradient, the sun or the moon, stars, and flat clouds like in a drawing.

// Must match SkyUniform in src/plugins/daytime.rs.
struct Sky {
    // Where the middle of the picture points, and from there to its right and upper edge.
    forward: vec3f,
    cloud_cover: f32,
    right: vec3f,
    cloud_size: f32,
    up: vec3f,
    cloud_speed: f32,
    top: vec3f,
    curve: f32,
    horizon: vec3f,
    stars: f32,
    disc: vec3f,
    // Cosine of its radius.
    disc_edge: f32,
    disc_direction: vec3f,
    halo: f32,
    cloud: vec3f,
    cloud_shadow: vec3f,
}

@group(3) @binding(0) var<uniform> sky: Sky;

struct ScreenOut {
    @builtin(position) clip: vec4f,
    @location(0) at: vec2f,
}

@vertex
fn vs_sky(@builtin(vertex_index) index: u32) -> ScreenOut {
    let at = vec2f(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    // Depth is reversed, so 0 is behind everything.
    return ScreenOut(vec4f(at, 0.0, 1.0), at);
}

// A number from 0 to 1 that looks random, always the same for the same cell.
fn random(cell: vec2f) -> f32 {
    let p = fract(cell * vec2f(0.1031, 0.1030));
    let q = p + dot(p, p.yx + 33.33);
    return fract((q.x + q.y) * q.x);
}

// Random values in the corners of a grid, blended in between.
fn bumps(p: vec2f) -> f32 {
    let cell = floor(p);
    let t = fract(p);
    let s = t * t * (3.0 - 2.0 * t);
    let below = mix(random(cell), random(cell + vec2f(1.0, 0.0)), s.x);
    let above = mix(random(cell + vec2f(0.0, 1.0)), random(cell + 1.0), s.x);
    return mix(below, above, s.y);
}

// Large bumps with smaller ones on top.
fn cloud_height(p: vec2f) -> f32 {
    return 0.55 * bumps(p) + 0.28 * bumps(p * 2.1 + 7.0) + 0.17 * bumps(p * 4.3 + 19.0);
}

// Some cells of a grid around the viewer have a star somewhere inside.
fn star_light(direction: vec3f) -> f32 {
    let size = abs(direction);
    var at = direction.xz / size.y;
    if size.x >= max(size.y, size.z) {
        at = direction.yz / size.x + 10.0;
    } else if size.z >= size.y {
        at = direction.xy / size.z + 20.0;
    }
    let grid = at * 26.0;
    let cell = floor(grid);
    let luck = random(cell);
    let place = 0.2 + 0.6 * vec2f(random(cell + 31.0), random(cell + 57.0));
    let size_of_star = 0.03 + 0.05 * random(cell + 83.0);
    let twinkle = 0.75 + 0.25 * sin(frame.time * (1.0 + 2.0 * luck) + luck * 90.0);
    // How much of the grid one pixel covers. Not from the grid itself, which jumps where two sides of the cube meet.
    let change = fwidth(direction) / max(size.x, max(size.y, size.z));
    let soft = max((change.x + change.y + change.z) * 26.0, 0.001);
    let near = 1.0 - smoothstep(size_of_star - soft * 0.5, size_of_star + soft * 0.5, distance(fract(grid), place));
    return near * twinkle * step(0.72, luck);
}

@fragment
fn fs_sky(in: ScreenOut) -> @location(0) vec4f {
    let direction = normalize(sky.forward + sky.right * in.at.x + sky.up * in.at.y);
    let height = saturate(direction.y);
    // Near the horizon the colour changes quickly, further up slowly.
    var color = mix(sky.horizon, sky.top, 1.0 - pow(1.0 - height, sky.curve));

    let above = smoothstep(0.0, 0.03, direction.y);
    let toward = dot(direction, sky.disc_direction);
    let soft = max(fwidth(toward), 0.00001);
    let disc = smoothstep(sky.disc_edge - soft, sky.disc_edge + soft, toward) * above;
    // Haze shines around the sun, also when it is just below the horizon.
    color += sky.disc * sky.halo * pow(saturate(toward), 24.0) * 0.5;
    if sky.stars > 0.0 {
        color += star_light(direction) * sky.stars * above * (1.0 - disc);
    }
    color = mix(color, sky.disc, disc);

    if sky.cloud_cover > 0.0 && direction.y > 0.0 {
        // On a flat ceiling far up. The small addition keeps it from shrinking to nothing at the horizon.
        let drift = frame.wind_direction * sky.cloud_speed * frame.time;
        let at = direction.xz / (direction.y + 0.12) / sky.cloud_size - drift;
        let edge = 0.78 - 0.5 * sky.cloud_cover;
        let thick = cloud_height(at);
        // The side away from the light is a second flat colour.
        let behind = cloud_height(at - normalize(sky.disc_direction.xz + 0.001) * 0.35);
        let blur = 0.012 + fwidth(thick);
        let body = smoothstep(edge - blur, edge + blur, thick);
        let shadow = smoothstep(-blur, blur, thick - behind - 0.04);
        // Faint at the horizon, where they would get too small to see.
        let cover = body * smoothstep(0.02, 0.2, direction.y);
        color = mix(color, mix(sky.cloud, sky.cloud_shadow, 1.0 - shadow), cover * 0.9);
    }
    return vec4f(color, 1.0);
}
