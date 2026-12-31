//! The limits of the project, seen and set beside a model: what is typed is a trial, `kassets.toml` is
//! read and written for real, and what the watch says of it is said by the test.

use kassets_core::project::FILE;
use kassets_render::With;

use super::by_hand::of_view;
use super::column::model;
use super::kept::chair;
use super::line::kept;
use super::scripts::{a_box, trusted};
use super::*;
use crate::validate;

/// The page, the line of a limit and its field.
const PAGE: &str = "limits-page";
const PARTS: &str = "limit-parts";
const FIELD: &str = "limit-parts-0";

/// A stool of three parts, itself and the two it holds, in a category. The project may have limits.
fn stool(limits: &str, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let script = a_box("1");
    let mut files = vec![("seats/stool.kasset", script.as_str())];
    if !limits.is_empty() {
        files.push((FILE, limits));
    }
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    (bench, folder)
}

impl Bench {
    /// Opens the limits of a row of the column, from its menu.
    fn opens_limits(&mut self, row: &str) {
        self.right_click(row);
        assert!(self.sees("column-limits"), "nothing leads to the limits");
        self.click("column-limits");
        assert!(self.sees(PAGE));
    }

    /// Types in an empty field.
    fn limits(&mut self, field: &str, to: &str) {
        self.click(field);
        self.write(to);
    }

    /// How many things are said of the model.
    fn things(&self) -> usize {
        self.library
            .read_with(&self.cx, |library, cx| library.view.read(cx).to_know())
    }

    /// Another tool writes the file, and the watch says it.
    fn limits_file_is(&mut self, folder: &Path, text: &str) {
        fs::write(folder.join(FILE), text).unwrap();
        self.rules_change();
    }
}

#[gpui_kit::test]
fn a_limit_is_set_for_the_project_and_for_a_category(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool("", cx);
    assert_eq!(bench.things(), 0);
    bench.opens_limits("column-all");
    assert_eq!(bench.label(PARTS), "Parts: no limit, it has 3");
    bench.limits(FIELD, "2");
    bench.click("limits-save");
    let project = "[limits]\nparts = 2\n";
    assert_eq!(kept(&folder).as_deref(), Some(project));
    assert_eq!(bench.toasts(), ["1 limit saved | kassets.toml"]);
    assert_eq!(bench.label(PARTS), "Parts: 2, it has 3, over");
    assert_eq!(bench.things(), 1);

    // That of the project is there in grey, and counts as long as the category has none.
    let seats = bench.row("Seats");
    bench.opens_limits(&seats);
    let grey = "Parts: 2 by the project, it has 3, over";
    assert_eq!(bench.label(PARTS), grey);
    bench.limits(FIELD, "9");
    bench.click("limits-save");
    let both = format!("{project}\n[limits.categories.\"Seats\"]\nparts = 9\n");
    assert_eq!(kept(&folder), Some(both));
    assert_eq!(bench.label(PARTS), "Parts: 9, it has 3");
    assert_eq!(bench.things(), 0);

    // Each save is one step.
    bench.library.update(&mut bench.cx, Library::undo);
    bench.settle();
    assert_eq!(kept(&folder).as_deref(), Some(project));
    assert_eq!((bench.label(PARTS), bench.things()), (grey.to_owned(), 1));
    bench.library.update(&mut bench.cx, Library::undo);
    bench.settle();
    assert_eq!((kept(&folder), bench.things()), (None, 0));
}

