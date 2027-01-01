//! The buttons that open a list or a popover, reached and worked by the keyboard alone.

use super::by_hand::{piles, tabs_to};
use super::kept::chair;
use super::scripts::{a_box, trusted};
use super::variants::seats;
use super::*;

/// What shows some of the buttons.
type Shows = fn(&mut TestAppContext) -> Bench;

/// Each button that opens something, by what shows it.
const OPENERS: [(Shows, &[&str]); 5] = [
    (
        two_scripts,
        &["reference", "compare", "new-script", "export-pill"],
    ),
    (compared, &["guest-pill"]),
    (with_variants, &["variant-pill"]),
    (adrift, &["adrift-other"]),
    (in_the_mode, &["put-down-open"]),
];

/// Two scripts, the first one in the picture.
fn two_scripts(cx: &mut TestAppContext) -> Bench {
    let text = a_box("1");
    let files = [("a.kasset", text.as_str()), ("b.kasset", text.as_str())];
    let (mut bench, _) = trusted(&files, cx);
    bench.wait("the model", |bench| bench.shown().is_some());
    bench.settle();
    bench
}

fn compared(cx: &mut TestAppContext) -> Bench {
    let mut bench = two_scripts(cx);
    bench.compares("b.kasset", "");
    bench.wait_to_see("guest-pill");
    bench.settle();
    bench
}

fn with_variants(cx: &mut TestAppContext) -> Bench {
    seats(cx).0
}

/// A chair with variants, whose model went elsewhere.
fn adrift(cx: &mut TestAppContext) -> Bench {
    let (mut bench, file) = chair(cx);
    bench.keeps_two();
    let moved = file.with_file_name("kitchen").join("chair_02.glb");
    bench.moves_the_file(&file, &moved);
    bench
}

fn in_the_mode(cx: &mut TestAppContext) -> Bench {
    piles(cx).0
}

/// Whether the element has the keyboard.
pub(super) fn has_keys(bench: &mut Bench, id: &str) -> bool {
    let id = SharedString::from(id.to_owned());
    bench.cx.update(|window, _| {
        let found = window.try_find(id);
        found.is_some_and(|it| it.try_focused() == Ok(Some(true)))
    })
}

#[gpui_kit::test]
fn the_tab_key_goes_to_every_button_that_opens_a_list(cx: &mut TestAppContext) {
    for (shows, names) in OPENERS {
        let mut bench = shows(cx);
        for name in names {
            tabs_to(&mut bench, name);
        }
    }
    // What moves the pieces by hand has no list, and had no focus at all.
    tabs_to(&mut in_the_mode(cx), "place-mode");
}

#[gpui_kit::test]
fn a_list_that_is_closed_gives_the_keyboard_back_to_its_button(cx: &mut TestAppContext) {
    for (shows, names) in OPENERS {
        let mut bench = shows(cx);
        for name in names {
            tabs_to(&mut bench, name);
            for opens in ["enter", "space"] {
                bench.press(opens);
                assert_eq!(bench.expanded(name), Some(true), "{opens} on {name}");
                bench.press("down");
                bench.press("escape");
                assert_ne!(bench.expanded(name), Some(true), "escape on {name}");
                assert!(has_keys(&mut bench, name), "{name} lost the keyboard");
            }
        }
    }
}
