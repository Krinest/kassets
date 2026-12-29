//! The objects of a model that are the same, chosen together.

use kassets_core::changes::{Changes, Target};
use kassets_core::model::{Material, Model as Geometry, Part};

use super::super::choice::How;
use super::super::parts::Twins;
use super::super::trials::Way;
use super::changes::{changes, click_row};
use super::parts::*;
use super::*;

// The rows of the list. Each caster has two materials, and the last one is a copy with a mesh of its
// own.
const CASTERS: [usize; 3] = [1, 4, 7];
const LOAD: usize = 10;
const PADS: [usize; 2] = [11, 12];

/// Three casters under a load, which is the wood of one alone, and two pads.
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
            volume: None,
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
            part("pad_that_is_under_the_left_of_the_load", 3.0, Some(3)),
            part("pad_that_is_under_the_right_of_the_load", 4.0, Some(3)),
        ],
        meshes: vec![caster(), caster(), a_box(0, 0.5), a_box(1, 0.2)],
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

/// Where what a hand goes to is, once a part is chosen.
fn under_the_hand(cx: &mut VisualTestContext) -> Vec<(&'static str, Bounds<Pixels>)> {
    let controls = [
        "part-holder",
        "part-hide",
        "part-texture",
        "part-tint",
        "part-roughness-track",
        "part-metal-track",
    ];
    cx.update(|window, _| controls.map(|id| (id, window.find(id).bounds())).into())
}

#[gpui_kit::test]
fn what_is_under_the_hand_does_not_move_when_the_same_parts_are_counted(cx: &mut TestAppContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    // The controls have all their room, then they scroll.
    for tall in [900.0, 400.0] {
        let (_, view, mut cx) = open_these(trolley(), cx);
        cx.simulate_resize(around(1500.0, tall));
        open_the_panel(&view, &mut cx);
        let choose = |row: usize, cx: &mut VisualTestContext| {
            view.update(cx, |view, cx| {
                view.parts.choose(row, How::Alone);
                cx.notify();
            });
        };
        // Nothing is compared for the whole model.
        choose(0, &mut cx);
        settle(&mut cx);
        choose(CASTERS[0], &mut cx);
        // The images that come before the background has done anything.
        for _ in 0..4 {
            cx.update(|window, cx| window.simulate_next_frame(cx));
        }
        assert!(!has("part-same", &mut cx), "they are counted already");
        let before = under_the_hand(&mut cx);

        cx.update(|_, cx| cx.set_reduce_motion(false));
        let mut images = 0;
        while pass(Duration::from_millis(16), &mut cx) {
            assert_eq!(
                under_the_hand(&mut cx),
                before,
                "image {images}, {tall} high"
            );
            images += 1;
        }
        assert!(images > 2, "the count does not fade in");
        assert!(has("part-same", &mut cx));
        assert_eq!(under_the_hand(&mut cx), before);

        // Others, with another count, or none. The look of a part of one material has no line for
        // its materials: it is compared with that of another part of one material.
        let mut alone = None;
        for (row, is_counted, is_of_two) in [
            (PADS[0], true, false),
            (LOAD, false, false),
            (CASTERS[1], true, true),
        ] {
            choose(row, &mut cx);
            settle(&mut cx);
            assert_eq!(has("part-same", &mut cx), is_counted);
            let now = under_the_hand(&mut cx);
            let like = match is_of_two {
                true => &before,
                false => &*alone.get_or_insert_with(|| now.clone()),
            };
            assert_eq!(&now, like, "row {row}, {tall} high");
        }

        // A long name is cut for the count, which is whole.
        choose(PADS[1], &mut cx);
        settle(&mut cx);
        let [name, same, holder] = ["part-name", "part-same", "part-holder"]
            .map(|id| cx.update(|window, _| window.find(id).bounds()));
        assert!(name.right() <= same.left() && same.right() <= holder.left());
        // It can still be told: some ten letters are left to it.
        assert!(name.size.width >= px(70.0), "{name:?}");
        cx.update(|_, cx| cx.set_reduce_motion(true));
    }
}

#[gpui_kit::test]
fn a_change_on_all_of_them_is_one_step(cx: &mut TestAppContext) {
    let (view, mut cx) = open_trolley(cx);
    // High enough for the look of the casters, which have two materials, to be whole.
    cx.simulate_resize(around(1500.0, 800.0));
    settle(&mut cx);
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

#[gpui_kit::test]
fn a_mirrored_one_is_counted_and_said_to_be_so(cx: &mut TestAppContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let folder = Folder::open(demo()).unwrap();
    let chair = demo().join("chair.glb");
    let reading = read_model(&folder, &chair, &Limits::default()).unwrap();
    let (_, view, mut cx) = open_these(shown_as("chair", &reading), cx);
    open_the_panel(&view, &mut cx);
    let twins = |view: &Entity<ModelView>, cx: &VisualTestContext| {
        view.read_with(cx, |view, _| view.parts.said().and_then(|said| said.same))
    };
    let mut both = Twins {
        count: 2,
        mirrored: 1,
        are_known: true,
    };
    view.update(&mut cx, |view, cx| {
        let armrest = Target::Object("chair/frame/armrest_left".into());
        let row = view.parts.tree().places()[&armrest];
        view.parts.choose(row, How::Alone);
        cx.notify();
    });
    settle(&mut cx);
    assert_eq!(twins(&view, &cx), Some(both));

    // The same file, read again: what was said stays until the objects are compared.
    view.update(&mut cx, |view, cx| {
        let tree = view.parts.tree().clone();
        view.parts.show(tree, true);
        cx.notify();
        both.are_known = false;
        assert_eq!(view.parts.said().unwrap().same, Some(both));
        both.are_known = true;
    });
    settle(&mut cx);
    assert_eq!(twins(&view, &cx), Some(both));
}
