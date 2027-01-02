//! The movements of a script in the window: a hand on their setting, and `Animations` in the panel.
//! The script and the noting of its movements run for real; the time of the window is given by the
//! test.

use gpui_kit::{
    Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput, ScrollDelta, ScrollEvent,
    px, size,
};
use kassets_core::glam::Vec3;
use kassets_render::{Noting, Wanted};

use super::super::again::PATIENCE;
use super::by_hand::of_view;
use super::exports::{records, width_of};
use super::scripts::trusted;
use super::*;
use crate::window::trials::Way;
use crate::window::view::{Drawn, DrawnPoint};

/// A door that turns on its hinge, and its handle. The angle goes further than its movements.
const DOOR: &str = "return ka.model({ version = 1,
    settings = { ka.angle('open', 0, { min = 0, max = 120 }) },
    motions = {
        ka.motion('open', 'open', 0, 90, { seconds = 1 }),
        ka.motion('close', 'open', 90, 0, { seconds = 2 }),
    },
    make = function(s)
        local leaf = ka.part('leaf', {
            ka.box(0.9, 2, 0.04):move(0.45, 1, 0),
            ka.point('handle'):move(0.8, 1, 0.05),
        })
        return ka.part('door', {
            ka.part('frame', { ka.box(0.1, 2.2, 0.1):move(-0.05, 1.1, 0) }),
            leaf:turn('y', -s.open),
        })
    end })";

/// The same door, whose script refuses a value between two noted moments of its movement.
fn refusing_door() -> String {
    DOOR.replace(
        "make = function(s)\n",
        "make = function(s)\n        if s.open > 62 and s.open < 66.5 then error('the lock is in the way') end\n",
    )
}

/// A lid whose shape turns, which no movement may do.
const LID: &str = "return ka.model({ version = 1,
    settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
    motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
    make = function(s)
        return ka.part('lid', { ka.box(1, 0.1, 1):turn('x', s.open) })
    end })";

/// Three gates, each with its setting and its movement. Each run takes a while: what is noted is seen
/// on its way.
const YARD: &str = "local settings, motions = {}, {}
    for i = 1, 3 do
        settings[i] = ka.angle('gate_' .. i, 0, { min = 0, max = 90 })
        motions[i] = ka.motion('open_' .. i, 'gate_' .. i, 0, 90, { seconds = 1 })
    end
    return ka.model({ version = 1, settings = settings, motions = motions, make = function(s)
        local sum = 0
        for i = 1, 5000000 do sum += i end
        local all = {}
        for i = 1, 3 do
            local leaf = ka.part('leaf_' .. i, { ka.box(0.9, 2, 0.04):move(0.45, 1, 0) })
            table.insert(all, leaf:turn('y', -s['gate_' .. i]):move(i * 2, 0, 0))
        end
        return ka.part('yard', all)
    end })";

/// The yard, its panel open, before its movements begin to be noted: less than a second goes by.
fn yard(cx: &mut TestAppContext) -> Bench {
    let (mut bench, _) = trusted(&[("yard.kasset", YARD)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.press("p");
    bench.cx.simulate_resize(size(px(1500.0), px(1200.0)));
    bench.pass(16);
    for motion in ["open_1", "open_2", "open_3"] {
        assert_eq!(bench.noting(motion), Some(Noting::Waits));
    }
    bench
}

/// A script in the list, its panel open in a window that has room for all of it.
fn opened(name: &str, text: &str, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = trusted(&[(name, text)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("p");
    bench.resize(1500.0, 1200.0);
    (bench, folder)
}

/// The door, once its movements are noted.
pub(super) fn door(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = opened("door.kasset", DOOR, cx);
    bench.noted();
    (bench, folder)
}

/// A drum in a yard, whose shape is 3 m above its origin, turned around itself: its clip takes many moments.
const DRUM: &str = "return ka.model({ version = 1,
    settings = { ka.angle('turn', 0, { min = 0, max = 360 }) },
    motions = { ka.motion('spin', 'turn', 0, 360, { seconds = 4 }) },
    make = function(s)
        local drum = ka.part('drum', { ka.box(1, 0.6, 0.6):move(0, 3, 0) })
        return ka.part('yard', {
            ka.part('post', { ka.box(0.1, 2, 0.1) }),
            drum:move(0, -3, 0):turn('x', s.turn):move(0, 3, 0),
        })
    end })";

/// A crate whose movement goes along a setting that its script does not read.
const STILL: &str = "return ka.model({ version = 1,
    settings = { ka.length('lift', 0, { min = 0, max = 1 }) },
    motions = { ka.motion('rise', 'lift', 0, 1, { seconds = 1 }) },
    make = function(s)
        return ka.part('crate', { ka.box(1, 1, 1) })
    end })";

/// A door whose leaf turns, and a yard that places two of them and opens their leaves.
const GATE_DOOR: &str = "return ka.model({ version = 1,
    settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
    make = function(s)
        local leaf = ka.part('leaf', { ka.box(0.8, 2, 0.04):move(0.4, 1, 0) })
        return ka.part('door', { ka.part('frame', { ka.box(0.1, 2, 0.1) }), leaf:turn('y', -s.open) })
    end })";
const DOORS: &str = "local door = require('./door.kasset')
return ka.model({ version = 1,
    settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
    motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
    make = function(s)
        return ka.part('yard', {
            door:make({ open = s.open }),
            door:make({ open = s.open }):move(2, 0, 0),
        })
    end })";

