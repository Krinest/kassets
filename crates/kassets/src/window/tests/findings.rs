//! What there is to know about a model: said over the parts, and gone to by a click.

use gpui_kit::SharedString;
use kassets_core::model::{Material, Mesh, Part};

use super::changes::click_row;
use super::parts::*;
use super::textures::label;
use super::*;

const TURNED: &str = "finding-InsideOut";

fn boxes_right() -> Reading {
    boxes_of(["Wood", "Metal"].map(|name| Material {
        name: name.into(),
        ..Material::default()
    }))
}

/// The same with its triangles turned over, as a tool does that turns the faces.
fn turned(mut mesh: Mesh) -> Mesh {
    for surface in &mut mesh.surfaces {
        surface.triangles.iter_mut().for_each(|it| it.swap(1, 2));
        surface.normals.iter_mut().for_each(|it| *it = -*it);
    }
    mesh
}

/// The two boxes, the right one inside out.
fn right_turned() -> Reading {
    let mut reading = boxes_right();
    reading.model.meshes.push(turned(a_box(0, 1.0)));
    reading.model.parts[3].mesh = Some(2);
    reading
}

/// The rows of the list of the parts that have the sign.
fn signs(cx: &mut VisualTestContext) -> Vec<usize> {
    cx.update(|window, _| {
        let has_sign = |row: &usize| window.try_find(("part-finding", *row)).is_some();
        (0..=RIGHT).filter(has_sign).collect()
    })
}

fn sees_finding(key: &str, cx: &mut VisualTestContext) -> bool {
    let id = SharedString::from(format!("{TURNED}/{key}"));
    cx.update(|window, _| window.try_find(id).is_some())
}

#[gpui_kit::test]
fn a_model_with_nothing_wrong_says_nothing(cx: &mut TestAppContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let (_, view, mut cx) = open_these(shown_as("turned", &right_turned()), cx);
    open_the_panel(&view, &mut cx);
    // Without it, the silence that follows would say nothing.
    assert!(has("findings", &mut cx), "a box inside out is not said");

    let right = shown_as("boxes", &boxes_right());
    view.update(&mut cx, |view, cx| view.show(right, cx));
    settle(&mut cx);
    assert!(has("parts-panel", &mut cx));
    assert!(!has("findings", &mut cx));
    assert!(signs(&mut cx).is_empty());
}

#[gpui_kit::test]
fn a_finding_chooses_its_part(cx: &mut TestAppContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let (_, view, mut cx) = open_these(shown_as("boxes", &right_turned()), cx);
    open_the_panel(&view, &mut cx);
    assert!(has("findings", &mut cx), "a box inside out is not said");
    assert_eq!(label("findings", &mut cx), "1 thing to know");
    assert_eq!(signs(&mut cx), [RIGHT]);
    // It is closed until it is opened.
    assert!(!has(TURNED, &mut cx));
    click("findings", &mut cx);
    let said = label(TURNED, &mut cx);
    assert_eq!(said, "The part \"frame/right\" is inside out");

    click(TURNED, &mut cx);
    assert_eq!(chosen(&view, &cx), [RIGHT]);
    let near = state(&view, &cx).0;
    assert!(near.target.x > 0.3, "{near:?}");
    click("centre", &mut cx);
    let back = state(&view, &cx).0;
    assert!(back.target.x.abs() < 1e-3, "{back:?}");

    // The same thing on both is one line, which opens. The list is as it was left.
    let mut both = boxes_right();
    both.model.meshes[0] = turned(a_box(0, 1.0));
    let both = shown_as("both", &both);
    view.update(&mut cx, |view, cx| view.show(both, cx));
    settle(&mut cx);
    assert_eq!(label("findings", &mut cx), "2 things to know");
    assert_eq!(label(TURNED, &mut cx), "2 parts are inside out");
    assert!(!sees_finding("frame/left", &mut cx));
    click(TURNED, &mut cx);
    let mut all = chosen(&view, &cx);
    all.sort_unstable();
    assert_eq!(all, [LEFT, RIGHT]);
    assert!(sees_finding("frame/left", &mut cx) && sees_finding("frame/right", &mut cx));
    // Then one of them, by the keys.
    press("down", &mut cx);
    assert_eq!(chosen(&view, &cx), [LEFT]);
}

#[gpui_kit::test]
fn a_thousand_findings_are_listed_without_a_wait(cx: &mut TestAppContext) {
    let mut reading = boxes_right();
    // Apart from each other: nothing else is to be said of them.
    let small = a_box(0, 0.02);
    reading.model.meshes.extend([turned(small.clone()), small]);
    for at in 0..4_000 {
        let place = Vec3::new((at % 80) as f32 * 0.03, (at / 80) as f32 * 0.03, 1.0);
        reading.model.parts.push(Part {
            name: format!("box_{at:04}"),
            rank: 1,
            parent: Some(0),
            local: Mat4::from_translation(place),
            world: Mat4::from_translation(place),
            mesh: Some(if at < 1_000 { 2 } else { 3 }),
            volume: None,
        });
    }
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let (_, view, mut cx) = open_these(shown_as("many", &reading), cx);
    open_the_panel(&view, &mut cx);
    assert!(has("findings", &mut cx), "nothing is said of a thousand");
    assert_eq!(label("findings", &mut cx), "1,000 things to know");
    click("findings", &mut cx);
    click(TURNED, &mut cx);
    assert_eq!(chosen(&view, &cx).len(), 1_000);

    // Only those in sight are drawn, and a few around.
    let drawn = |cx: &mut VisualTestContext| {
        let all = (0..1_000).filter(|at| sees_finding(&format!("frame/box_{at:04}"), cx));
        all.collect::<Vec<usize>>()
    };
    let first = drawn(&mut cx);
    assert!(first.first() == Some(&0) && first.len() < 30, "{first:?}");
    press("end", &mut cx);
    let last = drawn(&mut cx);
    assert!(last.last() == Some(&999) && last.len() < 30, "{last:?}");
    assert_eq!(chosen(&view, &cx).len(), 1);
}

#[gpui_kit::test]
fn what_a_model_takes_in_memory_is_with_its_numbers(cx: &mut TestAppContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let folder = Folder::open(demo()).unwrap();
    let file = demo().join("chair_simple.glb");
    let reading = read_model(&folder, &file, &Limits::default()).unwrap();
    let (_, view, mut cx) = open_these(shown_as("chair", &reading), cx);
    open_the_panel(&view, &mut cx);
    // The panel is of the whole model as it opens, and of a part without them.
    assert!(has("model-memory", &mut cx));
    // The list of a part keeps a row in a window as low: a row out of it is clicked where it is whole.
    click_row(1, &mut cx);
    assert!(!has("model-memory", &mut cx));
    click_row(0, &mut cx);
    let said = label("model-memory", &mut cx);
    let memory = said.strip_prefix("Memory: ").unwrap();
    let inspected = inspect::said(&file);
    let line = format!("memory     {memory} on the card: ");
    assert!(inspected.contains(&line), "{line}\n{inspected}");
}
