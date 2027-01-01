//! The panel gone through by the keyboard alone: it follows the stop that has the keyboard, in every section, and
//! each stop shows that it has it, as the kit shows its own.

use gpui_design_system::seen::seen;
use gpui_kit::test::{ElementSnapshot, TestQueryExt};
use gpui_kit::{Bounds, ElementId};
use kassets_core::changes::Given;

use super::breaking::ON;
use super::scripts::trusted;
use super::*;

/// A shelf of ten boards, each on a bolt to its post: twelve parts and ten fixings. A lamp on it, lit or not, and how
/// many of them.
fn shelf() -> String {
    let boards = (1..=10).map(|at| {
        let high = 0.15 * f64::from(at);
        format!(
            "ka.part('board_{at}', {{ ka.box(0.6, 0.02, 0.3):move(0.3, 0, 0) }}):move(0.05, {high}, 0),\n\
             ka.point('bolt', {{ role = 'bolt' }}):holds('post', 'board_{at}'):move(0.05, {high}, 0):named('bolt_{at}'),\n"
        )
    });
    format!(
        "return ka.model({{ version = 1,
settings = {{ ka.switch('lit', false), ka.whole('lamps', 4, {{ min = 1, max = 8 }}) }},
make = function(s)
return ka.part('shelf', {{
ka.part('post', {{ ka.box(0.1, 1.6, 0.1) }}):move(0, 0.8, 0),
{}}})
end }})
",
        boards.collect::<String>()
    )
}

/// The line of a bolt, under `Fixings`.
fn bolt(at: usize) -> String {
    format!("fixing-shelf/bolt_{at}")
}

/// The keys of the titles of the sections.
const TITLES: [&str; 12] = [
    "place",
    "repeat",
    "settings",
    "placed",
    "animations",
    "pieces",
    "fixings",
    "rope",
    "look",
    "by-hand",
    "numbers",
    "made-of",
];