impl Bench {
    fn noting(&self, motion: &str) -> Option<Noting> {
        self.library
            .read_with(&self.cx, |library, cx| library.view.read(cx).noting(motion))
    }

    /// The model rests in the list for a second: its movements are noted.
    fn noted(&mut self) {
        self.pass(1000);
        self.wait("its movements noted", |bench| {
            let waits =
                |motion| matches!(bench.noting(motion), Some(Noting::Waits | Noting::Coming));
            !waits("open") && !waits("close")
        });
        self.settle();
    }

    /// The model rests until a movement is noted, and what is said of it is known.
    fn motion_judged(&mut self, motion: &str) {
        self.pass(1000);
        self.until("its movement judged", |bench| {
            bench.library.read_with(&bench.cx, |library, cx| {
                library.view.read(cx).is_motion_judged(motion)
            })
        });
        self.settle();
    }

    /// The movements that the window asks for before the others.
    fn wanted(&self) -> Wanted {
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).wanted_motions()
        })
    }

    /// The pointer goes on the line of a setting, with nothing pressed.
    fn points_at(&mut self, setting: &str) {
        let at = self.on_line(&format!("setting-{setting}"), 0.5);
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        self.pass(16);
    }

    /// How many times the script ran again for the settings.
    fn script_runs(&self) -> usize {
        self.read(|library| library.making.runs)
    }

    /// The pictures drawn since the model was there: of which model, and at which time of a
    /// movement.
    fn pictures(&self) -> Vec<(u64, Option<f32>)> {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            view.card()
                .map(|card| card.pictures.clone())
                .unwrap_or_default()
        })
    }

    /// The time of a movement that the last picture shows. None at rest.
    fn moment(&self) -> Option<f32> {
        self.pictures().last().and_then(|(_, moment)| *moment)
    }

    fn moved_by(&self) -> Option<String> {
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).moved_by().map(str::to_owned)
        })
    }

    /// A click on a button: no time goes by.
    pub(super) fn presses(&mut self, id: &str) {
        let id = SharedString::from(id.to_owned());
        self.cx.update(|window, cx| window.click(id, cx));
        self.cx.run_until_parked();
    }

    /// At a share of the line of a slider.
    fn on_line(&mut self, slider: &str, share: f32) -> Point<Pixels> {
        let id = SharedString::from(format!("{slider}-track"));
        let bounds = self.cx.update(|window, _| window.find(id).bounds());
        let across = bounds.size.width * share;
        gpui_kit::point(bounds.left() + across, bounds.center().y)
    }

    /// A hand takes the slider of the time of a movement, goes, and lets go.
    fn goes_along(&mut self, motion: &str, shares: &[f32]) {
        self.slides(&format!("motion-{motion}-time"), shares);
    }

    /// The same for any slider.
    pub(super) fn slides(&mut self, slider: &str, shares: &[f32]) {
        let at = self.on_line(slider, shares[0]);
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        (self.cx).simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        self.cx.run_until_parked();
        for share in shares {
            let at = self.on_line(slider, *share);
            (self.cx).simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
            self.cx.run_until_parked();
        }
        let at = self.on_line(slider, shares[shares.len() - 1]);
        (self.cx).simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        self.cx.run_until_parked();
        self.settle();
    }

    /// Where the handle is in the model, as the picture shows it.
    fn handle(&self) -> Vec3 {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            let shown = view.shown().expect("a model");
            let parts = &shown.read.as_ref().expect("read").model.parts;
            let object = parts.iter().position(|part| part.name == "handle");
            let object = object.expect("the handle");
            let moved = view.card().and_then(|card| card.moved(shown.id(), object));
            moved.unwrap_or(parts[object].world).w_axis.truncate()
        })
    }

    fn marks_now(&self) -> Drawn {
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).marks().clone()
        })
    }

    /// The middle of the leaf, where the picture shows it.
    fn leaf_middle(&self) -> Vec3 {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            let shown = view.shown().expect("a model");
            let parts = &shown.read.as_ref().expect("read").model.parts;
            let object = parts.iter().position(|part| part.name == "leaf");
            let object = object.expect("the leaf");
            let moved = view.card().and_then(|card| card.moved(shown.id(), object));
            let world = moved.unwrap_or(parts[object].world);
            world.transform_point3(Vec3::new(0.45, 1.0, 0.0))
        })
    }

    /// The part of the leaf in the model.
    fn leaf(&self) -> usize {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            let shown = view.shown().expect("a model");
            let parts = &shown.read.as_ref().expect("read").model.parts;
            let object = parts.iter().position(|part| part.name == "leaf");
            object.expect("the leaf")
        })
    }

    /// The parts of the pieces that are chosen.
    fn parts_chosen(&self) -> Vec<usize> {
        let pieces = self.chosen_pieces().into_iter();
        pieces.map(|piece| piece.part).collect()
    }

    /// Where the camera sees a place of the model, in the window.
    fn seen_at(&self, place: Vec3) -> Point<Pixels> {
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
            picture.center() + gpui_kit::point(px(across), px(down))
        })
    }

    /// Two clicks at once, at a place of the window.
    pub(super) fn double_clicks(&mut self, at: Point<Pixels>) {
        for click_count in [1, 2] {
            let press = |window: &mut Window, cx: &mut App| {
                let button = MouseButton::Left;
                let pressed = MouseDownEvent {
                    button,
                    position: at,
                    click_count,
                    ..MouseDownEvent::default()
                };
                let released = MouseUpEvent {
                    button,
                    position: at,
                    click_count,
                    ..MouseUpEvent::default()
                };
                window.dispatch_event(PlatformInput::MouseDown(pressed), cx);
                window.dispatch_event(PlatformInput::MouseUp(released), cx);
            };
            self.cx.update(press);
            self.pass(16);
        }
    }

    /// The value that the slider of a setting writes.
    fn written(&mut self, setting: &str) -> String {
        let id = SharedString::from(format!("setting-{setting}-track"));
        let value = |window: &mut Window| window.find(id).value().map(str::to_owned);
        self.cx
            .update(|window, _| value(window))
            .unwrap_or_default()
    }

    fn point_named(&self, name: &str) -> DrawnPoint {
        let points = self.marks_now().points.into_iter();
        let mut named = points.filter(|point| point.name.as_deref() == Some(name));
        named.next().expect("the mark of the point")
    }
}

