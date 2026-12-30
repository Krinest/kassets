//! What an occurrence that is chosen was made with: every setting of its script, read only, and where its
//! value comes from. Its script is opened with these values by `Open as placed`.

use super::scripts::trusted;
use super::*;
use crate::window::trials::Way;

/// A tray in two groups, whose lid is not read.
const TRAY: &str = "\
return ka.model({
version = 1,
settings = {
ka.length('width', 0.8, { min = 0.4, max = 2, group = 'Size' }),
ka.length('length', 0.4, { min = 0.2, max = 1, group = 'Size' }),
ka.choice('wood', 'oak', { 'oak', 'walnut' }, { colours = { oak = '#b98f5d' } }),
ka.switch('lid', false),
},
make = function(s)
local wood = s.wood
return ka.part('tray', { ka.box(s.width, 0.02, s.length) })
end,
})
";

/// Narrower and longer.
const NARROW: &str = "\
version = 1
name = \"Narrow\"
model = \"tray.kasset\"

[settings]
width = 0.5
length = 0.6
";

/// Four trays, one of them given a variant, and a lamp that stays in this script.
const ROOM: &str = "\
local tray = require('./tray.kasset')
local lamp = ka.model({ version = 1, settings = { ka.switch('lit', true) }, make = function(s)
local high = if s.lit then 1 else 0.9
return ka.part('lamp', { ka.box(0.1, high, 0.1) })
end })
return ka.model({ version = 1, make = function()
return ka.part('room', {
tray:make({ width = 1.2 }):named('wide'),
tray:make({ width = 1.5 }):move(2, 0, 0):named('wider'),
tray:make({ width = 1.2 }, { variant = 'narrow' }):move(4, 0, 0):named('narrow'),
tray:make():move(6, 0, 0):named('plain'),
lamp:make():move(8, 0, 0):named('lamp'),
})
end })
";

/// The room in its tab, in a window where all of its list is in sight.
fn room(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let files = [
        ("room.kasset", ROOM),
        ("tray.kasset", TRAY),
        ("kassets/variants/narrow.toml", NARROW),
    ];
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the room", |bench| bench.shown().as_deref() == Some("room"));
    bench.resize(1500.0, 1200.0);
    bench.press("enter");
    bench.rests();
    assert_eq!(bench.tabs(), (vec!["room".to_owned()], 1));
    (bench, folder)
}

impl Bench {
    /// The row of the list that says this name.
    fn row_named(&mut self, name: &str) -> usize {
        let says = |window: &mut Window, row: usize| {
            let row = window.try_find(("part", row))?;
            row.label().map(str::to_owned)
        };
        let found = self.cx.update(|window, _| {
            (0..64_usize).find(|row| says(window, *row).as_deref() == Some(name))
        });
        found.unwrap_or_else(|| panic!("no row says {name}"))
    }

    fn choose_named(&mut self, name: &str) {
        let row = self.row_named(name);
        self.click_row(row);
    }

    /// Chooses these rows together, as a hand would one after the other.
    fn choose_rows(&mut self, names: &[&str]) {
        let rows: Vec<usize> = names.iter().map(|name| self.row_named(name)).collect();
        self.library.update(&mut self.cx, |library, cx| {
            library.view.update(cx, |view, cx| {
                view.parts.choose_all(&rows);
                cx.notify();
            });
        });
        self.settle();
    }

    fn top_of(&mut self, id: &str) -> Pixels {
        let id = SharedString::from(id.to_owned());
        self.cx.update(|window, _| window.find(id).bounds().top())
    }
}

#[gpui_kit::test]
fn the_settings_of_an_occurrence_are_told_from_those_of_the_assembly(cx: &mut TestAppContext) {
    let (mut bench, _) = room(cx);
    bench.choose_named("wide");
    assert!(
        bench.sees("section-placed"),
        "nothing says what the occurrence was made with"
    );
    // A section of its own, over its look, and nothing in it is a control.
    assert_eq!(bench.label("placed"), "Settings of tray.kasset, read only");
    assert!(bench.top_of("section-placed") < bench.top_of("section-look"));
    assert!(!bench.sees("section-settings") && !bench.sees("setting-width"));
    // The line under the name does not say them any more.
    assert!(!bench.sees("part-source-settings"));

    // Several of one script: what is not alike says so.
    bench.choose_rows(&["wide", "wider"]);
    let width = "Width, 1.20–1.50 m, given by room.kasset";
    assert_eq!(bench.label("placed-width"), width);
    let note = "Of 2. Where they differ, both ends are shown.";
    assert_eq!(bench.label("placed-note"), note);
    bench.choose_rows(&["wide", "narrow"]);
    let length = "Length, 0.40–0.60 m, not all alike";
    assert_eq!(bench.label("placed-length"), length);

    // Of several scripts, and of the whole model, there is none.
    bench.choose_rows(&["wide", "lamp"]);
    assert!(!bench.sees("section-placed"));
    bench.click_row(0);
    assert!(!bench.sees("section-placed"));
}

