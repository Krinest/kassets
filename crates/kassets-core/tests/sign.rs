//! An image laid at a place of a shape: its outline cut in the faces, the shape closed and as large,
//! what is around it as it was, and a sign refused where it would not be one piece.

use std::collections::{HashMap, HashSet};

use kassets_core::glam::{DVec2, DVec3, Vec2, Vec3};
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

fn panel(width: f64, height: f64, deep: f64) -> Solid {
    cuboid(
        [width, height, deep],
        0.0,
        Detail::Fine,
        &mut Budget::default(),
    )
    .unwrap()
}

fn turned_sign(point: [f64; 3], size: [f64; 2], turn: f64) -> Sign {
    Sign {
        turn,
        ..sign(point, [0.0, 0.0, 1.0], size)
    }
}

/// Closed, as large and of the same volume, the sign as large as asked and the rest as it was.
#[track_caller]
fn whole(name: &str, plain: &Solid, laid: &Solid, signs: f64) {
    let (before, after) = (seen(plain), seen(laid));
    check(name, &after);
    let volume = (volume(&after) - volume(&before)).abs();
    assert!(volume < 1e-6, "{name}: {volume}");
    let area_after = area(&after);
    assert!(
        (area_after - area(&before)).abs() < 1e-6,
        "{name}: {area_after}"
    );
    let surfaces = laid.surfaces(|_| None, &mut Budget::default()).unwrap();
    let of_signs: f64 = surfaces
        .iter()
        .filter(|(mark, _)| *mark >= SIGNS)
        .map(|(_, surface)| area(surface))
        .sum();
    assert!(
        (of_signs - signs).abs() < 1e-6,
        "{name}: {of_signs} for {signs}"
    );
}

#[test]
fn a_centred_sign_of_the_proportions_of_its_face_is_closed() {
    for (face, deep, size) in [
        ([0.8, 0.6], 0.02, [0.4, 0.3]),
        ([0.6, 0.4], 0.4, [0.45, 0.3]),
        ([0.6, 0.4], 0.4, [0.15, 0.1]),
        ([0.2, 0.3], 0.02, [0.1, 0.15]),
        ([1.6, 0.9], 0.05, [0.8, 0.45]),
        ([0.297, 0.21], 0.002, [0.198, 0.14]),
    ] {
        let name = format!("{face:?} {size:?}");
        let plain = panel(face[0], face[1], deep);
        let laid = signed(&plain, sign([0.0, 0.0, deep / 2.0], [0.0, 0.0, 1.0], size));
        whole(&name, &plain, &laid, size[0] * size[1]);
    }
}

#[test]
fn a_sign_with_a_corner_on_a_side_of_a_face_is_laid() {
    for (face, point, size) in [
        ([0.9, 0.6], [0.1, 0.15], [0.35, 0.2]),
        ([0.8, 0.8], [0.05, 0.3], [0.65, 0.05]),
        ([0.95, 0.95], [-0.1, -0.25], [0.55, 0.15]),
    ] {
        let name = format!("{face:?} {point:?} {size:?}");
        let plain = panel(face[0], face[1], 0.4);
        let laid = signed(
            &plain,
            sign([point[0], point[1], 0.2], [0.0, 0.0, 1.0], size),
        );
        whole(&name, &plain, &laid, size[0] * size[1]);
    }
}

#[test]
fn a_sign_flush_with_an_edge_is_laid() {
    // A band across the whole front, a sign on its lower edge, one as large as its face.
    let plain = crate_box();
    for (point, size) in [
        ([0.0, 0.0], [0.6, 0.2]),
        ([0.0, -0.1], [0.2, 0.2]),
        ([0.2, 0.15], [0.2, 0.1]),
        ([0.0, 0.0], [0.6, 0.4]),
    ] {
        let name = format!("{point:?} {size:?}");
        let laid = signed(
            &plain,
            sign([point[0], point[1], 0.2], [0.0, 0.0, 1.0], size),
        );
        whole(&name, &plain, &laid, size[0] * size[1]);
    }

    // A label as high as its drum.
    let round = drum();
    let label = signed(&round, sign([0.0, 0.0, 0.2], [0.0, 0.0, 1.0], [0.3, 0.4]));
    whole("label", &round, &label, 0.3 * 0.4);

    // A sign beside another, and one under it on the drum.
    let first = signed(&plain, sign([-0.1, 0.0, 0.2], [0.0, 0.0, 1.0], [0.2, 0.1]));
    let beside = signed(&first, sign([0.1, 0.0, 0.2], [0.0, 0.0, 1.0], [0.2, 0.1]));
    whole("beside", &plain, &beside, 0.04);
    let top = signed(&round, sign([0.0, 0.1, 0.2], [0.0, 0.0, 1.0], [0.2, 0.2]));
    let under = signed(&top, sign([0.0, -0.1, 0.2], [0.0, 0.0, 1.0], [0.2, 0.2]));
    whole("under", &round, &under, 0.08);
    // The faces across keep their own normals and their own picture, and their material: the area
    // of the signs is theirs alone.
    let band = signed(&plain, sign([0.0, 0.0, 0.2], [0.0, 0.0, 1.0], [0.6, 0.2]));
    for (name, before, after) in [
        ("band", &plain, &band),
        ("label", &round, &label),
        ("beside", &plain, &beside),
        ("under", &round, &under),
    ] {
        as_it_was(name, &seen(before), &seen(after));
    }
}

