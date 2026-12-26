//! A shape cut by a plane: closed, as much on both sides as the whole, with a face of its own material
//! where it is cut, and its picture where it was.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use kassets_core::glam::{DVec3, Vec2, Vec3};
use kassets_core::model::Surface;
use kassets_core::solids::{
    Axis, Bar, Budget, Detail, Open, Outline, Refusal, Solid, cuboid, extruded, ring, skin, swept,
    turned,
};

fn seen(solid: &Solid) -> Surface {
    solid.surface(None, &mut Budget::default()).unwrap()
}

fn cut(solid: &Solid, point: [f64; 3], way: [f64; 3]) -> Option<Solid> {
    let cut = solid.cut(point, way, 0, &mut Budget::default());
    cut.unwrap_or_else(|refusal| panic!("{point:?} {way:?}: {refusal}"))
}

fn warped(solid: &Solid, function: impl Fn([f64; 3]) -> [f64; 3]) -> Solid {
    let function = |place| Ok::<_, Refusal>(function(place));
    solid.warped(&mut Budget::default(), function).unwrap()
}

fn corners(surface: &Surface) -> impl Iterator<Item = [usize; 3]> + '_ {
    let triangles = surface.triangles.iter();
    triangles.map(|triangle| triangle.map(|index| index as usize))
}

fn volume(surface: &Surface) -> f64 {
    let of_one = |triangle: [usize; 3]| {
        let [a, b, c] = triangle.map(|index| surface.positions[index].as_dvec3());
        a.dot(b.cross(c)) / 6.0
    };
    corners(surface).map(of_one).sum()
}

/// The sides that no triangle goes along the other way.
fn holes(surface: &Surface) -> usize {
    let name = |index: usize| surface.positions[index].to_array().map(f32::to_bits);
    let mut ways: HashMap<_, i32> = HashMap::new();
    for triangle in corners(surface) {
        for side in 0..3 {
            let (p, q) = (name(triangle[side]), name(triangle[(side + 1) % 3]));
            *ways.entry((p, q)).or_default() += 1;
            *ways.entry((q, p)).or_default() -= 1;
        }
    }
    ways.values().filter(|&&more| more > 0).count()
}

/// Closed, every normal on the side its triangles show, and no triangle that nobody sees.
fn check(name: &str, surface: &Surface) {
    assert!(!surface.triangles.is_empty(), "{name}");
    assert_eq!(holes(surface), 0, "{name}");
    let count = surface.positions.len();
    assert_eq!(surface.normals.len(), count, "{name}");
    assert_eq!(surface.uv_sets[0].len(), count, "{name}");
    assert!(surface.positions.iter().all(|p| p.is_finite()), "{name}");
    assert!(surface.uv_sets[0].iter().all(|uv| uv.is_finite()), "{name}");
    for normal in &surface.normals {
        assert!((normal.length() - 1.0).abs() < 1e-4, "{name}: {normal}");
    }
    for triangle in corners(surface) {
        let [a, b, c] = triangle.map(|index| surface.positions[index]);
        let out = (b - a).cross(c - a);
        assert!(out.length() > 1e-12, "{name}: a sliver {a} {b} {c}");
        if out.length() < 1e-9 {
            continue;
        }
        for index in triangle {
            let normal = surface.normals[index];
            assert!(out.normalize().dot(normal) > 0.0, "{name}: {a} {b} {c}");
        }
    }
}

const BEND: Bar = Bar {
    line: &[
        [0.0, 0.0, 0.0, 0.0],
        [0.2, 0.0, 0.0, 0.05],
        [0.2, 0.3, 0.0, 0.0],
    ],
    side: [0.0, 0.0, 1.0],
    widths: &[0.05, 0.04, 0.03],
    heights: &[0.02],
    round: 0.006,
    ends: 0.004,
};

fn circle(width: f64, detail: Detail) -> Vec<[f64; 3]> {
    ring(width, width, 0.0, Outline::default(), detail).unwrap()
}

