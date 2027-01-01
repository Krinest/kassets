//! A closed shape broken into pieces: closed, side by side the whole, each with its envelope and what it
//! touches. What is asked of them is found from their triangles, not from what is said of them.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::time::{Duration, Instant};

use kassets_core::glam::{DVec2, DVec3, Vec3};
use kassets_core::model::Surface;
use kassets_core::solids::{
    Axis, Broken, Budget, Contact, Detail, Form, Open, Outline, PartPiece, Piece, Pieces, Refusal,
    Solid, cuboid, extruded, ring, skin, turned,
};
use sha2::{Digest, Sha256};

/// The mark of the faces inside.
const INSIDE: u32 = 7;

type Place = [u32; 3];

fn name(place: Vec3) -> Place {
    place.to_array().map(f32::to_bits)
}

fn seen(solid: &Solid) -> Surface {
    solid.surface(None, &mut Budget::default()).unwrap()
}

/// The faces inside a piece, in the order of what it says of them.
fn inside(piece: &Piece) -> Surface {
    let surfaces = piece.shape.surfaces(|_| None, &mut Budget::default());
    let of_mark = surfaces.unwrap().into_iter();
    let mut of_mark = of_mark.filter(|&(mark, _)| mark == INSIDE);
    of_mark
        .next()
        .map(|(_, surface)| surface)
        .unwrap_or_default()
}

fn broken(solid: &Solid, pieces: impl Into<Pieces>, seed: u64) -> Broken {
    let pieces = pieces.into();
    let broken = solid.broken(pieces, seed, INSIDE, &mut Budget::default());
    broken.unwrap_or_else(|refusal| panic!("{pieces:?} {seed}: {refusal}"))
}

fn triangles(surface: &Surface) -> impl Iterator<Item = [Vec3; 3]> + '_ {
    let triangles = surface.triangles.iter();
    triangles.map(|triangle| triangle.map(|index| surface.positions[index as usize]))
}

fn area(triangles: impl Iterator<Item = [Vec3; 3]>) -> f64 {
    let of_one = |triangle: [Vec3; 3]| {
        let [a, b, c] = triangle.map(|place| place.as_dvec3());
        (b - a).cross(c - a).length() / 2.0
    };
    triangles.map(of_one).sum()
}

/// The volume and its middle.
fn volume(surface: &Surface) -> (f64, DVec3) {
    let (mut volume, mut middle) = (0.0, DVec3::ZERO);
    for triangle in triangles(surface) {
        let [a, b, c] = triangle.map(|place| place.as_dvec3());
        let one = a.dot(b.cross(c)) / 6.0;
        volume += one;
        middle += (a + b + c) / 4.0 * one;
    }
    (volume, middle / volume)
}

/// The sides that no triangle goes along the other way.
fn open_sides(surface: &Surface) -> usize {
    let mut ways: HashMap<(Place, Place), i32> = HashMap::new();
    for triangle in triangles(surface) {
        let [a, b, c] = triangle.map(name);
        for (p, q) in [(a, b), (b, c), (c, a)] {
            *ways.entry((p, q)).or_default() += 1;
            *ways.entry((q, p)).or_default() -= 1;
        }
    }
    ways.into_values().filter(|&more| more > 0).count()
}

fn outline(points: &[[f64; 2]]) -> Vec<[f64; 3]> {
    points.iter().map(|&[x, z]| [x, 0.0, z]).collect()
}

fn slab(points: &[[f64; 2]], holes: &[Vec<[f64; 3]>], height: f64) -> Solid {
    let budget = &mut Budget::default();
    extruded(&outline(points), holes, height, 0.0, Detail::Fine, budget).unwrap()
}

fn wall() -> Solid {
    cuboid([4.0, 3.0, 0.2], 0.0, Detail::Fine, &mut Budget::default()).unwrap()
}

/// 4 m wide, 3 m deep and 0.2 m thick, lying down, with a hole from 1.4 to 2.6 m and from 1 to 2 m.
fn wall_with_a_window() -> Solid {
    let hole = outline(&[[1.4, 1.0], [2.6, 1.0], [2.6, 2.0], [1.4, 2.0]]);
    slab(
        &[[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]],
        &[hole],
        0.2,
    )
}

fn corner_wall() -> Solid {
    let points = [
        [0.0, 0.0],
        [2.0, 0.0],
        [2.0, 0.3],
        [0.3, 0.3],
        [0.3, 1.5],
        [0.0, 1.5],
    ];
    slab(&points, &[], 1.0)
}

fn pipe() -> Solid {
    tube(0.5, 0.4)
}

/// 1 m high, and as wide as these outside and inside.
fn tube(wide: f64, within: f64) -> Solid {
    let circle = |width: f64| ring(width, width, 0.0, Outline::default(), Detail::Light).unwrap();
    let budget = &mut Budget::default();
    extruded(
        &circle(wide),
        &[circle(within)],
        1.0,
        0.0,
        Detail::Light,
        budget,
    )
    .unwrap()
}

/// 0.7 m wide and 1.6 m high, with a square hole of 0.4 m all along.
fn chimney() -> Solid {
    let square = |half: f64| [[-half, -half], [half, -half], [half, half], [-half, half]];
    slab(&square(0.35), &[outline(&square(0.2))], 1.6)
}

/// A round box with nothing in it: 1 m wide and high, 0.2 m thick.
fn hollow() -> Solid {
    let line = [
        [0.0, -0.5, 0.0],
        [0.5, -0.5, 0.0],
        [0.5, 0.5, 0.0],
        [0.0, 0.5, 0.0],
        [0.0, 0.3, 0.0],
        [0.3, 0.3, 0.0],
        [0.3, -0.3, 0.0],
        [0.0, -0.3, 0.0],
        [0.0, -0.5, 0.0],
    ];
    turned(&line, Some(16.0), Detail::Light, &mut Budget::default()).unwrap()
}

