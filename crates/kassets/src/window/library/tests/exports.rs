//! A script is exported from the window: the button over the picture, its list, and what they do on the
//! disk. The scripts are run for real, and all is read again where it was written.

use std::cell::Cell;

use kassets_core::changes::{LayerChange, Said, Setting, Tint};
use kassets_core::exports::{Checked, Export, Exports, Place};
use kassets_core::solids::Detail;

use super::again::left;
use super::column::model;
use super::keeping::the_only;
use super::scripts::{a_box, scripts, trusted};
use super::settings::STOOL;
use super::*;
use crate::script::Script;
use crate::window::trials::Change;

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
    pub(super) fn exporting(&mut self) -> String {
        self.label("export-pill")
    }

    /// Makes an export from the list of the button, as it is offered.
    pub(super) fn exports(&mut self) {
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
pub(super) fn stool(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = trusted(&[("stool.kasset", &a_box("1"))], cx);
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
    let kept = the_only(&folder.join("stool.kasset"));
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
    let kept = the_only(&folder.join("stool.kasset"));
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
    let (mut bench, root) = scripts(&[("furniture/stool.kasset", &text)], cx);
    fs::write(root.join(".git"), "gitdir: elsewhere").unwrap();
    let furniture = root.join("furniture");
    let script = furniture.join("stool.kasset");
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

    bench.save(&folder.join("stool.kasset"), &a_box("2"));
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
    bench.save(&folder.join("stool.kasset"), &a_box("3"));
    bench.wait_for_width(3.0);
    assert_eq!(bench.exporting(), "Export, 1 out of date");
    bench.save(&folder.join("stool.kasset"), &a_box("2"));
    bench.wait_for_width(2.0);
    assert_eq!(bench.exporting(), "Export");
}

#[gpui_kit::test]
fn an_fbx_is_listed_as_a_glb_is(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(cx);
    let before = all_of(&folder);
    let file = folder.join("stool.fbx");
    bench.click("export-pill");
    bench.click("export-file");
    bench.press("ctrl-a");
    bench.write("stool.fbx");
    bench.press("enter");
    assert_eq!(bench.toasts(), ["stool.fbx exported | In opened"]);
    assert!((width_of(&file) - 1.0).abs() < 1e-4);
    assert_eq!(bench.exporting(), "Export");

    // It is out of date, and made again by a click, as a GLB.
    bench.save(&folder.join("stool.kasset"), &a_box("2"));
    bench.wait_for_width(2.0);
    assert_eq!(bench.exporting(), "Export, 1 out of date");
    let record = records(&folder)[0].0.record.clone();
    bench.click("export-pill");
    bench.click(&format!("export-again-{record}"));
    assert!((width_of(&file) - 2.0).abs() < 1e-4);
    assert_eq!(bench.exporting(), "Export");
    bench.press("escape");

    // Both are undone.
    bench.press("ctrl-z");
    bench.press("ctrl-z");
    bench.settle();
    assert!(!file.exists());
    bench.save(&folder.join("stool.kasset"), &a_box("1"));
    assert_eq!(all_of(&folder), before);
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
    bench.save(&folder.join("stool.kasset"), &a_box("2"));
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
    bench.write("seat.obj");
    assert_eq!(bench.typed_file(), "seat.obj");
    let why = bench.label("export-place");
    assert!(why.starts_with("Only GLB and FBX are written"), "{why}");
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
    bench.save(&folder.join("stool.kasset"), &a_box("2"));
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
    let (mut bench, folder) = scripts(&[("stool.kasset", &a_box("1"))], cx);
    fs::copy(demo().join("chair.glb"), folder.join("chair.glb")).unwrap();
    bench.open(&folder);
    bench.wait("the question", |bench| {
        bench.told().is_some_and(|title| title.starts_with("Run "))
    });
    bench.settle();
    assert!(!bench.sees("export-pill"));
    let chair = |bench: &mut Bench| {
        bench.click("column-files");
        bench.click(&model(&folder.join("chair.glb")));
        bench.wait("the chair", |bench| {
            bench.shown().as_deref() == Some("chair")
        });
        bench.settle();
        assert!(!bench.sees("export-pill"));
        bench.click("column-all");
        bench.click(&model(&folder.join("stool.kasset")));
    };
    chair(&mut bench);
    bench.wait("the question", |bench| {
        bench.told().is_some_and(|title| title.starts_with("Run "))
    });
    bench.settle();
    bench.click("run-scripts");
    bench.wait("the stool", |bench| {
        bench.shown().as_deref() == Some("stool")
    });
    bench.settle();
    assert_eq!(bench.exporting(), "Export");
    chair(&mut bench);
}

#[gpui_kit::test]
fn a_setting_that_is_tried_is_kept_to_be_exported(cx: &mut TestAppContext) {
    let (mut bench, folder) = trusted(&[("stool.kasset", STOOL)], cx);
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
    let kept = the_only(&folder.join("stool.kasset"));
    assert_eq!(kept.changes.choices(), &tried);
    assert!((width_of(&folder.join("stool-wide.glb")) - wide).abs() < 1e-4);
    assert!((width_of(&folder.join("stool.glb")) - plain).abs() < 1e-4);
    assert!(
        records(&folder)
            .iter()
            .all(|(_, it)| it.is_current == Ok(true))
    );
}

/// Three exports of the stool, which are all out of date.
fn three_late(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = stool(cx);
    bench.exports();
    bench.click("export-pill");
    bench.click("export-detail-light");
    bench.click("export-do");
    fs::create_dir(folder.join("out")).unwrap();
    bench.click("export-pill");
    bench.goes_in(folder.join("out"));
    bench.click("export-do");
    bench.save(&folder.join("stool.kasset"), &a_box("2"));
    bench.wait_for_width(2.0);
    assert_eq!(bench.exporting(), "Export, 3 out of date");
    (bench, folder)
}

#[gpui_kit::test]
fn those_that_are_made_stay_when_the_others_are_stopped(cx: &mut TestAppContext) {
    let (mut bench, folder) = three_late(cx);
    let before = all_of(&folder);
    // `Stop` comes once the first of them is written.
    let library = bench.library.clone();
    let is_stopped = Cell::new(false);
    let _stop = bench.cx.update(|_, cx| {
        cx.observe(&library, move |library, cx| {
            library.update(cx, |library, cx| {
                if library.exporting.done() == Some(1) && !is_stopped.replace(true) {
                    library.stop_exports(cx);
                }
            });
        })
    });
    bench.click("export-pill");
    bench.click("export-all");
    let last = bench.toasts().pop().unwrap();
    assert_eq!(last, "1 of 3 files exported | It was stopped.");
    let made = records(&folder);
    let current: Vec<_> = made.iter().map(|(_, it)| it.is_current.clone()).collect();
    assert_eq!(current, [Ok(true), Ok(false), Ok(false)]);
    assert!(made.iter().all(|(_, it)| it.place == Place::There));
    assert_eq!(bench.exporting(), "Export, 2 out of date");
    bench.press("escape");
    bench.press("ctrl-z");
    assert_eq!(all_of(&folder), before);
}

#[gpui_kit::test]
fn an_export_that_is_lost_is_said(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(cx);
    bench.exports();
    let id = records(&folder)[0].0.record.clone();
    fs::remove_file(folder.join("stool.glb")).unwrap();
    bench.changed(&left(&folder.join("stool.glb")));
    bench.settle();
    // No click repairs it: it is not counted.
    assert_eq!(bench.exporting(), "Export");
    bench.click("export-pill");
    let said = bench.label(&format!("export-said-{id}"));
    assert_eq!(said, "It is not in the project any more.");
    assert!(!bench.sees(&format!("export-again-{id}")));
}

#[gpui_kit::test]
fn what_the_file_will_not_hold_is_said(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(cx);
    for key in ["p", "down", "down"] {
        bench.press(key);
    }
    bench.library.update(&mut bench.cx, |library, cx| {
        library.view.update(cx, |view, cx| {
            let (targets, pieces) = (view.parts.targets(), view.parts.pieces());
            let layer = view.trials.add_layer(&targets, &pieces).unwrap();
            let tint = Setting::Tint(Said::To(Tint([200, 180, 150])));
            let change = Change::Done(LayerChange::Setting(tint));
            view.trials.change(change, Some(layer), || targets.clone());
            cx.notify();
        });
    });
    bench.settle();
    bench.click("export-pill");
    let lost = bench.label("export-lost");
    assert!(
        lost.contains("Layer 1") && lost.contains("is not written: 1 part has it"),
        "{lost}"
    );
    bench.click("export-do");
    bench.write("Painted");
    bench.press("enter");
    bench.settle();
    let last = bench.toasts().pop().unwrap();
    assert!(last.starts_with("stool-painted.glb exported | "), "{last}");
    assert!(last.contains("is not written: 1 part has it"), "{last}");
}

#[gpui_kit::test]
fn an_export_starts_from_the_detail_that_is_looked_at(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(cx);
    bench.click("export-pill");
    assert_eq!(bench.typed_file(), "stool.glb");
    bench.press("escape");

    bench.press("p");
    bench.looks_in_detail(Detail::Light);
    bench.exports();
    let made = records(&folder);
    assert_eq!(made[0].0.file, "stool-light.glb");
    assert_eq!(made[0].0.detail, Detail::Light);
}

#[gpui_kit::test]
fn an_export_that_is_replaced_keeps_its_detail(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(cx);
    bench.click("export-pill");
    bench.click("export-detail-light");
    bench.click("export-do");
    // The only one is light, and so is the next, though the model is looked at as it is.
    bench.click("export-pill");
    assert_eq!(bench.typed_file(), "stool-light.glb");
    assert_eq!(bench.label("export-do"), "Replace");
    bench.click("export-do");

    // With one of each, it is the one that is looked at.
    bench.click("export-pill");
    bench.click("export-detail-fine");
    bench.click("export-do");
    bench.click("export-pill");
    assert_eq!(bench.typed_file(), "stool.glb");

    // The file that is named is replaced as it is.
    bench.click("export-file");
    bench.press("ctrl-a");
    bench.write("stool-light");
    assert!(!bench.sees("export-other"));
    bench.press("enter");
    let details: Vec<_> = records(&folder).iter().map(|it| it.0.detail).collect();
    assert_eq!(details, [Detail::Light, Detail::Fine]);
}

#[gpui_kit::test]
fn another_detail_over_a_file_is_said(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(cx);
    bench.exports();
    bench.click("export-pill");
    assert!(!bench.sees("export-other"));
    // What a hand has chosen stays.
    bench.click("export-detail-light");
    assert_eq!(bench.typed_file(), "stool-light.glb");
    assert!(!bench.sees("export-other"));
    bench.click("export-file");
    bench.press("ctrl-a");
    bench.write("stool");
    assert_eq!(bench.label("export-other"), "stool.glb is Fine today");
    assert_eq!(bench.label("export-do"), "Replace");
    bench.press("enter");
    let made = records(&folder);
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].0.detail, Detail::Light);
}