#[gpui_kit::test]
fn an_occurrence_says_the_settings_it_was_not_given(cx: &mut TestAppContext) {
    let (mut bench, _) = room(cx);
    bench.choose_named("wide");
    assert!(
        bench.sees("placed-length"),
        "the occurrence does not say its length"
    );
    let said =
        ["width", "length", "wood", "lid"].map(|name| bench.label(&format!("placed-{name}")));
    let expected = [
        "Width, 1.20 m, given by room.kasset",
        "Length, 0.40 m, as written",
        "Wood, Oak, as written",
        "Lid, Off, as written, changes nothing for now",
    ];
    assert_eq!(said, expected);
    // In the order of the script.
    let tops =
        ["width", "length", "wood", "lid"].map(|name| bench.top_of(&format!("placed-{name}")));
    assert!(tops.is_sorted(), "{tops:?}");
    let note = "1 given by room.kasset, the others as written.";
    assert_eq!(bench.label("placed-note"), note);

    bench.choose_named("plain");
    assert_eq!(
        bench.label("placed-note"),
        "All as tray.kasset writes them."
    );

    // A model that stays in the script says its own, and is not opened as placed: it has no tab.
    bench.choose_named("lamp");
    assert_eq!(bench.label("placed-lit"), "Lit, On, as written");
    assert!(bench.sees("part-source-open") && !bench.sees("part-source-placed"));
}

#[gpui_kit::test]
fn a_value_says_where_it_comes_from(cx: &mut TestAppContext) {
    let (mut bench, _) = room(cx);
    bench.choose_named("narrow");
    assert!(
        bench.sees("placed-length"),
        "the occurrence does not say its length"
    );
    let said = ["width", "length", "wood"].map(|name| bench.label(&format!("placed-{name}")));
    let expected = [
        "Width, 1.20 m, given by room.kasset",
        "Length, 0.60 m, from narrow",
        "Wood, Oak, as written",
    ];
    assert_eq!(said, expected);
    let note = "1 given by room.kasset, 1 from narrow, the others as written.";
    assert_eq!(bench.label("placed-note"), note);

    // What the assembly gave is gone to in its script, as `<>` does.
    bench.click("placed-width-from");
    assert!(bench.is_on_script());
}

#[gpui_kit::test]
fn a_source_is_opened_as_it_is_placed(cx: &mut TestAppContext) {
    let (mut bench, folder) = room(cx);
    let before = content(&folder);
    bench.choose_named("narrow");
    assert!(
        bench.sees("part-source-placed"),
        "nothing opens the source as it is placed"
    );
    bench.click("part-source-placed");
    bench.wait("the tray", |bench| bench.shown().as_deref() == Some("tray"));
    bench.rests();
    let both = vec!["room".to_owned(), "tray".to_owned()];
    assert_eq!(bench.tabs(), (both, 2));
    // It wears the variant that it was given, and has the value of the assembly tried over it.
    assert_eq!(bench.worn(), "Variant: Narrow, changed");
    assert_eq!((bench.number("width"), bench.number("length")), (1.2, 0.6));
    let said = bench.toasts().pop().unwrap_or_default();
    assert!(
        said.starts_with("tray.kasset with the values of narrow"),
        "{said}"
    );
    // It is tried, and nothing more.
    assert_eq!(content(&folder), before);
}

#[gpui_kit::test]
fn opening_as_placed_keeps_the_trials_of_the_tab(cx: &mut TestAppContext) {
    let (mut bench, _) = room(cx);
    bench.choose_named("wide");
    bench.click("part-source-open");
    bench.wait("the tray", |bench| bench.shown().as_deref() == Some("tray"));
    bench.rests();
    bench.drags("width", &[0.9, 0.95]);
    let tried = bench.number("width");
    assert_ne!(tried, 1.2);

    bench.press("ctrl-pageup");
    bench.wait("the room", |bench| bench.shown().as_deref() == Some("room"));
    bench.rests();
    bench.choose_named("wide");
    assert!(
        bench.sees("part-source-placed"),
        "nothing opens the source as it is placed"
    );
    bench.click("part-source-placed");
    bench.wait("the tray", |bench| bench.shown().as_deref() == Some("tray"));
    bench.rests();
    assert_eq!(bench.number("width"), 1.2);
    let said = bench.toasts().pop().unwrap_or_default();
    assert!(
        said.ends_with("What was tried there is one step back."),
        "{said}"
    );

    // One step back, what was tried is there again.
    let back = |library: &mut Library, cx: &mut Context<Library>| library.travel(Way::Undo, cx);
    assert!(bench.library.update(&mut bench.cx, back));
    bench.rests();
    assert_eq!(bench.number("width"), tried);
}
