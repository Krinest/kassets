// The vertices and the material of what is drawn. The numbers are those of `prepared.rs`.

struct Vertex {
    @builtin(vertex_index) index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uvs: vec4<f32>,
}

// Where a part is: the rows of its matrix, then those of its normals. The last number of the first
// of those is -1 for a mirrored part. The last number of the two others is for `layers.wgsl`.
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
    // Of the texture that is worn, and not of the model.
    is_worn: u32,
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
    // One of the maps of the texture that is worn, from 1. 0 without one.
    worn: u32,
    // Whether the opacity is looked at.
    has_opacity: u32,
    // Those of the seven pictures, then how a texture is laid with the coordinates of the model.
    maps: array<Map, 8>,
}

// The last of the maps.
const OWN: u32 = 7u;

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
    // Of the texture that is worn: what the coordinates are multiplied by, or the length of its
    // pattern in metres when it is laid without them, else 0.
    scale: f32,
    projected: f32,
}

@group(0) @binding(5) var<storage, read> changes: array<Change>;

// A word of a list that is kept in a picture, row after row.
fn word(list: texture_2d<u32>, at: u32) -> u32 {
    let size = textureDimensions(list);
    return textureLoad(list, vec2(at % size.x, min(at / size.x, size.y - 1u)), 0).x;
}

// What the colour of a corner and its opacity lack to be white and whole: nothing without colours.
// Between two corners nothing stays nothing, to the last bit, where a 1 may come out a little under.
// The list is the one of `scene.rs`: where the colours of each piece start, then two words for each.
fn lacking(colours: texture_2d<u32>, piece: u32, vertex: u32) -> vec4<f32> {
    let start = word(colours, piece);
    if start == 0u {
        return vec4(0.0);
    }
    let at = start + vertex * 2u;
    let first = unpack2x16unorm(word(colours, at));
    let last = unpack2x16unorm(word(colours, at + 1u));
    return 1.0 - vec4(first, last);
}

// What is left of the material there. A sample beside a triangle may be past its corners.
fn left_by(lacks: vec4<f32>) -> vec4<f32> {
    return clamp(1.0 - lacks, vec4(0.0), vec4(1.0));
}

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
fn mixed(picture: texture_2d<f32>, uv: vec2<f32>, wrap: vec2<u32>) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(picture));
    let at = uv * vec2<f32>(size) - 0.5;
    let low = vec2<i32>(floor(at));
    let share = at - floor(at);
    let a = textureLoad(picture, wrapped(low, size, wrap), 0);
    let b = textureLoad(picture, wrapped(low + vec2(1, 0), size, wrap), 0);
    let c = textureLoad(picture, wrapped(low + vec2(0, 1), size, wrap), 0);
    let d = textureLoad(picture, wrapped(low + vec2(1, 1), size, wrap), 0);
    return mix(mix(a, b, share.x), mix(c, d, share.x), share.y);
}

// Where a picture of this size is read when it is to be sharp.
fn sharpened(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, size: vec2<f32>, sharp: bool) -> vec2<f32> {
    if !sharp {
        return uv;
    }
    // Each pixel of the texture is flat, and only its edge is mixed with the next one, over the
    // width of one pixel of the picture: sharp, and without stairs. When the pixels of the texture
    // are the smaller ones, nothing is changed.
    let at = uv * size;
    let width = clamp((abs(dx) + abs(dy)) * size, vec2(1e-5), vec2(1.0));
    let edge = floor(at + 0.5);
    return (edge + clamp((at - edge) / width, vec2(-0.5), vec2(0.5))) / size;
}

