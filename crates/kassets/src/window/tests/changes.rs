//! What is tried on a part: its controls, what they change in the picture, and what is hidden.

use std::fs;

use gpui_kit::{KeyDownEvent, KeyUpEvent, Keystroke};

use kassets_core::changes::{
    Changes, Given, LayerChange, Said, Setting, Settings, Share, Target, Tint,
};
use kassets_core::model::{Dressed, Material};
use tempfile::TempDir;

use super::super::parts::Tree;
use super::super::trials::{Change, Trials, Values, Way};
use super::super::variants::Of;
use super::parts::*;
use super::*;

fn half() -> Said<Share> {
    Said::To(Share::new(0.5).unwrap())
}

fn is_metal() -> Settings {
    Settings {
        metallic: Some(half()),
        ..Settings::default()
    }
}

fn wood_of(object: &str) -> Target {
    Target::MaterialOf {
        object: object.into(),
        material: "Wood".into(),
    }
}

/// The changes of these places.
fn of<const N: usize>(places: [(Target, Settings); N]) -> Changes {
    let mut changes = Changes::default();
    for (target, settings) in places {
        changes.put(target, settings);
    }
    changes
}

pub fn changes(view: &Entity<ModelView>, cx: &VisualTestContext) -> Changes {
    view.read_with(cx, |view, _| view.trials.changes())
}

fn hidden_count(view: &Entity<ModelView>, cx: &VisualTestContext) -> usize {
    view.read_with(cx, |view, _| view.trials.hidden_count())
}

/// What the controls show.
fn values(view: &Entity<ModelView>, cx: &VisualTestContext) -> Values {
    let values = view.read_with(cx, |view, _| view.trials.values(&view.parts.pieces(), None));
    values.expect("something is chosen")
}

/// The places of the pixels that are not the same.
fn moved(one: &Picture, other: &Picture) -> Vec<usize> {
    let pixels = one.rgba.as_chunks::<4>().0.iter();
    let pixels = pixels.zip(other.rgba.as_chunks::<4>().0).enumerate();
    let moved = pixels.filter(|(_, (one, other))| one != other);
    moved.map(|(at, _)| at).collect()
}

/// The low window is as wide for its height as the picture of `ON_LEFT`: the boxes grow with it
/// and stay out of the panel, which would make them glide and the pictures differ.
const LOW: f32 = 496.0 / 400.0;
/// On a side of each box, there.
const LOW_LEFT: (f32, f32) = (ON_LEFT.0 * LOW, ON_LEFT.1 * LOW);
const LOW_RIGHT: (f32, f32) = (ON_RIGHT.0 * LOW, ON_RIGHT.1 * LOW);

/// The boxes in a window as low as three rows of the list and the whole look of a part leave it.
fn open_low(cx: &mut TestAppContext) -> (Screen, Entity<ModelView>, VisualTestContext) {
    let (screen, view, mut cx) = open_boxes(cx);
    cx.simulate_resize(around(1500.0 * LOW, 400.0 * LOW));
    settle(&mut cx);
    (screen, view, cx)
}

/// The list of a picture as low as these keeps few rows: one that is out of it is clicked in a
/// window where the whole list is seen, which then takes its size back.
pub fn click_row(row: usize, cx: &mut VisualTestContext) {
    let (is_seen, before) = cx.update(|window, _| {
        let found = window.try_find(("part", row));
        let is_seen = found.is_some_and(|row| row.visible());
        (is_seen, window.viewport_size())
    });
    if !is_seen {
        cx.simulate_resize(size(before.width, px(1400.0)));
        settle(cx);
    }
    cx.update(|window, cx| window.click(("part", row), cx));
    settle(cx);
    if !is_seen {
        cx.simulate_resize(before);
        settle(cx);
    }
}

fn ctrl() -> Modifiers {
    Modifiers {
        control: true,
        ..Modifiers::none()
    }
}

#[gpui_kit::test]
fn a_part_changes_and_nothing_else_does(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open_low(cx);
    let before = screen.picture();
    click_at(LOW_LEFT, Modifiers::none(), &mut cx);
    // On the middle of the line: 50 %. The outline is not there while the hand is on it.
    click("part-metal-track", &mut cx);
    let after = screen.picture();
    let expected = of([(wood_of("frame/left"), is_metal())]);
    assert_eq!(changes(&view, &cx), expected);

    // Where the box is: what the picture loses without it.
    click_row(LEFT, &mut cx);
    click("part-hide", &mut cx);
    press("escape", &mut cx);
    cx.simulate_mouse_move(at(10.0, 10.0), None, Modifiers::none());
    settle(&mut cx);
    let places = |other: &Picture| -> Vec<[usize; 2]> {
        let width = before.width as usize;
        let moved = moved(&before, other).into_iter();
        moved.map(|at| [at % width, at / width]).collect()
    };
    let (there, changed) = (places(&screen.picture()), places(&after));
    assert!(changed.len() > 10_000, "{} pixels", changed.len());
    for axis in [0, 1] {
        let ends = |places: &[[usize; 2]]| {
            let along = places.iter().map(|at| at[axis]);
            (along.clone().min().unwrap(), along.max().unwrap())
        };
        let ((low, high), (first, last)) = (ends(&there), ends(&changed));
        assert!(
            low <= first && last <= high,
            "{first} to {last}, not {low} to {high}"
        );
    }
}