#[test]
fn a_sign_is_as_wide_as_asked_where_it_is_laid() {
    // A bottle: its body is wider than the mean of its rings.
    let bottle = [
        [0.0, 0.0, 0.0],
        [0.04, 0.0, 0.0],
        [0.04, 0.15, 0.0],
        [0.015, 0.19, 0.0],
        [0.015, 0.25, 0.0],
        [0.0, 0.25, 0.0],
    ];
    // A pot, wider at its top: at its middle, it is as round as the mean of its rings.
    let pot = [
        [0.0, 0.0, 0.0],
        [0.05, 0.0, 0.0],
        [0.12, 0.2, 0.0],
        [0.0, 0.2, 0.0],
    ];
    for (name, line, point, size, room) in [
        (
            "bottle",
            &bottle[..],
            [0.0, 0.075, 0.04],
            [0.06, 0.04],
            1e-3,
        ),
        ("pot", &pot[..], [0.0, 0.1, 0.085], [0.08, 0.04], 2e-3),
    ] {
        let shape = turned(line, None, Detail::Fine, &mut Budget::default()).unwrap();
        let laid = signed(&shape, sign(point, [0.0, 0.0, 1.0], size));
        check(name, &seen(&laid));
        let laid_sign = of_sign(&laid);
        let round = point[2] as f32;
        let angles = laid_sign.positions.iter().map(|at| at.x.atan2(at.z));
        let (least, most) = angles.fold((f32::MAX, f32::MIN), |(least, most), angle| {
            (least.min(angle), most.max(angle))
        });
        let wide = f64::from((most - least) * round);
        assert!((wide - size[0]).abs() < room, "{name}: {wide}");
    }
}

/// What the corners of a rectangle at `middle`, turned by `turn` degrees, are out of a face from
/// `-half` to `half`, at most.
fn out_of(half: [f64; 2], middle: [f64; 2], size: [f64; 2], turn: f64) -> f64 {
    let (sin, cos) = turn.to_radians().sin_cos();
    let mut out = f64::MIN;
    for (x, y) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
        let (x, y) = (x * size[0] / 2.0, y * size[1] / 2.0);
        let at = [middle[0] + x * cos - y * sin, middle[1] + x * sin + y * cos];
        out = out.max(at[0].abs() - half[0]).max(at[1].abs() - half[1]);
    }
    out
}

/// Laid and whole, or refused because it goes over an edge, which it does.
#[track_caller]
fn laid_or_over(name: &str, plain: &Solid, asked: Sign, out: f64, signs: f64) {
    match plain.sign(asked, &mut Budget::default()) {
        Ok(laid) => {
            assert!(out < 1e-6, "{name}: laid, {out} m out of its face");
            whole(name, plain, &laid, signs);
        }
        Err(refusal) => {
            assert!(out > 1e-6, "{name}: {refusal}");
            assert!(refusal.what.contains("over an edge"), "{name}: {refusal}");
        }
    }
}

