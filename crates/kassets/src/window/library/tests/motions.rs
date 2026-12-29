//! The movements of a script in the window: a hand on their setting, and `Animations` in the panel.
//! The script and the noting of its movements run for real; the time of the window is given by the
//! test.

use gpui_kit::{Modifiers, MouseButton, px, size};
use kassets_core::glam::Vec3;
use kassets_render::Noting;

use super::exports::width_of;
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

/// A lid whose shape turns, which no movement may do.
const LID: &str = "return ka.model({ version = 1,
    settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
    motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
    make = function(s)
        return ka.part('lid', { ka.box(1, 0.1, 1):turn('x', s.open) })
    end })";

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
fn door(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = opened("door.luau", DOOR, cx);
    bench.noted();
    (bench, folder)
}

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
    fn presses(&mut self, id: &str) {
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
        let slider = format!("motion-{motion}-time");
        let at = self.on_line(&slider, shares[0]);
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        (self.cx).simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        self.cx.run_until_parked();
        for share in shares {
            let at = self.on_line(&slider, *share);
            (self.cx).simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
            self.cx.run_until_parked();
        }
        let at = self.on_line(&slider, shares[shares.len() - 1]);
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
    assert!(!bench.is_dotted(&folder.join("door.luau")));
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
    let (mut bench, _) = opened("lid.luau", LID, cx);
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
fn a_play_waits_for_its_movement_to_be_noted(cx: &mut TestAppContext) {
    // Each run of the script takes a while: the noting is seen on its way.
    let work =
        "make = function(s)\n        local sum = 0\n        for i = 1, 20000000 do sum += i end\n";
    let text = DOOR.replace("make = function(s)\n", work);
    let (mut bench, _) = trusted(&[("door.luau", &text)], cx);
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