fn each() -> Vec<(&'static str, Solid, f64)> {
    let round = cuboid([0.6, 0.4, 0.5], 0.05, Detail::Light, &mut Budget::default());
    let place = wall().turned(Axis::Y, 30.0).unwrap();
    let place = place.mirrored(Axis::X).moved([12.0, 1.5, -7.0]).unwrap();
    vec![
        ("wall", wall(), 0.4),
        ("wall elsewhere", place, 0.4),
        ("wall with a window", wall_with_a_window(), 0.3),
        ("corner", corner_wall(), 0.25),
        ("pipe", pipe(), 0.2),
        ("round box", round.unwrap(), 0.15),
        ("hollow", hollow(), 0.25),
        ("hollow, whole", hollow(), 3.0),
    ]
}

/// For each contact, the triangles that a piece has there.
fn at_contacts(piece: &Piece) -> HashMap<u32, Vec<[Vec3; 3]>> {
    let surface = inside(piece);
    assert_eq!(surface.triangles.len(), piece.contacts.len());
    let mut found: HashMap<u32, Vec<[Vec3; 3]>> = HashMap::new();
    for (triangle, contact) in triangles(&surface).zip(&piece.contacts) {
        if let Some(contact) = contact {
            found.entry(*contact).or_default().push(triangle);
        }
    }
    found
}

#[test]
fn a_wall_is_broken_into_closed_pieces() {
    let wall = wall();
    let start = Instant::now();
    let Broken { pieces, contacts } = broken(&wall, 0.25, 1);
    let took = start.elapsed();
    let count: usize = pieces.iter().map(|it| it.shape.triangle_count()).sum();
    let each = count as f64 / pieces.len() as f64;
    let envelopes = pieces.iter().map(|it| it.envelope.triangles.len());
    let around = envelopes.sum::<usize>() as f64 / pieces.len() as f64;
    println!(
        "{} pieces, {} contacts, {each:.1} triangles a piece and {around:.1} for its envelope, in {took:?}",
        pieces.len(),
        contacts.len()
    );
    // 16 by 12 squares, and each cell of a box is in one bit.
    assert_eq!(pieces.len(), 192);
    for (index, piece) in pieces.iter().enumerate() {
        let surface = seen(&piece.shape);
        assert_eq!(open_sides(&surface), 0, "{index}");
        assert!(volume(&surface).0 > 0.0, "{index}");
        let marks: HashSet<u32> = piece.shape.marks().into_iter().collect();
        assert_eq!(marks, HashSet::from([0, INSIDE]), "{index}");
    }
}

#[test]
fn the_pieces_make_the_whole_volume() {
    for (what, solid, size) in each() {
        let whole = seen(&solid);
        // Places are kept to the micrometre.
        let near = 2e-5 * area(triangles(&whole));
        for seed in 0..4 {
            let mut sum = 0.0;
            for (index, piece) in broken(&solid, size, seed).pieces.iter().enumerate() {
                let surface = seen(&piece.shape);
                assert_eq!(open_sides(&surface), 0, "{what} {seed} {index}");
                let (its, middle) = volume(&surface);
                let off = 2e-5 * area(triangles(&surface));
                assert!((its - piece.volume).abs() < off, "{what} {seed} {index}");
                // A crumb is as small as the last bits of its places.
                if its > 1e-3 {
                    let centre = DVec3::from_array(piece.centre);
                    assert!(centre.distance(middle) < 1e-3, "{what} {seed} {index}");
                }
                sum += its;
            }
            let all = volume(&whole).0;
            assert!((sum - all).abs() < near, "{what} {seed}: {sum} of {all}");
        }
    }
}

#[test]
fn a_wall_with_a_window_is_broken_around_it() {
    let wall = wall_with_a_window();
    let whole = seen(&wall);
    for seed in 0..4 {
        let broken = broken(&wall, 0.3, seed);
        let mut outside = 0.0;
        for piece in &broken.pieces {
            let surface = seen(&piece.shape);
            assert_eq!(open_sides(&surface), 0);
            for place in &surface.positions {
                let is_in = place.x > 1.4001 && place.x < 2.5999;
                let is_in = is_in && place.z > 1.0001 && place.z < 1.9999;
                assert!(!is_in, "{seed}: {place} is in the window");
            }
            outside += area(triangles(&surface)) - area(triangles(&inside(piece)));
        }
        // The sides of the window are outside, as they were.
        let all = area(triangles(&whole));
        assert!((outside - all).abs() < 1e-3, "{seed}: {outside} of {all}");
    }
}

#[test]
fn a_cell_in_two_bits_makes_two_pieces() {
    // A U in two cells, one over the other: the upper one has the ends of both arms.
    let points = [
        [0.0, 0.0],
        [1.0, 0.0],
        [1.0, 2.0],
        [0.8, 2.0],
        [0.8, 0.2],
        [0.2, 0.2],
        [0.2, 2.0],
        [0.0, 2.0],
    ];
    let shape = slab(&points, &[], 0.2);
    let in_three = (0..8).filter(|&seed| {
        let Broken { pieces, contacts } = broken(&shape, 1.0, seed);
        for piece in &pieces {
            assert_eq!(open_sides(&seen(&piece.shape)), 0, "{seed}");
        }
        let touch: Vec<[u32; 2]> = contacts.iter().map(|contact| contact.pieces).collect();
        pieces.len() == 3 && touch == [[0, 1], [0, 2]]
    });
    assert!(in_three.count() > 0);
}

