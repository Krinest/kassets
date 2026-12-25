//! A script is exported from the window: the button over the picture, its list, and what they do on the
//! disk. The scripts are run for real, and all is read again where it was written.

use kassets_core::exports::{Checked, Export, Exports, Place};

use super::keeping::the_only;
use super::scripts::{a_box, scripts, trusted};
use super::settings::STOOL;
use super::*;
use crate::script::Script;

/// A part of the model of [`a_box`].
const TOP: &str = "stool/top";

/// All that is in a folder, by its path: the bytes of a file, and nothing for a folder.
pub(super) fn all_of(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let all = content(folder).into_iter();
    all.map(|(path, (bytes, _))| (path, bytes)).collect()
}

/// What the records of a project say, and what there is to say of them.
pub(super) fn records(folder: &Path) -> Vec<(Export, Checked)> {
    let exports = Exports::of(&Folder::open(folder).unwrap()).unwrap();
    let listed = exports.list().unwrap();
    assert!(listed.unread.is_empty(), "{:?}", listed.unread);
    let checked = exports.check(&listed);
    listed.exports.into_iter().zip(checked).collect()
}

/// How wide the model of a file is.
pub(super) fn width_of(file: &Path) -> f32 {
    let folder = Folder::open(file.parent().unwrap()).unwrap();
    let model = kassets_core::read_model(&folder, file, &Limits::default()).unwrap();
    model.model.bounds().unwrap().size().x
}

impl Bench {
    /// What the button over the picture says.
    fn exporting(&mut self) -> String {
        self.label("export-pill")
    }

    /// Makes an export from the list of the button, as it is offered.
    fn exports(&mut self) {
        self.click("export-pill");
        self.click("export-do");
    }
}

impl Bench {
    fn types_a_file(&mut self) -> bool {
        let input = self.read(|library| library.exporting.input.clone());
        self.cx
            .update(|window, cx| input.focus_handle(cx).is_focused(window))
    }

    fn typed_file(&self) -> String {
        self.library.read_with(&self.cx, |library, cx| {
            library.exporting.input.read(cx).value().to_string()
        })
    }

    /// The desktop gives this folder for the export.
    fn goes_in(&mut self, folder: PathBuf) {
        self.click("export-folder");
        assert!(self.cx.did_prompt_for_paths());
        self.cx.simulate_path_prompt_response(|options| {
            assert!(options.directories && !options.files && !options.multiple);
            Some(vec![folder])
        });
        self.settle();
    }
}