/// A pipe along Y, from 0 to its height, 1 cm thick.
fn pipe(detail: Detail) -> Solid {
    let (outer, inner) = (circle(0.1, detail), circle(0.08, detail));
    extruded(&outer, &[inner], 0.5, 0.0, detail, &mut Budget::default()).unwrap()
}

/// Plain shapes, round ones, one with a hole, and their middles.
fn each(detail: Detail) -> Vec<(&'static str, Solid, [f64; 3])> {
    let budget = &mut Budget::default();
    let hub = [
        [0.03, 0.07, 0.0],
        [0.049, 0.07, 0.004],
        [0.052, 0.118, 0.012],
        [0.037, 0.141, 0.006],
        [0.0265, 0.141, 0.0],
    ];
    let pad = [(0.04, 0.0), (0.0, 0.03), (0.01, 0.05), (0.08, 0.06)].map(|(inset, y)| {
        let outline = Outline {
            soft: 4.6,
            ..Outline::default()
        };
        ring(0.4 - 2.0 * inset, 0.3 - 2.0 * inset, y, outline, detail).unwrap()
    });
    vec![
        (
            "sharp box",
            cuboid([0.4, 0.2, 0.3], 0.0, detail, budget),
            [0.0; 3],
        ),
        (
            "box",
            cuboid([0.4, 0.2, 0.3], 0.02, detail, budget),
            [0.0; 3],
        ),
        (
            "turned",
            turned(&hub, None, detail, budget),
            [0.0, 0.1, 0.0],
        ),
        (
            "nut",
            turned(&hub, Some(6.0), detail, budget),
            [0.0, 0.1, 0.0],
        ),
        ("swept", swept(&BEND, detail, budget), [0.2, 0.1, 0.0]),
        ("pipe", Ok(pipe(detail)), [0.0, 0.25, 0.0]),
        ("skin", skin(&pad, Open::None, budget), [0.0, 0.03, 0.0]),
    ]
    .into_iter()
    .map(|(name, made, middle)| (name, made.unwrap(), middle))
    .collect()
}

/// Ways that are along an axis, and some that are not.
const WAYS: [[f64; 3]; 5] = [
    [0.0, 1.0, 0.0],
    [1.0, 0.0, 0.0],
    [0.0, 0.0, -1.0],
    [1.0, 2.0, 0.5],
    [-0.3, 0.2, 0.9],
];

fn moved([x, y, z]: [f64; 3], by: f64, [a, b, c]: [f64; 3]) -> [f64; 3] {
    [x + by * a, y + by * b, z + by * c]
}

#[test]
fn a_cut_shape_is_closed() {
    let bend = |[x, y, z]: [f64; 3]| [x, y + 0.5 * x * x, z];
    let mirroring = |[x, y, z]: [f64; 3]| [-x, y + x * x, z];
    for detail in [Detail::Fine, Detail::Light] {
        for (name, solid, middle) in each(detail) {
            for way in WAYS {
                for by in [0.0, 0.004] {
                    let point = moved(middle, by, way);
                    let name = format!("{name} {detail:?} {way:?} {by}");
                    let half = cut(&solid, point, way).unwrap();
                    check(&name, &seen(&half));
                    // Placed, then cut where it is now.
                    let placed = solid.mirrored(Axis::X).moved([0.1, 0.0, 0.0]).unwrap();
                    let point = moved([0.1 - middle[0], middle[1], middle[2]], by, way);
                    if let Some(half) = cut(&placed, point, way) {
                        check(&format!("{name}, placed"), &seen(&half));
                    }
                    // Cut again across, warped, then cut again.
                    let across = [way[1], -way[0], way[2] * 0.5];
                    let Some(quarter) = cut(&half, middle, across) else {
                        continue;
                    };
                    check(&format!("{name}, twice"), &seen(&quarter));
                    for (how, function) in [
                        ("bent", &bend as &dyn Fn([f64; 3]) -> [f64; 3]),
                        ("mirrored", &mirroring),
                    ] {
                        let bent = warped(&quarter, function);
                        check(&format!("{name}, twice, {how}"), &seen(&bent));
                        if let Some(again) = cut(&bent, moved(middle, -0.01, way), way) {
                            check(&format!("{name}, twice, {how}, cut"), &seen(&again));
                        }
                    }
                }
            }
        }
    }
}

