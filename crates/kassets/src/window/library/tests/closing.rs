//! Closing a tab asks once for all that is not kept on its model, each trial with its picture and its
//! name, and `Undo` brings the tab back with them, whatever was answered.

use kassets_core::changes::{Changes, Said, Settings, Share, Target};
use kassets_core::variants::{Variant, Variants};

use super::keeping::{path_of, the_only, variants};
use super::kept::{BACK, SEAT, chair, files, on_disk};
use super::typing::{kept_texts, typing, wide};
use super::*;

/// What another one writes over a variant.
fn another_writes(model: &Path, variant: &Variant) -> Changes {
    let folder = Folder::open(model.parent().unwrap()).unwrap();
    let project = Variants::of(&folder).unwrap();
    let mut changes = Changes::default();
    let settings = Settings {
        roughness: Some(Said::To(Share::new(0.75).unwrap())),
        ..Settings::default()
    };
    changes.put(Target::Object(BACK.to_owned()), settings);
    let as_it_is = project.open(&variant.file).unwrap();
    project.keep_over(&as_it_is, &changes).unwrap();
    changes
}

fn names_and_changes(model: &Path) -> Vec<(String, Changes)> {
    let all = variants(model).into_iter();
    all.map(|it| (it.name, it.changes)).collect()
}

/// Whether a message says this now.
pub(super) fn is_said(bench: &Bench, what: &str) -> bool {
    bench.toasts().iter().any(|said| said == what)
}

impl Bench {
    /// Whether the question of a tab is there.
    fn is_asked_once(&mut self) -> bool {
        self.sees("leave-action")
    }

    /// What is under a picture of the question.
    fn pictured(&mut self, key: &str) -> Option<String> {
        let id = format!("leave-picture-{key}");
        self.sees(&id).then(|| self.label(&id))
    }

    /// `Blue` is kept and changed again, and something else is tried on the model, which is in its
    /// tab: what is tried on the model, then on `Blue`.
    pub(super) fn tries_twice(&mut self, file: &Path) -> (Variant, Changes, Changes) {
        self.press("p");
        self.tries(SEAT, 0.5);
        self.keeps("part-keep", "Blue");
        let blue = the_only(file);
        self.tries(BACK, 0.25);
        let on_blue = self.tried();
        self.wears(None);
        self.tries(BACK, 0.75);
        let on_model = self.tried();
        self.enters();
        assert_eq!(self.tabs().1, 1);
        self.rest();
        (blue, on_model, on_blue)
    }

    /// The model has the tab that is shown, wherever the keyboard is.
    pub(super) fn enters(&mut self) {
        let library = self.library.clone();
        self.cx.update(|window, cx| {
            library.update(cx, |library, cx| library.open_chosen(window, cx));
        });
        self.settle();
    }

    /// Lets the messages go.
    pub(super) fn waits_for_silence(&mut self) {
        for _ in 0..12 {
            self.pass(1_000);
        }
        self.settle();
    }
}

#[gpui_kit::test]
fn closing_a_tab_asks_for_each_trial(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let (blue, on_model, on_blue) = bench.tries_twice(&file);
    bench.press("ctrl-w");
    assert!(bench.is_asked_once());
    // Each has its picture, and its name, or the place of one.
    assert_eq!(bench.pictured("as-opened").as_deref(), Some("Not kept"));
    assert_eq!(bench.pictured(&blue.file).as_deref(), Some("Blue"));
    assert!(bench.sees("leave-field"));

    // Cancel: nothing moved.
    bench.press("escape");
    assert!(!bench.is_asked_once() && bench.tabs().1 == 1);
    assert_eq!(bench.tried(), on_model);

    // Left, all of it stays where it was tried, and is not kept.
    bench.press("ctrl-w");
    bench.click("leave-stay");
    assert!(!bench.is_asked_once() && bench.tabs().0.is_empty());
    assert!(bench.is_dotted(&file));
    assert_eq!(names_and_changes(&file), [("Blue".into(), blue.changes)]);
    assert_eq!(bench.tried(), on_model);
    bench.rest();
    assert_eq!(files(&bench.home), 2);

    // Kept, each has its variant, and nothing is left to keep.
    bench.press("enter");
    bench.press("ctrl-w");
    bench.write("Red");
    bench.press("enter");
    assert!(!bench.is_asked_once() && bench.tabs().0.is_empty());
    let kept = [("Blue".into(), on_blue), ("Red".into(), on_model.clone())];
    assert_eq!(names_and_changes(&file), kept);
    assert!(!bench.is_dotted(&file));
    assert_eq!(bench.worn(), "Variant: Red");
    let said = "2 variants kept | kassets/variants/".to_owned();
    assert!(bench.toasts().contains(&said), "{:?}", bench.toasts());
    bench.rest();
    assert_eq!(files(&bench.home), 0);

    // Nothing is asked of a model on which all is kept.
    bench.press("enter");
    bench.press("ctrl-w");
    assert!(!bench.is_asked_once() && bench.tabs().0.is_empty());

    // The one that is not worn is asked for too, and what is thrown away is so for all.
    bench.tries(SEAT, 1.0);
    bench.wears(None);
    bench.enters();
    bench.press("ctrl-w");
    let red = variants(&file).remove(1);
    assert_eq!(bench.pictured(&red.file).as_deref(), Some("Red"));
    assert_eq!(bench.pictured("as-opened"), None);
    assert!(!bench.sees("leave-field"));
    bench.click("leave-danger");
    assert!(!bench.is_dotted(&file) && bench.tabs().0.is_empty());
    assert_eq!(names_and_changes(&file), kept);
    bench.rest();
    assert_eq!(files(&bench.home), 0);
}

