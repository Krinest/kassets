//! What the window says of a model that is made of others: its occurrences in the list, what the one
//! that is chosen came from, and each source with what it weighs.

use super::again::left;
use super::scripts::{a_box, trusted};
use super::*;

/// A row of two lamps, which are made in this script, three stools of another one, and a shelf. The last
/// stool has the height that its script says.
const ROOM: &str = "\
local stool = require('./stool')
local lamp = ka.model({ version = 1, make = function()
return ka.part('lamp', {
ka.part('foot', { ka.box(0.1, 1, 0.1) }),
ka.part('head', { ka.box(0.3, 0.2, 0.3):move(0, 0.6, 0) }) })
end })
return ka.model({ version = 1, make = function()
local low = stool:make({ height = 0.4 })
return ka.part('room', {
ka.part('row', { lamp:make():named('lamp_1'), lamp:make():move(1, 0, 0):named('lamp_2') }),
low:move(0, 0, 1):named('stool_1'),
low:move(1, 0, 1):named('stool_2'),
stool:make():move(2, 0, 1):named('stool_3'),
ka.part('shelf', {
ka.part('board', { ka.box(1, 0.1, 0.3):move(0, 0, -1) }),
ka.part('side', { ka.box(0.1, 1, 0.3):move(1, 0, -1) }) }) })
end })
";
const STOOL: &str = "\
return ka.model({ version = 1,
settings = { ka.length('height', 0.5, { min = 0.2, max = 1 }) },
make = function(s)
return ka.part('stool', {
ka.part('seat', { ka.box(0.4, 0.1, 0.4):move(0, s.height, 0) }),
ka.part('leg', { ka.box(0.1, s.height, 0.1) }) })
end })
";

/// The rows of the list, each before the two that it holds.
const LAMPS: [usize; 2] = [2, 5];
const STOOLS: [usize; 3] = [8, 11, 14];
const SHELF: usize = 17;
const ROWS: usize = 20;

/// The room in its tab, in a window where all of its list is in sight.
fn room(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = trusted(&[("room.luau", ROOM), ("stool.luau", STOOL)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.resize(1500.0, 1200.0);
    bench.press("enter");
    assert_eq!(bench.tabs(), (vec!["room".to_owned()], 1));
    (bench, folder)
}

impl Bench {
    /// The rows of the parts that have something of this name.
    fn rows_with(&mut self, name: &'static str) -> Vec<usize> {
        self.cx.update(|window, _| {
            let rows = (0..ROWS).filter(|row| window.try_find((name, *row)).is_some());
            rows.collect()
        })
    }

    fn chosen_rows(&self) -> Vec<usize> {
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).parts.chosen().to_vec()
        })
    }

    fn hidden_pieces(&self) -> usize {
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).trials.hidden_count()
        })
    }
}

#[gpui_kit::test]
fn made_of_lists_each_source(cx: &mut TestAppContext) {
    let (mut bench, _) = room(cx);
    bench.click_row(0);
    let triangles = "Triangles: 144 drawn, 96 unique";
    assert_eq!(bench.label("model-triangles"), triangles);
    assert!(
        bench.sees("made-of"),
        "nothing says what the model is made of"
    );
    let said: Vec<String> = (0..4)
        .map(|at| bench.label(&format!("made-of-{at}")))
        .collect();
    // What is in all of each makes the triangles that the whole model draws.
    let expected = [
        "room.luau, once, 24 triangles",
        "room.luau:2, 2 times, 24 triangles, 48 in all",
        "stool.luau, 2 times, 24 triangles, 48 in all, height = 0.4",
        "stool.luau, once, 24 triangles",
    ];
    assert_eq!(said, expected);
    assert!(!bench.sees("made-of-4") && !bench.sees("made-of-more"));

    // They are of the whole model.
    bench.click_row(SHELF);
    assert!(!bench.sees("made-of"));
}

/// Each of its twenty boxes has a width of its own.
const BOXES: &str = "\
local one = ka.model({ version = 1,
settings = { ka.length('width', 1, { min = 0.1, max = 2 }) },
make = function(s)
return ka.part('box', { ka.box(s.width, 0.1, 0.1) })
end })
return ka.model({ version = 1, make = function()
local all = {}
for i = 1, 20 do
table.insert(all, one:make({ width = i / 10 }):move(0, i / 5, 0):named('box_' .. i))
end
return ka.part('boxes', all)
end })
";

