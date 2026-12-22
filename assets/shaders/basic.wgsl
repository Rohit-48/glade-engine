struct Frame {
    view_proj: mat4x4f,
}

@group(0) @binding(0) var<uniform> frame: Frame;

@group(1) @binding(0) var<uniform> material_color: vec4f;
@group(1) @binding(1) var material_texture: texture_2d<f32>;
@group(1) @binding(2) var material_sampler: sampler;

struct VertexIn {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    // Matrices arrive one column per attribute. They advance once per instance, not per vertex.
    @location(3) model_x: vec4f,
    @location(4) model_y: vec4f,
    @location(5) model_z: vec4f,
    @location(6) model_w: vec4f,
    @location(7) normal_x: vec3f,
    @location(8) normal_y: vec3f,
    @location(9) normal_z: vec3f,
}

struct VertexOut {
    @builtin(position) clip: vec4f,
    @location(0) normal: vec3f,
    @location(1) uv: vec2f,
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    let model = mat4x4f(in.model_x, in.model_y, in.model_z, in.model_w);
    let normal_matrix = mat3x3f(in.normal_x, in.normal_y, in.normal_z);
    var out: VertexOut;
    out.clip = frame.view_proj * model * vec4f(in.position, 1.0);
    out.normal = normal_matrix * in.normal;
    out.uv = in.uv;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4f {
    let albedo = textureSample(material_texture, material_sampler, in.uv).rgb * material_color.rgb;
    // Placeholder shading so shapes are readable: brighter where the surface faces up.
    // Milestone 3 replaces it with the real ramp lighting.
    let up = normalize(in.normal).y * 0.5 + 0.5;
    return vec4f(albedo * up, 1.0);
}