/// A skin left open stays open where it is cut: no face closes it there.
#[test]
fn an_open_skin_stays_open_where_it_is_cut() {
    let rings = [1.0, 0.95, 0.8, 0.5, 0.2].map(|size| {
        let y = 0.03 * (1.0 - size * size);
        ring(0.4 * size, 0.3 * size, y, Outline::default(), Detail::Fine).unwrap()
    });
    let dome = skin(&rings, Open::Start, &mut Budget::default()).unwrap();
    let half = cut(&dome, [0.0; 3], [1.0, 0.0, 0.0]).unwrap();
    let surface = seen(&half);
    assert!(holes(&surface) > holes(&seen(&dome)));
    for triangle in corners(&surface) {
        let on_plane = triangle.map(|index| surface.positions[index].x.abs() < 1e-6);
        assert!(!on_plane.iter().all(|&on| on), "a face where it is cut");
        let [a, b, c] = triangle.map(|index| surface.positions[index]);
        assert!((b - a).cross(c - a).y > 0.0, "its outside is still up");
    }
    // A warp that mirrors keeps the outside out.
    let bowl = warped(&half, |[x, y, z]| [x, -y, z]);
    let surface = seen(&bowl);
    for triangle in corners(&surface) {
        let [a, b, c] = triangle.map(|index| surface.positions[index]);
        assert!((b - a).cross(c - a).y < 0.0, "its outside is down");
    }
}

#[test]
fn the_two_halves_are_the_whole() {
    for detail in [Detail::Fine, Detail::Light] {
        for (name, solid, middle) in each(detail) {
            let whole = volume(&seen(&solid));
            for way in WAYS {
                let point = moved(middle, 0.003, way);
                let back = way.map(|v| -v);
                let one = volume(&seen(&cut(&solid, point, way).unwrap()));
                let other = volume(&seen(&cut(&solid, point, back).unwrap()));
                let wrong = ((one + other) / whole - 1.0).abs();
                assert!(wrong < 1e-6, "{name} {detail:?} {way:?}: {wrong}");
                assert!(one > 0.0 && other > 0.0, "{name} {detail:?} {way:?}");
            }
        }
    }
}

/// Twice the area of a ring, seen from +Y.
fn area_of(ring: &[[f64; 3]]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    let pairs = ring.iter().zip(next);
    pairs
        .map(|(p, q)| p[2] * q[0] - p[0] * q[2])
        .sum::<f64>()
        .abs()
        / 2.0
}

/// The triangles that are all in a plane, and their area.
fn on_plane(surface: &Surface, is_on: impl Fn(Vec3) -> bool) -> (Vec<[Vec3; 3]>, f64) {
    let mut found = Vec::new();
    let mut area = 0.0;
    for triangle in corners(surface) {
        let corners = triangle.map(|index| surface.positions[index]);
        if corners.iter().all(|&corner| is_on(corner)) {
            let [a, b, c] = corners.map(Vec3::as_dvec3);
            area += (b - a).cross(c - a).length() / 2.0;
            found.push(corners);
        }
    }
    (found, area)
}

