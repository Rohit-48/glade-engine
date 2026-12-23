#include "common.wgsl"

// The sky behind everything: a gradient, the sun or the moon, stars, and flat clouds like in a drawing.

// Must match SkyUniform in src/plugins/daytime.rs.
struct Sky {
    // Where the middle of the picture points, and from there to its right and upper edge.
    forward: vec3f,
    curve: f32,
    right: vec3f,
    stars: f32,
    up: vec3f,
    halo: f32,
    top: vec3f,
    // Cosine of the radius of the disc.
    disc_edge: f32,
    disc: vec3f,
    // How much of the horizon mist hides.
    mist: f32,
    horizon: vec3f,
    disc_direction: vec3f,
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
    let luck = cell_random(cell);
    let place = 0.2 + 0.6 * vec2f(cell_random(cell + 31.0), cell_random(cell + 57.0));
    let size_of_star = 0.03 + 0.05 * cell_random(cell + 83.0);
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

    if frame.cloud_cover > 0.0 && direction.y > 0.0 {
        let at = cloud_place(frame.camera, direction);
        let edge = cloud_edge();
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
    // Mist is thickest where the line of sight is longest: at the horizon.
    color = mix(color, frame.fog_color, sky.mist * exp(-6.0 * height));
    return vec4f(color, 1.0);
}
