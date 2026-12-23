#include "common.wgsl"
#include "light.wgsl"

// Falling drops. There is no list of them: each one's number says where in a box around the camera it is,
// and time moves all of them down. Whatever leaves the box at the bottom comes in again at the top.

// Must match RainUniform in src/plugins/weather.rs.
struct Rain {
    color: vec3f,
    opacity: f32,
    velocity: vec3f,
    length: f32,
    width: f32,
}

@group(3) @binding(0) var<uniform> rain: Rain;

// One third of the drops fills a small box, where they are seen best, and the rest a large one.
const NEAR_BOX = vec3f(9.0, 8.0, 9.0);
const FAR_BOX = vec3f(34.0, 18.0, 34.0);

struct DropOut {
    @builtin(position) clip: vec4f,
    // Across the drop from -1 to 1, along it from 0 at the lower end to 1.
    @location(0) at: vec2f,
    @location(1) @interpolate(flat) seen: f32,
}

// Three numbers from 0 to 1 that look random, always the same for the same drop.
fn scattered(index: u32) -> vec3f {
    let n = vec3f(f32(index)) * vec3f(0.7548777, 0.5698403, 0.4301597);
    return fract(n + fract(sin(f32(index) * 12.9898) * 43758.547));
}

@vertex
fn vs_rain(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> DropOut {
    let is_near = index % 3u == 0u;
    let box = select(FAR_BOX, NEAR_BOX, is_near);
    let speed = 0.85 + 0.3 * scattered(index + 7919u).x;
    // The box follows the camera, but the drops stay where they are in the world.
    let fallen = scattered(index) * box + rain.velocity * speed * frame.time;
    let low = frame.camera + (fract((fallen - frame.camera) / box) - 0.5) * box;

    let along = normalize(rain.velocity);
    let distance = length(low - frame.camera);
    let across = normalize(cross(along, low - frame.camera));
    // Never thinner than a pixel, or it would flicker. It gets paler instead.
    let pixel = distance * 0.0011;
    let width = max(rain.width, pixel);
    var corners = array(vec2f(-1.0, 0.0), vec2f(1.0, 0.0), vec2f(1.0, 1.0), vec2f(-1.0, 0.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0));
    let corner = corners[vertex];
    let world = low - along * corner.y * rain.length + across * corner.x * width;

    // Under a roof there is none. The border of the box fades, so that nothing appears all at once.
    let border = max(abs(low.x - frame.camera.x) / box.x, abs(low.z - frame.camera.z) / box.z) * 2.0;
    let seen = open_to_rain(low) * (1.0 - smoothstep(0.75, 1.0, border)) * smoothstep(0.5, 1.2, distance) * rain.width / width;
    var out: DropOut;
    out.clip = frame.view_proj * vec4f(world, 1.0);
    if seen < 0.01 {
        out.clip = vec4f(0.0, 0.0, 0.0, 1.0);
    }
    out.at = corner;
    out.seen = seen;
    return out;
}

@fragment
fn fs_rain(in: DropOut) -> @location(0) vec4f {
    // Pointed at the top, like a short stroke of a pen.
    let cover = (1.0 - smoothstep(0.5, 1.0, abs(in.at.x))) * (1.0 - in.at.y * in.at.y) * in.seen * rain.opacity;
    return vec4f(rain.color * cover, cover);
}
