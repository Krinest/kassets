//! Several tabs are closed at once, or all that is tried is thrown away: one question, which never throws
//! away more than it says, and one `Undo`.

use super::by_hand::{drags_second, placing};
use super::closing::is_said;
use super::keeping::the_only;
use super::kept::{BACK, SEAT, chair, files};
use super::typing::{kept_texts, typing, wide};
use super::*;

/// The chair under these names, in a folder that is opened.
fn chairs_named(names: &[&str], cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, file) = chair(cx);
    let folder = file.parent().unwrap().to_owned();
    for name in names {
        fs::copy(&file, folder.join(format!("{name}.glb"))).unwrap();
    }
    bench.open(&folder);
    (bench, folder)
}

impl Bench {
    /// Chooses a model in the library.
    fn reaches(&mut self, name: &str) {
        self.click_tab("tabs-library");
        let at = self.names().iter().position(|it| it == name).unwrap();
        self.library.update(&mut self.cx, |library, cx| {
            library.show(at, How::Alone, cx);
        });
        self.wait(name, |bench| bench.shown().as_deref() == Some(name));
        self.settle();
    }

    /// Gives a model a tab, which is shown, and may try something on it.
    fn opens(&mut self, name: &str, metal: Option<f32>) {
        self.reaches(name);
        if let Some(metal) = metal {
            self.tries(SEAT, metal);
        }
        self.enters();
    }

    /// The place of the name of a tab, by its rank after the library.
    fn at_tab(&mut self, rank: usize) -> Point<Pixels> {
        let id = self.read(|library| library.tabs.ids()[rank].0);
        self.on_tab(&format!("tabs-{id}"))
    }

    fn right_clicks(&mut self, at: Point<Pixels>) {
        let (button, none) = (MouseButton::Right, Modifiers::none());
        self.cx.simulate_mouse_down(at, button, none);
        self.cx.simulate_mouse_up(at, button, none);
        self.settle();
    }

    /// What the question of several tabs asks. None when it is not there.
    pub(super) fn asked_of_all(&self) -> Option<String> {
        let is_asked = self.is_asked();
        is_asked.then(|| self.read(|library| library.closing.title_of_all()))
    }
}

#[gpui_kit::test]
fn closing_all_the_tabs_asks_once_and_says_how_many_hold_a_trial(cx: &mut TestAppContext) {
    let (mut bench, folder) = chairs_named(&["bench", "crate", "lamp", "shelf"], cx);
    for name in ["lamp", "crate", "bench", "shelf"] {
        bench.opens(name, Some(0.5));
    }
    bench.opens("chair", None);
    let all = bench.tabs();
    assert_eq!(all.0.len(), 5);

    bench.press("ctrl-shift-w");
    let title = "Close 5 tabs, 4 with something tried?";
    assert_eq!(bench.asked_of_all().as_deref(), Some(title));
    // The first ones are named, from left to right, and the others are counted.
    for (at, name) in ["lamp", "crate", "bench"].iter().enumerate() {
        let said = bench.label(&format!("leave-all-tried-{at}"));
        assert_eq!(said, format!("{name}, some parts"));
    }
    assert!(!bench.sees("leave-all-tried-3") && bench.sees("leave-all-more"));
    // Nothing is there that is not a trial.
    assert!(!bench.sees("leave-all-others"));

    // Cancel: no tab went, not even the one on which nothing is tried.
    bench.press("escape");
    assert_eq!((bench.asked_of_all(), bench.tabs()), (None, all));
    assert!(bench.is_dotted(&folder.join("lamp.glb")));

    // One is not several.
    bench.press("ctrl-w");
    for name in ["lamp", "crate", "bench"] {
        // The library is shown between two of them.
        let at = bench.at_tab(1);
        bench.cx.simulate_click(at, Modifiers::none());
        bench.wait(name, |bench| bench.shown().as_deref() == Some(name));
        bench.settle();
        bench.press("ctrl-w");
        bench.wait("the question", |bench| bench.is_asked());
        bench.click("leave-stay");
    }
    bench.press("ctrl-shift-w");
    let title = "Close 1 tab, with something tried?";
    assert_eq!(bench.asked_of_all().as_deref(), Some(title));
}

