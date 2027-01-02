//! The points of a model and the pivot of a part, over the picture.

use std::collections::BTreeMap;

use gpui_kit::Bounds;

use super::by_hand::{goes_to, lets_go, presses_at};
use super::scripts::trusted;
use super::*;
use crate::window::pose::Act;
use crate::window::tests::difference;
use crate::window::view::{ARROW, Drawn, DrawnPoint, Face};

/// A lamp whose light is inside of its head, which hides it, and a plug beside its foot.
const LAMP: &str = "\
return ka.model({ version = 1, make = function()
return ka.part('lamp', {
ka.part('foot', { ka.box(0.4, 0.1, 0.4) }),
ka.part('head', { ka.box(0.4, 0.4, 0.4), ka.point('light'):move(0, 0.1, 0) }):move(0, 1, 0),
ka.point('plug'):move(0.5, 0, 0) })
end })
";

/// The rows of the list. The material of the head is between it and its light.
const FOOT: usize = 1;
const HEAD: usize = 2;
const LIGHT: usize = 4;
const PLUG: usize = 5;

const LIGHT_AT: Vec3 = Vec3::new(0.0, 1.1, 0.0);
const PLUG_AT: Vec3 = Vec3::new(0.5, 0.0, 0.0);

/// The model of a script in its tab, where all of its list is in sight.
fn marked(text: &str, cx: &mut TestAppContext) -> Bench {
    marked_of(&[("a.kasset", text)], cx)
}

/// The same, of the first of these scripts.
fn marked_of(files: &[(&str, &str)], cx: &mut TestAppContext) -> Bench {
    let (mut bench, _) = trusted(files, cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.resize(1500.0, 1200.0);
    bench.press("enter");
    bench.settle();
    bench
}

/// A board with so many points across and down it, each named from its place.
fn board(across: usize, down: usize, named: &str) -> String {
    let share = |at: usize, count: usize| match count {
        1 => 0.5,
        _ => at as f32 / (count - 1) as f32,
    };
    let mut points = String::new();
    for column in 0..across {
        for row in 0..down {
            let (x, y) = (
                share(column, across) * 4.0 - 2.0,
                share(row, down) * 2.0 - 1.0,
            );
            points += &format!(",\nka.point('{named}{column}_{row}'):move({x}, {y}, 0.06)");
        }
    }
    format!(
        "return ka.model({{ version = 1, make = function()
return ka.part('board', {{ ka.box(4, 2, 0.1){points} }})
end }})
"
    )
}

/// Ten points in a row, whose names are longer than what is between two of them, before a pole that makes
/// the row small in the picture: none of their names is near its edges.
fn long_names() -> String {
    let row = board(10, 1, "a_rather_long_name_of_a_place_");
    row.replace(
        "ka.box(4, 2, 0.1),",
        "ka.box(4, 2, 0.1), ka.box(0.1, 8, 0.1):move(0, 0, -1),",
    )
}

