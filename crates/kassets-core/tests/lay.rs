//! Where the pattern of a material starts on a shape, and how it is turned. The coordinates tell: a pattern
//! starts where they are a whole number of times its length.

use kassets_core::glam::{DVec3, Vec2, Vec3};
use kassets_core::model::Surface;
use kassets_core::solids::{Axis, Budget, Detail, Refusal, Sign, Solid, cuboid, turned};

/// The length of a pattern, in metres.
const PATTERN: f64 = 0.06;
const HEIGHT: f64 = 0.03;
const DEPTH: f64 = 0.4;

fn plank(width: f64) -> Solid {
    let size = [width, HEIGHT, DEPTH];
    cuboid(size, 0.0, Detail::Fine, &mut Budget::default()).unwrap()
}

/// Its upper corner at the left, in front.
fn corner(width: f64) -> [f64; 3] {
    [-width / 2.0, HEIGHT / 2.0, DEPTH / 2.0]
}

fn drum() -> Solid {
    let line = [[0.1, 0.0, 0.0], [0.1, 0.2, 0.0]];
    turned(&line, None, Detail::Fine, &mut Budget::default()).unwrap()
}

fn laid(solid: &Solid, at: Option<[f64; 3]>, turn: f64) -> Solid {
    solid.laid(at, turn, &mut Budget::default()).unwrap()
}

fn seen(solid: &Solid) -> Surface {
    solid.surface(None, &mut Budget::default()).unwrap()
}

fn with_pattern(solid: &Solid) -> Surface {
    let surface = solid.surface(Some(PATTERN), &mut Budget::default());
    surface.unwrap()
}

fn warped(solid: &Solid, function: impl Fn([f64; 3]) -> [f64; 3]) -> Solid {
    let function = |place| Ok::<_, Refusal>(function(place));
    solid.warped(&mut Budget::default(), function).unwrap()
}

fn cut(solid: &Solid, point: [f64; 3], way: [f64; 3]) -> Solid {
    let cut = solid.cut(point, way, 0, &mut Budget::default());
    cut.unwrap().unwrap()
}

/// The normals and the coordinates of what is drawn at a place.
fn drawn_at(surface: &Surface, at: [f64; 3]) -> Vec<(Vec3, Vec2)> {
    let at = DVec3::from_array(at).as_vec3();
    let all = surface.positions.iter().enumerate();
    all.filter(|(_, place)| place.distance(at) < 1e-5)
        .map(|(index, _)| (surface.normals[index], surface.uv_sets[0][index]))
        .collect()
}

/// The coordinates at a place of the face that looks that way.
fn on_face(surface: &Surface, way: Vec3, at: [f64; 3]) -> Vec2 {
    let drawn = drawn_at(surface, at);
    let found = drawn.iter().find(|(normal, _)| normal.dot(way) > 0.99);
    found.unwrap_or_else(|| panic!("{way} {at:?}: {drawn:?}")).1
}

fn is_whole(uv: Vec2) -> bool {
    let times = uv / PATTERN as f32;
    times.distance(times.round()) < 1e-3
}

/// A pattern starts at that place, on each of the faces there.
fn starts_at(name: &str, solid: &Solid, at: [f64; 3], faces: usize) {
    let drawn = drawn_at(&with_pattern(solid), at);
    assert!(drawn.len() >= faces, "{name}: {drawn:?}");
    assert!(
        drawn.iter().all(|(_, uv)| is_whole(*uv)),
        "{name}: {drawn:?}"
    );
}

/// The corners of each triangle before and after: they are in the same places. A vertex may be there twice,
/// where what goes round meets itself.
fn same_triangles(before: &Surface, after: &Surface) -> Vec<[[usize; 3]; 2]> {
    assert_eq!(before.triangles.len(), after.triangles.len());
    let pairs = before.triangles.iter().zip(&after.triangles);
    let pairs = pairs.map(|(one, other)| [one, other].map(|it| it.map(|corner| corner as usize)));
    let pairs: Vec<_> = pairs.collect();
    for [one, other] in &pairs {
        let places = one.map(|corner| before.positions[corner]);
        assert_eq!(places, other.map(|corner| after.positions[corner]));
    }
    pairs
}