#[gpui_kit::test]
fn a_material_is_changed_wherever_it_is(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open_low(cx);
    let before = screen.picture();
    // What the box on the left has of its own does not hold against its material.
    click_at(LOW_LEFT, Modifiers::none(), &mut cx);
    click("part-roughness-track", &mut cx);
    click("part-metal-track", &mut cx);
    press("m", &mut cx);
    assert_eq!(chosen(&view, &cx), [RIGHT, LEFT_WOOD]);
    assert!(!has("part-everywhere", &mut cx));
    click("part-metal-track", &mut cx);

    let changes = changes(&view, &cx);
    let wood = Target::Material("Wood".into());
    assert_eq!(changes.get(&wood), is_metal());
    assert_eq!(changes.get(&wood_of("frame/left")).metallic, None);
    let places = moved(&before, &screen.picture());
    let (width, half) = (before.width as usize, before.width as usize / 2);
    let left = places.iter().filter(|at| **at % width < half).count();
    let right = places.len() - left;
    assert!(left > 10_000 && right > 10_000, "{left} and {right}");

    // Another choice is one part again.
    click_row(RIGHT, &mut cx);
    assert!(has("part-everywhere", &mut cx));
    click("part-everywhere", &mut cx);
    assert_eq!(chosen(&view, &cx), [LEFT_WOOD, RIGHT]);
}

#[gpui_kit::test]
fn several_parts_take_the_same_value(cx: &mut TestAppContext) {
    let (_, view, mut cx) = open_low(cx);
    click_at(LOW_LEFT, Modifiers::none(), &mut cx);
    click("part-metal-track", &mut cx);
    click_at(LOW_RIGHT, ctrl(), &mut cx);
    let shown = values(&view, &cx);
    assert_eq!(shown.metallic.word, Some("mixed"));
    assert_eq!(shown.roughness.word, None);
    // The notch is where they both were.
    assert_eq!(shown.metallic.opened, Share::new(0.0));

    // Even the value that one of them has.
    click("part-metal-track", &mut cx);
    let shown = values(&view, &cx);
    assert_eq!(
        (shown.metallic.word, shown.metallic.value.get()),
        (None, 0.5)
    );
    let expected = of([
        (wood_of("frame/left"), is_metal()),
        (wood_of("frame/right"), is_metal()),
    ]);
    assert_eq!(changes(&view, &cx), expected);
}

#[gpui_kit::test]
fn a_hidden_part_is_found_again(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open_low(cx);
    // The list keeps the height of a row over the controls, whole.
    cx.simulate_resize(around(1560.0, 480.0));
    settle(&mut cx);
    open_the_panel(&view, &mut cx);
    let before = screen.picture();
    click_at(ON_LEFT, Modifiers::none(), &mut cx);
    press("h", &mut cx);
    assert_eq!(hidden_count(&view, &cx), 1);
    let hidden = screen.picture();
    assert!(moved(&before, &hidden).len() > 10_000);
    // It is chosen, in the list, and has no outline: that is for the pointer on its row.
    assert_eq!(chosen(&view, &cx), [LEFT_WOOD]);
    click_row(LEFT_WOOD, &mut cx);
    let outline = moved(&hidden, &screen.picture()).len();
    assert!((50..20_000).contains(&outline), "{outline} pixels");

    // What it hid is under the click now.
    click_at(ON_LEFT, Modifiers::none(), &mut cx);
    assert_eq!(chosen(&view, &cx), [CORE]);
    press("h", &mut cx);
    assert_eq!(hidden_count(&view, &cx), 2);
    press("escape", &mut cx);
    click("show-hidden", &mut cx);
    assert_eq!(hidden_count(&view, &cx), 0);
    assert!(!has("show-hidden", &mut cx));
    assert!(changes(&view, &cx).is_empty());
    assert_eq!(difference(&before, &screen.picture()), 0.0);

    // One step brings them both back, and the same key shows what is chosen.
    let is_undone = view.update(&mut cx, |view, cx| {
        cx.notify();
        view.trials.travel(Way::Undo).is_some()
    });
    settle(&mut cx);
    assert!(is_undone);
    assert_eq!(hidden_count(&view, &cx), 2);
    click_row(CORE, &mut cx);
    press("h", &mut cx);
    assert_eq!(hidden_count(&view, &cx), 1);
    press("shift-h", &mut cx);
    assert_eq!(hidden_count(&view, &cx), 0);

    // The whole model stays.
    click_row(0, &mut cx);
    press("h", &mut cx);
    assert_eq!(hidden_count(&view, &cx), 0);
    assert!(!has("part-hide", &mut cx));
}

