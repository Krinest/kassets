// The layers of a piece: each is put over what is under it, where its mask says so. What a mask is
// worth is told in `docs/masks.md`, and the functions of `masks.rs` say the same. The numbers are
// those of `layers.rs`.

struct Layer {
    // Linear. The last number is 0 when there is none.
    tint: vec4<f32>,
    // Below 0 when there is none.
    roughness: f32,
    metallic: f32,
    // The length of the pattern in metres. 0 when nobody said it.
    pattern: f32,
    strength: f32,
    mask: u32,
    // How light the picture of the colour is on the average. 0 without one.
    lightness: f32,
    // What its texture has: `COLOR` and those after.
    has: u32,
    // Of the pictures of its texture, the one that has the bumps and the one that has the hollows.
    bumps: u32,
    hollows: u32,
}

struct Stack {
    count: u32,
    // Whether one of them is on the edges or in the hollows.
    is_near: u32,
    // How far the patches are from each other.
    patches: f32,
    layers: array<Layer, 5>,
}

const EVERYWHERE: u32 = 0u;

const COLOR: u32 = 1u;
const ROUGHNESS: u32 = 2u;
const NORMAL: u32 = 4u;
const METAL: u32 = 8u;
const OCCLUSION: u32 = 16u;

// The pictures of a texture are one, in several slices: one more for each layer is all that a device
// leaves. The colour and the roughness, the normal and the metal, then the occlusion.
@group(3) @binding(0) var layer_0: texture_2d_array<f32>;
@group(3) @binding(1) var layer_1: texture_2d_array<f32>;
@group(3) @binding(2) var layer_2: texture_2d_array<f32>;
@group(3) @binding(3) var layer_3: texture_2d_array<f32>;
@group(3) @binding(4) var layer_4: texture_2d_array<f32>;
@group(3) @binding(5) var layer_sampler: sampler;
@group(3) @binding(6) var<uniform> stack: Stack;
// How far each triangle of the model is from its edges and hollows: see `masks.rs`.
@group(3) @binding(7) var<storage, read> near: array<u32>;
// The shape, for a triangle that has to know its rank.
@group(3) @binding(8) var<storage, read> vertices: array<f32>;
@group(3) @binding(9) var<storage, read> triangles: array<u32>;
// They are those of the shapes of a room: where the shape starts, in vertices then in indexes.
@group(3) @binding(10) var<uniform> firsts: vec4<u32>;

// ---- The vertices ----

// Those of `Point`, then those of `Under`: a vertex gives only one structure.
struct LayeredPoint {
    @invariant @builtin(position) clip: vec4<f32>,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uvs: vec4<f32>,
    @location(4) @interpolate(flat) side: f32,
    @location(5) @interpolate(flat) piece: u32,
    @location(6) along: vec3<f32>,
    @location(7) @interpolate(flat) axis_x: vec3<f32>,
    @location(8) @interpolate(flat) axis_y: vec3<f32>,
    @location(9) @interpolate(flat) laid: vec2<f32>,
    @location(10) lacks: vec4<f32>,
    @location(11) @interpolate(flat) metres: f32,
    @location(12) @interpolate(flat) face: u32,
    @location(13) weights: vec3<f32>,
}

struct Under {
    // How long one of the coordinates of the piece is, in metres. 0 when they are not even, and
    // below when there are none.
    @location(11) @interpolate(flat) metres: f32,
    // The rank of the triangle in the model, then how much of its first two corners there is, and of
    // the zone that is drawn.
    @location(12) @interpolate(flat) face: u32,
    @location(13) weights: vec3<f32>,
}

fn layered_point(at: Point, place: Place, face: u32, weights: vec3<f32>) -> LayeredPoint {
    return LayeredPoint(
        at.clip,
        at.position,
        at.normal,
        at.tangent,
        at.uvs,
        at.side,
        at.piece,
        at.along,
        at.axis_x,
        at.axis_y,
        at.laid,
        at.lacks,
        place.normal_y.w,
        face,
        weights,
    );
}

@vertex
fn under_layers(in: Vertex, place: Place, @builtin(instance_index) piece: u32) -> LayeredPoint {
    return layered_point(point_of(in, place, piece, true), place, 0u, vec3(0.0));
}

@vertex
fn zone(
    in: Vertex,
    place: Place,
    @location(10) amount: f32,
    @builtin(instance_index) piece: u32,
) -> LayeredPoint {
    return layered_point(point_of(in, place, piece, true), place, 0u, vec3(0.0, 0.0, amount));
}

