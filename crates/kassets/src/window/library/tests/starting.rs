//! A script that is started from the window: where it goes, what refuses it, and how it is taken
//! back.

use gpui_kit::AssetSource;
use kassets_script::api::START;

use super::super::starting::GLYPH;
use super::scripts::{a_box, scripts, trusted};
use super::*;
use crate::window::bar::Assets;

const TAKEN: &str = "It is there already: it is left as it is. Give another name.";

impl Bench {
    /// Types a name in the field, which is empty.
    fn names_it(&mut self, name: &str) {
        self.click("new-script");
        self.write(name);
    }

    fn hint(&mut self) -> String {
        self.label("new-script-name-hint")
    }

    /// Why it cannot be, as it is said under the field.
    fn why(&mut self) -> Option<String> {
        let is_said = self.sees("new-script-name-error");
        is_said.then(|| self.label("new-script-name-error"))
    }

    fn empties(&mut self, letters: usize) {
        for _ in 0..letters {
            self.tap("backspace");
        }
        self.settle();
    }

    /// The text that is beside the model, once it is there with the keyboard.
    pub(super) fn wait_for_the_text(&mut self) -> String {
        for _ in 0..50 {
            if self.is_on_script() && self.is_typed() {
                return self.text();
            }
            self.library.update(&mut self.cx, Library::woken);
            thread::sleep(Duration::from_millis(5));
            self.settle();
        }
        panic!("the text is not there with the keyboard");
    }

    /// Until the picture is the one of this model.
    pub(super) fn waits_for(&mut self, name: &str) {
        self.wait(name, |bench| bench.shown().as_deref() == Some(name));
        self.settle();
    }
}

/// A trusted folder, whose first model is there.
fn at_work(files: &[&str], cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let text = a_box("1");
    let files: Vec<(&str, &str)> = files.iter().map(|file| (*file, &*text)).collect();
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the model", |bench| bench.shown().is_some());
    bench.settle();
    (bench, folder)
}

#[gpui_kit::test]
fn a_new_script_is_started_from_the_window(cx: &mut TestAppContext) {
    let (mut bench, folder) = at_work(&["stool.kasset"], cx);
    let before = content(&folder);
    bench.names_it("");
    assert_eq!(bench.hint(), "In opened");
    bench.write("chair");
    assert_eq!((bench.hint(), bench.why()), ("chair.kasset".into(), None));
    // Nothing is written before it is asked for.
    assert_eq!(content(&folder), before);

    bench.press("enter");
    let file = folder.join("chair.kasset");
    assert_eq!(fs::read_to_string(&file).unwrap(), START);
    assert_eq!(bench.toasts(), ["chair.kasset written"]);
    assert!(!bench.sees("new-script-text"));
    bench.waits_for("chair");
    assert_eq!(bench.names(), ["chair", "stool"]);
    assert_eq!(bench.chosen(), Some(file.clone()));
    assert_eq!(bench.wait_for_the_text(), START);
    assert!(!bench.is_unsaved(&file));

    // The watch says it too: it is there once.
    bench.changed(&super::again::came(&file));
    bench.settle();
    assert_eq!(bench.names(), ["chair", "stool"]);
}

#[gpui_kit::test]
fn a_name_that_is_taken_is_said_and_writes_nothing(cx: &mut TestAppContext) {
    let (mut bench, folder) = at_work(&["stool.kasset", "seats/bench.kasset"], cx);
    let before = content(&folder);
    bench.names_it("stool");
    assert_eq!(bench.why().as_deref(), Some(TAKEN));
    bench.press("enter");
    bench.click("new-script-go");
    assert!(bench.sees("new-script-text") && bench.toasts().is_empty());

    // It goes as soon as the name is another one. The click took the keyboard out of the field.
    bench.click("new-script-text");
    bench.press("end");
    bench.write("s");
    assert_eq!((bench.hint(), bench.why()), ("stools.kasset".into(), None));
    bench.empties(6);
    let refused = [
        ("seats/bench.kasset", "It is there already"),
        ("chair.glb", "A script ends in .kasset: write chair.kasset."),
        (".chair", "hidden"),
        ("gone/chair", "There is no folder \"gone\": make it first."),
        ("../chair", "out of the opened folder"),
    ];
    for (name, why) in refused {
        bench.write(name);
        let said = bench.why().unwrap_or_default();
        assert!(said.contains(why), "{name}: {said}");
        bench.press("enter");
        assert!(bench.sees("new-script-text"), "{name}");
        bench.empties(name.len());
    }

    // An ending that is on its way is no fault, until it is asked for.
    bench.write("chair.kas");
    assert_eq!(bench.why(), None);
    bench.press("enter");
    assert!(bench.why().unwrap_or_default().contains("ends in .kasset"));
    bench.press("escape");
    assert!(!bench.sees("new-script-text"));
    assert_eq!(content(&folder), before);
}