#[gpui_kit::test]
fn tab_goes_through_the_list_of_the_exports(cx: &mut TestAppContext) {
    let (mut bench, folder) = three_late(cx);
    let rows = records(&folder);
    let rows = rows
        .iter()
        .map(|(it, _)| format!("export-again-{}", it.record));
    let others = ["all", "format", "detail", "file", "folder", "do"];
    let stops = rows.chain(others.map(|id| format!("export-{id}")));
    let stops: Vec<String> = stops.collect();
    let has_keys = |bench: &mut Bench| {
        if bench.types_a_file() {
            return "export-file".to_owned();
        }
        let is_it = |id: &&String, window: &mut Window| {
            let found = window.try_find(SharedString::from((*id).clone()));
            found.is_some_and(|it| it.try_focused() == Ok(Some(true)))
        };
        let stops = stops.iter();
        let found = bench.cx.update(|window, _| {
            let mut stops = stops;
            stops.find(|id| is_it(id, window)).cloned()
        });
        found.unwrap_or_default()
    };
    bench.click("export-pill");
    assert_eq!(has_keys(&mut bench), "export-do");
    // From the last one to the first, then down to it again.
    let mut seen = Vec::new();
    for _ in &stops {
        bench.press("tab");
        seen.push(has_keys(&mut bench));
    }
    assert_eq!(seen, stops);
    bench.press("shift-tab");
    assert_eq!(has_keys(&mut bench), "export-folder");

    // What is done takes its button away, and not the keyboard.
    for _ in 0..4 {
        bench.press("shift-tab");
    }
    assert_eq!(has_keys(&mut bench), "export-all");
    bench.press("enter");
    bench.settle();
    assert!(!bench.sees("export-all"));
    assert_eq!(has_keys(&mut bench), "export-do");
    bench.press("escape");
    assert!(!bench.sees("export-do"));
}

