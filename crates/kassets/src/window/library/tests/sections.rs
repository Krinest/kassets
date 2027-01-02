//! The sections of the panel: one that a hand unfolds comes into sight, wherever its title was held, and the Tab key
//! goes to each title.

use super::scripts::trusted;
use super::*;

/// A gate of many settings, whose 29 hinges fold their section.
fn gate() -> String {
    let settings =
        (1..=14).map(|at| format!("ka.length('length_{at}', 1, {{ min = 0.5, max = 3 }}),\n"));
    let hinges = (1..=29).map(|at| {
        let height = 0.3 + f64::from(at) * 0.02;
        format!("hinge:move(0.0625, {height}, 0):named('hinge_{at}'),\n")
    });
    format!(
        "return ka.model({{ version = 1,
settings = {{
{}}},
make = function(s)
local hinge = ka.point('hinge', {{ role = 'hinge' }}):holds('post', 'leaf')
return ka.part('gate', {{
ka.part('post', {{ ka.box(0.12, 1.4, 0.12) }}):move(0, 0.7, 0),
ka.part('leaf', {{ ka.box(1, 1, 0.04):move(0.5, 0, 0) }}):move(0.065, 0.7, 0),
{}}})
end }})
",
        settings.collect::<String>(),
        hinges.collect::<String>()
    )
}

const FIRST_LINE: &str = "fixing-gate/hinge_1";
/// The height of a title.
const TITLE: f32 = 36.0;