impl Bench {
    fn marks_drawn(&self) -> Drawn {
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).marks().clone()
        })
    }

    /// The names that are read over the picture.
    fn names_drawn(&self) -> Vec<String> {
        let points = self.marks_drawn().points.into_iter();
        let mut names: Vec<String> = points.filter_map(|point| point.name).collect();
        names.sort();
        names
    }

    fn mark_of(&self, row: usize) -> DrawnPoint {
        let points = self.marks_drawn().points;
        let mut points = points.into_iter().filter(|point| point.row == row);
        points.next().expect("the mark of the point")
    }

    fn marked_rows(&self) -> Vec<usize> {
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).parts.chosen().to_vec()
        })
    }

    /// Where the camera sees a place of the model.
    fn seen_in_window(&self, place: Vec3) -> Point<Pixels> {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            let (camera, aside) = view.pose.seen(cx.background_executor().now());
            let picture = view.picture();
            let [right, up, back] = camera.axes();
            let seen = 2.0 * (camera.field_of_view.to_radians() / 2.0).tan();
            let away = place - camera.eye();
            let far = -away.dot(back) * seen;
            let height = f32::from(picture.size.height);
            let across = (away.dot(right) / far + aside) * height;
            let down = -away.dot(up) / far * height;
            picture.center() + point(px(across), px(down))
        })
    }

    /// Where the picture is, in the window.
    fn picture_of_marks(&self) -> Bounds<Pixels> {
        self.library
            .read_with(&self.cx, |library, cx| library.view.read(cx).picture())
    }

    fn is_marked_at(&self, at: Point<Pixels>, place: Vec3) {
        let away = apart(at, self.seen_in_window(place));
        assert!(away < 1.0, "{away} pixels from {place}");
    }

    fn click_mark(&mut self, at: Point<Pixels>, held: Modifiers) {
        self.cx.simulate_click(at, held);
        self.settle();
    }

    /// The names that are read, each with where it is from its point.
    fn names_from_points(&self) -> BTreeMap<usize, (f32, f32)> {
        let points = self.marks_drawn().points.into_iter();
        let from = points.filter_map(|point| {
            let away = point.name_at?.center() - point.at;
            Some((point.row, (f32::from(away.x), f32::from(away.y))))
        });
        from.collect()
    }

    /// One image, and no more.
    fn one_image(&mut self) {
        self.cx.executor().advance_clock(Duration::from_millis(16));
        self.cx.run_until_parked();
        self.cx.update(|window, cx| window.simulate_next_frame(cx));
        self.cx.run_until_parked();
    }
}

fn apart(one: Point<Pixels>, other: Point<Pixels>) -> f32 {
    f32::from(one.x - other.x).hypot(f32::from(one.y - other.y))
}

#[gpui_kit::test]
fn a_point_is_shown_with_its_name(cx: &mut TestAppContext) {
    let mut bench = marked(LAMP, cx);
    assert!(bench.marks_drawn().points.is_empty(), "nobody asked");
    bench.press("shift-p");
    assert_eq!(bench.names_drawn(), ["light", "plug"]);
    for (row, place) in [(LIGHT, LIGHT_AT), (PLUG, PLUG_AT)] {
        let mark = bench.mark_of(row);
        bench.is_marked_at(mark.at, place);
        // Each of its axes goes the way it has in the model.
        for (end, axis) in mark.axes.into_iter().zip(Vec3::AXES) {
            let end = end.expect("the end of an axis") - mark.at;
            let along = bench.seen_in_window(place + axis * 0.1) - mark.at;
            let of = |way: Point<Pixels>| (f32::from(way.x), f32::from(way.y));
            let ((x, y), (across, down)) = (of(end), of(along));
            let same = (x * across + y * down) / (x.hypot(y) * across.hypot(down));
            assert!(same > 0.99 && x.hypot(y) > 5.0, "{row} {axis}: {same}");
        }
    }

    // They follow the camera.
    let before = bench.mark_of(PLUG).at;
    bench.press("right");
    let after = bench.mark_of(PLUG).at;
    assert!(apart(before, after) > 1.0, "{before:?} {after:?}");
    bench.is_marked_at(after, PLUG_AT);

    // By the button too. Its switch is of the window: the key and the button are one.
    bench.click("points");
    assert!(bench.marks_drawn().points.is_empty());
    bench.click("points");
    assert_eq!(bench.marks_drawn().points.len(), 2);
    bench.press("shift-p");
    assert!(bench.marks_drawn().points.is_empty());
}

#[gpui_kit::test]
fn a_pivot_is_the_one_of_the_chosen_part(cx: &mut TestAppContext) {
    let mut bench = marked(LAMP, cx);
    bench.click_row(HEAD);
    assert_eq!(bench.marks_drawn().pivot, None, "nobody asked");
    bench.press("shift-p");
    let pivot = |bench: &Bench| bench.marks_drawn().pivot.expect("a pivot");
    bench.is_marked_at(pivot(&bench), Vec3::Y);
    // A material has the one of its part.
    bench.click_row(HEAD + 1);
    bench.is_marked_at(pivot(&bench), Vec3::Y);
    bench.click_row(FOOT);
    bench.is_marked_at(pivot(&bench), Vec3::ZERO);
    // There is one for the last that is chosen, and none without.
    let also = |window: &mut Window, cx: &mut App| {
        window.click_with_modifiers(("part", FOOT), Modifiers::control(), cx);
    };
    bench.cx.update(also);
    bench.settle();
    assert!(bench.marked_rows().is_empty());
    assert_eq!(bench.marks_drawn().pivot, None);
    assert_eq!(bench.marks_drawn().points.len(), 2);
}