#[test]
fn a_cut_pipe_shows_its_thickness() {
    for detail in [Detail::Fine, Detail::Light] {
        let pipe = pipe(detail);
        let wanted = area_of(&circle(0.1, detail)) - area_of(&circle(0.08, detail));
        // Across: a ring, that looks up, with nothing in its middle.
        let half = cut(&pipe, [0.0, 0.25, 0.0], [0.0, 1.0, 0.0]).unwrap();
        let surface = seen(&half);
        check("across", &surface);
        let (faces, area) = on_plane(&surface, |p| (p.y - 0.25).abs() < 1e-6);
        assert!((area / wanted - 1.0).abs() < 1e-5, "{area} {wanted}");
        for [a, b, c] in &faces {
            assert!((*b - *a).cross(*c - *a).y > 0.0);
            let middle = (*a + *b + *c) / 3.0;
            let far = middle.x.hypot(middle.z);
            assert!(far > 0.039 && far < 0.051, "{middle}");
        }
        // Along: two strips as thick as the pipe.
        let half = cut(&pipe, [0.0, 0.25, 0.0], [1.0, 0.0, 0.0]).unwrap();
        let surface = seen(&half);
        check("along", &surface);
        let (faces, area) = on_plane(&surface, |p| p.x.abs() < 1e-6);
        assert!((area / (2.0 * 0.01 * 0.5) - 1.0).abs() < 1e-3, "{area}");
        for [a, b, c] in &faces {
            assert!((*b - *a).cross(*c - *a).x > 0.0);
            let middle = (*a + *b + *c) / 3.0;
            assert!(middle.z.abs() > 0.039 && middle.z.abs() < 0.051, "{middle}");
        }
    }
}

fn distinct(surface: &Surface) -> usize {
    let named = surface
        .positions
        .iter()
        .map(|p| p.to_array().map(f32::to_bits));
    named.collect::<HashSet<_>>().len()
}

fn same(one: &Surface, other: &Surface) -> bool {
    one.positions == other.positions
        && one.normals == other.normals
        && one.uv_sets == other.uv_sets
        && one.triangles == other.triangles
}

#[test]
fn a_cut_along_a_face_leaves_no_sliver() {
    let budget = &mut Budget::default();
    let box_ = cuboid([0.4, 0.2, 0.3], 0.0, Detail::Fine, budget).unwrap();
    let whole = seen(&box_);
    let size = 0.4 * 0.2 * 0.3;

    // On a face: all is on one side.
    let none = cut(&box_, [0.0, 0.1, 0.0], [0.0, 1.0, 0.0]).unwrap();
    assert!(same(&seen(&none), &whole));
    assert!(cut(&box_, [0.0, 0.1, 0.0], [0.0, -1.0, 0.0]).is_none());
    // A face that is cut again where it was cut.
    let half = cut(&box_, [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]).unwrap();
    let again = cut(&half, [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]).unwrap();
    assert!(same(&seen(&again), &seen(&half)));
    check("half", &seen(&half));

    // On an edge: only the edge touches it.
    let none = cut(&box_, [0.2, 0.1, 0.0], [1.0, 1.0, 0.0]).unwrap();
    assert!(same(&seen(&none), &whole));
    // Along two edges: half of it, and no point that was not there.
    let half = cut(&box_, [0.0; 3], [0.0, 0.3, -0.2]).unwrap();
    let surface = seen(&half);
    check("along two edges", &surface);
    assert_eq!(distinct(&surface), 6);
    assert!((volume(&surface) / (size / 2.0) - 1.0).abs() < 1e-6);

    // On a point.
    let none = cut(&box_, [0.2, 0.1, 0.15], [1.0, 1.0, 1.0]).unwrap();
    assert!(same(&seen(&none), &whole));
    // Through the three corners beside one: its corner is taken, and nothing else.
    let left = cut(&box_, [-0.2, 0.1, 0.15], [0.2, 0.1, 0.15]).unwrap();
    let surface = seen(&left);
    check("three corners", &surface);
    assert_eq!(distinct(&surface), 7);
    assert!((volume(&surface) / (size * 5.0 / 6.0) - 1.0).abs() < 1e-6);
}