/// The gate in its tab, in a window of 1280 x 800, where the title of its fixings is held at the foot of the panel.
fn opened(cx: &mut TestAppContext) -> Bench {
    let text = gate();
    let (mut bench, _) = trusted(&[("gate.kasset", &*text)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("enter");
    bench.resize(1280.0, 800.0);
    bench.settle();
    assert_eq!(bench.expanded("fixings"), Some(false));
    assert!(is_held_at_the_foot(&mut bench));
    bench
}

impl Bench {
    pub(super) fn expanded(&mut self, id: &str) -> Option<bool> {
        let id = SharedString::from(id.to_owned());
        self.cx.update(|window, _| window.find(id).expanded())
    }
}

/// Whether the title of the fixings is under the place of its section, held at the foot.
fn is_held_at_the_foot(bench: &mut Bench) -> bool {
    let (title, place) = (bench.bounds("fixings"), bench.bounds("section-fixings"));
    title.top() < place.top()
}

/// The title is at its place, and the first line of the section is seen above the titles held at the foot.
#[track_caller]
fn is_in_sight(bench: &mut Bench) {
    assert!(!is_held_at_the_foot(bench));
    let (title, place) = (bench.bounds("fixings"), bench.bounds("section-fixings"));
    assert!(title.top() - place.top() < px(TITLE), "{title:?} {place:?}");
    let (line, under) = (bench.bounds(FIRST_LINE), bench.bounds("look"));
    assert!(title.bottom() <= line.top(), "{title:?} {line:?}");
    assert!(line.bottom() <= under.top(), "{line:?} {under:?}");
}

#[gpui_kit::test]
fn a_section_under_the_fold_comes_in_sight_once_its_title_opens_it(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    bench.click("fixings");
    assert_eq!(bench.expanded("fixings"), Some(true));
    is_in_sight(&mut bench);
}

#[gpui_kit::test]
fn a_section_that_the_keyboard_opens_comes_in_sight(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    let is_there = (0..200).any(|_| {
        bench.tap("tab");
        bench.cx.update(|window, _| {
            let title = window.try_find(SharedString::from("fixings-stop"));
            title.is_some_and(|it| it.try_focused() == Ok(Some(true)))
        })
    });
    assert!(is_there, "Tab never goes to the title");
    bench.press("enter");
    assert_eq!(bench.expanded("fixings"), Some(true));
    is_in_sight(&mut bench);
}

#[gpui_kit::test]
fn a_section_that_came_in_sight_closes_again(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    bench.click("fixings");
    is_in_sight(&mut bench);
    bench.click("fixings");
    assert_eq!(bench.expanded("fixings"), Some(false));
    assert!(!bench.sees(FIRST_LINE));
}

#[gpui_kit::test]
fn a_section_already_in_sight_does_not_move(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    // Without the settings, all the titles are at the top.
    bench.click("settings");
    let before = bench.bounds("fixings");
    bench.click("fixings");
    assert_eq!(bench.expanded("fixings"), Some(true));
    assert_eq!(bench.bounds("fixings"), before);
    assert!(bench.bounds(FIRST_LINE).top() >= before.bottom());
}

/// The keys of the titles of the sections.
const KEYS: [&str; 12] = [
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

/// The stops of the titles that are drawn, from the top down: each is at the place of its title, in what is scrolled.
fn stops(bench: &mut Bench) -> Vec<String> {
    let titles = titles(bench);
    titles.iter().map(|key| format!("{key}-stop")).collect()
}

/// The titles that are drawn, from the top down.
fn titles(bench: &mut Bench) -> Vec<String> {
    let mut titles: Vec<(f32, String)> = Vec::new();
    for key in KEYS {
        let place = format!("section-{key}");
        if bench.sees(&place) {
            titles.push((f32::from(bench.bounds(&place).top()), key.to_owned()));
        }
    }
    titles.sort_by(|one, other| one.0.total_cmp(&other.0));
    titles.into_iter().map(|(_, key)| key).collect()
}

/// Which of `names` has the keyboard.
fn focused(bench: &mut Bench, names: &[String]) -> Option<String> {
    bench.cx.update(|window, _| {
        let has_keys = |name: &&String| {
            let found = window.try_find(SharedString::from((*name).clone()));
            found.is_some_and(|it| it.try_focused() == Ok(Some(true)))
        };
        names.iter().find(has_keys).cloned()
    })
}

/// Those of `names` that `key` goes to, one after the other, until there are `count` of them.
fn walk(bench: &mut Bench, key: &str, names: &[String], count: usize) -> Vec<String> {
    let mut went: Vec<String> = Vec::new();
    for _ in 0..300 {
        bench.tap(key);
        // What is further down is drawn once the panel came to what has the keyboard.
        bench.settle();
        went.extend(focused(bench, names));
        if went.len() == count {
            return went;
        }
    }
    panic!("{key} goes to {} of the {count}: {went:?}", went.len());
}

#[gpui_kit::test]
fn the_tab_key_goes_through_the_whole_panel_and_back(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    let titles = stops(&mut bench);
    assert!(titles.contains(&"fixings-stop".to_owned()), "{titles:?}");
    // `Settings`, then its sliders, then the titles of the sections under it.
    let (settings, under) = titles.split_at(1);
    let names: Vec<String> = [settings, &sliders(), under].concat();
    let forth = walk(&mut bench, "tab", &names, names.len());
    assert_eq!(forth, names);
    // It is on the last one.
    let back = walk(&mut bench, "shift-tab", &names, names.len() - 1);
    let reversed: Vec<String> = names.iter().rev().skip(1).cloned().collect();
    assert_eq!(back, reversed);
}

/// The sliders of the settings of the gate.
fn sliders() -> Vec<String> {
    let sliders = (1..=14).map(|at| format!("setting-length_{at}-track"));
    sliders.collect()
}

#[gpui_kit::test]
fn a_title_comes_before_what_it_holds(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    let titles = stops(&mut bench);
    let sliders = sliders();
    let names: Vec<String> = titles.iter().chain(&sliders).cloned().collect();
    let mut forth = walk(&mut bench, "tab", &names, names.len());
    let first = forth.iter().position(|name| *name == titles[0]);
    forth.rotate_left(first.expect("the first title"));
    // `Settings`, then its sliders, then the titles of the sections under it.
    assert_eq!(titles[0], "settings-stop");
    let (held, after) = forth.split_at(1 + sliders.len());
    assert_eq!(&held[1..], &sliders[..], "{forth:?}");
    assert_eq!(after, &titles[1..], "{forth:?}");
}

/// What has the keyboard is in the panel and under no title, or is a title at its place.
#[track_caller]
fn is_seen_whole(bench: &mut Bench, name: &str) {
    let room = bench.bounds("sections-scroll");
    if let Some(key) = name.strip_suffix("-stop") {
        let (title, place) = (bench.bounds(key), bench.bounds(name));
        assert!(
            title.top() >= place.top() && title.bottom() <= place.bottom(),
            "{key}: {title:?} {place:?}"
        );
        return;
    }
    let it = bench.bounds(name);
    assert!(
        it.top() >= room.top() && it.bottom() <= room.bottom(),
        "{name}: {it:?} {room:?}"
    );
    for key in KEYS {
        if bench.sees(key) {
            let title = bench.bounds(key);
            assert!(
                !title.intersects(&it),
                "{name}: {it:?} under {key} {title:?}"
            );
        }
    }
}

#[gpui_kit::test]
fn what_has_the_focus_is_not_behind_a_title(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    let titles = stops(&mut bench);
    let names: Vec<String> = titles.iter().chain(&sliders()).cloned().collect();
    // Twice around each way: down the panel, back to its top from the last stop, and up.
    for key in ["tab", "shift-tab"] {
        let mut seen = 0;
        for _ in 0..400 {
            bench.press(key);
            let Some(name) = focused(&mut bench, &names) else {
                continue;
            };
            is_seen_whole(&mut bench, &name);
            seen += 1;
            if seen == 2 * names.len() {
                break;
            }
        }
        assert_eq!(seen, 2 * names.len(), "{key}");
    }
}

/// A post that twenty planks hang on, by 29 hinges: the fixings of the post are many, and its look is long.
fn shelf() -> String {
    let planks = (1..=20).map(|at| {
        let left = f64::from(at) * 0.6;
        format!("ka.part('plank_{at}', {{ ka.box(0.5, 0.05, 0.3) }}):move({left}, 0, 0),\n")
    });
    let hinges = (1..=29).map(|at| {
        let height = 0.3 + f64::from(at) * 0.02;
        let plank = at % 20 + 1;
        format!(
            "ka.point('hinge', {{ role = 'hinge' }}):holds('post', 'plank_{plank}'):move(0.0625, {height}, 0):named('hinge_{at}'),\n"
        )
    });
    format!(
        "return ka.model({{ version = 1, make = function()
return ka.part('shelf', {{
ka.part('post', {{ ka.box(0.12, 1.4, 0.12) }}):move(0, 0.7, 0),
{}{}}})
end }})
",
        planks.collect::<String>(),
        hinges.collect::<String>()
    )
}

