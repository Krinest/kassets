//! The parts that are chosen, in the view and in the list.

use gpui_kit::SharedString;
use kassets_core::model::{Material, Mesh, Model as Geometry, Part, Surface};

use super::super::parts::Tree;
use super::*;

// The rows of the list.
pub const LEFT: usize = 1;
pub const LEFT_WOOD: usize = 2;
pub const CORE: usize = 3;
pub const RIGHT: usize = 4;

/// On a side of each box, in a picture of 1500 x 400 seen from the front.
pub const ON_LEFT: (f32, f32) = (499.0, 200.0);
pub const ON_RIGHT: (f32, f32) = (1001.0, 200.0);

/// The sides of a box, each with its own corners.
pub fn a_box(material: usize, side: f32) -> Mesh {
    let mut surface = Surface {
        material: Some(material),
        ..Surface::default()
    };
    for (across, up) in [
        (Vec3::X, Vec3::Y),
        (Vec3::Y, Vec3::X),
        (Vec3::Y, Vec3::Z),
        (Vec3::Z, Vec3::Y),
        (Vec3::Z, Vec3::X),
        (Vec3::X, Vec3::Z),
    ] {
        let out = across.cross(up);
        let first = surface.positions.len() as u32;
        let corners = [-across - up, across - up, across + up, up - across];
        let corners = corners.map(|corner| (corner + out) * side / 2.0);
        surface.positions.extend(corners);
        surface.normals.extend([out; 4]);
        let sides = [[0, 1, 2], [0, 2, 3]];
        let sides = sides.map(|corners| corners.map(|corner| first + corner));
        surface.triangles.extend(sides);
    }
    Mesh {
        name: String::new(),
        surfaces: vec![surface],
    }
}

/// Two boxes side by side in a frame. The left one hides another one, which it holds.
pub fn boxes() -> Model {
    let reading = boxes_of(["Wood", "Metal"].map(|name| Material {
        name: name.into(),
        ..Material::default()
    }));
    shown_as("boxes", &reading)
}

/// A model that was read, as the window shows it.
pub fn shown_as(name: &'static str, reading: &Reading) -> Model {
    let folder = Folder::open(demo()).unwrap();
    let facts = Facts::of(Path::new("model.glb"), reading, &folder).unwrap();
    let prepared = Prepared::new(&folder, &reading.model, &Limits::default());
    let name: SharedString = name.into();
    Model {
        file: format!("{name}.glb").into(),
        parts: Arc::new(Tree::of(&name, &facts)),
        opened: opened(reading, &folder),
        facts: Arc::new(facts),
        name,
        ..named(prepared)
    }
}

/// The same with these materials: the one of both boxes, and the one of what is held.
pub fn boxes_of(materials: [Material; 2]) -> Reading {
    let part = |name: &str, parent: Option<usize>, x: f32, mesh: Option<usize>| Part {
        name: name.into(),
        rank: 1,
        parent,
        // The one that is held is in the middle of its holder.
        local: Mat4::from_translation(Vec3::X * if name == "core" { 0.0 } else { x }),
        world: Mat4::from_translation(Vec3::X * x),
        mesh,
        volume: None,
    };
    let model = Geometry {
        parts: vec![
            part("frame", None, 0.0, None),
            part("left", Some(0), -0.75, Some(0)),
            part("core", Some(1), -0.75, Some(1)),
            part("right", Some(0), 0.75, Some(0)),
        ],
        meshes: vec![a_box(0, 1.0), a_box(1, 0.4)],
        materials: materials.into(),
        ..Geometry::default()
    };
    Reading {
        model,
        findings: Vec::new(),
    }
}

/// The boxes from the front, in a picture with room for the panel beside them. Nothing to wait for.
pub fn open_boxes(cx: &mut TestAppContext) -> (Screen, Entity<ModelView>, VisualTestContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    open_these(boxes(), cx)
}

/// The same for another model, once the kit is there.
pub fn open_these(
    model: Model,
    cx: &mut TestAppContext,
) -> (Screen, Entity<ModelView>, VisualTestContext) {
    let (screen, view, mut cx) = open_model(model, 2, cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.simulate_resize(around(1500.0, 400.0));
    cx.simulate_keystrokes("2");
    settle(&mut cx);
    (screen, view, cx)
}

pub fn chosen(view: &Entity<ModelView>, cx: &VisualTestContext) -> Vec<usize> {
    view.read_with(cx, |view, _| view.parts.chosen().to_vec())
}

pub fn click_at(place: (f32, f32), held: Modifiers, cx: &mut VisualTestContext) {
    cx.simulate_click(at(place.0, place.1), held);
    settle(cx);
}

pub fn has(id: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.try_find(id).is_some())
}

/// As the button of the window does, which is over the view: it stays without a part.
pub fn open_the_panel(view: &Entity<ModelView>, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| view.turn_panel(true, cx));
    settle(cx);
    assert!(has("parts-panel", cx));
}

pub fn close_the_panel(view: &Entity<ModelView>, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| view.turn_panel(false, cx));
    settle(cx);
    assert!(!has("parts-panel", cx));
}

pub fn press(key: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(key);
    settle(cx);
}

#[gpui_kit::test]
fn a_click_takes_the_most_precise_part(cx: &mut TestAppContext) {
    let (_, view, mut cx) = open_boxes(cx);
    let none = Modifiers::none();
    click_at(ON_LEFT, none, &mut cx);
    assert_eq!(chosen(&view, &cx), [LEFT_WOOD]);
    click_at(ON_RIGHT, none, &mut cx);
    assert_eq!(chosen(&view, &cx), [RIGHT]);
    // A click that turns the model is none.
    cx.simulate_mouse_down(at(499.0, 200.0), MouseButton::Left, none);
    cx.simulate_mouse_move(at(509.0, 200.0), MouseButton::Left, none);
    cx.simulate_mouse_up(at(509.0, 200.0), MouseButton::Left, none);
    settle(&mut cx);
    assert_eq!(chosen(&view, &cx), [RIGHT]);
    click_at((10.0, 10.0), none, &mut cx);
    assert_eq!(chosen(&view, &cx), [0_usize; 0]);
}

