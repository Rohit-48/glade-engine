// What the outlines need to know about each pixel. Must match FORMAT in src/render/shapes.rs.

// Tells objects apart. The highest of 16 bits says that the outline should stand out.
fn shape_number(in: VertexIn, index: u32) -> u32 {
    return ((index + 1u) & 0x7fffu) | ((in.first_joint_flags.y & IS_HIGHLIGHTED) << 15u);
}

fn stands_out(shape: vec2u) -> bool {
    return (shape.x >> 31u) == 1u;
}

// The first number holds the object in its upper half and the colour in its lower half. The second
// holds the direction of the surface. An empty pixel is 0.
fn pack_shape(object: u32, color: vec3f, normal: vec3f) -> vec2u {
    // A colour needs no exact number, only one that differs from its neighbours'. Multiplying by a
    // large odd number mixes all its bits into the upper ones.
    let mixed = pack4x8unorm(vec4f(sqrt(color), 0.0)) * 2654435761u;
    return vec2u((object << 16u) | (mixed >> 16u), pack2x16snorm(to_square(normal)));
}

// Octahedral mapping: a direction becomes a point on a square. Projects it onto a double pyramid
// and folds the lower half outwards, over the corners.
fn to_square(normal: vec3f) -> vec2f {
    let flat = normal.xz / (abs(normal.x) + abs(normal.y) + abs(normal.z));
    let signs = select(vec2f(-1.0), vec2f(1.0), flat >= vec2f(0.0));
    return select((1.0 - abs(flat.yx)) * signs, flat, normal.y >= 0.0);
}

fn from_square(square: vec2f) -> vec3f {
    let y = 1.0 - abs(square.x) - abs(square.y);
    let signs = select(vec2f(-1.0), vec2f(1.0), square >= vec2f(0.0));
    let flat = select((1.0 - abs(square.yx)) * signs, square, y >= 0.0);
    return normalize(vec3f(flat.x, y, flat.y));
}
