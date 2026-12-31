// The pieces that are drawn together: they have one mesh and one material. After `model.wgsl`.

// The rows of `Place`, of each piece. Each instance says which piece it is, as in `depth.wgsl`: those of
// a picture are neither next to each other nor all there.
@group(3) @binding(0) var<storage, read> places: array<array<vec4<f32>, 6>>;

@vertex
fn together(in: Vertex, @location(11) piece: u32) -> Point {
    let rows = places[piece];
    let place = Place(rows[0], rows[1], rows[2], rows[3], rows[4], rows[5]);
    return point_of(in, place, piece, false);
}