/// A script that gives a box one metre wide, in the picture.
fn stool(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = trusted(&[("stool.luau", &a_box("1"))], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    (bench, folder)
}

#[gpui_kit::test]
fn an_export_is_made_from_what_is_saved(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(cx);
    let file = folder.join("stool.glb");
    let looks = bench.looks();
    assert_eq!(bench.exporting(), "Export");

    // Where it goes is said before, and nothing is written for it.
    let before = all_of(&folder);
    bench.click("export-pill");
    assert_eq!(bench.label("export-do"), "Export");
    assert_eq!(all_of(&folder), before);
    bench.click("export-do");
    assert_eq!(bench.toasts(), ["stool.glb exported | In opened"]);
    let made = records(&folder);
    assert_eq!(made.len(), 1);
    let (export, checked) = &made[0];
    assert_eq!(
        (export.file.as_str(), &export.variant),
        ("stool.glb", &None)
    );
    assert_eq!(checked.is_current, Ok(true));
    assert!((width_of(&file) - 1.0).abs() < 1e-4);
    // What is looked at did not move.
    assert_eq!(bench.looks(), looks);
    assert_eq!(bench.shown().as_deref(), Some("stool"));

    // What is only tried is not exported: it is kept first, under a name that is asked.
    let plain = fs::read(&file).unwrap();
    bench.tries(TOP, 0.5);
    let tried = bench.tried();
    let before = all_of(&folder);
    bench.click("export-pill");
    assert_eq!(bench.label("export-do"), "Keep and export");
    bench.click("export-do");
    assert!(bench.sees("part-name-field"), "no name is asked");
    bench.write("Me");
    bench.press("escape");
    assert_eq!(all_of(&folder), before);
    assert_eq!(bench.tried(), tried);

    bench.click("export-pill");
    bench.click("export-do");
    bench.write("Metal");
    bench.press("enter");
    bench.settle();
    let kept = the_only(&folder.join("stool.luau"));
    assert_eq!((kept.name.as_str(), &kept.changes), ("Metal", &tried));
    let made = records(&folder);
    let files: Vec<&str> = made.iter().map(|(it, _)| it.file.as_str()).collect();
    assert_eq!(files, ["stool-metal.glb", "stool.glb"]);
    assert_eq!(made[0].0.variant.as_ref(), Some(&kept.file));
    assert_eq!(made[0].1.is_current, Ok(true));
    assert_ne!(fs::read(folder.join("stool-metal.glb")).unwrap(), plain);
    assert_eq!(fs::read(&file).unwrap(), plain);
    assert_eq!((bench.looks(), bench.tried()), (looks, tried));

    // Kept without a name when there is one already, in one click. The file is there.
    bench.tries(TOP, 0.25);
    bench.exports();
    assert!(!bench.sees("part-name-field"));
    let kept = the_only(&folder.join("stool.luau"));
    assert_eq!(kept.changes, bench.tried());
    let made = records(&folder);
    assert_eq!(made.len(), 2);
    assert!(made.iter().all(|(_, it)| it.is_current == Ok(true)));
    assert_eq!(bench.exporting(), "Export");
    bench.click("export-pill");
    assert_eq!(bench.label("export-do"), "Replace");
}

#[gpui_kit::test]
fn the_window_and_the_command_find_the_same_project(cx: &mut TestAppContext) {
    let text = a_box("1");
    let (mut bench, root) = scripts(&[("furniture/stool.luau", &text)], cx);
    fs::write(root.join(".git"), "gitdir: elsewhere").unwrap();
    let furniture = root.join("furniture");
    let script = furniture.join("stool.luau");
    let of_the_command = || {
        let script = Script::named(&script, None).unwrap_or_else(|_| panic!("it is there"));
        script.folder().root().to_owned()
    };
    assert_eq!(of_the_command(), root);

    // A folder of the repository is opened. The question names what a yes would trust.
    bench.open(&furniture);
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    assert_eq!(bench.label("run-scripts"), "Run the scripts of opened");
    bench.click("run-scripts");
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    assert_eq!(bench.names(), ["stool"]);
    bench.exports();
    assert!(furniture.join("stool.glb").is_file());
    assert!(root.join("kassets/exports").is_dir());
    assert!(!furniture.join("kassets").exists());
    let made = records(&root);
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].0.file, "furniture/stool.glb");
    assert_eq!(made[0].1.is_current, Ok(true));
    assert_eq!(of_the_command(), root);

    // The whole repository is the same project: it is not asked again.
    bench.open(&root);
    bench.wait("the model", |bench| {
        assert!(!bench.is_asked_to_run());
        bench.shown().is_some()
    });
}

#[gpui_kit::test]
fn the_count_says_what_is_out_of_date(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(cx);
    bench.exports();
    bench.click("export-pill");
    bench.click("export-detail-light");
    bench.click("export-do");
    let files = ["stool-light.glb", "stool.glb"].map(|name| folder.join(name));
    assert!(files.iter().all(|file| file.exists()));
    // None is out of date: no number.
    assert_eq!(bench.exporting(), "Export");

    bench.save(&folder.join("stool.luau"), &a_box("2"));
    bench.wait_for_width(2.0);
    assert_eq!(bench.exporting(), "Export, 2 out of date");
    // One that somebody wrote is not one that a click repairs.
    fs::write(&files[0], "by hand").unwrap();
    bench.changed(&super::again::saved(&files[0]));
    bench.settle();
    assert_eq!(bench.exporting(), "Export, 1 out of date");

    let made = records(&folder);
    let [light, plain] = [0, 1].map(|at| made[at].0.record.clone());
    bench.click("export-pill");
    assert!(!bench.sees(&format!("export-again-{light}")));
    let why = bench.label(&format!("export-said-{light}"));
    assert!(why.starts_with("Something else has written it"), "{why}");
    bench.click(&format!("export-again-{plain}"));
    assert!((width_of(&files[1]) - 2.0).abs() < 1e-4);
    assert_eq!(fs::read(&files[0]).unwrap(), b"by hand");
    assert_eq!(bench.exporting(), "Export");
    bench.press("escape");

    // Its script is what it was: so is its export.
    let states = records(&folder);
    assert_eq!(states[0].1.place, Place::Changed);
    assert_eq!(states[1].1.is_current, Ok(true));
    bench.save(&folder.join("stool.luau"), &a_box("3"));
    bench.wait_for_width(3.0);
    assert_eq!(bench.exporting(), "Export, 1 out of date");
    bench.save(&folder.join("stool.luau"), &a_box("2"));
    bench.wait_for_width(2.0);
    assert_eq!(bench.exporting(), "Export");
}