#[gpui_kit::test]
fn a_model_goes_in_the_folder_of_the_project(cx: &mut TestAppContext) {
    let export = "[export]\nmodels = \"models\"\n";
    let files = [("stool.kasset", &*a_box("1")), ("kassets.toml", export)];
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();

    // Where it goes is said before, and nothing is written for it.
    let before = all_of(&folder);
    bench.click("export-pill");
    assert_eq!(bench.label("export-place"), "In models/stool");
    assert_eq!(all_of(&folder), before);
    bench.click("export-do");
    assert_eq!(bench.toasts(), ["stool.glb exported | In models/stool"]);
    let (export, checked) = records(&folder).remove(0);
    assert_eq!(export.file, "models/stool/stool.glb");
    assert_eq!(checked.is_current, Ok(true));
    assert!((width_of(&folder.join("models/stool/stool.glb")) - 1.0).abs() < 1e-4);

    // Undone, the folders that were made for it go too.
    bench.click("toast-1-action");
    assert_eq!(all_of(&folder), before);
}

#[gpui_kit::test]
fn a_name_is_typed_for_the_folder_of_the_project(cx: &mut TestAppContext) {
    let export = "[export]\nmodels = \"models\"\n";
    let files = [("stool.kasset", &*a_box("1")), ("kassets.toml", export)];
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();

    // Its folder is not there yet.
    bench.click("export-pill");
    bench.click("export-file");
    bench.press("ctrl-a");
    bench.write("seat");
    assert_eq!(bench.label("export-place"), "In models/stool");
    bench.press("enter");
    assert!(folder.join("models/stool/seat.glb").is_file());
    assert_eq!(records(&folder)[0].0.file, "models/stool/seat.glb");

    // A table that is wrong leaves a folder that is chosen, as `--to` does.
    fs::write(
        folder.join("kassets.toml"),
        "[export]\nmodels = \"/models\"\n",
    )
    .unwrap();
    let out = folder.join("out");
    fs::create_dir(&out).unwrap();
    bench.click("export-pill");
    bench.goes_in(out.clone());
    assert_eq!(bench.label("export-place"), "In out");
    bench.click("export-do");
    assert!(out.join("stool.glb").is_file());
}