#[gpui_kit::test]
fn a_mark_chooses_its_part(cx: &mut TestAppContext) {
    let mut bench = marked(LAMP, cx);
    bench.press("shift-p");
    // Through the head, which is before it.
    let light = bench.mark_of(LIGHT).at;
    bench.click_mark(light, Modifiers::none());
    assert_eq!(bench.marked_rows(), [LIGHT]);
    bench.is_marked_at(bench.marks_drawn().pivot.expect("a pivot"), LIGHT_AT);
    let plug = bench.mark_of(PLUG).at;
    bench.click_mark(plug, Modifiers::control());
    assert_eq!(bench.marked_rows(), [LIGHT, PLUG]);

    // Without the marks, the click is on the head.
    bench.press("shift-p");
    let light = bench.seen_in_window(LIGHT_AT);
    bench.cx.simulate_click(light, Modifiers::none());
    for _ in 0..200 {
        bench.settle();
        if bench.marked_rows().len() == 1 {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    let chosen = bench.marked_rows();
    assert!(chosen == [HEAD] || chosen == [HEAD + 1], "{chosen:?}");
}

#[gpui_kit::test]
fn no_name_of_a_mark_is_over_another(cx: &mut TestAppContext) {
    let mut bench = marked(&long_names(), cx);
    bench.press("shift-p");
    let points = bench.marks_drawn().points;
    let read: Vec<(usize, Bounds<Pixels>)> = points
        .iter()
        .filter_map(|point| Some((point.row, point.name_at?)))
        .collect();
    assert!(read.len() >= 2 && read.len() < points.len(), "{read:?}");
    for (row, name) in &read {
        for (other, its) in read.iter().filter(|(other, _)| other != row) {
            assert!(!name.intersects(its), "{row} {name:?} over {other} {its:?}");
        }
        for mark in points.iter().filter(|mark| mark.row != *row) {
            let is_over = name.contains(&mark.at) || name.contains(&mark.dot);
            assert!(!is_over, "{row} {name:?} over the mark of {}", mark.row);
        }
    }
}

#[gpui_kit::test]
fn the_names_of_the_marks_leave_the_picture_to_the_model(cx: &mut TestAppContext) {
    let mut bench = marked(&board(12, 8, "place_"), cx);
    bench.press("shift-p");
    let points = bench.marks_drawn().points;
    assert_eq!(points.len(), 96);
    let names: Vec<Bounds<Pixels>> = points.iter().filter_map(|point| point.name_at).collect();
    // No number of points takes them all away: it is the room that decides.
    assert!(names.len() > 12 && names.len() < 96, "{}", names.len());
    let area =
        |bounds: &Bounds<Pixels>| f32::from(bounds.size.width) * f32::from(bounds.size.height);
    let covered: f32 = names.iter().map(area).sum();
    let picture = area(&bench.picture_of_marks());
    assert!(covered <= picture / 20.0, "{covered} of {picture}");
}

/// A desk with two lamps that each have a bulb in their shade, and a plug.
const DESK: &str = "\
local lamp = require('./lamp.kasset')
return ka.model({ version = 1, make = function()
local one = lamp:make()
return ka.part('desk', {
ka.part('top', { ka.box(2, 0.1, 0.8) }),
one:move(-0.6, 0.1, 0):named('lamp_1'),
one:move(0.6, 0.1, 0):named('lamp_2'),
ka.point('plug'):move(0, 0, 0.5) })
end })
";
const DESK_LAMP: &str = "\
return ka.model({ version = 1, make = function()
return ka.part('lamp', {
ka.part('body', { ka.box(0.2, 0.2, 0.2) }),
ka.part('shade', { ka.box(0.1, 0.1, 0.1):move(0, 0.2, 0), ka.point('bulb'):move(0, 0.3, 0) }) })
end })
";

