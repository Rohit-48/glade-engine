// What all solid materials share. For shaders that also include common.wgsl and light.wgsl.

@group(2) @binding(0) var<uniform> material_color: vec4f;
@group(2) @binding(1) var material_texture: texture_2d<f32>;
@group(2) @binding(2) var material_sampler: sampler;

struct VertexOut {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) paint: vec3f,
    @location(4) @interpolate(flat) tint: vec3f,
}

fn vertex_out(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.world = world_position(in);
    out.clip = frame.view_proj * vec4f(out.world, 1.0);
    out.normal = world_normal(in);
    out.uv = in.uv;
    out.paint = in.paint;
    out.tint = in.tint_glow.rgb;
    return out;
}

fn surface_color(in: VertexOut) -> vec3f {
    return textureSample(material_texture, material_sampler, in.uv).rgb * material_color.rgb * in.tint;
}

fn shade(in: VertexOut, albedo: vec3f) -> vec4f {
    let normal = normalize(in.normal);
    let lit = albedo * (ramp_light(in.world, normal) + lamp_light(in.world, normal));
    return vec4f(apply_fog(lit, in.world), 1.0);
}
