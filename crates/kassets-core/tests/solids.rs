//! The shapes of a script: closed, looking out, smooth where they have to be, and with a picture in
//! metres. The numbers that make nothing are refused in words.

use std::collections::HashMap;
use std::slice;
use std::time::Instant;

use kassets_core::exports::MADE_BY;
use kassets_core::glam::{Mat4, Vec2, Vec3};
use kassets_core::model::Surface;
use kassets_core::solids::{
    Axis, Bar, Budget, Detail, Open, Outline, Place, Refusal, Solid, cuboid, extruded, ring, skin,
    swept, turned,
};

const DETAILS: [Detail; 2] = [Detail::Fine, Detail::Light];

fn seen(solid: &Solid) -> Surface {
    solid.surface(None, &mut Budget::default()).unwrap()
}

fn soft(width: f64, depth: f64, y: f64, detail: Detail) -> Vec<[f64; 3]> {
    let outline = Outline {
        soft: 4.6,
        taper: 0.05,
        ..Outline::default()
    };
    ring(width, depth, y, outline, detail).unwrap()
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

/// An outline that turns in on itself.
const L: [[f64; 3]; 6] = [
    [0.0, 0.0, 0.0],
    [0.3, 0.0, 0.0],
    [0.3, 0.0, 0.1],
    [0.1, 0.0, 0.1],
    [0.1, 0.0, 0.3],
    [0.0, 0.0, 0.3],
];

/// One of each, and some that are harder.
fn each(detail: Detail) -> Vec<(&'static str, Solid)> {
    let budget = &mut Budget::default();
    let pad = [(0.04, 0.0), (0.0, 0.03), (0.01, 0.05), (0.08, 0.06)];
    let pad = pad.map(|(inset, y)| soft(0.4 - 2.0 * inset, 0.3 - 2.0 * inset, y, detail));
    // Round a circle, back to where it starts.
    let tube: Vec<_> = (0..=12)
        .map(|step| {
            let angle = (f64::from(step % 12) * 30.0).to_radians();
            let (r, y) = (0.2 + 0.03 * angle.cos(), 0.03 * angle.sin());
            soft(2.0 * r, 2.0 * r, y, detail)
        })
        .collect();
    let plate = ring(0.2, 0.25, 0.1, Outline::default(), detail).unwrap();
    let hub = [
        [0.03, 0.07, 0.0],
        [0.049, 0.07, 0.004],
        [0.052, 0.118, 0.012],
        [0.037, 0.141, 0.006],
        [0.0265, 0.141, 0.0],
    ];
    let ball: Vec<_> = (0..=12)
        .map(|step| {
            let angle = (f64::from(step) * 15.0 - 90.0).to_radians();
            let radius = if step % 12 == 0 { 0.0 } else { angle.cos() };
            [0.1 * radius, 0.1 * angle.sin(), 0.0]
        })
        .collect();
    let rod = Bar {
        widths: &[0.02],
        heights: &[0.02],
        round: 0.01,
        ends: 0.01,
        ..BEND
    };
    let frame = Bar {
        line: &[
            [0.0, 0.0, 0.0, 0.0],
            [0.3, 0.0, 0.0, 0.0],
            [0.3, 0.3, 0.0, 0.0],
        ],
        round: 0.0,
        ends: 0.0,
        ..BEND
    };
    vec![
        ("box", cuboid([0.4, 0.2, 0.3], 0.02, detail, budget)),
        ("sharp box", cuboid([0.4, 0.2, 0.3], 0.0, detail, budget)),
        ("round box", cuboid([0.2; 3], 0.1, detail, budget)),
        ("turned", turned(&hub, None, detail, budget)),
        ("ball", turned(&ball, None, detail, budget)),
        ("nut", turned(&hub, Some(6.0), detail, budget)),
        ("swept", swept(&BEND, detail, budget)),
        ("rod", swept(&rod, detail, budget)),
        ("frame", swept(&frame, detail, budget)),
        (
            "extruded",
            extruded(&plate, &[], 0.03, 0.004, detail, budget),
        ),
        ("L", extruded(&L, &[], 0.05, 0.01, detail, budget)),
        ("skin", skin(&pad, Open::None, budget)),
        ("tube", skin(&tube, Open::None, budget)),
    ]
    .into_iter()
    .map(|(name, made)| {
        let made = made.unwrap_or_else(|refusal| panic!("{name}, {detail:?}: {refusal}"));
        (name, made)
    })
    .collect()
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

/// Every normal is on the side its triangles show, and nothing is missing.
fn check(name: &str, surface: &Surface) {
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
        if out.length() < 1e-9 {
            continue;
        }
        for index in triangle {
            let normal = surface.normals[index];
            assert!(out.normalize().dot(normal) > 0.0, "{name}: {a} {b} {c}");
        }
    }
}

#[test]
fn each_shape_is_closed_and_looks_out() {
    for detail in DETAILS {
        for (name, solid) in each(detail) {
            let mirrored = solid.mirrored(Axis::X);
            let turned = solid.turned(Axis::Z, 30.0).unwrap().mirrored(Axis::Y);
            let warped = solid
                .warped(&mut Budget::default(), |[x, y, z]| {
                    Ok::<_, Refusal>([-x, y + x * x, z])
                })
                .unwrap();
            let true_volume = volume(&seen(&solid));
            for (how, solid) in [
                ("as made", &solid),
                ("mirrored", &mirrored),
                ("turned", &turned),
                ("warped", &warped),
            ] {
                let name = format!("{name}, {detail:?}, {how}");
                let surface = seen(solid);
                assert_eq!(surface.triangles.len(), solid.triangle_count(), "{name}");
                check(&name, &surface);
                assert_eq!(holes(&surface), 0, "{name}");
                // None of these changes how much it holds, but for the few faces of what was bent.
                let volume = volume(&surface);
                assert!(
                    (volume - true_volume).abs() < 0.1 * true_volume,
                    "{name}: {volume}, not {true_volume}"
                );
            }
        }
    }
    let budget = &mut Budget::default();
    let made = |solid: Solid| volume(&seen(&solid));
    let sharp = made(cuboid([0.4, 0.2, 0.3], 0.0, Detail::Fine, budget).unwrap());
    assert!((sharp - 0.024).abs() < 1e-6, "{sharp}");
    let l = made(extruded(&L, &[], 0.1, 0.0, Detail::Fine, budget).unwrap());
    assert!((l - 0.005).abs() < 1e-6, "{l}");

    // Whichever way a ring turns, and whichever ring is the first. An open end is a hole, and the
    // outside is still the outside.
    let low = soft(0.4, 0.3, 0.0, Detail::Fine);
    let high = soft(0.4, 0.3, 0.1, Detail::Fine);
    let back = |ring: &[[f64; 3]]| ring.iter().rev().copied().collect::<Vec<_>>();
    for rings in [
        [low.clone(), high.clone()],
        [high.clone(), low.clone()],
        [back(&low), back(&high)],
    ] {
        for (open, missing) in [
            (Open::None, 0),
            (Open::Start, 64),
            (Open::End, 64),
            (Open::Both, 128),
        ] {
            let surface = seen(&skin(&rings, open, budget).unwrap());
            check("an open skin", &surface);
            assert_eq!(holes(&surface), missing, "{open:?}");
            for (place, normal) in surface.positions.iter().zip(&surface.normals) {
                let out = Vec3::new(place.x, 0.0, place.z);
                assert!(normal.y.abs() > 0.99 || normal.dot(out) > 0.0, "{open:?}");
            }
        }
    }
}

/// How high [`dome`] is over a place.
fn over([x, _, z]: [f64; 3]) -> f64 {
    0.03 * (1.0 - (x / 0.2).powi(2) - (z / 0.15).powi(2))
}

/// A thin dome over the ground, its outside up, around the origin.
fn dome(open: Open) -> Solid {
    let rings = [1.0, 0.95, 0.8, 0.5, 0.2].map(|size| {
        let y = 0.03 * (1.0 - size * size);
        ring(0.4 * size, 0.3 * size, y, Outline::default(), Detail::Fine).unwrap()
    });
    skin(&rings, open, &mut Budget::default()).unwrap()
}

fn warped(solid: &Solid, function: impl Fn([f64; 3]) -> [f64; 3]) -> Solid {
    let function = |place| Ok::<_, Refusal>(function(place));
    solid.warped(&mut Budget::default(), function).unwrap()
}

/// Every triangle of a sheet that is still over the ground is seen from above, or every one from under.
fn looks(name: &str, solid: &Solid, up: bool) {
    let surface = seen(solid);
    check(name, &surface);
    for triangle in corners(&surface) {
        let [a, b, c] = triangle.map(|index| surface.positions[index]);
        let out = (b - a).cross(c - a).y;
        assert!((out > 0.0) == up, "{name}: {a} {b} {c}");
    }
}

/// The volume of a thin skin changes its sign long before the function mirrors anything.
#[test]
fn a_bent_open_skin_keeps_its_outside() {
    let open = dome(Open::Start);
    looks("as made", &open, true);
    // At 1 it is flat, and a bowl above.
    for bend in [-3.0, 0.5, 1.0, 1.5, 2.0, 5.0] {
        let bend = |p: [f64; 3]| [p[0], p[1] - bend * over(p), p[2]];
        looks("bent", &warped(&open, bend), true);
    }
    let bowl = |p: [f64; 3]| [p[0], p[1] - 3.0 * over(p), p[2]];
    let across = |[x, y, z]: [f64; 3]| [x, y + 2.0 * x * x, z];
    looks("bent across", &warped(&open, across), true);
    looks("open at both", &warped(&dome(Open::Both), bowl), true);

    // The side goes with the shape: warp after warp, and wherever it is put.
    let bent = warped(&open, bowl);
    let wider = |[x, y, z]: [f64; 3]| [2.0 * x, y, 3.0 * z];
    looks("warped again", &warped(&warped(&bent, wider), across), true);
    looks("the first one", &open, true);
    looks("in a mirror", &bent.mirrored(Axis::X), true);
    looks("upside down", &bent.mirrored(Axis::Y), false);
    let under = open.mirrored(Axis::Y);
    let bend = |p: [f64; 3]| [p[0], p[1] + 3.0 * over(p), p[2]];
    looks("bent in a mirror", &warped(&under, bend), false);
    let turned = open.turned(Axis::X, 180.0).unwrap();
    looks("bent once turned", &warped(&turned, bend), false);

    // A function that only knows one side of the skin is asked on that one. One that only knows the
    // skin fails no more than before.
    let calls = |solid: &Solid, knows: &dyn Fn(f64) -> bool| {
        let mut calls = 0;
        let made = solid.warped(&mut Budget::default(), |p| {
            calls += 1;
            // Its flat end is 1.2 mm under the true dome.
            if knows(p[1] - over(p)) {
                Ok(bowl(p))
            } else {
                Err(Refusal {
                    what: "not of the shape".to_owned(),
                    over_budget: false,
                    shapes: Vec::new(),
                })
            }
        });
        (made.unwrap(), calls)
    };
    // Those of the rings, and the middle of its closed end.
    let points = 5 * 64 + 1;
    let (made, asked) = calls(&open, &|_| true);
    looks("known everywhere", &made, true);
    assert!(asked <= points + 8, "{asked}");
    looks("known under it", &calls(&open, &|y| y < 2e-3).0, true);
    looks("known above it", &calls(&open, &|y| y > -2e-3).0, true);
    let (made, asked) = calls(&open, &|y| y.abs() < 2e-3);
    check("known nowhere else", &seen(&made));
    assert!(asked <= points + 16, "{asked}");
    // The volume of a closed one says its outside: nothing more is asked, but the middle
    // of the other end.
    let mut asked = 0;
    let bend = |[x, y, z]: [f64; 3]| {
        asked += 1;
        Ok::<_, Refusal>([x, y + 0.2 * x * x, z])
    };
    let made = dome(Open::None).warped(&mut Budget::default(), bend);
    assert!(volume(&seen(&made.unwrap())) > 0.0);
    assert_eq!(asked, points + 1);
}

#[test]
fn a_warp_that_mirrors_keeps_the_outside_out() {
    let open = dome(Open::Start);
    let left = |[x, y, z]: [f64; 3]| [-x, y, z];
    let down = |[x, y, z]: [f64; 3]| [x, -y, z];
    let bowl = |p: [f64; 3]| [p[0], p[1] - 3.0 * over(p), p[2]];
    looks("left", &warped(&open, left), true);
    looks("down", &warped(&open, down), false);
    looks("down twice", &warped(&warped(&open, down), down), true);
    looks("left and down", &warped(&warped(&open, left), down), false);
    // With a bend, the volume has the sign of the other side.
    looks("bent, left", &warped(&open, |p| left(bowl(p))), true);
    looks("bent, down", &warped(&open, |p| down(bowl(p))), false);
    looks("bent then down", &warped(&warped(&open, bowl), down), false);
    looks(
        "put, then bent",
        &warped(&open.mirrored(Axis::Z), bowl),
        true,
    );
    // A closed one holds as much as before.
    let closed = dome(Open::None);
    let [before, after] = [&closed, &warped(&closed, down)].map(|solid| volume(&seen(solid)));
    assert!(before > 0.0 && (before - after).abs() < 1e-6, "{after}");

    // Mirrored on a part of it only, the volume tells, as it does for a shape just made.
    let aside = open.moved([0.1, 0.0, 0.0]).unwrap();
    let folded = seen(&warped(&aside, |[x, y, z]| [x.abs(), y, z]));
    let up: f32 = corners(&folded)
        .map(|triangle| {
            let [a, b, c] = triangle.map(|index| folded.positions[index]);
            (b - a).cross(c - a).y
        })
        .sum();
    assert!(up > 0.0, "{up}");
    // Without a thickness left, nothing tells.
    for thin in [0.0, 1e-9] {
        let flat = |[x, y, z]: [f64; 3]| Ok::<_, Refusal>([x, y * thin, z]);
        let refused = open.warped(&mut Budget::default(), flat).unwrap_err();
        assert!(refused.what.contains("no thickness"), "{refused}");
    }
}

#[test]
fn a_radius_rounds_its_corner() {
    let budget = &mut Budget::default();
    let line = [
        [0.0, 0.0, 0.0],
        [0.05, 0.0, 0.01],
        [0.05, 0.1, 0.0],
        [0.0, 0.1, 0.0],
    ];
    let solid = seen(&turned(&line, None, Detail::Fine, budget).unwrap());
    let place = |p: &Vec3| (p.x.hypot(p.z), p.y);
    let in_corner = |&(r, y): &(f32, f32)| r > 0.0401 && y < 0.0099;
    let around: Vec<_> = solid.positions.iter().map(place).collect();
    assert!(around.iter().any(in_corner));
    for (r, y) in around.iter().copied().filter(in_corner) {
        let far = (r - 0.04).hypot(y - 0.01);
        assert!((far - 0.01).abs() < 2e-6, "{r} {y}");
    }
    // The other corner has no radius.
    assert!(around.iter().any(|(r, y)| *r > 0.049_99 && *y > 0.099_99));
    // No face is farther from the true curve than it says.
    for (detail, most) in [(Detail::Fine, 0.000_251), (Detail::Light, 0.001_001)] {
        let ball = seen(&cuboid([0.2; 3], 0.1, detail, budget).unwrap());
        for triangle in corners(&ball) {
            let [a, b, c] = triangle.map(|index| ball.positions[index]);
            for (p, q) in [(a, b), (b, c)] {
                assert!((p.length() - 0.1).abs() < 2e-6, "{p}");
                let is_across = p.y != q.y && (p.x * q.z - p.z * q.x).abs() > 1e-6;
                let deep = 0.1 - ((p + q) / 2.0).length();
                assert!(is_across || deep < most, "{detail:?}: {deep}");
            }
        }
    }

    // The middle of the line of a bar goes round its corner too.
    let bar = seen(&swept(&BEND, Detail::Fine, budget).unwrap());
    let outer = bar.positions.iter().map(|p| (p.x - 0.15, p.y - 0.05));
    let outer = outer.filter(|(x, y)| *x > 0.002 && *y < -0.002);
    let far = outer.map(|(x, y)| x.hypot(y)).fold(0.0, f32::max);
    assert!((far - 0.06).abs() < 0.0003, "{far}");
    // A corner without a radius keeps the thickness of the bar on both sides.
    let frame = Bar {
        line: &[
            [0.0, 0.0, 0.0, 0.0],
            [0.3, 0.0, 0.0, 0.0],
            [0.3, 0.3, 0.0, 0.0],
        ],
        widths: &[0.02],
        round: 0.0,
        ends: 0.0,
        ..BEND
    };
    let frame = volume(&seen(&swept(&frame, Detail::Fine, budget).unwrap()));
    assert!((frame - 0.6 * 0.02 * 0.02).abs() < 1e-7, "{frame}");
    // A size in the middle of a list is there on a straight bar.
    let paddle = Bar {
        line: &[[0.0, 0.0, 0.0, 0.0], [0.3, 0.0, 0.0, 0.0]],
        widths: &[0.02, 0.06, 0.02],
        ..BEND
    };
    let paddle = seen(&swept(&paddle, Detail::Fine, budget).unwrap());
    let wide = paddle.positions.iter().map(|p| p.z).fold(0.0, f32::max);
    assert!((wide - 0.03).abs() < 2e-6, "{wide}");
}

#[test]
fn the_light_detail_has_fewer_triangles_in_the_same_size() {
    let size = |surface: &Surface| {
        let points = surface.positions.iter().copied();
        let low = points.clone().reduce(Vec3::min).unwrap();
        (low, points.reduce(Vec3::max).unwrap())
    };
    for ((name, fine), (_, light)) in each(Detail::Fine).into_iter().zip(each(Detail::Light)) {
        let (fine, light) = (seen(&fine), seen(&light));
        let (more, less) = (fine.triangles.len(), light.triangles.len());
        println!("{name}: {more} triangles, {less} in light");
        // Six sides were asked for, and a sharp box has nothing to leave out.
        let is_same = matches!(name, "sharp box" | "frame");
        assert!(less < more || (is_same && less == more), "{name}");
        let ((a, b), (c, d)) = (size(&fine), size(&light));
        let far = (a - c).abs().max((b - d).abs()).max_element();
        assert!(far < 0.0025, "{name}: {far}");
    }
}

#[test]
fn an_edge_over_40_degrees_stays_sharp() {
    // The angle between the normals and the faces, at most.
    let bend = |sides: f64| {
        let line = [[0.1, 0.0, 0.0], [0.1, 0.2, 0.0]];
        let made = turned(&line, Some(sides), Detail::Fine, &mut Budget::default());
        let surface = seen(&made.unwrap());
        let mut most = 0.0_f32;
        for triangle in corners(&surface) {
            let [a, b, c] = triangle.map(|index| surface.positions[index]);
            let out = (b - a).cross(c - a).normalize();
            for index in triangle {
                let normal = surface.normals[index];
                most = most.max(out.dot(normal).min(1.0).acos().to_degrees());
                // The ends are flat, however round it is.
                assert!(normal.y.abs() < 0.01 || normal.y.abs() > 0.999, "{normal}");
            }
        }
        most
    };
    // 45 degrees, then 36: half of it on each side.
    assert!(bend(8.0) < 0.1, "{}", bend(8.0));
    assert!((bend(10.0) - 18.0).abs() < 0.1, "{}", bend(10.0));

    // What is made round is round, however few its faces: its normals turn with it.
    let line = [[0.004, 0.0, 0.0], [0.004, 0.1, 0.0]];
    let pin = seen(&turned(&line, None, Detail::Light, &mut Budget::default()).unwrap());
    for (place, normal) in pin.positions.iter().zip(&pin.normals) {
        let out = Vec3::new(place.x, 0.0, place.z).normalize();
        assert!(
            normal.y.abs() > 0.999 || normal.dot(out) > 0.999,
            "{normal}"
        );
    }
}

/// How far the picture is from its true size: the lengths of the sides of the triangles, and
/// whether it is seen as in a mirror.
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
        // Counter-clockwise is what is seen, and V goes down.
        is_reversed |= (j - i).perp_dot(k - i) > 1e-9;
    }
    (worst, is_reversed)
}