/// The shelf in its tab, in a window of 1280 x 800, the pointer out of the panel.
fn opened(cx: &mut TestAppContext) -> (Bench, String) {
    let text = shelf();
    let (mut bench, _) = trusted(&[("shelf.kasset", &*text)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("enter");
    bench.resize(1280.0, 800.0);
    bench.settle();
    (bench, text)
}

/// Whether `id` shows that it has the keyboard: the ring of a stop of Kassets' own is drawn, or the kit drew its own
/// whole.
fn shows_focus(bench: &mut Bench, id: &str) -> bool {
    let ring = format!("{id}-focus-ring");
    bench.sees(&ring) || seen(SharedString::from(ring)) == Some(1.0)
}

/// Presses Tab until `id` shows that it has the keyboard.
#[track_caller]
fn keys_to(bench: &mut Bench, id: &str) {
    let is_there = (0..120).any(|_| {
        bench.press("tab");
        shows_focus(bench, id)
    });
    assert!(is_there, "Tab never shows the keyboard on {id}");
}

/// What is drawn of the ring of `id` is in the panel, and no title is drawn over it.
#[track_caller]
fn is_in_sight(bench: &mut Bench, id: &str) {
    let ring = bench.bounds(&format!("{id}-focus-ring"));
    let room = bench.bounds("sections-scroll");
    assert!(
        ring.top() >= room.top() && ring.bottom() <= room.bottom(),
        "{id}: {ring:?} out of {room:?}"
    );
    for title in TITLES {
        if bench.sees(title) {
            let over = bench.bounds(title);
            assert!(
                !over.intersects(&ring),
                "{id}: {ring:?} under {title} {over:?}"
            );
        }
    }
}

#[gpui_kit::test]
fn the_panel_follows_the_focus_in_a_long_list_of_fixings(cx: &mut TestAppContext) {
    let (mut bench, _) = opened(cx);
    keys_to(&mut bench, &bolt(1));
    for at in 1..=10 {
        let line = bolt(at);
        if at > 1 {
            keys_to(&mut bench, &line);
        }
        is_in_sight(&mut bench, &line);
    }
    // What Enter chooses is what is seen.
    bench.press("enter");
    let line = SharedString::from(bolt(10));
    let chosen = bench.cx.update(|window, _| window.find(line).selected());
    assert_eq!(chosen, Some(true));
}

#[gpui_kit::test]
fn each_stop_of_the_panel_shows_its_focus(cx: &mut TestAppContext) {
    let (mut bench, _) = opened(cx);
    // Something to undo.
    bench.click("setting-lit");
    bench.rests();
    // In their order: titles, a line of the fixings, the buttons of the foot.
    let line = bolt(1);
    let stops = [
        "settings",
        "fixings",
        line.as_str(),
        "look",
        "numbers",
        "part-undo",
        "part-all",
    ];
    for id in stops {
        keys_to(&mut bench, id);
    }
}

#[gpui_kit::test]
fn a_switch_and_a_number_are_stops_and_change_by_the_keys(cx: &mut TestAppContext) {
    let (mut bench, text) = opened(cx);
    keys_to(&mut bench, "setting-lit");
    bench.press("space");
    bench.rests();
    assert_eq!(bench.choices().get("lit"), Some(&Given::Switch(true)));
    // The number is the next stop, in its field.
    bench.press("tab");
    bench.press("up");
    bench.rests();
    assert_eq!(bench.choices().get("lamps"), Some(&Given::Number(5.0)));
    // The button of a fixing that goes to its line in the script.
    keys_to(&mut bench, &format!("{}~line", bolt(3)));
    bench.press("enter");
    bench.settle();
    let line = text
        .lines()
        .position(|line| line.contains("named('bolt_3')"));
    assert_eq!(Some(bench.place().0), line.map(|line| line + 1));
}

/// A shed of three switches and three lengths, each length with its movement. Its post breaks, a bolt holds its board,
/// and it places a crate of another script: each section of the whole model is there, but the pieces placed by hand,
/// which are for the mode `Place`.
const SHED: &str = "\
local crate = require('./shed_crate.kasset')
return ka.model({ version = 1,
settings = {
ka.switch('lit', false), ka.switch('locked', false), ka.switch('roofed', true),
ka.length('high', 1, { min = 0.5, max = 2 }),
ka.length('wide', 1, { min = 0.5, max = 2 }),
ka.length('deep', 1, { min = 0.5, max = 2 }),
},
motions = {
ka.motion('rise', 'high', 0.5, 2, { seconds = 1 }),
ka.motion('widen', 'wide', 0.5, 2, { seconds = 1 }),
ka.motion('deepen', 'deep', 0.5, 2, { seconds = 1 }),
},
make = function(s)
local stone = ka.matter('stone', { pieces = 0.5 })
return ka.part('shed', {
ka.part('post', { ka.box(0.1, s.high, 0.1):move(0, s.high / 2, 0) }, { matter = stone }),
ka.part('board', { ka.box(s.wide, 0.02, s.deep) }):move(0, 0.5, 0),
ka.point('bolt', { role = 'bolt' }):holds('post', 'board'):move(0, 0.5, 0):named('bolt_1'),
crate:make():move(1, 0, 0):named('crate'),
})
end })
";

const CRATE: &str = "\
return ka.model({ version = 1, make = function()
return ka.part('crate', { ka.box(0.8, 0.8, 0.8):move(0, 0.4, 0) })
end })
";

/// The sections of the shed, from the top down.
const SHED_SECTIONS: [&str; 7] = [
    "settings",
    "animations",
    "pieces",
    "fixings",
    "look",
    "numbers",
    "made-of",
];