fn apart(one: Point<Pixels>, other: Point<Pixels>) -> f32 {
    f32::from(one.x - other.x).hypot(f32::from(one.y - other.y))
}

/// Where a movement is, from the value of its setting: `open` goes from 0 to 90 in a second.
fn opened_at(degrees: f64) -> f32 {
    (degrees / 90.0) as f32
}

fn is_near(moment: Option<f32>, of: f32, slack: f32) -> bool {
    moment.is_some_and(|moment| (moment - of).abs() < slack)
}

#[gpui_kit::test]
fn the_movement_under_the_hand_is_tried_first(cx: &mut TestAppContext) {
    let mut bench = yard(cx);
    bench.takes("gate_3", 0.25);
    bench.made();
    bench.settle();
    // The hand still holds it, and nothing else is noted for a value that it is about to leave.
    bench.wait("the movement under the hand", |bench| {
        matches!(bench.noting("open_3"), Some(Noting::Noted(_)))
    });
    for motion in ["open_1", "open_2"] {
        assert_eq!(bench.noting(motion), Some(Noting::Waits), "{motion}");
    }
    // The model follows it without the script from there.
    let runs = bench.script_runs();
    bench.moves("gate_3", 0.5);
    bench.settle();
    assert!(bench.moment().is_some());
    assert_eq!(bench.script_runs(), runs);
    // Once it is off, the others come.
    bench.lets_go("gate_3", 0.5);
    bench.rests();
    bench.pass(1000);
    bench.wait("the others", |bench| {
        let is_noted = |motion| matches!(bench.noting(motion), Some(Noting::Noted(_)));
        is_noted("open_1") && is_noted("open_2")
    });
}

#[gpui_kit::test]
fn the_movement_near_the_hand_goes_before_the_others(cx: &mut TestAppContext) {
    let mut bench = yard(cx);
    assert_eq!(bench.wanted(), Wanted::default());
    bench.points_at("gate_2");
    let first =
        |motions: &[&str]| -> Vec<String> { motions.iter().map(|it| (*it).to_owned()).collect() };
    let near = |motions: &[&str]| Wanted {
        first: first(motions),
        is_held: false,
    };
    assert_eq!(bench.wanted(), near(&["open_2"]));
    // One that is asked to be played goes before that.
    bench.presses("motion-open_3-play");
    let wanted = bench.wanted();
    assert_eq!(wanted.first.first().map(String::as_str), Some("open_3"));
    // And a hand before all.
    bench.takes("gate_1", 0.25);
    let held = Wanted {
        first: first(&["open_1"]),
        is_held: true,
    };
    assert_eq!(bench.wanted(), held);
    // Let go, its slider keeps the keyboard, which goes before the pointer.
    bench.lets_go("gate_1", 0.25);
    bench.points_at("gate_2");
    assert_eq!(bench.wanted(), near(&["open_1", "open_2"]));
}

#[gpui_kit::test]
fn a_door_that_is_dragged_runs_no_script(cx: &mut TestAppContext) {
    let (mut bench, _) = door(cx);
    let runs = bench.script_runs();
    bench.takes("open", 0.25);
    bench.settle();
    for share in [0.5, 0.7] {
        bench.moves("open", share);
        bench.settle();
        let value = bench.number("open");
        assert!(
            is_near(bench.moment(), opened_at(value), 0.01),
            "{:?}",
            bench.moment()
        );
    }
    assert_eq!(bench.script_runs(), runs, "it ran while it was dragged");
    bench.lets_go("open", 0.7);
    bench.rests();
    assert_eq!(bench.script_runs(), runs + 1);
    assert_eq!(bench.moment(), None);
}

#[gpui_kit::test]
fn a_door_let_go_is_the_model_of_the_script(cx: &mut TestAppContext) {
    let (mut bench, _) = door(cx);
    let camera = bench.looks();
    let at_rest = bench.reading().expect("a model");
    bench.takes("open", 0.25);
    bench.moves("open", 0.5);
    bench.settle();
    let from = bench.pictures().len();
    bench.lets_go("open", 0.5);
    bench.rests();
    // The model of the script took the place of the moment: the model at rest is never seen
    // between.
    let made = bench.reading().expect("a model");
    let pictures = bench.pictures()[from..].to_vec();
    assert_ne!(made, at_rest, "{pictures:?}");
    let (before, after): (Vec<_>, Vec<_>) = (pictures.iter()).partition(|(id, _)| *id == at_rest);
    assert!(
        before.iter().all(|(_, moment)| moment.is_some()),
        "{pictures:?}"
    );
    assert!(
        !after.is_empty()
            && after
                .iter()
                .all(|(id, moment)| *id == made && moment.is_none()),
        "{pictures:?}"
    );
    // The value is tried, as one step.
    let value = bench.number("open");
    assert!(value > 50.0 && value < 70.0, "{value}");
    assert!(bench.can_undo());
    bench.library.update(&mut bench.cx, |library, cx| {
        library.view.update(cx, |view, cx| {
            view.trials.travel(Way::Undo);
            cx.notify();
        });
    });
    bench.rests();
    assert!(bench.choices().is_empty());
    assert!(!bench.can_undo());
    bench.library.update(&mut bench.cx, |library, cx| {
        library.view.update(cx, |view, cx| {
            view.trials.travel(Way::Redo);
            cx.notify();
        });
    });
    bench.rests();
    assert_eq!(bench.number("open"), value);
    // The eyes did not move.
    assert_eq!(bench.looks(), camera);
}