/// How much of the picture is on the shape, for its area.
fn share(surface: &Surface) -> f32 {
    let (mut shape, mut laid) = (0.0, 0.0);
    for triangle in corners(surface) {
        let [a, b, c] = triangle.map(|index| surface.positions[index]);
        let [i, j, k] = triangle.map(|index| surface.uv_sets[0][index]);
        shape += (b - a).cross(c - a).length();
        laid += (j - i).perp_dot(k - i).abs();
    }
    laid / shape
}

#[test]
fn the_picture_is_in_metres_on_every_shape() {
    let budget = &mut Budget::default();
    // What can be unrolled is as long on the picture as it is, everywhere.
    let line = [[0.1, 0.0, 0.0], [0.1, 0.2, 0.0]];
    let straight = Bar {
        line: &[[0.0, 0.0, 0.0, 0.0], [0.3, 0.1, 0.0, 0.0]],
        widths: &[0.05],
        ends: 0.0,
        ..BEND
    };
    let rings = [0.0, 0.1].map(|y| soft(0.4, 0.3, y, Detail::Fine));
    let flat = [
        ("box", cuboid([0.4, 0.2, 0.3], 0.0, Detail::Fine, budget)),
        ("turned", turned(&line, None, Detail::Fine, budget)),
        ("swept", swept(&straight, Detail::Fine, budget)),
        (
            "extruded",
            extruded(&L, &[], 0.05, 0.0, Detail::Fine, budget),
        ),
        ("skin", skin(&rings, Open::None, budget)),
    ];
    for (name, solid) in flat {
        let solid = solid.unwrap();
        let far = solid.moved([1.0, 2.0, 3.0]).unwrap();
        for solid in [&solid, &far, &solid.mirrored(Axis::Z)] {
            let (worst, is_reversed) = picture(&seen(solid));
            assert!(worst < 0.01, "{name}: {worst}");
            assert!(!is_reversed, "{name}");
        }
        // Twice as large, it holds the picture twice as many times.
        let double = |[x, y, z]: [f64; 3]| Ok::<_, Refusal>([2.0 * x, 2.0 * y, 2.0 * z]);
        let (worst, is_reversed) = picture(&seen(&solid.warped(budget, double).unwrap()));
        assert!(worst < 0.01 && !is_reversed, "{name}, warped: {worst}");
    }
    // The others are stretched a little here and there, and neither much nor seen in a mirror.
    for detail in DETAILS {
        for (name, solid) in each(detail) {
            let surface = seen(&solid);
            let share = share(&surface);
            println!("{name}, {detail:?}: {share} of its area");
            assert!((share - 1.0).abs() < 0.12, "{name}, {detail:?}: {share}");
            assert!(!picture(&surface).1, "{name}, {detail:?}");
        }
    }

    // Round the shape, a pattern meets itself.
    let pipe = turned(&line, None, Detail::Fine, budget).unwrap();
    let surface = pipe.surface(Some(0.06), budget).unwrap();
    let mut us = Vec::new();
    for (index, place) in surface.positions.iter().enumerate() {
        let is_side = surface.normals[index].y.abs() < 0.5;
        if is_side && place.x > 0.099_99 && place.z == 0.0 {
            us.push(surface.uv_sets[0][index].x / 0.06);
        }
    }
    us.sort_by(f32::total_cmp);
    let whole = us[us.len() - 1] - us[0];
    assert!((whole - 10.0).abs() < 0.001, "{whole}: {us:?}");
}

