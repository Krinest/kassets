//! The objects of a model that are the same, chosen together.

use kassets_core::changes::{Changes, Target};
use kassets_core::model::{Material, Model as Geometry, Part};

use super::super::trials::Way;
use super::changes::{changes, click_row};
use super::parts::*;
use super::*;

// The rows of the list. Each caster has two materials, and the last one is a copy with a mesh of its
// own.
const CASTERS: [usize; 3] = [1, 4, 7];
const LOAD: usize = 10;

/// Three casters under a load, which is the wood of one alone.
fn trolley() -> Model {
    let caster = || {
        let mut mesh = a_box(0, 0.5);
        mesh.surfaces.extend(a_box(1, 0.3).surfaces);
        mesh
    };
    let part = |name: &str, x: f32, mesh: Option<usize>| {
        let place = Mat4::from_translation(Vec3::X * x) * Mat4::from_rotation_y(x);
        Part {
            name: name.into(),
            rank: 1,
            parent: mesh.map(|_| 0),
            local: place,
            world: place,
            mesh,
        }
    };
    let materials = ["Wood", "Metal"].map(|name| Material {
        name: name.into(),
        ..Material::default()
    });
    let model = Geometry {
        parts: vec![
            part("trolley", 0.0, None),
            part("caster_1", -1.0, Some(0)),
            part("caster_2", 0.0, Some(0)),
            part("caster_3", 1.0, Some(1)),
            part("load", 2.0, Some(2)),
        ],
        meshes: vec![caster(), caster(), a_box(0, 0.5)],
        materials: materials.into(),
        ..Geometry::default()
    };
    let reading = Reading {
        model,
        findings: Vec::new(),
    };
    shown_as("trolley", &reading)
}

fn open_trolley(cx: &mut TestAppContext) -> (Entity<ModelView>, VisualTestContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let (_, view, mut cx) = open_these(trolley(), cx);
    open_the_panel(&view, &mut cx);
    (view, cx)
}

fn undo(view: &Entity<ModelView>, cx: &mut VisualTestContext) -> bool {
    let is_undone = view.update(cx, |view, cx| {
        cx.notify();
        view.trials.travel(Way::Undo).is_some()
    });
    settle(cx);
    is_undone
}

#[gpui_kit::test]
fn the_same_objects_are_chosen_together(cx: &mut TestAppContext) {
    let (view, mut cx) = open_trolley(cx);
    click_row(LOAD, &mut cx);
    assert!(!has("part-same", &mut cx));
    // The key does nothing there.
    press("a", &mut cx);
    assert_eq!(chosen(&view, &cx), [LOAD]);

    let [first, second, last] = CASTERS;
    click_row(second, &mut cx);
    click("part-same", &mut cx);
    // The keys of the list stay where they were.
    assert_eq!(chosen(&view, &cx), [first, last, second]);
    assert!(!has("part-same", &mut cx));

    // A material of one of them, with the key.
    click_row(last + 1, &mut cx);
    assert!(has("part-same", &mut cx));
    press("a", &mut cx);
    assert_eq!(chosen(&view, &cx), [first + 1, second + 1, last + 1]);
    press("escape", &mut cx);
    assert_eq!(chosen(&view, &cx), [0_usize; 0]);
}

#[gpui_kit::test]
fn a_change_on_all_of_them_is_one_step(cx: &mut TestAppContext) {
    let (view, mut cx) = open_trolley(cx);
    click_row(CASTERS[0], &mut cx);
    press("a", &mut cx);
    click("part-metal-track", &mut cx);
    let changed = changes(&view, &cx);
    // Each of them has its own change: nothing says that they are the same.
    let places: Vec<&Target> = changed.iter().map(|(place, _)| place).collect();
    let casters = [1, 2, 3].map(|rank| Target::Object(format!("trolley/caster_{rank}")));
    assert_eq!(places, casters.iter().collect::<Vec<_>>());
    press("h", &mut cx);
    let hidden = view.read_with(&cx, |view, _| view.trials.hidden_count());
    assert_eq!(hidden, 6);

    assert!(undo(&view, &mut cx));
    assert_eq!(changes(&view, &cx), changed);
    assert!(undo(&view, &mut cx));
    assert_eq!(changes(&view, &cx), Changes::default());
    assert!(!undo(&view, &mut cx));
}