#[gpui_kit::test]
fn a_trial_without_a_name_is_named_in_the_question(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let (blue, on_model, on_blue) = bench.tries_twice(&file);
    bench.press("ctrl-w");
    // Without a name, nothing is kept.
    bench.press("enter");
    assert!(bench.is_asked_once());
    assert_eq!(names_and_changes(&file).len(), 1);

    // The one of a trial that is kept too would be written twice.
    assert_eq!(bench.label("leave-action"), "Keep");
    bench.write("blue");
    assert!(bench.sees("leave-waits"));
    bench.press("enter");
    assert!(bench.is_asked_once());
    assert_eq!(the_only(&file).changes, blue.changes);
    bench.press("escape");

    // Another one is replaced, and said to be.
    bench.wears(Some(&blue));
    bench.click("part-all");
    bench.wears(None);
    bench.press("ctrl-w");
    assert_eq!(bench.pictured(&blue.file), None);
    bench.write("blue");
    assert_eq!(bench.label("leave-action"), "Replace");
    bench.press("enter");
    assert!(!bench.is_asked_once() && bench.tabs().0.is_empty());
    let kept = the_only(&file);
    assert_eq!((kept.file, kept.changes), (blue.file, on_model));
    assert_ne!(on_blue, blue.changes);
}

#[gpui_kit::test]
fn a_closed_tab_comes_back_with_its_trials(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let (blue, on_model, on_blue) = bench.tries_twice(&file);
    bench.press("4");
    let looks = bench.looks();
    let is_back = |bench: &mut Bench, how: &str| {
        bench.wait("the chair", |bench| bench.shown().is_some());
        bench.settle();
        assert_eq!(bench.tabs(), (vec!["chair".to_owned()], 1), "{how}");
        assert_eq!(bench.looks(), looks, "{how}");
        assert_eq!(bench.worn(), "Variant: Not kept, changed", "{how}");
        assert_eq!(bench.tried(), on_model, "{how}");
        assert!(bench.is_dotted(&file), "{how}");
        let kept = [("Blue".to_owned(), blue.changes.clone())];
        assert_eq!(names_and_changes(&file), kept, "{how}");
        bench.wears(Some(&blue));
        assert_eq!(bench.tried(), on_blue, "{how}");
        bench.wears(None);
        bench.rest();
        assert_eq!(files(&bench.home), 2, "{how}");
        assert_eq!(on_disk(&bench.home, &file), on_model, "{how}");
    };

    // Kept, by the key.
    bench.press("ctrl-w");
    bench.write("Red");
    bench.press("enter");
    assert_eq!(variants(&file).len(), 2);
    bench.press("ctrl-z");
    is_back(&mut bench, "kept");

    // Thrown away, by the message.
    bench.waits_for_silence();
    bench.press("ctrl-w");
    bench.click("leave-danger");
    assert!(!bench.is_dotted(&file) && bench.tried().is_empty());
    let said = "chair closed | What was tried on it is thrown away.".to_owned();
    assert!(bench.toasts().contains(&said), "{:?}", bench.toasts());
    bench.rest();
    bench.press("ctrl-z");
    is_back(&mut bench, "thrown away");
    // With its steps.
    bench.press("ctrl-z");
    assert!(bench.tried().is_empty());
    bench.press("ctrl-shift-z");

    // Left.
    bench.press("ctrl-w");
    bench.click("leave-stay");
    assert!(bench.tabs().0.is_empty());
    bench.press("ctrl-z");
    is_back(&mut bench, "left");

    // Not over what is tried since.
    bench.press("ctrl-w");
    bench.click("leave-danger");
    bench.tries(SEAT, 1.0);
    let since = bench.tried();
    bench.library.update(&mut bench.cx, Library::undo);
    bench.settle();
    assert_eq!(bench.tried(), since);
    let nothing =
        "Nothing was undone | Something else is tried on chair since. Take it back first.";
    let said = bench.toasts();
    assert!(said.iter().any(|it| it == nothing), "{said:?}");
}

