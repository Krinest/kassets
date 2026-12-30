//! What is chosen, seen alone: a way of looking at the model, which changes nothing of it.

use std::collections::HashSet;

use kassets_core::model::Bounds as Box3;
use kassets_render::PieceKey;

use super::scripts::trusted;
use super::*;
use crate::window::pose::Act;

/// A desk with two lamps, which are given a width of 0.5 where their script says 0.3.
const DESK: &str = "\
local lamp = require('./lamp.kasset')
return ka.model({ version = 1, make = function()
local wide = lamp:make({ width = 0.5 })
return ka.part('desk', {
ka.part('top', { ka.box(2, 0.1, 0.8) }),
wide:move(-0.6, 0.1, 0):named('lamp_1'),
wide:move(0.6, 0.1, 0):named('lamp_2') })
end })
";
const LAMP: &str = "\
return ka.model({ version = 1,
settings = { ka.length('width', 0.3, { min = 0.1, max = 1 }) },
make = function(s)
return ka.part('lamp', {
ka.part('body', { ka.box(s.width, 0.2, 0.2) }),
ka.part('shade', { ka.box(0.1, 0.1, 0.1):move(0, 0.2, 0) }),
ka.point('bulb'):move(0, 0.3, 0) })
end })
";

/// The rows of the list: the top, then each lamp before its body, its shade and its point.
const TOP: usize = 1;
const LAMPS: [usize; 2] = [2, 6];
const SHADE: usize = 2;
const BULB: usize = 3;

/// The bench in its tab, where all of its list is in sight.
fn workbench(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = trusted(&[("desk.kasset", DESK), ("lamp.kasset", LAMP)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.resize(1500.0, 1200.0);
    bench.press("enter");
    assert_eq!(bench.tabs(), (vec!["desk".to_owned()], 1));
    // Each lamp comes folded.
    bench.library.update(&mut bench.cx, |library, cx| {
        library.view.update(cx, |view, cx| {
            for lamp in LAMPS {
                view.parts.fold(lamp, true);
            }
            cx.notify();
        });
    });
    bench.settle();
    (bench, folder)
}

fn middle(bounds: &Box3) -> Vec3 {
    bounds.min + bounds.size() / 2.0
}

impl Bench {
    /// How many pieces of a row are drawn, of how many it has.
    fn drawn_of_row(&self, row: usize) -> (usize, usize) {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            let looks = view.card().and_then(|card| card.worn());
            let looks = looks.expect("the looks that are drawn");
            let pieces: Vec<PieceKey> = view.parts.tree().pieces(row).collect();
            let drawn = pieces.iter().filter(|piece| !looks.of(**piece).hidden);
            (drawn.count(), pieces.len())
        })
    }

    fn is_all_drawn(&self, row: usize) -> bool {
        let (drawn, all) = self.drawn_of_row(row);
        all > 0 && drawn == all
    }

    fn is_none_drawn(&self, row: usize) -> bool {
        self.drawn_of_row(row).0 == 0
    }

    /// The box of what is drawn.
    fn bounds_drawn(&self) -> Box3 {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            let looks = view.card().and_then(|card| card.worn());
            let looks = looks.expect("the looks that are drawn");
            let pieces = view.parts.tree().pieces(0);
            let seen: HashSet<PieceKey> = pieces.filter(|it| !looks.of(*it).hidden).collect();
            let model = view.shown().expect("a model");
            (*model.ready)
                .as_ref()
                .bounds_of(&seen)
                .expect("something drawn")
        })
    }

    fn rows_marked(&self) -> Vec<usize> {
        self.library.read_with(&self.cx, |library, cx| {
            let points = library.view.read(cx).marks().points.iter();
            let mut rows: Vec<usize> = points.map(|point| point.row).collect();
            rows.sort_unstable();
            rows
        })
    }

    fn alone_chosen(&self) -> Vec<usize> {
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).parts.chosen().to_vec()
        })
    }

    /// What is not kept, and how many pieces the trial hides.
    fn alone_unkept(&self) -> (usize, usize) {
        self.library.read_with(&self.cx, |library, cx| {
            let trials = &library.view.read(cx).trials;
            (trials.unkept().count, trials.hidden_count())
        })
    }

    /// What the camera does by itself, whatever has the keys.
    fn alone_act(&mut self, act: Act) {
        self.library.update(&mut self.cx, |library, cx| {
            library.view.update(cx, |view, cx| view.act(act, cx));
        });
        self.settle();
    }

    fn also_row(&mut self, row: usize) {
        let also = |window: &mut Window, cx: &mut App| {
            window.click_with_modifiers(("part", row), Modifiers::control(), cx);
        };
        self.cx.update(also);
        self.settle();
    }
}