/// Pieces that are none of them a crumb, by six numbers of chance, and are still pieces: closed, the whole
/// side by side, and each contact on both its pieces.
fn no_splinter(solid: &Solid, asked: impl Into<Pieces> + Copy) {
    let whole = seen(solid);
    let near = 2e-5 * area(triangles(&whole));
    let all = volume(&whole).0;
    for seed in 0..6 {
        let Broken { pieces, contacts } = broken(solid, asked, seed);
        let volumes: Vec<f64> = pieces
            .iter()
            .enumerate()
            .map(|(index, piece)| {
                let surface = seen(&piece.shape);
                assert_eq!(open_sides(&surface), 0, "{seed} {index}");
                volume(&surface).0
            })
            .collect();
        let sum: f64 = volumes.iter().sum();
        assert!((sum - all).abs() < near, "{seed}: {sum} of {all}");
        // 1/20 of what a cell holds. There are a few more cells than pieces, or a few less.
        let least = volumes.iter().copied().fold(f64::INFINITY, f64::min);
        let mean = all / pieces.len() as f64;
        assert!(least > mean / 25.0, "{seed}: {least} for a mean of {mean}");

        let there: Vec<_> = pieces.iter().map(at_contacts).collect();
        for (index, contact) in (0_u32..).zip(&contacts) {
            let [one, other] = contact.pieces;
            assert!(one < other, "{seed} {index}");
            for piece in [one, other] {
                let drawn = &there[piece as usize][&index];
                let its = area(drawn.iter().copied());
                assert!((its - contact.area).abs() < 1e-5, "{seed} {index}: {its}");
            }
        }
        let said: usize = there.iter().map(HashMap::len).sum();
        assert_eq!(said, 2 * contacts.len(), "{seed}");
    }
}

#[test]
fn a_chimney_has_no_splinter() {
    no_splinter(&chimney(), 0.2);
    no_splinter(&chimney(), splinters(0.2));
}

#[test]
fn an_l_has_no_splinter() {
    no_splinter(&corner_wall(), 0.2);
    no_splinter(&corner_wall(), splinters(0.2));
}

#[test]
fn a_pipe_has_no_splinter() {
    no_splinter(&tube(1.0, 0.8), 0.2);
    // At 0.2 m, no cell of it has a crumb.
    no_splinter(&tube(1.0, 0.8), splinters(0.1));
}

#[test]
fn a_wall_with_a_window_has_no_splinter() {
    no_splinter(&wall_with_a_window(), 0.25);
    no_splinter(&wall_with_a_window(), splinters(0.25));
}

/// What is small is told from what the cells hold, not from their squares: no bit of this pipe has a
/// twentieth of a square.
#[test]
fn a_thin_pipe_is_still_broken() {
    let pipe = tube(1.0, 0.99);
    no_splinter(&pipe, 0.2);
    no_splinter(&pipe, splinters(0.1));
    let count = broken(&pipe, 0.2, 1).pieces.len();
    assert!(count > 60, "{count}");
}

/// A bit and its neighbour are one piece, not two that are drawn together: where they met, an edge of the
/// shape has no point left.
#[test]
fn a_joined_bit_leaves_no_point_behind() {
    let is = |a: f32, b: f32| (a.abs() - b).abs() < 1e-5;
    // Along the edges of the hole of the chimney, their ends left out.
    let is_on_edge = |place: &Vec3| {
        let (wide, deep) = (is(place.x, 0.2), is(place.z, 0.2));
        let is_beside = place.x.abs() < 0.2001 && place.z.abs() < 0.2001;
        let is_end = is(place.y, 0.0) || is(place.y, 1.6);
        is_beside && [wide, deep, is_end].into_iter().filter(|&it| it).count() == 2
    };
    for seed in 0..6 {
        let mut pieces_at: HashMap<Place, usize> = HashMap::new();
        for piece in broken(&chimney(), 0.2, seed).pieces {
            let places = seen(&piece.shape).positions.into_iter();
            let places: HashSet<Place> = places.filter(is_on_edge).map(name).collect();
            for place in places {
                *pieces_at.entry(place).or_default() += 1;
            }
        }
        assert!(!pieces_at.is_empty());
        assert!(pieces_at.values().all(|&count| count > 1), "{seed}");
    }
}

/// No bit of a box is small, so nothing is joined in it.
#[test]
fn a_box_has_a_piece_for_each_square() {
    let block = cuboid([1.0; 3], 0.0, Detail::Fine, &mut Budget::default()).unwrap();
    for (solid, size, count) in [(wall(), 0.25, 192), (wall(), 0.4, 80), (block, 0.25, 64)] {
        for seed in 0..6 {
            assert_eq!(
                broken(&solid, size, seed).pieces.len(),
                count,
                "{size} {seed}"
            );
        }
    }
}

#[test]
fn two_neighbours_have_the_same_points_along_their_contact() {
    for (what, solid, size) in each() {
        let Broken { pieces, contacts } = broken(&solid, size, 3);
        let there: Vec<_> = pieces.iter().map(at_contacts).collect();
        // The same triangle, whichever of its corners is the first.
        let named = |[a, b, c]: [Vec3; 3]| {
            let [a, b, c] = [a, b, c].map(name);
            [[a, b, c], [b, c, a], [c, a, b]].into_iter().min().unwrap()
        };
        for (index, contact) in (0_u32..).zip(&contacts) {
            let [one, other] = contact.pieces.map(|piece| &there[piece as usize][&index]);
            let one: HashSet<_> = one.iter().map(|&it| named(it)).collect();
            let back: HashSet<_> = other.iter().map(|&[a, b, c]| named([a, c, b])).collect();
            assert_eq!(one, back, "{what} {index}");
        }
        // And no other piece has any of it.
        let said: usize = there.iter().map(HashMap::len).sum();
        assert_eq!(said, 2 * contacts.len(), "{what}");
    }
}

