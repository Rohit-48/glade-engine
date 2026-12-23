#include "common.wgsl"
#include "shapes.wgsl"

// First draws which object is where, then a line wherever two neighbouring pixels differ too much.

@group(2) @binding(0) var<uniform> material_color: vec4f;

struct ShapeOut {
    @builtin(position) clip: vec4f,
    @location(0) normal: vec3f,
    @location(1) @interpolate(flat) object: u32,
}

fn shape_out(in: VertexIn, index: u32) -> ShapeOut {
    let clip = screen_position(in, world_position(in));
    return ShapeOut(clip, world_normal(in), shape_number(in, index));
}

@vertex
fn vs_shape(in: VertexIn, @builtin(instance_index) index: u32) -> ShapeOut {
    return shape_out(in, index);
}

@vertex
fn vs_shape_skinned(in: VertexIn, by: Influence, @builtin(instance_index) index: u32) -> ShapeOut {
    return shape_out(skinned(in, by), index);
}

@fragment
fn fs_shape(in: ShapeOut) -> @location(0) vec2u {
    return pack_shape(in.object, material_color.rgb, normalize(in.normal));
}

// Must match OutlineUniform in src/plugins/outlines.rs.
struct Outlines {
    color: vec3f,
    width: f32,
    edges: f32,
    creases: f32,
    // Cosine of the angle from which an edge is sharp.
    bend: f32,
    step: f32,
    highlight: vec3f,
    // From the screen back into the world.
    to_world: mat4x4f,
}

@group(3) @binding(0) var<uniform> outlines: Outlines;
@group(3) @binding(1) var shapes: texture_2d<u32>;
@group(3) @binding(2) var depths: texture_depth_2d;

@vertex
fn vs_screen(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0);
}

struct Pixel {
    shape: vec2u,
    depth: f32,
}

fn look(at: vec2i, size: vec2i) -> Pixel {
    let inside = clamp(at, vec2i(0), size - 1);
    return Pixel(textureLoad(shapes, inside, 0).xy, textureLoad(depths, inside, 0));
}

// Half of a small disc around the pixel. The other half is the same, mirrored.
const NEAR_BY = array(
    vec2f(1.0, 0.0), vec2f(0.0, 1.0), vec2f(1.0, 1.0), vec2f(1.0, -1.0), vec2f(2.0, 0.0), vec2f(0.0, 2.0),
);

@fragment
fn fs_lines(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let size = vec2i(textureDimensions(shapes));
    let at = vec2i(position.xy);
    // A line can't get thinner than about a pixel. In small pictures it gets paler instead.
    let wanted = outlines.width * f32(size.y) * 0.5;
    let radius = max(wanted, 0.75);
    // Wide lines look further away instead of at more pixels.
    let spread = max(radius / 1.5, 1.0);
    let here = look(at, size);
    let normal = from_square(unpack2x16snorm(here.shape.y));

    var highlight = 0.0;
    var edge = 0.0;
    var crease = 0.0;
    var total = 0.0;
    var nearest = here.depth;
    for (var i = 0; i < 6; i++) {
        let offset = NEAR_BY[i] * spread;
        // Pixels near the rim of the disc count less, which makes the line's border soft.
        let weight = saturate(radius + 0.5 - length(offset));
        if weight <= 0.0 {
            continue;
        }
        let a = look(at + vec2i(round(offset)), size);
        let b = look(at - vec2i(round(offset)), size);
        nearest = max(nearest, max(a.depth, b.depth));
        // Only the border between a highlighted object and something else stands out.
        let outer = (stands_out(a.shape) != stands_out(here.shape)) || (stands_out(b.shape) != stands_out(here.shape));
        highlight = max(highlight, f32(outer));
        edge += weight * f32(u32(a.shape.x != here.shape.x) + u32(b.shape.x != here.shape.x));
        // The stored depth is 1 / distance, and that changes evenly across any flat surface. So on
        // a flat surface the average of two opposite neighbours is exactly the depth in the middle,
        // however steep it is. A difference means that the surface bends or jumps.
        let jump = abs(a.depth + b.depth - 2.0 * here.depth) > outlines.step * here.depth;
        crease += weight * (sharp(normal, a) + sharp(normal, b) + 2.0 * f32(jump));
        total += weight * 2.0;
    }
    // Right at a straight border, half of the disc lies on the other side.
    let share = 2.0 / max(total, 0.001);
    let line = max(saturate(edge * share) * outlines.edges, saturate(crease * share) * outlines.creases);
    let color = mix(outlines.color, outlines.highlight, highlight);
    if line <= 0.0 {
        return vec4f(color, highlight);
    }
    // Lines sink into the fog together with the nearer of the two things that they are between.
    let square = position.xy / vec2f(size) * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0);
    let world = outlines.to_world * vec4f(square, nearest, 1.0);
    let clear = clear_view(world.xyz / world.w);
    return vec4f(color, max(line * min(wanted / radius, 1.0) * clear, highlight));
}

fn sharp(normal: vec3f, other: Pixel) -> f32 {
    return f32(dot(normal, from_square(unpack2x16snorm(other.shape.y))) < outlines.bend);
}