#[gpui_kit::test]
fn a_closed_tab_comes_back_at_its_place(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let folder = file.parent().unwrap().to_owned();
    for name in ["bench.glb", "stool.glb"] {
        fs::copy(&file, folder.join(name)).unwrap();
    }
    bench.open(&folder);
    let opens = |bench: &mut Bench, name: &str| {
        let at = bench.names().iter().position(|it| it == name).unwrap();
        bench.click_tab("tabs-library");
        bench.library.update(&mut bench.cx, |library, cx| {
            library.show(at, How::Alone, cx);
        });
        bench.wait(name, |bench| bench.shown().as_deref() == Some(name));
        bench.settle();
        bench.tries(SEAT, 0.5);
        bench.press("enter");
    };
    for name in ["bench", "chair", "stool"] {
        opens(&mut bench, name);
    }
    let all = bench.tabs();
    assert_eq!(all.0, ["bench", "chair", "stool"]);
    // One that is not the one that is shown.
    let id = bench.read(|library| library.tabs.ids()[2].0);
    let at = bench.on_tab(&format!("tabs-{id}"));
    let none = Modifiers::none();
    bench.cx.simulate_mouse_down(at, MouseButton::Middle, none);
    bench.cx.simulate_mouse_up(at, MouseButton::Middle, none);
    bench.settle();
    bench.click("leave-stay");
    assert_eq!(bench.tabs(), (vec!["bench".into(), "stool".into()], 2));
    bench.press("ctrl-z");
    assert_eq!(bench.tabs(), all);
}

#[gpui_kit::test]
fn a_variant_changed_elsewhere_is_kept_beside(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.press("p");
    bench.tries(SEAT, 0.5);
    bench.keeps("part-keep", "Blue");
    let blue = the_only(&file);
    bench.tries(BACK, 0.25);
    let tried = bench.tried();
    bench.enters();
    let theirs = another_writes(&file, &blue);
    bench.variants_changed();
    let path = path_of(&file, &blue);
    let text = fs::read(&path).unwrap();

    bench.press("ctrl-w");
    // The name it takes is under its picture.
    assert_eq!(bench.pictured(&blue.file).as_deref(), Some("Blue 2"));
    bench.press("enter");
    assert!(!bench.is_asked_once() && bench.tabs().0.is_empty());
    assert_eq!(fs::read(&path).unwrap(), text, "theirs is written over");
    let both = [
        ("Blue".into(), theirs.clone()),
        ("Blue 2".into(), tried.clone()),
    ];
    assert_eq!(names_and_changes(&file), both);

    // Taken back, it is asked again which of the two stays, at the next start too.
    bench.press("ctrl-z");
    bench.wait("the chair", |bench| bench.shown().is_some());
    bench.settle();
    assert_eq!(names_and_changes(&file), [("Blue".into(), theirs)]);
    assert_eq!(bench.tried(), tried);
    assert!(bench.sees("variant-moved"));
    bench.rest();
    let home = bench.close();
    let mut bench = Bench::starts(home, file.parent().unwrap(), cx);
    bench.wears(Some(&blue));
    assert_eq!(bench.tried(), tried);
    assert!(bench.sees("variant-moved"));
}