#[gpui_kit::test]
fn a_change_is_seen_at_the_next_image(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open_low(cx);
    click_at(LOW_LEFT, Modifiers::none(), &mut cx);
    let track = cx.update(|window, _| window.try_find("part-metal-track"));
    let line = track.expect("there is a control").bounds();
    let none = Modifiers::none();
    cx.simulate_mouse_move(line.center(), None, none);
    cx.simulate_mouse_down(line.center(), MouseButton::Left, none);
    settle(&mut cx);
    let counts = |cx: &VisualTestContext| {
        view.read_with(cx, |view, _| (view.card().unwrap().counts, view.draws))
    };
    let ([sent, worn], draws) = counts(&cx);
    let before = screen.picture();
    // All of them before the next image.
    cx.update(|window, cx| {
        for step in 1..=20 {
            let event = MouseMoveEvent {
                position: line.center() + point(px(step as f32), px(0.0)),
                pressed_button: Some(MouseButton::Left),
                modifiers: none,
            };
            window.dispatch_event(PlatformInput::MouseMove(event), cx);
        }
    });
    cx.run_until_parked();
    assert_eq!(counts(&cx), ([sent, worn + 1], draws + 1));
    assert!(moved(&before, &screen.picture()).len() > 10_000);

    let end = line.center() + point(px(20.0), px(0.0));
    cx.simulate_mouse_up(end, MouseButton::Left, none);
    settle(&mut cx);
    let ([now, _], after) = counts(&cx);
    assert_eq!((now, after), (sent, draws + 1));
    assert!(values(&view, &cx).metallic.value.get() > 0.5);
    // All of it is one step.
    let undone = view.update(&mut cx, |view, _| {
        (
            view.trials.travel(Way::Undo).is_some(),
            view.trials.changes(),
            view.trials.travel(Way::Undo).is_some(),
        )
    });
    assert_eq!(undone, (true, Changes::default(), false));
}

#[gpui_kit::test]
fn the_changes_are_not_those_of_the_model(cx: &mut TestAppContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let home = TempDir::new().unwrap();
    let file = home.path().join("chair.glb");
    fs::copy(demo().join("chair_simple.glb"), &file).unwrap();
    let before = (fs::read(&file).unwrap(), inspect::said(&file));
    let folder = Folder::open(home.path()).unwrap();
    let reading = read_model(&folder, &file, &Limits::default()).unwrap();
    let (_, view, mut cx) = open_these(shown_as("chair", &reading), cx);
    // As low as a window may be: the look of a part is whole under a row of the list.
    cx.simulate_resize(around(1500.0, 600.0));
    settle(&mut cx);

    press("p", &mut cx);
    // The first one after the whole model.
    press("down", &mut cx);
    press("down", &mut cx);
    click("part-metal-track", &mut cx);
    press("h", &mut cx);
    assert!(!changes(&view, &cx).is_empty());
    assert_eq!((fs::read(&file).unwrap(), inspect::said(&file)), before);
    // Nothing is beside it.
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 1);
}

#[gpui_kit::test]
fn the_colour_that_is_picked_is_the_one_that_is_drawn(cx: &mut TestAppContext) {
    let picked = Tint([138, 90, 60]);
    let (screen, view, mut window) = open_low(cx);
    // High enough for the whole picker.
    window.simulate_resize(around(1200.0, 700.0));
    settle(&mut window);
    click_at((349.0, 350.0), Modifiers::none(), &mut window);
    press("m", &mut window);
    click("part-tint", &mut window);
    type_in("part-tint-picker-hex-input", "#8a5a3c", &mut window);
    press("enter", &mut window);
    // The model goes back to the middle.
    close_the_panel(&view, &mut window);
    let tint = Settings {
        tint: Some(Said::To(picked)),
        ..Settings::default()
    };
    let wood = Target::Material("Wood".into());
    assert_eq!(changes(&view, &window), of([(wood, tint)]));

    // The same model, whose material has this colour.
    let material = |name: &str, base_color| Material {
        name: name.into(),
        base_color,
        ..Material::default()
    };
    let other = boxes_of([
        material("Wood", picked.linear()),
        material("Metal", Material::default().base_color),
    ]);
    let (expected, _, mut other) = open_these(shown_as("other", &other), cx);
    other.simulate_resize(around(1200.0, 700.0));
    settle(&mut other);
    assert_eq!(difference(&screen.picture(), &expected.picture()), 0.0);
}

#[gpui_kit::test]
fn the_changes_come_back_with_the_model(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open_low(cx);
    click_at(LOW_LEFT, Modifiers::none(), &mut cx);
    click("part-metal-track", &mut cx);
    let changed = (changes(&view, &cx), screen.picture());

    // The same file, read again: it was saved by another tool.
    view.update(&mut cx, |view, cx| view.show(boxes(), cx));
    settle(&mut cx);
    assert_eq!(changes(&view, &cx), changed.0);
    assert_eq!(difference(&changed.1, &screen.picture()), 0.0);

    // Another model, then this one.
    view.update(&mut cx, |view, cx| view.show(named(chair()), cx));
    settle(&mut cx);
    assert!(changes(&view, &cx).is_empty());
    view.update(&mut cx, |view, cx| {
        view.expect_another();
        view.show(boxes(), cx);
    });
    settle(&mut cx);
    assert_eq!(changes(&view, &cx), changed.0);
    assert_eq!(difference(&changed.1, &screen.picture()), 0.0);

    // The card has lost it all.
    view.update(&mut cx, |view, cx| view.start_again(cx));
    settle(&mut cx);
    assert_eq!(difference(&changed.1, &screen.picture()), 0.0);

    // The folder is closed.
    view.update(&mut cx, |view, cx| {
        view.clear(&Pose::default(), cx);
        view.show(boxes(), cx);
    });
    settle(&mut cx);
    assert!(changes(&view, &cx).is_empty());
}

