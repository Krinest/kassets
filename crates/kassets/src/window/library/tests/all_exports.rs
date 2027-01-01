//! `Exports`, under `Checks`: the exports of the whole project, as `ka export --all --check` finds them,
//! and `Export the 3`, which writes what `ka export --all` writes. The scripts are run for real.

use super::again::{left, saved};
use super::exports::{all_of, records, stool, width_of};
use super::kept::copy_all;
use super::scripts::{a_box, trusted};
use super::*;
use crate::window::exporting;
use gpui_kit::{KeyDownEvent, KeyUpEvent, Keystroke};

/// `ka export`, as the command line reads it.
#[derive(clap::Parser)]
struct ExportCommand {
    #[command(flatten)]
    options: crate::export::Options,
}

impl Bench {
    /// How many the column says are out of date. None as long as the records were not read.
    fn late(&self) -> Option<usize> {
        self.read(|library| library.all_exports.count())
    }

    /// Waits until the records are read again, and say this many out of date.
    fn until_late(&mut self, late: usize) {
        self.wait("the count", |bench| bench.late() == Some(late));
        self.settle();
    }
}

/// The record of the export of this file.
fn record_of(folder: &Path, file: &str) -> String {
    let all = records(folder);
    let found = all.iter().find(|(export, _)| export.file == file);
    found.expect("a record").0.record.clone()
}

/// The stool, exported in full and light, then made wider: both are out of date.
fn two_late(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = stool(cx);
    bench.exports();
    bench.click("export-pill");
    bench.click("export-detail-light");
    bench.click("export-do");
    bench.save(&folder.join("stool.kasset"), &a_box("2"));
    bench.wait_for_width(2.0);
    bench.until_late(2);
    (bench, folder)
}

/// The exported files and the records, by their paths from the root.
fn written(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let all = all_of(folder).into_iter();
    let all = all.map(|(path, bytes)| (path.strip_prefix(folder).unwrap().to_owned(), bytes));
    let is_written = |path: &Path| {
        path.starts_with("kassets/exports") || path.extension().is_some_and(|it| it == "glb")
    };
    all.filter(|(path, _)| is_written(path)).collect()
}

#[gpui_kit::test]
fn the_exports_entry_counts_those_out_of_date(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(cx);
    // No record: no entry.
    bench.settle();
    assert!(!bench.sees("column-exports"));

    bench.exports();
    bench.until_late(0);
    assert!(bench.sees("column-exports"));
    bench.click("column-exports");
    assert_eq!(bench.label("exports-said"), "The export is up to date.");
    assert!(!bench.sees("exports-act"));

    bench.click("export-pill");
    bench.click("export-detail-light");
    bench.click("export-do");
    bench.save(&folder.join("stool.kasset"), &a_box("2"));
    bench.wait_for_width(2.0);
    bench.until_late(2);
    assert_eq!(bench.label("exports-said"), "2 out of date");
    assert_eq!(bench.label("exports-act"), "Export the 2");
    for (file, detail) in [("stool.glb", "Fine"), ("stool-light.glb", "Light")] {
        let record = record_of(&folder, file);
        let said = bench.label(&format!("exports-said-{record}"));
        assert!(
            said.starts_with(&format!("stool.kasset · {detail} · ")),
            "{said}"
        );
        assert!(!bench.sees(&format!("exports-why-{record}")));
    }
    // The script's own list says the same.
    assert_eq!(bench.exporting(), "Export, 2 out of date");
}

#[gpui_kit::test]
fn export_all_writes_what_ka_export_all_writes(cx: &mut TestAppContext) {
    use clap::Parser as _;

    let (mut bench, folder) = two_late(cx);
    let before = all_of(&folder);
    // In a copy that the window does not see, the command writes its own.
    let copy = tempfile::tempdir().unwrap();
    copy_all(&folder, copy.path());
    let copy = fs::canonicalize(copy.path()).unwrap();
    let args = [
        "export",
        "--all",
        "--trust",
        "--folder",
        copy.to_str().unwrap(),
    ];
    let export = ExportCommand::try_parse_from(args).unwrap();
    crate::export::run(&export.options, false).unwrap();

    bench.click("column-exports");
    bench.click("exports-act");
    bench.until_late(0);
    let last = bench.toasts().pop().unwrap();
    assert_eq!(last, "2 files exported");
    assert_eq!(written(&folder), written(&copy));
    assert!((width_of(&folder.join("stool-light.glb")) - 2.0).abs() < 1e-4);

    // One `Undo` for all that was written.
    bench.press("ctrl-z");
    bench.until_late(2);
    assert_eq!(all_of(&folder), before);
}

