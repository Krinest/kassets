//! What an occurrence that is chosen was made with: every setting of its script, and where its value comes
//! from. One alone is tried with other values in its place: they are kept there, or the line to write is given.
//! Its script is opened with these values by `Open as placed`.

use gpui_kit::{Modifiers, MouseButton};
use kassets_core::changes::{Changes, Choices, Given, TriedVariant};
use kassets_core::variants::{Variant, Variants};
use kassets_core::watch;

use super::again::saved;
use super::by_hand::{enters, pivot, tabs_to, unsaved};
use super::keeping::{path_of, the_only, variants};
use super::scripts::{scripts, trusted};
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
    // A section of its own, over its look.
    assert_eq!(bench.label("placed"), "Settings of tray.kasset");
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
    // Several are read, and nothing is a control.
    assert_eq!(bench.label("placed"), "Settings of tray.kasset, read only");
    assert!(!bench.sees("placed-width-value"));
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

/// A lamp that does not stand when it is too high, and whose arm can go.
const LAMP: &str = "\
return ka.model({
version = 1,
settings = { ka.length('high', 2.5, { min = 2, max = 6 }), ka.switch('arm', true) },
make = function(s)
if s.high > 5 then error('too high to stand') end
local things = { ka.box(0.2, s.high, 0.2):move(0, s.high / 2, 0) }
if s.arm then
table.insert(things, ka.part('arm', { ka.box(1, 0.1, 0.1) }):move(0, s.high, 0))
end
return ka.part('lamp', things)
end,
})
";

/// Three lamps of one `:make`, on its third line, and a cable that hangs where they end.
const YARD: &str = "\
local lamp = require('./lamp.kasset')
return ka.model({ version = 1, settings = { ka.length('high', 3, { min = 2, max = 6 }) }, make = function(s)
local one = lamp:make({ high = s.high })
return ka.part('yard', {
ka.part('cable', { ka.box(8, 0.05, 0.05) }):move(0, s.high, 0),
one:move(-2, 0, 0):named('lamp_1'),
one:named('lamp_2'),
one:move(2, 0, 0):named('lamp_3'),
})
end })
";

const KEY: &str = "yard/lamp_2";

/// Red, higher, and without its arm.
const WORN: &str = "\
version = 1
name = \"Worn\"
model = \"lamp.kasset\"

[settings]
high = 4
arm = false

