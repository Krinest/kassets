// The vertices and the material of what is drawn. The numbers are those of `prepared.rs`.

struct Vertex {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uvs: vec4<f32>,
}

// Where a part is: the rows of its matrix, then those of its normals. The last number of the first
// of those is -1 for a mirrored part.
struct Place {
    @location(4) x: vec4<f32>,
    @location(5) y: vec4<f32>,
    @location(6) z: vec4<f32>,
    @location(7) normal_x: vec4<f32>,
    @location(8) normal_y: vec4<f32>,
    @location(9) normal_z: vec4<f32>,
}

struct Map {
    turn: vec4<f32>,
    shift: vec2<f32>,
    uv_set: u32,
    channel: u32,
    wrap: vec2<u32>,
    unused: vec2<u32>,
}

struct Material {
    base_color: vec4<f32>,
    emissive: vec4<f32>,
    metallic: f32,
    roughness: f32,
    normal_scale: f32,
    occlusion: f32,
    cutoff: f32,
    // How light the picture of the colour is on the average. 0 without one.
    lightness: f32,
    maps: array<Map, 7>,
}

@group(1) @binding(0) var<uniform> look: Material;
@group(1) @binding(1) var base_color_map: texture_2d<f32>;
@group(1) @binding(2) var opacity_map: texture_2d<f32>;
@group(1) @binding(3) var metallic_map: texture_2d<f32>;
@group(1) @binding(4) var roughness_map: texture_2d<f32>;
@group(1) @binding(5) var normal_map: texture_2d<f32>;
@group(1) @binding(6) var occlusion_map: texture_2d<f32>;
@group(1) @binding(7) var emissive_map: texture_2d<f32>;
@group(1) @binding(8) var base_color_sampler: sampler;
@group(1) @binding(9) var opacity_sampler: sampler;
@group(1) @binding(10) var metallic_sampler: sampler;
@group(1) @binding(11) var roughness_sampler: sampler;
@group(1) @binding(12) var normal_sampler: sampler;
@group(1) @binding(13) var occlusion_sampler: sampler;
@group(1) @binding(14) var emissive_sampler: sampler;

// What a piece has in place of what its material says. The same as in `wearing.rs`.
struct Change {
    // The last number is 0 when there is none.
    tint: vec4<f32>,
    // Below 0 when there is none.
    roughness: f32,
    metallic: f32,
}

@group(0) @binding(5) var<storage, read> changes: array<Change>;

// The two sets of coordinates and how they change from a pixel to the next.
struct Uvs {
    at: vec4<f32>,
    dx: vec4<f32>,
    dy: vec4<f32>,
    sharp: bool,
}

fn coordinates(uvs: vec4<f32>, sharp: bool) -> Uvs {
    return Uvs(uvs, dpdx(uvs), dpdy(uvs), sharp);
}

fn turned(map: u32, uvs: vec4<f32>) -> vec2<f32> {
    let uv = select(uvs.xy, uvs.zw, look.maps[map].uv_set == 1u);
    let turn = look.maps[map].turn;
    return turn.xy * uv.x + turn.zw * uv.y;
}

// Where a pixel past the sides of a picture is read.
fn wrapped(at: vec2<i32>, size: vec2<i32>, wrap: vec2<u32>) -> vec2<i32> {
    let repeated = ((at % size) + size) % size;
    let twice = ((at % (2 * size)) + 2 * size) % (2 * size);
    let mirrored = min(twice, 2 * size - 1 - twice);
    let beside = select(clamp(at, vec2(0), size - 1), mirrored, wrap == vec2(1u));
    return select(beside, repeated, wrap == vec2(0u));
}

// The four pixels around a point of the largest level, mixed.
fn mixed(map: u32, picture: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(picture));
    let wrap = look.maps[map].wrap;
    let at = uv * vec2<f32>(size) - 0.5;
    let low = vec2<i32>(floor(at));
    let share = at - floor(at);
    let a = textureLoad(picture, wrapped(low, size, wrap), 0);
    let b = textureLoad(picture, wrapped(low + vec2(1, 0), size, wrap), 0);
    let c = textureLoad(picture, wrapped(low + vec2(0, 1), size, wrap), 0);
    let d = textureLoad(picture, wrapped(low + vec2(1, 1), size, wrap), 0);
    return mix(mix(a, b, share.x), mix(c, d, share.x), share.y);
}

fn texel(map: u32, picture: texture_2d<f32>, filtering: sampler, uvs: Uvs) -> vec4<f32> {
    var uv = turned(map, uvs.at) + look.maps[map].shift;
    let dx = turned(map, uvs.dx);
    let dy = turned(map, uvs.dy);
    let size = vec2<f32>(textureDimensions(picture));
    let across = max(length(dx * size), length(dy * size));
    if uvs.sharp {
        // Each pixel of the texture is flat, and only its edge is mixed with the next one, over
        // the width of one pixel of the picture: sharp, and without stairs. When the pixels of the
        // texture are the smaller ones, nothing is changed.
        let at = uv * size;
        let width = clamp((abs(dx) + abs(dy)) * size, vec2(1e-5), vec2(1.0));
        let edge = floor(at + 0.5);
        uv = (edge + clamp((at - edge) / width, vec2(-0.5), vec2(0.5))) / size;
    }
    if across <= 1.0 {
        // Mixed here and not by the sampler: lavapipe blurs what comes close when a sampler is
        // also asked to filter a texture seen from its side.
        return mixed(map, picture, uv);
    }
    return textureSampleGrad(picture, filtering, uv, dx, dy);
}

fn number(map: u32, picture: texture_2d<f32>, filtering: sampler, uvs: Uvs) -> f32 {
    return texel(map, picture, filtering, uvs)[look.maps[map].channel];
}

fn opacity(uvs: Uvs) -> f32 {
    return clamp(look.base_color.w * number(1u, opacity_map, opacity_sampler, uvs), 0.0, 1.0);
}

// What a surface is made of, before any light.
struct Matter {
    color: vec3<f32>,
    roughness: f32,
    metallic: f32,
    // As the model says it: what goes through a glass stays as it is.
    own_metallic: f32,
    // Of the normal map.
    bump: vec3<f32>,
}

// A tint takes the place of the colour, and is as light or as dark as the picture is there, against
// the whole of it: the mean of what is seen is the tint. See `docs/changes.md`.
fn tinted(tint: vec3<f32>, seen: vec3<f32>) -> vec3<f32> {
    if look.lightness <= 0.0 {
        return tint;
    }
    let lightness = dot(seen, vec3(0.2126, 0.7152, 0.0722));
    return min(tint * (lightness / look.lightness), vec3(1.0));
}

// The material of a piece, with its changes.
fn matter(piece: u32, uvs: Uvs) -> Matter {
    let seen = texel(0u, base_color_map, base_color_sampler, uvs).rgb;
    let metallic = clamp(look.metallic * number(2u, metallic_map, metallic_sampler, uvs), 0.0, 1.0);
    let roughness = look.roughness * number(3u, roughness_map, roughness_sampler, uvs);
    let bump = texel(4u, normal_map, normal_sampler, uvs).xyz * 2.0 - 1.0;
    let change = changes[piece];
    var color = look.base_color.rgb * seen;
    if change.tint.w > 0.0 {
        color = tinted(change.tint.rgb, seen);
    }
    return Matter(
        color,
        select(roughness, change.roughness, change.roughness >= 0.0),
        select(metallic, change.metallic, change.metallic >= 0.0),
        metallic,
        bump,
    );
}
