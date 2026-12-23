#include "common.wgsl"
#include "light.wgsl"

// Glass vessels. src/plugins/glass.rs draws their parts from back to front: the far side of the
// glass, the filling, glowing parts, and last the near side of the glass.

// Must match GlassUniform in src/plugins/glass.rs.
struct Glass {
    // A point in the middle of the filling's surface.
    surface: vec3f,
    density: f32,
    // Points out of the filling. Straight up when it is at rest.
    surface_normal: vec3f,
    line: f32,
    edge: vec3f,
    power: f32,
    strength: f32,
    highlight: f32,
    refraction: f32,
    ripple: f32,
    scatter: f32,
    window_edges: f32,
    streaks: f32,
    streak_size: f32,
    sky: vec3f,
}

@group(3) @binding(0) var<uniform> glass: Glass;

@group(2) @binding(0) var<uniform> material_color: vec4f;
@group(2) @binding(1) var material_texture: texture_2d<f32>;
@group(2) @binding(2) var material_sampler: sampler;
// The finished picture without the glass.
@group(3) @binding(1) var behind: texture_2d<f32>;

// Share of light that glass reflects when you look at it straight on.
const STRAIGHT_REFLECTION = 0.04;

struct VertexOut {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) @interpolate(flat) glow: f32,
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.world = world_position(in);
    out.clip = screen_position(in, out.world);
    out.normal = world_normal(in);
    out.uv = in.uv;
    out.glow = in.tint_glow.a;
    return out;
}

// Schlick's approximation: glass reflects little head-on and nearly everything at a glancing angle.
fn fresnel(facing: f32) -> f32 {
    let glancing = pow(1.0 - saturate(facing), glass.power);
    return STRAIGHT_REFLECTION + (1.0 - STRAIGHT_REFLECTION) * glancing;
}

fn to_camera(world: vec3f) -> vec3f {
    return normalize(frame.camera - world);
}

// Far side: repaints what is behind the vessel, shifted. Real glass bends each ray by Snell's
// law. Reading the picture a bit further along the surface's sideways tilt looks close enough.
@fragment
fn fs_back(in: VertexOut) -> @location(0) vec4f {
    let normal = normalize(in.normal);
    // The first two rows of the matrix turn a world direction into a movement on the screen.
    let across = vec3f(frame.view_proj[0].x, frame.view_proj[1].x, frame.view_proj[2].x);
    let upward = vec3f(frame.view_proj[0].y, frame.view_proj[1].y, frame.view_proj[2].y);
    // Things look smaller further away, and so does the shift.
    let distance = dot(frame.view_proj * vec4f(in.world, 1.0), vec4f(0.0, 0.0, 0.0, 1.0));
    let shift = vec2f(dot(normal, across), dot(normal, upward)) * glass.refraction / distance;
    let uv = in.clip.xy / vec2f(textureDimensions(behind)) - shift * vec2f(0.5, -0.5);
    let color = textureSampleLevel(behind, leaf_sampler, uv, 0.0).rgb * material_color.rgb;

    let rim = fresnel(dot(-normal, to_camera(in.world))) * 0.5 * glass.strength;
    return vec4f(mix(color, edge_light(in.world, normal), saturate(rim)), 1.0);
}

// Near side: a pale edge and one soft highlight over everything inside.
@fragment
fn fs_front(in: VertexOut) -> @location(0) vec4f {
    let normal = normalize(in.normal);
    let view = to_camera(in.world);
    let rim = saturate(fresnel(dot(normal, view)) * glass.strength);
    // Brightest where the surface mirrors the sun into the camera.
    let mirrored = saturate(dot(reflect(-view, normal), frame.sun_direction));
    let shine = smoothstep(0.90, 0.97, mirrored) * glass.highlight;
    let color = edge_light(in.world, normal);
    return vec4f(color * (rim + shine), saturate(rim + shine));
}

fn edge_light(world: vec3f, normal: vec3f) -> vec3f {
    return apply_fog(glass.edge * ramp_light(world, normal), world);
}

// Height above the filling's surface, measured along its tilted normal.
fn above_filling(world: vec3f) -> f32 {
    let waves = sin(world.x * 5.0 + frame.time * 2.1) + sin(world.z * 6.0 - frame.time * 1.7);
    return dot(world - glass.surface, glass.surface_normal) - waves * 0.5 * glass.ripple;
}