#[gpui_kit::test]
fn a_name_on_several_marks_says_whose_each_is(cx: &mut TestAppContext) {
    let mut bench = marked_of(&[("desk.kasset", DESK), ("lamp.kasset", DESK_LAMP)], cx);
    bench.press("shift-p");
    // By the occurrence it is in, and not by the shade that holds it.
    assert_eq!(
        bench.names_drawn(),
        ["bulb · lamp_1", "bulb · lamp_2", "plug"]
    );
}

#[gpui_kit::test]
fn a_name_without_room_comes_under_the_pointer(cx: &mut TestAppContext) {
    let mut bench = marked(&long_names(), cx);
    bench.press("shift-p");
    let points = bench.marks_drawn().points;
    let before = bench.names_from_points();
    let silent = points.iter().find(|point| point.name.is_none());
    let silent = silent.expect("a mark whose name has no room").clone();
    bench
        .cx
        .simulate_mouse_move(silent.at, None, Modifiers::none());
    bench.settle();
    let name = bench.mark_of(silent.row).name;
    assert!(name.is_some_and(|name| name.starts_with("a_rather_long_name")));
    // The others stay where they are.
    let mut now = bench.names_from_points();
    now.remove(&silent.row);
    assert_eq!(now, before);

    let away = silent.at + point(px(0.0), px(300.0));
    bench.cx.simulate_mouse_move(away, None, Modifiers::none());
    bench.settle();
    assert_eq!(bench.mark_of(silent.row).name, None);
    assert_eq!(bench.names_from_points(), before);
}

#[gpui_kit::test]
fn the_names_keep_their_places_while_the_model_turns(cx: &mut TestAppContext) {
    let mut bench = marked(&long_names(), cx);
    bench.press("2");
    bench.press("shift-p");
    let before = bench.names_from_points();
    let is_under = |(across, down): &(f32, f32)| across.abs() < 0.5 && *down > 0.0;
    assert!(!before.values().all(is_under), "all are under: {before:?}");
    let points = bench.marks_drawn().points;
    let left = points.iter().map(|point| f32::from(point.at.x));
    let left = left.fold(f32::INFINITY, f32::min);
    let from = point(px(left - 100.0), points[0].at.y + px(300.0));
    presses_at(&mut bench, from);
    for step in 1..=5 {
        goes_to(&mut bench, from + point(px(20.0 * step as f32), px(0.0)));
        bench.one_image();
        let now = bench.names_from_points();
        // No name comes, none goes, and each is where it was from its point.
        assert_eq!(
            now.keys().collect::<Vec<_>>(),
            before.keys().collect::<Vec<_>>(),
            "{step}"
        );
        for (row, (across, down)) in &now {
            let (was_across, was_down) = before[row];
            let moved = (across - was_across).abs().max((down - was_down).abs());
            assert!(moved < 0.5, "{step}: {row} moved by {moved}");
        }
    }
    let turned = bench.mark_of(points[0].row).at;
    assert!(apart(turned, points[0].at) > 1.0, "the model turned");
    // Once the hand rests, they are laid out again for what is seen.
    lets_go(&mut bench, from + point(px(100.0), px(0.0)));
    let round = |names: BTreeMap<usize, (f32, f32)>| -> Vec<(usize, i32, i32)> {
        let names = names.into_iter();
        names
            .map(|(row, (across, down))| (row, across.round() as i32, down.round() as i32))
            .collect()
    };
    assert_ne!(round(bench.names_from_points()), round(before));
}

/// Which side of its point a name is on, from where it is.
fn side_of((across, down): (f32, f32)) -> &'static str {
    match across.abs() < down.abs() {
        true if down > 0.0 => "under",
        true => "over",
        false if across > 0.0 => "right",
        false => "left",
    }
}