#[gpui_kit::test]
fn many_sources_are_counted_past_the_first(cx: &mut TestAppContext) {
    let (mut bench, _) = trusted(&[("boxes.luau", BOXES)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.resize(1500.0, 1200.0);
    bench.press("enter");
    bench.click_row(0);
    assert!(
        bench.sees("made-of-more"),
        "nothing says how many more sources there are"
    );
    assert!(bench.sees("made-of-11") && !bench.sees("made-of-12"));
    // The script itself and eleven boxes are over it.
    let more = "And 9 more, 108 triangles in all";
    assert_eq!(bench.label("made-of-more"), more);
}

#[gpui_kit::test]
fn all_the_occurrences_are_chosen(cx: &mut TestAppContext) {
    let (mut bench, _) = room(cx);
    bench.click_row(STOOLS[0]);
    assert!(
        bench.sees("part-source-all"),
        "nothing chooses the occurrences of one source"
    );
    bench.click("part-source-all");
    // Those of the same settings. The keys of the list stay where they are.
    assert_eq!(bench.chosen_rows(), [STOOLS[1], STOOLS[0]]);
    assert_eq!(bench.hidden_pieces(), 0);
    // What is done is done on each.
    bench.press("h");
    assert_eq!(bench.hidden_pieces(), 4);
    bench.press("h");
    assert_eq!(bench.hidden_pieces(), 0);

    bench.click_row(LAMPS[1]);
    bench.click("part-source-all");
    assert_eq!(bench.chosen_rows(), LAMPS);

    // There is one of these, and the shelf is no occurrence.
    bench.click_row(STOOLS[2]);
    assert!(bench.sees("part-source-open") && !bench.sees("part-source-all"));
    bench.click_row(SHELF);
    assert!(!bench.sees("part-source-open") && !bench.sees("part-source-all"));
}

#[gpui_kit::test]
fn an_occurrence_opens_its_source(cx: &mut TestAppContext) {
    let (mut bench, _) = room(cx);
    bench.click_row(STOOLS[0]);
    assert!(
        bench.sees("part-source-open"),
        "nothing opens the source of an occurrence"
    );
    bench.click("part-source-open");
    bench.wait("the stool", |bench| {
        bench.shown().as_deref() == Some("stool")
    });
    bench.settle();
    let both = vec!["room".to_owned(), "stool".to_owned()];
    assert_eq!(bench.tabs(), (both.clone(), 2));

    // It has one tab, whatever the occurrence.
    bench.press("ctrl-pageup");
    bench.wait("the room", |bench| bench.shown().as_deref() == Some("room"));
    bench.settle();
    bench.click_row(STOOLS[2]);
    bench.click("part-source-open");
    assert_eq!(bench.tabs(), (both.clone(), 2));
    bench.wait("the stool", |bench| {
        bench.shown().as_deref() == Some("stool")
    });
    bench.settle();

    // The lamp stays in the script of the room: it has no tab, and its line is gone to.
    bench.press("ctrl-pageup");
    bench.wait("the room", |bench| bench.shown().as_deref() == Some("room"));
    bench.settle();
    bench.click_row(LAMPS[0]);
    bench.click("part-source-open");
    bench.settle();
    assert_eq!(bench.tabs(), (both, 1));
    assert!(bench.is_on_script());
    assert_eq!((bench.script_tabs().1, bench.place().0), (0, 2));
}

#[gpui_kit::test]
fn a_source_that_is_gone_is_only_said(cx: &mut TestAppContext) {
    let (mut bench, folder) = room(cx);
    let stool = folder.join("stool.luau");
    fs::remove_file(&stool).unwrap();
    bench.changed(&left(&stool));
    bench.wait("the room is wrong", |bench| bench.wrong().is_some());
    bench.settle();
    // The last model it gave is there.
    bench.click_row(STOOLS[0]);
    assert!(
        bench.sees("part-source-open"),
        "nothing opens the source of an occurrence"
    );
    bench.click("part-source-open");
    let said = bench.toasts().pop().unwrap_or_default();
    assert!(said.starts_with("stool.luau is not opened | "), "{said}");
    assert_eq!(bench.tabs(), (vec!["room".to_owned()], 1));
    assert_eq!(bench.chosen_rows(), [STOOLS[0]]);
}

#[gpui_kit::test]
fn an_assembly_comes_with_its_occurrences_folded(cx: &mut TestAppContext) {
    let (mut bench, _) = room(cx);
    // The row of the lamps is the only one that holds some.
    let [one, two] = LAMPS;
    let [first, second, third] = STOOLS;
    let listed = [0, 1, one, two, first, second, third, SHELF];
    assert_eq!(bench.rows_with("part"), listed);
    let signed = [one, two, first, second, third];
    assert_eq!(bench.rows_with("part-source"), signed);
}

/// It holds already: nothing new comes for these.
#[gpui_kit::test]
fn a_script_alone_says_nothing_of_sources(cx: &mut TestAppContext) {
    let (mut bench, _) = trusted(&[("a.luau", &a_box("1"))], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.resize(1500.0, 1200.0);
    bench.press("enter");
    assert_eq!(bench.rows_with("part"), [0, 1, 2]);
    assert!(bench.rows_with("part-source").is_empty());
    bench.click_row(0);
    assert!(bench.sees("model-triangles") && !bench.sees("made-of"));
    bench.click_row(1);
    assert!(!bench.sees("part-source-open") && !bench.sees("part-source-all"));
}