#[gpui_kit::test]
fn a_control_and_the_view_do_not_share_their_keys(cx: &mut TestAppContext) {
    let (_, view, mut cx) = open_low(cx);
    // GPUI tells of a focus that leaves only in an active window.
    cx.update(|window, _| window.activate_window());
    let camera = state(&view, &cx).0;
    let roughness = |cx: &VisualTestContext| values(&view, cx).roughness.value.get();
    click_at(LOW_LEFT, Modifiers::none(), &mut cx);
    click("part-roughness-track", &mut cx);
    cx.update(|window, cx| window.press("right", cx));
    settle(&mut cx);
    assert_eq!((roughness(&cx), state(&view, &cx).0), (0.51, camera));

    // What is typed there is for it alone.
    click("part-roughness-value", &mut cx);
    cx.update(|window, cx| window.press("ctrl-a", cx));
    for key in ["4", "h", "m", "u", "p", "l", "backspace"] {
        cx.update(|window, cx| window.press(key, cx));
        settle(&mut cx);
        assert_eq!(state(&view, &cx).0, camera, "{key}");
    }
    for key in ["backspace", "backspace", "backspace", "backspace", "enter"] {
        cx.update(|window, cx| window.press(key, cx));
        settle(&mut cx);
    }
    assert_eq!((roughness(&cx), hidden_count(&view, &cx)), (0.04, 0));
    assert_eq!(chosen(&view, &cx), [LEFT_WOOD]);

    // The line has no use for this one.
    press("4", &mut cx);
    assert_ne!(state(&view, &cx).0, camera);
    assert_eq!(roughness(&cx), 0.04);
    // Escape goes to the list, where the arrows choose.
    press("escape", &mut cx);
    assert_eq!(chosen(&view, &cx), [LEFT_WOOD]);
    press("down", &mut cx);
    assert_eq!(chosen(&view, &cx), [CORE]);
}

#[gpui_kit::test]
fn the_outline_is_not_there_while_a_hand_is_on_a_control(cx: &mut TestAppContext) {
    let (screen, _, mut cx) = open_low(cx);
    let before = screen.picture();
    click_at(LOW_LEFT, Modifiers::none(), &mut cx);
    let outlined = screen.picture();
    assert!(!moved(&before, &outlined).is_empty());
    cx.update(|window, cx| window.hover("part-metal", cx));
    settle(&mut cx);
    assert_eq!(difference(&before, &screen.picture()), 0.0);
    cx.simulate_mouse_move(at(600.0, 50.0), None, Modifiers::none());
    settle(&mut cx);
    assert_eq!(difference(&outlined, &screen.picture()), 0.0);
}

/// The trials of the boxes, with no window. The textures of their first material are said to be
/// there.
fn tried(with_textures: bool) -> (Trials, Arc<Tree>) {
    tried_under(None, with_textures)
}

/// The same when a script gave them under a variant that says this.
fn tried_under(given: Option<Changes>, with_textures: bool) -> (Trials, Arc<Tree>) {
    let (opened, tree) = read(["Wood", "Metal"], given, with_textures);
    let mut trials = Trials::default();
    trials.show(&"boxes.glb".into(), &opened, &tree);
    (trials, tree)
}

/// The boxes as they are read once more, with these materials.
fn read(
    materials: [&str; 2],
    given: Option<Changes>,
    with_textures: bool,
) -> (Arc<Opened>, Arc<Tree>) {
    let mut reading = boxes_of(materials.map(|name| Material {
        name: name.into(),
        ..Material::default()
    }));
    let part = reading.model.part_at("frame").unwrap();
    let dressed = given.map(|changes| Dressed {
        part,
        name: "frame".into(),
        changes: Arc::new(changes),
        keys: Arc::from([]),
        holder: false,
    });
    reading.model.dressed.extend(dressed);
    let folder = Folder::open(demo()).unwrap();
    let mut facts = Facts::of(Path::new("boxes.glb"), &reading, &folder).unwrap();
    if with_textures {
        let textures = &mut facts.materials[0].textures;
        textures.base_color = Some(0);
        textures.roughness = Some(0);
        // Its number is 0: the picture changes nothing.
        textures.metallic = Some(0);
    }
    let tree = Arc::new(Tree::of(&"boxes".into(), &facts));
    let opened = Opened::of(Arc::new(Places::of(&reading.model)), &facts, &tree);
    (Arc::new(opened), tree)
}

