struct Frame {
    view_proj: mat4x4f,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var albedo_texture: texture_2d<f32>;
@group(0) @binding(2) var albedo_sampler: sampler;

struct VertexIn {
    @location(0) position: vec3f,
    @location(1) uv: vec2f,
    @location(2) tint: vec3f,
    // The model matrix, one column per attribute. It advances once per instance, not per vertex.
    @location(3) model_x: vec4f,
    @location(4) model_y: vec4f,
    @location(5) model_z: vec4f,
    @location(6) model_w: vec4f,
}

struct VertexOut {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) tint: vec3f,
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    let model = mat4x4f(in.model_x, in.model_y, in.model_z, in.model_w);
    var out: VertexOut;
    out.clip = frame.view_proj * model * vec4f(in.position, 1.0);
    out.uv = in.uv;
    out.tint = in.tint;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4f {
    let albedo = textureSample(albedo_texture, albedo_sampler, in.uv).rgb;
    return vec4f(albedo * in.tint, 1.0);
}