#[gpui_kit::test]
fn what_waits_for_its_model_is_asked_too(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let (blue, on_model, on_blue) = bench.tries_twice(&file);
    fs::remove_file(path_of(&file, &blue)).unwrap();
    bench.variants_changed();
    bench.rest();
    assert_eq!(files(&bench.home), 2);

    bench.press("ctrl-w");
    assert_eq!(bench.pictured(&blue.file).as_deref(), Some("Blue"));
    bench.write("Red");
    bench.press("enter");
    assert!(bench.tabs().0.is_empty());
    let both = [("Blue".into(), on_blue), ("Red".into(), on_model.clone())];
    assert_eq!(names_and_changes(&file), both);
    assert!(!bench.is_dotted(&file));
    bench.rest();
    assert_eq!(files(&bench.home), 0);

    bench.press("ctrl-z");
    bench.wait("the chair", |bench| bench.shown().is_some());
    bench.rest();
    assert!(variants(&file).is_empty());
    assert_eq!(bench.tried(), on_model);
    assert_eq!(files(&bench.home), 2);

    // Thrown away with the rest, it does not come to the model.
    bench.press("ctrl-w");
    bench.click("leave-danger");
    bench.rest();
    assert_eq!(files(&bench.home), 0);
    assert!(!bench.is_dotted(&file));
}

#[gpui_kit::test]
fn a_tab_that_was_not_looked_at_asks_too(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let (blue, on_model, on_blue) = bench.tries_twice(&file);
    bench.click_tab("tabs-library");
    fs::copy(&file, file.with_file_name("a.glb")).unwrap();
    let home = bench.close();
    // The library is shown, and another model is chosen in it.
    let mut bench = Bench::starts(home, file.parent().unwrap(), cx);
    bench.library.update(&mut bench.cx, |library, cx| {
        library.show(0, How::Alone, cx);
    });
    bench.wait("the other", |bench| bench.shown().as_deref() == Some("a"));
    bench.rest();
    let home = bench.close();
    let mut bench = Bench::starts(home, file.parent().unwrap(), cx);
    assert_eq!(bench.shown().as_deref(), Some("a"));

    let id = bench.read(|library| library.tabs.ids()[1].0);
    let at = bench.on_tab(&format!("tabs-{id}"));
    let none = Modifiers::none();
    bench.cx.simulate_mouse_down(at, MouseButton::Middle, none);
    bench.cx.simulate_mouse_up(at, MouseButton::Middle, none);
    bench.settle();
    assert_eq!(bench.pictured("as-opened").as_deref(), Some("Not kept"));
    assert_eq!(bench.pictured(&blue.file).as_deref(), Some("Blue"));
    bench.write("Red");
    bench.press("enter");
    assert!(bench.tabs().0.is_empty() && !bench.is_dotted(&file));
    let both = [("Blue".into(), on_blue), ("Red".into(), on_model)];
    assert_eq!(names_and_changes(&file), both);
    bench.rest();
    assert_eq!(files(&bench.home), 0);
}

#[gpui_kit::test]
fn a_text_and_a_trial_are_one_question(cx: &mut TestAppContext) {
    let first = wide("1");
    let (mut bench, file) = typing(&first, cx);
    bench.types("3");
    bench.tries("stool/foot", 0.5);
    let tried = bench.tried();
    bench.is_done();

    bench.press("ctrl-w");
    assert!(bench.sees("leave-lines-0") && bench.sees("leave-picture-as-opened"));
    assert_eq!(bench.label("leave-action"), "Save and keep");
    bench.write("Red");
    bench.press("enter");
    bench.is_done();
    assert!(bench.tabs().0.is_empty() && !bench.is_asked_once());
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("3"));
    assert_eq!(the_only(&file).changes, tried);

    // Both are taken back at once.
    let is_back = |bench: &mut Bench| {
        bench.press("ctrl-z");
        bench.is_done();
        assert_eq!(bench.tabs().1, 1);
        assert_eq!(fs::read_to_string(&file).unwrap(), first);
        assert!(variants(&file).is_empty());
        assert_eq!(bench.tried(), tried);
        let model = fs::canonicalize(&file).unwrap();
        bench.read(|library| {
            assert_eq!(library.kept.unkept(&model), Some("Script not saved"));
        });
        bench.rest();
        assert_eq!(kept_texts(&state_in(&bench.home)).len(), 1);
    };
    is_back(&mut bench);

    // Thrown away, then left: both too.
    bench.press("ctrl-w");
    bench.click("leave-danger");
    bench.is_done();
    assert!(bench.tried().is_empty() && !bench.is_dotted(&file));
    bench.rest();
    assert!(kept_texts(&state_in(&bench.home)).is_empty());
    is_back(&mut bench);
    bench.press("ctrl-w");
    bench.click("leave-stay");
    assert!(bench.tabs().0.is_empty());
    is_back(&mut bench);
    if !bench.sees("script-save") {
        bench.press("ctrl-e");
    }
    assert!(bench.text().starts_with("local wide = 3\n"));
}
