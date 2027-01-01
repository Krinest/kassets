//! What the pieces that a hand placed meet, said once it let go: the line over the picture, the colour of the
//! piece, the moment of a door, and what is right so.

use kassets_core::FindingKind;
use kassets_core::changes::Tint;
use kassets_core::glam::Vec2;
use kassets_core::limits::ModelLimits;
use kassets_render::{Noting, PieceKey};

use super::more::{drags_low, leads, piles, placing_in};
use super::several::picks_all;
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

/// A quarter of the crate would be in the shed there.
const IN_THE_SHED: Vec3 = Vec3::new(3.0, 0.0, -0.6);
/// Where it stands once it is dragged there: against the door, which is 45 mm before the walls.
const AGAINST_THE_SHED: Vec3 = Vec3::new(3.0, 0.0, -0.355);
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

/// Drags the second crate by its lid beside the gate. Seen from the three quarters, its middle is then just over the lid
/// of crate_3, which is nearer to the eye, and it rests there: the camera turns toward the front first. With Alt, as
/// the middle of the whole gate is 5 cm aside, and it would line up with it.
#[track_caller]
fn drags_by_the_gate(bench: &mut Bench) {
    for _ in 0..2 {
        bench.press("left");
    }
    let ends = [LID, LID + BY_THE_GATE - SECOND].map(|place| in_window(bench, place));
    leads(bench, ends[0], ends[1], Modifiers::alt());
    (bench.cx).simulate_mouse_up(ends[1], MouseButton::Left, Modifiers::alt());
    bench.cx.run_until_parked();
    bench.settle();
    let found = pivot(bench, "crate_2");
    let yaw = (bench.library).read_with(&bench.cx, |library, cx| {
        let view = library.view.read(cx);
        view.pose.seen(cx.background_executor().now()).0.yaw
    });
    let is_there = found.distance(BY_THE_GATE) < 0.01;
    assert!(is_there, "crate_2 is at {found}, seen from {yaw} degrees");
}

/// Drags the second crate against the shed, then turns it: its corners go into it.
fn puts_in_the_shed(bench: &mut Bench) {
    drags_second(bench, IN_THE_SHED);
    bench.press("r");
}

fn met(bench: &Bench) -> Vec<String> {
    of_view(bench, ModelView::met_by_hand)
}

/// Lets time go by until all is looked at, with the movements of the gate, whose script runs alone: so many
/// things are then said.
#[track_caller]
fn says(bench: &mut Bench, count: usize) -> Vec<String> {
    let start = Instant::now();
    while !of_view(bench, ModelView::is_met_known) {
        let took = start.elapsed();
        assert!(took < Duration::from_secs(60), "{:?}", met(bench));
        thread::sleep(Duration::from_millis(5));
        bench.library.update(&mut bench.cx, Library::woken);
        bench.settle();
    }
    let met = met(bench);
    assert_eq!(met.len(), count, "{met:?}");
    met
}

/// What `ka validate` says of the pieces of the yard, as the disk has it.
fn checked(folder: &Path) -> Vec<String> {
    let script = Script::named(&folder.join("yard.kasset"), None).unwrap();
    let (none, mut variants) = (ModelLimits::default(), OfFolder::default());
    let tried = tries::check(&script, &none, None, &mut variants, tries::LONGEST).unwrap();
    let met = tried.findings.into_iter();
    let met = met.filter(|it| it.meeting.is_some() || it.kind == FindingKind::NotTried);
    met.map(|it| it.what).collect()
}

/// Another model is read, and nothing of it is looked at yet: no time of the window goes by.
fn reads(bench: &mut Bench, file: &Path, text: &str) {
    let before = reading(bench);
    bench.save(file, text);
    bench.wait("the run", |bench| reading(bench) != before);
}

/// A click on the lid of a crate.
fn chooses(bench: &mut Bench, name: &str) {
    let lid = in_window(bench, pivot(bench, name) + Vec3::Y * 0.8);
    presses_at(bench, lid);
    lets_go(bench, lid);
}