#[gpui_kit::test]
fn an_export_is_undone(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(cx);
    let before = all_of(&folder);
    bench.exports();
    assert!(folder.join("kassets/exports").is_dir());
    bench.click("toast-1-action");
    // To the byte, and without the folders that were made for it.
    assert_eq!(all_of(&folder), before);
    assert_eq!(bench.exporting(), "Export");

    // The file of before comes back, by the keys.
    bench.exports();
    bench.save(&folder.join("stool.luau"), &a_box("2"));
    bench.wait_for_width(2.0);
    let before = all_of(&folder);
    bench.exports();
    assert_ne!(all_of(&folder), before);
    bench.press("ctrl-z");
    assert_eq!(all_of(&folder), before);
    assert_eq!(bench.exporting(), "Export, 1 out of date");

    // What something else wrote since is not ours to take away.
    bench.exports();
    fs::write(folder.join("stool.glb"), "somebody else's").unwrap();
    let before = all_of(&folder);
    bench.press("ctrl-z");
    assert_eq!(all_of(&folder), before);
    let last = bench.toasts().pop().unwrap();
    assert!(last.starts_with("Nothing was undone | "), "{last}");
}

#[gpui_kit::test]
fn an_export_goes_where_it_is_told(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(cx);
    let out = folder.join("out");
    fs::create_dir(&out).unwrap();
    bench.click("export-pill");
    assert_eq!(bench.label("export-place"), "Beside its script");

    // No window of the desktop chooses one: the usual place stays, and it is said.
    bench.library.update(&mut bench.cx, |library, cx| {
        library.export_folder_chosen(Err("no portal".to_owned()), cx);
    });
    bench.settle();
    let notice = bench.label("export-notice");
    assert!(
        notice.starts_with("No window to choose a folder"),
        "{notice}"
    );
    assert_eq!(bench.label("export-place"), "Beside its script");

    // Out of the project, nothing would say that it is out of date.
    let before = all_of(&folder);
    let away = folder.parent().unwrap().to_owned();
    bench.goes_in(away);
    let why = bench.label("export-place");
    assert!(why.starts_with("It is out of the project"), "{why}");
    bench.click("export-do");
    assert_eq!(all_of(&folder), before);

    bench.goes_in(out.clone());
    assert!(!bench.sees("export-notice"));
    assert_eq!(bench.label("export-place"), "In out");
    // A name is typed, and Enter exports.
    bench.click("export-file");
    assert!(bench.types_a_file(), "the field has not the keyboard");
    bench.press("ctrl-a");
    bench.write("seat.fbx");
    assert_eq!(bench.typed_file(), "seat.fbx");
    let why = bench.label("export-place");
    assert!(why.starts_with("FBX is not written yet"), "{why}");
    bench.press("enter");
    assert_eq!(all_of(&folder), before);
    bench.press("ctrl-a");
    bench.write("seat");
    assert_eq!(bench.label("export-place"), "In out");
    bench.press("enter");
    assert!(out.join("seat.glb").exists());
    assert_eq!(bench.toasts(), ["seat.glb exported | In out"]);
    assert!(!bench.sees("export-do"), "the list is still open");

    // All as usual the next time, and Escape leaves it.
    bench.click("export-pill");
    assert_eq!(bench.label("export-place"), "Beside its script");
    bench.press("escape");
    assert!(!bench.sees("export-do"));
}

