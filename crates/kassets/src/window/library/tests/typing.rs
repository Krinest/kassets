//! What is typed in a script: seen at once, written only by `Save`, and never lost in silence.

use gpui_design_system::CodeEditor;
use kassets_core::trust::Trust;
use kassets_render::Scripts;

use super::exports::{records, width_of};
use super::keeping::the_only;
use super::kept::copy_all;
use super::scripts::{a_box, scripts, trusted, workshop};
use super::*;

/// A script whose first line says how wide its box is.
pub(super) fn wide(width: &str) -> String {
    format!("local wide = {width}\n{}", a_box("wide"))
}

/// The script of one box, shown with its text, where the keyboard is.
pub(super) fn typing(text: &str, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = trusted(&[("a.kasset", text)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("ctrl-e");
    (bench, folder.join("a.kasset"))
}

/// What is written of the texts in the state folder.
pub(super) fn kept_texts(state: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(state.with_file_name("texts"));
    let entries = entries.into_iter().flatten();
    let paths = entries.map(|entry| entry.unwrap().path());
    paths.filter(|path| path.is_file()).collect()
}

impl Bench {
    /// Another window on a folder, whose state is the one of `home`.
    pub(super) fn starts_scripts(home: TempDir, folder: &Path, cx: &mut TestAppContext) -> Self {
        let trust = Trust::of(
            Some(home.path().join("state").as_os_str()),
            Some(home.path().as_os_str()),
        );
        let scripts = Scripts::new(trust);
        let loader = Loader::with_scripts(Limits::default(), 1 << 30, scripts, || {}).unwrap();
        let mut bench = bench_at(home, loader, None, cx);
        bench.calm(true);
        bench.open(folder);
        bench
    }

    fn with_editor<R>(
        &mut self,
        act: impl FnOnce(&mut CodeEditor, &mut Window, &mut Context<CodeEditor>) -> R,
    ) -> R {
        let view = self.read(|library| library.view.clone());
        self.cx.update(|window, cx| {
            let editor = view.read(cx).script_editor().expect("a text").clone();
            editor.update(cx, |editor, cx| act(editor, window, cx))
        })
    }

    pub(super) fn text(&mut self) -> String {
        self.with_editor(|editor, _, cx| editor.text(cx).to_string())
    }

    /// Types another last letter on a line, and no time goes by.
    pub(super) fn types_at(&mut self, line: usize, letter: &str) {
        self.with_editor(|editor, _, cx| editor.go_to_line(line, cx));
        self.cx.run_until_parked();
        for key in ["end", "backspace"] {
            self.tap(key);
        }
        let letter = letter.to_owned();
        self.cx.update(|window, cx| window.input(&letter, cx));
        self.cx.run_until_parked();
    }

    /// The same on the first line, and the hand rests.
    pub(super) fn types(&mut self, letter: &str) {
        self.types_at(1, letter);
        self.settle();
    }

    /// Whether the script is said not to be saved: on its side, and on its model.
    pub(super) fn is_unsaved(&mut self, model: &Path) -> bool {
        let model = fs::canonicalize(model).unwrap();
        let is_said = self.sees("script-save");
        let is_dotted =
            self.read(|library| library.kept.unkept(&model) == Some("Script not saved"));
        assert_eq!(is_said, is_dotted);
        is_said
    }

    fn is_asked_to_leave(&self) -> bool {
        self.read(|library| library.closing.is_asked())
    }

    /// Nothing is awaited of the scripts any more.
    pub(super) fn is_done(&mut self) {
        self.wait("the last run", |bench| {
            bench.read(|library| !library.is_awaiting() && !library.loader.is_awaited())
        });
        self.settle();
    }

    /// Another tool writes a file, and the watch says it.
    fn elsewhere(&mut self, file: &Path, text: &str) {
        self.save(file, text);
        self.settle();
        self.is_done();
    }
}

#[gpui_kit::test]
fn what_is_typed_is_seen_and_not_written(cx: &mut TestAppContext) {
    let first = wide("1");
    let (mut bench, file) = typing(&first, cx);
    let folder = file.parent().unwrap().to_owned();
    bench.press("escape");
    for key in ["4", "right", "+"] {
        bench.press(key);
    }
    bench.tries("stool/foot", 0.5);
    let (looks, tried) = (bench.looks(), bench.tried());
    assert!(!tried.is_empty() && !bench.is_unsaved(&file));
    let before = content(&folder);

    bench.press("ctrl-e");
    bench.press("ctrl-e");
    bench.types_at(1, "3");
    // The dot does not wait, and the run does.
    bench.pass(16);
    assert!(bench.sees("script-save"));
    assert!((bench.width() - 1.0).abs() < 1e-4);
    bench.wait_for_width_of_typed(3.0);
    assert!(bench.is_unsaved(&file));
    // Neither the place of the eye nor what is tried moved.
    assert_eq!((bench.looks(), bench.tried()), (looks, tried.clone()));

    // What is wrong leaves the last model that was good, and the text as it is typed.
    bench.types("=");
    bench.wait("the error", |bench| bench.wrong().is_some());
    assert!((bench.width() - 3.0).abs() < 1e-4);
    assert!(bench.text().starts_with("local wide = =\n"));
    bench.types("2");
    bench.wait_for_width_of_typed(2.0);
    assert_eq!(bench.wrong(), None);
    assert_eq!(content(&folder), before);

    // What is typed back is as saved again.
    bench.types("1");
    bench.wait_for_width_of_typed(1.0);
    assert!(!bench.is_unsaved(&file));
    assert_eq!((bench.text(), bench.tried()), (first, tried));
    assert!(kept_texts(&state_in(&bench.home)).is_empty());
    assert_eq!(content(&folder), before);
}

impl Bench {
    pub(super) fn wait_for_width_of_typed(&mut self, width: f32) {
        // The rest, then the run.
        self.settle();
        self.wait_for_width(width);
        self.is_done();
    }
}

#[gpui_kit::test]
fn a_script_that_never_ends_leaves_the_next_text(cx: &mut TestAppContext) {
    let text = format!("local wide = 1\nwhile wide == 7 do end\n{}", a_box("wide"));
    let (mut bench, _) = typing(&text, cx);
    let start = Instant::now();
    bench.types("7");
    bench.types("2");
    bench.wait_for_width_of_typed(2.0);
    // The first one has five seconds, and nobody waits for them.
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[gpui_kit::test]
fn what_is_typed_in_a_used_script_changes_the_model(cx: &mut TestAppContext) {
    let mut bench = workshop(cx);
    bench.wait("the chair", |bench| {
        bench.shown().as_deref() == Some("chair")
    });
    bench.settle();
    bench.press("ctrl-e");
    bench.click("script-tabs-caster.kasset");
    let (width, folder) = (bench.width(), bench.home.path().join("opened"));
    let before = content(&folder);
    // A bar as long as two metres in the caster: all five of them have it.
    let text = bench.text();
    let given = "\t\treturn ka.part(\"caster\"";
    let line = text.lines().position(|line| line.starts_with(given));
    let line = line.expect("the caster is a part") + 1;
    let bar = "\t\ttable.insert(things, ka.box(2, 0.02, 0.02))\n";
    bench.with_editor(|editor, _, cx| editor.go_to_line(line, cx));
    bench.cx.run_until_parked();
    bench.cx.update(|window, cx| window.input(bar, cx));
    bench.settle();
    assert!(bench.text().contains(bar.trim()));
    bench.wait("the bars", |bench| bench.width() > width + 1.0);
    bench.settle();
    assert_eq!(bench.wrong(), None);
    // Its dot is on its own tab, and beside the chair it is typed in.
    assert!(bench.sees("script-save"));
    let is_beside = |library: &Library, name: &str| {
        let model = fs::canonicalize(folder.join(name)).unwrap();
        library.kept.unkept(&model).is_some()
    };
    assert!(bench.read(|library| is_beside(library, "chair.kasset")));
    assert!(!bench.read(|library| is_beside(library, "caster.kasset")));
    assert_eq!(content(&folder), before);
}

#[gpui_kit::test]
fn save_writes_the_text_and_nothing_else(cx: &mut TestAppContext) {
    // Its lines end in two ways, and the last one has no end.
    let text = wide("1").replacen('\n', "\r\n", 2);
    let (mut bench, file) = typing(&text, cx);
    let folder = file.parent().unwrap().to_owned();
    fs::write(folder.join("notes.txt"), "another").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    bench.press("ctrl-s");
    assert!(bench.toasts().is_empty());

    bench.types("3");
    bench.wait_for_width_of_typed(3.0);
    let mut before = content(&folder);
    assert_eq!(kept_texts(&state_in(&bench.home)).len(), 1);
    let looks = bench.looks();
    bench.press("ctrl-s");
    bench.is_done();
    let after = content(&folder);
    let written = text.replacen("wide = 1", "wide = 3", 1);
    assert_eq!(String::from_utf8_lossy(&after[&file].0), written);
    before.insert(file.clone(), after[&file].clone());
    // The folder is dated by what is written in it.
    before.insert(folder.clone(), after[&folder].clone());
    assert_eq!(after, before);
    let rights = fs::metadata(&file).unwrap().permissions();
    assert_eq!(rights.mode() & 0o777, 0o640);

    assert_eq!(bench.toasts(), ["a.kasset saved"]);
    assert!(!bench.is_unsaved(&file));
    assert!(kept_texts(&state_in(&bench.home)).is_empty());
    // The watch tells of it, and it is no news.
    bench.changed(&super::again::saved(&file));
    bench.is_done();
    assert!(!bench.sees("script-over-line") && !bench.is_unsaved(&file));
    assert!((bench.width() - 3.0).abs() < 1e-4);
    assert_eq!(bench.looks(), looks);

    // By the button, and out of the text.
    bench.types("2");
    bench.press("escape");
    bench.press("ctrl-s");
    bench.is_done();
    let written = text.replacen("wide = 1", "wide = 2", 1);
    assert_eq!(fs::read_to_string(&file).unwrap(), written);
    bench.press("ctrl-e");
    bench.press("ctrl-e");
    bench.types("4");
    bench.click("script-save");
    bench.is_done();
    let written = text.replacen("wide = 1", "wide = 4", 1);
    assert_eq!(fs::read_to_string(&file).unwrap(), written);
}

#[gpui_kit::test]
fn save_is_undone(cx: &mut TestAppContext) {
    let first = wide("1").replace('\n', "\r\n");
    let (mut bench, file) = typing(&first, cx);
    bench.types("3");
    bench.press("ctrl-s");
    bench.is_done();
    let third = first.replacen("wide = 1", "wide = 3", 1);
    assert_eq!(fs::read_to_string(&file).unwrap(), third);
    bench.click("toast-1-action");
    bench.is_done();
    assert_eq!(fs::read_to_string(&file).unwrap(), first);
    // What was typed is there, and is to be saved again.
    assert!(bench.is_unsaved(&file) && bench.toasts().is_empty());
    assert!(bench.text().starts_with("local wide = 3\n"));
    assert!((bench.width() - 3.0).abs() < 1e-4);

    // Something else wrote it since: it is left.
    bench.press("ctrl-s");
    bench.is_done();
    let theirs = wide("5");
    fs::write(&file, &theirs).unwrap();
    bench.click("toast-2-action");
    bench.is_done();
    assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
    let said = "a.kasset is left as it is | It was changed elsewhere since it was saved.";
    assert_eq!(bench.toasts(), [said]);
}

#[gpui_kit::test]
fn a_closed_tab_asks_and_shows_the_lines(cx: &mut TestAppContext) {
    let first = wide("1");
    let (mut bench, file) = typing(&first, cx);
    bench.types("3");
    // Something is tried on it too: there is one question.
    bench.tries("stool/foot", 0.5);
    bench.press("ctrl-w");
    assert!(bench.is_asked_to_leave());
    assert!(bench.sees("leave-lines-0") && bench.sees("leave-picture-as-opened"));
    let lost = bench.read(|library| library.closing.lost_lines());
    assert_eq!(lost, ["-local wide = 1", "+local wide = 3"]);

    // Cancel: nothing moved.
    bench.press("escape");
    assert!(!bench.is_asked_to_leave() && bench.is_unsaved(&file));
    assert_eq!(bench.tabs().1, 1);

    // Thrown away: the text is the one of the file, and the model is as it is written.
    bench.press("ctrl-w");
    bench.click("leave-danger");
    bench.is_done();
    assert!(bench.tabs().0.is_empty() && !bench.is_asked_to_leave());
    assert_eq!(fs::read_to_string(&file).unwrap(), first);
    assert!(bench.tried().is_empty());
    assert!(kept_texts(&state_in(&bench.home)).is_empty());
    bench.wait_for_width(1.0);

    // Save, before the hand rests.
    bench.press("ctrl-e");
    bench.types_at(1, "2");
    bench.press("ctrl-w");
    assert!(bench.is_asked_to_leave());
    assert_eq!(bench.label("leave-action"), "Save");
    assert!(!bench.sees("leave-picture-as-opened"));
    bench.click("leave-action");
    bench.is_done();
    assert!(!bench.is_asked_to_leave());
    assert!(bench.tabs().0.is_empty(), "{:?}", bench.toasts());
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("2"));

    // What cannot be saved keeps its tab.
    bench.press("ctrl-e");
    bench.types("3");
    fs::write(&file, wide("7")).unwrap();
    bench.press("ctrl-w");
    bench.click("leave-action");
    bench.is_done();
    assert_eq!(bench.tabs().1, 1);
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("7"));
    assert!(bench.text().starts_with("local wide = 3\n"));
}

#[gpui_kit::test]
fn many_lost_lines_are_counted(cx: &mut TestAppContext) {
    let (mut bench, _) = typing(&wide("1"), cx);
    bench.with_editor(|editor, _, cx| editor.go_to_line(1, cx));
    bench.cx.run_until_parked();
    let lines = "-- A line.\n".repeat(20);
    bench.cx.update(|window, cx| window.input(&lines, cx));
    bench.settle();
    bench.press("ctrl-w");
    let lost = bench.read(|library| library.closing.lost_lines());
    assert_eq!((lost.len(), &*lost[8]), (9, "and 12 more"));
}

#[gpui_kit::test]
fn an_unsaved_text_comes_back_after_a_crash(cx: &mut TestAppContext) {
    let first = wide("1");
    let (mut bench, file) = typing(&first, cx);
    let folder = file.parent().unwrap().to_owned();
    bench.types("3");
    bench.wait_for_width_of_typed(3.0);
    // What is on the disk now is all that a crash leaves.
    let crashed = || {
        let home = tempfile::tempdir().unwrap();
        copy_all(&bench.home.path().join("state"), &home.path().join("state"));
        home
    };
    let (home, other) = (crashed(), crashed());
    let [kept] = &kept_texts(&state_in(&home))[..] else {
        panic!("one text is kept");
    };
    let own = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let [real] = &kept_texts(&state_in(&bench.home))[..] else {
        panic!("one text is kept");
    };
    assert_eq!((own(real), own(real.parent().unwrap())), (0o600, 0o700));
    assert!(kept.exists());

    let mut again = Bench::starts_scripts(home, &folder, cx);
    again.wait("the model", |bench| bench.shown().is_some());
    again.wait_for_width_of_typed(3.0);
    again.press("ctrl-e");
    assert!(again.is_unsaved(&file) && !again.sees("script-over-line"));
    assert!(again.text().starts_with("local wide = 3\n"));
    assert_eq!(fs::read_to_string(&file).unwrap(), first);
    again.press("ctrl-s");
    again.is_done();
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("3"));

    // The file is another one: both are there, and it is asked which one stays.
    fs::write(&file, wide("5")).unwrap();
    let mut later = Bench::starts_scripts(other, &folder, cx);
    later.wait("the model", |bench| bench.shown().is_some());
    later.press("ctrl-e");
    later.is_done();
    assert_eq!(
        later.label("script-over-line"),
        "a.kasset changed on the disk"
    );
    later.press("ctrl-s");
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("5"));
    later.click("script-mine");
    assert!(!later.sees("script-over-line") && later.is_unsaved(&file));
    later.press("ctrl-s");
    later.is_done();
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("3"));
}