#[gpui_kit::test]
fn an_object_is_seen_alone_with_its_settings(cx: &mut TestAppContext) {
    let (mut bench, _) = workbench(cx);
    bench.click_row(LAMPS[1]);
    assert!(bench.is_all_drawn(TOP) && bench.is_all_drawn(LAMPS[0]));
    bench.click("part-source-alone");
    assert!(bench.is_all_drawn(LAMPS[1]));
    assert!(bench.is_none_drawn(TOP) && bench.is_none_drawn(LAMPS[0]));
    assert_eq!(bench.label("alone-said"), "lamp_2 alone");
    // As it is in the bench: as wide as the bench makes it, not as its script says.
    let size = bench.bounds_drawn().size();
    assert!((size.x - 0.5).abs() < 1e-4, "{size}");
    // Its point and nothing else.
    bench.press("shift-p");
    assert_eq!(bench.rows_marked(), [LAMPS[1] + BULB]);
    // It can be changed as before.
    bench.click_row(LAMPS[1] + SHADE);
    bench.press("h");
    assert!(bench.is_none_drawn(LAMPS[1] + SHADE) && bench.is_all_drawn(LAMPS[1] + 1));
    bench.press("h");
    bench.press("escape");

    // Any object, by its key: the top alone.
    bench.click_row(TOP);
    assert!(bench.sees("part-alone"));
    bench.press("o");
    assert!(bench.is_all_drawn(TOP) && bench.is_none_drawn(LAMPS[1]));
    assert_eq!(bench.label("alone-said"), "top alone");
    bench.press("o");
    assert!(bench.is_all_drawn(LAMPS[1]));

    // Several at once.
    bench.also_row(LAMPS[0]);
    bench.press("o");
    assert!(bench.is_all_drawn(TOP) && bench.is_all_drawn(LAMPS[0]));
    assert!(bench.is_none_drawn(LAMPS[1]));
    assert_eq!(bench.label("alone-said"), "2 parts alone");

    // Not the whole model, which is alone already.
    bench.press("escape");
    bench.click_row(0);
    assert!(!bench.sees("part-alone"));
    bench.press("o");
    assert!(!bench.sees("alone-said"));
}

#[gpui_kit::test]
fn the_camera_frames_what_is_alone(cx: &mut TestAppContext) {
    let (mut bench, _) = workbench(cx);
    bench.click_row(LAMPS[1]);
    let (before, _) = bench.looks();
    bench.press("o");
    let alone = bench.bounds_drawn();
    let (near, _) = bench.looks();
    // From the same side, near enough for it.
    assert!((near.yaw - before.yaw).abs() < 1e-3, "{near:?} {before:?}");
    assert!(near.distance < before.distance / 2.0, "{near:?} {before:?}");
    assert!(near.target.distance(middle(&alone)) < 1e-3, "{near:?}");

    // `Centre` and the views frame it, and not the whole model.
    bench.alone_act(Act::Turn(30.0, 10.0));
    bench.alone_act(Act::Move(0.2, 0.1));
    bench.alone_act(Act::Centre);
    let (centred, _) = bench.looks();
    assert!(
        centred.target.distance(middle(&alone)) < 1e-3,
        "{centred:?}"
    );
    assert!(centred.distance < before.distance / 2.0, "{centred:?}");
    bench.alone_act(Act::Look(View::Front));
    let (front, _) = bench.looks();
    assert_eq!(bench.named(), Some(View::Front));
    assert!(front.target.distance(middle(&alone)) < 0.05, "{front:?}");
    assert!(front.distance < before.distance / 2.0, "{front:?}");
}