#[gpui_kit::test]
fn one_that_fails_does_not_stop_the_others(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(cx);
    let out = folder.join("out");
    fs::create_dir(&out).unwrap();
    bench.click("export-pill");
    bench.goes_in(out.clone());
    bench.click("export-do");
    bench.exports();
    bench.click("export-pill");
    bench.click("export-detail-light");
    bench.click("export-do");
    bench.save(&folder.join("stool.luau"), &a_box("2"));
    bench.wait_for_width(2.0);
    assert_eq!(bench.exporting(), "Export, 3 out of date");
    let looks = bench.looks();

    // Stopped before the first of them: nothing is written.
    let before = all_of(&folder);
    bench.library.update(&mut bench.cx, |library, cx| {
        library.export_again(|_| true, cx);
        library.stop_exports(cx);
    });
    bench.settle();
    assert_eq!(all_of(&folder), before);
    let last = bench.toasts().pop().unwrap();
    assert_eq!(last, "Nothing was exported | It was stopped.");
    assert_eq!(bench.exporting(), "Export, 3 out of date");

    let allow = |mode| fs::set_permissions(&out, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o555);
    bench.click("export-pill");
    bench.click("export-all");
    allow(0o755);
    let last = bench.toasts().pop().unwrap();
    assert!(
        last.starts_with("1 of 3 files were not exported | stool.glb: "),
        "{last}"
    );
    assert_eq!(bench.exporting(), "Export, 1 out of date");
    for name in ["stool.glb", "stool-light.glb"] {
        assert!((width_of(&folder.join(name)) - 2.0).abs() < 1e-4);
    }
    let made = records(&folder);
    let late = made
        .iter()
        .find(|(it, _)| it.file == "out/stool.glb")
        .unwrap();
    let id = late.0.record.clone();
    let why = bench.label(&format!("export-said-{id}"));
    assert!(why.starts_with("Not exported: "), "{why}");
    bench.click(&format!("export-again-{id}"));
    assert_eq!(bench.exporting(), "Export");
    assert_eq!(bench.looks(), looks);
    bench.press("escape");

    // Those that were asked for together are taken back together.
    bench.press("ctrl-z");
    assert_eq!(bench.exporting(), "Export, 1 out of date");
    bench.press("ctrl-z");
    assert_eq!(all_of(&folder), before);
    assert_eq!(bench.exporting(), "Export, 3 out of date");
}

#[gpui_kit::test]
fn only_a_script_that_runs_has_the_button(cx: &mut TestAppContext) {
    let (mut bench, folder) = scripts(&[("stool.luau", &a_box("1"))], cx);
    fs::copy(demo().join("chair.glb"), folder.join("chair.glb")).unwrap();
    bench.open(&folder);
    bench.wait("the chair", |bench| bench.shown().is_some());
    bench.settle();
    assert_eq!(bench.shown().as_deref(), Some("chair"));
    assert!(!bench.sees("export-pill"));
    bench.press("down");
    bench.wait("the question", |bench| {
        bench.told().is_some_and(|title| title.starts_with("Run "))
    });
    bench.settle();
    assert!(!bench.sees("export-pill"));
    bench.click("run-scripts");
    bench.wait("the stool", |bench| {
        bench.shown().as_deref() == Some("stool")
    });
    bench.settle();
    assert_eq!(bench.exporting(), "Export");
    bench.press("up");
    bench.wait("the chair", |bench| {
        bench.shown().as_deref() == Some("chair")
    });
    bench.settle();
    assert!(!bench.sees("export-pill"));
}

#[gpui_kit::test]
fn a_setting_that_is_tried_is_kept_to_be_exported(cx: &mut TestAppContext) {
    let (mut bench, folder) = trusted(&[("stool.luau", STOOL)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.exports();
    let plain = width_of(&folder.join("stool.glb"));
    bench.press("p");
    bench.drags("width", &[0.4, 0.6]);
    let (wide, tried) = (bench.width(), bench.choices());
    assert!(wide > plain);
    // The script is what it was, and so is its export.
    assert_eq!(bench.exporting(), "Export");

    bench.click("export-pill");
    assert_eq!(bench.label("export-do"), "Keep and export");
    bench.click("export-do");
    bench.write("Wide");
    bench.press("enter");
    let kept = the_only(&folder.join("stool.luau"));
    assert_eq!(kept.changes.choices(), &tried);
    assert!((width_of(&folder.join("stool-wide.glb")) - wide).abs() < 1e-4);
    assert!((width_of(&folder.join("stool.glb")) - plain).abs() < 1e-4);
    assert!(
        records(&folder)
            .iter()
            .all(|(_, it)| it.is_current == Ok(true))
    );
}
