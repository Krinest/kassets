//! The layers over a part: where each is seen, their stack, and what is done in it.

use std::collections::HashSet;

use gpui_kit::SharedString;
use kassets_core::changes::{
    Changes, LayerChange, LayerId, Layers, MOST_LAYERS, Mask, Said, Setting, Share, Target, Tint,
};
use kassets_core::model::{Material, Mesh, Model as Geometry, Part};

use super::super::choice::How;
use super::super::trials::{Change, History, Stack, Way};
use super::parts::*;
use super::textures::{GREEN, RED, dressed, folder_of, hover, label, open_in};
use super::*;

const LEFT_ONE: &str = "frame/left";

/// The layers of what is chosen, as they are.
fn stack(view: &Entity<ModelView>, cx: &VisualTestContext) -> Stack {
    let stack = |view: &ModelView| {
        let (targets, pieces) = (view.parts.targets(), view.parts.pieces());
        view.trials.stack(&targets, &pieces)
    };
    view.read_with(cx, |view, _| stack(view))
}

/// The numbers of the layers, from the highest to the lowest.
fn order(view: &Entity<ModelView>, cx: &VisualTestContext) -> Vec<u64> {
    let rows = stack(view, cx).rows;
    rows.iter().map(|row| row.id.get()).collect()
}

fn names(view: &Entity<ModelView>, cx: &VisualTestContext) -> Vec<String> {
    let rows = stack(view, cx).rows;
    rows.iter().map(|row| row.name.to_string()).collect()
}

fn changes(view: &Entity<ModelView>, cx: &VisualTestContext) -> Changes {
    view.read_with(cx, |view, _| view.trials.changes())
}

/// What is said of the layers of the wood of one box.
fn said_on(object: &str, view: &Entity<ModelView>, cx: &VisualTestContext) -> Layers {
    changes(view, cx).layers(&Target::MaterialOf {
        object: object.into(),
        material: "Wood".into(),
    })
}

fn history(view: &Entity<ModelView>, cx: &VisualTestContext) -> History {
    view.read_with(cx, |view, _| view.trials.history())
}

/// Says something of the layer of this number, as a control does.
fn say(number: u64, what: LayerChange, view: &Entity<ModelView>, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| {
        let targets = view.parts.targets();
        let on = LayerId::new(number);
        view.trials.change(Change::Done(what), on, || targets);
        cx.notify();
    });
    settle(cx);
}

fn share(value: f32) -> Share {
    Share::new(value).unwrap()
}

/// Adds a layer of this colour over all that is under it, as high as the others, and keeps the name
/// it is given.
fn add(colour: [u8; 3], view: &Entity<ModelView>, cx: &mut VisualTestContext) -> u64 {
    press("n", cx);
    press("enter", cx);
    let number = order(view, cx)[0];
    let tint = LayerChange::Setting(Setting::Tint(Said::To(Tint(colour))));
    say(number, tint, view, cx);
    say(number, LayerChange::Strength(share(1.0)), view, cx);
    number
}

fn click(id: &str, cx: &mut VisualTestContext) {
    let id = SharedString::from(id.to_owned());
    cx.update(|window, cx| window.click(id, cx));
    settle(cx);
}

/// Of the row of a layer.
fn click_of(what: &'static str, number: u64, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.click((what, number), cx));
    settle(cx);
}

fn undo(view: &Entity<ModelView>, cx: &mut VisualTestContext) {
    let is_done = view.update(cx, |view, cx| {
        cx.notify();
        view.trials.travel(Way::Undo).is_some()
    });
    settle(cx);
    assert!(is_done);
}

/// The places of the pixels that are clearly not the same.
fn changed(one: &Picture, other: &Picture) -> HashSet<usize> {
    let pixels = one.rgba.as_chunks::<4>().0.iter();
    let pixels = pixels.zip(other.rgba.as_chunks::<4>().0).enumerate();
    let is_changed = |one: &[u8; 4], other: &[u8; 4]| {
        let mut both = one.iter().zip(other);
        both.any(|(one, other)| one.abs_diff(*other) > 12)
    };
    let changed = pixels.filter(|(_, (one, other))| is_changed(one, other));
    changed.map(|(at, _)| at).collect()
}