// A picture at a point, and how that point changes from a pixel to the next.
fn sampled(
    picture: texture_2d<f32>,
    filtering: sampler,
    at: vec2<f32>,
    dx: vec2<f32>,
    dy: vec2<f32>,
    wrap: vec2<u32>,
    sharp: bool,
) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(picture));
    let across = max(length(dx * size), length(dy * size));
    let uv = sharpened(at, dx, dy, size, sharp);
    if across <= 1.0 {
        // Mixed here and not by the sampler: lavapipe blurs what comes close when a sampler is
        // also asked to filter a texture seen from its side.
        return mixed(picture, uv, wrap);
    }
    return textureSampleGrad(picture, filtering, uv, dx, dy);
}

fn texel(map: u32, picture: texture_2d<f32>, filtering: sampler, uvs: Uvs) -> vec4<f32> {
    let at = turned(map, uvs.at) + look.maps[map].shift;
    let dx = turned(map, uvs.dx);
    let dy = turned(map, uvs.dy);
    return sampled(picture, filtering, at, dx, dy, look.maps[map].wrap, uvs.sharp);
}

// A texture that is worn, as it is laid on a point from one direction.
struct Side {
    at: vec2<f32>,
    dx: vec2<f32>,
    dy: vec2<f32>,
    // Where the right and the top of the picture go on the surface.
    right: vec3<f32>,
    up: vec3<f32>,
}

// With the coordinates of the model, it is laid once. Without them it comes along the axes of the
// part: the one the surface faces, and up to three where it faces none more than another.
struct Laid {
    x: Side,
    y: Side,
    z: Side,
    // How much of each there is. They make 1.
    share: vec3<f32>,
}

fn side_texel(
    picture: texture_2d<f32>,
    filtering: sampler,
    side: Side,
    share: f32,
    sharp: bool,
) -> vec4<f32> {
    if share <= 0.0 {
        return vec4(0.0);
    }
    return share * sampled(picture, filtering, side.at, side.dx, side.dy, vec2(0u), sharp);
}

// A map that a texture may replace, from the first side when it is one of the texture that is worn.
// Nothing here is done under a condition: the pixels beside a triangle have to know what they read.
fn first_side(
    map: u32,
    picture: texture_2d<f32>,
    filtering: sampler,
    uvs: Uvs,
    laid: Laid,
) -> vec4<f32> {
    let is_worn = look.maps[map].is_worn != 0u;
    let at = select(turned(map, uvs.at) + look.maps[map].shift, laid.x.at, is_worn);
    let dx = select(turned(map, uvs.dx), laid.x.dx, is_worn);
    let dy = select(turned(map, uvs.dy), laid.x.dy, is_worn);
    return sampled(picture, filtering, at, dx, dy, look.maps[map].wrap, uvs.sharp);
}

// The same, from all the sides.
fn placed(
    map: u32,
    picture: texture_2d<f32>,
    filtering: sampler,
    uvs: Uvs,
    laid: Laid,
) -> vec4<f32> {
    let first = first_side(map, picture, filtering, uvs, laid);
    if look.maps[map].is_worn == 0u || laid.share.x >= 1.0 {
        return first;
    }
    return laid.share.x * first
        + side_texel(picture, filtering, laid.y, laid.share.y, uvs.sharp)
        + side_texel(picture, filtering, laid.z, laid.share.z, uvs.sharp);
}

fn number(map: u32, picture: texture_2d<f32>, filtering: sampler, uvs: Uvs) -> f32 {
    return texel(map, picture, filtering, uvs)[look.maps[map].channel];
}

// `lacks` is of the colour of the corners: see `lacking`.
fn opacity(uvs: Uvs, lacks: vec4<f32>) -> f32 {
    let own = clamp(look.base_color.w * number(1u, opacity_map, opacity_sampler, uvs), 0.0, 1.0);
    return own * select(1.0, left_by(lacks).w, look.has_opacity != 0u);
}

// What a surface is made of, before any light.
struct Matter {
    color: vec3<f32>,
    roughness: f32,
    metallic: f32,
    // As the model says it: what goes through a glass stays as it is.
    own_metallic: f32,
    // Of the normal map: along the tangent of the model, across it, and out. Under a texture that is
    // worn, `slope` is what leans it instead, in the space of the model.
    bump: vec3<f32>,
    slope: vec3<f32>,
    occlusion: f32,
}