/// Goes from a control to the next by the keyboard, until this one has it.
#[track_caller]
pub(in super::super) fn tabs_to(bench: &mut Bench, id: &str) {
    let is_there = (0..200).any(|_| {
        bench.tap("tab");
        let id = SharedString::from(id.to_owned());
        bench.cx.update(|window, _| {
            let found = window.try_find(id);
            found.is_some_and(|it| it.try_focused() == Ok(Some(true)))
        })
    });
    let name = SharedString::from(id.to_owned());
    let focus = bench.cx.update(|window, _| {
        let found = window.try_find(name);
        found.map(|it| format!("{:?}", it.try_focused()))
    });
    assert!(is_there, "Tab never goes to {id}, whose focus is {focus:?}");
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
    assert!(pivot(&bench, "crate_2").distance(AGAINST_THE_SHED) < 0.01);
    assert!(met(&bench).is_empty() && !bench.sees("met"));
    assert_eq!(colour(&bench, "crate_2"), None);
    lets_go(&mut bench, ends[1]);
    // Against the shed, it goes through nothing. Turned there, its corners go into it.
    says(&mut bench, 0);
    bench.press("r");

    let all = met(&bench);
    let [said] = &all[..] else {
        panic!("{all:?}");
    };
    let start = "crate_2 goes through \"yard/shed\" by ";
    assert!(said.starts_with(start), "{said}");
    assert_eq!(
        bench.label("met"),
        format!("{said}. It stays where it was put.")
    );
    assert_eq!(colour(&bench, "crate_2"), Some(RED));
    assert_eq!(colour(&bench, "crate_3"), None);
    // Nothing is refused, and there is no movement to see.
    assert!(pivot(&bench, "crate_2").distance(AGAINST_THE_SHED) < 0.01);
    assert!(unsaved(&bench, &folder).is_some() && !bench.sees("met-see"));

    // It goes when the piece is mended, and a key is a gesture too.
    bench.press("ctrl-z");
    assert!(met(&bench).is_empty() && !bench.sees("met"));
    assert_eq!(colour(&bench, "crate_2"), None);
    // Raised against the door, it would touch it still.
    bench.press("ctrl-z");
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
fn a_crate_dragged_to_a_wall_stands_against_it(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    drags_second(&mut bench, IN_THE_SHED);
    let text = unsaved(&bench, &folder).expect("it moved");
    assert_near(only_place(&text).0, AGAINST_THE_SHED);
    says(&mut bench, 0);
}

#[gpui_kit::test]
fn a_piece_that_is_let_go_on_the_ground_touches_it(cx: &mut TestAppContext) {
    let slab = "ka.part('slab', { ka.box(10, 0.1, 6):move(0, -0.05, 0) }),\n";
    let yard = YARD.replace(slab, "");
    assert_ne!(yard, YARD);
    let files = [
        ("yard.kasset", &*yard),
        ("yard_crate.kasset", CRATE),
        ("yard_shed.kasset", SHED),
    ];
    let (mut bench, folder) = placing_in(&files, cx);
    let there = Vec3::new(-1.0, 0.0, 2.6);
    drags_second(&mut bench, there);
    assert_near(only_place(&unsaved(&bench, &folder).unwrap()).0, there);
    says(&mut bench, 0);
    bench.press("pageup");
    says(&mut bench, 1);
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
    let said = says(&mut bench, 3);
    assert_eq!(said, checked(&folder));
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
    chooses(&mut bench, "crate_3");
    for key in ["pagedown", "r", "ctrl-s"] {
        bench.press(key);
    }
    let said = says(&mut bench, 3);
    assert!(said[2].contains("200 mm over"), "{said:?}");
    assert_eq!(said, checked(&folder));
    // The run that follows changes nothing of it.
    runs_again(&mut bench, &folder.join("yard.placed.toml"));
    assert_eq!(says(&mut bench, 3), said);
}

#[gpui_kit::test]
fn what_the_script_does_already_is_not_said_in_the_window_either(cx: &mut TestAppContext) {
    // Three crates sunk by 10 mm, and one over nothing.
    let yard = "\
local crate = require('./yard_crate.kasset')
return ka.model({
version = 1,
placed = './yard.placed.toml',
make = function()
return ka.part('yard', {
ka.part('slab', { ka.box(10, 0.1, 6):move(0, -0.05, 0) }),
crate:make():move(-2.5, -0.01, 1):named('crate_1'),
crate:make():move(-1, -0.01, 1):named('crate_2'),
crate:make():move(0.5, -0.01, 1):named('crate_3'),
crate:make():move(2, 0.5, 1):named('crate_4'),
})
end,
})
";
    let places = "\
version = 1

[[placed]]
key = \"yard/crate_1\"
turn = 0

[[placed]]
key = \"yard/crate_2\"
at = [-1, -0.01, 0.5]
turn = 20

[[placed]]
key = \"yard/crate_4\"
turn = 10
";
    let files = [
        ("yard.kasset", yard),
        ("yard_crate.kasset", CRATE),
        ("yard.placed.toml", places),
    ];
    let (mut bench, folder) = placing_in(&files, cx);
    says(&mut bench, 0);
    assert!(checked(&folder).is_empty());
    // A hand moves one that had no table when the model was made, and another one that had.
    for (name, count) in [("crate_3", 1), ("crate_1", 2)] {
        picks_all(&mut bench, &[&format!("yard/{name}")]);
        bench.press("pageup");
        let said = says(&mut bench, count);
        let what = format!("{name} touches nothing: 90 mm over \"yard/slab\"");
        assert!(said.contains(&what), "{said:?}");
    }
    bench.press("ctrl-s");
    let said = says(&mut bench, 2);
    assert_eq!(said, checked(&folder));
}

#[gpui_kit::test]
fn a_piece_whose_settings_are_kept_is_not_told_what_its_script_does_in_the_window(
    cx: &mut TestAppContext,
) {
    // The script puts the posts of the door in the walls on each side of it.
    let door = "\
return ka.model({ version = 1, settings = { ka.switch('leaf', true), ka.length('lift', 0, { min = 0, max = 2 }) }, make = function(s)
local t = { ka.part('frame', { ka.box(0.4, 2.2, 0.4):move(-1.3, 1.1, 0), ka.box(0.4, 2.2, 0.4):move(1.3, 1.1, 0) }) }
if s.leaf then table.insert(t, ka.part('leaf', { ka.box(2, 2, 0.05):move(0, 1 + s.lift, 0) })) end
return ka.part('door', t)
end })
";
    let yard = "\
local door = require('./yard_door.kasset')
return ka.model({ version = 1, placed = './yard.placed.toml', make = function()
local wall = ka.part('wall', { ka.box(3, 3, 0.4):move(-2.7, 1.5, 0), ka.box(3, 3, 0.4):move(2.7, 1.5, 0) })
return ka.part('yard', { wall, door:make({ leaf = false }):named('door_1') })
end })
";
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/door_1\"\nsettings = { lift = 1 }\n";
    let files = [
        ("yard.kasset", yard),
        ("yard_door.kasset", door),
        ("yard.placed.toml", places),
    ];
    let (mut bench, folder) = placing_in(&files, cx);
    says(&mut bench, 0);
    assert!(checked(&folder).is_empty());
}