#[test]
fn many_placements_are_laid_or_refused_with_a_true_sentence() {
    let step = |count: i32| f64::from(count) * 0.05;
    for [width, height] in [[0.6, 0.4], [0.4, 0.6], [0.8, 0.6], [0.3, 0.3], [1.6, 0.9]] {
        let plain = panel(width, height, 0.4);
        let half = [width / 2.0, height / 2.0];
        // Centred with the proportions of the face, turned.
        for share in [0.2, 0.25, 0.4, 0.5, 0.75, 0.8, 1.0] {
            for turn in [0.0, 90.0, 45.0] {
                let size = [width * share, height * share];
                let name = format!("{width}x{height}, {share} of it, {turn}");
                let out = out_of(half, [0.0, 0.0], size, turn);
                let asked = turned_sign([0.0, 0.0, 0.2], size, turn);
                laid_or_over(&name, &plain, asked, out, size[0] * size[1]);
            }
        }
        // Side by side, each flush with the one before.
        for count in [2, 3, 5] {
            let wide = width / f64::from(count);
            let mut laid = plain.clone();
            for at in 0..count {
                let x = -half[0] + wide * (f64::from(at) + 0.5);
                let asked = turned_sign([x, 0.0, 0.2], [wide, height / 2.0], 0.0);
                laid = signed(&laid, asked);
            }
            let name = format!("{width}x{height}, {count} side by side");
            whole(&name, &plain, &laid, width * height / 2.0);
        }
        // On steps of 5 cm, flush with its edges too, on the smaller ones.
        if width * height > 0.5 {
            continue;
        }
        let (wide, high) = (
            (width / 0.05).round() as i32,
            (height / 0.05).round() as i32,
        );
        for w in (1..=wide).step_by(3) {
            for h in (1..=high).step_by(2) {
                for x in (-wide / 2..=wide / 2).step_by(2) {
                    for y in (-high / 2..=high / 2).step_by(3) {
                        let (size, middle) = ([step(w), step(h)], [step(x) / 2.0, step(y) / 2.0]);
                        let name = format!("{width}x{height}, {size:?} at {middle:?}");
                        let out = out_of(half, middle, size, 0.0);
                        let asked = turned_sign([middle[0], middle[1], 0.2], size, 0.0);
                        laid_or_over(&name, &plain, asked, out, size[0] * size[1]);
                    }
                }
            }
        }
    }

    // Around a drum, of 5 cm steps: over its rims, it is refused.
    let round = drum();
    for w in (1..=10).step_by(3) {
        for h in 1..=8 {
            for y in -4..=4 {
                let (size, middle) = ([step(w), step(h)], [0.0, step(y)]);
                let name = format!("drum, {size:?} at {middle:?}");
                let out = middle[1].abs() + size[1] / 2.0 - 0.2;
                let asked = turned_sign([0.0, middle[1], 0.2], size, 0.0);
                laid_or_over(&name, &round, asked, out, size[0] * size[1]);
            }
        }
    }

    // Turned shapes whose line ends on the axis, of many sides and of few: on their lids, and round
    // them, a sign and another above it, each measured.
    for (name, plain, sides, [bottom, top], [low, high]) in [
        ("drum", drum(), 64.0, [-0.2, 0.2], [0.2, 0.2]),
        (
            "drum of 6 sides",
            drum_of(Some(6.0)),
            6.0,
            [-0.2, 0.2],
            [0.2, 0.2],
        ),
        ("pot", pot(None), 52.0, [0.0, 0.2], [0.05, 0.12]),
        (
            "pot of 12 sides",
            pot(Some(12.0)),
            12.0,
            [0.0, 0.2],
            [0.05, 0.12],
        ),
    ] {
        for (y, radius, way) in [(top, high, 1.0), (bottom, low, -1.0)] {
            for middle in [[0.0, 0.0], [0.2, -0.1]] {
                let size = [0.5 * radius, 0.3 * radius];
                let name = format!("{name}, lid at {y}, {middle:?}");
                let at = [middle[0] * radius, y, middle[1] * radius];
                let asked = sign(at, [0.0, way, 0.0], size);
                laid_as_asked(&name, &plain, &plain, asked, FLAT_FACE);
            }
        }
        let radius = |y: f64| low + (high - low) * (y - bottom) / (top - bottom);
        let half = std::f64::consts::PI / sides;
        // Within a face where they are edges.
        let size = match sides > 24.0 {
            true => [0.06, 0.03],
            false => [1.2 * low * half.sin(), 0.03],
        };
        let expected = |y: f64| match low == high {
            true => straight(y),
            false => tapered(y, sides.min(48.0), [low, high], top - bottom),
        };
        // Away from the seam where the picture starts.
        for quarter in [1.0, 2.0, 3.0] {
            let face = (quarter * sides / 4.0).floor();
            let angle = (face + 0.5) * 360.0 / sides;
            let [first, second] = [0.3, 0.7].map(|share| bottom + share * (top - bottom));
            let at = |y: f64| round_sign(angle, y, radius(y), sides, size);
            let name = format!("{name}, face {face}");
            let laid = laid_as_asked(&name, &plain, &plain, at(first), expected(first));
            laid_as_asked(&name, &plain, &laid, at(second), expected(second));
        }
    }
}

