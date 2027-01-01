//! `For the engine`: the page of each state, on plans that no script made, then scripts for real: when
//! the plan is made, and what a hand writes from it.

use super::scripts::{a_box, scripts, trusted};
use super::*;
use crate::window::engine::tests::{many, of_other_parts, plan_of, stopped, yards};
use crate::window::engine::{Told, written};
use kassets_core::engine::plan::{Plan, Stopped};

const ENTRY: &str = "column-engine";
const SAID: &str = "engine-said";
const EXPORT: &str = "engine-export";
const INDEX: &str = "kassets/build/index.json";

/// A yard that places the lamp beside it.
const YARD: &str = "\
local lamp = require('./lamp.kasset')
return ka.model({ version = 1, make = function()
return ka.part('yard', {
ka.part('slab', { ka.box(4, 0.1, 4) }),
lamp:make():named('lamp_west') })
end })
";

impl Bench {
    /// The page shows this plan, which no script made.
    fn plans(&mut self, plan: Plan) {
        let root = self.home.path().join("opened");
        self.library.update(&mut self.cx, |library, cx| {
            library.engine.given(plan, root);
            library.look_in(Entry::Engine, cx);
            cx.notify();
        });
        self.settle();
    }

    fn waits(&self) -> String {
        self.read(|library| library.engine.count().to_string())
    }

    fn is_planning(&self) -> bool {
        self.read(|library| library.engine.is_at_work())
    }

    /// Until the plan that is there says these words.
    fn until_planned(&mut self, words: &str) {
        self.until(words, |bench| bench.words_of(SAID).contains(words));
        self.settle();
    }
}

/// A folder of one file, with the page on this plan.
fn on(plan: Plan, cx: &mut TestAppContext) -> Bench {
    let mut bench = bench(cx);
    bench.calm(true);
    let folder = bench.folder("opened", &["box.glb"]);
    bench.open(&folder);
    bench.plans(plan);
    bench
}

/// The yard and its lamp, trusted, with the page opened for the first time.
fn yard(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let lamp = a_box("1");
    let (mut bench, folder) = trusted(&[("lamp.kasset", &*lamp), ("yard.kasset", YARD)], cx);
    bench.wait("the lamp", |bench| bench.shown().is_some());
    // A file that has just been written may still change.
    thread::sleep(Duration::from_millis(50));
    bench.click(ENTRY);
    bench.until_planned("No model is asked for");
    (bench, folder)
}

/// The same, once a hand asked for the yard.
fn yard_asked(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = yard(cx);
    bench.click("engine-show-models");
    bench.click("output-yard");
    bench.click("engine-word-always");
    bench.until_planned("2 new");
    (bench, folder)
}

#[gpui_kit::test]
fn the_page_says_why_each_output_is_there(cx: &mut TestAppContext) {
    let mut bench = on(yards(), cx);
    assert_eq!(bench.label(SAID), "1 new, 2 changed, 5 the same");
    assert_eq!(
        (bench.label(EXPORT), bench.waits()),
        ("Export 3".into(), "3".into())
    );
    let why = "Placed by yard and depot";
    assert_eq!(bench.label("engine-why-parts/lamp"), why);
    assert_eq!(bench.label("engine-state-parts/lamp"), "Changed");
    let why = "On demand, and nothing places it";
    assert_eq!(bench.label("engine-why-parts/crate"), why);

    // Those that are the same are only counted, until they are asked for.
    assert!(!bench.sees("output-yards/yard"));
    bench.click("engine-same");
    assert_eq!(bench.label("engine-why-yards/yard"), "Always");
    bench.click("engine-same");
    assert!(!bench.sees("output-yards/yard"));
}

#[gpui_kit::test]
fn the_page_says_what_became_of_the_parts(cx: &mut TestAppContext) {
    let mut bench = on(of_other_parts(), cx);
    bench.cx.update(|window, _| window.activate_window());
    assert_eq!(bench.label("engine-parts-parts/lamp-0"), "pole is gone");
    assert_eq!(bench.label("engine-parts-gates/leaf-0"), "hinge is new");
    // What is long is folded, and what is short is not.
    assert!(!bench.sees("engine-parts-parts/lamp-1"));
    assert!(!bench.sees("engine-parts-of-gates/leaf"));
    assert_eq!(bench.label("engine-parts-of-parts/lamp"), "Show 3 more");
    bench.click("engine-parts-of-parts/lamp");
    let other = "its root has other pieces";
    assert_eq!(bench.label("engine-parts-parts/lamp-1"), other);
    let came = "foot and arm are new";
    assert_eq!(bench.label("engine-parts-parts/lamp-3"), came);

    // The keys go from an output to the next one, over what is said of its parts.
    bench.click("output-parts/lamp");
    bench.library.update(&mut bench.cx, |library, cx| {
        library.takes_focus = true;
        cx.notify();
    });
    bench.settle();
    bench.press("down");
    assert_eq!(bench.label("engine-chosen"), "leaf");
    bench.press("up");
    assert_eq!(bench.label("engine-chosen"), "lamp");

    bench.click("engine-parts-of-parts/lamp");
    assert!(!bench.sees("engine-parts-parts/lamp-1"));
    // A plan without any says nothing.
    bench.plans(yards());
    assert!(!bench.sees("engine-parts-parts/lamp-0"));
    assert!(!bench.sees("engine-parts-gates/leaf-0"));
}