#[test]
fn the_area_between_two_pieces_is_that_of_their_contact() {
    for (what, solid, size) in each() {
        let Broken { pieces, contacts } = broken(&solid, size, 5);
        for (number, piece) in (0_u32..).zip(&pieces) {
            for (index, drawn) in at_contacts(piece) {
                let what = format!("{what} {number} {index}");
                let contact = &contacts[index as usize];
                assert!(contact.pieces.contains(&number), "{what}");
                let its = area(drawn.iter().copied());
                assert!((its - contact.area).abs() < 1e-5, "{what}: {its}");
                let way = DVec3::from_array(contact.way);
                assert!((way.length() - 1.0).abs() < 1e-9, "{what}");
                // Out of the first piece, and into the second.
                let is_first = contact.pieces[0] == number;
                let way = if is_first { way } else { -way };
                let centre = DVec3::from_array(contact.centre);
                let mut out = DVec3::ZERO;
                for [a, b, c] in drawn.iter().map(|it| it.map(|place| place.as_dvec3())) {
                    out += (b - a).cross(c - a) / 2.0;
                    assert!((a - centre).dot(way).abs() < 5e-5, "{what}");
                }
                assert!((out.dot(way) - its).abs() < 1e-5, "{what}");
            }
        }
        let all: f64 = pieces.iter().map(|it| area(triangles(&inside(it)))).sum();
        let said: f64 = contacts.iter().map(|contact| 2.0 * contact.area).sum();
        assert!((all - said).abs() < 1e-3, "{what}: {said} of {all}");
    }
}

#[test]
fn the_same_number_breaks_the_same_way() {
    let bytes = |broken: &Broken| -> (Vec<Surface>, Vec<Surface>, Vec<Contact>) {
        let pieces = || broken.pieces.iter();
        (
            pieces().map(|piece| seen(&piece.shape)).collect(),
            pieces().map(|piece| piece.envelope.clone()).collect(),
            broken.contacts.clone(),
        )
    };
    let wall = wall_with_a_window();
    let one = bytes(&broken(&wall, 0.4, 1));
    assert!(one == bytes(&broken(&wall, 0.4, 1)));
    assert!(one != bytes(&broken(&wall, 0.4, 2)));
}

/// A game notes the numbers of the pieces, with what they are made from: that one has to change when they do.
#[test]
fn other_pieces_have_another_number() {
    let mut hash = Sha256::new();
    for (_, solid, size) in each() {
        hash.update(solid.broken_from(size, 1));
        let broken = broken(&solid, size, 1);
        for piece in &broken.pieces {
            for triangle in triangles(&seen(&piece.shape)) {
                for number in triangle.map(name).as_flattened() {
                    hash.update(number.to_le_bytes());
                }
            }
        }
        for contact in &broken.contacts {
            hash.update(contact.pieces.map(u32::to_le_bytes).as_flattened());
        }
    }
    let now: String = hash
        .finalize()
        .iter()
        .map(|it| format!("{it:02x}"))
        .collect();
    assert_eq!(
        now, "b8b0c5b444978fbdc52a40700827683a4441699fd8b134f61259481e97006e6b",
        "the pieces are others: WAY goes up in solids/broken/mod.rs, then this number is written"
    );
}

/// A width that is written, and the same one that is added up: they are one to the micrometre, and a side is
/// cut in one square more.
#[test]
fn a_last_bit_that_breaks_otherwise_changes_the_number() {
    let of_width = |width: f64| {
        let size = [width, 1.0, 0.2];
        cuboid(size, 0.0, Detail::Fine, &mut Budget::default()).unwrap()
    };
    let (written, added) = (of_width(0.15), of_width(0.05 + 2.0 * 0.05));
    assert!(seen(&written) == seen(&added));
    let count = |solid: &Solid| broken(solid, 0.1, 1).pieces.len();
    assert_ne!(count(&written), count(&added));
    assert_ne!(written.broken_from(0.1, 1), added.broken_from(0.1, 1));
    // Turned over twice in a mirror, nothing changes: no zero has a sign.
    let back = written.mirrored(Axis::X).mirrored(Axis::X);
    assert_eq!(back.broken_from(0.1, 1), written.broken_from(0.1, 1));
}

#[test]
fn an_envelope_holds_its_piece() {
    let ways = each().into_iter().flat_map(|(what, solid, size)| {
        [Pieces::from(size), splinters(size)].map(|asked| (what, solid.clone(), asked))
    });
    for (what, solid, asked) in ways {
        for (index, piece) in broken(&solid, asked, 2).pieces.iter().enumerate() {
            let what = format!("{what} {asked:?} {index}");
            let envelope = &piece.envelope;
            assert_eq!(open_sides(envelope), 0, "{what}");
            let corners: HashSet<Place> = envelope.positions.iter().copied().map(name).collect();
            let surface = seen(&piece.shape);
            let points: HashSet<Place> = surface.positions.iter().copied().map(name).collect();
            assert!(corners.len() <= points.len(), "{what}");
            for [a, b, c] in triangles(envelope).map(|it| it.map(|place| place.as_dvec3())) {
                let out = (b - a).cross(c - a);
                let long = a.distance(b).max(b.distance(c)).max(c.distance(a));
                let places = surface.positions.iter().map(|place| place.as_dvec3());
                let far = places.map(|place| place.distance(a)).fold(0.0, f64::max);
                // The plane of a thin one is no better than the last bits of its corners.
                let most = 2e-5 + 2e-6 * far * long / out.length();
                let out = out.normalize_or_zero();
                for place in &surface.positions {
                    let off = (place.as_dvec3() - a).dot(out);
                    assert!(off < most, "{what}: {place} is {off} out");
                }
            }
        }
    }
}