#[gpui_kit::test]
fn a_model_that_is_not_cut_does_not_move(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open_boxes(cx);
    let place = |screen: &Screen| screen.shown.borrow().as_ref().map(|(_, bounds)| *bounds);
    let across = |cx: &VisualTestContext| {
        let now = cx.executor().now();
        view.read_with(cx, |view, _| view.pose.seen(now).1)
    };
    let before = (state(&view, &cx).0, place(&screen));
    assert!(!has("parts-panel", &mut cx));

    click_at(ON_LEFT, Modifiers::none(), &mut cx);
    assert!(has("parts-panel", &mut cx));
    assert_eq!((state(&view, &cx).0, place(&screen)), before);
    assert_eq!(across(&cx), 0.0);
    // The second click lands where the first one did.
    click_at(ON_LEFT, Modifiers::none(), &mut cx);
    assert_eq!(chosen(&view, &cx), [LEFT]);

    // Two of them do not centre the view on a part.
    press("shift-left", &mut cx);
    let camera = state(&view, &cx).0;
    assert_ne!(camera, before.0);
    double_click(at(ON_RIGHT.0, ON_RIGHT.1), &mut cx);
    settle(&mut cx);
    assert_eq!(state(&view, &cx).0, camera);
    assert!(!chosen(&view, &cx).is_empty());
}

#[gpui_kit::test]
fn a_part_chosen_in_the_list_is_outlined_in_the_view(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open_boxes(cx);
    // The controls that come do not reach the row under the pointer.
    cx.simulate_resize(around(1900.0, 600.0));
    press("p", &mut cx);
    let before = screen.picture();
    // It is behind the side of the box that holds it.
    cx.update(|window, cx| window.click(("part", CORE), cx));
    settle(&mut cx);
    assert_eq!(chosen(&view, &cx), [CORE]);
    let after = screen.picture();
    let pixels = before.rgba.as_chunks::<4>().0.iter();
    let pixels = pixels.zip(after.rgba.as_chunks::<4>().0).enumerate();
    let changed = pixels.filter(|(_, (one, other))| one != other);
    let places: Vec<usize> = changed.map(|(at, _)| at % before.width as usize).collect();
    assert!(places.len() > 20, "{} pixels", places.len());
    let half = before.width as usize / 2;
    assert!(places.iter().all(|x| *x < half));

    // The outline goes with the choice.
    press("escape", &mut cx);
    assert_eq!(difference(&before, &screen.picture()), 0.0);
}

#[gpui_kit::test]
fn several_parts_are_chosen(cx: &mut TestAppContext) {
    let (_, view, mut cx) = open_boxes(cx);
    let ctrl = Modifiers {
        control: true,
        ..Modifiers::none()
    };
    click_at(ON_LEFT, Modifiers::none(), &mut cx);
    click_at(ON_RIGHT, ctrl, &mut cx);
    assert_eq!(chosen(&view, &cx), [LEFT_WOOD, RIGHT]);
    click_at(ON_LEFT, ctrl, &mut cx);
    assert_eq!(chosen(&view, &cx), [RIGHT]);
}

#[gpui_kit::test]
fn the_parts_are_chosen_with_the_keys_alone(cx: &mut TestAppContext) {
    let (_, view, mut cx) = open_boxes(cx);
    let camera = state(&view, &cx).0;
    press("p", &mut cx);
    assert!(has("parts-panel", &mut cx));
    for expected in 0..=LEFT_WOOD {
        press("down", &mut cx);
        assert_eq!(chosen(&view, &cx), [expected]);
    }
    press("shift-down", &mut cx);
    assert_eq!(chosen(&view, &cx), [LEFT_WOOD, CORE]);
    press("up", &mut cx);
    press("u", &mut cx);
    assert_eq!(chosen(&view, &cx), [LEFT]);
    // Folded: the row under it is the next box.
    press("left", &mut cx);
    press("down", &mut cx);
    assert_eq!(chosen(&view, &cx), [RIGHT]);
    assert_eq!(state(&view, &cx).0, camera);

    press("escape", &mut cx);
    assert_eq!(chosen(&view, &cx), [0_usize; 0]);
    assert!(has("parts-panel", &mut cx));
    // The list lets go of the keys, which are those of the picture again, and stays.
    press("escape", &mut cx);
    assert!(has("parts-panel", &mut cx));
    press("left", &mut cx);
    assert_ne!(state(&view, &cx).0, camera);
}

#[gpui_kit::test]
fn a_panel_that_is_closed_gives_the_keys_back_to_the_picture(cx: &mut TestAppContext) {
    let (_, view, mut cx) = open_boxes(cx);
    let camera = state(&view, &cx).0;
    // The list has them.
    press("p", &mut cx);
    press("down", &mut cx);
    assert!(!chosen(&view, &cx).is_empty());
    close_the_panel(&view, &mut cx);
    press("left", &mut cx);
    assert_ne!(state(&view, &cx).0, camera);
}

#[gpui_kit::test]
fn a_search_that_finds_no_part_says_it(cx: &mut TestAppContext) {
    let (_, view, mut cx) = open_boxes(cx);
    press("p", &mut cx);
    assert!(!has("no-part-found", &mut cx));
    view.update(&mut cx, |view, cx| {
        view.parts.search("velvet");
        cx.notify();
    });
    settle(&mut cx);
    assert!(has("no-part-found", &mut cx));
}