#[gpui_kit::test]
fn a_build_that_is_written_says_what_became_of_the_parts(cx: &mut TestAppContext) {
    let mut bench = on(yards(), cx);
    bench.library.update(&mut bench.cx, |library, _| {
        let built = Told::Built(of_other_parts());
        library.engine.told(built, true);
    });
    bench.until_planned("8 outputs, all as they were written");
    assert_eq!(bench.label("engine-parts-parts/lamp-0"), "pole is gone");
    assert_eq!(bench.label("engine-parts-gates/leaf-0"), "hinge is new");
}

#[gpui_kit::test]
fn the_panel_goes_from_one_output_to_the_other(cx: &mut TestAppContext) {
    let mut bench = on(yards(), cx);
    assert!(!bench.sees("engine-word-always"));
    bench.click("output-parts/lamp");
    assert_eq!(bench.label("engine-chosen"), "lamp");
    let does = "Made when something that is made places it.";
    assert_eq!(bench.label("engine-does"), does);
    // Under the heading. The yard is in what is folded, which opens.
    bench.click("engine-link-1");
    assert_eq!(bench.label("engine-chosen"), "yard");
    assert_eq!(bench.label("engine-does"), "Made each time.");
    assert!(bench.sees("output-yards/yard"));

    // The word of what is made with settings is the one of its model.
    bench.click("output-parts/slab#long=8,wide=4");
    let does = format!("{does} It is said for slab, whatever its settings.");
    assert_eq!(bench.label("engine-does"), does);
}

#[gpui_kit::test]
fn the_page_is_used_by_the_keyboard(cx: &mut TestAppContext) {
    let mut bench = on(yards(), cx);
    bench.cx.update(|window, _| window.activate_window());
    bench.click("output-parts/crate~worn");
    bench.library.update(&mut bench.cx, |library, cx| {
        library.takes_focus = true;
        cx.notify();
    });
    bench.settle();
    // The keys go over the headings, and what is folded is passed over.
    for name in ["lamp", "leaf", "crate", "bridge"] {
        bench.press("down");
        assert_eq!(bench.label("engine-chosen"), name);
    }
    bench.press("up");
    bench.press("up");
    assert_eq!(bench.label("engine-chosen"), "leaf");
    // The keys of the models do nothing to what is not seen.
    for key in ["f", "c", "g", "enter", "ctrl-e"] {
        bench.press(key);
        assert!(
            bench.sees("engine-page") && bench.tabs().0.is_empty(),
            "{key}"
        );
    }
    // The search is the one of the models, which come back.
    bench.press("ctrl-f");
    assert!(!bench.sees("engine-page") && bench.is_finding());
}

#[gpui_kit::test]
fn a_never_that_something_needs_holds_the_export_back(cx: &mut TestAppContext) {
    let mut bench = on(stopped(), cx);
    let title = "leaf is never made, and gate 3.00 m needs it";
    assert_eq!(bench.label("engine-note-0"), title);
    assert_eq!(bench.label(SAID), "Stopped: nothing will be written");
    assert_eq!(bench.waits(), "!");
    // It stays seen, and does nothing.
    bench.click(EXPORT);
    assert!(bench.sees(EXPORT) && !bench.is_planning());
    // The two ways out.
    assert_eq!(bench.label("engine-on-demand-0"), "Make leaf on demand");
    assert_eq!(bench.label("engine-open-0"), "Open gate 3.00 m");

    // Nothing of it stays with a plan that is right.
    bench.plans(yards());
    assert!(!bench.sees("engine-note-0"));
}

#[gpui_kit::test]
fn a_model_with_three_configurations_has_one_button(cx: &mut TestAppContext) {
    let mut plan = stopped();
    let leaf = plan.stopped.pop().unwrap();
    plan.stopped = (1..=3)
        .map(|wide| Stopped {
            id: format!("gates/leaf#wide={wide}"),
            name: format!("leaf {wide}.00 m"),
            ..leaf.clone()
        })
        .collect();
    let mut bench = on(plan, cx);
    let title =
        "leaf 1.00 m, leaf 2.00 m and leaf 3.00 m are never made, and gate 3.00 m needs them";
    assert_eq!(bench.label("engine-note-0"), title);
    // The word is for the whole model.
    assert_eq!(bench.label("engine-on-demand-0"), "Make leaf on demand");
    assert!(!bench.sees("engine-note-1") && !bench.sees("engine-on-demand-1"));
}

