//! What the pieces that a hand placed meet, said once it let go: the line over the picture, the colour of the
//! piece, the moment of a door, and what is right so.

use kassets_core::changes::Tint;
use kassets_core::limits::ModelLimits;
use kassets_render::PieceKey;

use super::*;
use crate::script::Script;
use crate::tries;
use crate::variants::OfFolder;

const RED: Tint = Tint([217, 51, 38]);
const AMBER: Tint = Tint([242, 158, 26]);

/// Its leaf opens towards the crates, in a second.
const GATE: &str = "\
return ka.model({ version = 1,
settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
make = function(s)
local leaf = ka.part('leaf', { ka.box(1.2, 1, 0.06):move(0.6, 0.6, 0) })
return ka.part('gate', {
ka.part('post', { ka.box(0.1, 1.2, 0.1):move(-0.05, 0.6, 0) }),
leaf:turn('y', -s.open),
})
end })
";

/// Half of the crate is in the shed there.
const IN_THE_SHED: Vec3 = Vec3::new(3.0, 0.0, -0.6);
/// Beside the gate that is closed, on the way of its leaf.
const BY_THE_GATE: Vec3 = Vec3::new(-1.4, 0.0, -0.9);

/// The yard with a gate, in the mode.
fn gated(places: Option<&str>, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let gate = "gate:make():move(-2, 0, -1.5):named('gate'),\n}\nfor i";
    let mut yard = YARD.replace("}\nfor i", gate).replace(
        "local shed",
        "local gate = require('./yard_gate.kasset')\nlocal shed",
    );
    if places.is_some() {
        let asking = "version = 1,\nplaced = './yard.placed.toml',\n";
        yard = yard.replace("version = 1,\n", asking);
    }
    let mut files = vec![
        ("yard.kasset", &*yard),
        ("yard_crate.kasset", CRATE),
        ("yard_gate.kasset", GATE),
        ("yard_shed.kasset", SHED),
    ];
    files.extend(places.map(|places| ("yard.placed.toml", places)));
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    bench.resize(1500.0, 1200.0);
    bench.press("enter");
    bench.rests();
    enters(&mut bench);
    (bench, folder)
}

fn met(bench: &Bench) -> Vec<String> {
    of_view(bench, ModelView::met_by_hand)
}

/// Lets time go by until so many things are said: the script of the gate runs alone before the last of them.
#[track_caller]
fn says(bench: &mut Bench, count: usize) -> Vec<String> {
    for _ in 0..100 {
        let met = met(bench);
        if met.len() == count {
            return met;
        }
        thread::sleep(Duration::from_millis(5));
        bench.settle();
    }
    panic!("{count} are to be said: {:?}", met(bench));
}

/// The colour that the picture gives to a piece.
fn colour(bench: &Bench, name: &str) -> Option<Tint> {
    of_view(bench, |view| {
        let model = &view.shown()?.read.as_ref()?.model;
        let part = model.parts.iter().position(|part| part.name == name)?;
        let mesh = &model.meshes[model.parts[part].mesh?];
        let material = mesh.surfaces.first()?.material;
        let looks = view.card()?.worn()?;
        looks.of(PieceKey { part, material }).tint
    })
}