#[test]
fn a_piece_is_outlined_where_its_faces_meet() {
    let slab = cuboid([2.0, 1.5, 0.2], 0.0, Detail::Fine, &mut Budget::default());
    // One piece in its depth.
    for piece in broken(&slab.unwrap(), 0.5, 1).pieces {
        let piece = PartPiece::from(piece);
        let lines = piece.outline(INSIDE);
        // The sides that are inside of a flat face are left out.
        let all = piece.triangle_count() * 3 / 2;
        assert!((6..all).contains(&lines.len()), "{} of {all}", lines.len());
        // The lines go all around: none ends alone.
        let mut ends: HashMap<Place, usize> = HashMap::new();
        for end in lines.iter().flatten() {
            *ends.entry(name(*end)).or_default() += 1;
        }
        assert!(ends.values().all(|count| *count >= 2), "{ends:?}");
        assert!(piece.envelope_outline().len() >= 6);
        let size = piece.size();
        assert!((size.z - 0.2).abs() < 1e-3 && size.x < 2.0, "{size}");
    }
}

#[test]
fn a_shape_that_is_not_closed_is_not_broken() {
    let square = |y: f64| vec![[0.0, y, 0.0], [0.0, y, 1.0], [1.0, y, 1.0], [1.0, y, 0.0]];
    let rings = [square(0.0), square(1.0)];
    let open = skin(&rings, Open::End, &mut Budget::default()).unwrap();
    let refusal = open.broken(0.5, 1, INSIDE, &mut Budget::default());
    let refusal = refusal.unwrap_err();
    assert!(refusal.what.contains("not closed"), "{refusal}");
    assert!(!refusal.over_budget);
    // Closed, it is.
    let closed = skin(&rings, Open::None, &mut Budget::default()).unwrap();
    assert_eq!(broken(&closed, 0.5, 1).pieces.len(), 8);
}

#[test]
fn too_many_pieces_are_refused_before_they_are_made() {
    let wall = wall();
    let start = Instant::now();
    let mut budget = Budget::default();
    let refusal = wall.broken(0.01, 1, INSIDE, &mut budget).unwrap_err();
    assert!(refusal.what.contains("2,400,000"), "{refusal}");
    assert!(refusal.what.contains("2,000 are made at most"), "{refusal}");
    assert_eq!(budget, Budget::default(), "nothing is taken");
    assert!(start.elapsed().as_millis() < 100, "{:?}", start.elapsed());

    let mut budget = Budget {
        triangles: 100,
        ..Budget::default()
    };
    let refusal = wall.broken(0.25, 1, INSIDE, &mut budget).unwrap_err();
    assert!(refusal.over_budget, "{refusal}");

    for size in [0.0, -1.0, f64::NAN, 1e-4] {
        let refusal = wall.broken(size, 1, INSIDE, &mut Budget::default());
        let refusal = refusal.unwrap_err();
        assert!(refusal.what.contains("the size of the pieces"), "{refusal}");
    }
}

#[test]
fn a_flat_face_keeps_few_triangles() {
    let count = |solid: &Solid| -> usize {
        let pieces = broken(solid, 0.25, 1).pieces;
        for (index, piece) in pieces.iter().enumerate() {
            // What a piece of a box has of its front is one polygon without a hollow.
            let surface = seen(&piece.shape);
            let on_front = |triangle: &[Vec3; 3]| triangle.iter().all(|place| place.z == 0.1);
            let front: Vec<_> = triangles(&surface).filter(on_front).collect();
            let points: HashSet<Place> = front.iter().flatten().copied().map(name).collect();
            assert_eq!(front.len(), points.len().saturating_sub(2), "{index}");
        }
        let all: usize = pieces.iter().map(|it| it.shape.triangle_count()).sum();
        assert!(all < 30 * pieces.len(), "{all} for {}", pieces.len());
        all
    };
    let whole = count(&wall());
    // The points inside a flat face are left out, whatever made them.
    let divided = wall().divided(0.5, &mut Budget::default()).unwrap();
    assert_eq!(count(&divided), whole);
}

#[test]
fn the_cracks_are_where_a_contact_meets_the_outside() {
    let Broken { pieces, contacts } = broken(&wall(), 0.25, 1);
    let points = |piece: u32| -> HashSet<Place> {
        let surface = seen(&pieces[piece as usize].shape);
        surface.positions.into_iter().map(name).collect()
    };
    let is_on = |places: &[Vec3], z: f32| places.iter().all(|place| place.z == z);
    let mut through = 0;
    for (index, contact) in (0_u32..).zip(&contacts) {
        let [one, other] = contact.pieces.map(points);
        for ends in &contact.cracks {
            for &end in ends {
                assert!(one.contains(&name(end)) && other.contains(&name(end)));
            }
            // On one face of the wall, the whole of it.
            let sides = [2.0, 1.5, 0.1];
            let on_face = (0..3).any(|axis| {
                [-1.0, 1.0].iter().any(|way| {
                    let side = way * sides[axis];
                    ends.iter().all(|end| end[axis] == side)
                })
            });
            assert!(on_face, "{index}: {ends:?}");
        }
        let there = &at_contacts(&pieces[contact.pieces[0] as usize])[&index];
        let has = |z: f32| {
            let corners = there.iter().flatten().copied();
            let on: HashSet<Place> = corners.filter(|place| place.z == z).map(name).collect();
            on.len() >= 2
        };
        let cracks = |z: f32| {
            contact
                .cracks
                .iter()
                .filter(move |ends| is_on(&ends[..], z))
        };
        // What it has of the front is one side: a crack, and the only one there.
        for z in [0.1, -0.1] {
            assert_eq!(cracks(z).count(), usize::from(has(z)), "{index}");
        }
        through += usize::from(has(0.1) && has(-0.1));
    }
    assert!(
        through * 2 > contacts.len(),
        "{through} of {}",
        contacts.len()
    );

    // In a thick block, some contacts are deep inside.
    let block = cuboid([1.0; 3], 0.0, Detail::Fine, &mut Budget::default()).unwrap();
    let contacts = broken(&block, 0.25, 1).contacts;
    assert!(contacts.iter().any(|contact| contact.cracks.is_empty()));
    assert!(contacts.iter().any(|contact| !contact.cracks.is_empty()));
}