#[gpui_kit::test]
fn the_models_over_a_limit_come_into_sight(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool("[limits]\nparts = 2\n", cx);
    let high = 1200.0;
    bench.resize(1280.0, high);
    bench.opens_limits("column-all");
    // The window ends just under the line that counts them.
    let (lines, line) = (bench.bounds("limits-lines"), bench.bounds("limits-over"));
    let under = f32::from(lines.bottom() - line.bottom()) - 14.0;
    assert!(under > 0.0, "{line:?} is not in {lines:?}");
    bench.resize(1280.0, high - under);

    bench.click("limits-over");
    let row = format!(
        "limits-over-{}",
        folder.join("seats/stool.kasset").display()
    );
    let (lines, row) = (bench.bounds("limits-lines"), bench.bounds(&row));
    let is_in = row.top() >= lines.top() && row.bottom() <= lines.bottom() + px(1.0);
    assert!(is_in, "{row:?} is not in {lines:?}");
}

#[gpui_kit::test]
fn a_limit_is_not_saved_by_itself(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool("", cx);
    let before = content(&folder);
    bench.opens_limits("column-all");
    assert_eq!(
        bench.label("limits-over"),
        "With no limit, nothing is judged"
    );
    assert!(!bench.sees("limits-save"));
    bench.limits(FIELD, "2");
    let tried = "Parts: 2, not saved, it has 3, over";
    assert_eq!(bench.label(PARTS), tried);
    assert_eq!(bench.label("limits-not-saved"), "Not saved, 1 limit");
    let would = "The only model known so far would go over";
    assert_eq!(bench.label("limits-over"), would);
    // Only the page judges with it.
    assert_eq!((bench.things(), content(&folder)), (0, before.clone()));

    bench.click("limits-leave");
    assert_eq!(bench.label(PARTS), "Parts: no limit, it has 3");
    assert!(!bench.sees("limits-save"));

    // What makes no sense is said, and cannot be saved.
    bench.limits(FIELD, "1.5");
    assert!(bench.label("limit-parts-why").contains("a whole number"));
    bench.press("ctrl-s");
    bench.click("limits-leave");

    // Back with something typed: it is given up, and can be had back.
    bench.limits(FIELD, "2");
    bench.press("escape");
    assert!(!bench.sees(PAGE));
    let left = "1 limit not saved | What was typed is given up.";
    assert_eq!(bench.toasts(), [left]);
    bench.click("toast-1-action");
    assert_eq!(bench.label(PARTS), tried);
    assert_eq!((bench.things(), content(&folder)), (0, before));
    bench.press("ctrl-s");
    assert_eq!(kept(&folder).as_deref(), Some("[limits]\nparts = 2\n"));
}

#[gpui_kit::test]
fn a_model_over_a_limit_says_so(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool("[limits]\nparts = 2\n", cx);
    // In its tab, where there is room for its panel.
    bench.press("enter");
    assert!(
        bench.sees("findings"),
        "nothing is said of a model over a limit"
    );
    assert_eq!(bench.label("findings"), "1 thing to know");
    bench.click("findings");
    let over = "finding-OverLimit/parts";
    assert_eq!(bench.label(over), "3 parts, 2 at most");
    bench.click(over);
    assert_eq!(bench.label("finding-words"), "3 parts, 2 at most.");
    bench.click("finding-limit");
    assert_eq!(bench.label(PARTS), "Parts: 2, it has 3, over");
    bench.press("escape");
    assert!(!bench.sees(PAGE));

    // Its number says it too, as long as there is a limit.
    bench.click("findings");
    bench
        .cx
        .update(|window, cx| window.click(("part", 0_usize), cx));
    bench.settle();
    assert_eq!(bench.label("model-parts"), "Parts: 3, 2 at most");
    bench.limits_file_is(&folder, "");
    assert!(!bench.sees("findings"));
    assert_eq!(bench.label("model-parts"), "Parts: 3");
}