/// The surface of the sign of that number, with its image.
fn sign_surface(solid: &Solid, number: usize) -> Surface {
    let surfaces = solid.surfaces(|_| None, &mut Budget::default()).unwrap();
    let mut found = surfaces.into_iter();
    let found = found.find(|(mark, _)| sign_of(*mark) == Some(number));
    found.expect("the sign").1
}

fn places(surface: &Surface, triangle: [usize; 3]) -> [DVec3; 3] {
    triangle.map(|at| surface.positions[at].as_dvec3())
}

/// Its least height: twice its area over its longest side.
fn height_of([a, b, c]: [DVec3; 3]) -> f64 {
    let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
    (b - a).cross(c - a).length() / longest
}

/// The least height of the triangles of a surface, in metres.
fn flattest(surface: &Surface) -> f64 {
    let heights = corners(surface).map(|triangle| height_of(places(surface, triangle)));
    heights.fold(f64::MAX, f64::min)
}

/// How the image of a sign goes in space, in each of its triangles large enough to be measured: the
/// way that the whole width of it goes, along its right, the whole height, down, and how much its
/// places rounded to the micrometre may change them, as a share.
fn stretches(surface: &Surface) -> Vec<(DVec3, DVec3, f64)> {
    let image = &surface.uv_sets[1];
    let large = corners(surface).filter(|&triangle| height_of(places(surface, triangle)) > 5e-4);
    large
        .map(|triangle| {
            let [a, b, c] = places(surface, triangle);
            let [p, q, r] = triangle.map(|at| image[at].as_dvec2());
            let (one, other) = (b - a, c - a);
            let (s, u) = (q - p, r - p);
            let det = s.x * u.y - u.x * s.y;
            (
                (one * u.y - other * s.y) / det,
                (other * s.x - one * u.x) / det,
                4e-6 / height_of([a, b, c]),
            )
        })
        .collect()
}

/// How wide a surface is where the plane at the height `y` cuts it.
fn wide_at(surface: &Surface, y: f64) -> f64 {
    let of_one = |triangle: [usize; 3]| {
        let at = places(surface, triangle);
        let mut cut = Vec::new();
        for side in 0..3 {
            let (p, q) = (at[side], at[(side + 1) % 3]);
            let (a, b) = (p.y - y, q.y - y);
            if (a < 0.0) != (b < 0.0) {
                cut.push(p.lerp(q, a / (a - b)));
            }
        }
        match cut[..] {
            [p, q] => p.distance(q),
            _ => 0.0,
        }
    };
    corners(surface).map(of_one).sum()
}

/// How a sign is expected in space.
#[derive(Clone, Copy, Debug)]
struct Expected {
    /// As wide as asked in each of its triangles, its right across its top: on a flat face, and
    /// round a turned shape whose radius does not change.
    exact: bool,
    /// Round a turned shape: its top along the rings, at the height of its middle as wide as asked to
    /// within the room, and down it leaning no more than that, in radians, as the sides of the faces.
    round: Option<(f64, f64, f64)>,
}

const FLAT_FACE: Expected = Expected {
    exact: true,
    round: None,
};

/// A sign of `size`, measured in space: as high as asked everywhere, no lean, as wide as asked as
/// expected.
#[track_caller]
fn measured(name: &str, surface: &Surface, size: [f64; 2], expected: Expected) {
    let stretches = stretches(surface);
    assert!(!stretches.is_empty(), "{name}: nothing to measure");
    for (across, down, rounding) in stretches {
        let room = 1e-3 + rounding;
        let high = across.cross(down).length() / across.length();
        assert!(
            (high - size[1]).abs() < room * size[1],
            "{name}: {high} high for {}",
            size[1]
        );
        if expected.exact {
            let wide = across.length();
            assert!(
                (wide - size[0]).abs() < room * size[0],
                "{name}: {wide} wide for {}",
                size[0]
            );
            let lean = across.normalize().dot(down.normalize());
            assert!(lean.abs() < room, "{name}: its sides lean by {lean}");
        }
        if let Some((_, _, most)) = expected.round {
            let lean = across.normalize().y;
            assert!(lean.abs() < room, "{name}: its top leans by {lean}");
            let round = DVec3::Y.cross(across.cross(down)).normalize();
            let lean = down.normalize().dot(round).abs().asin();
            assert!(lean < most + room, "{name}: it leans by {lean} down");
        }
    }
    if let Some((y, room, _)) = expected.round {
        let wide = wide_at(surface, y);
        assert!(
            (wide - size[0]).abs() < room,
            "{name}: {wide} wide at its middle for {}",
            size[0]
        );
    }
}