/// Tab goes to Cancel first, then to what throws the trials away, which Return takes.
#[gpui_kit::test]
fn the_keyboard_reaches_cancel_then_what_throws_the_trials_away(cx: &mut TestAppContext) {
    let (mut bench, folder) = chairs_named(&["lamp"], cx);
    bench.opens("lamp", Some(0.5));
    bench.press("ctrl-shift-w");
    assert!(bench.asked_of_all().is_some());
    bench.press("tab");
    bench.press("tab");
    bench.press("enter");
    assert_eq!(bench.asked_of_all(), None);
    assert!(bench.tabs().0.is_empty() && !bench.is_dotted(&folder.join("lamp.glb")));
}

/// The menu of a tab has the keyboard: Escape closes it, and not the tab under it.
#[gpui_kit::test]
fn escape_closes_the_menu_of_a_tab_and_not_the_tab(cx: &mut TestAppContext) {
    let (mut bench, _) = chairs_named(&["lamp"], cx);
    bench.opens("lamp", Some(0.5));
    let all = bench.tabs();
    let at = bench.at_tab(1);
    bench.right_clicks(at);
    assert!(bench.sees("tab-close-all"));
    bench.press("escape");
    assert!(!bench.sees("tab-close-all"));
    assert_eq!((bench.tabs(), bench.is_asked()), (all, false));
}

#[gpui_kit::test]
fn closing_the_others_keeps_the_tab_that_was_clicked(cx: &mut TestAppContext) {
    let (mut bench, _) = chairs_named(&["bench", "lamp"], cx);
    // Without a tab there is nothing to close, which is said.
    let library = bench.on_tab("tabs-library");
    bench.right_clicks(library);
    assert!(bench.sees("tab-close-all"));
    bench.click("tab-close-all");
    assert!(bench.sees("tab-close-all"), "it can be chosen");
    bench.press("escape");
    assert!(!bench.sees("tab-close-all"));

    for name in ["bench", "chair", "lamp"] {
        bench.opens(name, None);
    }
    let all = bench.tabs();
    // Not the one that is shown.
    let at = bench.at_tab(2);
    bench.right_clicks(at);
    assert_eq!(bench.tabs(), all, "the right button closes nothing");
    bench.click("tab-close-others");
    assert_eq!(bench.tabs(), (vec!["chair".to_owned()], 1));
    bench.wait("the chair", |bench| {
        bench.shown().as_deref() == Some("chair")
    });

    // It has no others any more.
    let at = bench.at_tab(1);
    bench.right_clicks(at);
    bench.click("tab-close-others");
    assert_eq!(bench.tabs().0.len(), 1);
    bench.press("escape");

    // By the keys, for the tab that is shown.
    let library = bench.library.clone();
    bench.cx.update(|window, cx| {
        let strip = library.read(cx).strip.clone();
        window.focus(&strip, cx);
    });
    bench.settle();
    bench.press("tab");
    bench.press("shift-f10");
    bench.click("tab-close");
    assert!(bench.tabs().0.is_empty());
}

#[gpui_kit::test]
fn tabs_without_a_trial_close_without_a_question(cx: &mut TestAppContext) {
    let (mut bench, _) = chairs_named(&["bench", "lamp"], cx);
    for name in ["bench", "chair", "lamp"] {
        bench.opens(name, None);
    }
    let all = bench.tabs();
    bench.press("ctrl-shift-w");
    assert!(!bench.is_asked() && bench.tabs().0.is_empty());
    assert!(is_said(&bench, "3 tabs closed"));
    // Nothing was lost, and they come back all the same.
    bench.press("ctrl-z");
    assert_eq!(bench.tabs(), all);
}