/// The shelf in a window of 1000 x 640, with the post chosen and its fixings unfolded: the look is longer than the
/// panel.
fn a_long_look(cx: &mut TestAppContext) -> Bench {
    let text = shelf();
    let (mut bench, _) = trusted(&[("shelf.kasset", &*text)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("enter");
    bench.resize(1000.0, 640.0);
    if !bench.sees("parts-panel") {
        bench.press("p");
    }
    bench
        .cx
        .update(|window, cx| window.click(("part", 1_usize), cx));
    bench.settle();
    if bench.expanded("fixings") != Some(true) {
        bench.click("fixings");
    }
    bench
}

/// How high the list of the parts is, with what is found or without.
fn list_height(bench: &mut Bench) -> f32 {
    let id = if bench.sees("parts-found") {
        "parts-found"
    } else {
        "parts"
    };
    f32::from(bench.bounds(id).size.height)
}

impl Bench {
    fn searches_parts(&mut self, words: &str) {
        self.library.update(&mut self.cx, |library, cx| {
            library.view.update(cx, |view, cx| {
                view.parts.search(words);
                cx.notify();
            });
        });
        self.settle();
    }

    /// The same as a click in the picture: the part is chosen, from elsewhere than the list.
    fn chooses_part(&mut self, part: usize) {
        self.library.update(&mut self.cx, |library, cx| {
            library.view.update(cx, |view, cx| {
                view.parts.choose(part, How::Alone);
                cx.notify();
            });
        });
        self.settle();
    }
}

#[gpui_kit::test]
fn the_list_keeps_three_rows_beside_a_long_look(cx: &mut TestAppContext) {
    let mut bench = a_long_look(cx);
    assert_eq!(bench.expanded("fixings"), Some(true));
    // Three rows, and the padding of the list that is not theirs.
    assert!(list_height(&mut bench) >= 3.0 * 28.0, "one row at most");
    // A part that a click in the picture chooses, down the list, is one of the three rows.
    bench.chooses_part(21);
    let list = bench.bounds("parts");
    let row = bench
        .cx
        .update(|window, _| window.find(("part", 21_usize)).bounds());
    assert!(
        list.top() <= row.top() && row.bottom() <= list.bottom(),
        "{list:?} {row:?}"
    );
}

#[gpui_kit::test]
fn a_search_gives_the_list_its_share_back(cx: &mut TestAppContext) {
    let mut bench = a_long_look(cx);
    let before = list_height(&mut bench);
    assert!(before >= 3.0 * 28.0, "one row at most");
    bench.searches_parts("plank");
    let found = list_height(&mut bench);
    // Its share of the panel, with the twenty planks: more than the three rows.
    assert!(found >= before + 28.0, "{before} then {found}");
    // Escape in the search gives the look its room again.
    bench.searches_parts("");
    let after = list_height(&mut bench);
    assert!((after - before).abs() < 1.0, "{before} then {after}");
}

/// The title of the look is at its place, and its lines are seen under it: all of them, or as many as fit from the top.
#[track_caller]
fn last_is_in_sight(bench: &mut Bench) {
    assert_eq!(bench.expanded("look"), Some(true));
    let (title, room) = (bench.bounds("look"), bench.bounds("sections-scroll"));
    let (first, last) = (
        bench.bounds("part-tint-name"),
        bench.bounds("part-metal-track"),
    );
    let place = bench.bounds("section-look");
    assert!(title.top() - place.top() < px(TITLE), "{title:?} {place:?}");
    assert!(title.bottom() <= first.top(), "{title:?} {first:?}");
    assert!(first.bottom() <= room.bottom(), "{first:?} in {room:?}");
    let is_all = last.bottom() <= room.bottom();
    let is_top = title.top() - room.top() <= px(1.0);
    assert!(is_all || is_top, "{title:?} {last:?} in {room:?}");
}

#[gpui_kit::test]
fn the_last_title_opens_with_its_lines_in_sight(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    assert_eq!(bench.expanded("look"), Some(false));
    bench.click("look");
    last_is_in_sight(&mut bench);
    // Beside a long list of fixings, in a low window, where three rows of the list take their room from it.
    bench.resize(1000.0, 640.0);
    bench
        .cx
        .update(|window, cx| window.click(("part", 1_usize), cx));
    bench.settle();
    if bench.expanded("fixings") != Some(true) {
        bench.click("fixings");
    }
    // A title that is held at the foot takes the panel to it first, and folds at the next click.
    for _ in 0..2 {
        if bench.expanded("look") == Some(true) {
            bench.click("look");
        }
    }
    assert_eq!(bench.expanded("look"), Some(false));
    bench.click("look");
    last_is_in_sight(&mut bench);
}
