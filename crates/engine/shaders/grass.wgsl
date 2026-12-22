#include "common.wgsl"
#include "light.wgsl"
#include "growth.wgsl"

// Blades are built here from a vertex number, without a mesh. Every instance is one blade.
// Must match Blade in src/plugins/meadow.rs.
struct Blade {
    @location(0) root: vec3f,
    // Lean direction as a fraction of a turn, and the rank that decides when thinning removes it.
    @location(1) angle_and_rank: vec2f,
    // w is 0 for grass and 1 for moss.
    @location(2) normal_and_kind: vec4f,
    @location(3) random: vec4f,
}

struct VertexOut {
    @builtin(position) clip: vec4f,
    @location(0) color: vec3f,
}

@vertex
fn vs_main(@builtin(vertex_index) vertex: u32, blade: Blade) -> VertexOut {
    let normal = normalize(blade.normal_and_kind.xyz);
    let moss = blade.normal_and_kind.w > 0.5;
    let angle = blade.angle_and_rank.x * 6.28319;
    let lean_direction = vec3f(cos(angle), 0.0, sin(angle));

    // Vertices 0 to 6 are a strip that narrows to a point. 7 to 9 are one triangle for far away.
    var along = f32(vertex / 2) / 3.0;
    var side = f32(vertex % 2) * 2.0 - 1.0;
    var profile = array(0.65, 1.0, 0.75, 0.0)[min(vertex / 2, 3)];
    if vertex >= 7 {
        along = f32(vertex == 9);
        side = f32(vertex == 8) * 2.0 - 1.0;
        profile = 1.0 - along;
    }

    // Must match kept_share in src/plugins/grass.rs. A blade shrinks before it is dropped.
    let distance = length(blade.root - frame.camera);
    let kept = growth.grass_amount
        * (1.0 - smoothstep(growth.fade_start, growth.fade_end, distance));
    let size = clamp((kept * (1.0 + SHRINK) - blade.angle_and_rank.y) / SHRINK, 0.0, 1.0);

    var height: f32;
    var width: f32;
    var bend: f32;
    var root_color: vec3f;
    var tip_color: vec3f;
    if moss {
        let grown = moss_amount(blade.root, normal);
        height = growth.tuft_height * mix(0.5, 1.4, blade.random.x) * grown;
        width = growth.tuft_height * 0.3 * grown;
        bend = 0.7;
        root_color = moss_base();
        tip_color = growth.moss_tip * mix(0.75, 1.2, blade.random.w);
    } else {
        // Patches of taller and shorter grass, and a few tall pale blades.
        let patch_height = mix(0.65, 1.15, soft_noise(blade.root.xz * 0.9));
        let pale = smoothstep(0.93, 0.97, blade.random.w);
        height = growth.grass_height * mix(0.6, 1.1, blade.random.x) * patch_height
            * (1.0 + 0.45 * pale);
        width = growth.grass_width * mix(0.7, 1.2, blade.random.y);
        bend = growth.grass_bend;
        root_color = growth.grass_root;
        tip_color = mix(growth.grass_tip * mix(0.65, 1.15, blade.random.w), growth.grass_pale, pale);
    }
    height *= size;
    // Fewer blades far away, so the remaining ones get wider to cover the same ground.
    width *= size * min(1.0 / sqrt(max(kept, 0.05)), 2.5);

    // The blade is an arc of a circle. Adding bends as vectors combines its own lean with the
    // wind, and moving along an arc keeps the blade's length, so wind never stretches it.
    let gust = wind(blade.root.xz, blade.random.x);
    let turn = lean_direction * bend * mix(0.3, 1.3, blade.random.z)
        + vec3f(frame.wind_direction.x, 0.0, frame.wind_direction.y)
            * gust * select(1.0, 0.3, moss)
        + pushed_aside(blade.root) * select(1.0, 0.2, moss);
    let total = clamp(length(turn), 0.001, 2.2);
    let up = normalize(mix(vec3f(0.0, 1.0, 0.0), normal, select(0.25, 0.8, moss)));
    let center = blade.root
        + up * height * sin(total * along) / total
        + normalize(turn + vec3f(0.0001, 0.0, 0.0)) * height * (1.0 - cos(total * along)) / total;
    let across = vec3f(-lean_direction.z, 0.0, lean_direction.x);
    let world = center + across * side * profile * width * 0.5;

    // The normal comes from the ground, not the blade, so a meadow shades as one soft mass.
    // Lighting each vertex instead of each pixel is enough for something this small.
    let color = mix(root_color, tip_color, pow(along, growth.grass_gradient)) * ramp_light(center, normal);
    var out: VertexOut;
    out.clip = frame.view_proj * vec4f(world, 1.0);
    out.color = apply_fog(color, center);
    return out;
}

// Blades near the pusher lean away from it, the closest ones the most. Only those at its feet:
// standing on a rock leaves the meadow below alone.
fn pushed_aside(root: vec3f) -> vec3f {
    let away = root - growth.pusher;
    let distance = max(length(away.xz), 0.001);
    let near = 1.0 - smoothstep(0.3 * growth.push_radius, growth.push_radius, distance);
    let level = 1.0 - smoothstep(0.4, 1.0, abs(away.y));
    return vec3f(away.x, 0.0, away.z) / distance * growth.push * near * level;
}

const SHRINK = 0.15;

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4f {
    return vec4f(in.color, 1.0);
}
