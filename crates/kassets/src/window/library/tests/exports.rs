//! A script is exported from the window: the button over the picture, its list, and what they do on the
//! disk. The scripts are run for real, and all is read again where it was written.

use kassets_core::exports::{Checked, Export, Exports, Place};

use super::keeping::the_only;
use super::scripts::{a_box, trusted};
use super::*;

/// A part of the model of [`a_box`].
const TOP: &str = "stool/top";

/// All that is in a folder, by its path: the bytes of a file, and nothing for a folder.
pub(super) fn all_of(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let all = content(folder).into_iter();
    all.map(|(path, (bytes, _))| (path, bytes)).collect()
}

/// What the records of a project say, and what there is to say of them.
fn records(folder: &Path) -> Vec<(Export, Checked)> {
    let exports = Exports::of(&Folder::open(folder).unwrap()).unwrap();
    let listed = exports.list().unwrap();
    assert!(listed.unread.is_empty(), "{:?}", listed.unread);
    let checked = exports.check(&listed);
    listed.exports.into_iter().zip(checked).collect()
}

/// How wide the model of a file is.
fn width_of(file: &Path) -> f32 {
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
    assert_eq!(bench.exporting(), "Keep and export");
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
