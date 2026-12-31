//! `Checks`: every model of the folder is checked away from the window, scripts for real, and what was
//! found leads to it. The time of the check is a real one.

use kassets_script::Asked;
use serde_json::{Value, json};

use super::column::model;
use super::scripts::{a_box, scripts, trusted};
use super::*;
use crate::validate;

/// A stool whose two legs have one name: only their order tells them apart.
pub(super) const STOOL: &str = "\
local function leg(x)
return ka.part('leg', { ka.box(0.1, 0.8, 0.1):move(x, 0.4, 0) })
end
return ka.model({ version = 1, make = function()
return ka.part('stool', {
ka.part('top', { ka.box(1, 0.1, 1):move(0, 0.85, 0) }),
leg(-0.4),
leg(0.4) })
end })
";
/// The first of them, among the parts of the model.
const FIRST_LEG: usize = 2;

/// Its second line stops it.
const WRONG: &str = "local seat = nil\nlocal high = seat.high\nreturn ka.model({})";

/// It goes on until it is stopped, or for all the time that a script has: five seconds.
const ENDLESS: &str = "while true do end\nreturn ka.model({})";

const SAID: &str = "checks-said";
/// Stops the check, goes on with it, or does it again.
const ACT: &str = "checks-act";

impl Bench {
    /// Gives the window what the check and the loader say, until `ready`.
    pub(super) fn until(&mut self, what: &str, ready: impl Fn(&mut Self) -> bool) {
        let start = Instant::now();
        while !ready(self) {
            assert!(start.elapsed() < Duration::from_secs(60), "{what}");
            thread::sleep(Duration::from_millis(5));
            self.library.update(&mut self.cx, Library::woken);
            self.pass(16);
        }
    }

    /// What an element says, when it is there.
    pub(super) fn words_of(&mut self, id: &str) -> String {
        match self.sees(id) {
            true => self.label(id),
            false => String::new(),
        }
    }

    pub(super) fn until_said(&mut self, words: &str) {
        self.until(words, |bench| bench.words_of(SAID).contains(words));
        self.settle();
    }

    /// Checks the project for the first time.
    pub(super) fn check(&mut self) {
        assert!(self.sees("column-checks"), "nothing leads to the checks");
        self.click("column-checks");
        // A file that has just been written may still change.
        thread::sleep(Duration::from_millis(50));
        self.click("check-project");
    }

    fn copied(&mut self) -> Value {
        self.click("checks-copy");
        let item = self.cx.read_from_clipboard();
        let text = item.and_then(|item| item.text()).expect("a text");
        serde_json::from_str(&text).unwrap()
    }
}

/// Whose highest value breaks it.
const NARROW: &str = "\
return ka.model({ version = 1, settings = { ka.length('width', 1, { min = 0.5, max = 2 }) },
make = function(s)
assert(s.width < 2, 'too wide')
return ka.part('stool', { ka.box(s.width, 1, 1) })
end })
";

/// A variant of a model that tints a part which is nowhere.
fn variant(name: &str, model: &str) -> String {
    format!(
        "version = 1\nname = \"{name}\"\nmodel = \"{model}\"\n\n\
         [[change]]\non = {{ object = \"stool/gone\" }}\ntint = \"#3f6a8c\"\n"
    )
}

#[gpui_kit::test]
fn the_window_and_the_command_find_the_same(cx: &mut TestAppContext) {
    let (blue, old) = (variant("Blue", "a.kasset"), variant("Old", "left.glb"));
    let files = [
        ("a.kasset", NARROW),
        ("b.kasset", STOOL),
        ("c.kasset", WRONG),
        // After the category of the scripts, for the window to open on one of them and ask.
        ("z/box.glb", "no model"),
        ("kassets.toml", "[limits]\ntriangles = 24\n"),
        ("kassets/variants/blue.toml", &*blue),
        ("kassets/variants/old.toml", &*old),
        ("kassets/variants/wrong.toml", "nothing"),
    ];
    let (mut bench, folder) = trusted(&files, cx);
    bench.check();
    bench.until_said("Each of them was read");
    let copied = bench.copied();
    let counts = json!({"models": 4, "errors": 4, "warnings": 0, "right": 0});
    assert_eq!(copied["counts"], counts, "{copied}");
    assert_eq!(copied["models"][0]["broken"][0]["setting"], "width");
    assert_eq!(copied["models"][0]["findings"][0]["kind"], "part_gone");
    assert_eq!(copied["without_model"][0]["name"], "Old");
    assert_eq!(copied["models"][3]["error"]["file"], "z/box.glb");

    // But for the paths, which do not say where the folder is.
    let command = validate::said(&folder, true).to_string();
    let command = command.replace(&format!("{}/", folder.display()), "");
    assert_eq!(copied.to_string(), command);
    assert!(!command.contains(&*folder.to_string_lossy()));
}