// The same, without the indexes of the triangles: a fragment is not told which one it is in, and the
// masks of the edges and of the hollows are for each.
@vertex
fn by_faces(
    place: Place,
    @builtin(vertex_index) corner: u32,
    @builtin(instance_index) piece: u32,
) -> LayeredPoint {
    return point_by_faces(place, corner, piece, 0.0);
}

// The vertices of a zone are in the order of the corners of its triangles.
@vertex
fn zone_by_faces(
    place: Place,
    @location(10) amount: f32,
    @builtin(vertex_index) corner: u32,
    @builtin(instance_index) piece: u32,
) -> LayeredPoint {
    return point_by_faces(place, corner, piece, amount);
}

fn point_by_faces(place: Place, corner: u32, piece: u32, amount: f32) -> LayeredPoint {
    // The indexes of a room count from its start.
    let index = triangles[firsts.y + corner] - firsts.x;
    let at = (firsts.x + index) * VERTEX_FLOATS;
    let in = Vertex(
        index,
        vec3(vertices[at], vertices[at + 1u], vertices[at + 2u]),
        vec3(vertices[at + 3u], vertices[at + 4u], vertices[at + 5u]),
        vec4(vertices[at + 6u], vertices[at + 7u], vertices[at + 8u], vertices[at + 9u]),
        vec4(vertices[at + 10u], vertices[at + 11u], vertices[at + 12u], vertices[at + 13u]),
    );
    let rank = corner % 3u;
    let weights = vec3(select(0.0, 1.0, rank == 0u), select(0.0, 1.0, rank == 1u), amount);
    let face = u32(place.normal_z.w) + corner / 3u;
    return layered_point(point_of(in, place, piece, true), place, face, weights);
}

const VERTEX_FLOATS: u32 = 14u;

// ---- The masks ----

// What `near` begins with.
const REACH: u32 = 0u;
const LENGTH: u32 = 1u;
const STARTS: u32 = 2u;
const OF_FACES: u32 = 3u;
const LINES: u32 = 4u;
const CORNERS: u32 = 5u;

// How far a point of a triangle is from an edge and from a hollow, in metres, the reach at most.
fn away(face: u32, place: vec3<f32>, weights: vec2<f32>) -> vec2<f32> {
    let reach = bitcast<f32>(near[REACH]);
    let start = near[near[STARTS] + face];
    let end = near[near[STARTS] + face + 1u];
    if start == end {
        // Two bytes for each corner.
        let first = near[near[CORNERS] + face * 2u];
        let last = near[near[CORNERS] + face * 2u + 1u];
        let two = unpack4x8unorm(first);
        let share = two.xy * weights.x + two.zw * weights.y
            + unpack4x8unorm(last).xy * (1.0 - weights.x - weights.y);
        return min(share, vec2(1.0)) * reach;
    }
    var nearest = vec2(reach);
    for (var index = start; index < end; index++) {
        // Its two ends, what is added to the distance, and its kind.
        let line = near[LINES] + near[near[OF_FACES] + index] * 8u;
        let one_end = vec3(
            bitcast<f32>(near[line]),
            bitcast<f32>(near[line + 1u]),
            bitcast<f32>(near[line + 2u]),
        );
        let other_end = vec3(
            bitcast<f32>(near[line + 3u]),
            bitcast<f32>(near[line + 4u]),
            bitcast<f32>(near[line + 5u]),
        );
        let long = other_end - one_end;
        let share = clamp(dot(place - one_end, long) / max(dot(long, long), 1e-30), 0.0, 1.0);
        let own = distance(place, one_end + long * share) + bitcast<f32>(near[line + 6u]);
        if near[line + 7u] == 0u {
            nearest.x = min(nearest.x, own);
        } else {
            nearest.y = min(nearest.y, own);
        }
    }
    return nearest;
}

// Each gives way where the other is as near.
fn more(own: f32, other: f32) -> f32 {
    if own > other {
        return own * (own - other) / (own * (1.0 - other) + other * (1.0 - own));
    }
    return 0.0;
}

fn number_at(place: vec3<i32>) -> f32 {
    let at = bitcast<vec3<u32>>(place);
    var m = (at.x * 1597334673u) ^ (at.y * 3812015801u) ^ (at.z * 2798796415u);
    m = (m ^ (m >> 16u)) * 0x045d9f3bu;
    m = (m ^ (m >> 16u)) * 0x045d9f3bu;
    m = m ^ (m >> 16u);
    return f32(m >> 8u) / 16777216.0;
}