/// By how many degrees the pattern is turned on each triangle, the other way to a clock as it is seen from
/// outside. It is never seen in a mirror.
fn turns(plain: &Solid, laid: &Solid) -> Vec<f32> {
    let [plain, laid] = [plain, laid].map(seen);
    let triangles = same_triangles(&plain, &laid).into_iter();
    let turn = |[before, after]: [[usize; 3]; 2]| {
        let [a, b, c] = before.map(|corner| plain.positions[corner]);
        let (one, other) = (b - a, c - a);
        // Where U grows on the shape.
        let [before, after] = [(&plain, before), (&laid, after)].map(|(surface, corners)| {
            let [i, j, k] = corners.map(|corner| surface.uv_sets[0][corner]);
            let whole = (j - i).perp_dot(k - i);
            assert!(whole < 0.0, "in a mirror: {i} {j} {k}");
            (one * (k - i).y - other * (j - i).y) / whole
        });
        let out = one.cross(other).normalize();
        before
            .cross(after)
            .dot(out)
            .atan2(before.dot(after))
            .to_degrees()
    };
    triangles.map(turn).collect()
}

fn is_turned(name: &str, plain: &Solid, laid: &Solid, degrees: f32) {
    let turns = turns(plain, laid);
    let is_so = |turn: &f32| ((turn - degrees + 540.0).rem_euclid(360.0) - 180.0).abs() < 0.2;
    assert!(turns.iter().all(is_so), "{name}, {degrees}: {turns:?}");
}

#[test]
fn a_pattern_stays_with_its_corner_when_a_length_changes() {
    for width in [0.9, 1.0, 1.37, 2.2] {
        let at = corner(width);
        let plain = plank(width);
        let laid = laid(&plain, Some(at), 0.0);
        let name = format!("{width} m");
        starts_at(&name, &laid, at, 3);

        // What is at so much from the corner is the same of the pattern, whatever the length is.
        let surface = with_pattern(&laid);
        let behind = on_face(&surface, Vec3::Y, [at[0], at[1], -at[2]]);
        assert!(behind.distance(Vec2::new(0.0, -0.4)) < 1e-5, "{behind}");
        let right = on_face(&surface, Vec3::Y, [-at[0], at[1], at[2]]);
        let expected = Vec2::new(width as f32, 0.0);
        assert!(right.distance(expected) < 1e-5, "{right}");

        // Without it, the shape starts the pattern elsewhere.
        let middle = on_face(&with_pattern(&plain), Vec3::Y, at);
        let expected = Vec2::new(-width as f32 / 2.0, 0.2);
        assert!(middle.distance(expected) < 1e-5, "{middle}");

        // The pattern goes with the shape.
        let moved = laid.moved([3.0, 1.0, 0.0]).unwrap();
        let moved = moved.turned(Axis::Y, 30.0).unwrap();
        assert_eq!(with_pattern(&moved).uv_sets, surface.uv_sets);
        // The place is where the shape is now.
        let after = plain.moved([3.0, 1.0, 0.0]).unwrap();
        let at = [at[0] + 3.0, at[1] + 1.0, at[2]];
        starts_at(&name, &self::laid(&after, Some(at), 0.0), at, 3);
    }
}

#[test]
fn a_pattern_that_is_turned_keeps_its_metres() {
    for (name, solid) in [("plank", plank(1.0)), ("drum", drum())] {
        let at = match name {
            "plank" => corner(1.0),
            _ => [0.0, 0.2, 0.1],
        };
        for turn in [90.0, 180.0, 30.0, -200.0] {
            let laid = laid(&solid, Some(at), turn);
            starts_at(name, &laid, at, 2);
            is_turned(name, &solid, &laid, turn as f32);
            let [before, after] = [&solid, &laid].map(seen);
            for [one, other] in same_triangles(&before, &after) {
                for side in 0..3 {
                    let [long, now] =
                        [(&before, one), (&after, other)].map(|(surface, corners)| {
                            let ends = [corners[side], corners[(side + 1) % 3]];
                            let [p, q] = ends.map(|end| surface.uv_sets[0][end]);
                            p.distance(q)
                        });
                    assert!((long - now).abs() < 1e-5, "{name}, {turn}: {long}, {now}");
                }
            }
        }
    }
}

#[test]
fn a_shape_that_says_nothing_is_as_before() {
    for solid in [plank(1.0), drum()] {
        let before = with_pattern(&solid);
        let _ = laid(&solid, Some([0.1, 0.0, 0.1]), 45.0);
        assert_eq!(with_pattern(&solid), before);
        // Nothing moved and nothing turned is nothing.
        assert_eq!(with_pattern(&laid(&solid, None, 0.0)), before);
    }
}