#[gpui_kit::test]
fn limits_changed_by_another_tool_are_followed(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool("[limits]\nparts = 9\n", cx);
    assert_eq!(bench.things(), 0);
    bench.opens_limits("column-all");
    bench.limits("limit-triangles-0", "10");
    let typed = "Triangles: 10, not saved, ";
    assert!(bench.label("limit-triangles").starts_with(typed));

    // What is typed stays, and the rest is taken.
    let theirs = "# theirs\n[limits]\nparts = 2 # few\n";
    bench.limits_file_is(&folder, theirs);
    assert_eq!(bench.label(PARTS), "Parts: 2, it has 3, over");
    assert!(bench.label("limit-triangles").starts_with(typed));
    assert_eq!(bench.things(), 1);
    assert_eq!(kept(&folder).as_deref(), Some(theirs));

    // A file that is not understood is said with its line, and no limit counts.
    bench.limits_file_is(&folder, "[limits]\nparts = -1\n");
    let refused = bench.label("limits-refused");
    assert!(refused.contains("not understood") && refused.contains("Line 2: "));
    assert_eq!(bench.things(), 0);
    bench.press("ctrl-s");
    assert_eq!(kept(&folder).as_deref(), Some("[limits]\nparts = -1\n"));

    // Put right, what was typed is still there to be saved, in what they wrote.
    bench.limits_file_is(&folder, theirs);
    assert!(!bench.sees("limits-refused"));
    bench.click("limits-save");
    assert_eq!(kept(&folder), Some(format!("{theirs}triangles = 10\n")));
    assert_eq!(bench.things(), 2);
}

#[gpui_kit::test]
fn known_so_far_does_not_count_a_file_that_changed_as_it_was(cx: &mut TestAppContext) {
    let script = a_box("1");
    let files = [
        ("a.kasset", script.as_str()),
        ("b.kasset", script.as_str()),
        (FILE, "[limits]\nparts = 2\n"),
    ];
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    let looks_at = |bench: &mut Bench, file: &str| {
        bench.goes_to(&folder, file);
        let is_judged = |view: &ModelView| view.shown().is_some_and(|it| !it.waits_for_facts());
        bench.wait("what is judged", |bench| of_view(bench, is_judged));
        bench.settle();
    };
    looks_at(&mut bench, "b.kasset");
    looks_at(&mut bench, "a.kasset");
    bench.opens_limits("column-all");
    let both = "2 of the 2 models known so far are over";
    assert_eq!(bench.label("limits-over"), both);

    // The file has one part now. It is read, and not judged yet.
    let file = folder.join("a.kasset");
    let small = "return ka.model({ version = 1, make = function()\n\
                 return ka.part('stool', { ka.box(1, 0.1, 1) })\n\
                 end })";
    fs::write(&file, small).unwrap();
    let (scripts, opened) = bench.read(|library| {
        let opened = library.folder().expect("a folder").clone();
        (library.loader.scripts().clone(), opened)
    });
    let loader = Loader::with_scripts(Limits::default(), 1 << 30, scripts, || {}).unwrap();
    let path = bench.read(|library| library.wanted().expect("a row").place.path.clone());
    loader.ask(&opened, &path, &With::default());
    let start = Instant::now();
    let read = loop {
        if let Some(read) = loader.take() {
            break read.expect("a model");
        }
        assert!(start.elapsed() < Duration::from_secs(60), "the model");
        thread::sleep(Duration::from_millis(5));
    };
    assert!(read.judged().is_none());
    bench.library.update(&mut bench.cx, |library, cx| {
        library.knows_model(&path, "a".into(), &read);
        library.count_over(cx);
    });
    bench.settle();
    // As long as it is looked at, nothing blinks.
    assert_eq!(bench.label("limits-over"), both);

    // Left before it is judged, it is not counted as it was.
    looks_at(&mut bench, "b.kasset");
    let other = "The only model known so far is over";
    assert_eq!(bench.label("limits-over"), other);
    looks_at(&mut bench, "a.kasset");
    let one = "1 of the 2 models known so far is over";
    assert_eq!(bench.label("limits-over"), one);
}

