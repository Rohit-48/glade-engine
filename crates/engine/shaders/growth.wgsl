// Values of grass and moss. Must match GrowthUniform in src/plugins/grass.rs.
struct Growth {
    moss_root: vec3f,
    moss_coverage: f32,
    moss_tip: vec3f,
    moss_softness: f32,
    grass_root: vec3f,
    grass_height: f32,
    grass_tip: vec3f,
    grass_width: f32,
    grass_pale: vec3f,
    grass_bend: f32,
    fade_start: f32,
    fade_end: f32,
    grass_amount: f32,
    tuft_height: f32,
    // Where the thing stands that pushes grass aside.
    pusher: vec3f,
    // How far grass bends away from it, in radians.
    push: f32,
    push_radius: f32,
    grass_gradient: f32,
}

@group(3) @binding(0) var<uniform> growth: Growth;

// The layer below the tufts. Tufts start in the same colour, so their roots disappear into it.
fn moss_base() -> vec3f {
    return mix(growth.moss_root, growth.moss_tip, 0.35);
}

// How much moss covers a rock at this point. Up-facing surfaces catch rain and light, so moss
// starts there. The noise breaks up the edge.
fn moss_amount(world: vec3f, normal: vec3f) -> f32 {
    let p = world.xz + world.y * vec2f(0.6, -0.8);
    let noise = 0.65 * soft_noise(p * 2.5) + 0.35 * soft_noise(p * 9.0);
    let edge = 1.0 - growth.moss_coverage + (noise - 0.5) * 0.6;
    return smoothstep(edge - growth.moss_softness, edge + growth.moss_softness, normal.y);
}
