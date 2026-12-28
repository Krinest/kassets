//! An image laid at a place of a shape: its outline cut in the faces, the shape closed and as large,
//! what is around it as it was, and a sign refused where it would not be one piece.

use std::collections::{HashMap, HashSet};

use kassets_core::glam::{Vec2, Vec3};
use kassets_core::model::Surface;
use kassets_core::solids::{Budget, Detail, Refusal, SIGNS, Sign, Solid, cuboid, sign_of, turned};

fn crate_box() -> Solid {
    cuboid([0.6, 0.4, 0.4], 0.0, Detail::Fine, &mut Budget::default()).unwrap()
}

/// A drum along Y, 20 cm round and 40 cm high, around the origin.
fn drum() -> Solid {
    let line = [
        [0.0, -0.2, 0.0],
        [0.2, -0.2, 0.0],
        [0.2, 0.2, 0.0],
        [0.0, 0.2, 0.0],
    ];
    turned(&line, None, Detail::Fine, &mut Budget::default()).unwrap()
}

fn sign(point: [f64; 3], way: [f64; 3], size: [f64; 2]) -> Sign {
    Sign {
        point,
        way,
        size,
        turn: 0.0,
    }
}

fn signed(solid: &Solid, sign: Sign) -> Solid {
    let signed = solid.sign(sign, &mut Budget::default());
    signed.unwrap_or_else(|refusal| panic!("{sign:?}: {refusal}"))
}

fn refused(solid: &Solid, sign: Sign) -> String {
    match solid.sign(sign, &mut Budget::default()) {
        Ok(_) => panic!("{sign:?} is laid"),
        Err(refusal) => refusal.to_string(),
    }
}

fn seen(solid: &Solid) -> Surface {
    solid.surface(None, &mut Budget::default()).unwrap()
}