/// What the looks are found from is changed alone, each time: the settings of a script are not of it.
#[test]
fn the_looks_are_kept_until_what_they_are_made_from_changes() {
    let file = "boxes.glb".into();
    let (mut trials, tree) = tried(false);
    let wood = tree.pieces(LEFT_WOOD).next().unwrap();
    let targets = || vec![Target::Material("Wood".into())];
    let sets = |trials: &mut Trials, setting: Setting| {
        trials.change(Change::Done(LayerChange::Setting(setting)), None, targets);
    };
    sets(&mut trials, Setting::Roughness(half()));
    let mut found = trials.found();
    assert!(found > 0);
    let looks = trials.looks().unwrap().clone();
    let count = trials.unkept().count;
    assert!(count > 0);

    // A setting of the script is not kept, and no part looks otherwise.
    let width = ("width".to_owned(), Some(Given::Number(2.0)));
    trials.choose_all(&[], [width].into_iter());
    assert_eq!(trials.found(), found);
    assert!(Arc::ptr_eq(trials.looks().unwrap(), &looks));
    let unkept = trials.unkept();
    let settings: Vec<&str> = unkept.settings.iter().map(|it| it.as_ref()).collect();
    assert_eq!((unkept.count, settings), (count, vec!["width"]));

    // The model that the setting gives has the same parts and materials.
    let (opened, tree) = read(["Wood", "Metal"], None, false);
    trials.show(&file, &opened, &tree);
    assert_eq!(trials.found(), found);
    assert!(Arc::ptr_eq(trials.looks().unwrap(), &looks));
    assert_eq!(trials.unkept(), unkept);

    // Something else is tried.
    sets(&mut trials, Setting::Metallic(half()));
    assert!(trials.found() > found);
    assert_eq!(trials.looks().unwrap().of(wood).metallic, half().value());
    found = trials.found();

    // The setting names a material: what is tried on the one of before waits.
    let (opened, tree) = read(["Oak", "Metal"], None, false);
    trials.show(&file, &opened, &tree);
    assert!(trials.found() > found);
    assert_eq!(trials.looks().unwrap().of(wood).metallic, None);
    assert_eq!(trials.waiting(), targets());
    found = trials.found();

    // The script gives a part under a variant, which comes with its own look.
    let (opened, tree) = read(
        ["Oak", "Metal"],
        Some(of([(Target::Model, is_metal())])),
        false,
    );
    trials.show(&file, &opened, &tree);
    assert!(trials.found() > found);
    assert_eq!(trials.looks().unwrap().of(wood).metallic, half().value());
}

#[test]
fn what_a_picture_gives_has_no_value() {
    let (mut trials, tree) = tried(true);
    let wood: Vec<_> = tree.pieces(LEFT_WOOD).collect();
    let shown = trials.values(&wood, None).unwrap();
    let words = [shown.tint.word, shown.roughness.word, shown.metallic.word];
    assert_eq!(words, [Some("texture"), Some("texture"), None]);
    assert_eq!(shown.roughness.opened, None);
    let all: Vec<_> = tree.pieces(0).collect();
    let word = trials.values(&all, None).unwrap().roughness.word;
    assert_eq!(word, Some("mixed"));

    let rough = Change::Done(LayerChange::Setting(Setting::Roughness(half())));
    trials.change(rough, None, || vec![Target::Material("Wood".into())]);
    let shown = trials.values(&wood, None).unwrap().roughness;
    assert_eq!((shown.word, shown.is_changed), (None, true));
}

#[test]
fn what_a_placed_variant_says_is_as_opened() {
    let [red, blue] = [[170, 0, 0], [0, 0, 170]].map(Tint);
    let says = |tint, hidden| Settings {
        tint: Some(Said::To(tint)),
        hidden,
        ..Settings::default()
    };
    let given = of([
        (wood_of("frame/left"), says(red, false)),
        (Target::Object("frame/right".into()), says(red, true)),
    ]);
    let (mut trials, tree) = tried_under(Some(given), false);
    let wood: Vec<_> = tree.pieces(LEFT_WOOD).collect();
    let shown = |trials: &Trials| trials.values(&wood, None).unwrap().tint;
    let tint = shown(&trials);
    assert_eq!((tint.value, tint.is_changed), (red, false));
    assert_eq!(tint.opened, Some(red));
    // What the script hid is not something that was hidden here.
    assert!(!trials.hidden().is_empty());
    assert_eq!(trials.hidden_count(), 0);

    let done = |tint| Change::Done(LayerChange::Setting(Setting::Tint(tint)));
    let targets = || vec![wood_of("frame/left")];
    trials.change(done(Said::To(blue)), None, targets);
    let tint = shown(&trials);
    assert_eq!((tint.value, tint.is_changed), (blue, true));
    trials.change(done(Said::AsOpened), None, targets);
    assert_eq!(shown(&trials).value, red);
    assert!(trials.changes().is_empty());
}