#[gpui_kit::test]
fn the_checks_lead_to_the_limits(cx: &mut TestAppContext) {
    let (mut bench, _) = trusted(&[("a.kasset", STOOL)], cx);
    bench.wait("the model", |bench| bench.shown().is_some());
    bench.click("column-checks");
    bench.click("checks-limits");
    assert!(bench.sees("limits-page") && bench.sees("checks-limits"));
}

#[gpui_kit::test]
fn a_check_is_stopped_and_keeps_what_it_found(cx: &mut TestAppContext) {
    let (mut bench, folder) = trusted(&[("a.kasset", STOOL), ("b.kasset", ENDLESS)], cx);
    bench.wait("the model", |bench| bench.shown().is_some());
    bench.check();
    bench.until("the first model", |bench| {
        bench.words_of(SAID).starts_with("1 of 2 models")
    });
    assert_eq!(bench.label(ACT), "Stop");
    bench.click(ACT);
    assert!(bench.words_of(SAID).starts_with("Stopped at 1 of 2"));
    assert!(
        bench.sees("check-a.kasset/SameName"),
        "what was found is lost"
    );
    let copied = bench.copied();
    assert_eq!(copied["complete"], false);
    assert_eq!(copied["counts"]["models"], 1);

    // The script that ran is stopped too: another one has its turn well before it would have ended.
    let runs = bench.read(|library| library.loader.scripts().clone());
    let opened = Folder::open(&folder).unwrap();
    let start = Instant::now();
    let made = runs.make(
        &opened,
        &folder.join("a.kasset"),
        &Asked::default(),
        &|| true,
    );
    assert!(matches!(made, Some(Ok(_))));
    assert!(start.elapsed() < Duration::from_secs(4));

    bench.save(&folder.join("b.kasset"), &a_box("1"));
    assert_eq!(bench.label(ACT), "Go on");
    bench.click(ACT);
    bench.until("the end", |bench| bench.words_of(ACT) == "Check again");
    assert!(bench.words_of(SAID).starts_with("1 of 2 models"));
    assert_eq!(bench.copied()["complete"], true);
}

#[gpui_kit::test]
fn only_what_changed_is_checked_again(cx: &mut TestAppContext) {
    let right = a_box("1");
    let files = [
        ("a.kasset", STOOL),
        ("b.kasset", &*right),
        ("c.kasset", &*right),
    ];
    let (mut bench, folder) = trusted(&files, cx);
    bench.check();
    bench.until_said("Each of them was read");
    bench.click(ACT);
    bench.until_said("Nothing changed");
    assert!(bench.sees("check-a.kasset/SameName"));

    bench.save(&folder.join("b.kasset"), STOOL);
    bench.until_said("1 changed since the check");
    assert!(!bench.sees("check-b.kasset/SameName"));
    bench.click(ACT);
    bench.until_said("1 read again");
    assert!(bench.sees("check-b.kasset/SameName"));

    // Each model is judged by the limits. They are looked at again, watched or not.
    fs::write(folder.join("kassets.toml"), "[limits]\ntriangles = 1\n").unwrap();
    bench.click(ACT);
    bench.until_said("3 read again");
    let over = bench.copied();
    assert_eq!(over["counts"]["errors"], 3, "{over}");
}

#[gpui_kit::test]
fn a_finding_opens_its_model(cx: &mut TestAppContext) {
    let right = a_box("1");
    let files = [
        ("a.kasset", &*right),
        ("b.kasset", STOOL),
        ("c.kasset", WRONG),
    ];
    let (mut bench, _) = trusted(&files, cx);
    bench.wait("the first model", |bench| {
        bench.shown().as_deref() == Some("a")
    });
    bench.check();
    bench.until_said("Each of them was read");

    bench.click("check-b.kasset/SameName");
    bench.until("its part", |bench| !bench.chosen_pieces().is_empty());
    assert_eq!(bench.shown().as_deref(), Some("b"));
    let pieces = bench.chosen_pieces();
    let parts: Vec<usize> = pieces.iter().map(|piece| piece.part).collect();
    assert_eq!(parts, [FIRST_LEG]);
    // The list stays beside it, with the keyboard.
    assert_eq!(bench.tabs().1, 0);
    assert!(bench.sees("check-b.kasset/SameName") && bench.is_in_list());

    // What fails is the worst: it comes first. There is no room for a text beside the list.
    let wrong = bench.label("check-c.kasset/error");
    assert!(wrong.contains("nil"), "{wrong}");
    bench.click("check-c.kasset/error");
    bench.until("its text", Bench::is_on_script);
    bench.until("its line", |bench| {
        let library = bench.library.clone();
        let line = library.read_with(&bench.cx, |library, cx| {
            let editor = library.view.read(cx).script_editor()?;
            Some(editor.read(cx).line(cx))
        });
        line == Some(2)
    });
    assert_eq!(bench.tabs(), (vec!["c".to_owned()], 1));
}