#[gpui_kit::test]
fn what_is_typed_as_the_window_closes_is_kept(cx: &mut TestAppContext) {
    let (mut bench, file) = typing(&wide("1"), cx);
    // The hand does not rest.
    bench.types_at(1, "4");
    let home = bench.close();
    let folder = file.parent().unwrap();
    let mut again = Bench::starts_scripts(home, folder, cx);
    again.wait("the model", |bench| bench.shown().is_some());
    again.wait_for_width_of_typed(4.0);
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("1"));
}

#[gpui_kit::test]
fn a_damaged_text_stops_nothing(cx: &mut TestAppContext) {
    let (mut bench, file) = typing(&wide("1"), cx);
    bench.types("4");
    let home = bench.close();
    let [kept] = &kept_texts(&state_in(&home))[..] else {
        panic!("one text is kept");
    };
    fs::write(kept, b"\xff\x00 not a text").unwrap();
    let mut again = Bench::starts_scripts(home, file.parent().unwrap(), cx);
    again.wait("the model", |bench| bench.shown().is_some());
    again.wait_for_width(1.0);
    let said = again.toasts();
    assert!(
        said[0].starts_with("A text that was not saved cannot be read"),
        "{said:?}"
    );
}

#[gpui_kit::test]
fn a_file_that_changes_under_a_text_asks(cx: &mut TestAppContext) {
    let (mut bench, file) = typing(&wide("1"), cx);
    bench.types("3");
    bench.elsewhere(&file, &wide("5"));
    assert_eq!(
        bench.label("script-over-line"),
        "a.kasset changed on the disk"
    );
    assert!(bench.text().starts_with("local wide = 3\n"));
    // It is asked: `Save` does not choose.
    bench.press("ctrl-s");
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("5"));
    bench.click("script-take");
    bench.wait_for_width_of_typed(5.0);
    assert!(!bench.is_unsaved(&file) && !bench.sees("script-over-line"));
    assert_eq!(bench.text(), wide("5"));

    // Nobody told of it: it is seen as it is saved.
    bench.types("3");
    fs::write(&file, wide("6")).unwrap();
    bench.press("ctrl-s");
    bench.is_done();
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("6"));
    assert!(bench.sees("script-over-line"));
    bench.click("script-mine");
    bench.press("ctrl-s");
    bench.is_done();
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("3"));
}