#[gpui_kit::test]
fn a_piece_in_the_way_of_a_door_shows_the_moment(cx: &mut TestAppContext) {
    let (mut bench, _) = gated(None, cx);
    drags_by_the_gate(&mut bench);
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
    assert_eq!(bench.label("met-see"), "Back at rest");

    // Escape closes it, and the mode stays.
    bench.press("escape");
    assert_eq!(shown_at(&bench, "leaf"), closed);
    assert_eq!(bench.label("met-see"), "See it");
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
    drags_by_the_gate(&mut bench);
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
    // It is looked at once it is let go of, even where it was: against the shed, it goes through nothing.
    lets_go(&mut bench, ends[1]);
    says(&mut bench, 0);
    assert!(!is_looked_at(&bench));
}

#[gpui_kit::test]
fn a_run_that_gives_fewer_parts_takes_away_what_was_said(cx: &mut TestAppContext) {
    // The gate comes after the crates: its number is another one when there are fewer.
    let yard = "\
local crate = require('./yard_crate.kasset')
local gate = require('./yard_gate.kasset')
return ka.model({
version = 1,
placed = './yard.placed.toml',
make = function()
local things = { ka.part('slab', { ka.box(10, 0.1, 6):move(0, -0.05, 0) }) }
for i = 1, 4 do
table.insert(things, crate:make():move(i * 1.5 - 4, 0, 1):named('crate_' .. i))
end
table.insert(things, gate:make():move(-2, 0, -1.5):named('gate'))
return ka.part('yard', things)
end,
})
";
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/crate_1\"\nat = [-1.4, 0, -0.9]\n";
    let files = [
        ("yard.kasset", yard),
        ("yard_crate.kasset", CRATE),
        ("yard_gate.kasset", GATE),
        ("yard.placed.toml", places),
    ];
    let (mut bench, folder) = placing_in(&files, cx);
    let said = says(&mut bench, 1);
    assert!(said[0].starts_with("crate_1 is in the way of \"yard/gate/leaf\", from "));

    let fewer = yard.replace("i = 1, 4", "i = 1, 1");
    reads(&mut bench, &folder.join("yard.kasset"), &fewer);
    assert!(met(&bench).is_empty());
    assert_eq!(says(&mut bench, 1), said);
    let how = "The movement is one that yard_gate.kasset declares.";
    assert_eq!(bench.label("met"), format!("{}. {how}", said[0]));
}

#[gpui_kit::test]
fn what_was_found_in_the_model_before_is_not_said_of_the_new_one(cx: &mut TestAppContext) {
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/crate_2\"\nat = [3, 0, -0.6]\n";
    let (mut bench, folder) = yard_with(Some(places), cx);
    enters(&mut bench);
    let said = says(&mut bench, 1);
    assert!(said[0].starts_with("crate_2 goes through \"yard/shed\""));
    // The shed goes back by 0.7 m, and the crate stays.
    let script = folder.join("yard.kasset");
    let text = fs::read_to_string(&script).unwrap();
    let text = text.replace("move(3, 0, -1.5)", "move(3, 0, -2.2)");
    reads(&mut bench, &script, &text);
    assert!(met(&bench).is_empty());
    says(&mut bench, 0);
    assert!(!bench.sees("met"));
    assert_eq!(colour(&bench, "crate_2"), None);
}

#[gpui_kit::test]
fn a_gate_that_is_taken_away_is_not_said_any_more(cx: &mut TestAppContext) {
    // Its shape itself turns, which no movement may do: it is not looked at.
    let gate = "\
return ka.model({ version = 1,
settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
make = function(s)
return ka.part('gate', { ka.box(1.2, 1, 0.1):turn('y', -s.open):move(0, 0.5, 0) })
end })
";
    let yard = YARD.replace(
        "}\nfor i",
        "gate:make():move(-3, 0, 2.6):named('gate_1'),\n\
         gate:make():move(1, 0, 2.6):named('gate_2'),\n}\nfor i",
    );
    let yard = yard.replace(
        "local shed",
        "local gate = require('./yard_gate.kasset')\nlocal shed",
    );
    let yard = yard.replace(
        "version = 1,\n",
        "version = 1,\nplaced = './yard.placed.toml',\n",
    );
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/crate_3\"\nat = [0.5, 0.3, 1]\n";
    let files = [
        ("yard.kasset", &*yard),
        ("yard_crate.kasset", CRATE),
        ("yard_gate.kasset", gate),
        ("yard_shed.kasset", SHED),
        ("yard.placed.toml", places),
    ];
    let (mut bench, folder) = placing_in(&files, cx);
    let said = says(&mut bench, 2);
    assert!(said[0].starts_with("the movements of \"yard/gate_1\" are not looked at: "));
    assert_eq!(said, checked(&folder));

    // By its top. The other one is then the first that is there, as for a run.
    let top = in_window(&bench, Vec3::new(-3.0, 1.0, 2.6));
    presses_at(&mut bench, top);
    lets_go(&mut bench, top);
    bench.press("delete");
    let said = says(&mut bench, 2);
    assert!(said[0].starts_with("the movements of \"yard/gate_2\" are not looked at: "));
    bench.press("ctrl-s");
    assert_eq!(said, checked(&folder));
}