/// Of what goes round a standing shape: how long its picture is, and the largest and the smallest
/// share by which it is wider than in metres.
fn laid_round(solid: &Solid, pattern: Option<f64>) -> (f32, [f32; 2]) {
    let metres = seen(solid);
    let laid = solid.surface(pattern, &mut Budget::default()).unwrap();
    let mut us = Vec::new();
    let mut shares = Vec::new();
    for (index, normal) in metres.normals.iter().enumerate() {
        let [u, true_u] = [&laid, &metres].map(|surface| surface.uv_sets[0][index].x);
        // The ends look up and down.
        if normal.y.abs() < 0.7 {
            us.push(u);
            if true_u.abs() > 0.01 {
                shares.push(u / true_u);
            }
        }
    }
    for list in [&mut us, &mut shares] {
        list.sort_by(f32::total_cmp);
    }
    let last = |list: &[f32]| list[list.len() - 1];
    (last(&us) - us[0], [last(&shares), shares[0]])
}

#[test]
fn a_thin_shape_keeps_the_metres_of_its_picture() {
    let budget = &mut Budget::default();
    let line = [[0.04, 0.0, 0.0], [0.04, 0.6, 0.0]];
    let bar = Bar {
        line: &[[0.0, 0.0, 0.0, 0.0], [0.0, 0.6, 0.0, 0.0]],
        widths: &[0.05],
        heights: &[0.05],
        round: 0.0,
        ends: 0.0,
        ..BEND
    };
    let rounded = Bar {
        round: 0.012,
        ends: 0.01,
        ..bar
    };
    for detail in DETAILS {
        for (name, solid, is_unrolled) in [
            ("cylinder", turned(&line, None, detail, budget), true),
            ("bar", swept(&bar, detail, budget), true),
            ("rounded bar", swept(&rounded, detail, budget), false),
        ] {
            let solid = solid.unwrap();
            for solid in [&solid, &solid.mirrored(Axis::X)] {
                let surface = solid.surface(Some(1.0), budget).unwrap();
                let (worst, is_reversed) = picture(&surface);
                println!("{name}, {detail:?}: {worst} from its metres");
                // No side is stretched, the last one before the seam included.
                assert!(!is_unrolled || worst < 0.01, "{name}, {detail:?}: {worst}");
                assert!(worst < 0.5 && !is_reversed, "{name}, {detail:?}: {worst}");
                assert_eq!(surface.uv_sets, seen(solid).uv_sets, "{name}, {detail:?}");
            }
        }
    }
}

#[test]
fn a_wide_shape_still_meets_itself() {
    let budget = &mut Budget::default();
    let line = [[0.1, 0.0, 0.0], [0.1, 0.2, 0.0]];
    let pipe = turned(&line, None, Detail::Fine, budget).unwrap();
    let around = laid_round(&pipe, None).0;
    // From just over the limit, under which it keeps its metres.
    for (patterns, times) in [
        (0.74, None),
        (0.76, Some(1.0)),
        (1.0, Some(1.0)),
        (1.4, Some(1.0)),
        (1.6, Some(2.0)),
        (10.3, Some(10.0)),
    ] {
        let pattern = around / patterns;
        for solid in [&pipe, &pipe.mirrored(Axis::X)] {
            let (whole, [most, least]) = laid_round(solid, Some(f64::from(pattern)));
            let held = whole / pattern;
            let wanted = times.unwrap_or(patterns);
            assert!((held - wanted).abs() < 0.001, "{patterns}: {held}");
            assert!(
                most < 1.5 && least > 1.0 / 1.5,
                "{patterns}: {least} to {most}"
            );
        }
    }
}