#[gpui_kit::test]
fn a_read_only_file_is_said(cx: &mut TestAppContext) {
    let first = wide("1");
    let (mut bench, file) = typing(&first, cx);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).unwrap();
    bench.types("3");
    bench.press("ctrl-s");
    bench.is_done();
    let said = bench.toasts();
    let [said] = &said[..] else {
        panic!("{said:?}");
    };
    assert!(said.starts_with("a.kasset is not saved | "), "{said}");
    assert!(
        said.contains("read-only") && said.ends_with("still here."),
        "{said}"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), first);
    assert!(bench.is_unsaved(&file));
    assert!(bench.text().starts_with("local wide = 3\n"));
    // It is allowed again.
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    bench.press("ctrl-s");
    bench.is_done();
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("3"));
}

#[gpui_kit::test]
fn a_script_that_may_not_run_is_only_read(cx: &mut TestAppContext) {
    let text = wide("1");
    let (mut bench, folder) = scripts(&[("a.kasset", &text)], cx);
    bench.open(&folder);
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    bench.click("read-it");
    assert!(!bench.sees("script-over-line"));
    bench.press("x");
    assert_eq!(bench.text(), text);
    assert!(bench.label("script-over-line").starts_with("Only read"));
    assert!(!bench.sees("script-save"));
    // As soon as they run, it is typed in.
    bench.click("run-scripts");
    bench.wait("the model", |bench| bench.shown().is_some());
    bench.settle();
    assert!(!bench.sees("script-over-line"));
    // The keyboard is on the button that was pressed.
    bench.press("ctrl-e");
    bench.press("ctrl-e");
    bench.types("2");
    bench.wait_for_width_of_typed(2.0);
}

