//! The panel at the right of the picture: there from the start, closed by a choice that is kept, and
//! back for a part that is chosen.

use super::again::came;
use super::column::model;
use super::kept::{SEAT, chair};
use super::scripts::{a_box, scripts};
use super::*;

/// Beside the list, it leaves enough to the model in a window of this width, and not in one of 1100.
const WIDE: f32 = 1280.0;

impl Bench {
    /// Clicks on the model, around the middle of its picture, until a part is chosen.
    fn click_a_part(&mut self) {
        let picture = self
            .library
            .read_with(&self.cx, |library, cx| library.view.read(cx).picture());
        for down in [0.0, 40.0, -40.0, 80.0, -80.0, 120.0] {
            let at = picture.center() + point(px(0.0), px(down));
            self.cx.simulate_click(at, Modifiers::none());
            self.settle();
            if !self.chosen_pieces().is_empty() {
                return;
            }
        }
        panic!("no part is under these clicks");
    }

    fn wait_for_model(&mut self, name: &str) {
        self.wait(name, |bench| bench.shown().as_deref() == Some(name));
    }
}

#[gpui_kit::test]
fn the_panel_is_there_with_the_first_model(cx: &mut TestAppContext) {
    let (mut bench, folder) = scripts(&[], cx);
    for name in ["a.glb", "b.glb"] {
        fs::copy(demo().join("chair_simple.glb"), folder.join(name)).unwrap();
    }
    fs::write(folder.join("c.glb"), "not a model").unwrap();
    bench.resize(WIDE, 800.0);
    bench.calm(false);
    bench.open(&folder);
    assert!(!bench.sees("parts-panel"), "there is nothing to show yet");
    bench.wait("the first picture", |bench| bench.draws() > 0);
    // The model is beside it from its first picture: it does not slide with it.
    let first = bench.sides();
    bench.settle();
    assert!(bench.sees("parts-panel"));
    assert_eq!(bench.sides(), first);
    assert!(first.1 <= f32::from(bench.panel().left()) + 1.0);

    // From a model to the next, it does not blink.
    bench.tap("down");
    while bench.shown().as_deref() != Some("b") {
        assert_eq!(bench.panel().right(), px(WIDE));
        bench.library.update(&mut bench.cx, Library::woken);
        bench.pass(16);
    }
    assert_eq!(bench.panel().right(), px(WIDE));

    // Neither one that cannot be read nor a script that may not run has anything for it.
    bench.press("down");
    bench.wait("why not", |bench| bench.told().is_some());
    bench.settle();
    assert!(!bench.sees("parts-panel"));
    let script = folder.join("z.kasset");
    fs::write(&script, a_box("3")).unwrap();
    bench.changed(&came(&script));
    bench.settle();
    bench.click("column-all");
    bench.click(&model(&script));
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    assert!(!bench.sees("parts-panel"));
    // The model of a script has it as that of a file.
    bench.click("run-scripts");
    bench.wait_for_model("z");
    bench.settle();
    assert!(bench.sees("parts-panel") && bench.sees("panel-side-script"));

    // Where it would leave too little to the model, it does not come by itself; the tab has room.
    bench.resize(1100.0, 700.0);
    assert!(!bench.sees("parts-panel"));
    bench.press("enter");
    assert!(bench.sees("parts-panel"));
    bench.click_tab("tabs-library");
    assert!(!bench.sees("parts-panel"));
}