/// A small box on a large one, in one part: it has edges, a hollow around the foot of the small one,
/// and tops.
fn step() -> Model {
    let (mut large, mut small) = (a_box(0, 1.0), a_box(0, 0.5));
    for place in &mut small.surfaces[0].positions {
        *place += Vec3::Y * 0.75;
    }
    large.surfaces.append(&mut small.surfaces);
    let model = Geometry {
        parts: vec![Part {
            name: "step".into(),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(0),
            volume: None,
        }],
        meshes: vec![Mesh {
            name: String::new(),
            surfaces: large.surfaces,
        }],
        materials: vec![Material {
            name: "Wood".into(),
            ..Material::default()
        }],
        ..Geometry::default()
    };
    let findings = Vec::new();
    shown_as("step", &Reading { model, findings })
}

#[gpui_kit::test]
fn a_layer_covers_only_what_its_mask_says(cx: &mut TestAppContext) {
    let folder = folder_of(&[]);
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let (screen, view, mut cx) = open_these(step(), cx);
    let folder = Folder::open(folder.path()).unwrap();
    view.update(&mut cx, |view, _| view.open_folder(&folder));
    click_at((750.0, 230.0), Modifiers::none(), &mut cx);
    cx.simulate_resize(around(2200.0, 700.0));
    // From a corner and above, to see tops and sides.
    view.update(&mut cx, |view, cx| {
        view.act(Act::Look(View::ThreeQuarters), cx);
    });
    settle(&mut cx);
    hover("part-metal-track", &mut cx);
    let before = screen.picture();
    let number = add(RED, &view, &mut cx);

    let seen = |mask: Mask, key: &str, cx: &mut VisualTestContext| {
        click("part-mask", cx);
        click(&format!("part-mask-{key}"), cx);
        hover("part-metal-track", cx);
        dressed(&view, cx);
        let layers = said_on_whole(&view, cx);
        let layer = layers.list.iter().find(|it| it.id.get() == number);
        assert_eq!(layer.unwrap().mask, mask);
        changed(&before, &screen.picture())
    };
    let everywhere = seen(Mask::Everywhere, "everywhere", &mut cx);
    let edges = seen(Mask::Edges, "edges", &mut cx);
    let hollows = seen(Mask::Hollows, "hollows", &mut cx);
    let above = seen(Mask::FromAbove, "from-above", &mut cx);
    let patches = seen(Mask::Patches, "patches", &mut cx);
    let all = everywhere.len();
    assert!(all > 5_000, "{all} pixels");
    for (name, some) in [
        ("edges", &edges),
        ("hollows", &hollows),
        ("from above", &above),
        ("patches", &patches),
    ] {
        let count = some.len();
        assert!(count > 30 && count < all * 9 / 10, "{name}: {count}");
        let outside = some.difference(&everywhere).count();
        // The light that it sends beside it, at most.
        assert!(outside * 20 < count, "{name}: {outside} of {count}");
    }
    // An edge is no hollow, and the sides that are seen do not look up.
    let both = edges.intersection(&hollows).count();
    assert!(both * 10 < hollows.len(), "{both} of {}", hollows.len());
    assert!(above.len() < all / 2, "{} of {all}", above.len());
}

/// The layers of the first place that has some.
fn said_on_whole(view: &Entity<ModelView>, cx: &VisualTestContext) -> Layers {
    let changes = changes(view, cx);
    let mut all = changes.layered().map(|(_, layers)| layers.clone());
    all.next().expect("there is a layer")
}

#[gpui_kit::test]
fn the_order_of_the_layers_is_seen(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open_in(&folder_of(&[]), cx);
    let shown = |cx: &mut VisualTestContext| {
        hover("part-metal-track", cx);
        dressed(&view, cx);
        screen.picture()
    };
    let before = shown(&mut cx);
    let low = add(RED, &view, &mut cx);
    let red = shown(&mut cx);
    let high = add(GREEN, &view, &mut cx);
    let green = shown(&mut cx);
    assert!(difference(&before, &red) > 0.02 && difference(&red, &green) > 0.02);
    assert_eq!(order(&view, &cx), [high, low]);

    // By the keys, then back in one step.
    press("alt-down", &mut cx);
    assert_eq!(order(&view, &cx), [low, high]);
    assert_eq!(difference(&red, &shown(&mut cx)), 0.0);
    // The lowest goes no lower.
    press("alt-down", &mut cx);
    undo(&view, &mut cx);
    assert_eq!(order(&view, &cx), [high, low]);
    assert_eq!(difference(&green, &shown(&mut cx)), 0.0);

    // By the pointer: the highest is dropped under the other one.
    let place = |number: u64, cx: &mut VisualTestContext| {
        let row = cx.update(|window, _| window.find(("layer", number)).bounds());
        point(row.left() + px(60.0), row.center().y)
    };
    let (from, to) = (place(high, &mut cx), place(low, &mut cx));
    let (none, left) = (Modifiers::none(), MouseButton::Left);
    cx.simulate_mouse_move(from, None, none);
    cx.simulate_mouse_down(from, left, none);
    cx.simulate_mouse_move(from + point(px(0.0), px(8.0)), Some(left), none);
    settle(&mut cx);
    let past = to + point(px(0.0), px(6.0));
    cx.simulate_mouse_move(past, Some(left), none);
    settle(&mut cx);
    cx.simulate_mouse_up(past, left, none);
    settle(&mut cx);
    assert_eq!(order(&view, &cx), [low, high]);
    assert_eq!(difference(&red, &shown(&mut cx)), 0.0);
    // The keys are still those of the stack.
    press("alt-up", &mut cx);
    assert_eq!(order(&view, &cx), [high, low]);
}

