//! Going near the point of a fixing, in the window: the point is in the picture, and nothing is before it.
//! The checks are on the camera of the picture, which is not always the one of the user.

use std::fmt::Write;

use gpui_kit::px;
use kassets_render::Picture;

use super::by_hand::{goes_to, in_window, lets_go, presses_at};
use super::scripts::trusted;
use super::*;

const ON: &str = "[modules]\ndestruction = true\n";

type Boxes = &'static [([f32; 3], [f32; 3])];

/// A house of four rooms on a slab, closed, under its roof, in a yard: partition walls fixed at their feet,
/// and the slab on piers, one of which is fixed to the ground.
const HOUSE: &[(&str, Boxes)] = &[
    ("ground", &[([-10.0, -0.1, -10.0], [10.0, 0.0, 10.0])]),
    ("pier", &[([-2.65, 0.0, 2.85], [-2.35, 0.5, 3.15])]),
    (
        "piers",
        &[
            ([-4.65, 0.0, -3.15], [-4.35, 0.5, -2.85]),
            ([-0.15, 0.0, -3.15], [0.15, 0.5, -2.85]),
            ([4.35, 0.0, -3.15], [4.65, 0.5, -2.85]),
            ([2.35, 0.0, 2.85], [2.65, 0.5, 3.15]),
        ],
    ),
    ("slab", &[([-5.0, 0.5, -4.0], [5.0, 0.7, 4.0])]),
    (
        "walls",
        &[
            ([-5.0, 0.7, 3.8], [5.0, 3.3, 4.0]),
            ([-5.0, 0.7, -4.0], [5.0, 3.3, -3.8]),
            ([-5.0, 0.7, -3.8], [-4.8, 3.3, 3.8]),
            ([4.8, 0.7, -3.8], [5.0, 3.3, 3.8]),
        ],
    ),
    ("roof", &[([-5.2, 3.3, -4.2], [5.2, 3.5, 4.2])]),
    ("long_wall", &[([-4.8, 0.7, -0.05], [4.8, 3.3, 0.05])]),
    ("cross_wall", &[([-0.05, 0.7, -3.8], [0.05, 3.3, -0.05])]),
    ("short_wall", &[([-2.05, 0.7, 0.05], [-1.95, 3.3, 2.2])]),
];

/// The fixings of the house: what holds what, and where.
const HOUSE_FIXINGS: &[(&str, &str, &str, [f32; 3])] = &[
    ("long_foot", "long_wall", "slab", [3.5, 0.7, 0.0]),
    ("cross_foot", "cross_wall", "slab", [0.0, 0.7, -2.5]),
    ("short_foot", "short_wall", "slab", [-2.0, 0.7, 1.0]),
    ("pier_foot", "pier", "ground", [-2.5, 0.0, 3.0]),
];

/// A yard, the roof of a hall on posts, and a closed crate with a bolt in it, half under that roof.
const YARD: &[(&str, Boxes)] = &[
    ("ground", &[([-20.0, -0.1, -12.0], [20.0, 0.0, 12.0])]),
    (
        "posts",
        &[
            ([-9.2, 0.0, 3.8], [-8.8, 8.0, 4.2]),
            ([8.8, 0.0, 3.8], [9.2, 8.0, 4.2]),
            ([-9.2, 0.0, 11.8], [-8.8, 8.0, 12.2]),
            ([8.8, 0.0, 11.8], [9.2, 8.0, 12.2]),
        ],
    ),
    ("hall_roof", &[([-10.0, 8.0, 3.0], [10.0, 8.4, 13.0])]),
    (
        "sides",
        &[
            ([3.6, 0.0, 2.7], [4.4, 0.03, 3.3]),
            ([3.6, 0.57, 2.7], [4.4, 0.6, 3.3]),
            ([3.6, 0.03, 2.7], [3.63, 0.57, 3.3]),
            ([4.37, 0.03, 2.7], [4.4, 0.57, 3.3]),
            ([3.63, 0.03, 2.7], [4.37, 0.57, 2.73]),
            ([3.63, 0.03, 3.27], [4.37, 0.57, 3.3]),
        ],
    ),
    ("bolt", &[([4.08, 0.03, 2.98], [4.12, 0.15, 3.02])]),
];

const YARD_FIXINGS: &[(&str, &str, &str, [f32; 3])] =
    &[("bolt_hold", "bolt", "sides", [4.1, 0.03, 3.0])];

