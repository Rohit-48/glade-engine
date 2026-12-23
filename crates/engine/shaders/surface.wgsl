// What all solid materials share. For shaders that also include common.wgsl and light.wgsl.

@group(2) @binding(0) var<uniform> material_color: vec4f;
@group(2) @binding(1) var material_texture: texture_2d<f32>;
@group(2) @binding(2) var material_sampler: sampler;

struct VertexOut {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) paint: vec3f,
    @location(4) @interpolate(flat) tint: vec3f,
}

fn vertex_out(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.world = world_position(in);
    out.clip = screen_position(in, out.world);
    out.normal = world_normal(in);
    out.uv = in.uv;
    out.paint = in.paint;
    out.tint = in.tint_glow.rgb;
    return out;
}

fn surface_color(in: VertexOut) -> vec3f {
    return textureSample(material_texture, material_sampler, in.uv).rgb * material_color.rgb * in.tint;
}

fn shade(in: VertexOut, albedo: vec3f) -> vec4f {
    let normal = normalize(in.normal);
    var lit = albedo * (ramp_light(in.world, normal) + lamp_light(in.world, normal));
    if frame.wet > 0.0 {
        lit = wet_surface(lit, in.world, normal);
    }
    return vec4f(apply_fog(lit, in.world), 1.0);
}

// Water fills the tiny gaps in a surface, so less light comes back and it looks darker. Where it stands,
// it mirrors the sky.
fn wet_surface(lit: vec3f, world: vec3f, normal: vec3f) -> vec3f {
    // Soft edges under a roof, because drops splash.
    var open = open_to_rain(world);
    open += open_to_rain(world + vec3f(0.12, 0.0, 0.05)) + open_to_rain(world + vec3f(-0.05, 0.0, 0.12));
    open += open_to_rain(world + vec3f(-0.12, 0.0, -0.05)) + open_to_rain(world + vec3f(0.05, 0.0, -0.12));
    let wet = frame.wet * open / 5.0;
    let up = smoothstep(0.2, 0.8, normal.y);
    let dark = lit * (1.0 - frame.wet_darker * wet * mix(0.4, 1.0, up));
    let flat_enough = smoothstep(0.96, 0.99, normal.y);
    if flat_enough * wet <= 0.0 {
        return dark;
    }
    let away = distance(world, frame.camera);
    let hollows = 0.65 * bumps(world.xz * 0.9 + 3.0) + 0.35 * bumps(world.xz * 2.3);
    let edge = 1.0 - frame.puddles * wet;
    // Far away they would only be stripes.
    let puddle = smoothstep(edge, edge + 0.02 + 0.002 * away, hollows) * flat_enough * (1.0 - smoothstep(9.0, 22.0, away));
    // Water mirrors more at a glancing angle.
    let steep = saturate(normalize(frame.camera - world).y);
    let mirror = mix(0.75, 0.25, steep) * puddle;
    let ring = splash(world.xz, away) * frame.rain * wet * flat_enough;
    return mix(dark, frame.sky_color, saturate(mirror + ring * mix(0.12, 0.5, puddle)));
}

// Rings where drops have just landed. Each cell of a grid has one drop after the other.
fn splash(at: vec2f, away: f32) -> f32 {
    let grid = at * 4.5;
    let cell = floor(grid);
    let luck = cell_random(cell);
    let clock = frame.time * (1.4 + luck) + luck * 17.0;
    let turn = floor(clock) % 64.0;
    let age = fract(clock);
    let place = 0.3 + 0.4 * vec2f(cell_random(cell + turn * 3.0), cell_random(cell + turn * 5.0 + 11.0));
    let pixel = away * 0.0055;
    let from_ring = abs(distance(fract(grid), place) - age * 0.28);
    let line = 1.0 - smoothstep(0.012, 0.03 + pixel, from_ring);
    return line * (1.0 - age) * (1.0 - smoothstep(5.0, 14.0, away));
}
