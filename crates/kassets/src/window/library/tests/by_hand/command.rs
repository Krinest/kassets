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

/// Runs it on a script, with these arguments.
pub(super) fn places_by_command(script: &Path, args: &[&str]) {
    let first = ["place", script.to_str().unwrap()];
    let place = Place::try_parse_from(first.into_iter().chain(args.iter().copied()));
    crate::place::run(&place.unwrap().options, false).unwrap();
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
    places_by_command(&script, &[PAIR[0], PAIR[1], "--turn", "90"]);
    let by_command = fs::read_to_string(copy.path().join("yard.placed.toml")).unwrap();
    assert_eq!(by_command, by_hand);
}