#[gpui_kit::test]
fn a_button_opens_and_closes_the_panel(cx: &mut TestAppContext) {
    let (mut bench, _) = chair(cx);
    bench.resize(WIDE, 800.0);
    assert!(bench.sees("panel-button") && bench.sees("parts-panel"));
    assert_eq!(bench.label("panel-button"), "Show the panel");
    let place = |bench: &mut Bench| {
        bench
            .cx
            .update(|window, _| window.find("panel-button").bounds())
    };
    let (there, looks) = (place(&mut bench), bench.looks());
    bench.click("panel-button");
    assert!(!bench.sees("parts-panel"));
    // It is where it was, for the hand that comes back.
    assert_eq!(place(&mut bench), there);
    bench.click("panel-button");
    assert!(bench.sees("parts-panel"));

    // The key does the same.
    bench.press("p");
    assert!(!bench.sees("parts-panel"));
    bench.press("p");
    assert!(bench.sees("parts-panel"));
    // Escape lets go of a part, then of the list, and closes nothing however often it is pressed.
    bench.press("down");
    assert!(!bench.chosen_pieces().is_empty());
    for _ in 0..4 {
        bench.press("escape");
    }
    assert!(bench.chosen_pieces().is_empty() && bench.sees("parts-panel"));
    // The camera did not move for any of it.
    assert_eq!(bench.looks(), looks);

    // Where there is no room for it, it comes when it is asked for.
    bench.resize(1100.0, 700.0);
    assert!(!bench.sees("parts-panel"));
    bench.click("panel-button");
    assert!(bench.sees("parts-panel"));
    bench.click("panel-button");
    assert!(!bench.sees("parts-panel"));
}

#[gpui_kit::test]
fn a_closed_panel_stays_closed_at_the_next_start(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let folder = file.parent().unwrap().to_owned();
    fs::copy(demo().join("chair_simple.glb"), folder.join("other.glb")).unwrap();
    bench.resize(WIDE, 800.0);
    bench.open(&folder);
    bench.wait_for_model("chair");
    bench.settle();
    bench.click("panel-button");
    // From a model to the next, and in a tab.
    bench.press("down");
    bench.wait_for_model("other");
    bench.settle();
    assert!(!bench.sees("parts-panel"));
    bench.press("enter");
    assert!(!bench.sees("parts-panel"));
    bench.click_tab("tabs-library");

    let start = |bench: Bench, cx: &mut TestAppContext| {
        let loader = Loader::new(Limits::default(), 1 << 30, || {}).unwrap();
        let mut bench = bench_at(bench.close(), loader, None, cx);
        bench.calm(true);
        bench.resize(WIDE, 800.0);
        bench.open(&folder);
        bench.wait("the model", |bench| bench.shown().is_some());
        bench.settle();
        bench
    };
    let mut bench = start(bench, cx);
    assert!(!bench.sees("parts-panel"));
    // Until it is opened again.
    bench.click("panel-button");
    assert!(bench.sees("parts-panel"));
    let mut bench = start(bench, cx);
    assert!(bench.sees("parts-panel"));
}

#[gpui_kit::test]
fn a_part_that_is_chosen_opens_a_closed_panel_for_itself(cx: &mut TestAppContext) {
    let (mut bench, _) = chair(cx);
    bench.resize(WIDE, 800.0);
    bench.click("panel-button");
    assert!(!bench.sees("parts-panel"));
    bench.click_a_part();
    assert!(bench.sees("parts-panel"));
    // It goes with the choice, and what is kept did not change.
    bench.press("escape");
    assert!(bench.chosen_pieces().is_empty());
    assert!(!bench.sees("parts-panel"));
    bench.rest();
    assert!(!bench.keeper.window().has_panel);

    // Closed while a part is chosen, it takes the choice with it.
    bench.click_a_part();
    bench.click("panel-button");
    assert!(bench.chosen_pieces().is_empty());
    assert!(!bench.sees("parts-panel"));
    // An open one stays without a part.
    bench.click("panel-button");
    bench.click_a_part();
    bench.press("escape");
    assert!(bench.sees("parts-panel"));
}

#[gpui_kit::test]
fn a_name_that_is_asked_brings_a_closed_panel(cx: &mut TestAppContext) {
    let (mut bench, _) = chair(cx);
    bench.resize(WIDE, 800.0);
    bench.click("panel-button");
    bench.tries(SEAT, 0.5);
    bench.press("ctrl-s");
    assert!(bench.sees("part-name-field"));
    bench.press("escape");
    assert!(!bench.sees("part-name-field") && !bench.sees("parts-panel"));
}

/// The chair of the demo has 12 objects, as `ka inspect` says, and 30 lines for the materials on them.
#[gpui_kit::test]
fn the_panel_counts_the_parts_as_inspect_does(cx: &mut TestAppContext) {
    let (mut bench, _) = chair(cx);
    bench.resize(WIDE, 800.0);
    assert_eq!(bench.label("parts-count"), "12 parts");
}