#[gpui_kit::test]
fn the_keys_of_the_text_are_its_own(cx: &mut TestAppContext) {
    let (mut bench, file) = typing(&wide("1"), cx);
    bench.tries("stool/foot", 0.5);
    let tried = bench.tried();
    bench.types("3");
    bench.press("ctrl-z");
    // The trial is not what is taken back.
    assert_eq!(bench.tried(), tried);
    assert!(!bench.text().starts_with("local wide = 3\n"));
    bench.press("tab");
    assert!(bench.text().contains('\t'));
    bench.press("escape");
    bench.press("ctrl-z");
    assert!(bench.tried().is_empty());
    // As saved, in one step that the text can take back.
    bench.click("script-back");
    assert_eq!(bench.text(), wide("1"));
    assert!(!bench.is_unsaved(&file));
    bench.click("script-undo");
    assert!(bench.text().contains('\t') && bench.is_unsaved(&file));
}

#[gpui_kit::test]
fn a_text_is_saved_to_be_exported(cx: &mut TestAppContext) {
    let (mut bench, file) = typing(&wide("1"), cx);
    let folder = file.parent().unwrap().to_owned();
    let made = folder.join("a.glb");
    bench.types("3");
    bench.click("export-pill");
    assert_eq!(bench.label("export-do"), "Save and export");
    assert_eq!(bench.label("export-first"), "First saves a.kasset");
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("1"));
    bench.click("export-do");
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("3"));
    assert_eq!(
        bench.toasts(),
        ["a.glb exported | a.kasset saved. In opened"]
    );
    assert!((width_of(&made) - 3.0).abs() < 1e-4);
    bench.is_done();
    assert!(!bench.is_unsaved(&file));

    // What is typed puts no export out of date.
    bench.press("ctrl-e");
    bench.press("ctrl-e");
    bench.types("2");
    bench.wait_for_width_of_typed(2.0);
    assert_eq!(bench.label("export-pill"), "Export");
    assert_eq!(records(&folder)[0].1.is_current, Ok(true));

    // Something is tried too: one word, and a name is asked for it.
    bench.tries("stool/foot", 0.5);
    bench.click("export-pill");
    assert_eq!(bench.label("export-do"), "Save and export");
    let said = "First saves a.kasset, and keeps what is tried";
    assert_eq!(bench.label("export-first"), said);
    bench.click("export-do");
    assert!(bench.sees("part-name-field"), "no name is asked");
    bench.write("Metal");
    bench.press("enter");
    bench.settle();
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("2"));
    assert_eq!(the_only(&file).name, "Metal");
    assert!((width_of(&folder.join("a-metal.glb")) - 2.0).abs() < 1e-4);
    assert!((width_of(&made) - 3.0).abs() < 1e-4);

    // A text that cannot be saved is not exported.
    bench.press("ctrl-e");
    bench.types("5");
    fs::write(&file, wide("6")).unwrap();
    let before = fs::read(folder.join("a-metal.glb")).unwrap();
    bench.click("export-pill");
    bench.click("export-do");
    bench.is_done();
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("6"));
    assert_eq!(fs::read(folder.join("a-metal.glb")).unwrap(), before);
    let said = bench.toasts();
    let is_said = |said: &String| said.starts_with("a.kasset is not saved | ");
    assert!(said.iter().any(is_said), "{said:?}");
}