#[test]
fn a_cut_that_takes_all_gives_nil() {
    for (name, solid, middle) in each(Detail::Light) {
        for way in WAYS {
            let far = moved(middle, -1.0, way);
            assert!(cut(&solid, far, way).is_none(), "{name} {way:?}");
            let nothing = cut(&solid, moved(middle, 1.0, way), way).unwrap();
            assert!(same(&seen(&nothing), &seen(&solid)), "{name} {way:?}");
        }
    }
    // What is left of a cut, cut away.
    let box_ = cuboid([0.4, 0.2, 0.3], 0.0, Detail::Fine, &mut Budget::default()).unwrap();
    let half = cut(&box_, [0.0; 3], [0.0, 1.0, 0.0]).unwrap();
    assert!(cut(&half, [0.0, 0.0, 0.0], [0.0, -1.0, 0.0]).is_none());
    assert!(cut(&half, [0.0, -0.1, 0.0], [0.0, -1.0, 0.0]).is_some());
    // A plane is a point and a way.
    let refusal = box_.cut([0.0; 3], [0.0; 3], 0, &mut Budget::default());
    let wanted = "the way goes nowhere: its three numbers are 0";
    assert_eq!(refusal.unwrap_err().what, wanted);
    let refusal = box_.cut(
        [f64::NAN, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        0,
        &mut Budget::default(),
    );
    assert_eq!(
        refusal.unwrap_err().what,
        "a number of the point is not a number"
    );
}

fn surfaces(solid: &Solid, pattern: Option<f64>) -> Vec<(u32, Surface)> {
    let surfaces = solid.surfaces(|_| pattern, &mut Budget::default());
    surfaces.unwrap()
}

#[test]
fn the_cut_has_the_material_that_it_is_given() {
    let budget = &mut Budget::default();
    let box_ = cuboid([0.4, 0.2, 0.3], 0.01, Detail::Fine, budget).unwrap();
    let marks = |solid: &Solid| -> Vec<u32> {
        let surfaces = surfaces(solid, None);
        surfaces.iter().map(|(mark, _)| *mark).collect()
    };
    assert_eq!(marks(&box_), [0]);
    let half = box_
        .cut([0.0; 3], [0.0, 1.0, 0.0], 7, budget)
        .unwrap()
        .unwrap();
    assert_eq!(marks(&half), [0, 7]);
    // That of the cut is the face where it is cut, and only it.
    let all = surfaces(&half, None);
    let (faces, area) = on_plane(&all[1].1, |p| p.y.abs() < 1e-6);
    assert_eq!(faces.len(), all[1].1.triangles.len());
    let wanted = 0.4 * 0.3 - (4.0 - std::f64::consts::PI) * 0.01 * 0.01;
    assert!((area / wanted - 1.0).abs() < 1e-3, "{area} {wanted}");
    let (_, on_skin) = on_plane(&all[0].1, |p| p.y.abs() < 1e-6);
    assert_eq!(on_skin, 0.0);
    // Its rim is sharp.
    for (index, normal) in all[1].1.normals.iter().enumerate() {
        assert!(normal.distance(Vec3::Y) < 1e-5, "{index}: {normal}");
    }

    // Without one, it is that of the shape.
    let plain = box_
        .cut([0.0; 3], [0.0, 1.0, 0.0], 0, budget)
        .unwrap()
        .unwrap();
    assert_eq!(marks(&plain), [0]);
    let quarter = half
        .cut([0.0; 3], [1.0, 0.0, 0.0], 3, budget)
        .unwrap()
        .unwrap();
    assert_eq!(marks(&quarter), [0, 7, 3]);
    let warped = warped(&quarter, |[x, y, z]| [x, y + x * x, z]);
    assert_eq!(marks(&warped), [0, 7, 3]);
    let all = surfaces(&quarter, None);
    let count: usize = all.iter().map(|(_, surface)| surface.triangles.len()).sum();
    assert_eq!(count, seen(&quarter).triangles.len());
}

/// How far the picture is from its true size, and whether it is seen in a mirror.
fn picture(surface: &Surface) -> (f32, bool) {
    let mut worst = 0.0_f32;
    let mut is_reversed = false;
    for triangle in corners(surface) {
        let [a, b, c] = triangle.map(|index| surface.positions[index]);
        let [i, j, k] = triangle.map(|index| surface.uv_sets[0][index]);
        for ((p, q), (s, t)) in [((a, b), (i, j)), ((b, c), (j, k)), ((c, a), (k, i))] {
            let (true_length, on_picture) = (p.distance(q), s.distance(t));
            if true_length > 1e-3 {
                worst = worst.max((on_picture / true_length - 1.0).abs());
            }
        }
        is_reversed |= (j - i).perp_dot(k - i) > 1e-9;
    }
    (worst, is_reversed)
}

#[test]
fn the_pictures_do_not_move_on_what_is_left() {
    let budget = &mut Budget::default();
    let hub = [
        [0.03, 0.07, 0.0],
        [0.049, 0.07, 0.004],
        [0.052, 0.118, 0.012],
        [0.037, 0.141, 0.006],
        [0.0265, 0.141, 0.0],
    ];
    let shapes = [
        turned(&hub, None, Detail::Fine, budget).unwrap(),
        swept(&BEND, Detail::Fine, budget).unwrap(),
        pipe(Detail::Fine).mirrored(Axis::Z),
    ];
    for (index, solid) in shapes.iter().enumerate() {
        for pattern in [None, Some(0.03)] {
            let whole = &surfaces(solid, pattern)[0].1;
            let mut known: HashMap<[u32; 3], Vec<Vec2>> = HashMap::new();
            for (place, uv) in whole.positions.iter().zip(&whole.uv_sets[0]) {
                let place = place.to_array().map(f32::to_bits);
                known.entry(place).or_default().push(*uv);
            }
            let point = [0.01, 0.1, 0.0];
            let way = [1.0, 0.3, 0.2];
            let half = solid.cut(point, way, 1, budget).unwrap().unwrap();
            let all = surfaces(&half, pattern);
            let left = &all[0].1;
            let mut kept = 0;
            for (place, uv) in left.positions.iter().zip(&left.uv_sets[0]) {
                let Some(uvs) = known.get(&place.to_array().map(f32::to_bits)) else {
                    continue;
                };
                kept += 1;
                let is_there = uvs.iter().any(|known| known.distance(*uv) < 1e-6);
                assert!(is_there, "{index} {pattern:?}: {place} {uv} {uvs:?}");
            }
            assert!(kept > 10, "{index}");
            // In metres where it is cut, and never in a mirror.
            let (worst, is_reversed) = picture(&all[1].1);
            assert!(
                worst < 0.01 && !is_reversed,
                "{index}: {worst} {is_reversed}"
            );
            let (_, is_reversed) = picture(left);
            assert!(!is_reversed, "{index}");
        }
    }
}

/// A number of chance from 0 up to 1, the same on every machine.
fn chance(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (z ^ (z >> 31)) as f64 / u64::MAX as f64
}

/// Each piece of a broken shelf: what is nearer to its point than to the ten nearest others.
fn broken(shelf: &Solid, seed: u64) -> Vec<Solid> {
    let mut state = seed;
    let points: Vec<DVec3> = (0..20)
        .map(|_| {
            let [x, y, z] = [0.8, 0.02, 0.3].map(|size| (chance(&mut state) - 0.5) * size);
            DVec3::new(x, y, z)
        })
        .collect();
    let mut pieces = Vec::new();
    for &point in &points {
        let mut others: Vec<DVec3> = points.iter().copied().filter(|&p| p != point).collect();
        others.sort_by(|a, b| a.distance(point).total_cmp(&b.distance(point)));
        let mut piece = Some(shelf.clone());
        for &other in &others[..10] {
            let Some(left) = piece else { break };
            let middle = ((point + other) / 2.0).to_array();
            let way = (other - point).to_array();
            piece = left.cut(middle, way, 1, &mut Budget::default()).unwrap();
        }
        pieces.extend(piece);
    }
    pieces
}

#[test]
fn a_shelf_in_twenty_pieces() {
    let budget = &mut Budget::default();
    for round in [0.0, 0.004] {
        let shelf = cuboid([0.8, 0.02, 0.3], round, Detail::Fine, budget).unwrap();
        let whole = volume(&seen(&shelf));
        let start = Instant::now();
        let pieces = broken(&shelf, 42);
        let took = start.elapsed();
        println!("round {round}: {} pieces in {took:?}", pieces.len());
        let mut sum = 0.0;
        for (index, piece) in pieces.iter().enumerate() {
            let surface = seen(piece);
            check(&format!("{round} {index}"), &surface);
            sum += volume(&surface);
        }
        // The nearest ten are not always all the others: the pieces may go into each other.
        assert!(sum >= whole * (1.0 - 1e-6), "{sum} {whole}");
        let all = |pieces: &[Solid]| -> Vec<Surface> { pieces.iter().map(seen).collect() };
        let again = broken(&shelf, 42);
        let (one, other) = (all(&pieces), all(&again));
        assert_eq!(one.len(), other.len());
        assert!(one.iter().zip(&other).all(|(a, b)| same(a, b)));
        assert!(took.as_secs_f64() < 2.0, "{took:?}");
    }
    // With every other one, the pieces are the whole.
    let shelf = cuboid([0.8, 0.02, 0.3], 0.0, Detail::Fine, budget).unwrap();
    let mut state = 7;
    let points: Vec<DVec3> = (0..20)
        .map(|_| {
            let [x, y, z] = [0.8, 0.02, 0.3].map(|size| (chance(&mut state) - 0.5) * size);
            DVec3::new(x, y, z)
        })
        .collect();
    let mut sum = 0.0;
    for &point in &points {
        let mut piece = Some(shelf.clone());
        for &other in points.iter().filter(|&&p| p != point) {
            let Some(left) = piece else { break };
            let (middle, way) = (
                ((point + other) / 2.0).to_array(),
                (other - point).to_array(),
            );
            piece = left.cut(middle, way, 1, &mut Budget::default()).unwrap();
        }
        if let Some(piece) = piece {
            let surface = seen(&piece);
            check("every other", &surface);
            sum += volume(&surface);
        }
    }
    let whole = volume(&seen(&shelf));
    assert!((sum / whole - 1.0).abs() < 1e-6, "{sum} {whole}");
}

#[test]
fn a_cut_is_bounded() {
    let budget = &mut Budget::default();
    // 2,000 points round, where it is cut.
    let outline = Outline {
        sides: Some(2000.0),
        ..Outline::default()
    };
    let wide = ring(0.5, 0.5, 0.0, outline, Detail::Fine).unwrap();
    let column = extruded(&wide, &[], 1.0, 0.0, Detail::Fine, budget).unwrap();
    let start = Instant::now();
    let refusal = column
        .cut([0.0, 0.5, 0.0], [0.0, 1.0, 0.0], 0, budget)
        .unwrap_err();
    let wanted = "where it is cut, an outline with its holes has 1,000 points at most, all together, and here are 2,000";
    assert_eq!(refusal.what, wanted);
    assert!(start.elapsed().as_millis() < 500, "{:?}", start.elapsed());
    // It takes from the budget, before it is made.
    let mut small = Budget {
        triangles: 10,
        ..Budget::default()
    };
    let refusal = column
        .cut([0.0, 0.5, 0.0], [1.0, 0.0, 0.0], 0, &mut small)
        .unwrap_err();
    assert!(refusal.over_budget, "{refusal}");
}

/// A skin that a warp made cross itself is cut, or refused in words: never a panic nor an endless time.
#[test]
fn a_shape_that_crosses_itself_is_cut_or_refused() {
    let rings: Vec<_> = (0..=20)
        .map(|step| {
            let y = f64::from(step) * 0.05;
            ring(0.1, 0.1, y, Outline::default(), Detail::Light).unwrap()
        })
        .collect();
    let column = skin(&rings, Open::None, &mut Budget::default()).unwrap();
    // Folded back over itself, and a little aside.
    let folded = warped(&column, |[x, y, z]| {
        [x + 0.05 * (y * 9.0).sin(), 0.3 * (y * 5.0).cos(), z]
    });
    let start = Instant::now();
    for way in WAYS {
        match folded.cut([0.0, 0.1, 0.0], way, 0, &mut Budget::default()) {
            Ok(Some(piece)) => assert!(!seen(&piece).triangles.is_empty()),
            Ok(None) => {}
            Err(refusal) => assert!(!refusal.what.is_empty()),
        }
    }
    assert!(start.elapsed().as_secs() < 2, "{:?}", start.elapsed());
}