#[test]
fn the_outside_keeps_its_picture_and_its_light() {
    // Each corner of the shape is drawn in its pieces as it was.
    let drawn = |surface: &Surface| -> HashSet<(Place, Place, [u32; 2])> {
        let corners = surface.positions.iter().enumerate();
        corners
            .map(|(index, &place)| {
                let uv = surface.uv_sets[0][index].to_array().map(f32::to_bits);
                (name(place), name(surface.normals[index]), uv)
            })
            .collect()
    };
    for (what, solid, size) in each() {
        let before = drawn(&seen(&solid));
        let corners: HashSet<Place> = before.iter().map(|corner| corner.0).collect();
        let mut after = HashSet::new();
        for piece in broken(&solid, size, 1).pieces {
            let surfaces = piece.shape.surfaces(|_| None, &mut Budget::default());
            for (mark, surface) in surfaces.unwrap() {
                if mark != INSIDE {
                    after.extend(drawn(&surface));
                }
            }
        }
        // A point in the middle of a flat face, or almost where a crack goes, may be gone.
        let kept = after.iter().filter(|corner| corners.contains(&corner.0));
        let mut count = 0;
        for corner in kept {
            assert!(before.contains(corner), "{what}: {corner:?}");
            count += 1;
        }
        assert!(
            count * 10 >= before.len() * 9,
            "{what}: {count} of {}",
            before.len()
        );
    }
}

#[test]
fn an_outline_of_too_many_points_is_refused_before_it_is_filled() {
    // Two long sides of 6,000 points, one in two of them moved by a micrometre: none is on a line to what a
    // shape is broken by, and the ends are made whatever their number, as they are seen from their middle.
    let side = |z: f64| (0..6_000).map(move |at| (f64::from(at) / 1_000.0, z, f64::from(at % 2)));
    let near = side(0.0).map(|(x, z, off)| [x, 0.0, z - off * 1e-6]);
    let far = side(1.0).map(|(x, z, off)| [x, 0.0, z + off * 1e-6]);
    let mut far: Vec<[f64; 3]> = far.collect();
    far.reverse();
    let outline: Vec<[f64; 3]> = near.chain(far).collect();
    let budget = &mut Budget::default();
    let shape = extruded(&outline, &[], 0.5, 0.0, Detail::Fine, budget).unwrap();
    let refusal = shape.broken(10.0, 1, INSIDE, &mut Budget::default());
    let refusal = refusal.unwrap_err();
    assert!(refusal.what.contains("10,000 points at most"), "{refusal}");
    assert!(!refusal.over_budget);
}

#[test]
fn what_no_other_chance_mends_is_not_tried_again() {
    // A ball in one piece: its envelope has all its corners, whatever the points.
    let line: Vec<[f64; 3]> = (0..=24)
        .map(|step| (f64::from(step) * 7.5 - 90.0).to_radians())
        .map(|angle| [angle.cos().max(0.0), angle.sin(), 0.0])
        .collect();
    let ball = turned(&line, Some(48.0), Detail::Fine, &mut Budget::default()).unwrap();
    let mut budget = Budget::default();
    let refusal = ball.broken(3.0, 1, INSIDE, &mut budget).unwrap_err();
    assert!(refusal.what.contains("corners"), "{refusal}");
    // One trial takes some five times its triangles, and there would be eight.
    let took = Budget::default().triangles - budget.triangles;
    assert!(took < 10 * ball.triangle_count() as u64, "{took}");
}

#[test]
fn a_breaking_that_is_stopped_ends_soon() {
    // 1,728 cells: near the most.
    let block = cuboid([12.0; 3], 0.0, Detail::Fine, &mut Budget::default()).unwrap();
    // The longest that nothing asks whether it goes on.
    let longest = || {
        let (last, longest) = (Cell::new(Instant::now()), Cell::new(Duration::ZERO));
        let look = || {
            let now = Instant::now();
            longest.set(longest.get().max(now - last.replace(now)));
            true
        };
        let whole = block.broken_while(1.0, 1, INSIDE, &mut Budget::default(), &look);
        assert!(whole.is_ok());
        look();
        longest.get()
    };
    // The best of three: a machine that does something else is not what is looked at.
    let least = (0..3).map(|_| longest()).min().unwrap();
    assert!(least < Duration::from_millis(100), "{least:?}");
}

#[test]
fn a_breaking_that_is_stopped_gives_nothing() {
    for (what, solid, size) in each() {
        let asked = Cell::new(0_usize);
        let stopped_after = |most: usize| {
            asked.set(0);
            solid.broken_while(size, 1, INSIDE, &mut Budget::default(), &|| {
                asked.set(asked.get() + 1);
                asked.get() <= most
            })
        };
        assert!(stopped_after(usize::MAX).is_ok(), "{what}");
        let last = asked.get() - 1;
        // At once, all along, and at the last piece.
        for tenth in 0..=10 {
            let refusal = stopped_after(last * tenth / 10).unwrap_err();
            assert_eq!(refusal.what, "it was stopped", "{what}, {tenth}");
            assert!(!refusal.over_budget);
        }
    }
}

/// Splinters as wide as this.
fn splinters(size: f64) -> Pieces {
    let into = Some(Form::Splinters);
    Pieces { size, into }
}

fn in_splinters(solid: &Solid, size: f64, seed: u64) -> Broken {
    broken(solid, splinters(size), seed)
}