/// Laid as asked, the shape whole, no triangle without area in space, and the sign of that number
/// measured.
#[track_caller]
fn laid_as_asked(name: &str, plain: &Solid, on: &Solid, asked: Sign, expected: Expected) -> Solid {
    let laid = signed(on, asked);
    let count = laid.marks().iter().filter(|&&mark| mark >= SIGNS).count();
    let signs: f64 = (0..count)
        .map(|number| area(&sign_surface(&laid, number)))
        .sum();
    let made = area(&sign_surface(&laid, count - 1));
    let asked_area = asked.size[0] * asked.size[1];
    assert!(
        (made - asked_area).abs() < 0.3 * asked_area,
        "{name}: {made}"
    );
    whole(name, plain, &laid, signs);
    // Its places are rounded to the micrometre.
    let thinnest = flattest(&seen(&laid));
    assert!(thinnest > 1e-7, "{name}: a triangle {thinnest} m high");
    measured(name, &sign_surface(&laid, count - 1), asked.size, expected);
    laid
}

/// A pot, wider at its top, and a drum, along Y, their line ending on the axis, of that many sides.
fn pot(sides: Option<f64>) -> Solid {
    let line = [
        [0.0, 0.0, 0.0],
        [0.05, 0.0, 0.0],
        [0.12, 0.2, 0.0],
        [0.0, 0.2, 0.0],
    ];
    turned(&line, sides, Detail::Fine, &mut Budget::default()).unwrap()
}

fn drum_of(sides: Option<f64>) -> Solid {
    let line = [
        [0.0, -0.2, 0.0],
        [0.2, -0.2, 0.0],
        [0.2, 0.2, 0.0],
        [0.0, 0.2, 0.0],
    ];
    turned(&line, sides, Detail::Fine, &mut Budget::default()).unwrap()
}

/// A sign at the height `y` of a turned shape, in the middle of the face round it at `angle`
/// degrees, the radius of the shape being `radius` there and the faces `sides`, seen from the axis.
fn round_sign(angle: f64, y: f64, radius: f64, sides: f64, size: [f64; 2]) -> Sign {
    let (sin, cos) = angle.to_radians().sin_cos();
    let out = radius * (std::f64::consts::PI / sides).cos();
    sign([out * cos, y, out * sin], [cos, 0.0, sin], size)
}

/// Round a turned shape whose radius goes from `low` to `high` between two rings `apart`, at the
/// height `y`: the room of the width of a sign, a quarter of the difference between the widths of a
/// face on them, and how much the sides of a face lean.
fn tapered(y: f64, sides: f64, [low, high]: [f64; 2], apart: f64) -> Expected {
    let half = (std::f64::consts::PI / sides).sin() * (high - low).abs();
    Expected {
        exact: false,
        round: Some((y, half / 2.0 + 2e-4, (half / apart).atan())),
    }
}

/// Round a turned shape whose radius does not change, at the height `y`.
fn straight(y: f64) -> Expected {
    Expected {
        exact: true,
        round: Some((y, 1e-4, 1e-3)),
    }
}

#[test]
fn a_sign_on_a_lid_whose_line_ends_on_the_axis_is_laid() {
    for (name, plain, top, radius) in [
        ("drum", drum(), 0.2, 0.2),
        ("drum of 12 sides", drum_of(Some(12.0)), 0.2, 0.2),
        ("pot", pot(None), 0.2, 0.12),
        ("pot of 12 sides", pot(Some(12.0)), 0.2, 0.12),
        ("bottom of the pot", pot(None), 0.0, 0.05),
    ] {
        let way = if top > 0.0 { 1.0 } else { -1.0 };
        for (middle, size) in [
            ([0.0, 0.0], [0.6, 0.4]),
            ([0.0, 0.0], [0.3, 0.6]),
            ([0.2, -0.1], [0.4, 0.3]),
            ([-0.3, 0.25], [0.2, 0.2]),
        ] {
            let (middle, size) = (middle.map(|at| at * radius), size.map(|at| at * radius));
            let name = format!("{name}, {size:?} at {middle:?}");
            let asked = sign([middle[0], top, middle[1]], [0.0, way, 0.0], size);
            laid_as_asked(&name, &plain, &plain, asked, FLAT_FACE);
        }
    }
}