#[gpui_kit::test]
fn a_script_of_one_picture_is_exported_in_it(cx: &mut TestAppContext) {
    let script = "return ka.model({ version = 1, picture = { density = 64 }, make = function()\n\
                  return ka.part('stool', { ka.part('top', { ka.box(1, 0.1, 1) }) })\n\
                  end })";
    let (mut bench, folder) = trusted(&[("stool.kasset", script)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.exports();
    let made = records(&folder);
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].1.is_current, Ok(true));

    // One material, named as the script, three sets, and the distances beside: as the command
    // writes it.
    let opened = Folder::open(&folder).unwrap();
    let file = folder.join("stool.glb");
    let model = kassets_core::read_model(&opened, &file, &Limits::default()).unwrap();
    let names: Vec<&str> = model.model.materials.iter().map(|it| &*it.name).collect();
    assert_eq!(names, ["stool"]);
    let surfaces = model.model.meshes.iter().flat_map(|mesh| &mesh.surfaces);
    assert!(
        surfaces
            .into_iter()
            .all(|surface| surface.uv_sets.len() == 3)
    );
    let all = all_of(&folder);
    let distances = all.keys().filter(|path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with("stool-") && name.ends_with("_distances.png")
    });
    assert_eq!(distances.count(), 1, "{:?}", all.keys().collect::<Vec<_>>());
}