impl Bench {
    /// The camera goes around the model, to its right, in degrees.
    fn turns_by(&mut self, degrees: f32) {
        let turn = |library: &mut Library, cx: &mut Context<Library>| {
            let act = |view: &mut ModelView, cx: &mut Context<ModelView>| {
                view.act(Act::Turn(degrees, 0.0), cx);
            };
            library.view.update(cx, act);
        };
        self.library.update(&mut self.cx, turn);
    }

    /// The names that are read, or fade, by the row of their point: their side, and how much of them
    /// there is.
    fn names_shown(&self) -> BTreeMap<usize, (&'static str, f32)> {
        let points = self.marks_drawn().points.into_iter();
        let shown = points.filter_map(|point| {
            let away = point.name_at?.center() - point.at;
            let side = side_of((f32::from(away.x), f32::from(away.y)));
            Some((point.row, (side, point.name_shown)))
        });
        shown.collect()
    }
}

#[gpui_kit::test]
fn a_small_turn_changes_few_names(cx: &mut TestAppContext) {
    let mut bench = marked(&long_names(), cx);
    bench.press("2");
    bench.press("shift-p");
    let sides = |bench: &Bench| {
        let names = bench.names_from_points().into_iter();
        let sides = names.map(|(row, away)| (row, side_of(away)));
        sides.collect::<BTreeMap<_, _>>()
    };
    // From a little to the right of the row, then as little to its left: the nearest are at its other end.
    bench.turns_by(10.0);
    bench.settle();
    let before = sides(&bench);
    assert!(before.len() >= 4, "{before:?}");
    bench.turns_by(-20.0);
    bench.settle();
    let now = sides(&bench);
    let kept = before
        .iter()
        .filter(|(row, side)| now.get(*row) == Some(*side));
    let kept = kept.count();
    let count = before.len();
    assert!(
        kept * 5 >= count * 4,
        "{kept} of {count}: {before:?} {now:?}"
    );
}

/// Two points with long names, far apart on a board: seen from its side, and from a little above, one is
/// before the other.
const TWO_NAMES: &str = "\
return ka.model({ version = 1, make = function()
return ka.part('board', { ka.box(4, 2, 0.1),
ka.point('a_rather_long_name_on_the_left'):move(-0.6, 0, 0.06),
ka.point('a_rather_long_name_on_the_right'):move(0.6, 0.39, 0.06) })
end })
";

#[gpui_kit::test]
fn a_name_that_changes_its_side_fades(cx: &mut TestAppContext) {
    let mut bench = marked(TWO_NAMES, cx);
    bench.press("shift-p");
    let before = bench.names_shown();
    assert_eq!(before.len(), 2, "{before:?}");
    // Each image of what moves, to see how much of a name there is.
    bench.calm(false);
    // From the side, the two names under their points would cover each other.
    bench.turns_by(50.0);
    let mut images = Vec::new();
    for _ in 0..120 {
        bench.one_image();
        images.push(bench.names_shown());
    }
    let last = images.last().cloned().unwrap_or_default();
    let mut has_moved = false;
    for (row, (was, _)) in &before {
        let Some((side, shown)) = last.get(row).copied() else {
            continue;
        };
        if side == *was {
            continue;
        }
        has_moved = true;
        assert!(shown > 0.99, "{row}: {last:?}");
        // It leaves its side, then comes on the other: it is never wholly on either while it goes.
        let seen: Vec<(&str, f32)> = images
            .iter()
            .map(|names| names.get(row).copied().unwrap_or(("none", 0.0)))
            .collect();
        let first = seen.iter().position(|(on, _)| *on == side).unwrap_or(0);
        assert!(seen[first].1 < 0.9, "{row} came at once: {seen:?}");
        let left = seen[..first]
            .iter()
            .any(|(on, by)| *on != side && *by < 0.9);
        assert!(left, "{row} did not leave: {seen:?}");
    }
    assert!(has_moved, "no name changed its side: {before:?} {last:?}");
}