#[gpui_kit::test]
fn a_piece_put_in_another_one_is_said_once_it_is_let_go(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    assert!(met(&bench).is_empty());
    let ends = [LID, LID + IN_THE_SHED - SECOND].map(|place| in_window(&bench, place));
    presses_at(&mut bench, ends[0]);
    goes_to(&mut bench, ends[1]);
    bench.settle();
    // Not while it is held.
    assert!(pivot(&bench, "crate_2").distance(IN_THE_SHED) < 0.01);
    assert!(met(&bench).is_empty() && !bench.sees("met"));
    assert_eq!(colour(&bench, "crate_2"), None);
    lets_go(&mut bench, ends[1]);

    let all = met(&bench);
    let [said] = &all[..] else {
        panic!("{all:?}");
    };
    let start = "crate_2 goes through \"yard/shed\" by 2";
    assert!(said.starts_with(start), "{said}");
    assert_eq!(
        bench.label("met"),
        format!("{said}. It stays where it was put.")
    );
    assert_eq!(colour(&bench, "crate_2"), Some(RED));
    assert_eq!(colour(&bench, "crate_3"), None);
    // Nothing is refused, and there is no movement to see.
    assert!(pivot(&bench, "crate_2").distance(IN_THE_SHED) < 0.01);
    assert!(unsaved(&bench, &folder).is_some() && !bench.sees("met-see"));

    // It goes when the piece is mended, and a key is a gesture too.
    bench.press("ctrl-z");
    assert!(met(&bench).is_empty() && !bench.sees("met"));
    assert_eq!(colour(&bench, "crate_2"), None);
    bench.press("pageup");
    let over = "crate_2 touches nothing: 100 mm over \"yard/slab\"";
    assert_eq!(met(&bench), [over]);
    let how = "Drag it, and it rests on what is under it.";
    assert_eq!(bench.label("met"), format!("{over}. {how}"));
    assert_eq!(colour(&bench, "crate_2"), Some(AMBER));

    // Out of the mode, nothing is said. What is there when it is entered is.
    bench.press("g");
    assert!(!bench.sees("met"));
    assert_eq!(colour(&bench, "crate_2"), None);
    bench.press("g");
    assert_eq!(met(&bench), [over]);
}