fn noise(place: vec3<f32>) -> f32 {
    let low = floor(place);
    let part = (place - low) * (place - low) * (3.0 - 2.0 * (place - low));
    let at = vec3<i32>(low);
    let a = mix(number_at(at), number_at(at + vec3(1, 0, 0)), part.x);
    let b = mix(number_at(at + vec3(0, 1, 0)), number_at(at + vec3(1, 1, 0)), part.x);
    let c = mix(number_at(at + vec3(0, 0, 1)), number_at(at + vec3(1, 0, 1)), part.x);
    let d = mix(number_at(at + vec3(0, 1, 1)), number_at(at + vec3(1, 1, 1)), part.x);
    return mix(mix(a, b, part.y), mix(c, d, part.y), part.z);
}

// How much of the edges, of the hollows, of what looks up and of the patches there is at a point.
fn masks_at(in: Point, under: Under, seen: Seen) -> vec4<f32> {
    var two = vec2(0.0);
    if stack.is_near != 0u {
        let fade = away(under.face, in.position, under.weights.xy) / bitcast<f32>(near[LENGTH]);
        let there = clamp(1.0 - fade, vec2(0.0), vec2(1.0));
        two = vec2(more(there.x, there.y), more(there.y, there.x));
    }
    let above = smoothstep(0.35, 0.95, seen.corners.y * seen.turned);
    let place = in.position / stack.patches;
    let patches = smoothstep(0.42, 0.62, 0.7 * noise(place) + 0.3 * noise(place * 2.7));
    return vec4(two, above, patches);
}

// ---- The layers ----

// What is read of the texture of a layer, from one side or from all of them.
struct Read {
    // And the roughness.
    color: vec4<f32>,
    metallic: f32,
    occlusion: f32,
    bumps: Leaning,
}

fn read_slice(picture: texture_2d_array<f32>, slice: u32, side: Side, sharp: bool) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(picture));
    let uv = sharpened(side.at, side.dx, side.dy, size, sharp);
    if max(length(side.dx * size), length(side.dy * size)) > 1.0 {
        return textureSampleGrad(picture, layer_sampler, uv, slice, side.dx, side.dy);
    }
    // See `sampled`.
    let whole = vec2<i32>(size);
    let at = uv * size - 0.5;
    let low = vec2<i32>(floor(at));
    let share = at - floor(at);
    let wrap = vec2(0u);
    let a = textureLoad(picture, wrapped(low, whole, wrap), slice, 0);
    let b = textureLoad(picture, wrapped(low + vec2(1, 0), whole, wrap), slice, 0);
    let c = textureLoad(picture, wrapped(low + vec2(0, 1), whole, wrap), slice, 0);
    let d = textureLoad(picture, wrapped(low + vec2(1, 1), whole, wrap), slice, 0);
    return mix(mix(a, b, share.x), mix(c, d, share.x), share.y);
}

fn read_side(
    picture: texture_2d_array<f32>,
    layer: Layer,
    side: Side,
    share: f32,
    sharp: bool,
) -> Read {
    var read = Read(vec4(0.0), 0.0, 0.0, Leaning(vec3(0.0), 0.0, 0.0));
    if share <= 0.0 {
        return read;
    }
    if (layer.has & (COLOR | ROUGHNESS)) != 0u {
        read.color = share * read_slice(picture, 0u, side, sharp);
    }
    if (layer.has & (NORMAL | METAL)) != 0u {
        let there = read_slice(picture, layer.bumps, side, sharp);
        read.metallic = share * there.w;
        read.bumps = leaning(side, share, there.xyz * 2.0 - 1.0);
    }
    if (layer.has & OCCLUSION) != 0u {
        read.occlusion = share * read_slice(picture, layer.hollows, side, sharp).w;
    }
    return read;
}

fn read_layer(picture: texture_2d_array<f32>, layer: Layer, laid: Laid, sharp: bool) -> Read {
    let x = read_side(picture, layer, laid.x, laid.share.x, sharp);
    let y = read_side(picture, layer, laid.y, laid.share.y, sharp);
    let z = read_side(picture, layer, laid.z, laid.share.z, sharp);
    return Read(
        x.color + y.color + z.color,
        x.metallic + y.metallic + z.metallic,
        x.occlusion + y.occlusion + z.occlusion,
        Leaning(
            x.bumps.slope + y.bumps.slope + z.bumps.slope,
            x.bumps.out + y.bumps.out + z.bumps.out,
            x.bumps.long + y.bumps.long + z.bumps.long,
        ),
    );
}

// The same as `Change::laid` in `wearing.rs`.
fn layer_laid(pattern: f32, metres: f32) -> vec2<f32> {
    if metres > 0.0 {
        return vec2(select(1.0, metres / max(pattern, 1e-6), pattern > 0.0), 0.0);
    }
    if pattern > 0.0 {
        return vec2(1.0, pattern);
    }
    return vec2(1.0, select(0.0, 1.0, metres < 0.0));
}