// A tint takes the place of the colour, and is as light or as dark as the picture is there, against
// the whole of it, whose lightness is `mean`: the mean of what is seen is the tint. 0 is for no
// picture. See `docs/changes.md`.
fn tinted(tint: vec3<f32>, seen: vec3<f32>, mean: f32) -> vec3<f32> {
    if mean <= 0.0 {
        return tint;
    }
    let lightness = dot(seen, vec3(0.2126, 0.7152, 0.0722));
    return min(tint * (lightness / mean), vec3(1.0));
}

// The bumps of the texture that is worn.
struct Leaning {
    // Along the surface, in the space of the model, and out of it.
    slope: vec3<f32>,
    out: f32,
    // How long the normals of the picture are: they are short where many bumps are in one pixel.
    long: f32,
}

// `bump` is the normal of the picture there.
fn leaning(side: Side, share: f32, bump: vec3<f32>) -> Leaning {
    let slope = side.right * bump.x + side.up * bump.y;
    return Leaning(share * slope, share * bump.z, share * length(bump));
}

// `first` is the normal from the first side.
fn worn_bump(laid: Laid, first: vec3<f32>, sharp: bool) -> Leaning {
    var sum = leaning(laid.x, laid.share.x, first);
    if laid.share.x < 1.0 {
        let y_share = laid.share.y;
        let z_share = laid.share.z;
        // Each has its share in it already.
        let from_y = side_texel(normal_map, normal_sampler, laid.y, y_share, sharp).xyz * 2.0 - y_share;
        let from_z = side_texel(normal_map, normal_sampler, laid.z, z_share, sharp).xyz * 2.0 - z_share;
        let y = leaning(laid.y, 1.0, from_y);
        let z = leaning(laid.z, 1.0, from_z);
        sum = Leaning(sum.slope + y.slope + z.slope, sum.out + y.out + z.out, sum.long + y.long + z.long);
    }
    return sum;
}

// The material of a piece, with its changes. A colour that takes the place of the one of the material
// also takes the place of those of the corners.
fn matter(piece: u32, uvs: Uvs, laid: Laid, lacks: vec4<f32>) -> Matter {
    let seen = placed(0u, base_color_map, base_color_sampler, uvs, laid).rgb;
    let metal = placed(2u, metallic_map, metallic_sampler, uvs, laid)[look.maps[2].channel];
    let metallic = clamp(look.metallic * metal, 0.0, 1.0);
    let rough = placed(3u, roughness_map, roughness_sampler, uvs, laid)[look.maps[3].channel];
    let roughness = look.roughness * rough;
    let occlusion = placed(5u, occlusion_map, occlusion_sampler, uvs, laid)[look.maps[5].channel];
    var bump = first_side(4u, normal_map, normal_sampler, uvs, laid).xyz * 2.0 - 1.0;
    var slope = vec3(0.0);
    if look.maps[4].is_worn != 0u {
        let worn = worn_bump(laid, bump, uvs.sharp);
        slope = worn.slope;
        // Its length is what is read of it.
        bump = vec3(sqrt(max(worn.long * worn.long - worn.out * worn.out, 0.0)), 0.0, worn.out);
    }
    let change = changes[piece];
    var color = look.base_color.rgb * seen;
    if look.maps[0].is_worn == 0u {
        color *= left_by(lacks).rgb;
    }
    if change.tint.w > 0.0 {
        color = tinted(change.tint.rgb, seen, look.lightness);
    }
    return Matter(
        color,
        select(roughness, change.roughness, change.roughness >= 0.0),
        select(metallic, change.metallic, change.metallic >= 0.0),
        metallic,
        bump,
        slope,
        occlusion,
    );
}