#[gpui_kit::test]
fn what_the_window_says_is_what_the_check_says(cx: &mut TestAppContext) {
    let places = "\
version = 1

[[placed]]
key = \"yard/crate_1\"
at = [-1.4, 0, -0.9]

[[placed]]
key = \"yard/crate_2\"
at = [3, 0, -0.6]
turn = 10

[[placed]]
key = \"yard/crate_3\"
at = [0.5, 0.3, 1]

[[placed]]
key = \"yard/crate_4\"
at = [2, 0.3, 1]
meant = [\"air\"]
";
    let (mut bench, folder) = gated(Some(places), cx);
    let checked = || {
        let script = Script::named(&folder.join("yard.kasset"), None).unwrap();
        let (none, mut variants) = (ModelLimits::default(), OfFolder::default());
        let tried = tries::check(&script, &none, &mut variants, tries::LONGEST).unwrap();
        let met = tried.findings.into_iter().filter(|it| it.meeting.is_some());
        met.map(|it| it.what).collect::<Vec<_>>()
    };
    let said = says(&mut bench, 3);
    assert_eq!(said, checked());
    for (said, what) in said.iter().zip([
        "crate_1 is in the way of \"yard/gate/leaf\", from ",
        "crate_2 goes through \"yard/shed\" by ",
        "crate_3 touches nothing: 300 mm over \"yard/slab\"",
    ]) {
        assert!(said.starts_with(what), "{said}");
    }
    // The worst is on the line, with how many there are.
    let label = bench.label("met");
    let line = format!("{}. It stays where it was put. 2 more to know.", said[1]);
    assert_eq!(label, line);

    // And so once a hand changed something: a crate that is lowered, then turned.
    let lid = in_window(&bench, pivot(&bench, "crate_3") + Vec3::Y * 0.8);
    presses_at(&mut bench, lid);
    lets_go(&mut bench, lid);
    for key in ["pagedown", "r", "ctrl-s"] {
        bench.press(key);
    }
    let said = says(&mut bench, 3);
    assert!(said[2].contains("200 mm over"), "{said:?}");
    assert_eq!(said, checked());
}

#[gpui_kit::test]
fn a_piece_in_the_way_of_a_door_shows_the_moment(cx: &mut TestAppContext) {
    let (mut bench, _) = gated(None, cx);
    drags_second(&mut bench, BY_THE_GATE);
    let said = says(&mut bench, 1);
    assert!(said[0].starts_with("crate_2 is in the way of \"yard/gate/leaf\", from 0."));
    let how = "The movement is one that yard_gate.kasset declares.";
    assert_eq!(bench.label("met"), format!("{}. {how}", said[0]));
    assert_eq!(colour(&bench, "crate_2"), Some(AMBER));
    let there = shown_at(&bench, "crate_2");
    let closed = shown_at(&bench, "leaf");
    assert!(there.1 && !closed.1);

    // It opens up to there and stays, with the crate where the hand put it.
    bench.click("met-see");
    let (open, is_moved) = shown_at(&bench, "leaf");
    let turn = open.x_axis.truncate().angle_between(Vec3::X).to_degrees();
    assert!(is_moved && turn > 1.0 && turn < 60.0, "{turn}");
    assert_eq!(shown_at(&bench, "crate_2"), there);
    bench.settle();
    assert_eq!(shown_at(&bench, "leaf").0, open);

    // Escape closes it, and the mode stays.
    bench.press("escape");
    assert_eq!(shown_at(&bench, "leaf"), closed);
    assert_eq!(shown_at(&bench, "crate_2"), there);
    assert_eq!(met(&bench), said);
    // So does a gesture.
    bench.click("met-see");
    assert!(shown_at(&bench, "leaf").1);
    bench.press("alt-pageup");
    assert_eq!(shown_at(&bench, "leaf"), closed);
}

#[gpui_kit::test]
fn it_is_right_so_is_written_and_no_longer_said(cx: &mut TestAppContext) {
    let (mut bench, folder) = gated(None, cx);
    drags_second(&mut bench, BY_THE_GATE);
    bench.press("pageup");
    let both = says(&mut bench, 2);
    let hanging = "crate_2 touches nothing: 100 mm over \"yard/slab\"";
    assert!(both.iter().any(|said| said == hanging), "{both:?}");
    assert!(bench.label("met").ends_with(" 1 more to know."));
    let before = unsaved(&bench, &folder).unwrap();
    assert!(!before.contains("meant"));

    // For that thing, and not for the other one.
    bench.click("met-right");
    assert_eq!(met(&bench), [hanging]);
    let text = unsaved(&bench, &folder).unwrap();
    assert!(text.contains("meant = [\"yard/gate/leaf\"]\n"), "{text}");
    assert_eq!(bench.label("places-unsaved"), "Not saved, 1 piece");
    // It is one step of the history.
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), Some(before));
    assert_eq!(says(&mut bench, 2), both);
    bench.press("ctrl-shift-z");
    assert_eq!(unsaved(&bench, &folder), Some(text));
    assert_eq!(met(&bench), [hanging]);

    bench.click("met-right");
    let text = unsaved(&bench, &folder).unwrap();
    assert!(text.contains("\"yard/gate/leaf\", \"air\"]"), "{text}");
    assert!(met(&bench).is_empty() && !bench.sees("met"));
    assert_eq!(colour(&bench, "crate_2"), None);
}

#[gpui_kit::test]
fn a_piece_taken_again_stops_what_was_looked_at(cx: &mut TestAppContext) {
    let (mut bench, _) = placing(cx);
    let is_looked_at = |bench: &Bench| of_view(bench, ModelView::is_looking_at_pieces);
    let ends = [LID, LID + IN_THE_SHED - SECOND].map(|place| in_window(&bench, place));
    presses_at(&mut bench, ends[0]);
    goes_to(&mut bench, ends[1]);
    // No time goes by.
    (bench.cx).simulate_mouse_up(ends[1], MouseButton::Left, Modifiers::none());
    bench.cx.run_until_parked();
    assert!(is_looked_at(&bench));
    presses_at(&mut bench, ends[1]);
    assert!(!is_looked_at(&bench));
    // Whatever the time that it is held.
    bench.settle();
    assert!(!is_looked_at(&bench) && met(&bench).is_empty());
    // It is looked at once it is let go of, even where it was.
    lets_go(&mut bench, ends[1]);
    assert_eq!(met(&bench).len(), 1);
    assert!(!is_looked_at(&bench));
}
