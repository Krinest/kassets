//! Pieces that come back where their script puts them, and what a text says of where that was: what a person wrote
//! beside a place stays, and nothing is left out without a word.

use kassets_core::FindingKind;

use super::command::places_by_command;
use super::more::*;
use super::several::{PAIR, picks_all};
use super::*;

/// The table of the second crate, which moves nothing, as a person left it.
const SUNK: &str = "\
version = 1

# Sunk on purpose, ask before moving.
[[placed]]
key = \"yard/crate_2\"
turn = 0
meant = [\"yard/slab\"]
onto = \"yard/fence\"
";

/// Two crates on each other, whose script asks for its places.
const PILE: &str = "\
local crate = require('./yard_crate.kasset')
return ka.model({ version = 1, placed = './yard.placed.toml', make = function()
return ka.part('yard', {
ka.part('slab', { ka.box(10, 0.1, 8):move(0, -0.05, 0) }),
crate:make():named('low'),
crate:make():move(0, 0.8, 0):named('high'),
})
end })
";

/// The text of the places as it would be saved.
fn text_there(bench: &Bench, folder: &Path) -> String {
    let saved = || fs::read_to_string(folder.join("yard.placed.toml")).unwrap();
    unsaved(bench, folder).unwrap_or_else(saved)
}

#[gpui_kit::test]
fn a_piece_that_comes_back_home_keeps_what_else_its_table_says(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_with(Some(SUNK), cx);
    enters(&mut bench);
    picks_all(&mut bench, &PAIR[..1]);
    // Two gestures: the second one starts from where the first one left it.
    for (there, back) in [("right", "left"), ("r", "alt-r")] {
        bench.press(there);
        let moved = text_there(&bench, &folder);
        assert!(
            moved != SUNK && moved.contains("was = [-1, 0, 1]"),
            "{moved}"
        );
        if back == "alt-r" {
            // A push between them: the turn back does not count from the first text.
            bench.press("pageup");
            bench.press("pagedown");
        }
        bench.press(back);
        assert_eq!(text_there(&bench, &folder), SUNK);
        assert_eq!(pivot(&bench, "crate_2"), SECOND);
    }
    // What a person asks for takes it all.
    bench.click("place-as-script");
    assert!(!text_there(&bench, &folder).contains("crate_2"));
}

#[gpui_kit::test]
fn what_went_with_a_piece_that_comes_back_home_keeps_it_too(cx: &mut TestAppContext) {
    let places = SUNK.replace("crate_2", "high");
    let files = [
        ("yard.kasset", PILE),
        ("yard_crate.kasset", CRATE),
        ("yard.placed.toml", &*places),
    ];
    let (mut bench, folder) = placing_in(&files, cx);
    picks_all(&mut bench, &["yard/low"]);
    bench.press("pageup");
    let moved = text_there(&bench, &folder);
    assert!(moved.contains("at = [0, 0.9, 0]"), "{moved}");
    bench.press("pagedown");
    assert_eq!(text_there(&bench, &folder), places);
}

#[gpui_kit::test]
fn the_command_gives_the_text_of_the_hand_for_a_way_back(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_with(Some(SUNK), cx);
    enters(&mut bench);
    // In a copy of the yard, which the window does not see.
    let copy = tempfile::tempdir().unwrap();
    for name in [
        "yard.kasset",
        "yard_crate.kasset",
        "yard_shed.kasset",
        "yard.placed.toml",
    ] {
        fs::copy(folder.join(name), copy.path().join(name)).unwrap();
    }
    let script = copy.path().join("yard.kasset");
    let by_command = || fs::read_to_string(copy.path().join("yard.placed.toml")).unwrap();
    // One with more in its table, and one with none.
    for piece in PAIR {
        picks_all(&mut bench, &[piece]);
        for (key, by) in [("pageup", "0,0.1,0"), ("pagedown", "0,-0.1,0")] {
            bench.press(key);
            places_by_command(&script, &[piece, "--by", by]);
            assert_eq!(by_command(), text_there(&bench, &folder), "{piece}, {key}");
        }
        assert_eq!(by_command(), SUNK);
    }
}

#[gpui_kit::test]
fn a_table_says_where_the_script_had_a_piece_that_is_turned_or_gone(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    picks_all(&mut bench, &PAIR[..1]);
    let was = "was = [-1, 0, 1]\n";
    for (key, does) in [("r", "turn = 15\n"), ("delete", "gone = true\n")] {
        bench.press(key);
        let text = unsaved(&bench, &folder).expect("it is said");
        assert!(text.ends_with(&format!("{does}{was}")), "{text}");
        bench.press("ctrl-z");
        assert_eq!(unsaved(&bench, &folder), None);
    }
}

#[gpui_kit::test]
fn several_turned_back_after_another_gesture_are_home(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    // Of two sizes: the middle of the box around them is another one once they are turned.
    picks_all(&mut bench, &["yard/shed", "yard/crate_2"]);
    for key in ["r", "pageup", "pagedown"] {
        bench.press(key);
    }
    assert!(unsaved(&bench, &folder).is_some());
    bench.press("alt-r");
    assert_eq!(unsaved(&bench, &folder), None);
    assert_eq!(pivot(&bench, "crate_2"), SECOND);
}

#[gpui_kit::test]
fn a_table_that_would_be_left_out_is_not_written(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    picks_all(&mut bench, &PAIR);
    // The one that leads goes as far as a text may say, and the other one is beyond.
    bench.library.update(&mut bench.cx, |library, cx| {
        let view = &library.view;
        view.update(cx, |view, cx| view.steps_x(PAIR[0], 1e6, cx));
    });
    bench.settle();
    let why = "yard.placed.toml: `at` holds 1000001.5: from -1000000 to 1000000 metres, so this table changes nothing";
    assert_eq!(told(&bench), why);
    assert_eq!(unsaved(&bench, &folder), None);
    assert_eq!(pivot(&bench, "crate_2"), SECOND);
}

#[gpui_kit::test]
fn a_file_of_places_that_no_script_asks_for_is_said(cx: &mut TestAppContext) {
    let files = [
        ("yard.kasset", YARD),
        ("yard_crate.kasset", CRATE),
        ("yard_shed.kasset", SHED),
        ("yard.placed.toml", SUNK),
    ];
    let (mut bench, _) = trusted(&files, cx);
    let said = |bench: &Bench| {
        let judged = of_view(bench, |view| view.says().2);
        let findings = judged.map(|(facts, _)| facts.findings.clone());
        let findings = findings.unwrap_or_default().into_iter();
        let places = findings.filter(|it| it.kind == FindingKind::NotPlaced);
        places.map(|it| it.what).collect::<Vec<String>>()
    };
    bench.wait("the judgement", |bench| !said(bench).is_empty());
    let what = "yard.placed.toml is beside it, and yard.kasset does not ask for it: write placed = \
                \"./yard.placed.toml\" in its ka.model";
    assert_eq!(said(&bench), [what]);
}
