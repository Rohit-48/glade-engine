#include "common.wgsl"
#include "light.wgsl"

// Dust that floats in a room and shows where the sun shines on it. As with rain, there is no list: the number
// of a mote says where in a box around the camera it is.

// Must match DustUniform in src/plugins/dust.rs.
struct Dust {
    color: vec3f,
    opacity: f32,
    size: f32,
    speed: f32,
}

@group(3) @binding(0) var<uniform> dust: Dust;

const BOX = vec3f(7.0, 4.0, 7.0);

struct MoteOut {
    @builtin(position) clip: vec4f,
    // From -1 to 1.
    @location(0) at: vec2f,
    @location(1) @interpolate(flat) seen: f32,
}

@vertex
fn vs_dust(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> MoteOut {
    let n = f32(index);
    let luck = fract(vec3f(n) * vec3f(0.7548777, 0.5698403, 0.4301597) + fract(sin(n * 12.9898) * 43758.547));
    // Each one wanders on its own round path while all of them sink very slowly.
    let clock = frame.time * dust.speed;
    let wander = vec3f(sin(clock * (0.5 + luck.y) + luck.x * 40.0), sin(clock * (0.3 + luck.z) + luck.y * 40.0),
        cos(clock * (0.4 + luck.x) + luck.z * 40.0)) * 0.16;
    let floating = luck * BOX + wander - vec3f(0.0, 0.03 * clock, 0.0);
    let world = frame.camera + (fract((floating - frame.camera) / BOX) - 0.5) * BOX;

    let to_eye = frame.camera - world;
    let distance = length(to_eye);
    // Never smaller than a pixel, or it would flicker. It gets paler instead.
    let wanted = dust.size * (0.5 + luck.x);
    let size = max(wanted, distance * 0.0009);
    let border = max(abs(to_eye.x) / BOX.x, abs(to_eye.z) / BOX.z) * 2.0;
    // Only under a roof, and only in the sun.
    let inside = 1.0 - open_to_rain(world);
    let sun = sun_visibility(world, vec3f(0.0), 1.0) * pool_light(world).light * frame.pool_strength;
    let twinkle = 0.6 + 0.4 * sin(clock * (2.0 + 3.0 * luck.z) + luck.y * 50.0);
    let seen = inside * sun * twinkle * (1.0 - smoothstep(0.7, 1.0, border)) * smoothstep(0.35, 0.8, distance)
        * (wanted * wanted) / (size * size);

    var corners = array(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0));
    let corner = corners[vertex];
    let right = normalize(cross(vec3f(0.0, 1.0, 0.0), to_eye) + vec3f(0.0001, 0.0, 0.0));
    let up = normalize(cross(to_eye, right));
    var out: MoteOut;
    out.clip = frame.view_proj * vec4f(world + (right * corner.x + up * corner.y) * size, 1.0);
    if seen < 0.01 {
        out.clip = vec4f(0.0, 0.0, 0.0, 1.0);
    }
    out.at = corner;
    out.seen = seen;
    return out;
}

@fragment
fn fs_dust(in: MoteOut) -> @location(0) vec4f {
    let cover = (1.0 - smoothstep(0.4, 1.0, length(in.at))) * saturate(in.seen * dust.opacity);
    return vec4f(dust.color * cover, cover);
}