fn board(sides: [f64; 3]) -> Solid {
    cuboid(sides, 0.0, Detail::Fine, &mut Budget::default()).unwrap()
}

/// 2 m along X, 20 cm wide and 3 cm thick: at 5 cm, five rows of four splinters.
fn plank() -> Solid {
    board([2.0, 0.2, 0.03])
}

/// Whether each piece is more than twice as long along an axis as along the two others.
fn is_along(broken: &Broken, axis: usize) -> bool {
    broken.pieces.iter().all(|piece| {
        let size = PartPiece::from(piece.clone()).size();
        let mut others = (0..3).filter(|&other| other != axis);
        others.all(|other| size[axis] > 2.0 * size[other])
    })
}

#[test]
fn a_plank_breaks_along_its_grain() {
    let plank = plank();
    let all = volume(&seen(&plank)).0;
    for seed in 0..8 {
        let broken = in_splinters(&plank, 0.05, seed);
        assert_eq!(broken.pieces.len(), 20, "{seed}");
        assert!(is_along(&broken, 0), "{seed}");
        let mut sum = 0.0;
        for (index, piece) in broken.pieces.iter().enumerate() {
            let surface = seen(&piece.shape);
            assert_eq!(open_sides(&surface), 0, "{seed} {index}");
            sum += volume(&surface).0;
        }
        assert!((sum - all).abs() < 1e-5, "{seed}: {sum} of {all}");
        // The way of a contact is across it, and no more from the middle of a splinter to that of the next.
        let first = |contact: &Contact| at_contacts(&broken.pieces[contact.pieces[0] as usize]);
        for (index, contact) in (0_u32..).zip(&broken.contacts) {
            let way = DVec3::from_array(contact.way);
            let mut out = DVec3::ZERO;
            for [a, b, c] in &first(contact)[&index] {
                let [a, b, c] = [a, b, c].map(|place| place.as_dvec3());
                out += (b - a).cross(c - a) / 2.0;
            }
            assert!((out.dot(way) - contact.area).abs() < 1e-5, "{seed} {index}");
        }
    }
    // In lumps, the same size gives squares.
    let lumps = broken(&plank, 0.05, 1);
    assert_eq!(lumps.pieces.len(), 160);
    assert!(!is_along(&lumps, 0));
}

/// The planes between splinters are not half way as those between lumps: all that is closed breaks by them too.
#[test]
fn any_shape_breaks_into_splinters() {
    for (what, solid, size) in each() {
        let whole = seen(&solid);
        let near = 2e-5 * area(triangles(&whole));
        for seed in 0..4 {
            let mut sum = 0.0;
            for (index, piece) in in_splinters(&solid, size, seed).pieces.iter().enumerate() {
                let surface = seen(&piece.shape);
                assert_eq!(open_sides(&surface), 0, "{what} {seed} {index}");
                sum += volume(&surface).0;
            }
            let all = volume(&whole).0;
            assert!((sum - all).abs() < near, "{what} {seed}: {sum} of {all}");
        }
    }
}

#[test]
fn the_ends_of_splinters_are_not_in_one_plane() {
    for seed in 0..12 {
        let Broken { pieces, contacts } = in_splinters(&plank(), 0.05, seed);
        assert_eq!(pieces.len(), 20, "{seed}");
        let column = |piece: u32| piece % 5;
        let row = |piece: u32| piece / 5;
        // Where the plank opens across, between two columns of splinters.
        for before in 0..4 {
            let open = contacts.iter().filter(|contact| {
                let [one, other] = contact.pieces.map(|piece| column(piece) <= before);
                one != other
            });
            let ends = open.flat_map(|contact| contact.cracks.iter().flatten());
            let ends = ends.map(|end| end.x);
            let around = (f32::INFINITY, f32::NEG_INFINITY);
            let (low, high) = ends.fold(around, |(low, high), x| (low.min(x), high.max(x)));
            // 0.33 m in the middle case. In lumps as wide, it is 0.03 m.
            assert!(high - low > 0.05, "{seed} {before}: {low} to {high}");
        }
        // Between two that follow each other: a saw, straight across, would give 1.
        let ends = contacts.iter().filter(|contact| {
            let [one, other] = contact.pieces.map(row);
            one == other
        });
        let mut lean: Vec<f64> = ends.map(|contact| contact.way[0].abs()).collect();
        lean.sort_by(f64::total_cmp);
        let middle = lean[lean.len() / 2];
        assert!(middle < 0.85, "{seed}: {middle}");
    }
}

/// On a grid, a wide board would open along clear bands across it.
#[test]
fn the_ends_of_splinters_are_not_in_rows() {
    // 38 columns of five splinters, each in a square 0.4 m long.
    let board = board([2.0, 1.9, 0.03]);
    for seed in 0..10 {
        let Broken { pieces, contacts } = in_splinters(&board, 0.05, seed);
        assert_eq!(pieces.len(), 190, "{seed}");
        // Where each splinter ends and the next one of its column starts, as a way around a circle that a square goes
        // round once: the mean way is of length 1 when all are at one place of their square, and near 0 when they are
        // anywhere.
        let (mut sum, mut count) = (DVec2::ZERO, 0.0);
        for contact in &contacts {
            let [one, other] = contact.pieces.map(|piece| piece / 5);
            if one == other {
                sum += DVec2::from_angle(TAU * contact.centre[0] / 0.4);
                count += 1.0;
            }
        }
        // 0.28 at the most, and 0.69 at the least when all the columns start together.
        let together = sum.length() / count;
        assert!(together < 0.5, "{seed}: {together}");
    }
}