#[test]
fn a_second_sign_is_as_wide_as_asked_over_a_first() {
    // 52 sides: a room for 48 is wider.
    let plain = pot(None);
    let radius = |y: f64| 0.05 + 0.35 * y;
    let at = |angle: f64, y: f64| round_sign(angle, y, radius(y), 52.0, [0.06, 0.03]);
    let round = |y: f64| tapered(y, 48.0, [0.05, 0.12], 0.2);
    for (first, second) in [
        (0.05, 0.15),
        (0.15, 0.05),
        (0.05, 0.1),
        (0.1, 0.05),
        (0.1, 0.15),
    ] {
        for angle in [86.0, 87.0, 88.8, 90.5, 92.8] {
            let name = format!("pot, at {first} then at {second}, {angle} degrees round");
            let laid = laid_as_asked(&name, &plain, &plain, at(angle, first), round(first));
            laid_as_asked(&name, &plain, &laid, at(angle, second), round(second));
        }
    }
    // After a cut.
    for top in [0.12, 0.15, 0.19] {
        let cut = plain.cut([0.0, top, 0.0], [0.0, 1.0, 0.0], 0, &mut Budget::default());
        let cut = cut.unwrap().unwrap();
        for y in [0.05, 0.09] {
            if y + 0.015 > top {
                continue;
            }
            let name = format!("pot cut at {top}, at {y}");
            laid_as_asked(&name, &cut, &cut, at(88.8, y), round(y));
        }
    }
}

#[test]
fn a_sign_round_a_turned_shape_of_few_sides_does_not_lean() {
    // Straight, it is as asked on each face.
    for sides in [6.0, 12.0] {
        let plain = drum_of(Some(sides));
        for (face, y) in [(1.0, 0.1), (2.0, -0.1), (4.0, 0.0)] {
            let name = format!("drum of {sides} sides, face {face}, at {y}");
            let angle = (face + 0.5) * 360.0 / sides;
            let asked = round_sign(angle, y, 0.2, sides, [0.08, 0.05]);
            laid_as_asked(&name, &plain, &plain, asked, straight(y));
        }
    }
    // Wider at the top, it is as high as asked, its top along the rings.
    let plain = pot(Some(12.0));
    for y in [0.05, 0.1, 0.15] {
        for face in [1.0, 2.0, 3.0] {
            let name = format!("pot of 12 sides, face {face}, at {y}");
            let angle = (face + 0.5) * 30.0;
            let asked = round_sign(angle, y, 0.05 + 0.35 * y, 12.0, [0.03, 0.02]);
            let expected = tapered(y, 12.0, [0.05, 0.12], 0.2);
            laid_as_asked(&name, &plain, &plain, asked, expected);
        }
    }
    let line = [
        [0.0, 0.0, 0.0],
        [0.12, 0.0, 0.0],
        [0.07, 0.3, 0.0],
        [0.0, 0.3, 0.0],
    ];
    let foot = turned(&line, Some(6.0), Detail::Fine, &mut Budget::default()).unwrap();
    for off in [0.0, 0.01, -0.01] {
        let name = format!("six sides, off its middle by {off}");
        let (sin, cos) = 30_f64.to_radians().sin_cos();
        let out = 0.095 * cos;
        let point = [out * cos - off * sin, 0.15, out * sin + off * cos];
        let asked = sign(point, [cos, 0.0, sin], [0.03, 0.02]);
        let expected = tapered(0.15, 6.0, [0.07, 0.12], 0.3);
        laid_as_asked(&name, &foot, &foot, asked, expected);
    }
}

#[test]
fn a_sign_with_a_corner_near_a_side_leaves_no_triangle_without_area() {
    let plain = crate_box();
    for (point, width) in [([0.0, -0.2, -0.02], 0.03), ([-0.08, -0.2, 0.04], 0.02)] {
        let name = format!("{point:?}");
        let size = [width, width * 533.0 / 800.0];
        let asked = sign(point, [0.0, -1.0, 0.0], size);
        laid_as_asked(&name, &plain, &plain, asked, FLAT_FACE);
    }
}

#[test]
fn a_sign_leaving_a_piece_too_thin_for_a_file_is_refused_with_how_far_to_go() {
    let line = [
        [0.0, 0.0, 0.0],
        [0.02, 0.0, 0.0],
        [0.02, 3.0, 0.0],
        [0.0, 3.0, 0.0],
    ];
    let pole = turned(&line, None, Detail::Fine, &mut Budget::default()).unwrap();
    let under_top = |gap: f64| sign([0.0, 3.0 - gap - 0.05, 0.02], [0.0, 0.0, 1.0], [0.03, 0.1]);
    let thin = refused(&pole, under_top(1e-4));
    assert!(thin.contains("too thin for a file"), "{thin}");
    assert!(thin.contains("m or more from that point"), "{thin}");
    let expected = straight(3.0 - 0.01 - 0.05);
    laid_as_asked("a centimetre", &pole, &pole, under_top(0.01), expected);
}