#[gpui_kit::test]
fn a_layer_of_no_strength_changes_nothing(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open_in(&folder_of(&[]), cx);
    let before = screen.picture();
    let number = add(RED, &view, &mut cx);
    let at = |strength: f32, cx: &mut VisualTestContext| {
        say(number, LayerChange::Strength(share(strength)), &view, cx);
        hover("part-metal-track", cx);
        dressed(&view, cx);
        difference(&before, &screen.picture())
    };
    assert!(at(1.0, &mut cx) > 0.02);
    assert_eq!(at(0.0, &mut cx), 0.0);
    // It is still in the stack, and says so.
    let strength = stack(&view, &cx).rows[0].strength;
    assert_eq!(strength, Some(share(0.0)));
    // In the middle of its line.
    click("part-strength-track", &mut cx);
    let strength = stack(&view, &cx).rows[0].strength;
    assert_eq!(strength, Some(share(0.5)));

    // A hidden one changes nothing either, by its eye and by the key.
    let half = screen.picture();
    assert!(difference(&before, &half) > 0.02);
    click_of("layer-eye", number, &mut cx);
    dressed(&view, &mut cx);
    assert_eq!(difference(&before, &screen.picture()), 0.0);
    click_of("layer", number, &mut cx);
    press("h", &mut cx);
    dressed(&view, &mut cx);
    assert_eq!(difference(&half, &screen.picture()), 0.0);
    assert_eq!(view.read_with(&cx, |view, _| view.trials.hidden_count()), 0);
}

#[gpui_kit::test]
fn the_masks_of_a_model_are_computed_once(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open_in(&folder_of(&[]), cx);
    let before = screen.picture();
    let number = add(RED, &view, &mut cx);
    let is_waiting =
        |cx: &VisualTestContext| view.read_with(cx, |view, _| view.card().unwrap().is_waiting());
    let mask = |mask, number, cx: &mut VisualTestContext| {
        view.update(cx, |view, cx| {
            let (on, targets) = (LayerId::new(number), view.parts.targets());
            let mask = Change::Done(LayerChange::Mask(mask));
            view.trials.change(mask, on, || targets);
            cx.notify();
        });
        redraw(cx);
    };
    // The window is drawn without them, and they come later.
    mask(Mask::Edges, number, &mut cx);
    assert!(is_waiting(&cx));
    dressed(&view, &mut cx);
    hover("part-metal-track", &mut cx);
    let edges = screen.picture();
    assert!(difference(&before, &edges) > 0.0);

    // From now on nothing is waited for: not the other mask, nor another part.
    mask(Mask::Hollows, number, &mut cx);
    assert!(!is_waiting(&cx));
    mask(Mask::Edges, number, &mut cx);
    assert!(!is_waiting(&cx));
    settle(&mut cx);
    assert_eq!(difference(&edges, &screen.picture()), 0.0);
    view.update(&mut cx, |view, cx| {
        view.parts.choose(RIGHT, How::Alone);
        cx.notify();
    });
    settle(&mut cx);
    let other = add(GREEN, &view, &mut cx);
    mask(Mask::Edges, other, &mut cx);
    assert!(!is_waiting(&cx));
}