/// The shed in its tab, in a window of this size, in a project where things break.
fn shed_in(width: f32, height: f32, cx: &mut TestAppContext) -> Bench {
    let files = [
        ("shed.kasset", SHED),
        ("shed_crate.kasset", CRATE),
        ("kassets.toml", ON),
    ];
    let (mut bench, _) = trusted(&files, cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("enter");
    assert_eq!(bench.tabs(), (vec!["shed".to_owned()], 1));
    bench.resize(width, height);
    bench.settle();
    bench
}

/// The movement that plays, by its name.
fn moved_by(bench: &Bench) -> Option<String> {
    bench.library.read_with(&bench.cx, |library, cx| {
        library.view.read(cx).moved_by().map(str::to_owned)
    })
}

#[gpui_kit::test]
fn each_movement_that_tab_reaches_is_seen_with_its_ring(cx: &mut TestAppContext) {
    let mut bench = shed_in(1280.0, 800.0, cx);
    for motion in ["rise", "widen", "deepen"] {
        let line = format!("motion-{motion}-line");
        keys_to(&mut bench, &line);
        is_in_sight(&mut bench, &line);
    }
    // Back to the one before: what Space plays is what is seen.
    bench.press("shift-tab");
    let line = "motion-widen-line";
    assert!(shows_focus(&mut bench, line), "Shift Tab is not on {line}");
    is_in_sight(&mut bench, line);
    // What it plays then depends on its noting, which takes its time.
    bench.tap("space");
    assert_eq!(moved_by(&bench).as_deref(), Some("widen"));
    is_in_sight(&mut bench, line);
}

#[gpui_kit::test]
fn a_setting_with_the_keys_is_whole_between_the_held_titles(cx: &mut TestAppContext) {
    let mut bench = shed_in(1280.0, 800.0, cx);
    for (width, height) in [(1280.0, 800.0), (1000.0, 640.0)] {
        bench.resize(width, height);
        for open in [None, Some("settings")] {
            turn_all(&mut bench, open);
            walks_the_panel(&mut bench, open.is_none());
        }
    }
}

/// Opens all the sections of the shed, or folds all of them but `open`.
#[track_caller]
fn turn_all(bench: &mut Bench, open: Option<&str>) {
    for key in SHED_SECTIONS {
        assert!(bench.sees(&format!("section-{key}")), "no {key}");
        let is_wanted = open.is_none_or(|open| open == key);
        // A title held at the foot goes to its section first.
        for _ in 0..3 {
            if bench.expanded(key) == Some(is_wanted) {
                break;
            }
            bench.click(key);
        }
        assert_eq!(bench.expanded(key), Some(is_wanted), "{key}");
    }
}

/// What has the keyboard in the panel: the innermost of what is seen that has it, by its id, and where it is.
fn with_the_keys(bench: &mut Bench) -> Option<(String, Bounds<Pixels>)> {
    let panel = ElementId::from("sections-around");
    bench.cx.update(|window, _| {
        let elements = window.elements().into_iter();
        let within: Vec<ElementSnapshot> =
            elements.filter(|it| it.path().contains(&panel)).collect();
        let has_keys = within
            .iter()
            .filter(|it| it.try_focused() == Ok(Some(true)));
        if let Some(inmost) = has_keys.max_by_key(|it| it.path().len()) {
            return Some((id_of(inmost)?, inmost.bounds()));
        }
        // A stop of Kassets' own is seen to have it by its ring alone.
        within.iter().find_map(|it| {
            let id = id_of(it)?;
            let stop = id.strip_suffix("-focus-ring")?;
            Some((stop.to_owned(), it.bounds()))
        })
    })
}

fn id_of(element: &ElementSnapshot) -> Option<String> {
    match element.path().last()? {
        ElementId::Name(name) => Some(name.to_string()),
        _ => None,
    }
}

/// A title is at its place; anything else is in the panel, under no title.
#[track_caller]
fn is_whole(bench: &mut Bench, id: &str, it: Bounds<Pixels>) {
    if let Some(key) = id.strip_suffix("-stop") {
        let title = bench.bounds(key);
        assert!(
            title.top() >= it.top() && title.bottom() <= it.bottom(),
            "{key}: {title:?} away from its place {it:?}"
        );
        return;
    }
    let room = bench.bounds("sections-scroll");
    assert!(
        it.top() >= room.top() && it.bottom() <= room.bottom(),
        "{id}: {it:?} out of {room:?}"
    );
    for key in TITLES {
        if bench.sees(key) {
            let title = bench.bounds(key);
            let is_under = title.top() < it.bottom() && it.top() < title.bottom();
            assert!(!is_under, "{id}: {it:?} under {key} {title:?}");
        }
    }
}

/// From the first title, Tab goes round the window, and Shift Tab back: each stop of the panel is whole when the
/// keyboard is on it. `is_open` when all the sections are, whose lines are then gone through.
#[track_caller]
fn walks_the_panel(bench: &mut Bench, is_open: bool) {
    let is_first =
        |bench: &mut Bench| with_the_keys(bench).is_some_and(|(id, _)| id == "settings-stop");
    let is_there = (0..400).any(|_| {
        bench.press("tab");
        is_first(bench)
    });
    assert!(is_there, "Tab never goes to the first title");
    for key in ["tab", "shift-tab"] {
        let mut went: Vec<String> = Vec::new();
        for _ in 0..400 {
            bench.press(key);
            let Some((id, it)) = with_the_keys(bench) else {
                continue;
            };
            is_whole(bench, &id, it);
            if id == "settings-stop" {
                break;
            }
            went.push(id);
        }
        let mut wanted: Vec<String> = SHED_SECTIONS[1..]
            .iter()
            .map(|key| format!("{key}-stop"))
            .collect();
        wanted.extend(["high", "wide", "deep"].map(|it| format!("setting-{it}-track")));
        if is_open {
            wanted.extend(["rise", "widen", "deepen"].map(|it| format!("motion-{it}-line")));
        }
        for id in wanted {
            assert!(went.contains(&id), "{key} never goes to {id}: {went:?}");
        }
    }
}
