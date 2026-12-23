#include "common.wgsl"
#include "light.wgsl"
#include "shapes.wgsl"

// Water that falls in an arc from one point to another, and splashes there. Built from vertex numbers,
// without a mesh.

// Must match StreamUniform in src/plugins/streams.rs.
struct Stream {
    // Where it starts, and its speed there.
    from_place: vec3f,
    radius: f32,
    velocity: vec3f,
    // Seconds that a drop has been falling at the lower and at the upper end.
    head: f32,
    color: vec3f,
    tail: f32,
    // Where it lands.
    to: vec3f,
    // Seconds that a drop falls all the way.
    lands: f32,
}

const MAX_STREAMS = 4;

@group(3) @binding(0) var<uniform> streams: array<Stream, MAX_STREAMS>;

const GRAVITY = 9.8;
const RINGS = 24u;
const SIDES = 7u;
// Drops around the place where it lands.
const SPLASHES = 12u;

struct WaterOut {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) @interpolate(flat) stream: u32,
}

// A thrown thing moves evenly to the side while it falls faster and faster: from + v t - g t² / 2.
fn arc(stream: Stream, t: f32) -> vec3f {
    return stream.from_place + stream.velocity * t - vec3f(0.0, 0.5 * GRAVITY * t * t, 0.0);
}

fn tube(vertex: u32, index: u32) -> WaterOut {
    let stream = streams[index];
    let quad = vertex / 6u;
    var steps = array(vec2u(0u, 0u), vec2u(1u, 0u), vec2u(1u, 1u), vec2u(0u, 0u), vec2u(1u, 1u), vec2u(0u, 1u));
    let corner = steps[vertex % 6u];
    let ring = quad / SIDES + corner.y;
    let share = f32(ring) / f32(RINGS);
    let t = mix(stream.tail, stream.head, share);
    let place = arc(stream, t);
    let speed = stream.velocity - vec3f(0.0, GRAVITY * t, 0.0);
    let along = normalize(speed);
    let side = normalize(cross(along, vec3f(0.31, 0.2, 0.93)));
    let up = cross(side, along);
    // The same water passes every point each second. Where it is twice as fast, half the area is enough, so
    // its radius shrinks with the square root.
    let thin = sqrt(length(stream.velocity) / max(length(speed), 0.01));
    // Waves run down with the water.
    let wave = 1.0 + 0.22 * sin((t - frame.time) * 46.0 + f32(index) * 2.0) * smoothstep(0.05, 0.2, t);
    // Both ends are round.
    let ends = sqrt(saturate(min(share, 1.0 - share) * 9.0));
    let radius = stream.radius * mix(1.0, max(thin, 0.45), 0.8) * wave * ends;
    let angle = f32((quad + corner.x) % SIDES) / f32(SIDES) * 6.28319;
    var out: WaterOut;
    out.normal = side * cos(angle) + up * sin(angle);
    out.world = place + out.normal * radius;
    out.clip = frame.view_proj * vec4f(out.world, 1.0);
    out.stream = index;
    return out;
}

fn nowhere() -> WaterOut {
    return WaterOut(vec4f(0.0, 0.0, 0.0, 1.0), vec3f(0.0), vec3f(0.0, 1.0, 0.0), 0u);
}

@vertex
fn vs_water(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> WaterOut {
    return tube(vertex, index);
}

@vertex
fn vs_shape(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> WaterOut {
    return tube(vertex, index);
}

// Small drops that hop up where the water lands, each in its own rhythm.
@vertex
fn vs_splash(@builtin(vertex_index) vertex: u32, @builtin(instance_index) number: u32) -> WaterOut {
    let index = number / SPLASHES;
    let stream = streams[index];
    let n = f32(number);
    // One hop after another, each in another direction.
    let clock = frame.time * 3.1 + n * 0.618;
    let hop = floor(clock);
    let age = fract(clock) * 0.32;
    let luck = vec3f(cell_random(vec2f(n, hop)), cell_random(vec2f(hop, n + 9.0)), cell_random(vec2f(n + 5.0, hop + 3.0)));
    let lands = stream.head >= stream.lands && stream.tail < stream.lands;
    let height = luck.y * age * 1.5 - 0.5 * GRAVITY * age * age;
    if !lands || height < -0.01 {
        return nowhere();
    }
    let angle = luck.x * 6.28319;
    let center = stream.to + vec3f(cos(angle), 0.0, sin(angle)) * age * (0.15 + 0.35 * luck.z) + vec3f(0.0, height + 0.006, 0.0);
    var corners = array(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0));
    let corner = corners[vertex];
    let to_eye = normalize(frame.camera - center);
    let right = normalize(cross(vec3f(0.0, 1.0, 0.0), to_eye));
    let up = cross(to_eye, right);
    var out: WaterOut;
    out.world = center + (right * corner.x + up * corner.y) * stream.radius * (0.35 + 0.4 * luck.z);
    // Its corners are cut off in the fragment shader by this.
    out.normal = vec3f(corner, 0.0);
    out.clip = frame.view_proj * vec4f(out.world, 1.0);
    out.stream = index;
    return out;
}

@fragment
fn fs_water(in: WaterOut) -> @location(0) vec4f {
    let normal = normalize(in.normal);
    let to_eye = normalize(frame.camera - in.world);
    // Pale where it is seen from the side, as round water is, and one bright stripe.
    let rim = 1.0 - saturate(dot(normal, to_eye));
    let shine = smoothstep(0.72, 0.8, dot(normal, normalize(to_eye + vec3f(0.35, 0.6, 0.0))));
    let water = mix(streams[in.stream].color, vec3f(1.0), saturate(0.45 * rim * rim + 0.75 * shine));
    let light = ramp_light(in.world, vec3f(0.0, 1.0, 0.0)) + lamp_light(in.world, normal);
    return vec4f(apply_fog(water * light, in.world), 1.0);
}

@fragment
fn fs_splash(in: WaterOut) -> @location(0) vec4f {
    let from_middle = length(in.normal.xy);
    if from_middle > 1.0 {
        discard;
    }
    let water = mix(vec3f(1.0), streams[in.stream].color, smoothstep(0.2, 0.7, from_middle));
    let light = ramp_light(in.world, vec3f(0.0, 1.0, 0.0)) + lamp_light(in.world, vec3f(0.0, 1.0, 0.0));
    return vec4f(apply_fog(water * light, in.world), 1.0);
}

@fragment
fn fs_shape(in: WaterOut) -> @location(0) vec2u {
    return pack_shape(0x7ff0u + in.stream, streams[in.stream].color, normalize(in.normal));
}