#[gpui_kit::test]
fn typing_in_a_long_script_never_waits(cx: &mut TestAppContext) {
    let text = format!(
        "{}{}",
        wide("1"),
        "\n-- A line of a long script.".repeat(10_000)
    );
    let (mut bench, _) = typing(&text, cx);
    let mut longest = Duration::ZERO;
    let mut sum = Duration::ZERO;
    bench.with_editor(|editor, _, cx| editor.go_to_line(5_000, cx));
    bench.cx.run_until_parked();
    for _ in 0..50 {
        let start = Instant::now();
        bench.cx.update(|window, cx| window.input("a", cx));
        bench.cx.update(|window, cx| window.simulate_next_frame(cx));
        let took = start.elapsed();
        longest = longest.max(took);
        sum += took;
        bench.pass(16);
    }
    // A frame that nothing changed compares nothing.
    let view = bench.read(|library| library.view.clone());
    let start = Instant::now();
    for _ in 0..50 {
        view.update(&mut bench.cx, |_, cx| cx.notify());
        bench.cx.run_until_parked();
        bench.cx.update(|window, cx| window.simulate_next_frame(cx));
    }
    let still = start.elapsed() / 50;
    let start = Instant::now();
    view.update(&mut bench.cx, ModelView::take_all_typed);
    let taken = start.elapsed();
    println!(
        "a key: {:?}, at most {longest:?}; a still frame: {still:?}; a rest: {taken:?}",
        sum / 50
    );
    // Without optimization, on a machine of others.
    assert!(sum / 50 < Duration::from_millis(100), "{:?}", sum / 50);
    assert!(taken < Duration::from_millis(500), "{taken:?}");
}