#[gpui_kit::test]
fn past_the_end_of_a_movement_the_script_follows_the_hand(cx: &mut TestAppContext) {
    let (mut bench, _) = door(cx);
    let runs = bench.script_runs();
    bench.takes("open", 0.25);
    bench.settle();
    assert!(bench.moment().is_some());
    assert_eq!(bench.script_runs(), runs);
    // Past 90 degrees, no movement holds the value.
    bench.moves("open", 0.95);
    bench.made();
    bench.settle();
    assert!(bench.number("open") > 90.0);
    assert!(bench.script_runs() > runs);
    assert_eq!(bench.moment(), None);
    bench.lets_go("open", 0.95);
    bench.rests();
    assert_eq!(bench.moment(), None);
    assert!(bench.number("open") > 90.0);
}

#[gpui_kit::test]
fn a_movement_is_played_stopped_and_played_again_and_again(cx: &mut TestAppContext) {
    let (mut bench, _) = door(cx);
    assert!(bench.sees("motion-open-line") && bench.sees("motion-close-line"));
    assert_eq!(bench.label("motion-open-play"), "Play Open (Space)");
    bench.presses("motion-open-play");
    assert_eq!(bench.moved_by().as_deref(), Some("open"));
    // Evenly, from its start to its end in its time.
    bench.pass(500);
    assert!(is_near(bench.moment(), 0.5, 0.05), "{:?}", bench.moment());
    bench.pass(250);
    assert!(is_near(bench.moment(), 0.75, 0.05), "{:?}", bench.moment());
    // The knobs are where it is, on its time and on its setting, which goes to 120.
    let moment = bench.moment().expect("a moment");
    for (slider, share) in [
        ("motion-open-time", moment),
        ("setting-open", moment * 0.75),
    ] {
        let knob = bench.bounds(&format!("{slider}-knob"));
        let line = bench.bounds(&format!("{slider}-track"));
        let there =
            line.left() + knob.size.width / 2.0 + (line.size.width - knob.size.width) * share;
        let away = (knob.center().x - there).abs();
        // The panel is laid out with the time of the image before. A glide would be 40 px late.
        assert!(away < px(9.0), "{slider}: {away:?} away at {share}");
    }
    // It stays on its last moment.
    bench.pass(500);
    bench.pass(500);
    assert_eq!(bench.moment(), Some(1.0));
    assert_eq!(bench.label("motion-open-play"), "Stop Open (Space)");
    // Its button stops it: the model is at rest, without its script.
    let runs = bench.script_runs();
    bench.presses("motion-open-play");
    bench.pass(16);
    assert_eq!((bench.moment(), bench.moved_by()), (None, None));
    // Again and again: from its start after each end.
    bench.presses("motion-open-again");
    bench.pass(500);
    bench.pass(750);
    assert!(is_near(bench.moment(), 0.25, 0.05), "{:?}", bench.moment());
    bench.pass(1000);
    assert!(is_near(bench.moment(), 0.25, 0.05), "{:?}", bench.moment());
    // Escape stops it too, as Space on its line plays it.
    bench.tap("escape");
    bench.pass(16);
    assert_eq!(bench.moment(), None);
    // A click on its line gives it the keys.
    bench.presses("motion-open-line");
    bench.tap("space");
    bench.pass(500);
    assert!(is_near(bench.moment(), 0.5, 0.05), "{:?}", bench.moment());
    assert_eq!(bench.script_runs(), runs);
}

#[gpui_kit::test]
fn a_movement_is_gone_along_by_hand(cx: &mut TestAppContext) {
    let (mut bench, _) = door(cx);
    let runs = bench.script_runs();
    // Its line is chosen: the slider over its time is under it.
    bench.presses("motion-open-line");
    bench.settle();
    assert!(bench.sees("motion-open-time-track"));
    bench.goes_along("open", &[0.5, 0.25]);
    // It stays on the moment where it is let go.
    assert!(is_near(bench.moment(), 0.25, 0.05), "{:?}", bench.moment());
    bench.pass(1000);
    assert!(is_near(bench.moment(), 0.25, 0.05), "{:?}", bench.moment());
    let still = bench.moment().expect("a moment");
    // The arrows go by a small step.
    bench.tap("right");
    bench.pass(16);
    let step = bench.moment().expect("a moment") - still;
    assert!(step > 0.0 && step <= 0.011, "{step}");
    // Nothing was run nor tried.
    assert_eq!(bench.script_runs(), runs);
    assert!(bench.choices().is_empty());
}