#[gpui_kit::test]
fn an_empty_folder_offers_a_first_script(cx: &mut TestAppContext) {
    let (mut bench, folder) = scripts(&[], cx);
    bench.open(&folder);
    assert!(bench.sees("no-model") && bench.sees("open-another"));
    bench.names_it("chair");
    bench.press("enter");
    assert!(!bench.sees("no-model"));
    assert_eq!(bench.names(), ["chair"]);
    assert_eq!(
        fs::read_to_string(folder.join("chair.kasset")).unwrap(),
        START
    );

    // The project is not trusted: its text is there to be read, and nothing runs before a yes.
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    assert!(bench.told().unwrap().starts_with("Run chair.kasset?\n"));
    assert_eq!(bench.wait_for_the_text(), START);
    assert_eq!(bench.shown(), None);
    bench.click("run-scripts");
    bench.waits_for("chair");

    // Without it, the folder is empty again.
    bench.press("escape");
    bench.library.update(&mut bench.cx, Library::undo);
    bench.settle();
    assert!(bench.sees("no-model") && content(&folder).len() == 1);
}

/// A glyph that is not in the assets leaves its button empty, and nothing says it.
#[test]
fn the_button_of_a_new_script_has_its_glyph() {
    let glyph = Assets.load(&GLYPH.path());
    assert!(matches!(glyph, Ok(Some(_))));
}

#[gpui_kit::test]
fn a_new_script_goes_where_its_category_is(cx: &mut TestAppContext) {
    let files = ["lamp.kasset", "seats/bench.kasset", "seats/stool.kasset"];
    let (mut bench, folder) = at_work(&files, cx);
    fs::create_dir(folder.join("tables")).unwrap();
    let seats = bench.row("seats");
    bench.click(&seats);
    // The keys do what the button does.
    bench.press("ctrl-n");
    assert_eq!(bench.hint(), "In seats");
    bench.write("chair");
    assert_eq!(bench.hint(), "seats/chair.kasset");
    bench.press("enter");
    assert!(folder.join("seats/chair.kasset").is_file());
    let said = "chair.kasset written | seats/chair.kasset";
    assert_eq!(bench.toasts(), [said]);
    bench.wait_for_the_text();
    assert_eq!(bench.names(), ["bench", "chair", "stool"]);
    assert_eq!(bench.chosen_category().as_deref(), Some("Seats"));

    // A path is from the root, and what would hide the script goes.
    bench.click_tab("tabs-library");
    bench.press("ctrl-n");
    bench.write("tables/desk");
    assert_eq!(bench.hint(), "tables/desk.kasset");
    bench.press("enter");
    bench.wait_for_the_text();
    assert_eq!(bench.chosen_category(), None);
    assert!(bench.names().contains(&"desk".to_owned()));
    assert_eq!(bench.chosen(), Some(folder.join("tables/desk.kasset")));
}

#[gpui_kit::test]
fn a_new_script_is_taken_away_as_it_was_written(cx: &mut TestAppContext) {
    let (mut bench, folder) = at_work(&["stool.kasset"], cx);
    let before = content(&folder).into_keys().collect::<Vec<_>>();
    bench.names_it("chair");
    bench.press("enter");
    bench.waits_for("chair");
    bench.wait_for_the_text();
    bench.click("toast-1-action");
    let after = content(&folder).into_keys().collect::<Vec<_>>();
    assert_eq!(after, before);
    assert_eq!(bench.toasts(), ["chair.kasset is taken away"]);
    // What was looked at before is there again.
    bench.waits_for("stool");
    assert_eq!(bench.names(), ["stool"]);
    assert_eq!(bench.tabs(), (Vec::new(), 0));
}

#[gpui_kit::test]
fn a_new_script_that_was_changed_is_not_taken_away(cx: &mut TestAppContext) {
    let (mut bench, folder) = at_work(&["stool.kasset"], cx);
    let file = folder.join("chair.kasset");
    bench.names_it("chair");
    bench.press("enter");
    bench.waits_for("chair");
    bench.wait_for_the_text();
    // Something is typed in it, and not saved.
    bench.types("x");
    assert!(bench.is_unsaved(&file));
    bench.click("toast-1-action");
    assert_eq!(fs::read_to_string(&file).unwrap(), START);
    let said = bench.toasts().join("\n");
    assert!(said.contains("Nothing was undone"), "{said}");
    assert!(bench.is_unsaved(&file) && bench.text() != START);
}

#[gpui_kit::test]
fn a_new_script_that_another_tool_wrote_stays(cx: &mut TestAppContext) {
    let (mut bench, folder) = at_work(&["stool.kasset"], cx);
    let file = folder.join("chair.kasset");
    bench.names_it("chair");
    bench.press("enter");
    bench.waits_for("chair");
    let theirs = a_box("2");
    fs::write(&file, &theirs).unwrap();
    bench.click("toast-1-action");
    assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
    let said = "chair.kasset is left as it is | It was changed since it was written.";
    assert_eq!(bench.toasts(), [said]);
    assert_eq!(bench.names(), ["chair", "stool"]);
}