#[gpui_kit::test]
fn trials_kept_are_there_when_the_model_is_opened_again(cx: &mut TestAppContext) {
    let (mut bench, folder) = chairs_named(&["lamp"], cx);
    bench.opens("lamp", Some(0.25));
    let on_lamp = bench.tried();
    bench.opens("chair", Some(0.5));
    let on_chair = bench.tried();
    assert_ne!(on_lamp, on_chair);

    bench.press("ctrl-shift-w");
    // It is the main action.
    bench.press("enter");
    assert!(!bench.is_asked() && bench.tabs().0.is_empty());
    let said = "2 tabs closed | What is tried stays with its model, not kept.";
    assert!(is_said(&bench, said));
    for (name, tried) in [("lamp", &on_lamp), ("chair", &on_chair)] {
        assert!(bench.is_dotted(&folder.join(format!("{name}.glb"))));
        bench.opens(name, None);
        assert_eq!(bench.tried(), *tried, "{name}");
    }
    bench.rest();
    assert_eq!(files(&bench.home), 2);
}

#[gpui_kit::test]
fn a_text_not_saved_is_never_thrown_away_with_the_trials(cx: &mut TestAppContext) {
    let (mut bench, file) = typing(&wide("1"), cx);
    bench.types("3");
    bench.tries("stool/foot", 0.5);
    let tried = bench.tried();
    bench.is_done();
    let model = fs::canonicalize(&file).unwrap();
    let unkept = |bench: &Bench| bench.read(|library| library.kept.unkept(&model));

    bench.press("ctrl-shift-w");
    let title = "Close 1 tab, with something tried?";
    assert_eq!(bench.asked_of_all().as_deref(), Some(title));
    assert_eq!(bench.label("leave-all-text-0"), "a");
    let said = bench.label("leave-all-text-0-line");
    assert_eq!(said, "text of the script, not saved");
    bench.click("leave-all-throw");
    bench.is_done();
    assert!(bench.tabs().0.is_empty() && !bench.is_dotted(&file));
    assert_eq!(unkept(&bench), Some("Script not saved"));
    bench.rest();
    assert_eq!(kept_texts(&state_in(&bench.home)).len(), 1);
    bench.press("ctrl-z");
    bench.is_done();
    assert_eq!((bench.tabs().1, bench.tried()), (1, tried.clone()));

    // Its own line throws it away, and nothing else.
    bench.press("ctrl-shift-w");
    bench.click("leave-all-text-0-line");
    bench.click("leave-all-action");
    bench.is_done();
    assert!(is_said(&bench, "1 tab closed | 1 text thrown away"));
    assert_eq!(unkept(&bench), Some("Changes not kept"));
    bench.rest();
    assert!(kept_texts(&state_in(&bench.home)).is_empty());
    bench.press("ctrl-z");
    bench.is_done();
    assert_eq!(unkept(&bench), Some("Script not saved"));
    assert_eq!(bench.tried(), tried);
    if !bench.sees("script-save") {
        bench.press("ctrl-e");
    }
    assert!(bench.text().starts_with("local wide = 3\n"));
}

#[gpui_kit::test]
fn what_a_hand_placed_is_said_as_the_tabs_close(cx: &mut TestAppContext) {
    let (mut bench, _) = placing(cx);
    drags_second(&mut bench, Vec3::new(-1.3, 0.0, 2.3));
    bench.press("ctrl-shift-w");
    assert_eq!(bench.asked_of_all().as_deref(), Some("Close 1 tab?"));
    let said = bench.label("leave-all-text-0-line");
    assert_eq!(said, "what was placed by hand, not saved");
}