#[gpui_kit::test]
fn the_point_of_a_hidden_part_has_no_mark(cx: &mut TestAppContext) {
    let mut bench = marked(LAMP, cx);
    bench.press("shift-p");
    bench.click_row(HEAD);
    bench.press("h");
    assert_eq!(bench.names_drawn(), ["plug"]);
    bench.press("h");
    assert_eq!(bench.names_drawn(), ["light", "plug"]);
}

#[gpui_kit::test]
fn the_marks_are_not_in_the_picture(cx: &mut TestAppContext) {
    let mut bench = marked(LAMP, cx);
    bench.click_row(PLUG);
    bench.draw_whole();
    bench.settle();
    let (before, draws) = (bench.screen.picture(), bench.draws());
    bench.press("shift-p");
    let marks = bench.marks_drawn();
    assert!(marks.points.len() == 2 && marks.pivot.is_some());
    // The card draws nothing for them.
    assert_eq!(bench.draws(), draws);
    assert_eq!(difference(&before, &bench.screen.picture()), 0.0);
}

/// A shelf with the slot that it carries, and a point beside it.
const SHELF: &str = "\
return ka.model({ version = 1, make = function()
return ka.part('shelf', {
ka.box(1, 0.1, 0.4),
ka.volume('slot', 0.4, 0.3, 0.2):move(0.2, 0.3, 0),
ka.point('plug'):move(-0.5, 0, 0) })
end })
";

#[gpui_kit::test]
fn a_volume_is_outlined_with_the_points(cx: &mut TestAppContext) {
    let mut bench = marked(SHELF, cx);
    assert!(bench.marks_drawn().points.is_empty(), "nobody asked");
    bench.press("shift-p");
    assert_eq!(bench.names_drawn(), ["plug", "slot"]);
    let points = bench.marks_drawn().points;
    let slot = points
        .iter()
        .find(|point| point.name.as_deref() == Some("slot"));
    let slot = slot.expect("the slot");
    bench.is_marked_at(slot.at, Vec3::new(0.2, 0.3, 0.0));
    // Its twelve edges, from corner to corner.
    let half = Vec3::new(0.2, 0.15, 0.1);
    let corners: Vec<Point<Pixels>> = (0..8)
        .map(|at: usize| {
            let side = |bit: usize| if (at >> bit) & 1 == 0 { -1.0 } else { 1.0 };
            let corner = Vec3::new(side(0), side(1), side(2)) * half;
            bench.seen_in_window(Vec3::new(0.2, 0.3, 0.0) + corner)
        })
        .collect();
    // The plug has none.
    let outlines = bench.marks_drawn().outlines;
    let rows: Vec<usize> = outlines.iter().map(|(row, _)| *row).collect();
    assert_eq!(rows, [slot.row]);
    let edges = &outlines[0].1;
    assert_eq!(edges.len(), 12);
    let nearest = |at: Point<Pixels>| {
        let away = corners.iter().map(|corner| apart(at, *corner));
        away.fold(f32::INFINITY, f32::min)
    };
    for [from, to] in edges {
        assert!(
            nearest(*from) < 1.0 && nearest(*to) < 1.0,
            "{from:?} {to:?}"
        );
    }

    bench.press("shift-p");
    assert!(bench.marks_drawn().points.is_empty());
    assert!(bench.marks_drawn().outlines.is_empty());
}

/// A shelf whose slot is a shape: a box, and a hook of many triangles.
const SHAPED: &str = "\
return ka.model({ version = 1, make = function()
return ka.part('shelf', {
ka.box(1, 0.1, 0.4),
ka.volume('slot', ka.box(0.4, 0.3, 0.2):move(0.2, 0.3, 0)),
ka.volume('hook', ka.turned({ { 0.05, 0 }, { 0.05, 0.3 }, { 0, 0.3 } }):move(-0.3, 0.3, 0)) })
end })
";

