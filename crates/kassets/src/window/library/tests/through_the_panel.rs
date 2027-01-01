//! The panel gone through by the keyboard alone: it follows the stop that has the keyboard, in every section, and
//! each stop shows that it has it, as the kit shows its own.

use gpui_design_system::seen::seen;
use kassets_core::changes::Given;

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
const TITLES: [&str; 4] = ["settings", "fixings", "look", "numbers"];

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
