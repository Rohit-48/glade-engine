// Shared by the passes that work on the finished picture. Must match PostUniform in
// src/render/post.rs.
struct Post {
    shadow_tint: vec3f,
    exposure: f32,
    light_tint: vec3f,
    contrast: f32,
    saturation: f32,
    shoulder: f32,
    vignette_strength: f32,
    vignette_size: f32,
    bloom: f32,
    // Distance along the view direction that is perfectly sharp.
    focus_distance: f32,
    // The next two are blur radii as a share of the picture height.
    blur: f32,
    blur_limit: f32,
    sharp_range: f32,
    near_plane: f32,
    // Size of the scene's picture compared to the finished one.
    resolution: f32,
}

@group(0) @binding(0) var<uniform> post: Post;
// Blends between pixels and stops at the picture's edge.
@group(0) @binding(1) var smooth_sampler: sampler;

struct ScreenOut {
    @builtin(position) pixel: vec4f,
    // (0, 0) is the top left corner.
    @location(0) uv: vec2f,
}

// One triangle that is large enough to cover the whole screen. It needs no vertex buffer.
@vertex
fn vs_screen(@builtin(vertex_index) index: u32) -> ScreenOut {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return ScreenOut(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}

fn luminance(color: vec3f) -> f32 {
    return dot(color, vec3f(0.2126, 0.7152, 0.0722));
}
