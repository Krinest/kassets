// A model in its pieces, away from each other. After `parts.wgsl`.
//
// A corner goes as far as the middle of its piece does, and never turns: what is in the place of its part
// is moved by `broken.rs`, and the rest is added here.

// The same as in `broken.rs`: from there on, the cracks are not seen any more.
const NO_CRACKS: f32 = 0.05;
// How much of the light a crack takes on a whole model.
const CRACK: f32 = 0.62;
// How far a crack is brought to the eye, in shares of the way: it is over the face it lies on, and at
// the same place of the picture.
const NEARER: f32 = 0.001;

struct Broken {
    // The middle of the piece, in the space of the part.
    @location(12) middle: vec3<f32>,
    @location(13) colour: vec4<f32>,
}

// A `Point`, and the colour of its piece.
struct BrokenPoint {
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
    @location(11) @interpolate(flat) colour: vec4<f32>,
}

// How far a piece with that middle is from its place.
fn gone(place: Place, middle: vec3<f32>) -> vec3<f32> {
    let way = middle * frame.apart;
    return vec3(dot(place.x.xyz, way), dot(place.y.xyz, way), dot(place.z.xyz, way));
}

// The rows of `Place`, of each piece, for those that are drawn together, and where its shape starts: see
// `together.wgsl`. Then in a list, what the corners of the shapes in pieces have of them, as a `Broken`:
// the middle, then the colour in a word.
@group(3) @binding(0) var<storage, read> places: array<array<vec4<f32>, 6>>;
@group(3) @binding(1) var<storage, read> firsts: array<u32>;
@group(3) @binding(2) var<storage, read> corners: array<vec4<u32>>;

// The same as in `together.wgsl`.
const BY_VERTEX: u32 = 0x80000000u;

fn piece_of(number: u32, vertex: u32) -> u32 {
    if number < BY_VERTEX {
        return number;
    }
    return firsts[number - BY_VERTEX + vertex];
}

// Where the corners of a shape that is whole start: they all have the first one. The same as in
// `broken.rs`.
const WHOLE_CORNERS: u32 = 0xffffffffu;

@vertex
fn broken(
    in: Vertex,
    place: Place,
    corner: Broken,
    @builtin(instance_index) piece: u32,
) -> BrokenPoint {
    return broken_at(in, place, corner, piece);
}

// The same for the pieces of one mesh and one material, drawn together: each instance says which piece
// it is, or where to read the piece of each vertex.
@vertex
fn broken_together(in: Vertex, @location(11) number: u32) -> BrokenPoint {
    let piece = piece_of(number, in.index);
    let rows = places[piece];
    let place = Place(rows[0], rows[1], rows[2], rows[3], rows[4], rows[5]);
    let first = vec2(firsts[piece * 2u], firsts[piece * 2u + 1u]);
    var own = in;
    own.index = in.index - first.x;
    let word = corners[select(first.y + own.index, 0u, first.y == WHOLE_CORNERS)];
    let corner = Broken(bitcast<vec3<f32>>(word.xyz), unpack4x8unorm(word.w));
    return broken_at(own, place, corner, piece);
}

fn broken_at(in: Vertex, place: Place, corner: Broken, piece: u32) -> BrokenPoint {
    // A texture is laid before the corner moves: it does not slide on the piece.
    let still = point_of(in, place, piece, false);
    let world = still.position + gone(place, corner.middle);
    return BrokenPoint(
        frame.view_projection * vec4(world, 1.0),
        world,
        still.normal,
        still.tangent,
        still.uvs,
        still.side,
        still.piece,
        still.along,
        still.axis_x,
        still.axis_y,
        still.laid,
        still.lacks,
        corner.colour,
    );
}

// As `pointed`, where the piece is.
@vertex
fn broken_pointed(
    in: Vertex,
    place: Place,
    corner: Broken,
    @builtin(instance_index) index: u32,
) -> Pointed {
    let point = vec4(in.position, 1.0);
    let still = vec3(dot(place.x, point), dot(place.y, point), dot(place.z, point));
    let world = still + gone(place, corner.middle);
    return Pointed(
        frame.view_projection * vec4(world, 1.0),
        in.uvs,
        index,
        lacking(corner_colours, index, in.index),
        in.index,
    );
}

fn broken_surface(in: Point, colour: vec4<f32>, front: bool) -> Surface {
    let seen = seen_at(in, front);
    var skin = own_skin(in, seen);
    skin.color = mix(skin.color, colour.rgb, frame.up.w);
    return surface_of(in, seen, skin);
}

@fragment
fn broken_solid(
    in: Point,
    @location(11) @interpolate(flat) colour: vec4<f32>,
    @builtin(front_facing) front: bool,
) -> @location(0) vec4<f32> {
    return solid_light(broken_surface(in, colour, front));
}

@fragment
fn broken_cutout(
    in: Point,
    @location(11) @interpolate(flat) colour: vec4<f32>,
    @builtin(front_facing) front: bool,
) -> Covered {
    return cutout_light(broken_surface(in, colour, front));
}

@fragment
fn broken_dimmed(
    in: Point,
    @location(11) @interpolate(flat) colour: vec4<f32>,
    @builtin(front_facing) front: bool,
) -> @location(0) vec4<f32> {
    return dimming(broken_surface(in, colour, front));
}

@fragment
fn broken_added(
    in: Point,
    @location(11) @interpolate(flat) colour: vec4<f32>,
    @builtin(front_facing) front: bool,
) -> @location(0) vec4<f32> {
    return added_light(broken_surface(in, colour, front));
}

// ---- The cracks ----

@vertex
fn cracked(
    @location(0) position: vec3<f32>,
    @location(12) middle: vec3<f32>,
    place: Place,
) -> @builtin(position) vec4<f32> {
    let point = vec4(position, 1.0);
    let still = vec3(dot(place.x, point), dot(place.y, point), dot(place.z, point));
    let world = still + gone(place, middle);
    return frame.view_projection * vec4(mix(world, frame.eye.xyz, NEARER), 1.0);
}

@fragment
fn crack() -> @location(0) vec4<f32> {
    let share = clamp(1.0 - frame.apart / NO_CRACKS, 0.0, 1.0);
    return vec4(0.012, 0.009, 0.007, CRACK * share * (1.0 - frame.right.w));
}
