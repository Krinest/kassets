// The pieces that are drawn together: they have one mesh and one material. After `model.wgsl`.

// The rows of `Place`, of each piece. Each instance says which piece it is, as in `depth.wgsl`: those of
// a picture are neither next to each other nor all there.
@group(3) @binding(0) var<storage, read> places: array<array<vec4<f32>, 6>>;
// Of each piece, two words: where the vertices of its shape start among those of the room it shares with
// others, and one for `broken.wgsl`. Then, for some rooms, the piece of each of their vertices.
@group(3) @binding(1) var<storage, read> firsts: array<u32>;

// An instance whose number has it draws pieces of many shapes at once, each the only piece of its shape:
// the rest of the number is where the pieces of the vertices of their room are in `firsts`. The same as in
// `scene.rs`.
const BY_VERTEX: u32 = 0x80000000u;

fn piece_of(number: u32, vertex: u32) -> u32 {
    if number < BY_VERTEX {
        return number;
    }
    return firsts[number - BY_VERTEX + vertex];
}

@vertex
fn together(in: Vertex, @location(11) number: u32) -> Point {
    let piece = piece_of(number, in.index);
    let rows = places[piece];
    let place = Place(rows[0], rows[1], rows[2], rows[3], rows[4], rows[5]);
    var own = in;
    own.index = in.index - firsts[piece * 2u];
    return point_of(own, place, piece, false);
}