#[gpui_kit::test]
fn a_limit_that_is_saved_is_not_said_to_wait_for_it(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool("", cx);
    bench.opens_limits("column-all");
    bench.limits("limit-apart-0", "0.002");
    let tried = "Apart: 0.002, not saved, judged once saved";
    assert_eq!(bench.label("limit-apart"), tried);

    // The model that is there was not measured apart, nor is the one that is read again for it.
    let before = bench.reading();
    bench.holds_judgement(true);
    bench.click("limits-save");
    assert_eq!(kept(&folder).as_deref(), Some("[limits]\napart = 0.002\n"));
    let saved = "Apart: 0.002, judged once the hand rests";
    assert_eq!(bench.label("limit-apart"), saved);
    bench.rules_change();
    bench.wait("the model again", |bench| bench.reading() != before);
    bench.settle();
    assert_eq!(bench.label("limit-apart"), saved);

    bench.holds_judgement(false);
    let is_judged = |view: &ModelView| view.shown().is_some_and(|it| !it.waits_for_facts());
    bench.wait("the measure", |bench| of_view(bench, is_judged));
    bench.settle();
    assert_eq!(bench.label("limit-apart"), "Apart: 0.002, it has 0");
}

#[gpui_kit::test]
fn known_so_far_forgets_the_model_that_was_left_for_one_that_cannot_be_read(
    cx: &mut TestAppContext,
) {
    let script = a_box("1");
    let files = [
        ("a.kasset", script.as_str()),
        ("b.kasset", script.as_str()),
        ("c.kasset", "return ka."),
        (FILE, "[limits]\nparts = 2\n"),
    ];
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    let is_judged = |view: &ModelView| view.shown().is_some_and(|it| !it.waits_for_facts());
    for file in ["b.kasset", "a.kasset"] {
        bench.goes_to(&folder, file);
        bench.wait("what is judged", |bench| of_view(bench, is_judged));
        bench.settle();
    }
    bench.opens_limits("column-all");
    let both = "2 of the 2 models known so far are over";
    assert_eq!(bench.label("limits-over"), both);

    // It is read again, and left before it is judged.
    let before = bench.reading();
    bench.holds_judgement(true);
    bench.save(&folder.join("a.kasset"), &a_box("2"));
    bench.wait("the model again", |bench| bench.reading() != before);
    bench.settle();
    assert_eq!(bench.label("limits-over"), both);
    bench.click(&model(&folder.join("c.kasset")));
    bench.wait("the error", |bench| bench.told().is_some());
    bench.settle();
    let other = "The only model known so far is over";
    assert_eq!(bench.label("limits-over"), other);
}

/// A hundred lamps, which share the two boxes of one.
const LAMPS: &str = "\
local lamp = ka.model({ version = 1, make = function()
return ka.part('lamp', {
ka.part('foot', { ka.box(0.1, 1, 0.1) }),
ka.part('head', { ka.box(0.3, 0.2, 0.3):move(0, 0.6, 0) }) })
end })
return ka.model({ version = 1, make = function()
local all = {}
for i = 1, 100 do
table.insert(all, lamp:make():move(i, 0, 0):named('lamp_' .. i))
end
return ka.part('lamps', all)
end })
";