#[gpui_kit::test]
fn an_export_changed_by_something_else_is_said_and_not_made(cx: &mut TestAppContext) {
    let (mut bench, folder) = two_late(cx);
    let light = folder.join("stool-light.glb");
    fs::write(&light, "by hand").unwrap();
    bench.changed(&saved(&light));
    bench.until_late(1);

    bench.click("column-exports");
    assert_eq!(bench.label("exports-said"), "1 out of date · 1 to look at");
    let record = record_of(&folder, "stool-light.glb");
    let why = bench.label(&format!("exports-why-{record}"));
    assert_eq!(
        why,
        "Something else has written it since it was exported: it is left."
    );
    assert_eq!(bench.label("exports-act"), "Export it");
    bench.click("exports-act");
    bench.until_late(0);
    assert_eq!(fs::read(&light).unwrap(), b"by hand");
    assert!((width_of(&folder.join("stool.glb")) - 2.0).abs() < 1e-4);
    assert_eq!(bench.label("exports-said"), "1 to look at · 1 up to date");
}

/// The stool, exported, then its script taken out of the project.
fn script_gone(cx: &mut TestAppContext) -> (Bench, PathBuf, String) {
    let (mut bench, folder) = stool(cx);
    bench.exports();
    bench.until_late(0);
    let record = record_of(&folder, "stool.glb");
    let script = folder.join("stool.kasset");
    fs::remove_file(&script).unwrap();
    bench.changed(&left(&script));
    bench.wait("the record", |bench| {
        bench.read(|library| library.all_exports.known.orphans.contains(&record))
    });
    bench.settle();
    (bench, folder, record)
}

#[gpui_kit::test]
fn a_record_whose_script_is_gone_is_said(cx: &mut TestAppContext) {
    let (mut bench, _folder, record) = script_gone(cx);
    assert_eq!(bench.late(), Some(0));
    assert!(bench.sees("column-exports"));
    bench.click("column-exports");
    assert_eq!(bench.label("exports-said"), "1 to look at");
    let why = bench.label(&format!("exports-why-{record}"));
    assert_eq!(
        why,
        "Its script, stool.kasset, is not in the project any more. Export it again from where it \
         went, or take its record away."
    );
    assert!(bench.sees(&format!("exports-away-{record}")));
    assert!(!bench.sees("exports-act"));
}

#[gpui_kit::test]
fn an_untrusted_project_asks_run_them(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(cx);
    bench.exports();
    bench.until_late(0);
    // Nobody trusts the project any more.
    let mut lists = vec![bench.home.path().to_owned()];
    while let Some(folder) = lists.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                lists.push(path);
            } else if path.file_name().is_some_and(|it| it == "trusted.toml") {
                fs::remove_file(path).unwrap();
            }
        }
    }
    let script = folder.join("stool.kasset");
    let before = fs::read(folder.join("stool.glb")).unwrap();
    fs::write(&script, a_box("2")).unwrap();
    thread::sleep(Duration::from_millis(50));
    bench.changed(&saved(&script));
    // Counted without running anything.
    bench.until_late(1);
    bench.click("column-exports");
    assert_eq!(bench.label("exports-said"), "1 out of date");
    assert!(bench.sees("exports-not-run"));
    assert!(!bench.sees("exports-act"));
    assert_eq!(fs::read(folder.join("stool.glb")).unwrap(), before);

    bench.click("exports-run-scripts");
    bench.wait("the button", |bench| {
        bench.read(|library| library.all_exports.known.locked.is_none())
    });
    bench.settle();
    assert!(!bench.sees("exports-not-run"));
    assert_eq!(bench.label("exports-act"), "Export it");
    bench.click("exports-act");
    bench.until_late(0);
    assert!((width_of(&folder.join("stool.glb")) - 2.0).abs() < 1e-4);
}