/// That of its sign, with its image.
fn of_sign(solid: &Solid) -> Surface {
    let surfaces = solid.surfaces(|_| None, &mut Budget::default()).unwrap();
    let mut signs = surfaces.into_iter().filter(|(mark, _)| *mark >= SIGNS);
    let (mark, surface) = signs.next().expect("a sign");
    assert_eq!(sign_of(mark), Some(0));
    assert!(signs.next().is_none());
    surface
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

fn area(surface: &Surface) -> f64 {
    let of_one = |triangle: [usize; 3]| {
        let [a, b, c] = triangle.map(|index| surface.positions[index].as_dvec3());
        (b - a).cross(c - a).length() / 2.0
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

/// Closed, and every triangle turned the way its normals are.
fn check(name: &str, surface: &Surface) {
    assert_eq!(holes(surface), 0, "{name}");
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

/// The image of a sign, from 0 to 1 both ways, all of it.
fn whole_image(name: &str, surface: &Surface) {
    assert_eq!(surface.uv_sets.len(), 2, "{name}");
    let image = &surface.uv_sets[1];
    let least = image
        .iter()
        .fold(Vec2::INFINITY, |least, at| least.min(*at));
    let most = image
        .iter()
        .fold(Vec2::NEG_INFINITY, |most, at| most.max(*at));
    assert!(least.abs_diff_eq(Vec2::ZERO, 1e-4), "{name}: {least}");
    assert!(most.abs_diff_eq(Vec2::ONE, 1e-4), "{name}: {most}");
}

/// Where a place is on a triangle, each corner's share of it, when it is on it.
fn on_triangle([a, b, c]: [Vec3; 3], at: Vec3) -> Option<[f32; 3]> {
    let normal = (b - a).cross(c - a);
    let whole = normal.length_squared();
    if whole < 1e-14 || (at - a).dot(normal).abs() / whole.sqrt() > 1e-4 {
        return None;
    }
    let u = (at - a).cross(c - a).dot(normal) / whole;
    let v = (b - a).cross(at - a).dot(normal) / whole;
    let shares = [1.0 - u - v, u, v];
    shares.iter().all(|&share| share > -1e-4).then_some(shares)
}

/// Every vertex of `after` is on a triangle of `before`, with the normal and the picture that
/// `before` has there.
fn as_it_was(name: &str, before: &Surface, after: &Surface) {
    for (index, &place) in after.positions.iter().enumerate() {
        let normal = after.normals[index];
        let uv = after.uv_sets[0][index];
        let found = corners(before).any(|triangle| {
            let Some(shares) = on_triangle(triangle.map(|at| before.positions[at]), place) else {
                return false;
            };
            let mix = |of: &dyn Fn(usize) -> Vec3| {
                (0..3)
                    .map(|corner| of(triangle[corner]) * shares[corner])
                    .sum::<Vec3>()
            };
            let was = mix(&|at| before.normals[at]).normalize();
            let was_uv = mix(&|at| before.uv_sets[0][at].extend(0.0)).truncate();
            was.abs_diff_eq(normal, 1e-4) && was_uv.abs_diff_eq(uv, 1e-4)
        });
        assert!(found, "{name}: {place} {normal} {uv}");
    }
}

#[test]
fn a_sign_is_part_of_the_surface() {
    let plain = crate_box();
    let laid = signed(&plain, sign([0.0, 0.0, 0.2], [0.0, 0.0, 1.0], [0.2, 0.1]));

    let (before, after) = (seen(&plain), seen(&laid));
    check("signed", &after);
    assert!((volume(&after) - volume(&before)).abs() < 1e-6);
    assert!((area(&after) - area(&before)).abs() < 1e-6);

    let laid_sign = of_sign(&laid);
    assert!(
        (area(&laid_sign) - 0.02).abs() < 1e-6,
        "{}",
        area(&laid_sign)
    );
    whole_image("signed", &laid_sign);
    // Seen from its way, its top is up and its right is to the right.
    for (index, place) in laid_sign.positions.iter().enumerate() {
        let image = laid_sign.uv_sets[1][index];
        assert!((place.z - 0.2).abs() < 1e-6, "{place}");
        assert!(
            (image.x - (place.x + 0.1) / 0.2).abs() < 1e-4,
            "{place} {image}"
        );
        assert!(
            (image.y - (0.05 - place.y) / 0.1).abs() < 1e-4,
            "{place} {image}"
        );
    }

    // A second one, on another face and turned, is part of it too.
    let mut second = sign([0.0, 0.2, 0.0], [0.0, 1.0, 0.0], [0.3, 0.15]);
    second.turn = 15.0;
    let twice = signed(&laid, second);
    let surface = seen(&twice);
    check("twice", &surface);
    assert!((volume(&surface) - volume(&before)).abs() < 1e-6);
    let marks: HashSet<u32> = twice.marks().into_iter().collect();
    assert_eq!(marks, HashSet::from([0, SIGNS, SIGNS + 1]));
}

#[test]
fn a_sign_goes_around_a_drum() {
    let plain = drum();
    let laid = signed(&plain, sign([0.0, 0.1, 0.2], [0.0, 0.0, 1.0], [0.3, 0.1]));

    let (before, after) = (seen(&plain), seen(&laid));
    check("drum", &after);
    assert!((volume(&after) - volume(&before)).abs() < 1e-6);

    let laid_sign = of_sign(&laid);
    whole_image("drum", &laid_sign);
    assert!(
        (area(&laid_sign) - 0.03).abs() < 3e-4,
        "{}",
        area(&laid_sign)
    );
    let mut widest: f32 = 0.0;
    for (index, place) in laid_sign.positions.iter().enumerate() {
        let image = laid_sign.uv_sets[1][index];
        let out = Vec2::new(place.x, place.z).length();
        assert!(out < 0.2 + 1e-5 && out > 0.19, "{place}");
        assert!(place.z > 0.0, "{place}");
        // Its top goes along the axis of the drum.
        assert!(
            (image.y - (0.15 - place.y) / 0.1).abs() < 1e-4,
            "{place} {image}"
        );
        widest = widest.max(place.x.abs());
    }
    // 30 cm around 20 cm goes 43 degrees each way.
    let side = 0.2 * (0.75_f32).sin();
    assert!((widest - side).abs() < 2e-3, "{widest} {side}");
}

#[test]
fn a_sign_follows_a_dent() {
    let laid = signed(
        &crate_box(),
        sign([0.0, 0.0, 0.2], [0.0, 0.0, 1.0], [0.2, 0.1]),
    );
    let fine = laid.divided(0.02, &mut Budget::default()).unwrap();
    let dent = |[x, y, z]: [f64; 3]| {
        let deep = if z > 0.19 {
            0.03 * (-(x * x + y * y) / 0.01).exp()
        } else {
            0.0
        };
        Ok::<_, Refusal>([x, y, z - deep])
    };
    let dented = fine.warped(&mut Budget::default(), dent).unwrap();
    check("dented", &seen(&dented));

    let laid_sign = of_sign(&dented);
    whole_image("dented", &laid_sign);
    let deepest = laid_sign
        .positions
        .iter()
        .map(|place| place.z)
        .fold(1.0, f32::min);
    assert!(deepest < 0.175, "{deepest}");
    for (index, place) in laid_sign.positions.iter().enumerate() {
        let image = laid_sign.uv_sets[1][index];
        assert!(
            (image.x - (place.x + 0.1) / 0.2).abs() < 1e-4,
            "{place} {image}"
        );
        assert!(
            (image.y - (0.05 - place.y) / 0.1).abs() < 1e-4,
            "{place} {image}"
        );
    }

    let again = refused(&dented, sign_at([0.0, 0.0, -0.2], [0.0, 0.0, -1.0]));
    assert!(again.contains("lay the sign first, then :warp"), "{again}");
}

fn sign_at(point: [f64; 3], way: [f64; 3]) -> Sign {
    sign(point, way, [0.1, 0.1])
}

#[test]
fn nothing_changes_around_a_sign() {
    for (name, plain, point) in [
        ("box", crate_box(), [0.05, -0.04, 0.2]),
        ("drum", drum(), [0.0, 0.0, 0.2]),
    ] {
        let laid = signed(&plain, sign(point, [0.0, 0.0, 1.0], [0.17, 0.09]));
        let (before, after) = (seen(&plain), seen(&laid));
        as_it_was(name, &before, &after);

        // The faces it does not cover keep their points.
        let named = |surface: &Surface, triangle: [usize; 3]| {
            triangle.map(|at| surface.positions[at].to_array().map(f32::to_bits))
        };
        let behind = |surface: &Surface| -> HashSet<_> {
            corners(surface)
                .filter(|&triangle| triangle.iter().all(|&at| surface.positions[at].z < 0.0))
                .map(|triangle| named(surface, triangle))
                .collect()
        };
        assert_eq!(behind(&before), behind(&after), "{name}");
    }
}

#[test]
fn a_sign_over_an_edge_is_refused() {
    let plain = crate_box();
    let over = refused(&plain, sign_at([0.27, 0.0, 0.2], [0.0, 0.0, 1.0]));
    assert!(over.contains("over an edge"), "{over}");

    // Over its top, away from the shape, beside it, of no width, over another sign.
    let top = refused(&plain, sign_at([0.0, 0.17, 0.2], [0.0, 0.0, 1.0]));
    assert!(top.contains("over an edge"), "{top}");
    let far = refused(&plain, sign_at([0.0, 0.0, 0.5], [0.0, 0.0, 1.0]));
    assert!(far.contains("0.3 m from the shape"), "{far}");
    let beside = refused(&plain, sign_at([1.0, 0.0, 0.2], [0.0, 0.0, 1.0]));
    assert!(beside.contains("not on the shape"), "{beside}");
    let flat = refused(&plain, sign([0.0, 0.0, 0.2], [0.0, 0.0, 1.0], [0.0, 0.1]));
    assert!(flat.contains("width"), "{flat}");
    let laid = signed(&plain, sign_at([0.0, 0.0, 0.2], [0.0, 0.0, 1.0]));
    let over_sign = refused(&laid, sign_at([0.08, 0.0, 0.2], [0.0, 0.0, 1.0]));
    assert!(over_sign.contains("another sign"), "{over_sign}");
}