#[gpui_kit::test]
fn a_volume_of_any_shape_is_outlined(cx: &mut TestAppContext) {
    let mut bench = marked(SHAPED, cx);
    bench.press("shift-p");
    assert_eq!(bench.names_drawn(), ["hook", "slot"]);
    let points = bench.marks_drawn().points;
    let row = |name: &str| {
        let point = points.iter().find(|it| it.name.as_deref() == Some(name));
        point.expect(name).row
    };
    let outlines = bench.marks_drawn().outlines;
    let edges = |name: &str| {
        let found = outlines.iter().find(|(at, _)| *at == row(name));
        found.map(|(_, edges)| edges.clone()).expect(name)
    };
    // A shape of a few triangles has all its edges, from corner to corner of its faces.
    let slot = edges("slot");
    assert_eq!(slot.len(), 18);
    let corners: Vec<Point<Pixels>> = (0..8)
        .map(|at: usize| {
            let side = |bit: usize| if (at >> bit) & 1 == 0 { -1.0 } else { 1.0 };
            let corner = Vec3::new(side(0), side(1), side(2)) * Vec3::new(0.2, 0.15, 0.1);
            bench.seen_in_window(Vec3::new(0.2, 0.3, 0.0) + corner)
        })
        .collect();
    let nearest = |at: Point<Pixels>| {
        let away = corners.iter().map(|corner| apart(at, *corner));
        away.fold(f32::INFINITY, f32::min)
    };
    for [from, to] in &slot {
        assert!(
            nearest(*from) < 1.0 && nearest(*to) < 1.0,
            "{from:?} {to:?}"
        );
    }
    // Another one has its edges too, wherever it is.
    assert!(!edges("hook").is_empty(), "the hook");
}

/// A stool, and a long volume beside it whose middle is far out of the picture.
const STOOL: &str = "\
return ka.model({ version = 1, make = function()
return ka.part('stool', { ka.box(0.4, 0.5, 0.4):move(0, 0.25, 0),
ka.volume('bench', 40, 0.3, 0.3):move(-20.3, 0.15, 0) })
end })
";

#[gpui_kit::test]
fn a_volume_is_outlined_when_its_middle_is_out_of_the_picture(cx: &mut TestAppContext) {
    let mut bench = marked(STOOL, cx);
    bench.press("shift-p");
    let drawn = bench.marks_drawn();
    // Its point is not seen: no mark, no name.
    assert!(drawn.points.is_empty(), "{:?}", drawn.points);
    let middle = bench.seen_in_window(Vec3::new(-20.3, 0.15, 0.0));
    let picture = bench.picture_of_marks();
    assert!(!picture.contains(&middle), "{middle:?} is in {picture:?}");
    // Its edges that cross the picture are drawn, and only in it.
    let [(_, edges)] = drawn.outlines.as_slice() else {
        panic!("one outline is wanted: {:?}", drawn.outlines);
    };
    assert!(edges.len() >= 4, "{edges:?}");
    let inside = picture.dilate(px(1.0));
    for [from, to] in edges {
        assert!(
            inside.contains(from) && inside.contains(to),
            "{from:?} {to:?} out of {picture:?}"
        );
    }
}

/// How the arrow of a mark goes in the window, from its point: its length, and how much it goes along a
/// way of the model, from 1 for the same way to -1 for the other.
fn arrow_of(bench: &Bench, mark: &DrawnPoint, place: Vec3, way: Vec3) -> (f32, f32) {
    let Some(Face::Arrow(end)) = mark.face else {
        panic!(
            "{:?} is wanted to have an arrow: {:?}",
            mark.name, mark.face
        );
    };
    let of = |way: Point<Pixels>| (f32::from(way.x), f32::from(way.y));
    let (x, y) = of(end - mark.at);
    let (across, down) = of(bench.seen_in_window(place + way * 0.1) - mark.at);
    let same = (x * across + y * down) / (x.hypot(y) * across.hypot(down));
    (x.hypot(y), same)
}