/// The script of a model of these parts and fixings, under one part of that name.
fn script(name: &str, parts: &[(&str, Boxes)], fixings: &[(&str, &str, &str, [f32; 3])]) -> String {
    let mut text = String::from("return ka.model({ version = 1, make = function()\n");
    let _ = writeln!(text, "return ka.part('{name}', {{");
    for (part, boxes) in parts {
        let _ = write!(text, "ka.part('{part}', {{ ");
        for (min, max) in boxes.iter() {
            let (min, max) = (Vec3::from_array(*min), Vec3::from_array(*max));
            let (size, at) = (max - min, (min + max) / 2.0);
            let _ = write!(
                text,
                "ka.box({}, {}, {}):move({}, {}, {}), ",
                size.x, size.y, size.z, at.x, at.y, at.z
            );
        }
        text.push_str("}),\n");
    }
    for (point, held, to, [x, y, z]) in fixings {
        let _ = writeln!(
            text,
            "ka.point('{point}'):holds('{held}', '{to}'):move({x}, {y}, {z}),"
        );
    }
    text.push_str("}) end })\n");
    text
}

fn shown(text: &str, cx: &mut TestAppContext) -> Bench {
    let (mut bench, _) = trusted(&[("model.kasset", text), ("kassets.toml", ON)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("enter");
    bench.resize(1500.0, 1200.0);
    bench
}

fn of_view<R>(bench: &Bench, read: impl FnOnce(&ModelView, Instant) -> R) -> R {
    bench.library.read_with(&bench.cx, |library, cx| {
        read(library.view.read(cx), cx.background_executor().now())
    })
}

/// The eye of the picture.
fn eye(bench: &Bench) -> Vec3 {
    of_view(bench, |view, now| view.pose.seen(now).0.eye())
}

/// Whether the camera is under what covers the part it went near, in the light of the inside.
fn is_under(bench: &Bench) -> (bool, bool) {
    of_view(bench, |view, _| {
        (view.pose.is_under(), view.pose.is_inside())
    })
}

/// Where a line from a place to another enters a box and leaves it, in shares of the way.
fn through(min: Vec3, max: Vec3, from: Vec3, to: Vec3) -> Option<(f32, f32)> {
    let way = to - from;
    let (low, high) = ((min - from) / way, (max - from) / way);
    let (enters, leaves) = (low.min(high).max_element(), low.max(high).min_element());
    (enters <= leaves && leaves >= 0.0 && enters <= 1.0).then_some((enters, leaves))
}

/// The boxes of the model that are in the way from the eye to a point, but those of the part that the
/// fixing holds, and what is within a centimetre of the point; then those that the eye is in.
fn in_the_way(
    parts: &[(&str, Boxes)],
    held: &str,
    eye: Vec3,
    point: Vec3,
) -> (Vec<String>, Vec<String>) {
    let near = point + (eye - point).normalize() * 0.01;
    let (mut before, mut around) = (Vec::new(), Vec::new());
    for (part, boxes) in parts {
        for (min, max) in boxes.iter() {
            let (min, max) = (Vec3::from_array(*min), Vec3::from_array(*max));
            if eye.cmpgt(min).all() && eye.cmplt(max).all() {
                around.push(format!("{part} {min} {max}"));
            }
            if *part != held && through(min, max, eye, near).is_some() {
                before.push(format!("{part} {min} {max}"));
            }
        }
    }
    (before, around)
}

/// Clicks the line of a fixing, and waits for the camera to rest where it went.
fn goes_near(bench: &mut Bench, line: &str) {
    bench.click(line);
    // The first time, it goes again once the model is known well enough.
    bench.wait("the trees", |bench| {
        of_view(bench, |view, _| !view.is_near_unseen())
    });
    bench.settle();
}

/// The point is in the picture, nothing is before it, and the eye is in nothing, above the ground.
fn sees_the_point(bench: &Bench, parts: &[(&str, Boxes)], held: &str, point: [f32; 3]) {
    let point = Vec3::from_array(point);
    let eye = eye(bench);
    let shows = of_view(bench, |view, now| view.pose.shows(point, 0.05, now));
    assert!(shows, "{point} out of the picture, from {eye}");
    let (before, around) = in_the_way(parts, held, eye, point);
    assert!(before.is_empty(), "from {eye}, before {point}: {before:?}");
    assert!(around.is_empty(), "the eye {eye} in {around:?}");
    let ground = of_view(bench, |view, _| view.pose.ground());
    assert!(eye.y >= ground, "{eye}");
}

#[gpui_kit::test]
fn the_foot_of_a_long_wall_is_in_the_picture(cx: &mut TestAppContext) {
    let mut bench = shown(&script("house", HOUSE, HOUSE_FIXINGS), cx);
    goes_near(&mut bench, "fixing-house/long_foot");
    sees_the_point(&bench, HOUSE, "long_wall", [3.5, 0.7, 0.0]);
}

#[gpui_kit::test]
fn a_point_behind_another_wall_is_gone_around(cx: &mut TestAppContext) {
    let mut bench = shown(&script("house", HOUSE, HOUSE_FIXINGS), cx);
    // From the front, where the camera comes from, the long wall is before it.
    goes_near(&mut bench, "fixing-house/cross_foot");
    sees_the_point(&bench, HOUSE, "cross_wall", [0.0, 0.7, -2.5]);
    // What is over the eye, and not the wall over the point.
    assert_eq!(bench.label("under-said"), "Under roof");
    goes_near(&mut bench, "fixing-house/short_foot");
    sees_the_point(&bench, HOUSE, "short_wall", [-2.0, 0.7, 1.0]);
}

#[gpui_kit::test]
fn a_support_on_the_ground_is_not_said_under(cx: &mut TestAppContext) {
    let mut bench = shown(&script("house", HOUSE, HOUSE_FIXINGS), cx);
    goes_near(&mut bench, "fixing-house/pier_foot");
    sees_the_point(&bench, HOUSE, "pier", [-2.5, 0.0, 3.0]);
    assert_eq!(is_under(&bench), (false, false));
    assert!(!bench.sees("under-said"));
}

#[gpui_kit::test]
fn a_bolt_of_a_crate_under_a_roof_is_seen(cx: &mut TestAppContext) {
    let mut bench = shown(&script("yard", YARD, YARD_FIXINGS), cx);
    goes_near(&mut bench, "fixing-yard/bolt_hold");
    sees_the_point(&bench, YARD, "bolt", [4.1, 0.03, 3.0]);
    let eye = eye(&bench);
    let is_in = |at: Vec3| {
        at.cmpgt(Vec3::new(3.63, 0.03, 2.73)).all() && at.cmplt(Vec3::new(4.37, 0.57, 3.27)).all()
    };
    assert!(is_in(eye), "{eye}");
    // What covers it is the crate.
    assert_eq!(bench.label("under-said"), "Under sides");
}

/// How light a picture is, from 0 to 1.
fn lightness(picture: &Picture) -> f32 {
    let (pixels, _) = picture.rgba.as_chunks::<4>();
    let count = pixels.len().max(1) as f32;
    let sum: f32 = pixels
        .iter()
        .map(|it| f32::from(it[0]) + f32::from(it[1]) + f32::from(it[2]))
        .sum();
    sum / count / 3.0 / 255.0
}

#[gpui_kit::test]
fn leaving_the_inside_never_gives_a_black_picture(cx: &mut TestAppContext) {
    let mut bench = shown(&script("house", HOUSE, HOUSE_FIXINGS), cx);
    goes_near(&mut bench, "fixing-house/long_foot");
    // In a room of the house, closed, in the light of the inside.
    let is_in = |at: Vec3| {
        at.cmpgt(Vec3::new(-4.8, 0.7, -3.8)).all() && at.cmplt(Vec3::new(4.8, 3.3, 3.8)).all()
    };
    let before = eye(&bench);
    assert!(
        is_in(before) && is_under(&bench) == (true, true),
        "{before}"
    );
    let inside = bench.screen.picture();
    // A small drag, from the point.
    let from = in_window(&bench, Vec3::new(3.5, 0.7, 0.0));
    let to = point(from.x + px(30.0), from.y);
    presses_at(&mut bench, from);
    goes_to(&mut bench, point(from.x + px(15.0), from.y));
    goes_to(&mut bench, to);
    lets_go(&mut bench, to);
    bench.settle();
    let eye = eye(&bench);
    assert!(is_in(eye) && eye != before, "{eye}");
    let left = bench.screen.picture();
    let (before, after) = (lightness(&inside), lightness(&left));
    assert!(after > before * 0.5, "{after} after {before}, from {eye}");
}