/// Were each ring to choose for itself, the picture would lean between one that is stretched and one
/// that is not.
#[test]
fn a_cone_is_laid_in_one_way_from_end_to_end() {
    let budget = &mut Budget::default();
    let line = [
        [0.15, 0.0, 0.0],
        [0.11, 0.1, 0.0],
        [0.09, 0.2, 0.0],
        [0.05, 0.3, 0.0],
    ];
    let cone = turned(&line, None, Detail::Fine, budget).unwrap();
    // It is 0.63 m round in the mean, 0.94 at its foot and 0.31 at its top: with both patterns, one of
    // its ends is over the limit and the other one under.
    let around = laid_round(&cone, None).0;
    assert!((around - 0.63).abs() < 0.02, "{around}");
    for (pattern, whole) in [(0.95, around), (0.7, 0.7)] {
        let (held, [most, least]) = laid_round(&cone, Some(pattern));
        assert!((held - whole).abs() < 0.001, "{pattern}: {held}");
        assert!(most - least < 0.001, "{pattern}: {least} to {most}");
    }
}

#[test]
fn a_shape_that_cannot_be_says_why() {
    const FINE: Detail = Detail::Fine;
    let refused = |made: Result<Solid, Refusal>| made.err().map(|refusal| refusal.what);
    let budget = Budget::default;
    let a_box = |sides, round| refused(cuboid(sides, round, FINE, &mut budget()));
    let a_turned = |line: &[[f64; 3]], sides| refused(turned(line, sides, FINE, &mut budget()));
    let a_bar = |bar: Bar| refused(swept(&bar, FINE, &mut budget()));
    let a_plate = |outline: &[[f64; 3]], height, round| {
        refused(extruded(outline, &[], height, round, FINE, &mut budget()))
    };
    let a_skin = |rings: &[Vec<[f64; 3]>]| refused(skin(rings, Open::None, &mut budget()));
    let a_ring = |width, outline| {
        let made = ring(width, 0.1, 0.0, outline, FINE);
        made.err().map(|refusal| refusal.what)
    };

    let line = [[0.0, 0.0, 0.0], [0.05, 0.0, 0.0], [0.05, 0.1, 0.0]];
    let with = |radius: f64| {
        let mut line = line;
        line[1][2] = radius;
        line
    };
    let square = [0.0, 0.1].map(|y| soft(0.1, 0.1, y, FINE));
    let mut odd = square.to_vec();
    odd[1].pop();
    let mut broken = square.to_vec();
    broken[1][4][0] = f64::NAN;
    let back = [
        [0.0, 0.0, 0.0, 0.0],
        [0.2, 0.0, 0.0, 0.0],
        [0.1, 0.0, 0.0, 0.0],
    ];
    let tight = [
        [0.0, 0.0, 0.0, 0.0],
        [0.1, 0.0, 0.0, 0.08],
        [0.1, 0.1, 0.0, 0.08],
        [0.2, 0.1, 0.0, 0.0],
    ];
    let bow = [
        [0.0, 0.0, 0.0],
        [0.1, 0.0, 0.1],
        [0.1, 0.0, 0.0],
        [0.0, 0.0, 0.2],
    ];
    let mut slope = L;
    slope[3][1] = 0.2;
    let soft_of = |soft| Outline {
        soft,
        ..Outline::default()
    };
    let sides_of = |sides| Outline {
        sides: Some(sides),
        ..Outline::default()
    };
    let cases = [
        (a_box([0.0, 1.0, 1.0], 0.0), "the width is 0"),
        (a_box([1.0, -2.0, 1.0], 0.0), "the height is -2"),
        (
            a_box([1.0, 1.0, f64::NAN], 0.0),
            "the depth is not a number",
        ),
        (
            a_box([f64::INFINITY, 1.0, 1.0], 0.0),
            "the width is infinite",
        ),
        (a_box([1e300, 1.0, 1.0], 0.0), "the width is 1e300"),
        (a_box([1e-9, 1.0, 1.0], 0.0), "the width is 1e-9"),
        (
            a_box([1.0, 0.1, 1.0], 0.2),
            "\"round\" is 0.2, and there is room for 0.05",
        ),
        (a_box([1.0, 1.0, 1.0], -0.1), "\"round\" is -0.1"),
        (
            a_turned(&[], None),
            "at least 2 points are asked for, and here are 0",
        ),
        (a_turned(&line, Some(1e9)), "\"sides\" is 1e9"),
        (a_turned(&line, Some(6.5)), "\"sides\" is 6.5"),
        (a_turned(&line, Some(f64::NAN)), "\"sides\" is not a number"),
        (a_turned(&line, Some(2.0)), "\"sides\" is 2"),
        (
            a_turned(&with(0.06), None),
            "the radius of point 2 is 0.06, and there is room for 0.05",
        ),
        (
            a_turned(&with(f64::NAN), None),
            "the radius of point 2 is not a number",
        ),
        (
            a_turned(&[[-1.0, 0.0, 0.0], [1.0, 1.0, 0.0]], None),
            "axis of point 1 is -1",
        ),
        (
            a_turned(&[[0.0, 0.0, 0.0], [0.0, 1.0, 0.0]], None),
            "all on the axis",
        ),
        (a_turned(&[[0.1, 0.0, 0.0]; 3], None), "in one place"),
        (
            a_turned(&[[0.1, 0.0, 0.0], [0.2, 0.0, 0.0]], None),
            "no thickness",
        ),
        (
            a_bar(Bar {
                line: &back,
                ..BEND
            }),
            "goes back on itself at point 2",
        ),
        (
            a_bar(Bar {
                line: &tight,
                ..BEND
            }),
            "the radii of points 2 and 3 need 0.16",
        ),
        (
            a_bar(Bar {
                line: &[[0.0; 4]; 2],
                ..BEND
            }),
            "in one place",
        ),
        (
            a_bar(Bar {
                side: [0.0; 3],
                ..BEND
            }),
            "the side goes nowhere",
        ),
        (
            a_bar(Bar {
                side: [1.0, 0.0, 0.0],
                ..BEND
            }),
            "goes the way of its side",
        ),
        (
            a_bar(Bar {
                widths: &[],
                ..BEND
            }),
            "the list of the widths is empty",
        ),
        (
            a_bar(Bar {
                heights: &[0.02, 0.0],
                ..BEND
            }),
            "height 2 of the list is 0",
        ),
        (
            a_bar(Bar {
                round: 0.02,
                ..BEND
            }),
            "\"round\" is 0.02, and there is room for 0.01",
        ),
        (
            a_bar(Bar { ends: 0.02, ..BEND }),
            "the rounding of the ends is 0.02",
        ),
        (a_plate(&L[..2], 0.1, 0.0), "at least 3 points"),
        (a_plate(&L, 0.0, 0.0), "the height is 0"),
        (a_plate(&L, 0.2, 0.09), "there is room for 0.05 at point 2"),
        (
            a_plate(&slope, 0.1, 0.0),
            "not flat: point 1 is at the height 0 and point 4 at 0.2",
        ),
        (a_plate(&bow, 0.1, 0.0), "crosses itself"),
        (a_plate(&[[0.1; 3]; 5], 0.1, 0.01), "no area"),
        (a_skin(&[]), "at least 2 rings"),
        (
            a_skin(&[Vec::new(), Vec::new()]),
            "at least 3 points in a ring",
        ),
        (a_skin(&odd), "the first has 64, and ring 2 has 63"),
        (
            a_skin(&broken),
            "in ring 2, a number of point 5 is not a number",
        ),
        (
            a_skin(&[square[0].clone(), square[0].clone()]),
            "no thickness",
        ),
        (a_ring(-0.1, Outline::default()), "the width is -0.1"),
        (a_ring(0.1, soft_of(0.0)), "\"soft\" is 0"),
        (a_ring(0.1, soft_of(f64::NAN)), "\"soft\" is not a number"),
        (
            a_ring(
                0.1,
                Outline {
                    taper: 1.0,
                    ..Outline::default()
                },
            ),
            "\"taper\" is 1",
        ),
        (a_ring(0.1, sides_of(1e9)), "\"sides\" is 1e9"),
    ];
    let wrong: Vec<_> = cases
        .iter()
        .filter(|(said, wanted)| !said.as_ref().is_some_and(|said| said.contains(wanted)))
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");

    // Placed or warped.
    let cube = cuboid([0.1; 3], 0.0, FINE, &mut budget()).unwrap();
    let says = |made: Result<Solid, Refusal>, wanted: &str| {
        let said = refused(made).unwrap_or_default();
        assert!(said.contains(wanted), "{said}, not {wanted}");
    };
    says(
        cube.moved([0.0, f64::NAN, 0.0]),
        "the second number is not a number",
    );
    says(cube.turned(Axis::X, f64::INFINITY), "the angle is infinite");
    let warped = |to: [f64; 3]| cube.warped(&mut budget(), |_| Ok(to));
    says(
        warped([0.0, 0.0, f64::NAN]),
        "the function gives back is not a number",
    );
    says(warped([0.0; 3]), "no thickness");
    // What the script itself fails with comes back as it is.
    #[derive(Debug)]
    struct Stopped(#[allow(dead_code)] Option<Refusal>);
    impl From<Refusal> for Stopped {
        fn from(refusal: Refusal) -> Self {
            Self(Some(refusal))
        }
    }
    let stopped = cube.warped(&mut budget(), |_| Err(Stopped(None)));
    assert!(matches!(stopped, Err(Stopped(None))));
}

/// Whatever the numbers are, a shape is made or refused: no panic, and no number that is not one.
#[test]
fn any_numbers_make_a_shape_or_a_refusal() {
    const NUMBERS: [f64; 20] = [
        0.1,
        0.2,
        0.05,
        0.01,
        0.3,
        -0.1,
        1.0,
        0.0,
        -0.0,
        1e-12,
        1e-6,
        3e-6,
        1e-5,
        0.099_999_9,
        3.0,
        1e6,
        -1e6,
        1e300,
        f64::NAN,
        f64::INFINITY,
    ];
    let mut state = 1_u64;
    let mut below = |most: usize| {
        state = state.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
        (state >> 33) as usize % most
    };
    let mut made = 0;
    for round in 0..60_000 {
        // The first ones are the usual ones, most of the time: the others are refused at once.
        let usual = if round % 3 == 0 { NUMBERS.len() } else { 15 };
        let mut n = || NUMBERS[below(usual)];
        let detail = DETAILS[round % 2];
        let budget = &mut Budget {
            triangles: 3_000,
            ..Budget::default()
        };
        let points: Vec<[f64; 4]> = (0..3 + round % 4).map(|_| [n(), n(), n(), n()]).collect();
        let short: Vec<[f64; 3]> = points.iter().map(|&[x, y, z, _]| [x, y, z]).collect();
        let solid = match round % 5 {
            0 => cuboid([n(), n(), n()], n(), detail, budget),
            1 => turned(&short, (n() > 0.1).then(&mut n), detail, budget),
            2 => {
                let bar = Bar {
                    line: &points,
                    side: [n(), n(), n()],
                    widths: &[n(), n(), n()],
                    heights: &[n()],
                    round: n(),
                    ends: n(),
                };
                swept(&bar, detail, budget)
            }
            3 => {
                let flat: Vec<_> = short.iter().map(|&[x, _, z]| [x, 0.0, z]).collect();
                // Half of them with a hole: the outline, smaller, which may be in it or not.
                let hole = flat
                    .iter()
                    .map(|&[x, y, z]| [0.5 * x, y, 0.5 * z])
                    .collect();
                let holes = if round % 10 == 8 { vec![hole] } else { vec![] };
                extruded(&flat, &holes, n(), n(), detail, budget)
            }
            _ => {
                let other = points.iter().map(|&[x, y, z, w]| [w, x, y + z]).collect();
                skin(&[short, other], Open::None, budget)
            }
        };
        let solid = solid.and_then(|solid| {
            let to = [n(), n(), n()];
            solid.warped(budget, |[x, y, z]| Ok([x + to[0] * y, y, z + to[1]]))
        });
        let surface = solid.and_then(|solid| solid.surface(Some(0.1), budget));
        if let Ok(surface) = surface {
            made += 1;
            let mut vectors = surface.positions.iter().chain(&surface.normals);
            assert!(vectors.all(|v| v.is_finite()), "{round}");
            assert!(
                surface.uv_sets[0].iter().all(|uv| uv.is_finite()),
                "{round}"
            );
        }
    }
    println!("{made} were made");
    assert!(made > 1_000, "{made}");
}

#[test]
fn too_many_triangles_are_refused_before_they_are_made() {
    let small = || Budget {
        triangles: 1_000,
        ..Budget::default()
    };
    let line: Vec<_> = (0..500).map(|i| [0.1, f64::from(i) * 0.01, 0.0]).collect();
    let start = Instant::now();
    let mut budget = Budget::default();
    let refusal = turned(&line, Some(10_000.0), Detail::Fine, &mut budget).unwrap_err();
    assert!(refusal.over_budget);
    let wanted = "it would make 10,000,000 triangles, and 2,000,000 may still be made";
    assert_eq!(refusal.what, wanted);
    // Nothing was taken for what was not made.
    assert_eq!(budget, Budget::default());
    assert!(start.elapsed().as_millis() < 100, "{:?}", start.elapsed());

    let mut budget = Budget {
        bytes: 10_000,
        ..Budget::default()
    };
    let refusal = turned(&line, None, Detail::Fine, &mut budget).unwrap_err();
    assert!(
        refusal.over_budget && refusal.what.contains("memory"),
        "{refusal}"
    );

    // Shape after shape, it is the same budget; and a warp makes a shape.
    let mut budget = small();
    let mut made = Vec::new();
    let last = loop {
        match cuboid([0.1; 3], 0.0, Detail::Fine, &mut budget) {
            Ok(solid) => made.push(solid),
            Err(refusal) => break refusal,
        }
        assert!(made.len() < 1_000, "it never ends");
    };
    assert!(last.over_budget);
    let mut calls = 0;
    let warped = made[0].warped(&mut budget, |place| {
        calls += 1;
        Ok::<_, Refusal>(place)
    });
    assert!(warped.unwrap_err().over_budget);
    assert_eq!(calls, 0);
    // Placing it costs nothing, and giving it out does.
    assert!(made[0].moved([1.0, 0.0, 0.0]).is_ok());
    budget.triangles = 11;
    assert!(made[0].surface(None, &mut budget).unwrap_err().over_budget);
}

#[test]
fn what_is_done_to_a_shape_is_done_in_order() {
    let cube = cuboid([0.2, 0.4, 0.6], 0.0, Detail::Fine, &mut Budget::default()).unwrap();
    let placed = cube
        .moved([1.0, 0.0, 0.0])
        .and_then(|solid| solid.turned(Axis::Y, 90.0))
        .unwrap()
        .mirrored(Axis::Z);
    let middle = |solid: &Solid| {
        let surface = seen(solid);
        surface.positions.iter().sum::<Vec3>() / surface.positions.len() as f32
    };
    // +X goes to -Z, then to +Z in the mirror.
    assert!(middle(&placed).distance(Vec3::Z) < 1e-6);
    assert!(middle(&cube).length() < 1e-6, "the first one was moved");

    // A part is placed by the same steps.
    let step = Place::HERE.moved([1.0, 0.0, 0.0]).unwrap();
    let step = step.turned(Axis::Y, 90.0).unwrap().mirrored(Axis::Z);
    let holder = Place::HERE.moved([0.0, 3.0, 0.0]).unwrap();
    let matrix = step.inside(&holder).matrix();
    let at = matrix.transform_point3(Vec3::ZERO);
    assert!(at.distance(Vec3::new(0.0, 3.0, 1.0)) < 1e-6, "{at}");
    assert_eq!(Place::HERE.matrix(), Mat4::IDENTITY);
}

/// The volume of a closed skin is that of the triangles that are drawn: a bend moves the middle of an
/// end away from the mean of its ring, and a corner of an end away from the flat of the others.
#[test]
fn a_bent_closed_skin_keeps_its_outside() {
    let holds = |name: &str, solid: &Solid| {
        let surface = seen(solid);
        check(name, &surface);
        let volume = volume(&surface);
        assert!(volume > 0.0, "{name}: {volume}");
    };
    let across = |[x, y, z]: [f64; 3]| [x, y + 2.0 * x * x, z];
    let left = |[x, y, z]: [f64; 3]| [-x, y, z];

    // Both its ends are fans around a point of their own.
    let closed = dome(Open::None);
    holds("as made", &closed);
    let bent = warped(&closed, across);
    holds("bent", &bent);
    holds("in a mirror", &bent.mirrored(Axis::X));
    holds("bent, then warped to the left", &warped(&bent, left));
    holds("bent to the left", &warped(&closed, |p| left(across(p))));

    // Ends that are cut from corner to corner: the one under goes by the two that stay low.
    let square = |half: f64, y: f64| {
        [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]].map(|[x, z]| [half * x, y, half * z])
    };
    let rings = [square(0.2, 0.0).to_vec(), square(0.02, 0.005).to_vec()];
    let flat = skin(&rings, Open::None, &mut Budget::default()).unwrap();
    holds("a flat pyramid", &flat);
    let folded = |[x, y, z]: [f64; 3]| [x, y + 0.5 * (x + z) * (x + z), z];
    holds("folded", &warped(&flat, folded));

    // Ends that are closed by themselves hold nothing: a point, and a ring folded flat.
    let round = |size: f64, y: f64| {
        ring(0.4 * size, 0.3 * size, y, Outline::default(), Detail::Fine).unwrap()
    };
    let flattened = |mut ring: Vec<[f64; 3]>| {
        let count = ring.len();
        for side in 1..count / 2 {
            ring[count - side] = ring[side];
        }
        ring
    };
    for (name, end) in [
        ("a point", vec![[0.0, 0.03, 0.0]; round(1.0, 0.0).len()]),
        ("an edge", flattened(round(0.5, 0.03))),
    ] {
        let rings = [round(1.0, 0.0), round(0.8, 0.012), end];
        let made = skin(&rings, Open::None, &mut Budget::default()).unwrap();
        holds(name, &made);
        holds(name, &warped(&made, across));
    }

    // A skin closed on itself has no end.
    for (name, solid) in each(Detail::Fine) {
        if name == "tube" {
            holds(name, &warped(&solid, across));
        }
    }
}