#[test]
fn what_is_shown_again_shows_nothing_else() {
    let (mut trials, tree) = tried(false);
    let pieces = |row| tree.pieces(row).collect::<Vec<_>>();
    trials.turn(&[Target::Object("frame/left".into())], &pieces(LEFT));
    assert_eq!(trials.hidden_count(), 2);
    let core = tree.get(CORE).unwrap().target.clone();
    trials.turn(&[core], &pieces(CORE));
    let hidden = Settings {
        hidden: true,
        ..Settings::default()
    };
    assert_eq!(trials.changes(), of([(wood_of("frame/left"), hidden)]));
    assert_eq!(*trials.hidden(), [LEFT_WOOD].into());
}

#[test]
fn a_gesture_that_is_given_up_leaves_nothing() {
    let (mut trials, _) = tried(false);
    let targets = || vec![wood_of("frame/left")];
    let going = LayerChange::Setting(Setting::Tint(Said::To(Tint([10, 20, 30]))));
    trials.change(Change::Going(going.clone()), None, targets);
    trials.settle();
    assert!(!trials.changes().is_empty());
    trials.change(Change::GivenUp, None, targets);
    assert!(trials.changes().is_empty());
    assert!(trials.travel(Way::Undo).is_none());

    // What was chosen since is not changed by what began before, and another control is another
    // step.
    trials.change(Change::Going(going), None, targets);
    let rough = LayerChange::Setting(Setting::Roughness(half()));
    trials.change(Change::Done(rough), None, || vec![wood_of("frame/right")]);
    let changes = trials.changes();
    assert!(changes.get(&wood_of("frame/left")).tint.is_some());
    assert_eq!(changes.get(&wood_of("frame/right")).tint, None);
    let mut undo = || trials.travel(Way::Undo).is_some();
    assert!(undo() && undo() && !undo());
}

fn click_id(id: &'static str, cx: &mut VisualTestContext) {
    assert!(has(id, cx), "no {id}");
    click(id, cx);
}

fn line_of(id: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    let found = cx.update(|window, _| window.try_find(id));
    found.expect("it is there").bounds()
}

#[gpui_kit::test]
fn one_gesture_is_one_step(cx: &mut TestAppContext) {
    let (_, view, mut cx) = open_low(cx);
    click_at(LOW_LEFT, Modifiers::none(), &mut cx);
    let line = line_of("part-metal-track", &mut cx);
    let none = Modifiers::none();
    cx.simulate_mouse_move(line.center(), None, none);
    cx.simulate_mouse_down(line.center(), MouseButton::Left, none);
    settle(&mut cx);
    // Several images while it is held: it is one gesture all the same.
    for step in 1..=5 {
        let to = line.center() + point(px(4.0 * step as f32), px(0.0));
        cx.simulate_mouse_move(to, MouseButton::Left, none);
        settle(&mut cx);
    }
    let end = line.center() + point(px(20.0), px(0.0));
    cx.simulate_mouse_up(end, MouseButton::Left, none);
    settle(&mut cx);
    assert!(!changes(&view, &cx).is_empty());

    click_id("part-undo", &mut cx);
    assert!(changes(&view, &cx).is_empty());
    let history = view.read_with(&cx, |view, _| view.trials.history());
    assert!(!history.can_undo && history.can_redo);
}

#[gpui_kit::test]
fn an_undone_change_is_done_again(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open_low(cx);
    click_at(LOW_LEFT, Modifiers::none(), &mut cx);
    click("part-metal-track", &mut cx);
    let changed = (changes(&view, &cx), screen.picture());
    click_id("part-undo", &mut cx);
    assert!(changes(&view, &cx).is_empty());
    click_id("part-redo", &mut cx);
    assert_eq!(changes(&view, &cx), changed.0);
    assert_eq!(difference(&changed.1, &screen.picture()), 0.0);

    // Until something else is changed.
    click_id("part-undo", &mut cx);
    click("part-roughness-track", &mut cx);
    let other = changes(&view, &cx);
    let history = view.read_with(&cx, |view, _| view.trials.history());
    assert!(!history.can_redo);
    let redone = view.update(&mut cx, |view, _| view.trials.travel(Way::Redo));
    assert_eq!(redone, None);
    assert_eq!(changes(&view, &cx), other);
}