#[test]
fn a_sign_all_round_is_refused_with_what_helps() {
    let plain = drum();
    let surface = seen(&plain);
    let mut rim: Vec<DVec3> = surface
        .positions
        .iter()
        .map(|at| at.as_dvec3())
        .filter(|at| (at.y - 0.2).abs() < 1e-6 && at.x.hypot(at.z) > 0.19)
        .collect();
    rim.sort_by(|a, b| a.z.atan2(a.x).total_cmp(&b.z.atan2(b.x)));
    rim.dedup_by(|a, b| a.distance(*b) < 1e-6);
    let next = rim.iter().cycle().skip(1);
    let round: f64 = rim.iter().zip(next).map(|(a, b)| a.distance(*b)).sum();

    let label = |width: f64| sign([-0.2, 0.0, 0.0], [-1.0, 0.0, 0.0], [width, 0.1]);
    let all_round = refused(&plain, label(round));
    assert!(all_round.contains("a little narrower"), "{all_round}");
    laid_as_asked(
        "narrower",
        &plain,
        &plain,
        label(round - 0.002),
        straight(0.0),
    );
}

/// The length of the pattern of a wall, in metres: 6.5 of them go round one of 1.2 m by 10 cm, and 5.5
/// round one of 1 m, so the last bit of what goes round tells how many are laid.
const BRICKS: f64 = 0.4;

/// Every vertex of a shape with signs is on a triangle of the one without, and has there the normal and the
/// pattern that it had, the parts under the signs too. The image of a sign goes on over it as the pattern
/// does, without a fold.
#[track_caller]
fn keeps_its_pattern(name: &str, plain: &Solid, laid: &Solid) {
    let before = plain.surface(Some(BRICKS), &mut Budget::default()).unwrap();
    let surfaces = laid.surfaces(|_| Some(BRICKS), &mut Budget::default());
    for (mark, after) in surfaces.unwrap() {
        for (index, place) in after.positions.iter().enumerate() {
            let place = place.as_dvec3();
            let (normal, uv) = (after.normals[index], after.uv_sets[0][index]);
            let was = corners(&before).any(|triangle| {
                let Some(shares) = shares_of(places(&before, triangle), place) else {
                    return false;
                };
                let (mut old_normal, mut old_uv) = (DVec3::ZERO, DVec2::ZERO);
                for (corner, share) in triangle.into_iter().zip(shares) {
                    old_normal += before.normals[corner].as_dvec3() * share;
                    old_uv += before.uv_sets[0][corner].as_dvec2() * share;
                }
                old_normal.normalize().distance(normal.as_dvec3()) < 1e-4
                    && old_uv.distance(uv.as_dvec2()) < 1e-5
            });
            assert!(was, "{name}, mark {mark}: {place} {normal} {uv}");
        }
        assert_eq!(after.uv_sets.len(), if mark >= SIGNS { 2 } else { 1 });
        if mark >= SIGNS {
            let on = |triangle: [usize; 3]| triangle.map(|at| after.uv_sets[0][at].as_dvec2());
            let size = |triangle: [usize; 3]| {
                let [a, b, c] = on(triangle);
                (b - a).perp_dot(c - a).abs()
            };
            let largest = corners(&after).max_by(|&a, &b| size(a).total_cmp(&size(b)));
            let largest = largest.expect("a triangle");
            let [a, b, c] = on(largest);
            let whole = (b - a).perp_dot(c - a);
            for (uv, image) in after.uv_sets[0].iter().zip(&after.uv_sets[1]) {
                let from = uv.as_dvec2() - a;
                let (u, v) = (from.perp_dot(c - a) / whole, (b - a).perp_dot(from) / whole);
                let [p, q, r] = largest.map(|at| after.uv_sets[1][at].as_dvec2());
                let expected = p + (q - p) * u + (r - p) * v;
                let far = expected.distance(image.as_dvec2());
                assert!(far < 1e-3, "{name}, mark {mark}: {image} for {expected}");
            }
        }
    }
}