#[gpui_kit::test]
fn a_point_shows_which_way_it_faces(cx: &mut TestAppContext) {
    let mut bench = marked(LAMP, cx);
    bench.press("shift-p");
    // From its right, the way the front of the lamp faces goes across the picture.
    bench.press("3");
    bench.settle();
    let mut lengths = Vec::new();
    for (row, place) in [(LIGHT, LIGHT_AT), (PLUG, PLUG_AT)] {
        let mark = bench.mark_of(row);
        let (length, same) = arrow_of(&bench, &mark, place, Vec3::Z);
        assert!(same > 0.99, "{row}: {same}");
        assert!((length - ARROW).abs() < 0.5, "{row}: {length}");
        // It goes past the blue axis that it is along: the two are not taken one for the other.
        let axis = mark.axes[2].expect("its Z axis");
        let axis = f32::from((axis - mark.at).x).hypot(f32::from((axis - mark.at).y));
        assert!(length > axis + 10.0, "{row}: {length} against {axis}");
        lengths.push(length);
    }
    // It has the same size when the window is smaller, as the dot of the point has.
    bench.resize(900.0, 700.0);
    bench.settle();
    let mark = bench.mark_of(PLUG);
    let (length, same) = arrow_of(&bench, &mark, PLUG_AT, Vec3::Z);
    assert!(same > 0.99 && (length - lengths[1]).abs() < 0.5, "{length}");

    // A volume has none.
    let mut bench = marked(SHELF, cx);
    bench.press("shift-p");
    bench.press("3");
    bench.settle();
    let faces: Vec<(Option<String>, bool)> = bench
        .marks_drawn()
        .points
        .into_iter()
        .map(|point| (point.name, matches!(point.face, Some(Face::Arrow(_)))))
        .collect();
    assert!(
        faces.contains(&(Some("plug".to_owned()), true)),
        "{faces:?}"
    );
    assert!(
        faces.contains(&(Some("slot".to_owned()), false)),
        "{faces:?}"
    );
}

/// A point that is turned up, one that is mirrored along Z and one that is mirrored along X, at three heights of a
/// tall box: the camera frames the box, and not the points.
const TURNED: &str = "\
return ka.model({ version = 1, make = function()
return ka.part('rig', {
ka.box(0.4, 1, 0.4):move(0, 0.5, 0),
ka.point('up'):turn('x', -90):move(0, 0.1, 0),
ka.point('flipped'):mirror('z'):move(0, 0.5, 0),
ka.point('aside'):mirror('x'):move(0, 0.9, 0) })
end })
";

#[gpui_kit::test]
fn a_point_that_is_turned_or_mirrored_shows_it(cx: &mut TestAppContext) {
    let mut bench = marked(TURNED, cx);
    bench.press("shift-p");
    bench.press("3");
    bench.settle();
    let points = bench.marks_drawn().points;
    let found = |name: &str| {
        let point = points.iter().find(|it| it.name.as_deref() == Some(name));
        point
            .unwrap_or_else(|| panic!("{name}: {points:?}"))
            .clone()
    };
    // Where the matrix of each puts its +Z: up, back, and still forward as only its X is mirrored.
    for (name, at, way) in [
        ("up", 0.1, Vec3::Y),
        ("flipped", 0.5, -Vec3::Z),
        ("aside", 0.9, Vec3::Z),
    ] {
        let mark = found(name);
        let (length, same) = arrow_of(&bench, &mark, Vec3::new(0.0, at, 0.0), way);
        assert!(same > 0.99, "{name}: {same}");
        // Up is a little short of it: the camera is a little above, and nearer to the top.
        assert!(
            length > ARROW * 0.95 && length < ARROW * 1.05,
            "{name}: {length}"
        );
    }
}

#[gpui_kit::test]
fn a_point_that_comes_at_the_eye_has_a_sign_and_not_a_stain(cx: &mut TestAppContext) {
    let mut bench = marked(LAMP, cx);
    bench.press("shift-p");
    // The front of the lamp comes at the camera, and goes away from it when seen from behind.
    for (key, face) in [("2", Face::Toward), ("4", Face::Away)] {
        bench.press(key);
        bench.settle();
        // The light is where the camera looks at: the plug is beside it, and perspective makes its way lean.
        assert_eq!(bench.mark_of(LIGHT).face, Some(face), "{key}");
    }
}