#[test]
fn a_pattern_that_goes_round_still_meets_itself() {
    let at = [0.0, 0.2, 0.1];
    for turn in [0.0, 90.0, 180.0, 270.0] {
        let laid = laid(&drum(), Some(at), turn);
        starts_at("drum", &laid, at, 2);
        let surface = with_pattern(&laid);
        let mut seams = 0;
        for place in &surface.positions {
            let drawn = drawn_at(&surface, place.as_dvec3().to_array());
            let round: Vec<_> = drawn.iter().filter(|it| it.0.y.abs() < 0.5).collect();
            if let [one, other] = round[..] {
                let apart = other.1 - one.1;
                // Where the shape starts, it goes on now.
                if apart.length() < 1e-5 {
                    continue;
                }
                assert!(apart.length() > 0.5, "{turn}: {apart}");
                assert!(is_whole(apart), "{turn}: {apart}");
                seams += 1;
            }
        }
        assert!(seams > 0, "{turn}: no seam was looked at");
    }
}

/// At its start, a pattern is at 0 on both sides, and not a whole number of times further on one of them:
/// a variant that gives it another length moves nothing there.
#[test]
fn what_goes_round_is_cut_far_from_the_start() {
    let (y, z) = (HEIGHT / 2.0, DEPTH / 2.0);
    let corners = [[-0.5, y, z], [0.5, y, z], [0.5, y, -z], [-0.5, y, -z]];
    let mut asked: Vec<_> = corners.map(|at| (plank(1.0), at, 3)).to_vec();
    // The shape starts at the first of these.
    asked.extend([[0.1, 0.2, 0.0], [0.0, 0.2, 0.1]].map(|at| (drum(), at, 2)));
    for (solid, at, faces) in asked {
        let drawn = drawn_at(&with_pattern(&laid(&solid, Some(at), 0.0)), at);
        assert!(drawn.len() >= faces, "{at:?}: {drawn:?}");
        assert!(
            drawn.iter().all(|it| it.1.length() < 1e-5),
            "{at:?}: {drawn:?}"
        );
    }
}

#[test]
fn a_start_out_of_the_shape_keeps_its_phase() {
    let (y, z) = (HEIGHT / 2.0, DEPTH / 2.0);
    // On the faces that go on to it, a whole number of patterns away or not.
    let out = laid(&plank(1.0), Some([-7.3, y, z]), 0.0);
    let surface = with_pattern(&out);
    for way in [Vec3::Y, Vec3::Z] {
        for (x, expected) in [(-0.5, 6.8), (0.5, 7.8)] {
            let uv = on_face(&surface, way, [x, y, z]);
            assert!(
                uv.distance(Vec2::new(expected, 0.0)) < 1e-5,
                "{way} {x}: {uv}"
            );
        }
    }
    // Its edges may be round.
    let soft = cuboid([1.0, 0.4, 0.2], 0.01, Detail::Fine, &mut Budget::default()).unwrap();
    let surface = with_pattern(&laid(&soft, Some([-3.0, 0.19, 0.1]), 0.0));
    let uv = on_face(&surface, Vec3::Z, [0.49, 0.19, 0.1]);
    assert!(uv.distance(Vec2::new(3.49, 0.0)) < 1e-5, "{uv}");
    // Round a drum, it is the nearest place of the shape.
    let surface = with_pattern(&laid(&drum(), Some([0.0, 0.2, 0.5]), 0.0));
    let uv = on_face(&surface, Vec3::Z, [0.0, 0.2, 0.1]);
    assert!(uv.length() < 1e-5, "{uv}");
}

#[test]
fn the_last_one_that_is_asked_is_right() {
    let (plank, at) = (plank(1.0), corner(1.0));
    let first = laid(&plank, Some([0.2, 0.0, 0.0]), 30.0);
    let twice = laid(&first, Some(at), 45.0);
    assert_eq!(seen(&twice), seen(&laid(&plank, Some(at), 45.0)));
    // What the first one said and the last one does not is not kept.
    assert_eq!(
        seen(&laid(&first, None, 90.0)),
        seen(&laid(&plank, None, 90.0))
    );
}

#[test]
fn a_mirrored_shape_has_its_pattern_as_it_leans_and_never_reversed() {
    let (plank, at) = (plank(1.0), corner(1.0));
    let mirrored = plank.mirrored(Axis::X);
    // It leans on the shape as in the mirror, as a sign does: along a slanted edge, it stays along it.
    let after = laid(&plank, Some(at), 30.0).mirrored(Axis::X);
    is_turned("mirrored after", &mirrored, &after, -30.0);
    let there = [-at[0], at[1], at[2]];
    starts_at("mirrored after", &after, there, 3);
    // Asked on what is mirrored, it is turned as it is seen there.
    let before = laid(&mirrored, Some(there), 30.0);
    is_turned("mirrored before", &mirrored, &before, 30.0);
    starts_at("mirrored before", &before, there, 3);
}

