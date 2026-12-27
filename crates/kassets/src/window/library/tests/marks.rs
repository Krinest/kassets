//! The points of a model and the pivot of a part, over the picture.

use gpui_kit::Bounds;

use super::scripts::trusted;
use super::*;
use crate::window::tests::difference;
use crate::window::view::{Drawn, DrawnPoint};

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
    let (mut bench, _) = trusted(&[("a.luau", text)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.resize(1500.0, 1200.0);
    bench.press("enter");
    bench.settle();
    bench
}

/// A long board with so many points along it, the first at its left.
fn with_points(count: usize) -> String {
    format!(
        "return ka.model({{ version = 1, make = function()
local things = {{ ka.box(4, 0.1, 0.4) }}
for i = 1, {count} do
table.insert(things, ka.point('place_' .. i):move((i - 1) / ({count} - 1) * 4 - 2, 0.05, 0))
end
return ka.part('board', things)
end }})
"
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
fn many_points_do_not_cover_the_model_with_names(cx: &mut TestAppContext) {
    let mut bench = marked(&with_points(12), cx);
    bench.press("shift-p");
    assert_eq!(bench.names_drawn().len(), 12);

    let mut bench = marked(&with_points(13), cx);
    bench.press("shift-p");
    let points = bench.marks_drawn().points;
    assert_eq!(points.len(), 13);
    assert!(bench.names_drawn().is_empty());
    // The one under the pointer, and the one that is chosen.
    let mut rows: Vec<usize> = points.iter().map(|point| point.row).collect();
    rows.sort_unstable();
    let at = bench.mark_of(rows[2]).at;
    bench.cx.simulate_mouse_move(at, None, Modifiers::none());
    bench.settle();
    assert_eq!(bench.names_drawn(), ["place_3"]);
    let other = bench.mark_of(rows[7]).at;
    bench.click_mark(other, Modifiers::none());
    bench.cx.simulate_mouse_move(at, None, Modifiers::none());
    bench.settle();
    assert_eq!(bench.names_drawn(), ["place_3", "place_8"]);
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