// Beer's law: every bit of it swallows the same share of the light that gets to it, so what is
// left shrinks exponentially with the distance.
fn filling_cover(distance: f32) -> f32 {
    return 1.0 - exp(-glass.density * distance);
}

// Which of the pixel's four samples lie below the surface. Cutting whole pixels would leave stairs.
fn samples_below(above: f32) -> u32 {
    // Where the GPU places the samples, in pixels from the centre.
    var places = array(
        vec2f(-0.125, -0.375), vec2f(0.375, -0.125), vec2f(-0.375, 0.125), vec2f(0.125, 0.375),
    );
    let slope = vec2f(dpdx(above), dpdy(above));
    var mask = 0u;
    for (var i = 0u; i < 4u; i++) {
        mask |= select(0u, 1u << i, above + dot(slope, places[i]) < 0.0);
    }
    return mask;
}

struct FillingOut {
    @location(0) color: vec4f,
    @builtin(sample_mask) samples: u32,
}

// The filling's model fills the whole vessel. Everything above the surface is cut away.
@fragment
fn fs_filling(in: VertexOut) -> FillingOut {
    // Samples just below the surface may belong to a pixel whose centre is just above.
    let height = above_filling(in.world);
    let above = min(height, 0.0);
    let normal = normalize(in.normal);
    let radius = length(in.world.xz - glass.surface.xz);
    // How far a ray travels through a ball of this radius: the whole width in the middle, nothing
    // at the outline.
    let distance = 2.0 * radius * saturate(dot(normal, to_camera(in.world)));
    // A bright line where it climbs up the glass a little.
    let line = smoothstep(-0.05, -0.015, above) * glass.line;
    let cover = saturate(filling_cover(distance) + line);
    // Light also comes in through the surface, and Beer's law dims it on the way down.
    let entry = in.world - glass.surface_normal * above;
    let from_above = ramp_light(entry, glass.surface_normal) * exp(above * glass.density);
    let light = ramp_light(in.world, normal) + from_above * glass.scatter;
    let color = material_color.rgb * light * (1.0 + line);
    return FillingOut(vec4f(apply_fog(color, in.world) * cover, cover), samples_below(height));
}

// Where the near side is cut away, its inside becomes visible. Painting that as if it were the flat
// surface closes the hole without any extra geometry.
@fragment
fn fs_surface(in: VertexOut) -> FillingOut {
    // Follow the view ray back from the far wall to where it entered the surface.
    let ray = in.world - frame.camera;
    let slope = dot(ray, glass.surface_normal);
    let share = dot(glass.surface - frame.camera, glass.surface_normal) / min(slope, -0.0001);
    let entry = frame.camera + ray * clamp(share, 0.0, 1.0);
    let line = smoothstep(0.08, 0.02, distance(entry, in.world)) * glass.line;
    // Even a thin filling shows its surface, because the surface reflects.
    let cover = saturate(0.35 + filling_cover(distance(entry, in.world)) + line);
    let light = ramp_light(entry, glass.surface_normal) * (1.0 + line);
    let color = apply_fog(material_color.rgb * light, entry);
    return FillingOut(vec4f(color * cover, cover), samples_below(above_filling(in.world)));
}

// Markings give off their own light, so nothing around them changes their colour. They are far
// brighter than white, which is what makes the bloom glow.
@fragment
fn fs_glow(in: VertexOut) -> @location(0) vec4f {
    let texel = textureSample(material_texture, material_sampler, in.uv);
    // Below 0 it is one that lets through what is behind it when it goes out. Light comes through mist better
    // than colours do.
    let glow = abs(in.glow);
    let there = select(1.0, saturate(glow * 4.0), in.glow < 0.0);
    let cover = texel.a * there * sqrt(clear_mist(in.world));
    let light = texel.rgb * material_color.rgb * glow * texel.a;
    return vec4f(light * sqrt(clear_mist(in.world)), cover);
}

