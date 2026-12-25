//! A text that is not saved, whose script is not there any more: it is said, seen, and becomes a
//! script again or is given up.

use kassets_core::unsaved::{Text, Unsaved, number_of};

use super::scripts::{a_box, trusted};
use super::typing::{kept_texts, wide};
use super::*;

const ONE: &str = "chair.luau is not there any more | What was typed in it and not saved is kept.";
const TWO: &str =
    "2 scripts are not there any more | What was typed in them and not saved is kept.";

/// A window on a folder with a stool, after one that left texts that are not saved: each with its
/// script, the model it was typed beside and how wide its box is.
fn after(texts: &[(&str, &str, &str)], cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = trusted(&[("stool.luau", &a_box("1"))], cx);
    bench.wait("the model", |bench| bench.shown().is_some());
    let home = bench.close();
    let unsaved = Unsaved::beside(&state_in(&home));
    for (script, model, width) in texts {
        let text = Text {
            script: folder.join(script),
            model: folder.join(model),
            base: number_of(&a_box("1")),
            text: wide(width).into(),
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

    fn waiting_row(&self, folder: &Path, script: &str) -> String {
        format!("waiting-{}", folder.join(script).display())
    }
}

#[gpui_kit::test]
fn a_text_without_its_script_is_said_and_shown(cx: &mut TestAppContext) {
    let chair = ("seats/chair.luau", "seats/chair.luau", "3");
    let arm = ("arm.luau", "arm.luau", "2");
    // The script of this one is there: its model has its dot, and nothing more is said.
    let stool = ("stool.luau", "stool.luau", "4");
    let (mut bench, folder) = after(&[chair, arm, stool], cx);
    let before = content(&folder);
    // One message for all of them.
    assert_eq!(bench.toasts(), [TWO]);
    assert!(!bench.sees("waiting") && bench.says_unsaved(&folder.join("stool.luau")));

    bench.click("toast-1-action");
    assert!(bench.sees("waiting") && bench.toasts().is_empty());
    assert_eq!(bench.label("waiting-place"), "arm.luau");
    let row = bench.waiting_row(&folder, "seats/chair.luau");
    bench.click(&row);
    assert_eq!(bench.label("waiting-place"), "seats/chair.luau");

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
    let chair = ("seats/chair.luau", "seats/chair.luau", "3");
    let (mut bench, folder) = after(&[chair], cx);
    let file = folder.join("seats/chair.luau");
    assert_eq!(bench.toasts(), [ONE]);
    bench.click("toast-1-action");
    // The only one needs no list.
    let row = bench.waiting_row(&folder, "seats/chair.luau");
    assert!(!bench.sees(&row));
    assert!(!folder.join("seats").exists());

    bench.click("waiting-save");
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("3"));
    assert_eq!(bench.toasts(), ["chair.luau saved | seats/chair.luau"]);
    assert!(!bench.sees("waiting"));
    assert_eq!(bench.names(), ["chair", "stool"]);
    assert!(!bench.says_unsaved(&file));
    assert_eq!(bench.texts_kept(), 0);

    // Taken back, the file and its folder are gone, and the text waits again.
    bench.click("toast-2-action");
    assert!(!folder.join("seats").exists());
    assert_eq!(bench.toasts(), [ONE]);
    assert_eq!(bench.texts_kept(), 1);
}