/// The bits of what these shapes gave before the volume was that of the drawn triangles.
#[test]
fn no_shape_that_is_right_today_changes() {
    let across = |[x, y, z]: [f64; 3]| [x, y + 0.2 * x * x, z];
    let mirroring = |[x, y, z]: [f64; 3]| [-x, y + x * x, z];
    let mut shapes = Vec::new();
    for detail in DETAILS {
        for (_, solid) in each(detail) {
            shapes.push(warped(&solid, across));
            shapes.push(warped(&solid, mirroring));
            shapes.push(solid);
        }
    }
    for open in [Open::None, Open::Start, Open::End, Open::Both] {
        let solid = dome(open);
        shapes.push(warped(&solid, across));
        shapes.push(warped(&solid, mirroring));
        shapes.push(solid);
    }
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for solid in &shapes {
        add(&mut hash, &seen(solid));
    }
    assert_eq!(hash, 0x1e7b_3d88_0b3c_4202, "it is now {hash:#018x}");
}

/// Every bit of what is drawn, put into the hash.
fn add(hash: &mut u64, surface: &Surface) {
    let vectors = surface.positions.iter().chain(&surface.normals);
    let vectors = vectors.flat_map(Vec3::to_array).map(f32::to_bits);
    let uvs = surface.uv_sets[0].iter();
    let uvs = uvs.flat_map(Vec2::to_array).map(f32::to_bits);
    let indices = surface.triangles.iter().flatten().copied();
    for bits in vectors.chain(uvs).chain(indices) {
        for byte in bits.to_le_bytes() {
            *hash = (*hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

/// Every bit of every shape, as one number. Another one means that a machine, a compiler or a change
/// gives other models from the same scripts.
#[test]
fn the_same_numbers_give_the_same_bits() {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let budget = &mut Budget::default();
    let line = [
        [0.0, 0.0, 0.0],
        [0.05, 0.0, 0.01],
        [0.03, 0.1, 0.02],
        [0.0, 0.12, 0.0],
    ];
    let outline = Outline {
        soft: 4.6,
        taper: 0.05,
        sides: None,
    };
    let rings = [(0.4, 0.0), (0.38, 0.03), (0.2, 0.04)]
        .map(|(width, y)| ring(width, 0.3, y, outline, Detail::Fine).unwrap());
    for solid in [
        cuboid([0.4, 0.2, 0.3], 0.02, Detail::Fine, budget),
        turned(&line, None, Detail::Fine, budget),
        swept(&BEND, Detail::Fine, budget),
        extruded(&L, &[], 0.05, 0.01, Detail::Fine, budget),
        skin(&rings, Open::Start, budget),
    ] {
        let surface = seen(&solid.unwrap().turned(Axis::X, 33.0).unwrap());
        add(&mut hash, &surface);
    }
    // When this fails, the scripts give other models than before: raise `MADE_BY`, for the exports to be
    // out of date, and write both here.
    assert!(
        (MADE_BY, hash) == (6, 0x5d8f_80c5_7062_2668),
        "it is now ({MADE_BY}, {hash:#018x})"
    );
}

/// Nobody can stop the cut of an outline: the worst ones have to be short.
#[test]
fn an_outline_that_turns_in_on_itself_is_cut_at_once() {
    const HALF: usize = 500;
    let both = |one: &dyn Fn(f64) -> [f64; 2], other: &dyn Fn(f64) -> [f64; 2]| {
        let there = (0..HALF).map(|at| one(at as f64));
        let back = (0..HALF).rev().map(|at| other(at as f64));
        let points = there.chain(back).map(|[x, z]| [x, 0.0, z]);
        points.collect::<Vec<_>>()
    };
    let spiral = |at: f64, wide: f64| {
        let turn = at * 0.12;
        let (s, c) = turn.sin_cos();
        [
            (0.1 + 0.02 * turn + wide) * c,
            (0.1 + 0.02 * turn + wide) * s,
        ]
    };
    let tooth = |at: f64| if at % 2.0 == 0.0 { 0.0 } else { 0.05 };
    for (name, outline) in [
        (
            "a comb",
            both(&|at| [0.01 * at, 0.0], &|at| {
                [0.01 * at, if at % 4.0 < 2.0 { 0.1 } else { 5.0 }]
            }),
        ),
        (
            "a spiral",
            both(&|at| spiral(at, 0.0), &|at| spiral(at, 0.05)),
        ),
        // The point of each tooth is in the hollow in front of it: only the two ends can be cut.
        (
            "teeth in teeth",
            both(&|at| [0.01 * at, tooth(at)], &|at| {
                [0.01 * at, tooth(at) + 0.01]
            }),
        ),
    ] {
        let start = Instant::now();
        let made = extruded(
            &outline,
            &[],
            0.01,
            0.0,
            Detail::Fine,
            &mut Budget::default(),
        );
        let took = start.elapsed();
        println!("{name}: {took:?}");
        assert_eq!(made.map(|_| ()), Ok(()), "{name}");
        assert!(took.as_millis() < 1_000, "{name}: {took:?}");
    }
}

/// A rectangle on the ground around a place, `[x, z]`, its sides along the axes.
fn rectangle([x, z]: [f64; 2], width: f64, depth: f64) -> Vec<[f64; 3]> {
    let corners = [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]];
    let point = |[a, b]: [f64; 2]| [x + a * width / 2.0, 0.0, z + b * depth / 2.0];
    corners.map(point).to_vec()
}

/// The same ring, the other way round.
fn back(ring: &[[f64; 3]]) -> Vec<[f64; 3]> {
    ring.iter().rev().copied().collect()
}

/// A wall lying on the ground, 2 m by 2.4 m, and its window of 1 m by 1.2 m.
fn wall() -> (Vec<[f64; 3]>, Vec<[f64; 3]>) {
    (
        rectangle([0.0, 0.0], 2.0, 2.4),
        rectangle([0.3, 0.1], 1.0, 1.2),
    )
}

/// Whether a triangle that is not upright is crossed by the line that goes up through a place.
fn is_in_the_way(surface: &Surface, [x, z]: [f32; 2]) -> bool {
    let at = Vec2::new(x, z);
    corners(surface).any(|triangle| {
        let [a, b, c] = triangle.map(|index| {
            let p = surface.positions[index];
            Vec2::new(p.x, p.z)
        });
        let side = |p: Vec2, q: Vec2| (q - p).perp_dot(at - p);
        let sides = [side(a, b), side(b, c), side(c, a)];
        let is_flat = (b - a).perp_dot(c - a).abs() < 1e-9;
        !is_flat && (sides.iter().all(|&s| s > 0.0) || sides.iter().all(|&s| s < 0.0))
    })
}

#[test]
fn a_wall_has_its_window() {
    let budget = &mut Budget::default();
    let (outline, window) = wall();
    for detail in DETAILS {
        for window in [window.clone(), back(&window)] {
            let solid = extruded(&outline, &[window], 0.2, 0.0, detail, budget).unwrap();
            let surface = seen(&solid);
            check("a wall", &surface);
            assert_eq!(holes(&surface), 0);
            let volume = volume(&surface);
            let wanted = (2.0 * 2.4 - 1.0 * 1.2) * 0.2;
            assert!((volume - wanted).abs() < 1e-5, "{volume}, not {wanted}");
            // Through the window from one corner to the other, and not beside it.
            for through in [[0.3, 0.1], [0.79, 0.69], [-0.19, -0.49]] {
                assert!(!is_in_the_way(&surface, through), "{through:?}");
            }
            for beside in [[0.81, 0.1], [0.3, 0.71], [-0.9, 1.1]] {
                assert!(is_in_the_way(&surface, beside), "{beside:?}");
            }
        }
    }
}

/// A round hole of a plate, around a place.
fn bolt([x, z]: [f64; 2], detail: Detail) -> Vec<[f64; 3]> {
    let ring = ring(0.04, 0.04, 0.0, Outline::default(), detail).unwrap();
    ring.into_iter()
        .map(|[a, y, b]| [x + a, y, z + b])
        .collect()
}

/// Shapes with holes: a plate whose bolts turn either way, an L, a window beside the side of its
/// wall, and many windows.
fn holed(detail: Detail, round: f64) -> Vec<(&'static str, Solid)> {
    let budget = &mut Budget::default();
    let plate = ring(0.3, 0.2, 0.0, Outline::default(), detail).unwrap();
    let bolts = [bolt([-0.08, 0.0], detail), back(&bolt([0.08, 0.0], detail))];
    let in_l = [
        rectangle([0.05, 0.05], 0.04, 0.04),
        rectangle([0.2, 0.05], 0.1, 0.04),
    ];
    let (outline, _) = wall();
    // A millimetre from the side of the wall, along it. The end between them is made of long thin
    // triangles: along that side, which the bend below leaves straight, for them to stay flat.
    let beside = [rectangle([1.0 - 0.001 - 0.05, 0.0], 0.1, 1.0)];
    let many: Vec<_> = (0..30)
        .map(|at| {
            let (column, row) = (f64::from(at % 6), f64::from(at / 6));
            rectangle([-0.75 + 0.3 * column, -0.9 + 0.4 * row], 0.2, 0.3)
        })
        .collect();
    let height = 0.02;
    vec![
        (
            "plate",
            extruded(&plate, &bolts, height, round, detail, budget),
        ),
        ("L", extruded(&L, &in_l, height, round, detail, budget)),
        (
            "beside",
            extruded(&outline, &beside, height, round, detail, budget),
        ),
        (
            "many",
            extruded(&outline, &many, height, round, detail, budget),
        ),
    ]
    .into_iter()
    .map(|(name, made)| {
        let made = made.unwrap_or_else(|refusal| panic!("{name}, {detail:?}: {refusal}"));
        (name, made)
    })
    .collect()
}

#[test]
fn a_shape_with_holes_is_closed() {
    for detail in DETAILS {
        for round in [0.0, 0.0003] {
            for (name, solid) in holed(detail, round) {
                let mirrored = solid.mirrored(Axis::X);
                let turned = solid.turned(Axis::Z, 30.0).unwrap().mirrored(Axis::Y);
                // Less than for the others: a wall is 2 m wide.
                let warped = solid
                    .warped(&mut Budget::default(), |[x, y, z]| {
                        Ok::<_, Refusal>([-x, y + 0.1 * x * x, z])
                    })
                    .unwrap();
                let true_volume = volume(&seen(&solid));
                assert!(true_volume > 0.0, "{name}");
                for (how, solid) in [
                    ("as made", &solid),
                    ("mirrored", &mirrored),
                    ("turned", &turned),
                    ("warped", &warped),
                ] {
                    let name = format!("{name}, {detail:?}, {round}, {how}");
                    let surface = seen(solid);
                    assert_eq!(surface.triangles.len(), solid.triangle_count(), "{name}");
                    check(&name, &surface);
                    // Each side of a triangle has one other, and no triangle is flat: no bridge of
                    // no width is drawn.
                    assert_eq!(holes(&surface), 0, "{name}");
                    for triangle in corners(&surface) {
                        let [a, b, c] = triangle.map(|index| surface.positions[index]);
                        let area = (b - a).cross(c - a).length();
                        assert!(area > 1e-10, "{name}: {a} {b} {c}");
                    }
                    let volume = volume(&surface);
                    assert!(
                        (volume - true_volume).abs() < 0.1 * true_volume,
                        "{name}: {volume}, not {true_volume}"
                    );
                }
            }
        }
    }

    // The faces of a hole look towards it.
    let plate = holed(Detail::Fine, 0.0).remove(0).1;
    let surface = seen(&plate);
    let mut seen_in_holes = 0;
    for (place, normal) in surface.positions.iter().zip(&surface.normals) {
        for x in [-0.08, 0.08] {
            let to_middle = Vec3::new(x - place.x, 0.0, -place.z);
            if normal.y.abs() < 0.5 && to_middle.length() < 0.021 {
                assert!(
                    normal.dot(to_middle.normalize()) > 0.99,
                    "{place}: {normal}"
                );
                seen_in_holes += 1;
            }
        }
    }
    assert!(seen_in_holes >= 4 * 64, "{seen_in_holes}");
    // Its volume is that of the plate without its bolts.
    let budget = &mut Budget::default();
    let full = ring(0.3, 0.2, 0.0, Outline::default(), Detail::Fine).unwrap();
    let full = volume(&seen(
        &extruded(&full, &[], 0.02, 0.0, Detail::Fine, budget).unwrap(),
    ));
    let bolt = bolt([0.0, 0.0], Detail::Fine);
    let bolt = volume(&seen(
        &extruded(&bolt, &[], 0.02, 0.0, Detail::Fine, budget).unwrap(),
    ));
    let with_holes = volume(&surface);
    assert!(
        (with_holes - (full - 2.0 * bolt)).abs() < 1e-7,
        "{with_holes}"
    );
}

#[test]
fn the_rims_of_a_hole_are_round() {
    let budget = &mut Budget::default();
    let plate = rectangle([0.0, 0.0], 0.2, 0.2);
    let hole = rectangle([0.0, 0.0], 0.05, 0.05);
    for detail in DETAILS {
        let solid = extruded(&plate, slice::from_ref(&hole), 0.02, 0.005, detail, budget).unwrap();
        let surface = seen(&solid);
        check("a round plate", &surface);
        assert_eq!(holes(&surface), 0);
        let (mut ends, mut sides) = (0, 0);
        for (place, normal) in surface.positions.iter().zip(&surface.normals) {
            let far = place.x.abs().max(place.z.abs());
            if far > 0.05 {
                continue;
            }
            if place.y.abs() < 1e-6 || (place.y - 0.02).abs() < 1e-6 {
                // Wider at its ends by the radius, and with no edge between the end and the hole.
                assert!((far - 0.03).abs() < 1e-5, "{place}");
                assert!(normal.y.abs() > 0.9, "{place}: {normal}");
                ends += 1;
            } else if (place.y - 0.005).abs() < 1e-6 || (place.y - 0.015).abs() < 1e-6 {
                // Where the rounding is over, the hole has its size, and its side looks into it.
                assert!((far - 0.025).abs() < 1e-5, "{place}");
                let inwards = Vec3::new(-place.x, 0.0, -place.z).normalize();
                assert!(normal.y.abs() < 0.3, "{place}: {normal}");
                assert!(normal.dot(inwards) > 0.5, "{place}: {normal}");
                sides += 1;
            }
        }
        assert!(ends >= 8 && sides >= 8, "{ends}, {sides}");
    }

    // A round for which there is no room, in a notch of the hole or between the hole and the outline.
    let notched = [
        [-0.03, 0.0, -0.02],
        [0.03, 0.0, -0.02],
        [0.03, 0.0, 0.02],
        [0.01, 0.0, 0.02],
        [0.01, 0.0, 0.0],
        [-0.01, 0.0, 0.0],
        [-0.01, 0.0, 0.02],
        [-0.03, 0.0, 0.02],
    ];
    let said = extruded(
        &plate,
        &[notched.to_vec()],
        0.04,
        0.015,
        Detail::Fine,
        budget,
    );
    let said = said.err().map(|refusal| refusal.what).unwrap_or_default();
    assert!(
        said.contains("\"round\" is 0.015, and there is room for 0.01 at point")
            && said.ends_with("of hole 1"),
        "{said}"
    );
    let near = rectangle([0.067, 0.0], 0.05, 0.05);
    let said = extruded(
        &plate,
        slice::from_ref(&near),
        0.02,
        0.005,
        Detail::Fine,
        budget,
    );
    let said = said.err().map(|refusal| refusal.what).unwrap_or_default();
    assert!(
        said.starts_with("\"round\" is 0.005, and with it hole 1") && said.contains("the outline"),
        "{said}"
    );
    assert!(extruded(&plate, &[near], 0.02, 0.001, Detail::Fine, budget).is_ok());
}

#[test]
fn the_picture_is_in_metres_in_a_hole() {
    let budget = &mut Budget::default();
    let (outline, window) = wall();
    let wall = extruded(&outline, &[window], 0.2, 0.0, Detail::Fine, budget).unwrap();
    let in_l = [rectangle([0.05, 0.05], 0.04, 0.04)];
    let l = extruded(&L, &in_l, 0.05, 0.0, Detail::Fine, budget).unwrap();
    for (name, solid) in [("wall", &wall), ("L", &l)] {
        let far = solid.moved([1.0, 2.0, 3.0]).unwrap();
        for solid in [solid, &far, &solid.mirrored(Axis::Z)] {
            let (worst, is_reversed) = picture(&seen(solid));
            assert!(worst < 0.01, "{name}: {worst}");
            assert!(!is_reversed, "{name}");
        }
        let double = |[x, y, z]: [f64; 3]| Ok::<_, Refusal>([2.0 * x, 2.0 * y, 2.0 * z]);
        let (worst, is_reversed) = picture(&seen(&solid.warped(budget, double).unwrap()));
        assert!(worst < 0.01 && !is_reversed, "{name}, warped: {worst}");
    }
    for detail in DETAILS {
        for (name, solid) in holed(detail, 0.0003) {
            let surface = seen(&solid);
            let share = share(&surface);
            assert!((share - 1.0).abs() < 0.12, "{name}, {detail:?}: {share}");
            assert!(!picture(&surface).1, "{name}, {detail:?}");
        }
    }

    // Round the window, a pattern meets itself as round the wall: 4.4 m is 15 times 0.3 m less a
    // little, 8.8 m 29 times and a little.
    for wall in [&wall, &wall.mirrored(Axis::X)] {
        let surface = wall.surface(Some(0.3), budget).unwrap();
        let (mut window, mut outside) = (Vec::new(), Vec::new());
        for (index, place) in surface.positions.iter().enumerate() {
            if surface.normals[index].y.abs() > 0.5 {
                continue;
            }
            let u = surface.uv_sets[0][index].x / 0.3;
            let is_window = place.x.abs() < 0.99 && place.z.abs() < 1.19;
            let list = if is_window { &mut window } else { &mut outside };
            list.push(u);
        }
        for (us, times) in [(window, 15.0), (outside, 29.0)] {
            assert!(!us.is_empty(), "no side there");
            let most = us.iter().copied().fold(f32::MIN, f32::max);
            let least = us.iter().copied().fold(f32::MAX, f32::min);
            assert!((most - least - times).abs() < 0.001, "{}", most - least);
        }
    }
}

#[test]
fn a_hole_that_leaves_its_outline_is_an_error() {
    let (outline, window) = wall();
    let refused = |holes: &[Vec<[f64; 3]>]| {
        let made = extruded(
            &outline,
            holes,
            0.2,
            0.0,
            Detail::Fine,
            &mut Budget::default(),
        );
        made.err().map(|refusal| refusal.what).unwrap_or_default()
    };
    let raised: Vec<_> = window.iter().map(|&[x, _, z]| [x, 0.1, z]).collect();
    let mut nan = window.clone();
    nan[1][2] = f64::NAN;
    let bow = vec![
        [0.0, 0.0, 0.0],
        [0.3, 0.0, 0.2],
        [0.3, 0.0, 0.0],
        [0.0, 0.0, 0.1],
    ];
    for (holes, wanted) in [
        (
            vec![rectangle([0.9, 0.0], 0.4, 0.4)],
            "hole 1 crosses the outline",
        ),
        (
            vec![rectangle([3.0, 0.0], 0.4, 0.4)],
            "hole 1 is out of the outline",
        ),
        // Two thousandths of a millimetre from the side of the wall.
        (
            vec![rectangle([1.0 - 0.000_002 - 0.2, 0.0], 0.4, 0.4)],
            "hole 1 touches the outline",
        ),
        // Its side along that of the wall.
        (
            vec![rectangle([0.8, 0.0], 0.4, 0.4)],
            "hole 1 crosses the outline",
        ),
        (
            vec![window.clone(), rectangle([-3.0, 0.0], 0.4, 0.4)],
            "hole 2 is out of the outline",
        ),
        (vec![outline.clone()], "hole 1 crosses the outline"),
        (
            vec![raised],
            "hole 1 is not in the plane of the outline: point 1 of the outline is at the height 0 and point 1 of the hole at 0.1",
        ),
        (
            vec![vec![[0.0, 0.0, 0.0], [0.1, 0.0, 0.0], [0.2, 0.0, 0.0]]],
            "hole 1 has no area",
        ),
        (vec![nan], "in hole 1, a number of point 2 is not a number"),
        (vec![bow], "hole 1 crosses itself"),
    ] {
        assert_eq!(refused(&holes), wanted);
    }
}

#[test]
fn two_holes_that_cross_are_an_error() {
    let (outline, window) = wall();
    let refused = |holes: &[Vec<[f64; 3]>]| {
        let made = extruded(
            &outline,
            holes,
            0.2,
            0.0,
            Detail::Fine,
            &mut Budget::default(),
        );
        made.err().map(|refusal| refusal.what).unwrap_or_default()
    };
    let small = rectangle([-0.6, -0.8], 0.2, 0.2);
    for (holes, wanted) in [
        (
            vec![window.clone(), rectangle([0.8, 0.7], 0.2, 0.2)],
            "holes 1 and 2 cross",
        ),
        (
            vec![
                window.clone(),
                back(&rectangle([0.85 + 0.000_005, 0.1], 0.1, 0.2)),
            ],
            "holes 1 and 2 touch",
        ),
        (
            vec![window.clone(), rectangle([0.3, 0.1], 0.2, 0.2)],
            "hole 2 is inside hole 1",
        ),
        (
            vec![rectangle([0.3, 0.1], 0.2, 0.2), window.clone()],
            "hole 1 is inside hole 2",
        ),
        (vec![window.clone(), window.clone()], "holes 1 and 2 cross"),
        (
            vec![
                window.clone(),
                small.clone(),
                rectangle([-0.1, 0.1], 0.4, 0.2),
            ],
            "holes 1 and 3 cross",
        ),
    ] {
        assert_eq!(refused(&holes), wanted);
    }
    let made = refused(&[window, small]);
    assert!(made.is_empty(), "{made}");
}

#[test]
fn a_wall_of_a_thousand_holes_is_bounded() {
    let square = |[x, z]: [f64; 2]| rectangle([x, z], 0.04, 0.04);
    let grid = |columns: usize, rows: usize| -> (Vec<[f64; 3]>, Vec<Vec<[f64; 3]>>) {
        let (width, depth) = (0.1 * columns as f64, 0.1 * rows as f64);
        let at = |index: usize, count: usize| 0.1 * (index as f64 + 0.5) - 0.05 * count as f64;
        let holes = (0..columns * rows)
            .map(|index| square([at(index % columns, columns), at(index / columns, rows)]));
        (rectangle([0.0, 0.0], width, depth), holes.collect())
    };
    let (outline, windows) = grid(40, 25);
    let start = Instant::now();
    let made = extruded(
        &outline,
        &windows,
        0.2,
        0.0,
        Detail::Fine,
        &mut Budget::default(),
    );
    let refusal = made.err().map(|refusal| refusal.what).unwrap_or_default();
    assert_eq!(
        refusal,
        "an outline with its holes has 1,000 points at most, all together, and here are 4,004"
    );
    assert!(start.elapsed().as_millis() < 100, "{:?}", start.elapsed());

    // The worst of those that are made: holes in a grid, in a row, along a spiral, and in teeth that
    // only their ends can be cut from.
    let row: Vec<_> = (0..332)
        .map(|index| {
            let x = 0.1 * index as f64;
            vec![
                [x, 0.0, -0.03],
                [x + 0.06, 0.0, -0.03],
                [x + 0.03, 0.0, 0.03],
            ]
        })
        .collect();
    let long = rectangle([16.6, 0.0], 33.4, 0.2);
    const HALF: usize = 300;
    let spiral = |at: f64, wide: f64| {
        let turn = at * 0.12;
        let radius = 0.1 + 0.02 * turn + wide;
        [radius * turn.cos(), 0.0, radius * turn.sin()]
    };
    let there = (0..HALF).map(|at| spiral(at as f64, 0.0));
    let back_again = (0..HALF).rev().map(|at| spiral(at as f64, 0.05));
    let coil: Vec<_> = there.chain(back_again).collect();
    let along: Vec<_> = (0..100)
        .map(|index| {
            let [x, _, z] = spiral((1 + 3 * index) as f64, 0.025);
            rectangle([x, z], 0.01, 0.01)
        })
        .collect();
    // As the worst outline that turns in on itself, with a hole at its start.
    let tooth = |at: usize| if at.is_multiple_of(2) { 0.0 } else { 0.05 };
    let there = (0..498).map(|at| [0.01 * at as f64, 0.0, tooth(at)]);
    let back_again = (0..498)
        .rev()
        .map(|at| [0.01 * at as f64, 0.0, tooth(at) + 0.01]);
    let teeth: Vec<_> = there.chain(back_again).collect();
    let at_start = vec![rectangle([0.001, 0.01], 0.0004, 0.0004)];
    let (outline, windows) = grid(83, 3);
    for (name, outline, rings) in [
        ("a grid", &outline, &windows),
        ("a row", &long, &row),
        ("a spiral", &coil, &along),
        ("teeth in teeth", &teeth, &at_start),
    ] {
        let points: usize = rings.iter().map(Vec::len).sum::<usize>() + outline.len();
        assert_eq!(points, 1_000, "{name}");
        let start = Instant::now();
        let made = extruded(
            outline,
            rings,
            0.01,
            0.0,
            Detail::Fine,
            &mut Budget::default(),
        );
        let took = start.elapsed();
        println!("{name}: {took:?}");
        let made = made.unwrap_or_else(|refusal| panic!("{name}: {refusal}"));
        assert_eq!(holes(&seen(&made)), 0, "{name}");
        assert!(took.as_millis() < 1_000, "{name}: {took:?}");
    }
}
