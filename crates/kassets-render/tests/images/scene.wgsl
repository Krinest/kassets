struct Frame {
    view_projection: mat4x4<f32>,
    eye: vec4<f32>,
    // Towards the light.
    light: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var color_map: texture_2d<f32>;
@group(0) @binding(2) var normal_map: texture_2d<f32>;
@group(0) @binding(3) var smooth_sampler: sampler;

struct Vertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) color: vec4<f32>,
    // 1 where the two textures are used, 0 elsewhere.
    @location(5) textured: f32,
}

@vertex
fn vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) color: vec4<f32>,
    @location(5) textured: f32,
) -> Vertex {
    let clip = frame.view_projection * vec4(position, 1.0);
    return Vertex(clip, position, normal, tangent, uv, color, textured);
}

@fragment
fn fragment(in: Vertex) -> @location(0) vec4<f32> {
    let texel = textureSample(color_map, smooth_sampler, in.uv).rgb;
    let bump = textureSample(normal_map, smooth_sampler, in.uv).xyz * 2.0 - 1.0;
    let base = in.color.rgb * mix(vec3(1.0), texel, in.textured);
    let local = mix(vec3(0.0, 0.0, 1.0), bump, in.textured);

    let n = normalize(in.normal);
    let t = normalize(in.tangent);
    let normal = normalize(local.x * t + local.y * cross(n, t) + local.z * n);
    let light = frame.light.xyz;
    let half_way = normalize(light + normalize(frame.eye.xyz - in.position));
    let diffuse = max(dot(normal, light), 0.0);
    let shine = pow(max(dot(normal, half_way), 0.0), 40.0) * 0.35;
    let ambient = 0.18 + 0.12 * normal.y;
    let lit = base * (ambient + 0.75 * diffuse) + shine;
    return vec4(lit * in.color.a, in.color.a);
}
