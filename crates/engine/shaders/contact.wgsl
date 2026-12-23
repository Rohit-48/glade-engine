#include "common.wgsl"
#include "shapes.wgsl"

// A little shade where things touch or nearly do, because less light finds its way in there. Looks at the
// shapes: the more of a pixel's neighbours stand in front of its surface, the darker it is.

// Must match ContactUniform in src/plugins/contact.rs.
struct Contact {
    color: vec3f,
    strength: f32,
    // From the screen back into the world.
    to_world: mat4x4f,
    // How far to look, in units, and how large that is in the picture at distance 1.
    reach: f32,
    size: f32,
    // Gone at this distance from the camera.
    fades: f32,
}

@group(3) @binding(0) var<uniform> contact: Contact;
@group(3) @binding(1) var shapes: texture_2d<u32>;
@group(3) @binding(2) var depths: texture_depth_2d;
// The shade from the first pass, at half the size. The first pass itself has something else here.
@group(3) @binding(3) var shade: texture_2d<f32>;

@vertex
fn vs_screen(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0);
}

fn place_of(at: vec2i, size: vec2f) -> vec3f {
    let square = (vec2f(at) + 0.5) / size * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0);
    let world = contact.to_world * vec4f(square, textureLoad(depths, at, 0), 1.0);
    return world.xyz / world.w;
}

const SAMPLES = 12;

@fragment
fn fs_find(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(depths));
    let edge = vec2i(size) - 1;
    let at = min(vec2i(position.xy) * 2, edge);
    if textureLoad(depths, at, 0) <= 0.0 {
        return vec4f(0.0);
    }
    let here = place_of(at, size);
    let away = distance(here, frame.camera);
    // What somebody holds counts as nearer than anything in the world, so it would get everything wrong.
    let seen = smoothstep(0.24, 0.32, away) * (1.0 - smoothstep(0.6 * contact.fades, contact.fades, away));
    if seen <= 0.0 {
        return vec4f(0.0);
    }
    let normal = from_square(unpack2x16snorm(textureLoad(shapes, at, 0).y));
    let radius = min(contact.size / away, 0.12) * size.y;
    // Four neighbours look in different directions, and the second pass averages them.
    let cell = vec2i(position.xy) % 4;
    let start = f32((cell.x * 5 + cell.y * 3 + (cell.x ^ cell.y) * 7) % 16) / 16.0;
    var sum = 0.0;
    for (var i = 0; i < SAMPLES; i++) {
        let far = (f32(i) + start) / f32(SAMPLES);
        let angle = (f32(i) + start) * 2.39996;
        let offset = vec2f(cos(angle), sin(angle)) * max(far * radius, 1.5);
        let other = clamp(at + vec2i(offset), vec2i(0), edge);
        let there = place_of(other, size) - here;
        let gap = max(length(there), 0.0001);
        // A neighbour counts if it stands out of the surface, more straight above it, and less further away.
        let above = max(dot(there, normal) / gap - 0.15, 0.0);
        let near = saturate(1.0 - gap / contact.reach);
        sum += above * near;
    }
    return vec4f(saturate(sum / f32(SAMPLES) * 3.0) * seen);
}

// Spreads the shade over the full picture. Only neighbours at the same depth count, so it stops at edges.
@fragment
fn fs_shade(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let at = vec2i(position.xy);
    let depth = textureLoad(depths, at, 0);
    if depth <= 0.0 {
        discard;
    }
    let edge = vec2i(textureDimensions(depths)) - 1;
    let small_edge = vec2i(textureDimensions(shade)) - 1;
    var sum = 0.0;
    var total = 0.0;
    let base = (at - 3) / 2;
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            let small = clamp(base + vec2i(x, y), vec2i(0), small_edge);
            let other = textureLoad(depths, min(small * 2, edge), 0);
            let weight = max(1.0 - abs(other - depth) / depth * 25.0, 0.001);
            sum += textureLoad(shade, small, 0).r * weight;
            total += weight;
        }
    }
    let square = (position.xy) / vec2f(edge + 1) * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0);
    let world = contact.to_world * vec4f(square, depth, 1.0);
    let amount = sum / total * contact.strength * clear_view(world.xyz / world.w);
    // The blending multiplies the picture by this.
    return vec4f(mix(vec3f(1.0), contact.color, saturate(amount)), 1.0);
}