#[gpui_kit::test]
fn a_movement_that_is_played_is_not_kept(cx: &mut TestAppContext) {
    let (mut bench, folder) = door(cx);
    let before = content(&folder);
    bench.presses("motion-open-play");
    bench.pass(1200);
    assert_eq!(bench.moment(), Some(1.0));
    // No trial: nothing to undo, no dot on the tab, nothing to keep.
    assert!(bench.choices().is_empty());
    assert!(!bench.can_undo());
    assert!(!bench.is_dotted(&folder.join("door.kasset")));
    assert!(!bench.sees("part-unkept") && !bench.sees("part-keep"));
    assert_eq!(content(&folder), before);
    // The export is of the model at rest: the leaf is along the frame.
    bench.click("export-pill");
    bench.click("export-do");
    let width = width_of(&folder.join("door.glb"));
    assert!((width - 1.0).abs() < 1e-3, "{width}");
}

#[gpui_kit::test]
fn a_movement_that_is_refused_says_why_in_the_panel(cx: &mut TestAppContext) {
    let (mut bench, _) = opened("lid.kasset", LID, cx);
    bench.noted();
    let why = "the movement open changes the shape of lid at open = 22.5";
    assert_eq!(bench.noting("open"), Some(Noting::Refused(why.to_owned())));
    assert!(bench.sees("motion-open-why"));
    assert_eq!(bench.label("motion-open-line"), "Open, Refused");
    // Nothing plays it.
    assert!(!bench.sees("motion-open-play"));
    bench.presses("motion-open-line");
    bench.settle();
    assert!(!bench.sees("motion-open-time-track"));
}

#[gpui_kit::test]
fn a_far_pivot_is_said_on_the_line_of_its_movement(cx: &mut TestAppContext) {
    let (mut bench, _) = opened("drum.kasset", DRUM, cx);
    bench.motion_judged("spin");
    let said = bench.label("motion-spin-said-0");
    assert!(said.starts_with("The movement spin takes "), "{said}");
    let far =
        ": yard/drum turns around an axis 3 m away from its origin, which goes along a circle";
    assert!(said.contains(far), "{said}");
    assert!(!bench.sees("motion-spin-said-1"));
    // It can still be played.
    assert_eq!(bench.label("motion-spin-line"), "Spin, 4.0 s");
}

#[gpui_kit::test]
fn a_movement_that_moves_nothing_is_said(cx: &mut TestAppContext) {
    let (mut bench, _) = opened("crate.kasset", STILL, cx);
    bench.motion_judged("rise");
    let said =
        "The movement rise moves nothing that is written: no part changes its place with lift.";
    assert_eq!(bench.label("motion-rise-said-0"), said);
    // One that moves a part says nothing.
    let (mut bench, _) = door(cx);
    bench.motion_judged("open");
    assert!(!bench.sees("motion-open-said-0"));
}

#[gpui_kit::test]
fn a_movement_a_build_leaves_out_is_said_when_the_project_asks_for_a_build(
    cx: &mut TestAppContext,
) {
    let build = "[engine.models]\n\"yard.kasset\" = \"always\"\n";
    for toml in ["", build] {
        let files = [
            ("door.kasset", GATE_DOOR),
            ("yard.kasset", DOORS),
            ("kassets.toml", toml),
        ];
        let (mut bench, folder) = trusted(&files, cx);
        bench.wait("the model", |bench| bench.draws() > 0);
        bench.goes_to(&folder, "yard.kasset");
        bench.press("p");
        bench.resize(1500.0, 1200.0);
        bench.motion_judged("open");
        match toml.is_empty() {
            true => assert!(!bench.sees("motion-open-said-0")),
            false => {
                let said = bench.label("motion-open-said-0");
                let moves = "The movement open moves yard/door/leaf and 1 more, in a model that is placed: \
                             a build for an engine leaves that out";
                assert!(said.starts_with(moves), "{said}");
            }
        }
    }
}

#[gpui_kit::test]
fn things_to_know_count_the_movements(cx: &mut TestAppContext) {
    let (mut bench, _) = opened("crate.kasset", STILL, cx);
    bench.motion_judged("rise");
    bench.until("the movement counted", |bench| {
        bench.words_of("findings") == "1 thing to know"
    });
    let count = |bench: &Bench| of_view(bench, ModelView::to_know);
    assert_eq!(count(&bench), 1);
}