#[gpui_kit::test]
fn all_the_trials_are_thrown_away_without_closing_a_tab(cx: &mut TestAppContext) {
    let (mut bench, folder) = chairs_named(&["bench", "lamp"], cx);
    let [lamp, chair] = ["lamp.glb", "chair.glb"].map(|name| folder.join(name));
    // One of them has no tab.
    bench.opens("lamp", Some(0.25));
    let on_lamp = bench.tried();
    bench.press("ctrl-w");
    bench.click("leave-stay");
    bench.opens("bench", None);
    bench.opens("chair", Some(0.5));
    let on_chair = bench.tried();
    bench.rest();
    // Nor was it looked at since the start.
    let home = bench.close();
    let mut bench = Bench::starts(home, &folder, cx);
    let all = bench.tabs();
    assert_eq!(all, (vec!["bench".into(), "chair".into()], 2));
    if !bench.sees("part-unkept") {
        bench.press("p");
    }

    bench.click("part-unkept");
    bench.click("part-throw-all");
    let title = "Throw away all that is tried, in 2 models?";
    assert_eq!(bench.asked_of_all().as_deref(), Some(title));
    assert_eq!(bench.label("leave-all-tried-1"), "lamp, some parts");
    // Enter is not enough for it.
    bench.press("enter");
    assert!(bench.is_asked() && bench.is_dotted(&lamp));
    bench.click("leave-all-danger");
    assert!(!bench.is_asked() && bench.tried().is_empty());
    assert!(!bench.is_dotted(&lamp) && !bench.is_dotted(&chair));
    assert_eq!(bench.tabs(), all);
    let said = "2 trials thrown away | The models are as their files say.";
    assert!(is_said(&bench, said));
    bench.rest();
    assert_eq!(files(&bench.home), 0);

    // All of it is there again, and no tab came with it.
    bench.press("ctrl-z");
    assert_eq!((bench.tabs(), bench.tried()), (all, on_chair));
    assert!(bench.is_dotted(&lamp) && bench.is_dotted(&chair));
    bench.rest();
    assert_eq!(files(&bench.home), 2);
    bench.reaches("lamp");
    assert_eq!(bench.tried(), on_lamp);
}

#[gpui_kit::test]
fn one_undo_brings_back_the_tabs_and_their_trials(cx: &mut TestAppContext) {
    let (mut bench, folder) = chairs_named(&["bench", "lamp"], cx);
    let file = folder.join("chair.glb");
    bench.reaches("chair");
    let (blue, on_model, on_blue) = bench.tries_twice(&file);
    bench.opens("bench", None);
    bench.opens("lamp", Some(1.0));
    let on_lamp = bench.tried();
    // A message is over the tabs for a while, with an `Undo` where the click would be.
    bench.waits_for_silence();
    // The one in front is not the last one, and is seen from somewhere else.
    let at = bench.at_tab(1);
    bench.cx.simulate_click(at, Modifiers::none());
    let is_back = |bench: &mut Bench| {
        bench.wait("the chair", |bench| {
            bench.shown().as_deref() == Some("chair")
        });
        bench.settle();
    };
    is_back(&mut bench);
    bench.press("4");
    let (all, looks) = (bench.tabs(), bench.looks());
    let used = |bench: &Bench| -> Vec<Option<SharedString>> {
        bench.read(|library| {
            let used = library.tabs.used();
            used.map(|row| row.map(|row| row.name.clone())).collect()
        })
    };
    let order = used(&bench);
    bench.rest();
    let before = files(&bench.home);

    bench.press("ctrl-shift-w");
    let title = "Close 3 tabs, 2 with something tried?";
    assert_eq!(bench.asked_of_all().as_deref(), Some(title));
    let said = bench.label("leave-all-tried-0");
    assert_eq!(said, "chair, on the model and 1 variant");
    bench.click("leave-all-throw");
    assert!(bench.tabs().0.is_empty() && !bench.is_dotted(&file));
    assert!(is_said(&bench, "3 tabs closed | 2 trials thrown away"));
    assert_eq!(the_only(&file).changes, blue.changes);
    bench.rest();
    assert_eq!(files(&bench.home), 0);

    bench.press("ctrl-z");
    is_back(&mut bench);
    assert_eq!((bench.tabs(), used(&bench)), (all.clone(), order));
    assert_eq!((bench.looks(), bench.tried()), (looks, on_model));
    bench.wears(Some(&blue));
    assert_eq!(bench.tried(), on_blue);
    bench.wears(None);
    bench.rest();
    assert_eq!(files(&bench.home), before);
    bench.reaches("lamp");
    assert_eq!(bench.tried(), on_lamp);

    // Not over what is tried since: all of it waits.
    bench.press("ctrl-shift-w");
    bench.click("leave-all-throw");
    bench.reaches("lamp");
    bench.tries(BACK, 0.75);
    let since = bench.tried();
    bench.library.update(&mut bench.cx, Library::undo);
    bench.settle();
    assert_eq!((bench.tried(), bench.tabs().0.len()), (since, 1));
    assert!(!bench.is_dotted(&file));
    let nothing = "Nothing was undone | Something else is tried on lamp since. Take it back first.";
    assert!(is_said(&bench, nothing));
}