#[gpui_kit::test]
fn a_hand_on_a_setting_looks_at_no_piece(cx: &mut TestAppContext) {
    let yard = "\
local crate = require('./yard_crate.kasset')
local gate = require('./yard_gate.kasset')
return ka.model({
version = 1,
placed = './yard.placed.toml',
settings = { ka.length('far', 0, { min = 0, max = 1 }) },
make = function(s)
return ka.part('yard', {
ka.part('slab', { ka.box(10, 0.1, 6):move(0, -0.05, 0) }),
crate:make():move(3 + s.far, 0, 1):named('crate_1'),
crate:make():named('crate_2'),
gate:make():move(-2, 0, -1.5):named('gate'),
})
end,
})
";
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/crate_2\"\nat = [-1.4, 0, -0.9]\n";
    let files = [
        ("yard.kasset", yard),
        ("yard_crate.kasset", CRATE),
        ("yard_gate.kasset", GATE),
        ("yard.placed.toml", places),
    ];
    let (mut bench, _) = placing_in(&files, cx);
    let said = says(&mut bench, 1);
    if !bench.sees("setting-far-track") {
        bench.press("p");
    }
    let before = reading(&bench);
    bench.takes("far", 0.2);
    for share in [0.5, 0.8] {
        bench.moves("far", share);
        bench.rests();
        assert_ne!(reading(&bench), before);
        let asked = of_view(&bench, |view| {
            (view.is_looking_at_pieces(), view.has_asked_for_moves())
        });
        assert_eq!(asked, (false, false));
        // Nor do the scripts that ran for the model before go on.
        assert!(!of_view(&bench, ModelView::has_moves_of_before));
        // Nor is what was found before said of it.
        assert!(met(&bench).is_empty());
    }
    bench.lets_go("far", 0.8);
    bench.rests();
    assert_eq!(says(&mut bench, 1), said);
}

#[gpui_kit::test]
fn the_way_of_a_door_is_drawn_while_the_line_speaks_of_it(cx: &mut TestAppContext) {
    let (mut bench, _) = gated(None, cx);
    let covers =
        |bench: &Bench, x: f32, z: f32| of_view(bench, |view| view.sweeps_over(Vec2::new(x, z)));
    assert_eq!(covers(&bench, -1.4, -0.9), None);
    drags_by_the_gate(&mut bench);
    says(&mut bench, 1);
    bench.settle();
    // From the leaf that is closed, along X, to the one that is open, along Z, by where the crate is. Not past
    // its end, nor behind it.
    for (x, z, is_covered) in [
        (-0.9, -1.5, true),
        (-1.4, -0.9, true),
        (-2.0, -0.4, true),
        (-0.9, -0.4, false),
        (-2.5, -1.5, false),
    ] {
        assert_eq!(covers(&bench, x, z), Some(is_covered), "{x}, {z}");
    }
    // What goes through a shed is on the way of nothing.
    bench.press("ctrl-z");
    says(&mut bench, 0);
    bench.settle();
    assert_eq!(covers(&bench, -1.4, -0.9), None);
    puts_in_the_shed(&mut bench);
    says(&mut bench, 1);
    assert_eq!(covers(&bench, -1.4, -0.9), None);
}

#[gpui_kit::test]
fn a_run_that_fails_leaves_what_was_found(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    puts_in_the_shed(&mut bench);
    let said = says(&mut bench, 1);
    let before = reading(&bench);
    chooses(&mut bench, "crate_3");
    // One more crate asks for a run, and its script is not understood any more.
    fs::write(folder.join("yard_crate.kasset"), "return ka.nothing(").unwrap();
    bench.press("ctrl-d");
    bench.wait("the error", |bench| {
        of_view(bench, |view| view.wrong().is_some())
    });
    bench.settle();
    let text = unsaved(&bench, &folder).unwrap();
    assert!(text.contains("model = "), "{text}");
    assert_eq!(reading(&bench), before);
    assert_eq!(met(&bench), said);
    assert_eq!(colour(&bench, "crate_2"), Some(RED));
}

#[gpui_kit::test]
fn what_is_meant_for_nothing_is_not_on_the_line(cx: &mut TestAppContext) {
    let (mut bench, folder) = gated(None, cx);
    drags_by_the_gate(&mut bench);
    says(&mut bench, 1);
    bench.click("met-right");
    let far = Vec3::new(-1.3, 0.0, 2.3);
    let ends = [BY_THE_GATE, far].map(|place| in_window(&bench, place + Vec3::Y * 0.8));
    drags(&mut bench, ends[0], ends[1]);
    says(&mut bench, 0);
    assert!(!bench.sees("met"));
    // The word stays in the text, where the check says it.
    let text = unsaved(&bench, &folder).unwrap();
    assert!(text.contains("meant = [\"yard/gate/leaf\"]\n"), "{text}");
}

#[gpui_kit::test]
fn two_fast_clicks_make_one_thing_right(cx: &mut TestAppContext) {
    let (mut bench, folder) = gated(None, cx);
    drags_by_the_gate(&mut bench);
    bench.press("pageup");
    says(&mut bench, 2);
    let right = bench.bounds("met-right");
    bench.double_clicks(right.center());
    bench.settle();
    // Whatever is under the second one then: the next line has no `See it`, and its own button is a row higher.
    let text = unsaved(&bench, &folder).unwrap();
    assert!(text.contains("meant = [\"yard/gate/leaf\"]\n"), "{text}");
    says(&mut bench, 1);
}

