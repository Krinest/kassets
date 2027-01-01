//! Where a script is wrong: its line, the message at the foot of its text, and the last good model,
//! which stays.

use gpui_design_system::seen::seen;

use super::scripts::{a_box, trusted};
use super::typing::{typing, wide};
use super::*;
use crate::window::view::RUN_LATE;

const MESSAGE: &str = "script-wrong";

/// How far the mark of a line of the first text is there.
fn marked(line: usize) -> Option<f32> {
    seen(SharedString::from(format!("script-0-mark-{line}")))
}

impl Bench {
    fn waits_for_wrong(&mut self) {
        self.wait("the error", |bench| bench.wrong().is_some());
        self.settle();
    }
}

#[gpui_kit::test]
fn an_error_marks_its_line_and_keeps_the_last_model(cx: &mut TestAppContext) {
    let (mut bench, _) = typing(&wide("1"), cx);
    assert!(!bench.sees(MESSAGE) && !bench.sees("last-model"));
    // Nothing has that name: the box, three lines further, has no width.
    bench.types_at(1, "x");
    bench.pass(16);
    assert!(!bench.sees(MESSAGE));
    bench.settle();
    bench.waits_for_wrong();
    let said = bench.label(MESSAGE);
    assert!(said.starts_with("Line 4: "), "{said}");
    // The last good one is there, which is said in short: the reason is under the text.
    assert!((bench.width() - 1.0).abs() < 1e-4);
    assert!(bench.sees("last-model") && !bench.sees("wrong"));
    assert_eq!((marked(4), marked(1)), (Some(1.0), None));

    // Who types stays where they are, and what is said waits for no key to go.
    assert!(bench.is_typed());
    assert_eq!(bench.place().0, 1);
    bench.types_at(1, "3");
    assert!(bench.sees(MESSAGE));
    bench.wait_for_width_of_typed(3.0);
    assert!(!bench.sees(MESSAGE) && !bench.sees("last-model"));

    // Without the text beside, it is whole over the picture.
    bench.types("x");
    bench.waits_for_wrong();
    bench.press("ctrl-e");
    assert!(bench.sees("wrong") && !bench.sees("last-model") && !bench.sees(MESSAGE));
}

#[gpui_kit::test]
fn a_wrong_text_is_not_said_under_the_hand(cx: &mut TestAppContext) {
    let (mut bench, file) = typing(&wide("1"), cx);
    // The hand rests, the script runs, and the hand goes on before it answers.
    bench.types_at(1, "x");
    bench.pass(260);
    bench.types_at(1, "y");
    bench.wait("the first error", |bench| bench.wrong().is_some());
    bench.pass(16);
    assert!(!bench.sees(MESSAGE) && !bench.sees("last-model"));
    bench.settle();
    bench.waits_for_wrong();
    assert!(bench.sees(MESSAGE) && bench.sees("last-model"));

    // Back to a file that another tool left wrong: the text is as saved, and is still typed in.
    bench.types("1");
    bench.wait_for_width_of_typed(1.0);
    bench.save(&file, &wide("nil"));
    bench.waits_for_wrong();
    assert_eq!(bench.place().0, 4);
    bench.types_at(1, "=");
    bench.settle();
    bench.waits_for_wrong();
    bench.types("l");
    bench.waits_for_wrong();
    assert_eq!(bench.text(), wide("nil"));
    assert_eq!(bench.place().0, 1);
}

#[gpui_kit::test]
fn the_message_goes_to_the_line(cx: &mut TestAppContext) {
    let text = format!(
        "local wide = 1\n{}{}",
        "-- A line.\n".repeat(200),
        a_box("wide")
    );
    let (mut bench, _) = typing(&text, cx);
    bench.types("x");
    bench.waits_for_wrong();
    assert_eq!(bench.place(), (1, 1));
    bench.click(MESSAGE);
    let place = bench.place();
    assert!(place.0 == 204 && place.1 > 100, "{place:?}");
    // The keyboard is there too.
    assert!(bench.is_typed());

    // It is one line, and whole when it is asked.
    assert!(!bench.sees("script-wrong-words"));
    bench.click("script-wrong-whole");
    assert!(bench.sees("script-wrong-words"));
    bench.click("script-wrong-whole");
    assert!(!bench.sees("script-wrong-words"));

    // What is over the picture goes there as well, from the text and from the parts.
    for (from_parts, id) in [(false, "last-model"), (true, "wrong-place")] {
        bench.go_to_line(1);
        assert_eq!(bench.place().0, 1);
        if from_parts {
            bench.press("ctrl-e");
            assert!(!bench.is_on_script());
        }
        bench.click(id);
        assert!(bench.is_on_script() && bench.is_typed());
        assert_eq!(bench.place().0, 204);
    }
}

