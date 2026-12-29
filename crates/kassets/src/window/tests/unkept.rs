//! What is changed and not kept: the dots of the list of the parts, and what the foot says.

use super::parts::*;
use super::textures::{dressed, folder_of, hover, open_in};
use super::*;

/// The rows of the list, the whole model first.
const WHOLE_ROW: usize = 0;

const CHANGED: &str = "Changed, not kept";
const HOLDS: &str = "Holds a changed part";

/// What the dot of a row says, when it has one.
fn dot(row: usize, cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, _| {
        let dot = window.try_find(("part-dot", row))?;
        Some(dot.label().unwrap_or_default().to_owned())
    })
}

/// The rows that have a dot.
fn dotted(cx: &mut VisualTestContext) -> Vec<usize> {
    let rows = [WHOLE_ROW, LEFT, LEFT_WOOD, CORE, RIGHT];
    rows.into_iter()
        .filter(|row| dot(*row, cx).is_some())
        .collect()
}

/// What the foot says, when it says something.
fn foot(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, _| {
        let foot = window.try_find("part-unkept")?;
        Some(foot.label().unwrap_or_default().to_owned())
    })
}

fn on(id: &'static str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.click(id, cx));
    settle(cx);
}

fn on_row(row: usize, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.click(("part", row), cx));
    settle(cx);
}

fn fold(row: usize, unfolds: bool, view: &Entity<ModelView>, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| {
        view.parts.fold(row, unfolds);
        cx.notify();
    });
    settle(cx);
}

/// The boxes in a window where the whole list is seen, with the wood of the left one chosen.
fn chosen_wood(cx: &mut TestAppContext) -> (Screen, Entity<ModelView>, VisualTestContext) {
    let (screen, view, mut cx) = open_boxes(cx);
    cx.simulate_resize(around(1500.0, 740.0));
    settle(&mut cx);
    click_at(ON_LEFT, Modifiers::none(), &mut cx);
    assert_eq!(chosen(&view, &cx), [LEFT_WOOD]);
    (screen, view, cx)
}

#[gpui_kit::test]
fn a_changed_part_has_a_dot_in_the_list(cx: &mut TestAppContext) {
    let (_, _, mut cx) = chosen_wood(cx);
    assert_eq!(dotted(&mut cx), [0; 0]);

    on("part-metal-track", &mut cx);
    assert_eq!(dotted(&mut cx), [LEFT_WOOD]);
    assert_eq!(dot(LEFT_WOOD, &mut cx).as_deref(), Some(CHANGED));

    // Given back by its arrow.
    on("part-metal-back", &mut cx);
    assert_eq!(dotted(&mut cx), [0; 0]);

    // And by undo.
    on("part-metal-track", &mut cx);
    on("part-undo", &mut cx);
    assert_eq!(dotted(&mut cx), [0; 0]);

    // What is said of the whole model is seen there, and on all it reaches.
    on_row(WHOLE_ROW, &mut cx);
    // Its look comes folded: its settings are what it is chosen for.
    on("look", &mut cx);
    on("part-metal-track", &mut cx);
    assert_eq!(dotted(&mut cx), [WHOLE_ROW, LEFT, LEFT_WOOD, CORE, RIGHT]);
    on("part-all", &mut cx);
    assert_eq!(dotted(&mut cx), [0; 0]);
}

#[gpui_kit::test]
fn a_folded_object_says_that_a_part_in_it_is_changed(cx: &mut TestAppContext) {
    let (_, view, mut cx) = chosen_wood(cx);
    on("part-metal-track", &mut cx);
    assert_eq!(dot(LEFT, &mut cx), None);

    fold(LEFT, false, &view, &mut cx);
    assert_eq!(dot(LEFT, &mut cx).as_deref(), Some(HOLDS));
    assert_eq!(dot(RIGHT, &mut cx), None);
    fold(LEFT, true, &view, &mut cx);
    assert_eq!(dot(LEFT, &mut cx), None);

    // Changed as a whole, it has the dot of a part, unfolded too.
    on_row(LEFT, &mut cx);
    on("part-metal-track", &mut cx);
    assert_eq!(dot(LEFT, &mut cx).as_deref(), Some(CHANGED));
}

#[gpui_kit::test]
fn a_material_changed_everywhere_marks_all_its_parts(cx: &mut TestAppContext) {
    let (_, view, mut cx) = chosen_wood(cx);
    press("m", &mut cx);
    assert_eq!(chosen(&view, &cx), [RIGHT, LEFT_WOOD]);
    on("part-metal-track", &mut cx);
    assert_eq!(dotted(&mut cx), [LEFT_WOOD, RIGHT]);
}

#[gpui_kit::test]
fn the_foot_says_what_is_not_kept(cx: &mut TestAppContext) {
    let (_, _, mut cx) = chosen_wood(cx);
    assert_eq!(foot(&mut cx), None);

    on("part-metal-track", &mut cx);
    let said = "Not kept, 1 part changed: left / Wood";
    assert_eq!(foot(&mut cx).as_deref(), Some(said));
    // A hidden part is one that is changed: Keep writes it.
    on_row(RIGHT, &mut cx);
    press("h", &mut cx);
    let said = "Not kept, 2 parts changed: left / Wood, right";
    assert_eq!(foot(&mut cx).as_deref(), Some(said));

    // They are listed for the pointer.
    assert!(!has("part-unkept-list", &mut cx));
    hover("part-unkept", &mut cx);
    assert!(has("part-unkept-list", &mut cx));
    hover("part-undo", &mut cx);
    assert!(!has("part-unkept-list", &mut cx));

    on("part-all", &mut cx);
    assert_eq!(foot(&mut cx), None);
}

#[gpui_kit::test]
fn nothing_is_said_of_a_texture_that_is_only_pointed_at(cx: &mut TestAppContext) {
    let folder = folder_of(&[("red.png", [200, 30, 30])]);
    let (_, view, mut cx) = open_in(&folder, cx);
    press("t", &mut cx);
    hover("texture-red.png", &mut cx);
    dressed(&view, &mut cx);
    assert_eq!((dot(LEFT_WOOD, &mut cx), foot(&mut cx)), (None, None));

    cx.update(|window, cx| window.click("texture-red.png", cx));
    dressed(&view, &mut cx);
    on("textures-back", &mut cx);
    assert_eq!(dot(LEFT_WOOD, &mut cx).as_deref(), Some(CHANGED));
    assert!(foot(&mut cx).is_some());
}