#[gpui_kit::test]
fn one_setting_goes_back_alone(cx: &mut TestAppContext) {
    let (_, view, mut cx) = open_low(cx);
    click_at(LOW_LEFT, Modifiers::none(), &mut cx);
    assert!(!has("part-metal-back", &mut cx));
    let line = line_of("part-metal-track", &mut cx);
    click("part-roughness-track", &mut cx);
    click("part-metal-track", &mut cx);
    // The arrows came, and nothing moved for them.
    assert_eq!(line_of("part-metal-track", &mut cx), line);
    assert!(!has("part-tint-back", &mut cx));

    click_id("part-roughness-back", &mut cx);
    assert!(!has("part-roughness-back", &mut cx));
    let expected = of([(wood_of("frame/left"), is_metal())]);
    assert_eq!(changes(&view, &cx), expected);
    // It is a step like the others.
    click_id("part-undo", &mut cx);
    assert!(has("part-roughness-back", &mut cx));

    // Of a material taken everywhere, it puts all of them back.
    press("m", &mut cx);
    click("part-metal-track", &mut cx);
    click_id("part-metal-back", &mut cx);
    let said = changes(&view, &cx);
    assert!(said.iter().all(|(_, settings)| settings.metallic.is_none()));

    // One part of it is as the model says, whatever is said of its material.
    click("part-metal-track", &mut cx);
    click_row(LEFT_WOOD, &mut cx);
    click_id("part-metal-back", &mut cx);
    assert!(!has("part-metal-back", &mut cx));
    let said = changes(&view, &cx);
    let as_opened = Some(Said::AsOpened);
    assert_eq!(said.get(&wood_of("frame/left")).metallic, as_opened);
    assert_eq!(
        said.get(&Target::Material("Wood".into())).metallic,
        Some(half())
    );

    // Delete on its line does what the arrow does.
    click_row(RIGHT, &mut cx);
    assert!(values(&view, &cx).metallic.is_changed);
    click("part-metal-track", &mut cx);
    press("delete", &mut cx);
    assert!(!values(&view, &cx).metallic.is_changed);
}

fn key_b(is_down: bool, cx: &mut VisualTestContext) {
    let keystroke = Keystroke::parse("b").unwrap();
    match is_down {
        true => cx.simulate_event(KeyDownEvent {
            keystroke,
            is_held: false,
            prefer_character_input: false,
        }),
        false => cx.simulate_event(KeyUpEvent { keystroke }),
    }
    settle(cx);
}

#[gpui_kit::test]
fn before_shows_the_model_as_it_was_opened(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open_low(cx);
    let opened = screen.picture();
    let is_opened = |screen: &Screen| difference(&opened, &screen.picture()) == 0.0;
    assert!(!has("before", &mut cx));
    click_at(LOW_LEFT, Modifiers::none(), &mut cx);
    click("part-metal-track", &mut cx);
    press("h", &mut cx);
    click_at(LOW_RIGHT, Modifiers::none(), &mut cx);
    let changed = screen.picture();
    let tried = changes(&view, &cx);
    let history = view.read_with(&cx, |view, _| view.trials.history());
    let counts = |cx: &VisualTestContext| view.read_with(cx, |view, _| view.card().unwrap().counts);
    let [sent, worn] = counts(&cx);

    // The hidden part is there again, and nothing is around what is chosen.
    key_b(true, &mut cx);
    assert!(is_opened(&screen));
    assert_eq!(counts(&cx), [sent, worn + 1]);
    key_b(false, &mut cx);
    assert_eq!(difference(&changed, &screen.picture()), 0.0);
    assert_eq!(changes(&view, &cx), tried);
    assert_eq!(
        view.read_with(&cx, |view, _| view.trials.history()),
        history
    );

    // The button, by the pointer, let go beside it.
    let button = line_of("before", &mut cx).center();
    let none = Modifiers::none();
    cx.simulate_mouse_move(button, None, none);
    cx.simulate_mouse_down(button, MouseButton::Left, none);
    settle(&mut cx);
    assert!(is_opened(&screen));
    cx.simulate_mouse_up(at(10.0, 10.0), MouseButton::Left, none);
    settle(&mut cx);
    assert!(!is_opened(&screen));

    // The window loses the focus: the release is not heard.
    cx.update(|window, _| window.activate_window());
    settle(&mut cx);
    key_b(true, &mut cx);
    assert!(is_opened(&screen));
    cx.deactivate_window();
    settle(&mut cx);
    assert!(!is_opened(&screen));

    // Another model is shown, then this one again.
    cx.update(|window, _| window.activate_window());
    settle(&mut cx);
    key_b(true, &mut cx);
    view.update(&mut cx, |view, cx| view.show(named(chair()), cx));
    settle(&mut cx);
    view.update(&mut cx, |view, cx| {
        view.expect_another();
        view.show(boxes(), cx);
    });
    settle(&mut cx);
    assert!(!is_opened(&screen));
    assert_eq!(changes(&view, &cx), tried);
}

#[gpui_kit::test]
fn all_as_opened_can_be_undone(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open_low(cx);
    open_the_panel(&view, &mut cx);
    let opened = screen.picture();
    click_at(LOW_LEFT, Modifiers::none(), &mut cx);
    click("part-metal-track", &mut cx);
    press("h", &mut cx);
    click_at(LOW_RIGHT, Modifiers::none(), &mut cx);
    click("part-roughness-track", &mut cx);
    let tried = changes(&view, &cx);

    click_id("part-all", &mut cx);
    assert!(changes(&view, &cx).is_empty());
    assert_eq!(hidden_count(&view, &cx), 0);
    // Beside the model: nothing is chosen, and nothing is outlined.
    click_at((20.0, 20.0), Modifiers::none(), &mut cx);
    assert_eq!(difference(&opened, &screen.picture()), 0.0);

    click_id("part-undo", &mut cx);
    assert_eq!(changes(&view, &cx), tried);
    assert_eq!(hidden_count(&view, &cx), 1);
}