#[gpui_kit::test]
fn what_nobody_asks_for_any_more_is_on_the_page(cx: &mut TestAppContext) {
    let mut plan = written(yards());
    plan.gone = vec!["trials/hut".into()];
    plan.is_index_same = false;
    let mut bench = on(plan, cx);
    assert_eq!(bench.label("engine-state-trials/hut"), "Not asked for");
    bench.click("output-trials/hut");
    let becomes = bench.label("engine-becomes");
    assert!(becomes.starts_with("It was made before"), "{becomes}");
    // Its model is not known: there is no word to say.
    assert!(!bench.sees("engine-word-always"));
    assert_eq!(
        (bench.label(EXPORT), bench.waits()),
        ("Export".into(), String::new())
    );
}

#[gpui_kit::test]
fn with_no_model_asked_for_nothing_is_said_to_be_written(cx: &mut TestAppContext) {
    let mut bench = on(plan_of(Vec::new()), cx);
    let said = "No model is asked for: nothing will be written";
    assert_eq!(bench.label(SAID), said);
    assert!(bench.sees("engine-unasked"));
    bench.click(EXPORT);
    assert!(!bench.is_planning());
}

#[gpui_kit::test]
fn what_is_said_of_the_outputs_alone_can_be_exported(cx: &mut TestAppContext) {
    let mut plan = written(yards());
    plan.is_index_same = false;
    let mut bench = on(plan, cx);
    let said = "8 the same, what is said of them changed";
    assert_eq!(bench.label(SAID), said);
    bench.click(EXPORT);
    assert!(bench.is_planning());
}

#[gpui_kit::test]
fn a_folder_that_the_build_refuses_gives_no_plan(cx: &mut TestAppContext) {
    let lamp = a_box("1");
    let (mut bench, folder) = trusted(&[("lamp.kasset", &*lamp), ("yard.kasset", YARD)], cx);
    bench.wait("the lamp", |bench| bench.shown().is_some());
    let mine = folder.join("kassets/build/mine.txt");
    fs::create_dir_all(mine.parent().unwrap()).unwrap();
    fs::write(&mine, "mine").unwrap();
    thread::sleep(Duration::from_millis(50));
    bench.click(ENTRY);
    bench.until("the refusal", |bench| bench.sees("engine-failed"));
    bench.click(EXPORT);
    assert!(!bench.is_planning());

    // It is taken away by hand: the plan is there again.
    fs::remove_file(&mine).unwrap();
    bench.click("engine-again");
    bench.until_planned("No model is asked for");
}

#[gpui_kit::test]
fn a_long_plan_draws_only_what_is_seen(cx: &mut TestAppContext) {
    let mut bench = on(many(3000), cx);
    assert_eq!(bench.label(EXPORT), "Export 3,001");
    assert!(bench.sees("output-parts/post#high=0"));
    // What it places is as long.
    bench.click("output-parts/post#high=0");
    bench.click("engine-link-1");
    assert_eq!(bench.label("engine-chosen"), "yard");
    bench.library.update(&mut bench.cx, |library, cx| {
        library.built = 0;
        cx.notify();
    });
    bench.pass(16);
    let built = bench.read(|library| library.built);
    assert!((1..60).contains(&built), "{built}");
    assert!(bench.sees("engine-link-1") && !bench.sees("engine-link-200"));
}

#[gpui_kit::test]
fn the_plan_is_made_once_its_page_is_seen(cx: &mut TestAppContext) {
    let lamp = a_box("1");
    let (mut bench, folder) = trusted(&[("lamp.kasset", &*lamp), ("yard.kasset", YARD)], cx);
    let path = folder.join("lamp.kasset");
    bench.wait("the lamp", |bench| bench.shown().is_some());
    bench.save(&path, &a_box("2"));
    assert!(!bench.is_planning() && bench.waits().is_empty());

    bench.click(ENTRY);
    assert!(bench.is_planning());
    assert_eq!(bench.label(SAID), "Making the plan");
    bench.until_planned("No model is asked for");
    assert!(!bench.is_planning());

    // Again while it is seen, and the page says so.
    bench.save(&path, &a_box("3"));
    bench.settle();
    assert!(bench.is_planning());
    assert_eq!(bench.label(SAID), "Making the plan again");
    bench.until_planned("No model is asked for");

    // Not once it is left: it waits for the page.
    bench.click("column-all");
    bench.save(&path, &a_box("1"));
    bench.settle();
    assert!(!bench.is_planning());
    bench.click(ENTRY);
    assert!(bench.is_planning());

    // Another folder leaves nothing of it.
    let other = bench.folder("other", &["box.glb"]);
    bench.open(&other);
    assert!(!bench.is_planning() && !bench.sees("engine-page"));
}