#[gpui_kit::test]
fn the_buttons_leave_room_to_the_words(cx: &mut TestAppContext) {
    let (mut bench, _) = gated(None, cx);
    drags_by_the_gate(&mut bench);
    says(&mut bench, 1);
    bench.resize(260.0, 900.0);
    let card = bench.bounds("met");
    assert!(card.size.width < px(300.0), "{card:?}");
    let words = bench.bounds("met-words");
    assert!(words.size.width >= px(149.0), "{words:?}");
    for id in ["met-words", "met-see", "met-right"] {
        let own = bench.bounds(id);
        let is_across = own.left() >= card.left() && own.right() <= card.right();
        let is_down = own.top() >= card.top() && own.bottom() <= card.bottom();
        assert!(is_across && is_down, "{id}: {own:?} in {card:?}");
    }
}

#[gpui_kit::test]
fn the_messages_over_the_picture_are_one_under_the_other(cx: &mut TestAppContext) {
    let (mut bench, folder) = gated(Some("version = 1\n"), cx);
    drags_by_the_gate(&mut bench);
    says(&mut bench, 1);
    // The slab is chosen in the list, and a key does not move it: that is said in two lines.
    picks_all(&mut bench, &["yard/slab"]);
    bench.press("right");
    let [told, line] = ["place-told", "met"].map(|id| bench.bounds(id));
    assert!(told.bottom() <= line.top(), "{told:?} over {line:?}");
    // What another tool wrote is asked at the left, over both.
    let other = "version = 1\n\n[[placed]]\nkey = \"yard/crate_2\"\nat = [2, 0, 2]\n";
    bench.save(&folder.join("yard.placed.toml"), other);
    bench.rests();
    says(&mut bench, 1);
    let [asked, line] = ["places-moved", "met"].map(|id| bench.bounds(id));
    assert!(asked.bottom() <= line.top(), "{asked:?} over {line:?}");
}

#[gpui_kit::test]
fn movements_that_cannot_be_asked_for_are_said(cx: &mut TestAppContext) {
    let (mut bench, folder) = gated(None, cx);
    // Nobody told the window yet.
    fs::remove_file(folder.join("yard.kasset")).unwrap();
    drags_second(&mut bench, Vec3::new(-1.3, 0.0, 2.3));
    let said = says(&mut bench, 1);
    let start = "the movements of the models that are placed are not looked at: ";
    assert!(said[0].starts_with(start), "{said:?}");
    assert_eq!(bench.label("met"), said[0]);
}

#[gpui_kit::test]
fn nothing_is_said_while_a_movement_is_played(cx: &mut TestAppContext) {
    let yard = "\
local crate = require('./yard_crate.kasset')
local shed = require('./yard_shed.kasset')
return ka.model({
version = 1,
placed = './yard.placed.toml',
settings = { ka.length('open', 0, { min = 0, max = 1 }) },
motions = { ka.motion('open', 'open', 0, 1, { seconds = 5 }) },
make = function(s)
return ka.part('yard', {
ka.part('slab', { ka.box(10, 0.1, 6):move(0, -0.05, 0) }),
crate:make():move(-3 + s.open, 0, 1):named('crate_1'),
crate:make():named('crate_2'),
shed:make():move(3, 0, -1.5):named('shed'),
})
end,
})
";
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/crate_2\"\nat = [3, 0, -0.6]\n";
    let files = [
        ("yard.kasset", yard),
        ("yard_crate.kasset", CRATE),
        ("yard_shed.kasset", SHED),
        ("yard.placed.toml", places),
    ];
    let (mut bench, _) = placing_in(&files, cx);
    let said = says(&mut bench, 1);
    assert_eq!(colour(&bench, "crate_2"), Some(RED));
    if !bench.sees("motion-open-play") {
        bench.press("p");
    }
    bench.presses("motion-open-play");
    bench.pass(100);
    assert!(of_view(&bench, |view| view.moved_by().is_some()));
    assert!(met(&bench).is_empty());
    assert_eq!(colour(&bench, "crate_2"), None);
    // It stops, and the pieces are where the hand has them.
    bench.presses("motion-open-play");
    bench.settle();
    assert_eq!(says(&mut bench, 1), said);
    assert_eq!(colour(&bench, "crate_2"), Some(RED));
}

#[gpui_kit::test]
fn a_leaf_that_is_open_is_taken_where_it_is_seen(cx: &mut TestAppContext) {
    let (mut bench, folder) = gated(None, cx);
    drags_by_the_gate(&mut bench);
    says(&mut bench, 1);
    bench.click("met-see");
    let (leaf, is_moved) = shown_at(&bench, "leaf");
    assert!(is_moved);
    // Where its end was, there is nothing of it any more.
    let was = in_window(&bench, Vec3::new(-0.9, 1.1, -1.5));
    presses_at(&mut bench, was);
    lets_go(&mut bench, was);
    assert_eq!(shown_at(&bench, "leaf"), (leaf, true));
    // By its top, near its end.
    let top = in_window(&bench, leaf.transform_point3(Vec3::new(1.1, 1.1, 0.0)));
    presses_at(&mut bench, top);
    lets_go(&mut bench, top);
    bench.press("delete");
    let text = unsaved(&bench, &folder).unwrap();
    assert!(text.contains("key = \"yard/gate\"\n"), "{text}");
}