#[gpui_kit::test]
fn what_a_step_changes_is_chosen(cx: &mut TestAppContext) {
    let (_, view, mut cx) = open_low(cx);
    click_at(LOW_LEFT, Modifiers::none(), &mut cx);
    click("part-metal-track", &mut cx);
    // High enough for the whole list: no picture is looked at here.
    cx.simulate_resize(around(1500.0, 700.0));
    settle(&mut cx);
    click_row(RIGHT, &mut cx);
    click_id("part-undo", &mut cx);
    assert_eq!(chosen(&view, &cx), [LEFT_WOOD]);

    // What shows it already stays as it is.
    click_row(0, &mut cx);
    click_id("part-redo", &mut cx);
    assert_eq!(chosen(&view, &cx), [0]);

    // A material everywhere.
    click_row(RIGHT, &mut cx);
    press("m", &mut cx);
    click("part-roughness-track", &mut cx);
    click_row(CORE, &mut cx);
    click_id("part-undo", &mut cx);
    assert_eq!(chosen(&view, &cx).len(), 2);
    assert!(!has("part-everywhere", &mut cx));
}

#[test]
fn undoing_ends_the_gesture_under_way() {
    let (mut trials, _) = tried(false);
    let targets = || vec![wood_of("frame/left")];
    let metal = LayerChange::Setting(Setting::Metallic(half()));
    trials.change(Change::Going(metal.clone()), None, targets);
    assert!(trials.history().can_undo);
    assert!(trials.travel(Way::Undo).is_some());
    assert!(trials.changes().is_empty());

    // What the hand says next is another gesture, and one step.
    trials.change(Change::Done(metal), None, targets);
    assert_eq!(trials.changes(), of([(wood_of("frame/left"), is_metal())]));
    assert!(trials.travel(Way::Undo).is_some());
    assert!(trials.travel(Way::Undo).is_none());
}

#[gpui_kit::test]
fn a_change_on_the_single_root_is_still_drawn(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open_low(cx);
    press("p", &mut cx);
    // High enough for the look of the whole model to be in sight under its list.
    cx.simulate_resize(around(1500.0, 800.0));
    settle(&mut cx);
    let opened = screen.picture();
    // The object that the boxes are all in has no row.
    let root = Target::Object("frame".into());
    view.read_with(&cx, |view, _| {
        let first = view.parts.tree().get(1).map(|part| part.target.clone());
        assert_eq!(first, Some(Target::Object("frame/left".into())));
    });

    // Said of it by a trial written before, or by a variant.
    let tint = Settings {
        tint: Some(Said::To(Tint([200, 30, 30]))),
        ..Settings::default()
    };
    view.update(&mut cx, |view, cx| {
        view.trials.put(
            &Of::opened(&"boxes.glb".into()),
            of([(root.clone(), tint)]),
            None,
        );
        cx.notify();
    });
    settle(&mut cx);
    assert!(difference(&opened, &screen.picture()) > 0.02);

    // The first row is the whole model, which says that it is changed and gives it back.
    press("down", &mut cx);
    assert_eq!(chosen(&view, &cx), [0]);
    assert!(values(&view, &cx).tint.is_changed);
    // Its look comes folded: its settings are what it is chosen for.
    click("look", &mut cx);
    click("part-tint-back", &mut cx);
    assert_eq!(changes(&view, &cx), Changes::default());
    press("escape", &mut cx);
    assert_eq!(difference(&opened, &screen.picture()), 0.0);

    // Hidden with it, one of them is shown alone.
    let (mut trials, tree) = tried(false);
    let all: Vec<_> = tree.pieces(0).collect();
    trials.turn(std::slice::from_ref(&root), &all);
    assert_eq!(trials.hidden_count(), 3);
    let row = tree.places()[&Target::Object("frame/right".into())];
    let right: Vec<_> = tree.pieces(row).collect();
    trials.turn(&[tree.get(row).unwrap().target.clone()], &right);
    assert_eq!(trials.hidden_count(), 2);
}

/// Two tabs may have the same parts: what was found for one is not said of the other.
#[test]
fn another_file_with_the_same_parts_has_its_own_looks() {
    let (mut trials, _) = tried(false);
    let targets = || vec![Target::Material("Wood".into())];
    let setting = Setting::Roughness(half());
    trials.change(Change::Done(LayerChange::Setting(setting)), None, targets);
    let count = trials.unkept().count;
    assert!(count > 0);

    let (opened, tree) = read(["Wood", "Metal"], None, false);
    trials.show(&"other.glb".into(), &opened, &tree);
    assert_eq!(&*trials.worn().unwrap().file, "other.glb");
    assert_eq!(trials.unkept().count, 0);
    let looks = trials.looks().unwrap();
    assert!(Arc::ptr_eq(looks, trials.as_opened().unwrap()));

    trials.show(&"boxes.glb".into(), &opened, &tree);
    assert_eq!(trials.unkept().count, count);
    let looks = trials.looks().unwrap();
    assert!(!Arc::ptr_eq(looks, trials.as_opened().unwrap()));
}
