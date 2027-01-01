//! The sections of the panel: one that a hand unfolds comes into sight, wherever its title was held.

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
    fn expanded(&mut self, id: &str) -> Option<bool> {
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
            let title = window.try_find(SharedString::from("fixings"));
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

#[gpui_kit::test]
fn sections_diag(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    for id in [
        "fixings",
        "section-fixings",
        "sections-around",
        "sections-edge-bottom",
        "sections-scrollbar",
        "look",
    ] {
        let seen = bench.sees(id);
        let bounds = seen.then(|| bench.bounds(id));
        eprintln!("diag: {id} {seen} {bounds:?}");
    }
    let at = bench.bounds("fixings").center();
    bench.cx.simulate_click(at, Modifiers::none());
    bench.settle();
    eprintln!("diag: simulate_click -> {:?}", bench.expanded("fixings"));
    bench.click("fixings");
    eprintln!("diag: click -> {:?}", bench.expanded("fixings"));
    let mut focused = Vec::new();
    for _ in 0..60 {
        bench.tap("tab");
        let said = bench.cx.update(|window, cx| {
            let ids = [
                "fixings",
                "settings",
                "look",
                "length_1",
                "length_14",
                "tabs",
                "search",
            ];
            let on = ids.into_iter().find(|id| {
                let it = window.try_find(SharedString::from(*id));
                it.is_some_and(|it| it.try_focused() == Ok(Some(true)))
            });
            match (window.focused(cx).is_some(), on) {
                (_, Some(id)) => id.to_owned(),
                (true, None) => "other".to_owned(),
                (false, None) => "none".to_owned(),
            }
        });
        focused.push(said);
    }
    eprintln!("diag: tab {focused:?}");
}