/// The lamps in their tab, chosen whole.
fn lamps(limits: &str, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = trusted(&[("lamps.kasset", LAMPS), (FILE, limits)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("enter");
    bench.click_row(0);
    (bench, folder)
}

#[gpui_kit::test]
fn the_panel_says_what_is_unique(cx: &mut TestAppContext) {
    let (mut bench, _) = lamps("", cx);
    let both = "Triangles: 2,400 drawn, 24 unique";
    assert_eq!(bench.label("model-triangles"), both);
}

#[gpui_kit::test]
fn the_unique_triangles_are_red_over_their_limit(cx: &mut TestAppContext) {
    let (mut bench, folder) = lamps("[limits]\nunique_triangles = 20\n", cx);
    let unique = "Triangles: 2,400 drawn, 24 unique, 20 at most";
    assert_eq!(bench.label("model-triangles"), unique);

    // Each has its own limit beside it.
    bench.limits_file_is(&folder, "[limits]\ntriangles = 2000\n");
    let drawn = "Triangles: 2,400 drawn, 2,000 at most, 24 unique";
    assert_eq!(bench.label("model-triangles"), drawn);
    let limits = "[limits]\ntriangles = 2000\nunique_triangles = 20\n";
    bench.limits_file_is(&folder, limits);
    let both = "Triangles: 2,400 drawn, 2,000 at most, 24 unique, 20 at most";
    assert_eq!(bench.label("model-triangles"), both);
    bench.limits_file_is(&folder, "[limits]\nunique_triangles = 24\n");
    let neither = "Triangles: 2,400 drawn, 24 unique";
    assert_eq!(bench.label("model-triangles"), neither);
}

/// It holds already: a limit has its line on the page without a word there.
#[gpui_kit::test]
fn the_unique_triangles_are_limited_as_the_others(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool("", cx);
    bench.opens_limits("column-all");
    bench.limits("limit-unique_triangles-0", "20");
    bench.click("limits-save");
    let saved = "[limits]\nunique_triangles = 20\n";
    assert_eq!(kept(&folder).as_deref(), Some(saved));
    let over = "Unique triangles: 20, it has 24, over";
    assert_eq!(bench.label("limit-unique_triangles"), over);
}

#[gpui_kit::test]
fn nothing_shared_is_one_number(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool("", cx);
    bench.press("enter");
    bench.click_row(0);
    assert_eq!(bench.label("model-triangles"), "Triangles: 24");
    // It is both, and is over the limit of either.
    for limit in ["triangles", "unique_triangles"] {
        bench.limits_file_is(&folder, &format!("[limits]\n{limit} = 20\n"));
        let over = "Triangles: 24, 20 at most";
        assert_eq!(bench.label("model-triangles"), over, "{limit}");
    }
}

#[gpui_kit::test]
fn the_limit_and_the_panel_say_the_same_number(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.resize(1280.0, 800.0);
    bench.press("enter");
    bench.limits_file_is(file.parent().unwrap(), "[limits]\nparts = 11\n");
    bench.wait("the limit", |bench| bench.things() > 0);
    bench.click("findings");
    let over = bench.label("finding-OverLimit/parts");
    assert_eq!(over, "12 parts, 11 at most");
    assert!(over.starts_with(&bench.label("parts-count")), "{over}");
    assert!(!bench.label("parts-count").is_empty());
}

#[gpui_kit::test]
fn the_window_and_the_json_say_the_same_stretch(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let folder = file.parent().unwrap().to_owned();
    bench.resize(1280.0, 800.0);
    bench.press("enter");
    assert!(!bench.sees("findings"));
    let limits = "[limits]\nstretch = 2\nstretch_share = 10\n";
    bench.limits_file_is(&folder, limits);
    bench.wait("the limit", |bench| bench.things() > 0);
    bench.settle();

    let said = validate::said(&folder, true);
    let findings = said["models"][0]["findings"].as_array().unwrap();
    let over = |finding: &&serde_json::Value| finding["limit"]["name"] == "stretch";
    let over: Vec<_> = findings.iter().filter(over).collect();
    assert!(over.len() > 1 && over.len() == findings.len(), "{said:#}");
    assert_eq!(bench.things(), over.len());

    // They are one line, which opens on them and leads to the limit.
    bench.click("findings");
    let all = "finding-OverLimit/stretch";
    let words = "pictures are stretched more than the project allows";
    assert_eq!(bench.label(all), format!("{} {words}", over.len()));
    for finding in over {
        let [part, material] = ["object", "material"].map(|of| finding[of].as_str().unwrap());
        let one = format!("{all}/{part}/{material}");
        if !bench.sees(&one) {
            bench.click(all);
        }
        assert!(bench.sees(&one), "{one}");
    }
}

/// A stool whose foot is far behind its top.
const FLOATING: &str = "return ka.model({ version = 1, make = function()\n\
     return ka.part('stool', {\n\
     ka.part('top', { ka.box(1, 0.1, 1) }),\n\
     ka.part('foot', { ka.box(0.1, 1, 0.1):move(0, 0, 2) }) })\n\
     end })";

#[gpui_kit::test]
fn the_window_and_the_json_say_the_same_piece_apart(cx: &mut TestAppContext) {
    let files = [
        ("seats/stool.kasset", FLOATING),
        (FILE, "[limits]\napart = 0.002\n"),
    ];
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("enter");
    bench.wait("the limit", |bench| bench.things() > 0);

    let said = validate::said(&folder, true);
    let findings = said["models"][0]["findings"].as_array().unwrap();
    let over = |finding: &&serde_json::Value| finding["kind"] == "over_limit";
    let over: Vec<_> = findings.iter().filter(over).collect();
    let what = "a piece of the part \"stool/foot\" is 1450 mm away from the part \"stool/top\", 2 mm \
                at most";
    assert_eq!(over.len(), 1, "{said:#}");
    assert_eq!(over[0]["message"], what);
    bench.click("findings");
    let line = bench.label("finding-OverLimit/apart");
    assert!(line.contains("is 1450 mm away from the part"), "{line}");
}

#[gpui_kit::test]
fn a_number_of_the_model_before_says_that_it_is_checked(cx: &mut TestAppContext) {
    let files = [
        ("stool.kasset", FLOATING),
        (FILE, "[limits]\napart = 0.002\ntriangles = 1\n"),
    ];
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.wait("the limits", |bench| bench.things() > 1);
    bench.opens_limits("column-all");
    let far = "Apart: 0.002, it has 1.45, over";
    assert_eq!(bench.label("limit-apart"), far);
    let counted = "Triangles: 1, it has 24, over";
    assert_eq!(bench.label("limit-triangles"), counted);

    // The foot comes nearer, in as many parts.
    let before = bench.reading();
    bench.holds_judgement(true);
    let nearer = FLOATING.replace("move(0, 0, 2)", "move(0, 0, 1)");
    bench.save(&folder.join("stool.kasset"), &nearer);
    bench.wait("the other model", |bench| bench.reading() != before);
    bench.settle();
    let waiting = "Apart: 0.002, it has 1.45, being checked, over";
    assert_eq!(bench.label("limit-apart"), waiting);
    // What is counted does not wait.
    assert_eq!(bench.label("limit-triangles"), counted);

    bench.holds_judgement(false);
    let is_judged = |view: &ModelView| view.shown().is_some_and(|it| !it.waits_for_facts());
    bench.wait("what is judged", |bench| of_view(bench, is_judged));
    bench.settle();
    let near = "Apart: 0.002, it has 0.45, over";
    assert_eq!(bench.label("limit-apart"), near);
}

/// How far the pieces of a model are is only measured once the project asks it: a trial says so.
#[gpui_kit::test]
fn a_trial_of_apart_is_judged_once_saved(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool("", cx);
    bench.opens_limits("column-all");
    bench.limits("limit-apart-0", "0.002");
    let tried = "Apart: 0.002, not saved, judged once saved";
    assert_eq!(bench.label("limit-apart"), tried);

    bench.click("limits-save");
    assert_eq!(kept(&folder).as_deref(), Some("[limits]\napart = 0.002\n"));
    bench.rules_change();
    let is_measured = |bench: &Bench| {
        bench.library.read_with(&bench.cx, |library, cx| {
            let shown = library.view.read(cx).shown();
            shown.is_some_and(|model| model.measures.is_measured_apart())
        })
    };
    bench.wait("the measure", is_measured);
    bench.settle();
    // The foot goes into the top.
    assert_eq!(bench.label("limit-apart"), "Apart: 0.002, it has 0");
}