#[test]
fn a_shape_that_is_bent_keeps_what_was_asked() {
    let at = corner(1.0);
    let wider = |[x, y, z]: [f64; 3]| [1.5 * x, y, z];
    let across = |[x, y, z]: [f64; 3]| [-x, y, z];
    let budget = &mut Budget::default();
    // A box is laid again once it is bent. Divided, each point keeps its place on the picture.
    for (name, plain) in [
        ("box", plank(1.0)),
        ("divided", plank(1.0).divided(0.2, budget).unwrap()),
    ] {
        let laid = laid(&plain, Some(at), 30.0);
        let there = [1.5 * at[0], at[1], at[2]];
        starts_at(name, &warped(&laid, wider), there, 3);
        let there = [-at[0], at[1], at[2]];
        let mirrored = warped(&laid, across);
        starts_at(name, &mirrored, there, 3);
        is_turned(name, &warped(&plain, across), &mirrored, -30.0);
        // Put in a mirror twice, it is as it was.
        let back = warped(&laid.mirrored(Axis::X), across);
        is_turned(name, &warped(&plain.mirrored(Axis::X), across), &back, 30.0);
        starts_at(name, &back, at, 3);
    }
    let bent = warped(&laid(&plank(1.0), None, 30.0), wider);
    is_turned("no place", &warped(&plank(1.0), wider), &bent, 30.0);
}

#[test]
fn a_cut_leaves_the_pattern_where_it_was() {
    let (plank, at) = (plank(1.0), corner(1.0));
    let laid = laid(&plank, Some(at), 30.0);
    // The corner is cut off: what is left keeps its pattern.
    let left = cut(&laid, [-0.3, 0.0, 0.0], [-1.0, 0.0, 0.0]);
    let far = [0.5, at[1], at[2]];
    for way in [Vec3::X, Vec3::Y, Vec3::Z] {
        let [before, after] = [&laid, &left].map(|solid| on_face(&seen(solid), way, far));
        assert_eq!(before, after, "{way}");
    }
    // The face of the cut is laid too, from where it is the nearest to that corner.
    let on_cut = |solid: &Solid, z: f64| on_face(&seen(solid), Vec3::NEG_X, [-0.3, at[1], z]);
    assert!(on_cut(&left, at[2]).length() < 1e-5);
    is_turned(
        "cut",
        &cut(&plank, [-0.3, 0.0, 0.0], [-1.0, 0.0, 0.0]),
        &left,
        30.0,
    );
    // Asked once it is cut, the pattern starts at a corner of what is left.
    let there = [-0.3, at[1], at[2]];
    starts_at("after", &self::laid(&left, Some(there), 0.0), there, 3);
    // Divided before or after is the same.
    let budget = &mut Budget::default();
    let before = plank.divided(0.1, budget).unwrap();
    assert_eq!(
        seen(&laid.divided(0.1, budget).unwrap()),
        seen(&self::laid(&before, Some(at), 30.0))
    );
}

#[test]
fn a_sign_does_not_move_with_the_pattern_under_it() {
    let (plank, at) = (plank(1.0), corner(1.0));
    let sign = Sign {
        point: [0.1, HEIGHT / 2.0, 0.0],
        way: [0.0, 1.0, 0.0],
        size: [0.2, 0.1],
        turn: 10.0,
    };
    let signed = |solid: &Solid| solid.sign(sign, &mut Budget::default()).unwrap();
    let of_sign = |solid: &Solid| {
        let surfaces = solid.surfaces(|_| Some(PATTERN), &mut Budget::default());
        surfaces.unwrap().pop().unwrap().1
    };
    let plain = of_sign(&signed(&plank));
    let over = of_sign(&signed(&laid(&plank, Some(at), 90.0)));
    let under = of_sign(&laid(&signed(&plank), Some(at), 90.0));
    assert_eq!(plain.uv_sets.len(), 2);
    for (name, laid) in [("over", &over), ("under", &under)] {
        assert_eq!(laid.positions, plain.positions, "{name}");
        assert_eq!(laid.uv_sets[1], plain.uv_sets[1], "{name}");
        assert_ne!(laid.uv_sets[0], plain.uv_sets[0], "{name}");
    }
    assert_eq!(over, under);
}