[[change]]
on = { object = \"lamp\" }
tint = \"#aa0000\"
";

const WORN_FILE: &str = "kassets/variants/worn-2k4p.toml";

/// The list of the variants of the piece that is chosen: that of the assembly is the first one.
const LIST: &str = "placed-piece-variant-value";

/// The yard in its tab, with its second lamp chosen.
fn yard(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    yard_of(&[("yard.kasset", YARD), ("lamp.kasset", LAMP)], cx)
}

/// The same for this script of the yard. The lamp has a variant.
fn yard_with_worn(text: &str, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let files = [
        ("yard.kasset", text),
        ("lamp.kasset", LAMP),
        (WORN_FILE, WORN),
    ];
    yard_of(&files, cx)
}

fn yard_of(files: &[(&str, &str)], cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = trusted(files, cx);
    bench.wait("a model", |bench| bench.shown().is_some());
    let row = bench.read(|library| {
        let rows = (0..library.rows.len()).filter_map(|at| Some((at, library.rows.get(at)?)));
        let mut rows = rows.map(|(at, row)| (at, row.name.clone()));
        rows.find(|(_, name)| name.as_str() == "yard")
            .map(|it| it.0)
    });
    let row = row.expect("the yard is listed");
    bench.library.update(&mut bench.cx, |library, cx| {
        library.show(row, How::Alone, cx);
    });
    bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    bench.resize(1500.0, 1200.0);
    bench.enters();
    bench.rests();
    assert_eq!(bench.tabs(), (vec!["yard".to_owned()], 1));
    bench.choose_named("lamp_2");
    (bench, folder)
}

/// The settings that a hand gives a piece, as the script writes them.
fn high_of(choices: &Choices) -> f64 {
    match choices.get("high") {
        Some(Given::Number(high)) => *high,
        other => panic!("{other:?}"),
    }
}

impl Bench {
    /// A hand moves the height of the piece that is chosen through these shares of its line.
    fn drags_the_piece(&mut self, shares: &[f32]) {
        let none = Modifiers::none();
        let mut last = None;
        for share in shares {
            let id = SharedString::from("placed-high-value-track");
            let bounds = self.cx.update(|window, _| window.find(id).bounds());
            let across = bounds.left() + bounds.size.width * *share;
            let at = gpui_kit::point(across, bounds.center().y);
            if last.is_none() {
                self.cx.simulate_mouse_move(at, None, none);
                self.cx.simulate_mouse_down(at, MouseButton::Left, none);
            }
            self.cx.simulate_mouse_move(at, MouseButton::Left, none);
            self.cx.run_until_parked();
            last = Some(at);
        }
        let at = last.expect("a share");
        self.cx.simulate_mouse_up(at, MouseButton::Left, none);
        self.rests();
    }

    /// What is tried on the settings of the second lamp.
    fn on_lamp(&self) -> Choices {
        let tried = self.tried();
        let on_lamp = tried.placed().get(KEY).cloned();
        on_lamp.unwrap_or_default().settings
    }

    /// How high each lamp of the model that is shown was made.
    fn highs(&self) -> Vec<f64> {
        self.library.read_with(&self.cx, |library, cx| {
            let facts = &library.view.read(cx).shown().expect("a model").facts;
            let sources = facts.sources.as_deref().unwrap_or_default();
            let given = facts.parts.iter().filter_map(|part| {
                let with = &sources[part.source?].made_with;
                let at = with.settings.iter().position(|it| it.name == "high")?;
                let is_lamp = part.path.contains("lamp_");
                match (&with.values[at].value, is_lamp) {
                    (Given::Number(high), true) => Some(*high),
                    _ => None,
                }
            });
            given.collect()
        })
    }

    /// Keeps the yard with other lamps as `Blue`, which it wears.
    fn keeps_blue(&mut self, file: &Path) -> Variant {
        self.click_row(0);
        self.drags("high", &[0.6]);
        self.keeps("part-keep", "Blue");
        self.rests();
        the_only(file)
    }

    /// Takes back the last thing that was done to the project, whatever was tried since.
    fn takes_back(&mut self) {
        self.library.update(&mut self.cx, Library::undo);
        self.rests();
    }

    fn line_copied(&self) -> Option<String> {
        self.cx.read_from_clipboard().and_then(|item| item.text())
    }

    /// What the question of a tab that is closed says.
    fn asks_of_the_tab(&self) -> String {
        self.read(|library| library.closing.sentence())
    }
}

#[gpui_kit::test]
fn one_occurrence_is_tried_with_other_settings_in_its_place(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(cx);
    let before = content(&folder);
    assert_eq!(bench.highs(), [3.0; 3]);
    assert!(!bench.sees("placed-write") && !bench.sees("placed-high-back"));
    bench.drags_the_piece(&[0.4, 0.45, 0.5]);
    let high = high_of(&bench.on_lamp());
    assert!(high > 3.0 && high < 5.0, "{high}");
    assert_eq!(bench.highs(), [3.0, high, 3.0]);
    assert!(bench.label("placed-high").ends_with(", tried"));
    assert_eq!(bench.label("placed"), "Settings of lamp.kasset, 1 changed");

    // A part of it goes: the lamp is still the one that is chosen.
    bench.click("placed-arm-value");
    bench.rests();
    assert_eq!(bench.label("placed"), "Settings of lamp.kasset, 2 changed");
    let line = format!("lamp:make({{ high = {high}, arm = false }})");
    assert_eq!(bench.label("placed-write"), line);
    bench.click("placed-copy");
    assert_eq!(bench.line_copied(), Some(line));
    let said = bench.toasts().pop().unwrap_or_default();
    let where_to = "yard.kasset:3 places 3 of them: give lamp_2 its own.";
    assert_eq!(said, format!("The line is copied | {where_to}"));
    // The settings of the yard are not touched, and nothing is written in the project.
    assert!(bench.choices().is_empty());
    assert_eq!(content(&folder), before);
}

/// The text of the yard where the script calls the lamp `light`, and where the second one is placed on a line of
/// its own, the seventh, by this call.
fn light_yard(second: &str) -> String {
    YARD.replace("local lamp = require", "local light = require")
        .replace("local one = lamp:make(", "local one = light:make(")
        .replace("one:named('lamp_2')", second)
}

/// That yard in its tab, with its second lamp chosen.
fn yard_of_light(second: &str, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    yard_of(
        &[("yard.kasset", &*light_yard(second)), ("lamp.kasset", LAMP)],
        cx,
    )
}

#[gpui_kit::test]
fn the_line_to_copy_uses_the_name_that_the_script_gives_the_model(cx: &mut TestAppContext) {
    let (mut bench, _) = yard_of_light("light:make({ high = s.high }):named('lamp_2')", cx);
    bench.drags_the_piece(&[0.5]);
    let high = high_of(&bench.on_lamp());
    let line = format!("light:make({{ high = {high} }})");
    assert_eq!(bench.label("placed-write"), line);
    assert!(!bench.sees("placed-write-unnamed"));
    bench.click("placed-copy");
    assert_eq!(bench.line_copied(), Some(line));
    let said = bench.toasts().pop().unwrap_or_default();
    assert_eq!(said, "The line is copied | It goes in yard.kasset, line 7.");
}

#[gpui_kit::test]
fn a_line_to_copy_of_a_model_without_a_name_says_so(cx: &mut TestAppContext) {
    let second = "require('./lamp.kasset'):make({ high = s.high }):named('lamp_2')";
    let (mut bench, _) = yard_of_light(second, cx);
    bench.drags_the_piece(&[0.5]);
    let high = high_of(&bench.on_lamp());
    // The line has what can be told, and says what is to be written before it.
    let line = format!(":make({{ high = {high} }})");
    assert_eq!(bench.label("placed-write"), line);
    let put = "Put the name that the script gives the model before it";
    assert_eq!(bench.label("placed-write-unnamed"), put);
    bench.click("placed-copy");
    assert_eq!(bench.line_copied(), Some(line));
    let said = bench.toasts().pop().unwrap_or_default();
    let where_to = "It goes in yard.kasset, line 7.";
    assert_eq!(said, format!("The line is copied | {put}. {where_to}"));
}

#[gpui_kit::test]
fn a_long_line_to_copy_is_cut_at_its_end(cx: &mut TestAppContext) {
    let name = "the_light_that_stands_by_the_gate_of_the_yard_over_the_crates";
    let second = format!("{name}:make({{ high = s.high }}):named('lamp_2')");
    // Its name is given on the first line, which keeps the lamp on the seventh.
    let first = "local light = require('./lamp.kasset')";
    let text = light_yard(&second).replace(first, &format!("{first} local {name} = light"));
    let (mut bench, _) = yard_of(&[("yard.kasset", &*text), ("lamp.kasset", LAMP)], cx);
    bench.drags_the_piece(&[0.5]);
    let high = high_of(&bench.on_lamp());
    let line = format!("{name}:make({{ high = {high} }})");
    assert_eq!(bench.label("placed-write"), line);
    // Cut in its middle, the kit drew what it kept of both ends, and the line read as a setting that does not
    // exist. Cut at its end, it starts as it is written, and stops before the button that copies it.
    assert!(!bench.sees("placed-write-call-shown"));
    let [call, copy] = ["placed-write", "placed-copy"].map(|id| {
        let id = SharedString::from(id);
        bench.cx.update(|window, _| window.find(id).bounds())
    });
    assert!(call.right() <= copy.left(), "{call:?} {copy:?}");
}

#[gpui_kit::test]
fn what_is_tried_on_a_piece_is_kept_without_the_script(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(cx);
    let before = content(&folder);
    assert!(!bench.sees("placed-keep"));
    bench.drags_the_piece(&[0.5]);
    let high = high_of(&bench.on_lamp());
    // The line for the script stays, below.
    assert!(bench.top_of("placed-keep") < bench.top_of("placed-write"));
    bench.click("placed-keep");
    bench.rests();
    // It is not tried any more, and is seen as it was.
    assert!(bench.tried().is_empty());
    assert_eq!(bench.highs(), [3.0, high, 3.0]);
    let kept = format!(
        "version = 1\n\n[[placed]]\nkey = \"yard/lamp_2\"\nsettings = {{ high = {high} }}\n\
         was = [0, 0, 0]\n"
    );
    assert_eq!(unsaved(&bench, &folder).as_ref(), Some(&kept));
    assert_eq!(content(&folder), before);
    let said = bench.label("placed-high");
    assert!(said.ends_with(", kept in yard.placed.toml"), "{said}");
    let note = "1 kept in yard.placed.toml, over what yard.kasset gives.";
    assert_eq!(bench.label("placed-note"), note);
    assert!(!bench.sees("placed-write") && !bench.sees("placed-keep"));

    // One step, for the text and for what was tried.
    bench.press("ctrl-z");
    bench.rests();
    assert_eq!(high_of(&bench.on_lamp()), high);
    assert_eq!(unsaved(&bench, &folder), None);
    assert_eq!(bench.highs(), [3.0, high, 3.0]);
    bench.press("ctrl-shift-z");
    bench.rests();
    assert!(bench.tried().is_empty());
    assert_eq!(unsaved(&bench, &folder).as_ref(), Some(&kept));
    assert_eq!(bench.highs(), [3.0, high, 3.0]);

    // Saved, the script has the line that asks for the text, and nothing of the lamp.
    bench.click("places-save");
    bench.rests();
    let read = |name: &str| fs::read_to_string(folder.join(name)).unwrap();
    assert_eq!(read("yard.placed.toml"), kept);
    let script = read("yard.kasset");
    assert!(
        script.contains("placed = \"./yard.placed.toml\""),
        "{script}"
    );
    assert!(script.contains("lamp:make({ high = s.high })"), "{script}");
}

/// The yard, that asks for its places.
fn yard_with_places() -> String {
    YARD.replace(
        "version = 1,",
        "version = 1, placed = './yard.placed.toml',",
    )
}

#[gpui_kit::test]
fn a_piece_stays_where_it_is_seen_once_it_is_kept(cx: &mut TestAppContext) {
    let text = yard_with_places();
    // Its root is at half its height, and its foot on the ground.
    let lamp = LAMP
        .replace("s.high, 0.2):move(0, s.high / 2, 0)", "s.high, 0.2)")
        .replace(
            "return ka.part('lamp', things)",
            "return ka.part('lamp', things):move(0, s.high / 2, 0)",
        );
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/lamp_2\"\nat = [1, 1.5, 0]\n\
                  was = [0, 1.5, 0]\n";
    let files = [
        ("yard.kasset", &*text),
        ("lamp.kasset", &*lamp),
        ("yard.placed.toml", places),
    ];
    let (mut bench, folder) = yard_of(&files, cx);
    bench.drags_the_piece(&[0.5]);
    let high = high_of(&bench.on_lamp());
    let seen = pivot(&bench, "lamp_2");
    assert!((f64::from(seen.y) - high / 2.0).abs() < 1e-3, "{seen}");
    let is_there = |bench: &Bench| pivot(bench, "lamp_2").distance(seen) < 1e-3;

    bench.click("placed-keep");
    bench.rests();
    assert!(bench.tried().is_empty());
    assert_eq!(bench.highs(), [3.0, high, 3.0]);
    assert!(is_there(&bench), "{}", pivot(&bench, "lamp_2"));
    // One step, for its place too.
    bench.press("ctrl-z");
    bench.rests();
    assert_eq!(unsaved(&bench, &folder), None);
    assert_eq!(high_of(&bench.on_lamp()), high);
    assert!(is_there(&bench), "{}", pivot(&bench, "lamp_2"));
}

#[gpui_kit::test]
fn a_table_of_settings_alone_says_where_the_script_itself_puts_its_piece(cx: &mut TestAppContext) {
    let text = yard_with_places();
    // Its root is at half its height: what is kept raises it.
    let lamp = LAMP
        .replace("s.high, 0.2):move(0, s.high / 2, 0)", "s.high, 0.2)")
        .replace(
            "return ka.part('lamp', things)",
            "return ka.part('lamp', things):move(0, s.high / 2, 0)",
        );
    let files = [
        ("yard.kasset", &*text),
        ("lamp.kasset", &*lamp),
        ("yard.placed.toml", "version = 1\n"),
    ];
    let (mut bench, folder) = yard_of(&files, cx);
    bench.drags_the_piece(&[0.5]);
    let high = high_of(&bench.on_lamp());
    bench.click("placed-keep");
    bench.rests();
    // As `ka place yard.kasset yard/lamp_2 --setting high=…` writes it.
    let kept = format!(
        "version = 1\n\n[[placed]]\nkey = \"yard/lamp_2\"\nsettings = {{ high = {high} }}\n\
         was = [0, 1.5, 0]\n"
    );
    assert_eq!(unsaved(&bench, &folder), Some(kept));
}

#[gpui_kit::test]
fn a_piece_whose_settings_raise_it_says_where_the_script_itself_puts_it_as_it_moves(
    cx: &mut TestAppContext,
) {
    let text = yard_with_places();
    let lamp = LAMP
        .replace("s.high, 0.2):move(0, s.high / 2, 0)", "s.high, 0.2)")
        .replace(
            "return ka.part('lamp', things)",
            "return ka.part('lamp', things):move(0, s.high / 2, 0)",
        );
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/lamp_2\"\nsettings = { high = 4 }\n\
                  was = [0, 1.5, 0]\n";
    let files = [
        ("yard.kasset", &*text),
        ("lamp.kasset", &*lamp),
        ("yard.placed.toml", places),
    ];
    let (mut bench, folder) = yard_of(&files, cx);
    enters(&mut bench);
    bench.library.update(&mut bench.cx, |library, cx| {
        let view = library.view.clone();
        view.update(cx, |view, cx| view.steps_x(KEY, 1.0, cx));
    });
    bench.rests();
    // As `ka place yard.kasset yard/lamp_2 --at 1,2,0` writes it: not where the kept height raised it.
    let moved = format!("{places}at = [1, 2, 0]\n");
    assert_eq!(unsaved(&bench, &folder), Some(moved));
}

#[gpui_kit::test]
fn the_panel_says_what_a_piece_is_made_with(cx: &mut TestAppContext) {
    let text = yard_with_places();
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/lamp_2\"\nvariant = \"gone-1a2b\"\n\
                  settings = { high = 4, wide = 2 }\n";
    let files = [
        ("yard.kasset", &*text),
        ("lamp.kasset", LAMP),
        (WORN_FILE, WORN),
        ("yard.placed.toml", places),
    ];
    let (mut bench, _) = yard_of(&files, cx);
    // What the lamp does not have is in the text all the same, and a variant that is not there is not.
    let note = "2 kept in yard.placed.toml, over what yard.kasset gives.";
    assert_eq!(bench.label("placed-note"), note);
    let high = "High, 4.00 m, kept in yard.placed.toml";
    assert_eq!(bench.label("placed-high"), high);
    assert_eq!(bench.label("placed-piece-variant"), "Variant, As placed");
}

#[gpui_kit::test]
fn a_piece_that_goes_home_is_still_made_with_what_was_kept(cx: &mut TestAppContext) {
    let text = yard_with_places();
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/lamp_2\"\nat = [1, 0, 0]\n\
                  was = [0, 0, 0]\nsettings = { high = 4 }\n";
    let files = [
        ("yard.kasset", &*text),
        ("lamp.kasset", LAMP),
        ("yard.placed.toml", places),
    ];
    let (mut bench, folder) = yard_of(&files, cx);
    assert_eq!(bench.highs(), [3.0, 4.0, 3.0]);
    enters(&mut bench);
    bench.library.update(&mut bench.cx, |library, cx| {
        let view = library.view.clone();
        view.update(cx, |view, cx| view.steps_x(KEY, 0.0, cx));
    });
    bench.rests();
    // Its place is that of its script again: what it is made with is left, and where that was.
    let home = places.replace("at = [1, 0, 0]\n", "");
    assert_eq!(unsaved(&bench, &folder), Some(home));
    assert_eq!(bench.highs(), [3.0, 4.0, 3.0]);
}

#[gpui_kit::test]
fn the_others_of_its_source_stay_as_they_are(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(cx);
    bench.drags_the_piece(&[0.5]);
    let high = high_of(&bench.on_lamp());
    assert_eq!(bench.highs(), [3.0, high, 3.0]);
    let placed = bench.tried().placed().len();
    assert_eq!(placed, 1);
    for other in ["lamp_1", "lamp_3"] {
        bench.choose_named(other);
        assert_eq!(bench.label("placed"), "Settings of lamp.kasset");
        let said = "High, 3.00 m, given by yard.kasset";
        assert_eq!(bench.label("placed-high"), said);
        assert!(!bench.sees("placed-write"), "{other}");
    }
}

#[gpui_kit::test]
fn what_the_assembly_computed_does_not_follow_and_it_is_said(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(cx);
    let note = "1 given by yard.kasset, the others as written.";
    assert_eq!(bench.label("placed-note"), note);
    bench.drags_the_piece(&[0.5]);
    let note = "Only here: yard.kasset does not follow.";
    assert_eq!(bench.label("placed-note"), note);
    // What it computed from what it gave is still of that.
    let given = bench.library.read_with(&bench.cx, |library, cx| {
        let shown = library.view.read(cx).shown().cloned().expect("a model");
        let Some(Ok(again)) = shown.settings.tried.get(KEY) else {
            panic!("the lamp was not made again");
        };
        again.given.values[0].value.clone()
    });
    assert_eq!(given, Given::Number(3.0));
}

#[gpui_kit::test]
fn a_trial_of_an_occurrence_is_undone(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(cx);
    bench.drags_the_piece(&[0.3, 0.4, 0.5]);
    let high = high_of(&bench.on_lamp());
    bench.click("placed-arm-value");
    bench.rests();
    assert_eq!(bench.on_lamp().len(), 2);
    // One gesture is one step, whatever its shares.
    bench.press("ctrl-z");
    bench.rests();
    assert_eq!(
        (bench.on_lamp().len(), high_of(&bench.on_lamp())),
        (1, high)
    );
    bench.press("ctrl-z");
    bench.rests();
    assert!(bench.tried().is_empty() && !bench.sees("part-unkept"));
    assert_eq!(bench.highs(), [3.0; 3]);
    bench.press("ctrl-shift-z");
    bench.rests();
    assert_eq!(bench.highs(), [3.0, high, 3.0]);

    // The arrow gives one back, and the menu all those of the lamp.
    bench.click("placed-high-back");
    bench.rests();
    assert!(bench.tried().is_empty());
    bench.press("ctrl-z");
    bench.rests();
    bench.click("placed-arm-value");
    bench.rests();
    bench.click("placed-menu");
    bench.click("placed-as-placed");
    bench.rests();
    assert!(bench.tried().is_empty());
    assert_eq!(bench.highs(), [3.0; 3]);
}

#[gpui_kit::test]
fn what_is_tried_on_a_piece_goes_on_after_a_keep(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(cx);
    let file = folder.join("yard.kasset");
    bench.drags_the_piece(&[0.5]);
    let on_lamp = bench.on_lamp();
    let high = high_of(&on_lamp);
    // Alone, there is nothing to keep, and it is said to be tried.
    let foot = "Not kept, 1 setting of lamp_2 changed: lamp_2: High";
    assert_eq!(bench.label("part-unkept"), foot);
    assert!(!bench.sees("part-keep") && bench.is_dotted(&file));
    bench.press("ctrl-s");
    assert!(!bench.sees("part-name-field"));

    // With a setting of the yard, that one is kept, and the lamp is still tried on the variant.
    bench.click_row(0);
    bench.drags("high", &[0.6]);
    let all = bench.number("high");
    let before = bench.tried();
    bench.keeps("part-keep", "Tall");
    bench.rests();
    let tall = the_only(&file);
    assert_eq!(tall.changes, before.without_placed());
    assert!(tall.changes.placed().is_empty());
    assert_eq!(bench.worn(), "Variant: Tall, changed");
    assert_eq!(
        (bench.on_lamp(), bench.highs()),
        (on_lamp.clone(), vec![all, high, all])
    );
    let said = bench.toasts().pop().unwrap_or_default();
    let still = "lamp_2 is still tried: only yard.kasset or its places can keep it.";
    assert!(
        said.starts_with("Tall kept") && said.ends_with(still),
        "{said}"
    );
    assert!(!bench.sees("part-keep"));

    // It waits on the variant while the model wears something else.
    bench.wears(None);
    bench.rests();
    assert!(bench.tried().is_empty());
    assert_eq!(bench.highs(), [3.0; 3]);
    bench.wears(Some(&tall));
    bench.rests();
    assert_eq!(
        (bench.on_lamp(), bench.highs()),
        (on_lamp, vec![all, high, all])
    );

    // Taken back, all of it is tried again where it was.
    bench.press("ctrl-z");
    bench.rests();
    assert!(variants(&file).is_empty());
    assert_eq!(bench.tried(), before);
    // Of the trials, only that of the model is left.
    bench.rest();
    assert_eq!(super::kept::files(&bench.home), 1);
}

#[gpui_kit::test]
fn closing_a_tab_with_a_piece_that_is_tried_gives_its_line(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(cx);
    let file = folder.join("yard.kasset");
    bench.drags_the_piece(&[0.5]);
    let tried = bench.tried();
    let line = bench.label("placed-write");
    bench.press("ctrl-w");
    // No name is asked, and nothing is said to keep it: it is left.
    assert_eq!(bench.label("leave-action"), "Leave it");
    assert!(!bench.sees("leave-field"));
    assert_eq!(bench.label("leave-write-0"), line);
    let asked = "Not kept: 1 setting of lamp_2. No variant keeps lamp_2: use \"Keep beside its place\", or write \
                 its line in yard.kasset. Left as it is, it is there the next time.";
    assert_eq!(bench.asks_of_the_tab(), asked);
    bench.click("leave-copy-0");
    assert_eq!(bench.line_copied(), Some(line));
    bench.click("leave-action");
    assert!(bench.tabs().0.is_empty() && bench.is_dotted(&file));
    assert!(variants(&file).is_empty());
    assert_eq!(bench.tried(), tried);

    // With a setting of the yard, that one is kept, and the lamp waits on the variant.
    bench.enters();
    bench.rests();
    bench.click_row(0);
    bench.drags("high", &[0.6]);
    let before = bench.tried();
    bench.press("ctrl-w");
    bench.write("Tall");
    bench.press("enter");
    bench.rests();
    assert!(bench.tabs().0.is_empty());
    assert_eq!(the_only(&file).changes, before.without_placed());
    let tried = bench.tried();
    assert_eq!(tried.placed(), before.placed());
    let said = bench.toasts().pop().unwrap_or_default();
    assert!(said.contains("lamp_2 is still tried"), "{said}");
    assert!(bench.is_dotted(&file));
}

#[gpui_kit::test]
fn an_export_says_that_a_piece_is_left_out(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(cx);
    bench.drags_the_piece(&[0.5]);
    let tried = bench.tried();
    bench.click("export-pill");
    // There is nothing to keep first.
    assert_eq!(bench.label("export-do"), "Export");
    let notice = "lamp_2 is exported as yard.kasset makes it, without what is tried.";
    assert_eq!(bench.label("export-notice"), notice);
    bench.click("export-do");
    let file = folder.join("yard.glb");
    bench.wait("the export", |_| file.is_file());
    bench.settle();
    let made = Folder::open(&folder).unwrap();
    let made = kassets_core::read_model(&made, &file, &Limits::default());
    // As high as the yard makes its lamps, with half of an arm.
    let high = made.unwrap().model.bounds().unwrap().size().y;
    assert!((high - 3.05).abs() < 0.01, "{high}");
    assert_eq!(bench.tried(), tried);
}

#[gpui_kit::test]
fn a_piece_that_is_refused_leaves_the_last_model(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(cx);
    bench.drags_the_piece(&[0.4]);
    let high = high_of(&bench.on_lamp());
    bench.drags_the_piece(&[0.98]);
    assert!(high_of(&bench.on_lamp()) > 5.0);
    let (title, what) = bench.wrong().expect("nothing is said");
    assert_eq!(
        title,
        "lamp_2 is not made with this: this is the last model it gave"
    );
    assert!(what.contains("oo high to stand"), "{what}");
    assert_eq!(bench.highs(), [3.0, high, 3.0]);
    // The line of a value that is refused is not given.
    assert!(!bench.sees("placed-write"));
    bench.click("wrong-as-placed");
    bench.rests();
    assert_eq!(bench.wrong(), None);
    assert_eq!(bench.tried(), Changes::default());
    assert_eq!(bench.highs(), [3.0; 3]);
}

#[gpui_kit::test]
fn a_piece_that_the_assembly_has_no_more_is_said_and_let_go_of(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(cx);
    bench.drags_the_piece(&[0.5]);
    let tried = bench.tried();
    let first = bench.reading();
    let other = YARD.replace("'lamp_2'", "'lamp_b'");
    bench.save(&folder.join("yard.kasset"), &other);
    bench.wait_for_another(first);
    bench.rests();
    bench.wait("what is gone", |bench| {
        bench.read(|library| library.making.is_at_rest())
    });
    bench.settle();
    // It is said, and nothing takes it away by itself.
    assert!(bench.sees("waits"), "nothing says that the lamp is gone");
    assert_eq!(bench.tried(), tried);
    bench.click("waits");
    bench.click("waits-let-go-0");
    bench.rests();
    assert!(bench.tried().is_empty() && !bench.sees("waits"));
    bench.press("ctrl-z");
    bench.rests();
    assert_eq!(bench.tried(), tried);

    // One that is there, and that no `:make` gives, is said too.
    let first = bench.reading();
    let other = YARD.replace(
        "one:named('lamp_2')",
        "ka.part('lamp_2', { ka.box(1, 1, 1) })",
    );
    bench.save(&folder.join("yard.kasset"), &other);
    bench.wait_for_another(first);
    bench.rests();
    assert!(
        bench.sees("waits"),
        "nothing says that the lamp has no setting"
    );
    assert_eq!(bench.tried(), tried);
}

/// The line that asks which of the two stays, over the picture.
const ASKS: &str = "variant-moved";

/// Another program gives this height to the lamps of a variant of the yard.
fn another_writes(file: &Path, variant: &Variant, high: f64) -> Changes {
    let mut choices = Choices::default();
    choices.put("high", Some(Given::Number(high)), &[]);
    let mut theirs = Changes::default();
    theirs.put_choices(choices);
    let folder = Folder::open(file.parent().unwrap()).unwrap();
    let project = Variants::of(&folder).unwrap();
    let as_it_is = project.open(&variant.file).unwrap();
    project.keep_over(&as_it_is, &theirs).unwrap();
    theirs
}

/// Another window on the yard, which wears this variant.
fn starts_again(home: TempDir, folder: &Path, variant: &Variant, cx: &mut TestAppContext) -> Bench {
    let mut bench = Bench::starts_scripts(home, folder, cx);
    bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    bench.resize(1500.0, 1200.0);
    bench.rests();
    bench.wears(Some(variant));
    bench.rests();
    bench
}

#[gpui_kit::test]
fn a_variant_that_is_kept_over_has_its_own_pieces_still(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(cx);
    let file = folder.join("yard.kasset");
    let blue = bench.keeps_blue(&file);
    bench.choose_named("lamp_2");
    bench.drags_the_piece(&[0.5]);
    let on_blue = bench.on_lamp();
    bench.wears(None);
    bench.rests();
    bench.click_row(0);
    bench.drags("high", &[0.45]);
    bench.choose_named("lamp_3");
    bench.drags_the_piece(&[0.7]);
    let on_model = bench.tried();
    assert!(!on_model.placed().contains_key(KEY) && on_model.placed().len() == 1);

    // The question of a tab does not write over it.
    bench.press("ctrl-w");
    bench.write("blue");
    assert!(bench.sees("leave-waits"));
    bench.press("enter");
    assert!(bench.is_asked());
    assert_eq!(the_only(&file).changes, blue.changes);
    bench.press("escape");

    // At the foot of the panel, the pieces of both go on, and it is said.
    bench.keeps("part-keep", "Blue");
    bench.rests();
    assert_eq!(the_only(&file).changes, on_model.without_placed());
    let mut both = on_model.placed().clone();
    both.insert(KEY.to_owned(), on_blue.clone().into());
    assert_eq!(bench.tried(), on_model.with_placed(&both));
    let said = bench.toasts().pop().unwrap_or_default();
    assert!(said.contains("lamp_2, lamp_3 are still tried"), "{said}");

    // Taken back, each is where it was, as it is now.
    bench.choose_named("lamp_2");
    // Far from the notch of what the yard gives, on which a drag stops.
    bench.drags_the_piece(&[0.2]);
    let now = bench.on_lamp();
    assert!(high_of(&now) < high_of(&on_blue));
    bench.takes_back();
    assert_eq!(bench.tried(), on_model);
    assert_eq!(the_only(&file).changes, blue.changes);
    bench.wears(Some(&blue));
    bench.rests();
    let mut own = Changes::default();
    own.put_placed(KEY, now.into());
    assert_eq!(bench.tried(), blue.changes.with_placed(own.placed()));
    bench.rest();
    assert_eq!(super::kept::files(&bench.home), 2);
    bench.press("ctrl-z");
    bench.rests();
    assert_eq!(bench.on_lamp(), on_blue);
}

#[gpui_kit::test]
fn a_piece_that_changed_since_a_keep_comes_back_as_it_is(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(cx);
    let file = folder.join("yard.kasset");
    bench.drags_the_piece(&[0.5]);
    bench.click_row(0);
    bench.drags("high", &[0.6]);
    let before = bench.tried();
    bench.keeps("part-keep", "Tall");
    bench.rests();
    bench.choose_named("lamp_2");
    bench.drags_the_piece(&[0.4]);
    let now = bench.tried();
    assert_ne!(now.placed(), before.placed());

    bench.takes_back();
    assert!(variants(&file).is_empty());
    assert_eq!(bench.tried(), before.with_placed(now.placed()));
    // That alone is one more step.
    bench.press("ctrl-z");
    bench.rests();
    assert_eq!(bench.tried(), before);
}

#[gpui_kit::test]
fn a_piece_tried_since_a_keep_waits_with_the_rest_when_its_variant_is_gone(
    cx: &mut TestAppContext,
) {
    let (mut bench, folder) = yard(cx);
    let file = folder.join("yard.kasset");
    let blue = bench.keeps_blue(&file);
    bench.choose_named("lamp_2");
    bench.drags_the_piece(&[0.5]);
    bench.click_row(0);
    bench.drags("high", &[0.3]);
    bench.keeps("part-as-new", "Tall");
    bench.rests();
    fs::remove_file(path_of(&file, &blue)).unwrap();
    bench.variants_changed();
    bench.rests();
    bench.choose_named("lamp_3");
    bench.drags_the_piece(&[0.7]);
    let tried = bench.tried();
    assert_eq!(tried.placed().len(), 2);

    // What was tried on Blue goes back there, as it is now: it waits, as Blue is not there.
    bench.takes_back();
    assert!(variants(&file).is_empty());
    bench.rest();
    let disk = bench.read(|library| library.back.disk());
    let disk = disk.expect("the trials are kept");
    let waits = disk.waits(&Folder::open(&folder).unwrap(), &file);
    assert_eq!(waits, [(blue.file, tried)]);
}

#[gpui_kit::test]
fn a_variant_that_is_taken_keeps_its_pieces_and_is_not_asked_again(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(cx);
    let file = folder.join("yard.kasset");
    let blue = bench.keeps_blue(&file);
    bench.choose_named("lamp_2");
    bench.drags_the_piece(&[0.5]);
    bench.click_row(0);
    bench.drags("high", &[0.3]);
    let tried = bench.tried();
    bench.rest();
    let home = bench.close();
    let theirs = another_writes(&file, &blue, 4.5);

    let mut bench = starts_again(home, &folder, &blue, cx);
    assert_eq!(bench.tried(), tried);
    assert!(bench.sees(ASKS), "nothing is asked");
    bench.click("variant-take");
    bench.rests();
    assert_eq!(bench.tried(), theirs.with_placed(tried.placed()));
    assert!(!bench.sees(ASKS) && !bench.sees("part-keep"));
    // What is tried next is tried on what they wrote.
    bench.click_row(0);
    bench.drags("high", &[0.3]);
    let tried = bench.tried();
    bench.rest();

    let mut bench = starts_again(bench.close(), &folder, &blue, cx);
    assert_eq!(bench.tried(), tried);
    assert!(!bench.sees(ASKS), "it is asked again");
}

#[gpui_kit::test]
fn a_variant_changed_under_a_piece_alone_is_no_question(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(cx);
    let file = folder.join("yard.kasset");
    let blue = bench.keeps_blue(&file);
    bench.choose_named("lamp_2");
    bench.drags_the_piece(&[0.5]);
    let on_lamp = bench.on_lamp();
    let high = high_of(&on_lamp);
    let placed = bench.tried().placed().clone();
    bench.rest();

    // Theirs is seen, with the lamp that is still tried.
    let theirs = another_writes(&file, &blue, 4.5);
    bench.variants_changed();
    bench.rests();
    assert_eq!(bench.tried(), theirs.with_placed(&placed));
    assert_eq!(bench.highs(), [4.5, high, 4.5]);
    assert!(!bench.sees(ASKS) && !bench.sees("part-keep"));
    assert_eq!(bench.worn(), "Variant: Blue, changed");
    bench.rest();

    // So it is when the window was closed.
    let home = bench.close();
    let theirs = another_writes(&file, &blue, 3.5);
    let mut bench = starts_again(home, &folder, &blue, cx);
    assert_eq!(bench.tried(), theirs.with_placed(&placed));
    assert_eq!(bench.highs(), [3.5, high, 3.5]);
    assert!(!bench.sees(ASKS) && !bench.sees("part-keep"));
}

#[gpui_kit::test]
fn a_piece_that_is_thrown_away_comes_back_with_its_tab(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(cx);
    let file = folder.join("yard.kasset");
    bench.drags_the_piece(&[0.5]);
    let tried = bench.tried();
    bench.press("ctrl-w");
    bench.click("leave-danger");
    assert!(bench.tabs().0.is_empty() && bench.tried().is_empty());
    assert!(!bench.is_dotted(&file));
    bench.rest();
    assert_eq!(super::kept::files(&bench.home), 0);

    bench.takes_back();
    assert_eq!(bench.tabs().0, ["yard"]);
    assert_eq!(bench.tried(), tried);
    bench.rest();
    assert_eq!(super::kept::files(&bench.home), 1);
}

#[gpui_kit::test]
fn a_piece_goes_with_its_variant_and_comes_back(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(cx);
    let file = folder.join("yard.kasset");
    let blue = bench.keeps_blue(&file);
    bench.choose_named("lamp_2");
    bench.drags_the_piece(&[0.5]);
    let tried = bench.tried();
    bench.click("variant-pill");
    bench.press("delete");
    bench.rests();
    assert!(variants(&file).is_empty() && bench.tried().is_empty());
    bench.takes_back();
    assert_eq!(bench.worn(), "Variant: Blue, changed");
    assert_eq!(bench.tried(), tried);

    // Taken away by another program, it leaves the piece to the model.
    bench.rest();
    fs::remove_file(path_of(&file, &blue)).unwrap();
    bench.variants_changed();
    bench.rests();
    assert_eq!(bench.tried(), tried);
    assert!(bench.is_dotted(&file));
}

impl Bench {
    /// Chooses a variant of the piece that is chosen, by its place in the list.
    fn wears_on_the_piece(&mut self, at: usize) {
        self.click(LIST);
        self.click(&format!("{LIST}-{at}"));
        self.rests();
    }

    /// The variant that is tried on the second lamp.
    fn variant_on_lamp(&self) -> TriedVariant {
        let tried = self.tried();
        let on_lamp = tried.placed().get(KEY).cloned();
        on_lamp.unwrap_or_default().variant
    }

    /// The keys of the parts that wear a variant in the model that is shown.
    fn dressed(&self) -> Vec<String> {
        self.library.read_with(&self.cx, |library, cx| {
            let facts = &library.view.read(cx).shown().expect("a model").facts;
            let sources = facts.sources.as_deref().unwrap_or_default();
            let all = facts.parts.iter().filter(|part| {
                let source = part.source.map(|it| &sources[it]);
                source.is_some_and(|source| source.variant.is_some())
            });
            all.map(|part| part.path.clone()).collect()
        })
    }
}

fn worn() -> TriedVariant {
    TriedVariant::Named("worn-2k4p".into())
}

#[gpui_kit::test]
fn another_variant_is_tried_on_one_occurrence(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_with_worn(YARD, cx);
    let before = content(&folder);
    // The first line of the section.
    assert_eq!(bench.label("placed-piece-variant"), "Variant, As placed");
    assert!(bench.top_of("placed-piece-variant") < bench.top_of("placed-high"));
    bench.wears_on_the_piece(1);
    assert_eq!(bench.variant_on_lamp(), worn());
    assert_eq!(bench.dressed(), [KEY]);
    assert_eq!(bench.label("placed-piece-variant"), "Variant, Worn, tried");
    assert_eq!(bench.label("placed"), "Settings of lamp.kasset, 1 changed");
    // What the yard gave goes over the variant, which goes over the script.
    assert_eq!(bench.highs(), [3.0; 3]);
    let said = "High, 3.00 m, given by yard.kasset";
    assert_eq!(bench.label("placed-high"), said);
    assert_eq!(bench.label("placed-arm"), "Arm, Off, from worn-2k4p");
    let line = "lamp:make({ high = 3 }, { variant = \"worn-2k4p\" })";
    assert_eq!(bench.label("placed-write"), line);
    let foot = "Not kept, the variant of lamp_2 changed: lamp_2: Variant";
    assert_eq!(bench.label("part-unkept"), foot);
    assert!(!bench.sees("part-keep"));
    assert_eq!(content(&folder), before);

    // One step, and the arrow gives the one of the yard back.
    bench.press("ctrl-z");
    bench.rests();
    assert!(bench.tried().is_empty() && bench.dressed().is_empty());
    bench.press("ctrl-shift-z");
    bench.rests();
    assert_eq!(bench.dressed(), [KEY]);
    bench.click("placed-piece-variant-back");
    bench.rests();
    assert!(bench.tried().is_empty() && bench.dressed().is_empty());
}

/// The way of the trial: the keyboard comes to the title of the section, then to the list under it.
#[gpui_kit::test]
fn enter_opens_the_list_of_the_variants(cx: &mut TestAppContext) {
    let (mut bench, _) = yard_with_worn(YARD, cx);
    tabs_to(&mut bench, "placed-stop");
    bench.press("tab");
    bench.press("enter");
    assert_eq!(bench.expanded(LIST), Some(true));
    // Closed by the pointer, it keeps the keyboard.
    bench.click(LIST);
    assert_eq!(bench.expanded(LIST), Some(false));
    bench.press("space");
    assert_eq!(bench.expanded(LIST), Some(true));
    assert!(bench.tried().is_empty());
}

#[gpui_kit::test]
fn a_setting_that_is_tried_goes_over_the_variant_of_a_piece(cx: &mut TestAppContext) {
    // The yard gives this lamp nothing.
    let text = YARD.replace("one:named('lamp_2')", "lamp:make():named('lamp_2')");
    let (mut bench, _) = yard_with_worn(&text, cx);
    assert_eq!(bench.highs(), [3.0, 2.5, 3.0]);
    bench.wears_on_the_piece(1);
    assert_eq!(bench.highs(), [3.0, 4.0, 3.0]);
    let said = "High, 4.00 m, from worn-2k4p";
    assert_eq!(bench.label("placed-high"), said);
    bench.drags_the_piece(&[0.6]);
    let high = high_of(&bench.on_lamp());
    assert!(high > 4.0 && high < 5.0, "{high}");
    assert_eq!(bench.highs(), [3.0, high, 3.0]);
    assert_eq!(bench.label("placed"), "Settings of lamp.kasset, 2 changed");
    let line = format!("lamp:make({{ high = {high} }}, {{ variant = \"worn-2k4p\" }})");
    assert_eq!(bench.label("placed-write"), line);
    // Given back, it is that of the variant.
    bench.click("placed-high-back");
    bench.rests();
    assert!(bench.on_lamp().is_empty());
    assert_eq!(bench.variant_on_lamp(), worn());
    assert_eq!(bench.highs(), [3.0, 4.0, 3.0]);
}

#[gpui_kit::test]
fn a_piece_is_tried_without_its_variant(cx: &mut TestAppContext) {
    let given = "lamp:make({}, { variant = 'worn-2k4p' }):named('lamp_2')";
    let (mut bench, _) = yard_with_worn(&YARD.replace("one:named('lamp_2')", given), cx);
    assert_eq!(bench.dressed(), [KEY]);
    let said = "Variant, As placed: Worn, given by yard.kasset";
    assert_eq!(bench.label("placed-piece-variant"), said);
    bench.wears_on_the_piece(1);
    assert_eq!(bench.variant_on_lamp(), TriedVariant::Without);
    assert!(bench.dressed().is_empty());
    assert_eq!(bench.highs(), [3.0, 2.5, 3.0]);
    let said = "Variant, No variant, tried";
    assert_eq!(bench.label("placed-piece-variant"), said);
    assert_eq!(bench.label("placed-write"), "lamp:make()");
    // The one that the yard gave is the first of the list, and nothing is tried any more.
    bench.wears_on_the_piece(0);
    assert!(bench.tried().is_empty());
    assert_eq!(bench.dressed(), [KEY]);
}

#[gpui_kit::test]
fn a_variant_of_a_piece_goes_out_as_its_settings_do(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_with_worn(YARD, cx);
    let file = folder.join("yard.kasset");
    bench.wears_on_the_piece(1);
    // A tab that is closed gives the line, and the variant is left there.
    let line = bench.label("placed-write");
    bench.press("ctrl-w");
    assert_eq!(bench.label("leave-write-0"), line);
    let asked = "Not kept: the variant of lamp_2. No variant keeps lamp_2: use \"Keep beside its place\", or \
                 write its line in yard.kasset. Left as it is, it is there the next time.";
    assert_eq!(bench.asks_of_the_tab(), asked);
    bench.click("leave-action");
    assert_eq!(bench.variant_on_lamp(), worn());
    bench.enters();
    bench.rests();

    // A Keep keeps the rest, and the variant stays on what is then worn.
    bench.click_row(0);
    bench.drags("high", &[0.6]);
    let before = bench.tried();
    bench.keeps("part-keep", "Tall");
    bench.rests();
    let tall = variants(&file).into_iter().find(|it| it.name == "Tall");
    let tall = tall.expect("nothing is kept");
    assert_eq!(tall.changes, before.without_placed());
    assert_eq!(bench.variant_on_lamp(), worn());
    let said = bench.toasts().pop().unwrap_or_default();
    let still = "lamp_2 is still tried: only yard.kasset or its places can keep it.";
    assert!(said.ends_with(still), "{said}");

    // It waits on that one while another is worn.
    bench.wears(None);
    bench.rests();
    assert!(bench.tried().is_empty() && bench.dressed().is_empty());
    bench.wears(Some(&tall));
    bench.rests();
    assert_eq!(bench.dressed(), [KEY]);
    let tried = bench.tried();
    bench.rest();

    // And from one start to the next.
    let bench = starts_again(bench.close(), &folder, &tall, cx);
    assert_eq!(bench.tried(), tried);
    assert_eq!(bench.dressed(), [KEY]);
}

#[gpui_kit::test]
fn an_export_says_that_the_variant_of_a_piece_is_left_out(cx: &mut TestAppContext) {
    let given = "lamp:make():named('lamp_2')";
    let text = YARD.replace("one:named('lamp_2')", given);
    let (mut bench, folder) = yard_with_worn(&text, cx);
    bench.wears_on_the_piece(1);
    let tried = bench.tried();
    bench.click("export-pill");
    assert_eq!(bench.label("export-do"), "Export");
    let notice = "lamp_2 is exported as yard.kasset makes it, without what is tried.";
    assert_eq!(bench.label("export-notice"), notice);
    bench.click("export-do");
    let file = folder.join("yard.glb");
    bench.wait("the export", |_| file.is_file());
    bench.settle();
    // The variant would make it as high as 4.
    let made = Folder::open(&folder).unwrap();
    let made = kassets_core::read_model(&made, &file, &Limits::default());
    let high = made.unwrap().model.bounds().unwrap().size().y;
    assert!((high - 3.05).abs() < 0.01, "{high}");
    assert_eq!(bench.tried(), tried);
}

#[gpui_kit::test]
fn a_variant_that_is_gone_is_said_and_stays_tried_on_the_piece(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_with_worn(YARD, cx);
    bench.wears_on_the_piece(1);
    let tried = bench.tried();
    bench.rest();
    let home = bench.close();
    fs::remove_file(folder.join(WORN_FILE)).unwrap();

    let mut bench = Bench::starts_scripts(home, &folder, cx);
    bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    bench.resize(1500.0, 1200.0);
    bench.rests();
    // The lamp is as the yard placed it. It is said, and nothing takes it off by itself.
    assert!(bench.sees("unmet"), "nothing says that the variant is gone");
    assert!(bench.dressed().is_empty());
    assert_eq!(bench.tried(), tried);
    bench.choose_named("lamp_2");
    let said = "Variant, worn-2k4p, unavailable, tried";
    assert_eq!(bench.label("placed-piece-variant"), said);
    assert!(!bench.sees("placed-write"));
    bench.click("unmet-forget-yard/lamp_2");
    bench.rests();
    assert!(bench.tried().is_empty() && !bench.sees("unmet"));
}

#[gpui_kit::test]
fn a_value_that_mends_the_variant_of_a_piece_is_not_dropped(cx: &mut TestAppContext) {
    // The variant takes the arm away, and the lamp is not made without it.
    let stands = "if s.high > 5 then error('too high to stand') end";
    let lamp = LAMP.replace(stands, "if not s.arm then error('it has no arm') end");
    let yard = YARD.replace("one:named('lamp_2')", "lamp:make():named('lamp_2')");
    let files = [
        ("yard.kasset", &*yard),
        ("lamp.kasset", &*lamp),
        (WORN_FILE, WORN),
    ];
    let (mut bench, _) = yard_of(&files, cx);
    bench.wears_on_the_piece(1);
    assert!(bench.wrong().is_some() && bench.dressed().is_empty());

    // The last model is there, and its lamp has the arm of its script. The arrow gives nothing in its place.
    bench.click("placed-arm-value");
    bench.rests();
    assert_eq!(bench.on_lamp().get("arm"), Some(&Given::Switch(false)));
    bench.click("placed-arm-back");
    bench.rests();
    assert!(bench.on_lamp().is_empty());

    // The value of the script is the one that mends it.
    bench.click("placed-arm-value");
    bench.rests();
    bench.click("placed-arm-value");
    bench.rests();
    assert_eq!(bench.on_lamp().get("arm"), Some(&Given::Switch(true)));
    assert_eq!(bench.wrong(), None);
    assert_eq!(bench.dressed(), [KEY]);
    assert_eq!(bench.highs(), [3.0, 4.0, 3.0]);
}

#[gpui_kit::test]
fn a_variant_that_changes_on_the_disk_is_seen_on_the_piece(cx: &mut TestAppContext) {
    let text = YARD.replace("one:named('lamp_2')", "lamp:make():named('lamp_2')");
    let (mut bench, folder) = yard_with_worn(&text, cx);
    bench.wears_on_the_piece(1);
    let tried = bench.tried();
    assert_eq!(bench.highs(), [3.0, 4.0, 3.0]);

    let file = folder.join(WORN_FILE);
    let first = bench.reading();
    fs::write(&file, WORN.replace("high = 4", "high = 4.5")).unwrap();
    bench.changed(&watch::Changes {
        variants: true,
        ..saved(&file)
    });
    bench.wait_for_another(first);
    bench.rests();
    assert_eq!(bench.highs(), [3.0, 4.5, 3.0]);
    assert_eq!(bench.tried(), tried);

    let first = bench.reading();
    fs::remove_file(&file).unwrap();
    bench.changed(&watch::Changes {
        removed: [file].into(),
        variants: true,
        ..watch::Changes::default()
    });
    bench.wait_for_another(first);
    bench.rests();
    assert_eq!(bench.highs(), [3.0, 2.5, 3.0]);
    assert!(bench.sees("unmet"), "nothing says that the variant is gone");
    assert_eq!(bench.tried(), tried);
}

#[gpui_kit::test]
fn a_variant_that_makes_the_script_fail_is_taken_back_after_a_start(cx: &mut TestAppContext) {
    let yard = YARD.replace("one:named('lamp_2')", "lamp:make():named('lamp_2')");
    let worn_too_high = WORN.replace("high = 4", "high = 5.5");
    let files = [
        ("yard.kasset", &*yard),
        ("lamp.kasset", LAMP),
        (WORN_FILE, &*worn_too_high),
    ];
    let (mut bench, folder) = yard_of(&files, cx);
    bench.wears_on_the_piece(1);
    assert!(bench.wrong().is_some());
    let tried = bench.tried();
    bench.rest();

    let mut bench = Bench::starts_scripts(bench.close(), &folder, cx);
    bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    bench.wait("what is wrong", |bench| bench.wrong().is_some());
    bench.resize(1500.0, 1200.0);
    bench.rests();
    assert_eq!(bench.tried(), tried);
    bench.click("wrong-as-placed");
    bench.rests();
    assert_eq!(bench.wrong(), None);
    assert!(bench.tried().is_empty());
    assert_eq!(bench.highs(), [3.0, 2.5, 3.0]);
}

#[gpui_kit::test]
fn a_file_that_is_placed_has_its_variants_alone(cx: &mut TestAppContext) {
    let red = "\
version = 1
name = \"Red\"
model = \"chair.glb\"

[[change]]
on = \"model\"
tint = \"#aa0000\"
";
    let hall = "\
local chair = ka.file('./chair.glb')
return ka.model({ version = 1, make = function()
return ka.part('hall', { chair:make():named('near'), chair:make():move(2, 0, 0):named('far') })
end })
";
    let files = [
        ("hall.kasset", hall),
        ("kassets/variants/red-7c1d.toml", red),
    ];
    let (mut bench, folder) = scripts(&files, cx);
    fs::copy(demo().join("chair.glb"), folder.join("chair.glb")).unwrap();
    bench.open(&folder);
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    bench.click("run-scripts");
    let row = bench.read(|library| {
        let mut rows = (0..library.rows.len()).filter_map(|at| Some((at, library.rows.get(at)?)));
        rows.find(|(_, row)| row.name.as_str() == "hall")
            .map(|it| it.0)
    });
    let row = row.expect("the hall is listed");
    bench.library.update(&mut bench.cx, |library, cx| {
        library.show(row, How::Alone, cx);
    });
    bench.wait("the hall", |bench| bench.shown().as_deref() == Some("hall"));
    bench.resize(1500.0, 1200.0);
    bench.enters();
    bench.rests();
    bench.choose_named("far");
    assert_eq!(bench.label("placed"), "Variant of chair.glb");
    assert_eq!(bench.label("placed-note"), "As chair.glb says.");
    bench.wears_on_the_piece(1);
    assert_eq!(bench.dressed(), ["hall/far"]);
    let line = "chair:make({}, { variant = \"red-7c1d\" })";
    assert_eq!(bench.label("placed-write"), line);
}

/// The second lamp, higher and without its arm, as the text of the places keeps it.
const KEPT: &str =
    "version = 1\n\n[[placed]]\nkey = \"yard/lamp_2\"\nsettings = { high = 4, arm = false }\n";

/// The yard that asks for these places, with its second lamp chosen.
fn yard_keeping(places: &str, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let text = yard_with_places();
    let files = [
        ("yard.kasset", &*text),
        ("lamp.kasset", LAMP),
        ("yard.placed.toml", places),
    ];
    yard_of(&files, cx)
}

#[gpui_kit::test]
fn one_kept_setting_is_given_back_alone_and_the_others_stay(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_keeping(KEPT, cx);
    assert_eq!(bench.highs(), [3.0, 4.0, 3.0]);
    assert_eq!(
        bench.label("placed-high-back"),
        "As the script says (Delete)"
    );
    // What is tried over it goes first: it is then as kept.
    bench.drags_the_piece(&[0.6]);
    let back = "High as kept in yard.placed.toml (Delete)";
    assert_eq!(bench.label("placed-high-back"), back);
    bench.click("placed-high-back");
    bench.rests();
    assert!(bench.tried().is_empty());
    assert_eq!(bench.highs(), [3.0, 4.0, 3.0]);
    assert_eq!(unsaved(&bench, &folder), None);

    // Then the script: the arm stays kept.
    bench.click("placed-high-back");
    bench.rests();
    let left = "version = 1\n\n[[placed]]\nkey = \"yard/lamp_2\"\nsettings = { arm = false }\n";
    assert_eq!(unsaved(&bench, &folder).as_deref(), Some(left));
    assert_eq!(bench.highs(), [3.0; 3]);
    assert_eq!(
        bench.label("placed-high"),
        "High, 3.00 m, given by yard.kasset"
    );
    let arm = bench.label("placed-arm");
    assert!(arm.ends_with(", kept in yard.placed.toml"), "{arm}");
    // One step, and nothing on the disk before a save.
    assert_eq!(
        fs::read_to_string(folder.join("yard.placed.toml")).unwrap(),
        KEPT
    );
    bench.press("ctrl-z");
    bench.rests();
    assert_eq!(unsaved(&bench, &folder), None);
    assert_eq!(bench.highs(), [3.0, 4.0, 3.0]);
}

#[gpui_kit::test]
fn a_kept_setting_that_the_model_lost_is_seen_and_leaves(cx: &mut TestAppContext) {
    let places =
        "version = 1\n\n[[placed]]\nkey = \"yard/lamp_2\"\nsettings = { high = 4, wide = 2 }\n";
    let (mut bench, folder) = yard_keeping(places, cx);
    let note = "2 kept in yard.placed.toml, over what yard.kasset gives.";
    assert_eq!(bench.label("placed-note"), note);
    let wide = "Wide, 2, not in lamp.kasset any more";
    assert_eq!(bench.label("placed-wide"), wide);
    // After the settings that the lamp has.
    assert!(bench.top_of("placed-arm") < bench.top_of("placed-wide"));
    assert_eq!(
        bench.label("placed-wide-back"),
        "As the script says (Delete)"
    );

    bench.click("placed-wide-back");
    bench.rests();
    let left = "version = 1\n\n[[placed]]\nkey = \"yard/lamp_2\"\nsettings = { high = 4 }\n";
    assert_eq!(unsaved(&bench, &folder).as_deref(), Some(left));
    assert!(!bench.sees("placed-wide"));
    let note = "1 kept in yard.placed.toml, over what yard.kasset gives.";
    assert_eq!(bench.label("placed-note"), note);
    assert_eq!(bench.highs(), [3.0, 4.0, 3.0]);
}

/// `ka place`, as the command line reads it.
#[derive(clap::Parser)]
struct PlaceCommand {
    #[command(flatten)]
    options: crate::place::Options,
}

#[gpui_kit::test]
fn the_window_and_the_command_write_the_same_text_for_it(cx: &mut TestAppContext) {
    use clap::Parser as _;

    // Its table says where the script put it, which nothing that is given back moves.
    let places = format!("{KEPT}was = [0, 0, 0]\n");
    let (mut bench, folder) = yard_keeping(&places, cx);
    bench.click("placed-high-back");
    bench.rests();
    let by_hand = unsaved(&bench, &folder).expect("a text");

    // In a copy of the yard, which the window does not see.
    let copy = tempfile::tempdir().unwrap();
    for name in ["yard.kasset", "lamp.kasset", "yard.placed.toml"] {
        fs::copy(folder.join(name), copy.path().join(name)).unwrap();
    }
    let script = copy.path().join("yard.kasset");
    let args = ["place", script.to_str().unwrap(), KEY, "--setting", "high="];
    let place = PlaceCommand::try_parse_from(args).unwrap();
    crate::place::run(&place.options, false).unwrap();
    let by_command = fs::read_to_string(copy.path().join("yard.placed.toml")).unwrap();
    assert_eq!(by_command, by_hand);
    assert!(!by_hand.contains("high"), "{by_hand}");
}

#[gpui_kit::test]
fn a_kept_setting_says_where_it_is_kept_on_its_row(cx: &mut TestAppContext) {
    // The very value that the yard gives: the lamp is pinned there all the same.
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/lamp_2\"\nsettings = { high = 3 }\n";
    let (mut bench, _) = yard_keeping(places, cx);
    assert_eq!(bench.highs(), [3.0; 3]);
    let high = bench.label("placed-high");
    assert!(high.ends_with(", kept in yard.placed.toml"), "{high}");
    assert!(bench.sees("placed-high-kept"));
    assert_eq!(bench.label("placed-high-kept"), "kept in yard.placed.toml");
    assert_eq!(
        bench.label("placed-high-back"),
        "As the script says (Delete)"
    );
    // The arm is as its script says: nothing gives it back.
    assert!(!bench.sees("placed-arm-back"));
}