// What is there with a layer over it. What the layer does not say is left as it is.
fn covered(
    skin: Skin,
    picture: texture_2d_array<f32>,
    index: u32,
    in: Point,
    metres: f32,
    seen: Seen,
    masks: vec4<f32>,
) -> Skin {
    let layer = stack.layers[index];
    let how = layer_laid(layer.pattern, metres);
    let laid = lay(in, seen.uvs, seen.slopes, seen.corners, seen.out, OWN, how);
    let read = read_layer(picture, layer, laid, seen.uvs.sharp);
    // Told from the texture alone, before the mask: the pixels beside a triangle find nothing in a
    // buffer with lavapipe.
    let bent = read.bumps.slope + seen.corners * read.bumps.out;
    let rougher = small(read.bumps.long, 1.0, bent);

    var there = layer.strength;
    if layer.mask != EVERYWHERE {
        there *= masks[min(layer.mask, 4u) - 1u];
    }
    var out = skin;
    if layer.tint.w > 0.0 {
        let color = tinted(layer.tint.rgb, read.color.rgb, layer.lightness);
        out.color = mix(skin.color, color, there);
    } else if (layer.has & COLOR) != 0u {
        out.color = mix(skin.color, read.color.rgb, there);
    }
    if layer.roughness >= 0.0 {
        out.roughness = mix(skin.roughness, layer.roughness, there);
    } else if (layer.has & ROUGHNESS) != 0u {
        out.roughness = mix(skin.roughness, read.color.w, there);
    }
    if layer.metallic >= 0.0 {
        out.metallic = mix(skin.metallic, layer.metallic, there);
    } else if (layer.has & METAL) != 0u && look.emissive.w == 0.0 {
        // Glass has no picture of metal.
        out.metallic = mix(skin.metallic, read.metallic, there);
    }
    if (layer.has & OCCLUSION) != 0u {
        out.occlusion = mix(skin.occlusion, read.occlusion, there);
    }
    if (layer.has & NORMAL) != 0u {
        out.bent = mix(unit(skin.bent, in.normal), unit(bent, seen.corners), there);
        out.small.hidden = mix(skin.small.hidden, rougher.hidden, there);
        out.small.edge = mix(skin.small.edge, rougher.edge, there);
    }
    return out;
}

fn layered(in: Point, under: Under, front: bool) -> Surface {
    let seen = seen_at(in, front);
    var skin = own_skin(in, seen);
    let masks = masks_at(in, under, seen);
    let metres = under.metres;
    // Each has a picture of its own, which has to be named.
    if stack.count > 0u {
        skin = covered(skin, layer_0, 0u, in, metres, seen, masks);
    }
    if stack.count > 1u {
        skin = covered(skin, layer_1, 1u, in, metres, seen, masks);
    }
    if stack.count > 2u {
        skin = covered(skin, layer_2, 2u, in, metres, seen, masks);
    }
    if stack.count > 3u {
        skin = covered(skin, layer_3, 3u, in, metres, seen, masks);
    }
    if stack.count > 4u {
        skin = covered(skin, layer_4, 4u, in, metres, seen, masks);
    }
    return surface_of(in, seen, skin);
}

@fragment
fn layered_solid(
    in: Point,
    under: Under,
    @builtin(front_facing) front: bool,
) -> @location(0) vec4<f32> {
    return solid_light(layered(in, under, front));
}

@fragment
fn layered_cutout(in: Point, under: Under, @builtin(front_facing) front: bool) -> Covered {
    return cutout_light(layered(in, under, front));
}

@fragment
fn layered_dimmed(
    in: Point,
    under: Under,
    @builtin(front_facing) front: bool,
) -> @location(0) vec4<f32> {
    return dimming(layered(in, under, front));
}

@fragment
fn layered_added(
    in: Point,
    under: Under,
    @builtin(front_facing) front: bool,
) -> @location(0) vec4<f32> {
    return added_light(layered(in, under, front));
}

// ---- The zones ----

// Its light takes the place of what is there, as much as there is of the zone.
@fragment
fn zone_solid(
    in: Point,
    under: Under,
    @builtin(front_facing) front: bool,
) -> @location(0) vec4<f32> {
    return vec4(solid_light(layered(in, under, front)).rgb, under.weights.z);
}

@fragment
fn zone_cutout(in: Point, under: Under, @builtin(front_facing) front: bool) -> Covered {
    let there = cutout_light(layered(in, under, front));
    return Covered(vec4(there.light.rgb, under.weights.z), there.samples);
}