#[gpui_kit::test]
fn the_line_is_about_the_piece_that_is_chosen(cx: &mut TestAppContext) {
    let places = "\
version = 1

[[placed]]
key = \"yard/crate_2\"
at = [3, 0, -0.6]

[[placed]]
key = \"yard/crate_3\"
at = [0.5, 0.3, 1]
";
    let (mut bench, _) = yard_with(Some(places), cx);
    enters(&mut bench);
    says(&mut bench, 2);
    // The worst, as long as nothing is chosen.
    let label = bench.label("met");
    assert!(label.starts_with("crate_2 goes through "), "{label}");
    chooses(&mut bench, "crate_3");
    let label = bench.label("met");
    assert!(label.starts_with("crate_3 touches nothing: "), "{label}");
    assert!(label.ends_with(" 1 more to know."), "{label}");
    // Nothing is said of this one.
    chooses(&mut bench, "crate_4");
    let label = bench.label("met");
    assert!(label.starts_with("crate_2 goes through "), "{label}");
}

#[gpui_kit::test]
fn the_buttons_of_the_line_are_reached_by_the_keyboard(cx: &mut TestAppContext) {
    let (mut bench, folder) = gated(None, cx);
    drags_by_the_gate(&mut bench);
    says(&mut bench, 1);
    tabs_to(&mut bench, "met-see");
    bench.press("enter");
    assert!(shown_at(&bench, "leaf").1);
    tabs_to(&mut bench, "met-right");
    bench.press("enter");
    let text = unsaved(&bench, &folder).unwrap();
    assert!(text.contains("meant = [\"yard/gate/leaf\"]\n"), "{text}");
    says(&mut bench, 0);
}

#[gpui_kit::test]
fn a_pile_that_is_turned_into_a_crate_is_said_once(cx: &mut TestAppContext) {
    let (mut bench, _) = piles(cx);
    // The lowest one stands against the other, and what stands on it goes with it.
    drags_low(&mut bench, Vec3::X * 2.4, Modifiers::alt());
    says(&mut bench, 0);
    // Turned, its corners go in, and what stands on it is over the lid of the other.
    bench.press("r");
    let said = says(&mut bench, 1);
    assert!(said[0].starts_with("low goes through \"yard/other\" by "));
    assert_eq!(colour(&bench, "low"), Some(RED));
    assert_eq!(colour(&bench, "middle"), None);
}

/// Waits until this movement of the assembly itself is noted, or refused.
fn waits_for(bench: &mut Bench, motion: &str) {
    bench.wait("the movement", |bench| {
        let noting = of_view(bench, |view| view.noting(motion));
        !matches!(noting, Some(Noting::Waits | Noting::Coming))
    });
    bench.settle();
}

#[gpui_kit::test]
fn the_moment_is_seen_though_a_run_failed(cx: &mut TestAppContext) {
    let (mut bench, folder) = gated(None, cx);
    drags_by_the_gate(&mut bench);
    says(&mut bench, 1);
    let closed = shown_at(&bench, "leaf");
    chooses(&mut bench, "crate_3");
    fs::write(folder.join("yard_crate.kasset"), "return ka.nothing(").unwrap();
    bench.press("ctrl-d");
    bench.wait("the error", |bench| {
        of_view(bench, |view| view.wrong().is_some())
    });
    bench.settle();

    bench.click("met-see");
    bench.settle();
    assert!(shown_at(&bench, "leaf").1);
    assert_eq!(bench.label("met-see"), "Back at rest");
    // The places that wait for the script are not tried at each image.
    let before = of_view(&bench, ModelView::tries_to_look);
    for _ in 0..3 {
        (bench.library).update(&mut bench.cx, |library, cx| {
            library.view.update(cx, |_, cx| cx.notify());
        });
        bench.settle();
    }
    assert_eq!(of_view(&bench, ModelView::tries_to_look), before);
    bench.click("met-see");
    assert_eq!(shown_at(&bench, "leaf"), closed);
}

#[gpui_kit::test]
fn the_moment_stays_when_another_movement_is_known(cx: &mut TestAppContext) {
    // The second movement takes all the time that a script has, and the third is noted after it.
    let yard = "\
local crate = require('./yard_crate.kasset')
return ka.model({
version = 1,
placed = './yard.placed.toml',
settings = {
ka.angle('open', 0, { min = 0, max = 90 }),
ka.length('stuck', 0, { min = 0, max = 1 }),
ka.length('far', 0, { min = 0, max = 1 }),
},
motions = {
ka.motion('open', 'open', 0, 90, { seconds = 1 }),
ka.motion('stuck', 'stuck', 0, 1, { seconds = 1 }),
ka.motion('slide', 'far', 0, 1, { seconds = 1 }),
},
make = function(s)
while s.stuck > 0 do end
local leaf = ka.part('leaf', { ka.box(1.2, 1, 0.06):move(0.6, 0.6, 0) })
return ka.part('yard', {
ka.part('slab', { ka.box(10, 0.1, 6):move(0, -0.05, 0) }),
leaf:turn('y', -s.open):move(-2, 0, -1.5),
crate:make():named('crate_2'),
crate:make():move(2 + s.far, 0, 1):named('crate_3'),
})
end,
})
";
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/crate_2\"\nat = [-1.4, 0, -0.9]\n";
    let files = [
        ("yard.kasset", yard),
        ("yard_crate.kasset", CRATE),
        ("yard.placed.toml", places),
    ];
    let (mut bench, _) = placing_in(&files, cx);
    waits_for(&mut bench, "open");
    assert!(met(&bench)[0].starts_with("crate_2 is in the way of \"yard/leaf\", from "));
    bench.click("met-see");
    let open = shown_at(&bench, "leaf");
    assert!(open.1);
    waits_for(&mut bench, "slide");
    says(&mut bench, 2);
    assert_eq!(shown_at(&bench, "leaf"), open);
    assert_eq!(bench.label("met-see"), "Back at rest");
}