#[gpui_kit::test]
fn scripts_that_are_not_trusted_are_not_run(cx: &mut TestAppContext) {
    let right = a_box("1");
    let files = [
        ("a.kasset", &*right),
        ("b.kasset", STOOL),
        ("c.glb", "no model"),
    ];
    let (mut bench, folder) = scripts(&files, cx);
    bench.open(&folder);
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    bench.check();
    bench.until_said("Each of them was read");
    assert!(
        bench
            .words_of("checks-not-run")
            .starts_with("2 scripts not run")
    );
    assert!(!bench.sees("check-b.kasset/SameName"));
    let copied = bench.copied();
    assert_eq!(copied["counts"]["models"], 1);
    let not_run = json!({"scripts": ["a.kasset", "b.kasset"], "project": ".", "why": null});
    assert_eq!(copied["scripts_not_run"], not_run);
    let list = bench.home.path().join("state/kassets/trusted.toml");
    assert!(!list.exists());

    // The yes is for all of them, and the check goes on by itself.
    bench.click("checks-run-scripts");
    bench.until("the stool", |bench| bench.sees("check-b.kasset/SameName"));
    bench.until("the end", |bench| bench.words_of(ACT) == "Check again");
    assert!(list.exists() && !bench.sees("checks-not-run"));
    assert!(bench.words_of(SAID).starts_with("2 of 3 models"));
}

#[gpui_kit::test]
fn the_window_does_not_wait_for_a_check(cx: &mut TestAppContext) {
    let (first, last) = (a_box("1"), a_box("2"));
    let mut files = vec![("a.kasset", &*first)];
    // Longer than all that is done meanwhile.
    let names = ["b", "c", "d", "e", "f", "g"].map(|name| format!("{name}.kasset"));
    files.extend(names.iter().map(|name| (name.as_str(), ENDLESS)));
    files.push(("h.kasset", &*last));
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the first model", |bench| bench.shown().is_some());
    bench.check();
    bench.until("the first model", |bench| {
        bench.words_of(SAID).starts_with("1 of 8 models")
    });

    // Another model is looked at, whose script goes before those of the check.
    bench.click("column-all");
    bench.click(&model(&folder.join("h.kasset")));
    bench.wait_for_width(2.0);
    bench.click("column-checks");
    assert_eq!(bench.label(ACT), "Stop");

    // Another folder leaves nothing of it.
    let other = bench.folder("other", &["box.glb"]);
    bench.open(&other);
    let runs = bench.read(|library| library.loader.scripts().clone());
    let opened = Folder::open(&folder).unwrap();
    let start = Instant::now();
    let made = runs.make(
        &opened,
        &folder.join("a.kasset"),
        &Asked::default(),
        &|| true,
    );
    assert!(matches!(made, Some(Ok(_))));
    assert!(start.elapsed() < Duration::from_secs(4));
    bench.click("column-checks");
    assert!(bench.sees("check-project") && !bench.sees(SAID));
}

#[gpui_kit::test]
fn a_long_list_of_checks_draws_only_what_is_seen(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.calm(true);
    let names: Vec<String> = (0..500).map(|at| format!("box_{at:03}.glb")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let folder = bench.folder("opened", &names);
    bench.open(&folder);
    bench.check();
    bench.until_said("Each of them was read");
    assert!(bench.words_of(SAID).starts_with("500 of 500 models"));
    assert!(bench.sees("check-box_000.glb/error"));
    bench.library.update(&mut bench.cx, |library, cx| {
        library.built = 0;
        cx.notify();
    });
    bench.pass(16);
    let built = bench.read(|library| library.built);
    assert!((1..60).contains(&built), "{built}");
}
