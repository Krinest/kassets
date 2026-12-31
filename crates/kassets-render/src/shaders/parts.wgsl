// Which piece is where: a number for the one under a point, a mark for those that are outlined.
// After `model.wgsl`.

// The samples along a side of the pixel that is asked about. The same as in `parts.rs`.
const FINER: f32 = 5.0;
// A surface that is seen through less than this is not there.
const LEAST: f32 = 0.01;

struct Pointed {
    @builtin(position) clip: vec4<f32>,
    @location(0) uvs: vec4<f32>,
    @location(1) @interpolate(flat) index: u32,
    // See `lacking`.
    @location(2) lacks: vec4<f32>,
    // One of those of the triangle: they are all of one piece.
    @location(3) @interpolate(flat) corner: u32,
}

@vertex
fn pointed(in: Vertex, place: Place, @builtin(instance_index) index: u32) -> Pointed {
    let point = vec4(in.position, 1.0);
    let world = vec3(dot(place.x, point), dot(place.y, point), dot(place.z, point));
    return Pointed(
        frame.view_projection * vec4(world, 1.0),
        in.uvs,
        index,
        lacking(corner_colours, index, in.index),
        in.index,
    );
}

// From 1: 0 is nothing. Then the corner, which says the piece of a part that is broken: see `parts.rs`.
@fragment
fn number_of(in: Pointed) -> @location(0) vec2<u32> {
    // A sample is a part of a pixel of the picture, whose textures are those of a whole one.
    var uvs = coordinates(in.uvs, frame.sharp != 0u);
    uvs.dx *= FINER;
    uvs.dy *= FINER;
    if opacity(uvs, in.lacks) < select(look.cutoff, LEAST, look.cutoff < 0.0) {
        discard;
    }
    return vec2(in.index + 1u, in.corner);
}

// What hides the model and is no part of it.
@fragment
fn nobody() -> @location(0) vec2<u32> {
    return vec2(0u, 0u);
}

struct Marked {
    @location(0) mark: vec4<f32>,
    @builtin(sample_mask) samples: u32,
}

// The constant of the blending says which mark it is. The samples are those of the picture.
@fragment
fn marked(in: Point) -> Marked {
    let there = opacity(coordinates(in.uvs, frame.sharp != 0u), in.lacks);
    var samples = select(0u, 15u, there >= LEAST);
    if look.cutoff >= 0.0 {
        let share = clamp((there - look.cutoff) / max(fwidth(there), 1e-4) + 0.5, 0.0, 1.0);
        samples = (1u << u32(round(share * 4.0))) - 1u;
    }
    if samples == 0u {
        discard;
    }
    return Marked(vec4(1.0), samples);
}

// ---- What is taken for a zone so far ----

// The pixels of a light stripe and of a dark one, together.
const STRIPES: f32 = 14.0;
// What is left of them over the model.
const VEIL: f32 = 0.45;

struct Drafted {
    @invariant @builtin(position) clip: vec4<f32>,
    @location(0) amount: f32,
}

// As `point_of`, to the last bit: it is at the depth of the surface.
@vertex
fn drafted(
    @location(0) position: vec3<f32>,
    place: Place,
    @location(10) amount: f32,
) -> Drafted {
    let point = vec4(position, 1.0);
    let world = vec3(dot(place.x, point), dot(place.y, point), dot(place.z, point));
    return Drafted(frame.view_projection * vec4(world, 1.0), amount);
}

// Both light and dark: it reads on any material.
@fragment
fn draft(in: Drafted) -> @location(0) vec4<f32> {
    let stripe = fract((in.clip.x + in.clip.y) / STRIPES);
    return vec4(vec3(select(0.02, 1.0, stripe >= 0.5)), in.amount * VEIL);
}