#[gpui_kit::test]
fn a_gate_that_the_line_leaves_is_closed(cx: &mut TestAppContext) {
    let places = "\
version = 1

[[placed]]
key = \"yard/crate_2\"
at = [-1.4, 0, -0.9]

[[placed]]
key = \"yard/crate_3\"
at = [0.5, 0.3, 1]
";
    let (mut bench, _) = gated(Some(places), cx);
    says(&mut bench, 2);
    let closed = shown_at(&bench, "leaf");
    bench.click("met-see");
    assert!(shown_at(&bench, "leaf").1);
    // In the list, which is no gesture on a piece.
    picks_all(&mut bench, &["yard/crate_3"]);
    assert!(bench.label("met").starts_with("crate_3 touches nothing: "));
    assert!(!bench.sees("met-see"));
    assert_eq!(shown_at(&bench, "leaf"), closed);
    // With both, the worst of the two is on the line, and it can be seen.
    picks_all(&mut bench, &["yard/crate_3", "yard/crate_2"]);
    assert!(bench.label("met").starts_with("crate_2 is in the way of "));
    assert_eq!(bench.label("met-see"), "See it");
}

#[gpui_kit::test]
fn two_fast_clicks_open_the_gate_once(cx: &mut TestAppContext) {
    let (mut bench, _) = gated(None, cx);
    drags_by_the_gate(&mut bench);
    says(&mut bench, 1);
    let see = bench.bounds("met-see").center();
    bench.double_clicks(see);
    bench.settle();
    assert!(shown_at(&bench, "leaf").1);
    assert_eq!(bench.label("met-see"), "Back at rest");
}

#[gpui_kit::test]
fn a_movement_of_the_assembly_that_is_refused_is_said(cx: &mut TestAppContext) {
    let yard = "\
local crate = require('./yard_crate.kasset')
return ka.model({
version = 1,
placed = './yard.placed.toml',
settings = { ka.length('wide', 0, { min = 0, max = 1 }) },
motions = { ka.motion('grow', 'wide', 0, 1, { seconds = 1 }) },
make = function(s)
return ka.part('yard', {
ka.part('slab', { ka.box(10 + s.wide, 0.1, 6):move(0, -0.05, 0) }),
crate:make():named('crate_1'),
})
end,
})
";
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/crate_1\"\nat = [0, 0, 1]\n";
    let files = [
        ("yard.kasset", yard),
        ("yard_crate.kasset", CRATE),
        ("yard.placed.toml", places),
    ];
    let (mut bench, _) = placing_in(&files, cx);
    waits_for(&mut bench, "grow");
    let said = says(&mut bench, 1);
    let Some(Noting::Refused(why)) = of_view(&bench, |view| view.noting("grow")) else {
        panic!("a movement that changes a shape is noted");
    };
    assert_eq!(said, [format!("the movement grow is not looked at: {why}")]);
    assert_eq!(bench.label("met"), said[0]);
    assert_eq!(colour(&bench, "crate_1"), None);
}

#[gpui_kit::test]
fn a_piece_that_leaves_a_movement_is_said_once_it_is_let_go(cx: &mut TestAppContext) {
    let yard = "\
local crate = require('./yard_crate.kasset')
return ka.model({
version = 1,
placed = './yard.placed.toml',
settings = { ka.length('roll', 0, { min = 0, max = 4 }) },
motions = { ka.motion('push', 'roll', 0, 4, { seconds = 1 }) },
make = function(s)
local things = { ka.part('slab', { ka.box(10, 0.1, 6):move(0, -0.05, 0) }) }
for i = 1, 2 do
table.insert(things, crate:make():move(s.roll - 3, 0, 3 * i - 4.5):named('crate_' .. i))
end
return ka.part('yard', things)
end,
})
";
    let files = [
        ("yard.kasset", yard),
        ("yard_crate.kasset", CRATE),
        ("yard.placed.toml", "version = 1\n"),
    ];
    let (mut bench, folder) = placing_in(&files, cx);
    waits_for(&mut bench, "push");
    picks_all(&mut bench, &["yard/crate_2"]);
    // One that is only turned still goes with its script.
    bench.press("r");
    says(&mut bench, 0);
    bench.press("right");
    let said = says(&mut bench, 1);
    let what = "crate_2 is placed by hand and does not go along the movement \"push\" any more: the \
                script moves it";
    assert_eq!(said, [what]);
    assert!(!bench.sees("met-see"));
    // The same once the script ran with that place.
    bench.press("ctrl-s");
    bench.rests();
    waits_for(&mut bench, "push");
    assert_eq!(says(&mut bench, 1), said);
    assert!(checked(&folder)[0].starts_with(what));
    bench.click("met-right");
    says(&mut bench, 0);
    let text = unsaved(&bench, &folder).expect("the word is not saved");
    assert!(text.contains("meant = [\"push\"]"), "{text}");
}

