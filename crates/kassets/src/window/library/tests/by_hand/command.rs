//! The same gesture of several pieces, by a hand and by `ka place`.

use clap::Parser;

use super::mended::holds;
use super::several::{PAIR, picks_all};
use super::*;

/// `ka place`, as the command line reads it.
#[derive(Parser)]
struct Place {
    #[command(flatten)]
    options: crate::place::Options,
}

#[gpui_kit::test]
fn the_command_and_the_hand_give_the_same_text(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    picks_all(&mut bench, &PAIR);
    bench.press("r");
    holds(&mut bench, "r", 5);
    let by_hand = unsaved(&bench, &folder).expect("they turned");

    // In a copy of the yard, which the window does not see.
    let copy = tempfile::tempdir().unwrap();
    for name in ["yard.kasset", "yard_crate.kasset", "yard_shed.kasset"] {
        fs::copy(folder.join(name), copy.path().join(name)).unwrap();
    }
    let script = copy.path().join("yard.kasset");
    let script = script.to_str().unwrap();
    let args = ["place", script, PAIR[0], PAIR[1], "--turn", "90"];
    let place = Place::try_parse_from(args).unwrap();
    crate::place::run(&place.options, false).unwrap();
    let by_command = fs::read_to_string(copy.path().join("yard.placed.toml")).unwrap();
    assert_eq!(by_command, by_hand);
}
