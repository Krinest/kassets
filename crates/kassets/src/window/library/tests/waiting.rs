//! A text that is not saved, whose script is not there any more: it is said, seen, and becomes a
//! script again or is given up.

use std::os::unix::fs::symlink;

use kassets_core::unsaved::{Text, Unsaved, number_of};

use super::scripts::{a_box, trusted};
use super::typing::{kept_texts, typing, wide};
use super::*;

const ONE: &str =
    "chair.kasset is not there any more | What was typed in it and not saved is kept.";
const TWO: &str =
    "2 scripts are not there any more | What was typed in them and not saved is kept.";

/// A window on a folder with a stool, after one that left texts that are not saved: each with its
/// script, the model it was typed beside and how wide its box is.
fn after(texts: &[(&str, &str, &str)], cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = trusted(&[("stool.kasset", &a_box("1"))], cx);
    bench.wait("the model", |bench| bench.shown().is_some());
    let home = bench.close();
    let unsaved = Unsaved::beside(&state_in(&home));
    for (script, model, width) in texts {
        let text = Text {
            script: folder.join(script),
            model: folder.join(model),
            base: number_of(&a_box("1")),
            text: wide(width).into(),
            over: None,
        };
        unsaved.keep(&text).unwrap();
    }
    let mut again = Bench::starts_scripts(home, &folder, cx);
    again.wait("the model", |bench| bench.shown().is_some());
    again.settle();
    (again, folder)
}

impl Bench {
    /// How many texts are not saved, on the disk.
    fn texts_kept(&self) -> usize {
        kept_texts(&state_in(&self.home)).len()
    }

    /// Whether the model says that its script is not saved.
    fn says_unsaved(&self, model: &Path) -> bool {
        self.read(|library| library.kept.unkept(model) == Some("Script not saved"))
    }

    /// The text that is seen among those that wait.
    fn waiting_text(&self) -> Option<String> {
        let text = |library: &Library, cx: &App| library.waiting.shown_text(cx);
        self.library.read_with(&self.cx, text)
    }

    fn waiting_row(&self, folder: &Path, script: &str) -> String {
        format!("waiting-{}", folder.join(script).display())
    }
}

#[gpui_kit::test]
fn a_text_without_its_script_is_said_and_shown(cx: &mut TestAppContext) {
    let chair = ("seats/chair.kasset", "seats/chair.kasset", "3");
    let arm = ("arm.kasset", "arm.kasset", "2");
    // The script of this one is there: its model has its dot, and nothing more is said.
    let stool = ("stool.kasset", "stool.kasset", "4");
    let (mut bench, folder) = after(&[chair, arm, stool], cx);
    let before = content(&folder);
    // One message for all of them.
    assert_eq!(bench.toasts(), [TWO]);
    assert!(!bench.sees("waiting") && bench.says_unsaved(&folder.join("stool.kasset")));

    bench.click("toast-1-action");
    assert!(bench.sees("waiting") && bench.toasts().is_empty());
    assert_eq!(bench.label("waiting-place"), "arm.kasset");
    assert_eq!(bench.waiting_text(), Some(wide("2")));
    let row = bench.waiting_row(&folder, "seats/chair.kasset");
    bench.click(&row);
    assert_eq!(bench.label("waiting-place"), "seats/chair.kasset");
    assert_eq!(bench.waiting_text(), Some(wide("3")));
    // The keys go through the list too.
    bench.press("up");
    assert_eq!(bench.waiting_text(), Some(wide("2")));
    // Those of the window do nothing under it.
    bench.press("ctrl-n");
    assert!(!bench.sees("new-script-text"));

    // It is left as it is, and nothing was written by being looked at.
    bench.press("escape");
    assert!(!bench.sees("waiting"));
    assert_eq!((bench.texts_kept(), content(&folder)), (3, before));

    // It is said once: again only when the folder is opened again.
    bench.settle();
    assert!(bench.toasts().is_empty());
    bench.open(&folder);
    assert_eq!(bench.toasts(), [TWO]);
}

#[gpui_kit::test]
fn save_makes_the_script_again(cx: &mut TestAppContext) {
    let chair = ("seats/chair.kasset", "seats/chair.kasset", "3");
    let (mut bench, folder) = after(&[chair], cx);
    let file = folder.join("seats/chair.kasset");
    assert_eq!(bench.toasts(), [ONE]);
    bench.click("toast-1-action");
    // The only one needs no list.
    let row = bench.waiting_row(&folder, "seats/chair.kasset");
    assert!(!bench.sees(&row));
    assert!(!folder.join("seats").exists());

    bench.click("waiting-save");
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("3"));
    assert_eq!(bench.toasts(), ["chair.kasset saved | seats/chair.kasset"]);
    assert!(!bench.sees("waiting"));
    // The folder that is opened comes before those it holds.
    assert_eq!(bench.names(), ["stool", "chair"]);
    assert!(!bench.says_unsaved(&file));
    assert_eq!(bench.texts_kept(), 0);

    // Taken back, the file and its folder are gone, and the text waits again.
    bench.click("toast-2-action");
    assert!(!folder.join("seats").exists());
    assert_eq!(bench.toasts(), [ONE]);
    assert_eq!(bench.texts_kept(), 1);
}