// A thin pane bends light twice, by the same amount in opposite directions, so nothing behind it
// moves. What is left is the reflection, drawn the way a comic artist would: a few slanted streaks.
@fragment
fn fs_window(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    // From inside, the other side of the pane mirrors.
    let normal = normalize(in.normal) * select(-1.0, 1.0, front);
    let view = to_camera(in.world);
    // The streaks are fixed to the mirrored sky, not to the pane. So they glide over the glass when
    // the camera moves, and a bent pane bends them.
    let mirrored = reflect(-view, normal);
    let across = (mirrored.x + 0.6 * mirrored.y) / glass.streak_size;
    let soft = max(fwidth(across), 0.02);
    // Two waves of different lengths give wide and narrow streaks at uneven distances.
    let wave = sin(across * 6.2832) + sin(across * 16.9 + 1.0);
    let streaks = smoothstep(1.0 - soft, 1.0 + soft, wave) * glass.streaks;
    let glancing = pow(1.0 - saturate(dot(normal, view)), 3.0) * glass.window_edges;
    let cover = saturate(streaks + glancing);
    let pane = vec4f(glass.sky * material_color.rgb * cover, cover);
    if frame.wet <= 0.0 {
        return pane;
    }
    // Each drop has a bright side and a dark one, like a small lens.
    let drops = drops_on(in.world, normalize(in.normal)) * open_to_rain(in.world) * frame.on_glass;
    let water = vec4f(glass.sky * (drops.x + 0.25 * drops.y), saturate(drops.x + drops.y));
    return water + pane * (1.0 - water.a);
}

// Drops on a pane: how bright and how dark they make it. Some hang still, others run down.
fn drops_on(world: vec3f, normal: vec3f) -> vec2f {
    // Across the pane, and along the way that water takes. A bent pane has no flat map, but height and the
    // distance to the front together always grow on the way down.
    let level = normalize(vec3f(normal.x, 0.0, normal.z) + vec3f(0.0, 0.0, 0.0001));
    let across = dot(world, vec3f(level.z, 0.0, -level.x));
    let down = abs(dot(world, level)) - world.y;
    let size = max(fwidth(across), fwidth(down));

    // Small ones. Each has its place in a cell and stays for a while.
    let grid = vec2f(across, down) * 17.0;
    let cell = floor(grid);
    let luck = cell_random(cell);
    let life = fract(frame.time * 0.07 + luck * 9.0);
    let place = 0.3 + 0.4 * vec2f(cell_random(cell + 13.0), cell_random(cell + 29.0));
    let from_drop = (fract(grid) - place) / (0.1 + 0.16 * cell_random(cell + 47.0));
    let is_there = step(luck, 0.55 * frame.wet) * smoothstep(0.0, 0.1, life) * (1.0 - smoothstep(0.8, 1.0, life));
    var drops = one_drop(from_drop, size * 17.0 * 5.0) * is_there;

    // Those that run. Each column has one after the other, and each has its own speed.
    let column = across * 6.5;
    let lane = floor(column);
    let chance = cell_random(vec2f(lane, 5.0));
    // They slow down and speed up on their way.
    let moving = frame.time * (0.12 + 0.2 * chance) + 0.05 * sin(frame.time * (0.8 + chance) + lane);
    let way = down * 0.45 - moving + chance * 7.0;
    let number = floor(way);
    let at = fract(way);
    let runs = step(cell_random(vec2f(lane, number)), 0.7 * frame.rain);
    let bend = 0.12 * sin(down * 7.0 + lane * 2.0) + 0.3 * (cell_random(vec2f(lane, number + 40.0)) - 0.5);
    let sideways = fract(column) - 0.5 - bend;
    // The drop is at 0.85 of its part of the way, and its trail is above.
    let head = vec2f(sideways / 0.085, (at - 0.85) / 0.45 / 0.02);
    drops += one_drop(head, size * 6.5 * 11.0) * runs;
    let trail = smoothstep(0.15, 0.85, at) * step(at, 0.85) * (1.0 - smoothstep(0.02, 0.035 + size * 6.5, abs(sideways)));
    return drops + vec2f(0.3 * trail, 0.0) * runs;
}

// `at` is seen from the middle of the drop, whose radius is 1.
fn one_drop(at: vec2f, pixel: f32) -> vec2f {
    let inside = 1.0 - smoothstep(1.0 - min(pixel, 0.9), 1.0 + pixel, length(at));
    // Light falls through it from above and collects at the lower edge.
    let bright = smoothstep(-0.3, 0.7, at.y);
    return vec2f(bright, 1.0 - bright) * inside / (1.0 + pixel);
}