#[gpui_kit::test]
fn a_layer_has_the_name_it_was_given(cx: &mut TestAppContext) {
    let (_, view, mut cx) = open_in(&folder_of(&[]), cx);
    let name = |words: &'static str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| window.input(words, cx));
        settle(cx);
    };
    // Its name is asked for as it comes, and all of it is selected.
    press("n", &mut cx);
    name("Old paint", &mut cx);
    press("enter", &mut cx);
    assert_eq!(names(&view, &cx), ["Old paint"]);
    assert_eq!(&*said_on(LEFT_ONE, &view, &cx).list[0].name, "Old paint");
    let row = cx.update(|window, _| window.find(("layer", 1_u64)).label().map(str::to_owned));
    assert_eq!(row.as_deref(), Some("Old paint"));

    // The keys are those of the stack again. Escape gives up, and no name is no name.
    press("f2", &mut cx);
    name("Something else", &mut cx);
    press("escape", &mut cx);
    assert_eq!(names(&view, &cx), ["Old paint"]);
    press("f2", &mut cx);
    press("backspace", &mut cx);
    press("enter", &mut cx);
    assert_eq!(names(&view, &cx), ["Old paint"]);

    // One that is given none is called by what it is.
    press("n", &mut cx);
    press("enter", &mut cx);
    assert_eq!(names(&view, &cx), ["Layer 1", "Old paint"]);
    press("n", &mut cx);
    press("enter", &mut cx);
    assert_eq!(names(&view, &cx), ["Layer 2", "Layer 1", "Old paint"]);

    // Each is one step.
    for left in [2, 1] {
        undo(&view, &mut cx);
        assert_eq!(names(&view, &cx).len(), left);
    }
    undo(&view, &mut cx);
    assert_eq!(names(&view, &cx), ["Layer 1"]);
    undo(&view, &mut cx);
    assert!(changes(&view, &cx).is_empty() && !history(&view, &cx).can_undo);
}

#[gpui_kit::test]
fn a_layer_has_the_controls_of_a_material(cx: &mut TestAppContext) {
    let folder = folder_of(&[("red.png", RED)]);
    let (_, view, mut cx) = open_in(&folder, cx);
    press("n", &mut cx);
    press("enter", &mut cx);
    assert!(has("part-strength-track", &mut cx) && has("part-mask", &mut cx));
    click("part-roughness-track", &mut cx);
    assert_eq!(label("part-texture", &mut cx), "Texture: No texture");
    press("t", &mut cx);
    click("texture-red.png", &mut cx);
    dressed(&view, &mut cx);
    press("escape", &mut cx);
    assert_eq!(label("part-texture", &mut cx), "Texture: red, colour");
    let layer = &said_on(LEFT_ONE, &view, &cx).list[0];
    assert_eq!(layer.settings.roughness, Some(Said::To(share(0.5))));
    assert!(layer.settings.texture.is_some());
    let all = changes(&view, &cx);
    assert!(all.iter().all(|(_, settings)| settings.is_empty()));

    // Its arrow leaves it to what is under, and the material has its own.
    assert!(has("part-roughness-back", &mut cx));
    press("escape", &mut cx);
    assert!(!has("part-roughness-back", &mut cx) && !has("part-strength-track", &mut cx));
    assert_eq!(label("part-texture", &mut cx), "Texture: No texture");
    click_of("layer", 1, &mut cx);
    click("part-roughness-back", &mut cx);
    let layer = &said_on(LEFT_ONE, &view, &cx).list[0];
    assert_eq!(layer.settings.roughness, None);

    // Its cross takes it away without a question, and what it was comes back.
    let before = changes(&view, &cx);
    click_of("layer-remove", 1, &mut cx);
    assert!(changes(&view, &cx).is_empty() && !has("part-strength-track", &mut cx));
    undo(&view, &mut cx);
    assert_eq!(changes(&view, &cx), before);
}

#[gpui_kit::test]
fn no_layer_is_put_that_would_not_be_drawn(cx: &mut TestAppContext) {
    let (_, view, mut cx) = open_in(&folder_of(&[]), cx);
    for _ in 0..MOST_LAYERS + 1 {
        press("n", &mut cx);
        press("enter", &mut cx);
    }
    assert_eq!(order(&view, &cx).len(), MOST_LAYERS);
    assert!(stack(&view, &cx).is_full);
}

#[gpui_kit::test]
fn the_layers_of_some_parts_only_are_said(cx: &mut TestAppContext) {
    let (_, view, mut cx) = open_in(&folder_of(&[]), cx);
    let own = add(RED, &view, &mut cx);
    assert!(!has("layer-note", &mut cx));
    // Both boxes: the layer of one is not in the stack, and is not lost.
    press("m", &mut cx);
    let both = stack(&view, &cx);
    assert_eq!((both.rows.len(), both.others), (0, 1));
    assert!(has("layer-note", &mut cx));
    let shared = add(GREEN, &view, &mut cx);
    assert_eq!(order(&view, &cx), [shared]);
    view.update(&mut cx, |view, cx| {
        view.parts.choose(LEFT_WOOD, How::Alone);
        cx.notify();
    });
    settle(&mut cx);
    let mut all = order(&view, &cx);
    all.sort_unstable();
    assert_eq!(all, [own, shared]);
}
