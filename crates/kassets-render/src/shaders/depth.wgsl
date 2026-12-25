// The model as a ray of the studio sees it, for its depth map.

struct Toward {
    center: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    to_light: vec4<f32>,
}

@group(0) @binding(0) var<uniform> toward: Toward;
@group(0) @binding(1) var corner_colours: texture_2d<u32>;

struct Seen {
    @builtin(position) clip: vec4<f32>,
    @location(0) uvs: vec4<f32>,
    // See `lacking`.
    @location(1) lacks: vec4<f32>,
}

@vertex
fn from_light(in: Vertex, place: Place, @builtin(instance_index) piece: u32) -> Seen {
    let point = vec4(in.position, 1.0);
    let world = vec3(dot(place.x, point), dot(place.y, point), dot(place.z, point));
    let at = (world - toward.center.xyz) / toward.center.w;
    let depth = 0.5 - 0.5 * dot(at, toward.to_light.xyz);
    let clip = vec4(dot(at, toward.right.xyz), dot(at, toward.up.xyz), depth, 1.0);
    return Seen(clip, in.uvs, lacking(corner_colours, piece, in.index));
}

@fragment
fn holes(in: Seen) {
    let uvs = coordinates(in.uvs, false);
    let clear = look.emissive.w * (1.0 - look.metallic);
    let there = opacity(uvs, in.lacks);
    var stopped = there * (1.0 - clear);
    if look.cutoff >= 0.0 {
        stopped = select(0.0, 1.0 - clear, there >= look.cutoff);
    }
    if stopped <= toward.up.w {
        discard;
    }
}
