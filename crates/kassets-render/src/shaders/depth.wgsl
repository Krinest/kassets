// The model as a ray of the studio sees it, for its depth map.

struct Toward {
    center: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    // And how far the pieces of a broken model are from each other.
    to_light: vec4<f32>,
}

@group(0) @binding(0) var<uniform> toward: Toward;
@group(0) @binding(1) var corner_colours: texture_2d<u32>;
// The rows of `Place`, of each piece. Pieces of one mesh are drawn together, in another order than
// theirs: each instance says which piece it is.
@group(0) @binding(2) var<storage, read> places: array<array<vec4<f32>, 6>>;

struct Seen {
    @builtin(position) clip: vec4<f32>,
    @location(0) uvs: vec4<f32>,
    // See `lacking`.
    @location(1) lacks: vec4<f32>,
}

@vertex
fn from_light(in: Vertex, @location(11) piece: u32) -> Seen {
    return seen_from_light(in, in.position, piece);
}

// A corner of a broken piece, whose middle is there in its part: as `broken` of `broken.wgsl` moves it.
@vertex
fn broken_from_light(
    in: Vertex,
    @location(11) piece: u32,
    @location(12) middle: vec3<f32>,
) -> Seen {
    return seen_from_light(in, in.position + middle * toward.to_light.w, piece);
}

fn seen_from_light(in: Vertex, position: vec3<f32>, piece: u32) -> Seen {
    let place = places[piece];
    let point = vec4(position, 1.0);
    let world = vec3(dot(place[0], point), dot(place[1], point), dot(place[2], point));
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