#[gpui_kit::test]
fn the_count_follows_a_changed_helper(cx: &mut TestAppContext) {
    let script = format!("local width = require('./width')\n{}", a_box("width"));
    let files = [("stool.kasset", &*script), ("width.luau", "return 1")];
    let (mut bench, folder) = super::scripts::trusted(&files, cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.exports();
    bench.until_late(0);

    // Only the helper changes: the count follows, as that of the script's own list does.
    let helper = folder.join("width.luau");
    fs::write(&helper, "return 2").unwrap();
    thread::sleep(Duration::from_millis(50));
    bench.changed(&saved(&helper));
    bench.until_late(1);
    bench.wait_for_width(2.0);
    assert_eq!(bench.exporting(), "Export, 1 out of date");

    fs::write(&helper, "return 1").unwrap();
    thread::sleep(Duration::from_millis(50));
    bench.changed(&saved(&helper));
    bench.until_late(0);
}

#[gpui_kit::test]
fn a_record_whose_script_is_gone_is_taken_away_and_comes_back(cx: &mut TestAppContext) {
    let (mut bench, folder, record) = script_gone(cx);
    let before = all_of(&folder);
    let file = folder.join("stool.glb");
    bench.click("column-exports");
    bench.click(&format!("exports-away-{record}"));
    bench.wait("the record", |bench| {
        bench.read(|library| !library.all_exports.has_records())
    });
    bench.settle();
    // The record alone: the file stays.
    assert!(records(&folder).is_empty());
    assert_eq!(fs::read(&file).unwrap(), before[&file]);
    let last = bench.toasts().pop().unwrap();
    assert_eq!(
        last,
        "The record of stool.glb is taken away | stool.glb stays where it is."
    );

    bench.press("ctrl-z");
    bench.wait("the record", |bench| {
        bench.read(|library| library.all_exports.known.orphans.contains(&record))
    });
    assert_eq!(all_of(&folder), before);
}

/// The stool, exported in full and light, then its light file written by hand: one to look at, one
/// up to date.
fn one_changed(cx: &mut TestAppContext) -> (Bench, PathBuf, String) {
    let (mut bench, folder) = stool(cx);
    bench.exports();
    bench.click("export-pill");
    bench.click("export-detail-light");
    bench.click("export-do");
    let light = folder.join("stool-light.glb");
    bench.wait("the light export", |_| light.exists());
    bench.until_late(0);
    fs::write(&light, "by hand").unwrap();
    bench.changed(&saved(&light));
    let record = record_of(&folder, "stool-light.glb");
    let is_said = |bench: &Bench| {
        bench.read(|library| {
            let rows = &library.all_exports.known.rows;
            let row = rows.iter().find(|row| row.export.record == record);
            row.is_some_and(|row| matches!(row.state, exporting::State::Untold(_)))
        })
    };
    bench.wait("the file written by hand", is_said);
    bench.settle();
    (bench, folder, record)
}

#[gpui_kit::test]
fn end_goes_to_the_last_export(cx: &mut TestAppContext) {
    let (mut bench, _folder, record) = one_changed(cx);
    bench.click("column-exports");
    // The last line is the heading of those up to date, folded.
    bench.library.update(&mut bench.cx, |library, cx| {
        library.takes_focus = true;
        cx.notify();
    });
    bench.settle();
    bench.press("end");
    let chosen = bench.read(|library| library.all_exports.chosen.clone());
    assert_eq!(chosen.as_deref(), Some(&*format!("exports-line-{record}")));
}

#[gpui_kit::test]
fn an_export_to_look_at_says_its_folder_its_detail_and_its_date(cx: &mut TestAppContext) {
    let (mut bench, _folder, record) = one_changed(cx);
    bench.click("column-exports");
    assert_eq!(bench.label("exports-said"), "1 to look at · 1 up to date");
    // As a line that is up to date says it, and its reason under it, whole.
    let said = bench.label(&format!("exports-said-{record}"));
    assert_eq!(said, "stool.kasset · Light · now");
    let why = bench.label(&format!("exports-why-{record}"));
    assert_eq!(
        why,
        "Something else has written it since it was exported: it is left."
    );
}

#[gpui_kit::test]
fn the_record_of_a_file_that_is_gone_is_taken_away(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(cx);
    bench.exports();
    bench.until_late(0);
    let record = record_of(&folder, "stool.glb");
    let file = folder.join("stool.glb");
    fs::remove_file(&file).unwrap();
    bench.changed(&left(&file));
    bench.wait("the record", |bench| {
        bench.read(|library| library.all_exports.known.orphans.contains(&record))
    });
    bench.settle();
    let before = all_of(&folder);

    bench.click("column-exports");
    assert_eq!(bench.label("exports-said"), "1 to look at");
    let why = bench.label(&format!("exports-why-{record}"));
    assert_eq!(
        why,
        "It is nowhere in the project. Export it again, or take its record away."
    );
    bench.click(&format!("exports-away-{record}"));
    bench.wait("the record", |bench| {
        bench.read(|library| !library.all_exports.has_records())
    });
    assert!(records(&folder).is_empty());

    bench.press("ctrl-z");
    bench.wait("the record", |bench| {
        bench.read(|library| library.all_exports.known.orphans.contains(&record))
    });
    assert_eq!(all_of(&folder), before);
}

/// Two scripts, each exported and then made wider: two exports are out of date, of two models.
fn two_models_late(cx: &mut TestAppContext) -> (Bench, [PathBuf; 2]) {
    let files = [("bench.kasset", a_box("1")), ("stool.kasset", a_box("1"))];
    let (mut bench, folder) = trusted(&[(files[0].0, &files[0].1), (files[1].0, &files[1].1)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    let paths = [folder.join(files[0].0), folder.join(files[1].0)];
    for path in &paths {
        bench.click(&format!("model-{}", path.display()));
        bench.wait("the model", |bench| {
            bench.shown().is_some() && bench.told().is_none()
        });
        bench.exports();
        bench.until_late(0);
    }
    for path in &paths {
        bench.save(path, &a_box("2"));
    }
    bench.until_late(2);
    (bench, paths)
}

/// The key goes on, as when it is held, or is let go.
fn holds_down(bench: &mut Bench, is_held: bool) {
    let keystroke = Keystroke::parse("down").unwrap();
    match is_held {
        true => bench.cx.simulate_event(KeyDownEvent {
            keystroke,
            is_held: true,
            prefer_character_input: false,
        }),
        false => bench.cx.simulate_event(KeyUpEvent { keystroke }),
    }
    bench.settle();
}

#[gpui_kit::test]
fn the_picture_waits_for_page_down_to_be_let_go(cx: &mut TestAppContext) {
    let (mut bench, paths) = two_models_late(cx);
    bench.click("column-exports");
    bench.library.update(&mut bench.cx, |library, cx| {
        library.takes_focus = true;
        cx.notify();
    });
    bench.settle();
    bench.press("home");
    let shown =
        |bench: &Bench| bench.read(|library| library.rows.chosen().map(|it| it.path.clone()));
    let line = |bench: &Bench| bench.read(|library| library.all_exports.chosen.clone());
    let (first, on_first) = (shown(&bench), line(&bench));
    assert!(paths.iter().any(|path| Some(path) == first.as_ref()));

    // A key that is held moves the line, and the picture stays.
    holds_down(&mut bench, true);
    holds_down(&mut bench, true);
    assert_ne!(line(&bench), on_first);
    assert_eq!(shown(&bench), first);
    // It follows once the key is let go.
    holds_down(&mut bench, false);
    assert_ne!(shown(&bench), first);

    // A single press shows its picture at once.
    bench.press("up");
    assert_eq!(shown(&bench), first);

    // A key let go out of hearing: a click does not wait for it.
    holds_down(&mut bench, true);
    assert_eq!(shown(&bench), first);
    let held = line(&bench).unwrap();
    bench.click(&held);
    assert_ne!(shown(&bench), first);
}