#[gpui_kit::test]
fn a_play_waits_for_its_movement_to_be_noted(cx: &mut TestAppContext) {
    // Each run of the script takes a while: the noting is seen on its way.
    let work =
        "make = function(s)\n        local sum = 0\n        for i = 1, 20000000 do sum += i end\n";
    let text = DOOR.replace("make = function(s)\n", work);
    let (mut bench, _) = trusted(&[("door.kasset", &text)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    // Less than a second goes by: the panel is open, and has room for all of it.
    bench.press("p");
    bench.cx.simulate_resize(size(px(1500.0), px(1200.0)));
    bench.pass(16);
    // In the list, nothing is noted before the model rests a second.
    assert_eq!(bench.noting("open"), Some(Noting::Waits));
    let seen = ["parts-panel", "motion-open-line", "motion-open-play"].map(|id| bench.sees(id));
    assert_eq!(seen, [true; 3], "the panel, the line, its button");
    bench.presses("motion-open-play");
    assert_eq!(bench.moved_by().as_deref(), Some("open"));
    bench.wait("the noting", |bench| {
        bench.noting("open") != Some(Noting::Waits)
    });
    bench.pass(16);
    assert!(bench.sees("motion-open-noting"), "the button does not wait");
    assert_eq!(bench.moment(), None);
    bench.wait("the movement noted", |bench| {
        matches!(bench.noting("open"), Some(Noting::Noted(_)))
    });
    // It begins as soon as it is noted.
    bench.pass(16);
    bench.pass(500);
    assert!(is_near(bench.moment(), 0.5, 0.06), "{:?}", bench.moment());
}

#[gpui_kit::test]
fn points_and_pivots_follow_what_moves(cx: &mut TestAppContext) {
    let (mut bench, _) = door(cx);
    bench.press("shift-p");
    let at_rest = bench.point_named("handle").at;
    // A hand on the setting: the point of the handle is where the script puts it once it is let go.
    bench.takes("open", 0.25);
    bench.moves("open", 0.5);
    bench.settle();
    assert!(bench.moment().is_some());
    let posed = bench.point_named("handle").at;
    assert!(apart(posed, at_rest) > 10.0, "it did not move");
    let (handle, looks) = (bench.handle(), bench.looks());
    let model = bench.reading();
    bench.lets_go("open", 0.5);
    bench.rests();
    assert_eq!(bench.moment(), None);
    assert_ne!(bench.reading(), model, "{:?}", bench.pictures());
    // As near as the movement was noted.
    let made = bench.point_named("handle").at;
    assert!(
        handle.distance(bench.handle()) < 2e-3,
        "{handle} {}, {} pixels away: {at_rest:?} {posed:?} {made:?}, {}, {looks:?} {:?}",
        bench.handle(),
        apart(posed, made),
        bench.number("open"),
        bench.looks(),
    );
    // Still on a moment of its movement, the pivot of the handle is with its point.
    bench.presses("motion-open-line");
    bench.settle();
    bench.goes_along("open", &[0.1]);
    assert!(bench.moment().is_some());
    let handle = bench.point_named("handle");
    assert!(apart(handle.at, made) > 10.0, "it did not move");
    bench.click_row(handle.row);
    assert!(bench.moment().is_some());
    let pivot = bench.marks_now().pivot.expect("a pivot");
    let at = bench.point_named("handle").at;
    assert!(apart(pivot, at) < 1.0, "{} pixels away", apart(pivot, at));
}

#[gpui_kit::test]
fn a_door_let_go_stays_where_it_is_on_the_screen(cx: &mut TestAppContext) {
    let (mut bench, _) = door(cx);
    bench.press("shift-p");
    bench.takes("open", 0.25);
    bench.moves("open", 0.5);
    bench.settle();
    assert!(bench.moment().is_some());
    let held = bench.point_named("handle").at;
    bench.lets_go("open", 0.5);
    bench.rests();
    assert_eq!(bench.moment(), None);
    // The model of the script is where the moment was: the picture does not jump.
    let made = bench.point_named("handle").at;
    assert!(
        apart(held, made) < 2.0,
        "{} pixels away: {held:?} {made:?}",
        apart(held, made)
    );
}

#[gpui_kit::test]
fn a_value_refused_at_the_release_shows_the_model_as_for_any_setting(cx: &mut TestAppContext) {
    let (mut bench, _) = opened("door.kasset", &refusing_door(), cx);
    bench.noted();
    assert!(matches!(bench.noting("open"), Some(Noting::Noted(_))));
    let model = bench.reading();
    bench.takes("open", 0.25);
    bench.moves("open", 0.5333);
    bench.settle();
    assert!(bench.moment().is_some());
    let value = bench.number("open");
    assert!(value > 62.0 && value < 66.5, "{value}");
    bench.lets_go("open", 0.5333);
    bench.wait("the error", |bench| bench.wrong().is_some());
    bench.settle();
    // The last good model, as it is made, with what is wrong over it; the control keeps the value.
    assert_eq!(bench.moment(), None, "{:?}", bench.pictures());
    assert_eq!(bench.reading(), model);
    assert_eq!(bench.number("open"), value);
}

impl Bench {
    /// A hand takes the door to a value and lets go. As long as the model of that value is not given, the
    /// one that is there does not ask its exact light.
    fn waits_in_a_coarse_light(&mut self) {
        let model = self.reading();
        self.takes("open", 0.25);
        self.moves("open", 0.5333);
        self.settle();
        assert!(!self.is_whole()[0], "the exact light under the hand");
        self.lets_go("open", 0.5333);
        for _ in 0..20 {
            self.pass(16);
            assert_eq!(self.reading(), model);
            assert!(!self.is_whole()[0], "it is about to leave");
        }
    }
}

#[gpui_kit::test]
fn a_model_that_is_about_to_leave_does_not_ask_its_exact_light(cx: &mut TestAppContext) {
    let (mut bench, _) = door(cx);
    let model = bench.reading();
    bench.waits_in_a_coarse_light();
    bench.rests();
    assert_ne!(bench.reading(), model);
    assert!(bench.is_whole()[0], "no exact light at rest");
}

#[gpui_kit::test]
fn a_model_whose_next_value_is_refused_has_its_exact_light_after_all(cx: &mut TestAppContext) {
    let (mut bench, _) = opened("door.kasset", &refusing_door(), cx);
    bench.noted();
    let model = bench.reading();
    bench.waits_in_a_coarse_light();
    bench.wait("the error", |bench| bench.wrong().is_some());
    bench.settle();
    assert_eq!(bench.reading(), model);
    assert!(bench.is_whole()[0], "no exact light at rest");
}

#[gpui_kit::test]
fn a_model_whose_script_is_gone_at_the_release_has_its_exact_light_after_all(
    cx: &mut TestAppContext,
) {
    let (mut bench, folder) = door(cx);
    let model = bench.reading();
    // Under the hand, the noted places are enough: the script is only looked for once it is off.
    fs::remove_file(folder.join("door.kasset")).unwrap();
    bench.waits_in_a_coarse_light();
    bench.wait("the error", Bench::holds_an_error);
    // It may be on its way back.
    assert!(bench.moment().is_some());
    bench.pass(PATIENCE.as_millis() as u64);
    bench.settle();
    assert!(bench.is_gone());
    assert_eq!((bench.reading(), bench.moment()), (model, None));
    assert!(bench.is_whole()[0], "no exact light at rest");
}

#[gpui_kit::test]
fn a_moved_part_is_chosen_and_framed_where_it_is_seen(cx: &mut TestAppContext) {
    let (mut bench, _) = door(cx);
    let leaf = bench.leaf();
    // The door closes from wide open, in two seconds.
    bench.presses("motion-close-play");
    bench.pass(16);
    bench.pass(16);
    assert!(bench.moment().is_some());
    // A click where the picture shows the leaf chooses it.
    let at = bench.seen_at(bench.leaf_middle());
    bench.cx.simulate_click(at, Modifiers::none());
    for _ in 0..100 {
        bench.pass(16);
        if bench.parts_chosen() == [leaf] {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(bench.parts_chosen(), [leaf]);
    // Alone, it is framed where it is now.
    let now = bench.leaf_middle();
    bench.press("o");
    let (camera, _) = bench.looks();
    assert!(camera.target.distance(now) < 0.01, "{camera:?} {now}");
    // Closed, a double click beside it frames it where it is then.
    bench.pass(1100);
    bench.pass(16);
    let closed = bench.leaf_middle();
    assert!(closed.distance(now) > 0.2, "{closed} {now}");
    let picture = bench
        .library
        .read_with(&bench.cx, |library, cx| library.view.read(cx).picture());
    let beside = picture.origin + gpui_kit::point(px(20.0), picture.size.height * 0.1);
    bench.double_clicks(beside);
    for _ in 0..100 {
        bench.settle();
        if bench.looks().0.target.distance(closed) < 0.01 {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    let (camera, _) = bench.looks();
    assert!(camera.target.distance(closed) < 0.01, "{camera:?} {closed}");
}

#[gpui_kit::test]
fn the_value_of_a_setting_under_a_movement_is_written_to_its_step(cx: &mut TestAppContext) {
    let (mut bench, _) = door(cx);
    assert_eq!(bench.written("open"), "0°");
    bench.presses("motion-open-play");
    let mut moments = Vec::new();
    for _ in 0..6 {
        bench.pass(70);
        let written = bench.written("open");
        let degrees: f64 = written.trim_end_matches('°').parse().expect("a number");
        // As the hand writes it: by half a degree, without a zero after the point.
        assert!(
            (degrees * 2.0).fract() == 0.0 && !written.ends_with(".0°"),
            "{written}"
        );
        moments.extend(bench.moment());
    }
    // The pose is not rounded.
    let is_on_step = |moment: &f32| ((moment * 90.0 * 2.0).fract()).abs() < 1e-3;
    assert!(!moments.iter().all(is_on_step), "{moments:?}");
}

#[gpui_kit::test]
fn a_picture_that_is_saved_during_a_movement_is_of_the_model_at_rest(cx: &mut TestAppContext) {
    let (mut bench, _) = door(cx);
    bench.presses("motion-open-play");
    bench.pass(1200);
    assert_eq!(bench.moment(), Some(1.0));
    // What the pictures of the model are drawn from is the model as it is made, never the card:
    // the leaf is along the frame there, while the picture shows it open.
    let (rest, open) = bench.library.read_with(&bench.cx, |library, cx| {
        let view = library.view.read(cx);
        let shown = view.shown().expect("a model");
        let rest = (*shown.ready).as_ref().bounds.expect("bounds");
        let parts = &shown.read.as_ref().expect("read").model.parts;
        let leaf = parts
            .iter()
            .position(|part| part.name == "leaf")
            .expect("the leaf");
        (
            rest,
            view.card().and_then(|card| card.moved(shown.id(), leaf)),
        )
    });
    assert!((rest.size().x - 1.0).abs() < 1e-4, "{rest:?}");
    assert!(open.is_some());
}

/// The animations of a GLB, by their names.
fn clips_of(file: &Path) -> Vec<String> {
    let bytes = fs::read(file).unwrap();
    let size = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let gltf: serde_json::Value = serde_json::from_slice(&bytes[20..20 + size]).unwrap();
    let clips = gltf["animations"].as_array().cloned().unwrap_or_default();
    let names = clips.iter().map(|clip| clip["name"].as_str().unwrap());
    names.map(str::to_owned).collect()
}

#[gpui_kit::test]
fn the_window_exports_the_clips_that_a_script_asks_for(cx: &mut TestAppContext) {
    let asking = DOOR.replace(
        "    motions = {\n",
        "    clips = 'file',\n    motions = {\n",
    );
    let (mut bench, folder) = opened("door.kasset", &asking, cx);
    bench.exports();
    assert_eq!(bench.toasts(), ["door.glb exported | In opened"]);
    let file = folder.join("door.glb");
    assert_eq!(clips_of(&file), ["open", "close"]);
    let made = records(&folder);
    assert_eq!((made.len(), &made[0].1.is_current), (1, &Ok(true)));
}

/// The animation stacks of an FBX, by their names.
fn stacks_of(file: &Path) -> Vec<String> {
    let bytes = fs::read(file).unwrap();
    let scene = ufbx::load_memory(&bytes, ufbx::LoadOpts::default()).unwrap();
    let stacks = scene.anim_stacks.iter();
    stacks.map(|stack| stack.element.name.to_string()).collect()
}

#[gpui_kit::test]
fn the_window_exports_the_clips_of_an_fbx(cx: &mut TestAppContext) {
    let asking = DOOR.replace(
        "    motions = {\n",
        "    clips = 'file',\n    motions = {\n",
    );
    let (mut bench, folder) = opened("door.kasset", &asking, cx);
    bench.click("export-pill");
    bench.click("export-file");
    bench.press("ctrl-a");
    bench.write("door.fbx");
    bench.press("enter");
    // Nothing is said of the movements: the file holds them.
    assert_eq!(bench.toasts(), ["door.fbx exported | In opened"]);
    assert_eq!(stacks_of(&folder.join("door.fbx")), ["open", "close"]);
}

#[gpui_kit::test]
fn the_window_says_the_movements_that_a_file_does_not_hold(cx: &mut TestAppContext) {
    let (mut bench, folder) = opened("door.kasset", DOOR, cx);
    bench.exports();
    let said = bench.toasts().pop().unwrap();
    assert!(said.contains("Its movements are not written"), "{said}");
    assert!(clips_of(&folder.join("door.glb")).is_empty());
}

/// A script that does not say `clips = 'file'` has its movements in no file, and in the window all the
/// same. The command line draws them too: the test of this name in `tests/clips.rs`.
#[gpui_kit::test]
fn a_model_that_exports_no_movement_still_plays_it(cx: &mut TestAppContext) {
    let (mut bench, folder) = door(cx);
    bench.presses("motion-open-play");
    bench.pass(500);
    assert!(is_near(bench.moment(), 0.5, 0.05), "{:?}", bench.moment());
    bench.presses("motion-open-play");
    bench.pass(16);
    assert_eq!(bench.moment(), None);
    bench.exports();
    let said = bench.toasts().pop().unwrap();
    assert!(said.contains("Its movements are not written"), "{said}");
    assert!(clips_of(&folder.join("door.glb")).is_empty());
    // The export took nothing from them: both are noted for the window.
    for motion in ["open", "close"] {
        assert!(matches!(bench.noting(motion), Some(Noting::Noted(_))));
    }
}

/// Nothing is written of a script whose movement is refused, and it is said why.
#[gpui_kit::test]
fn a_movement_that_is_refused_is_not_exported_by_the_window(cx: &mut TestAppContext) {
    let asking = LID.replace("    motions = {", "    clips = 'file', motions = {");
    let (mut bench, folder) = opened("lid.kasset", &asking, cx);
    bench.exports();
    let said = bench.toasts().pop().unwrap();
    assert!(
        said.contains("movement open changes the shape of lid"),
        "{said}"
    );
    assert!(!folder.join("lid.glb").exists());
}

/// The door, among so many settings that its movements are far down the panel.
fn far_door() -> String {
    let settings = (1..=24)
        .map(|at| format!("ka.length('length_{at}', 1, {{ min = 0.5, max = 3 }}), "))
        .collect::<String>();
    DOOR.replace("settings = { ", &format!("settings = {{ {settings}"))
}

#[gpui_kit::test]
fn a_movement_that_is_played_has_its_cursor_in_sight(cx: &mut TestAppContext) {
    let (mut bench, _) = opened("door.kasset", &far_door(), cx);
    bench.noted();
    bench.resize(1280.0, 700.0);
    bench.settle();
    // The movements are the last that are unfolded: at the end of the panel, their last line is just over the titles
    // held at the foot. A title that is not in sight first goes there, then folds.
    let after = [
        "pieces", "fixings", "rope", "look", "by-hand", "numbers", "made-of",
    ];
    for title in after {
        for _ in 0..2 {
            if bench.sees(title) && bench.expanded(title) == Some(true) {
                bench.click(title);
            }
        }
    }
    let room = bench.bounds("sections-scroll");
    bench.cx.simulate_event(ScrollEvent {
        position: room.center(),
        delta: ScrollDelta::Pixels(gpui_kit::point(px(0.0), px(-10_000.0))),
        ..ScrollEvent::default()
    });
    bench.settle();
    let under = after.into_iter().find(|title| bench.sees(title));
    let under = bench
        .bounds(under.expect("a title after the movements"))
        .top();
    let line = bench.bounds("motion-close-line");
    let is_in = line.top() >= room.top() + px(36.0) && line.bottom() <= under;
    assert!(
        is_in && under - line.bottom() < px(31.0),
        "{line:?} over {under:?}, in {room:?}"
    );
    assert!(!bench.sees("motion-close-again"));

    bench.presses("motion-close-play");
    bench.settle();
    let said = [
        "motion-close-line",
        "motion-close-time-within",
        "motion-close-again",
    ]
    .map(|id| (id, bench.sees(id)));
    let now = (
        bench.bounds("motion-close-line"),
        bench.label("motion-close-play"),
    );
    for id in ["motion-close-time-track", "motion-close-again"] {
        assert!(
            bench.sees(id),
            "{id} is not drawn: {said:?} {now:?} {room:?} {under:?}"
        );
    }
    let (track, again) = (
        bench.bounds("motion-close-time-track"),
        bench.bounds("motion-close-again"),
    );
    for (name, seen) in [("its slider", track), ("its loop", again)] {
        let is_in = seen.top() >= room.top() && seen.bottom() <= under;
        assert!(
            is_in,
            "{name} is at {seen:?}, and the panel is seen from {:?} to {under:?}",
            room.top()
        );
    }
}