#[gpui_kit::test]
fn movements_that_are_awaited_are_said_after_a_second(cx: &mut TestAppContext) {
    // Each of them takes all the time that a script has.
    let yard = "\
local crate = require('./yard_crate.kasset')
return ka.model({
version = 1,
placed = './yard.placed.toml',
settings = {
ka.length('one', 0, { min = 0, max = 1 }),
ka.length('other', 0, { min = 0, max = 1 }),
},
motions = {
ka.motion('open', 'one', 0, 1, { seconds = 1 }),
ka.motion('shut', 'other', 0, 1, { seconds = 1 }),
},
make = function(s)
while s.one + s.other > 0 do end
return ka.part('yard', {
ka.part('slab', { ka.box(10, 0.1, 6):move(0, -0.05, 0) }),
crate:make():named('crate_1'),
})
end,
})
";
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/crate_1\"\nat = [0, 0, 1]\n";
    let files = [
        ("yard.kasset", yard),
        ("yard_crate.kasset", CRATE),
        ("yard.placed.toml", places),
    ];
    let (mut bench, _) = placing_in(&files, cx);
    // The mode was entered less than a second ago.
    assert!(!bench.sees("met"));
    bench.settle();
    let awaited = "The movements around it are still being looked at.";
    assert_eq!(bench.label("met"), awaited);
    assert!(met(&bench).is_empty());
    assert!(!bench.sees("met-see") && !bench.sees("met-right"));
    // It goes away by itself, for what became of them.
    let said = says(&mut bench, 2);
    assert!(said[0].starts_with("the movement open is not looked at: "));
    let label = bench.label("met");
    assert_eq!(label, format!("{}. 1 more to know.", said[0]));
}

#[gpui_kit::test]
fn nothing_is_awaited_in_a_model_without_a_movement(cx: &mut TestAppContext) {
    let (mut bench, _) = placing(cx);
    drags_second(&mut bench, Vec3::new(-1.3, 0.0, 2.3));
    says(&mut bench, 0);
    bench.settle();
    bench.settle();
    assert!(!bench.sees("met"));
}

#[gpui_kit::test]
fn those_of_a_group_that_hang_are_counted_in_one_sentence(cx: &mut TestAppContext) {
    let (mut bench, _) = placing(cx);
    picks_all(&mut bench, &["yard/crate_2", "yard/crate_3"]);
    bench.press("pageup");
    let said = says(&mut bench, 2);
    assert_eq!(
        said[0],
        "crate_2 touches nothing: 100 mm over \"yard/slab\""
    );
    let how = "Drag it, and it rests on what is under it. The 2 that are chosen hang over nothing.";
    assert_eq!(bench.label("met"), format!("{}. {how}", said[0]));
    bench.press("ctrl-z");
    says(&mut bench, 0);
    assert!(!bench.sees("met"));
}

/// One crate in the shed, and two over nothing.
const THREE: &str = "\
version = 1

[[placed]]
key = \"yard/crate_2\"
at = [3, 0, -0.6]

[[placed]]
key = \"yard/crate_3\"
at = [0.5, 0.3, 1]

[[placed]]
key = \"yard/crate_4\"
at = [2, 0.3, 1]
";

#[gpui_kit::test]
fn the_line_is_about_the_worst_of_those_that_are_chosen(cx: &mut TestAppContext) {
    let (mut bench, _) = yard_with(Some(THREE), cx);
    enters(&mut bench);
    let said = says(&mut bench, 3);
    let (stays, drag) = (
        "It stays where it was put.",
        "Drag it, and it rests on what is under it.",
    );
    let [one, two, three, four] = [1, 2, 3, 4].map(|rank| format!("yard/crate_{rank}"));
    for (chosen, what, how) in [
        (
            vec![&three, &two, &four],
            &said[0],
            format!("{stays} 2 of the 3 that are chosen hang over nothing."),
        ),
        (
            vec![&three, &two],
            &said[0],
            format!("{stays} 1 of the 2 that are chosen hangs over nothing. 1 more to know."),
        ),
        // What the line says of one alone is not said twice.
        (
            vec![&one, &three],
            &said[1],
            format!("{drag} 2 more to know."),
        ),
        // The others come after those that are chosen, whatever they meet.
        (
            vec![&three, &four],
            &said[1],
            format!("{drag} The 2 that are chosen hang over nothing. 1 more to know."),
        ),
    ] {
        let chosen: Vec<&str> = chosen.into_iter().map(String::as_str).collect();
        picks_all(&mut bench, &chosen);
        assert_eq!(bench.label("met"), format!("{what}. {how}"), "{chosen:?}");
    }
}

#[gpui_kit::test]
fn what_is_right_is_for_the_piece_that_the_line_names(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_with(Some(THREE), cx);
    enters(&mut bench);
    says(&mut bench, 3);
    assert_eq!(bench.label("met-right"), "It is right so");
    picks_all(&mut bench, &["yard/crate_3", "yard/crate_4"]);
    assert_eq!(bench.label("met-right"), "crate_3 is right so");
    bench.click("met-right");
    let text = unsaved(&bench, &folder).unwrap();
    let pieces = read(&text).unwrap().pieces;
    let meant = pieces.iter().map(|piece| piece.meant.len());
    assert_eq!(meant.collect::<Vec<_>>(), [0, 1, 0], "{text}");
    says(&mut bench, 2);
    assert!(bench.label("met").starts_with("crate_4 touches nothing: "));
    assert_eq!(bench.label("met-right"), "crate_4 is right so");
}