#[test]
fn a_turned_plank_has_the_same_splinters() {
    let plank = plank();
    let turned = plank.turned(Axis::Y, 37.0).unwrap();
    let placed = turned.turned(Axis::Z, 37.0).unwrap();
    let placed = placed.moved([3.0, 1.0, -2.0]).unwrap();
    let mirrored = placed.mirrored(Axis::X);
    let before = in_splinters(&plank, 0.05, 1);
    for (what, solid) in [
        ("turned", turned),
        ("placed", placed),
        ("mirrored", mirrored),
    ] {
        let after = in_splinters(&solid, 0.05, 1);
        assert_eq!(after.pieces.len(), before.pieces.len(), "{what}");
        for (one, other) in before.pieces.iter().zip(&after.pieces) {
            assert_eq!(one.volume.to_bits(), other.volume.to_bits(), "{what}");
        }
        // As far from each other as they were.
        let far = |broken: &Broken| -> Vec<f64> {
            let centres = broken.pieces.iter().map(|piece| piece.centre);
            let centres: Vec<DVec3> = centres.map(DVec3::from_array).collect();
            let sides = centres.windows(2);
            sides.map(|both| both[0].distance(both[1])).collect()
        };
        for (one, other) in far(&before).into_iter().zip(far(&after)) {
            assert!((one - other).abs() < 1e-9, "{what}: {one} and {other}");
        }
        let areas = |broken: &Broken| -> Vec<([u32; 2], u64)> {
            let contacts = broken.contacts.iter();
            let said = contacts.map(|contact| (contact.pieces, contact.area.to_bits()));
            said.collect()
        };
        assert_eq!(areas(&before), areas(&after), "{what}");
    }
}

#[test]
fn the_longest_side_is_the_grain_and_a_tie_is_x() {
    for (what, sides, size, axis) in [
        ("a post along Y", [0.12, 1.2, 0.12], 0.04, 1),
        ("a square panel", [1.0, 0.05, 1.0], 0.05, 0),
        ("a thousandth longer", [1.0, 0.05, 1.001], 0.05, 0),
        ("a fiftieth longer", [1.0, 0.05, 1.02], 0.05, 2),
        ("a panel that stands", [0.05, 1.0, 1.0], 0.05, 1),
    ] {
        for seed in 0..4 {
            let broken = in_splinters(&board(sides), size, seed);
            assert!(is_along(&broken, axis), "{what} {seed}");
        }
    }
}

#[test]
fn a_cut_and_a_warp_have_the_grain_of_what_they_leave() {
    let budget = &mut Budget::default();
    let is_so = |solid: &Solid, size: f64, axis: usize| {
        (0..4).all(|seed| is_along(&in_splinters(solid, size, seed), axis))
    };
    let mut cut = |x: f64| {
        let left = plank().cut([x, 0.0, 0.0], [1.0, 0.0, 0.0], 0, budget);
        left.unwrap().unwrap()
    };
    // 1 m of it, then 10 cm, which is less than its width.
    assert!(is_so(&cut(0.0), 0.05, 0));
    assert!(is_so(&cut(-0.9), 0.03, 1));

    // It stands, then is made wider: its points are along Y from there on.
    let standing = plank().turned(Axis::Z, 90.0).unwrap();
    let widen = |[x, y, z]: [f64; 3]| Ok::<_, Refusal>([1.5 * x, y, z]);
    let wider = standing.warped(&mut Budget::default(), widen).unwrap();
    assert!(is_so(&wider, 0.05, 1));
}

#[test]
fn what_it_breaks_into_changes_what_it_was_made_from() {
    let plank = plank();
    let lumps = plank.broken_from(0.05, 1);
    let into_nothing = Pieces {
        size: 0.05,
        into: None,
    };
    assert_eq!(plank.broken_from(into_nothing, 1), lumps);
    let wood = plank.broken_from(splinters(0.05), 1);
    assert_eq!(plank.broken_from(splinters(0.05), 1), wood);
    let numbers = HashSet::from([
        lumps,
        wood,
        plank.broken_from(splinters(0.04), 1),
        plank.broken_from(splinters(0.05), 2),
    ]);
    assert_eq!(numbers.len(), 4);
}

/// The same as `other_pieces_have_another_number`, for splinters: how much a length counts along the grain is told
/// from their pieces.
#[test]
fn other_splinters_have_another_number() {
    let mut hash = Sha256::new();
    for (_, solid, size) in each() {
        hash.update(solid.broken_from(splinters(size), 1));
        let broken = in_splinters(&solid, size, 1);
        for piece in &broken.pieces {
            for place in triangles(&seen(&piece.shape)).flatten() {
                hash.update(name(place).map(u32::to_le_bytes).as_flattened());
            }
        }
        for contact in &broken.contacts {
            hash.update(contact.pieces.map(u32::to_le_bytes).as_flattened());
        }
    }
    let now: String = hash
        .finalize()
        .iter()
        .map(|it| format!("{it:02x}"))
        .collect();
    assert_eq!(
        now, "44471ab55d24f99fb0169d80db00134f81c59cc3c7ebc296ae007d0bec2d53ed",
        "the splinters are others: unless LONG alone changed, the word that broken_from adds for them changes in \
         solids/broken/mod.rs, then this number is written"
    );
}

#[test]
fn a_shape_in_one_splinter_is_known_without_breaking_it() {
    for (sides, size) in [
        ([2.0, 0.2, 0.03], 0.2),
        ([2.0, 0.2, 0.03], 0.1),
        ([2.0, 0.2, 0.03], 0.15),
        ([0.5, 0.05, 0.05], 0.05),
        ([0.7, 0.05, 0.05], 0.05),
    ] {
        let board = board(sides);
        let is_one = in_splinters(&board, size, 1).pieces.len() == 1;
        assert_eq!(
            board.stays_whole(splinters(size)),
            is_one,
            "{sides:?} {size}"
        );
    }
    assert!(plank().stays_whole(splinters(0.2)));
    assert!(!plank().stays_whole(0.2));
}