/// Each corner's share of a place of a triangle, when it is on it.
fn shares_of([a, b, c]: [DVec3; 3], at: DVec3) -> Option<[f64; 3]> {
    let normal = (b - a).cross(c - a);
    let whole = normal.length_squared();
    if (at - a).dot(normal).abs() > 1e-5 * whole.sqrt() {
        return None;
    }
    let u = (at - a).cross(c - a).dot(normal) / whole;
    let v = (b - a).cross(at - a).dot(normal) / whole;
    let shares = [1.0 - u - v, u, v];
    shares.iter().all(|&share| share > -1e-3).then_some(shares)
}

#[test]
fn a_sign_leaves_the_pattern_around_it() {
    // A brick was cut askew under and beside these.
    for (width, height, point, size) in [
        (1.2, 1.0, [0.0, 0.1, 0.05], [0.4, 0.2]),
        (1.0, 0.5, [-0.273, 0.0, 0.05], [0.382, 0.2]),
    ] {
        let plain = panel(width, height, 0.1);
        let laid = signed(&plain, sign(point, [0.0, 0.0, 1.0], size));
        keeps_its_pattern(&format!("{width} x {height}"), &plain, &laid);
    }

    // A fixed list of numbers of chance, from 0 to 1.
    let mut state = 16_u64;
    let mut chance = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 40) as f64 / (1_u64 << 24) as f64
    };
    const TRIED: usize = 400;
    let mut count = 0;
    for tried in 0..TRIED {
        // Sizes by 5 cm, as they are written: many go round in a half of a pattern.
        let mut side = |least: f64, more: f64| (least + (chance() * more).floor()) * 0.05;
        let (width, height, deep) = (side(5.0, 25.0), side(5.0, 20.0), side(2.0, 6.0));
        let most = 0.65 * width.min(height);
        let size = [0; 2].map(|_| most * (0.3 + 0.7 * chance()));
        // However it is turned, it stays on its face.
        let reach = size[0].hypot(size[1]);
        let x = (width - reach) * (chance() - 0.5);
        let y = (height - reach) * (chance() - 0.5);
        let turn = 360.0 * chance();

        let mut plain = panel(width, height, deep);
        let front = [x, y, deep / 2.0];
        let straight = turned_sign(front, size, 0.0);
        let (kind, signs) = match tried % 5 {
            0 => ("straight", vec![straight]),
            1 => ("turned", vec![turned_sign(front, size, turn)]),
            2 => {
                let at = Some([-width / 2.0, height / 2.0, deep / 2.0]);
                plain = plain.laid(at, 30.0, &mut Budget::default()).unwrap();
                ("after :lay", vec![straight])
            }
            3 => {
                let behind = sign([x, y, -deep / 2.0], [0.0, 0.0, -1.0], size);
                ("on two faces", vec![straight, behind])
            }
            _ => {
                let half = [0.4 * size[0], size[1]];
                let beside = |by: f64| turned_sign([x + by * size[0], y, deep / 2.0], half, 0.0);
                ("two on one face", vec![beside(-0.25), beside(0.25)])
            }
        };
        let name = format!("{tried}, {kind}: {width} x {height} x {deep}, {size:?} at {front:?}");
        let laid = signs.into_iter().try_fold(plain.clone(), |solid, sign| {
            solid.sign(sign, &mut Budget::default())
        });
        // One whose outline passes a hair from a corner is refused, and says so.
        if let Ok(laid) = laid {
            keeps_its_pattern(&name, &plain, &laid);
            count += 1;
        }
    }
    assert!(count > TRIED * 9 / 10, "{count} are laid of {TRIED}");

    // Round a drum: its normals turn, and the pattern goes on over its faces.
    let round = drum();
    let lay = |at| round.laid(Some(at), 30.0, &mut Budget::default()).unwrap();
    for (name, plain) in [("drum", drum()), ("drum, laid", lay([0.0, 0.2, 0.2]))] {
        for turn in [0.0, 20.0] {
            let asked = turned_sign([0.0, 0.03, 0.2], [0.17, 0.09], turn);
            let laid = signed(&plain, asked);
            keeps_its_pattern(&format!("{name}, turned by {turn}"), &plain, &laid);
        }
    }
    // The picture starts at its +X: across that seam a sign is not one piece, and beside it it is.
    let at_seam = sign([0.2, 0.0, 0.0], [1.0, 0.0, 0.0], [0.08, 0.09]);
    let across = refused(&round, at_seam);
    assert!(across.contains("over the seam"), "{across}");
    let beside = sign([0.17, 0.0, 0.1], [0.866, 0.0, 0.5], [0.08, 0.09]);
    keeps_its_pattern("drum, beside its seam", &round, &signed(&round, beside));
}