#[gpui_kit::test]
fn the_plan_writes_nothing(cx: &mut TestAppContext) {
    let lamp = a_box("1");
    let (mut bench, folder) = trusted(&[("lamp.kasset", &*lamp), ("yard.kasset", YARD)], cx);
    bench.wait("the lamp", |bench| bench.shown().is_some());
    let before = content(&folder);
    bench.click(ENTRY);
    bench.until_planned("No model is asked for");
    assert_eq!(content(&folder), before);
}

#[gpui_kit::test]
fn on_demand_is_made_when_something_places_it(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_asked(cx);
    assert_eq!(bench.label("engine-why-yard"), "Always");
    assert_eq!(bench.label("engine-why-lamp"), "Placed by yard");
    assert_eq!(bench.waits(), "2");
    // The word is in the file of the project, and nothing else is written.
    let rules = fs::read_to_string(folder.join("kassets.toml")).unwrap();
    assert!(rules.contains("yard"), "{rules}");
    assert!(!folder.join(INDEX).exists());

    bench.click("output-yard");
    bench.click("engine-word-on-demand");
    bench.until_planned("No model is asked for");
}

#[gpui_kit::test]
fn only_the_button_writes_the_build(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_asked(cx);
    bench.click(EXPORT);
    assert!(bench.is_planning());
    assert_eq!(bench.label(SAID), "Exporting");
    // The list of the projects that are trusted is the one of the user, where this one is not: the build is
    // refused, which is said, and the plan comes back.
    bench.until("the refusal", |bench| !bench.toasts().is_empty());
    let said = bench.toasts();
    assert!(said[0].starts_with("Not exported"), "{said:?}");
    assert!(!folder.join(INDEX).exists());
    bench.until_planned("2 new");
}

#[gpui_kit::test]
fn a_build_that_is_written_leaves_nothing_to_write(cx: &mut TestAppContext) {
    let mut bench = on(yards(), cx);
    bench.library.update(&mut bench.cx, |library, _| {
        library.engine.told(Told::Built(yards()), true);
    });
    bench.until_planned("8 outputs, all as they were written");
    assert_eq!(bench.toasts(), ["3 outputs written | kassets/build"]);
    assert!(bench.waits().is_empty());
    assert_eq!(bench.label(EXPORT), "Export");
}

#[gpui_kit::test]
fn a_model_that_is_never_made_stops_what_needs_it(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_asked(cx);
    bench.click("output-lamp");
    bench.click("engine-word-never");
    bench.until_planned("Stopped");
    let title = "lamp is never made, and yard needs it";
    assert_eq!(bench.label("engine-note-0"), title);
    bench.click(EXPORT);
    assert!(!bench.is_planning() && !folder.join(INDEX).exists());

    // What needs it opens in its tab, and the page is there when one comes back.
    bench.click("engine-open-0");
    assert_eq!(bench.tabs().0, ["yard"]);
    bench.press("ctrl-tab");
    assert!(bench.sees("engine-page"));
    bench.click("engine-on-demand-0");
    bench.until_planned("2 new");
    assert!(!bench.sees("engine-note-0"));
}

#[gpui_kit::test]
fn scripts_that_are_not_trusted_give_no_plan(cx: &mut TestAppContext) {
    let lamp = a_box("1");
    let files = [("lamp.kasset", &*lamp), ("yard.kasset", YARD)];
    let (mut bench, folder) = scripts(&files, cx);
    bench.open(&folder);
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    bench.click(ENTRY);
    bench.until("the question", |bench| bench.sees("engine-run-scripts"));
    assert_eq!(bench.label("engine-locked"), "Run the scripts of opened?");
    bench.click(EXPORT);
    assert!(!bench.is_planning() && !folder.join(INDEX).exists());

    // The yes is for all of them, and the plan is made by itself.
    bench.click("engine-run-scripts");
    bench.until_planned("No model is asked for");
}

#[gpui_kit::test]
fn a_plan_that_cannot_be_made_says_why(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(cx);
    let rules = folder.join("kassets.toml");
    fs::write(&rules, "[engine\n").unwrap();
    bench.click("column-all");
    let changes = kassets_core::watch::Changes {
        rules: true,
        ..Default::default()
    };
    bench.changed(&changes);
    bench.click(ENTRY);
    bench.until("the reason", |bench| bench.sees("engine-failed"));
    bench.click(EXPORT);
    assert!(!bench.is_planning());

    // Once it is put right, watched or not.
    fs::remove_file(&rules).unwrap();
    bench.click("engine-again");
    bench.until_planned("No model is asked for");
}