#[gpui_kit::test]
fn an_error_in_a_script_it_uses_opens_its_tab(cx: &mut TestAppContext) {
    let model = wide("require('./wide')");
    let files = [
        ("a.kasset", &*model),
        ("new.luau", "local a = = 1"),
        ("wide.luau", "return 1"),
    ];
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("ctrl-e");
    bench.save(&folder.join("wide.luau"), "local a = 1\nreturn a +");
    bench.waits_for_wrong();
    // Nothing is taken from under the eyes: it is said, with its script.
    assert_eq!(bench.script_tabs().1, 0);
    let said = bench.label(MESSAGE);
    assert!(said.starts_with("Line 2 of wide.luau: "), "{said}");
    bench.click(MESSAGE);
    assert_eq!(bench.script_tabs().1, 1);
    assert_eq!(bench.place().0, 2);
    assert!(bench.is_typed());
    let said = bench.label(MESSAGE);
    assert!(said.starts_with("Line 2: "), "{said}");

    bench.save(&folder.join("wide.luau"), "return 2");
    bench.wait_for_width(2.0);
    assert!(!bench.sees(MESSAGE));

    // Only the text that is typed names this one, which never gave anything.
    bench.click("script-tabs-a.kasset");
    bench.types(")\nrequire('./new')");
    bench.waits_for_wrong();
    let said = bench.label(MESSAGE);
    assert!(said.starts_with("Line 1 of new.luau: "), "{said}");
    bench.click(MESSAGE);
    let (tabs, at) = bench.script_tabs();
    assert_eq!(tabs[at], "new.luau");
}

#[gpui_kit::test]
fn the_window_says_it_under_the_error(cx: &mut TestAppContext) {
    let (mut bench, folder) = trusted(&[("a.kasset", &a_box("1"))], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    // A function of a later Kassets, near none that this one knows.
    let later = a_box("1").replacen("ka.box", "ka.trampoline", 1);
    bench.save(&folder.join("a.kasset"), &later);
    bench.waits_for_wrong();
    assert!(bench.sees("wrong"));
    let (_, what) = bench.wrong().unwrap();
    let end = "it may be of a later Kassets, `ka update` installs it.";
    assert!(what.ends_with(end), "{what}");
}

#[gpui_kit::test]
fn a_long_run_can_be_stopped(cx: &mut TestAppContext) {
    let text = format!("local wide = 1\nwhile wide == 7 do end\n{}", a_box("wide"));
    let (mut bench, _) = typing(&text, cx);
    bench.types_at(1, "7");
    // The rest, then half a second of the run.
    bench.pass(260);
    bench.pass(RUN_LATE.as_millis() as u64 / 2);
    assert!(!bench.sees("running"));
    bench.pass(RUN_LATE.as_millis() as u64);
    bench.pass(200);
    assert!(bench.sees("running"));
    let start = Instant::now();
    bench.click("stop-script");
    bench.waits_for_wrong();
    assert!(start.elapsed() < Duration::from_secs(4));
    assert!(!bench.sees("running"));
    let said = bench.label(MESSAGE);
    assert!(said.ends_with("It was stopped by hand."), "{said}");
    assert!((bench.width() - 1.0).abs() < 1e-4);
    // Who typed goes on where they were.
    assert!(bench.is_typed() && bench.text().starts_with("local wide = 7\n"));
    assert_eq!(bench.place().0, 1);
    bench.types("2");
    bench.wait_for_width_of_typed(2.0);
    assert!(!bench.sees(MESSAGE));
}