#[gpui_kit::test]
fn a_text_that_is_given_up_can_be_brought_back(cx: &mut TestAppContext) {
    let chair = ("seats/chair.kasset", "seats/chair.kasset", "3");
    let arm = ("arm.kasset", "arm.kasset", "2");
    let (mut bench, folder) = after(&[chair, arm], cx);
    let before = content(&folder);
    bench.click("toast-1-action");
    bench.click("waiting-give-up");
    // The next one is there.
    assert_eq!(bench.toasts(), ["The text of arm.kasset is given up"]);
    assert_eq!(bench.waiting_text(), Some(wide("3")));
    assert_eq!(bench.texts_kept(), 1);
    bench.click("toast-2-action");
    let row = bench.waiting_row(&folder, "arm.kasset");
    assert!(bench.sees(&row) && bench.texts_kept() == 2);

    // After the last one the window is there again, and what comes back is said again.
    bench.click("waiting-give-up");
    bench.click("waiting-give-up");
    assert!(!bench.sees("waiting") && bench.texts_kept() == 0);
    bench.library.update(&mut bench.cx, Library::undo);
    bench.settle();
    assert_eq!(bench.toasts(), [ONE.replace("chair", "arm")]);
    bench.library.update(&mut bench.cx, Library::undo);
    bench.settle();
    assert_eq!(bench.toasts(), [TWO]);
    assert_eq!((bench.texts_kept(), content(&folder)), (2, before));
}

#[gpui_kit::test]
fn a_script_that_came_back_is_not_written_over(cx: &mut TestAppContext) {
    let chair = ("chair.kasset", "chair.kasset", "3");
    let (mut bench, folder) = after(&[chair], cx);
    let file = folder.join("chair.kasset");
    bench.click("toast-1-action");
    fs::write(&file, wide("5")).unwrap();
    bench.click("waiting-save");
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("5"));
    assert!(!bench.sees("waiting"));
    let said = bench.toasts();
    assert!(
        said[0].starts_with("chair.kasset is there again | "),
        "{said:?}"
    );

    // Its text is beside it, where it is asked which one stays.
    assert_eq!(bench.tabs().0, ["chair"]);
    assert!(bench.says_unsaved(&file) && bench.texts_kept() == 1);
    bench.press("ctrl-tab");
    bench.is_done();
    bench.press("ctrl-e");
    bench.is_done();
    assert_eq!(
        bench.label("script-over-line"),
        "chair.kasset changed on the disk"
    );
    assert_eq!(bench.text(), wide("3"));
}

#[gpui_kit::test]
fn a_script_is_not_made_again_through_a_link(cx: &mut TestAppContext) {
    let chair = ("seats/chair.kasset", "seats/chair.kasset", "3");
    let (mut bench, folder) = after(&[chair], cx);
    let elsewhere = bench.folder("elsewhere", &[]);
    symlink(&elsewhere, folder.join("seats")).unwrap();
    bench.click("toast-1-action");
    bench.click("waiting-save");
    let said = "chair.kasset is not saved | Something is at its place: it is left as it is. \
                What is typed is still here.";
    assert_eq!(bench.toasts(), [said]);
    assert_eq!(bench.waiting_text(), Some(wide("3")));
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
    // Once it is not there any more, nothing stops it.
    fs::remove_file(folder.join("seats")).unwrap();
    bench.click("waiting-save");
    let file = folder.join("seats/chair.kasset");
    assert_eq!(fs::read_to_string(file).unwrap(), wide("3"));
}

#[gpui_kit::test]
fn a_script_that_goes_away_is_saved_from_its_tab(cx: &mut TestAppContext) {
    let (mut bench, file) = typing(&wide("1"), cx);
    bench.types("3");
    bench.wait_for_width_of_typed(3.0);
    fs::remove_file(&file).unwrap();
    bench.press("ctrl-s");
    bench.is_done();
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("3"));
    assert_eq!(bench.toasts(), ["a.kasset saved"]);
    assert_eq!(bench.texts_kept(), 0);
}

#[gpui_kit::test]
fn a_folder_that_lost_its_only_script_says_it_too(cx: &mut TestAppContext) {
    let chair = ("chair.kasset", "chair.kasset", "3");
    let (bench, folder) = after(&[chair], cx);
    let home = bench.close();
    fs::remove_file(folder.join("stool.kasset")).unwrap();
    let mut bench = Bench::starts_scripts(home, &folder, cx);
    assert!(bench.sees("no-model"));
    assert_eq!(bench.toasts(), [ONE]);
    bench.click("toast-1-action");
    bench.click("waiting-save");
    bench.wait("the chair", |bench| bench.shown().is_some());
    assert_eq!(bench.names(), ["chair"]);
}