#[gpui_kit::test]
fn going_back_gives_the_camera_and_the_choice(cx: &mut TestAppContext) {
    let (mut bench, _) = workbench(cx);
    bench.click_row(LAMPS[1]);
    let (before, named) = (bench.looks().0, bench.named());
    bench.press("o");
    // Another part is chosen meanwhile, and the camera is turned.
    bench.click_row(LAMPS[1] + SHADE);
    bench.alone_act(Act::Turn(-30.0, 0.0));
    // Escape, before it lets go of what is chosen.
    bench.press("escape");
    assert!(!bench.sees("alone-said"));
    assert_eq!(bench.alone_chosen(), [LAMPS[1]]);
    let (back, _) = bench.looks();
    assert!(
        back.target.distance(before.target) < 1e-4,
        "{back:?} {before:?}"
    );
    assert!((back.yaw - before.yaw).abs() < 1e-3 && (back.pitch - before.pitch).abs() < 1e-3);
    assert!((back.distance - before.distance).abs() < 1e-4 * before.distance);
    assert_eq!(bench.named(), named);
    assert!(bench.is_all_drawn(TOP) && bench.is_all_drawn(LAMPS[0]));
    bench.press("escape");
    assert!(bench.alone_chosen().is_empty());

    // By the line over the picture, and by the key.
    bench.click_row(LAMPS[0]);
    bench.press("o");
    bench.click("alone-back");
    assert_eq!(bench.alone_chosen(), [LAMPS[0]]);
    assert!(bench.is_all_drawn(LAMPS[1]));
    bench.press("o");
    assert!(bench.is_none_drawn(LAMPS[1]));
    bench.press("o");
    assert!(bench.is_all_drawn(LAMPS[1]));
    assert!(bench.looks().0.target.distance(before.target) < 1e-4);
}

#[gpui_kit::test]
fn alone_is_not_a_change(cx: &mut TestAppContext) {
    let (mut bench, _) = workbench(cx);
    bench.click_row(LAMPS[1]);
    bench.press("o");
    assert!(bench.is_none_drawn(TOP));
    // Nothing is hidden in the trial, nothing is to be kept, and nothing is to undo.
    assert_eq!(bench.alone_unkept(), (0, 0));
    bench.pass(2_000);
    let trials = bench.home.path().join("state/kassets/trials");
    let written = fs::read_dir(&trials).map_or(0, Iterator::count);
    assert_eq!(written, 0, "a trial is kept");
    bench.press("ctrl-z");
    assert!(bench.is_none_drawn(TOP));
    bench.press("escape");

    // What a change hides stays hidden.
    bench.click_row(LAMPS[1] + SHADE);
    bench.press("h");
    assert_eq!(bench.alone_unkept().1, 1);
    bench.click_row(LAMPS[1]);
    bench.press("o");
    assert!(bench.is_none_drawn(LAMPS[1] + SHADE) && bench.is_all_drawn(LAMPS[1] + 1));
    assert_eq!(bench.alone_unkept(), (1, 1));
    bench.press("escape");
    assert!(bench.is_none_drawn(LAMPS[1] + SHADE) && bench.is_all_drawn(TOP));
}

#[gpui_kit::test]
fn an_object_that_goes_away_gives_the_model_back(cx: &mut TestAppContext) {
    let (mut bench, folder) = workbench(cx);
    bench.click_row(LAMPS[1]);
    let (before, _) = bench.looks();
    bench.press("o");
    // The script runs again, and still gives it.
    let file = folder.join("desk.kasset");
    bench.save(&file, &DESK.replace("box(2,", "box(2.4,"));
    bench.wait_for_width(2.4);
    assert_eq!(bench.label("alone-said"), "lamp_2 alone");
    assert!(bench.is_all_drawn(LAMPS[1]) && bench.is_none_drawn(TOP));

    // It does not any more.
    let without = DESK.replace("box(2,", "box(2.2,");
    let without = without.replace(",\nwide:move(0.6, 0.1, 0):named('lamp_2')", "");
    bench.save(&file, &without);
    bench.wait_for_width(2.2);
    assert!(!bench.sees("alone-said"));
    assert!(bench.is_all_drawn(TOP) && bench.is_all_drawn(LAMPS[0]));
    let said = "lamp_2 is not there any more | The whole model is seen again.";
    assert!(
        bench.toasts().iter().any(|toast| toast == said),
        "{:?}",
        bench.toasts()
    );
    let (back, _) = bench.looks();
    assert!((back.yaw - before.yaw).abs() < 1e-3, "{back:?} {before:?}");
}
