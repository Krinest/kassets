//! The line over the view, the models that are chosen together, and their category.

use kassets_core::project::FILE;

use super::scripts::{ENDLESS, a_box, trusted};
use super::*;
use crate::window::view::RUN_LATE;

impl Bench {
    /// What the line says: a name or how many, then the category.
    pub(super) fn line(&mut self) -> (String, String) {
        (self.label("line-name"), self.label("category"))
    }

    /// The results that are said now, each with its second line.
    pub(super) fn toasts(&self) -> Vec<String> {
        self.library.read_with(&self.cx, |library, cx| {
            let toasts = library.toasts.read(cx).toasts();
            let said = toasts.map(|toast| match toast.second_line() {
                Some(line) => format!("{} | {line}", toast.title()),
                None => toast.title().to_owned(),
            });
            said.collect()
        })
    }

    pub(super) fn click_with(&mut self, path: &Path, held: Modifiers) {
        let id = SharedString::from(format!("model-{}", path.display()));
        let click = |window: &mut Window, cx: &mut App| window.click_with_modifiers(id, held, cx);
        self.cx.update(click);
        self.settle();
    }

    /// Chooses one of the categories that are offered.
    fn file_in(&mut self, category: &str) {
        self.click("category");
        self.click(&format!("category-is-{category}"));
    }

    /// Types the name of a new one.
    fn file_in_new(&mut self, category: &str) {
        self.click("category");
        self.write(category);
        self.press("enter");
    }

    /// The same, wherever the line lets it be done, and no time goes by.
    fn ask_for(&mut self, category: &str) {
        let library = self.library.clone();
        self.cx.update(|window, cx| {
            library.update(cx, |library, cx| {
                library.move_to(category.to_owned(), window, cx);
            });
        });
    }
}

/// What `kassets.toml` holds, when it is there.
pub(super) fn kept(folder: &Path) -> Option<String> {
    fs::read_to_string(folder.join(FILE)).ok()
}

pub(super) fn rules(lines: &[&str]) -> Option<String> {
    let lines = lines.iter().map(|line| format!("{line}\n"));
    Some(format!("[categories]\n{}", lines.collect::<String>()))
}

pub(super) fn said(name: &str, category: &str) -> (String, String) {
    (name.to_owned(), category.to_owned())
}

#[gpui_kit::test]
fn the_line_says_the_chosen_model(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let long = format!("props/{}/chairs", "a_folder_of_the_pack/".repeat(8));
    let long = long.replace("//", "/");
    let stool = format!("{long}/stool.glb");
    let folder = bench.folder("opened", &["chair.glb", "lights/lamp.glb", &stool]);
    bench.open(&folder);
    bench.press("end");
    // Directly in the opened folder, which has a name too.
    assert_eq!(bench.line(), said("chair", "Opened"));
    assert_eq!(bench.label("line-folder-name"), "opened");
    bench.press("up");
    assert_eq!(bench.line(), said("lamp", "Lights"));
    assert_eq!(bench.label("line-folder-name"), "lights");

    // Cut in its middle: both ends say where it is.
    bench.press("up");
    assert_eq!(bench.line(), said("stool", "Chairs"));
    assert_eq!(bench.label("line-folder-name"), long);
    let shown = bench.label("line-folder-name-shown");
    assert!(
        shown.starts_with("props/") && shown.contains('…') && shown.ends_with("/chairs"),
        "{shown}"
    );
    bench.click("line-folder");
    let copied = bench.cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied, Some(folder.join(&long).display().to_string()));

    // The same in its tab.
    bench.press("enter");
    assert_eq!(bench.tabs().1, 1);
    assert_eq!(bench.line(), said("stool", "Chairs"));
}

#[gpui_kit::test]
fn the_title_is_of_the_model_in_the_picture(cx: &mut TestAppContext) {
    let model = a_box("1");
    let (mut bench, _) = trusted(&[("a.kasset", &*model), ("b.kasset", ENDLESS)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    assert_eq!(bench.label("line-name"), "a");
    // The next one takes seconds: the picture and the panel are of the one before meanwhile, and so is the title.
    bench.tap("down");
    bench.pass(RUN_LATE.as_millis() as u64);
    bench.pass(200);
    assert!(bench.sees("running"));
    assert_eq!(bench.shown().as_deref(), Some("a"));
    assert_eq!(bench.label("line-name"), "a");
    // What comes in its place brings its name.
    bench.click("stop-script");
    bench.wait("the end", |bench| bench.told().is_some());
    bench.settle();
    assert_eq!(bench.label("line-name"), "b");
}

#[gpui_kit::test]
fn no_category_is_said_until_every_model_is_there(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let (say, folder) = bench.slow_folder();
    say.try_send(found(&folder, ["seats/a.glb".to_owned()]))
        .unwrap();
    bench.settle();
    assert_eq!(bench.label("line-name"), "a");
    assert!(!bench.sees("category"));
    // They come before the other in the list, and after it in the index.
    say.try_send(found(
        &folder,
        ["lamps/B.glb", "beds/0.glb"].map(Into::into),
    ))
    .unwrap();
    drop(say);
    bench.settle();
    for (key, name, category) in [
        ("home", "0", "Beds"),
        ("down", "B", "Lamps"),
        ("down", "a", "Seats"),
    ] {
        bench.press(key);
        assert_eq!(bench.line(), said(name, category));
    }
}

#[gpui_kit::test]
fn several_models_are_chosen_with_the_keys(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let names = ["a", "b", "c", "d", "e"].map(|name| format!("set/{name}.glb"));
    let folder = bench.folder("opened", &names.each_ref().map(String::as_str));
    let at = |index: usize| folder.join(&names[index]);
    bench.open(&folder);
    assert!(bench.sees("line-folder"));
    bench.press("shift-down");
    bench.press("shift-down");
    assert_eq!(bench.line(), said("3 models", "Set"));
    assert!(!bench.sees("line-folder"));
    // The picture is the one of the model the keys are on.
    assert_eq!(bench.chosen(), Some(at(2)));
    bench.press("shift-up");
    assert_eq!(bench.line().0, "2 models");
    bench.press("escape");
    assert_eq!((bench.line().0, bench.chosen()), ("b".into(), Some(at(1))));

    bench.press("ctrl-a");
    assert_eq!(bench.line().0, "5 models");
    assert_eq!(bench.chosen(), Some(at(1)));
    // Enter opens the one the keys are on, and the five stay chosen.
    bench.press("enter");
    assert_eq!(bench.tabs(), (vec!["b".to_owned()], 1));
    assert_eq!(bench.line().0, "b");
    bench.press("ctrl-tab");
    assert_eq!(bench.line().0, "5 models");
    bench.press("shift-end");
    assert_eq!(bench.line().0, "4 models");
    bench.press("home");
    assert_eq!(bench.line().0, "a");

    // By the mouse.
    bench.click_with(&at(3), Modifiers::control());
    assert_eq!(bench.line().0, "2 models");
    assert_eq!(bench.chosen(), Some(at(3)));
    bench.click_with(&at(3), Modifiers::control());
    assert_eq!((bench.line().0, bench.chosen()), ("a".into(), Some(at(0))));
    bench.click_with(&at(2), Modifiers::shift());
    assert_eq!(bench.line().0, "3 models");
    bench.click_with(&at(4), Modifiers::none());
    assert_eq!((bench.line().0, bench.chosen()), ("e".into(), Some(at(4))));
    assert_eq!(kept(&folder), None);
}

#[gpui_kit::test]
fn the_category_of_several_models_is_changed_at_once(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let files = ["chairs/a.glb", "chairs/b.glb", "lamps/c.glb"];
    let folder = bench.folder("opened", &files);
    bench.open(&folder);
    bench.press("ctrl-a");
    assert_eq!(bench.line(), said("3 models", "2 categories"));

    bench.file_in("Lamps");
    let in_lamps = rules(&[r#""chairs/a.glb" = "Lamps""#, r#""chairs/b.glb" = "Lamps""#]);
    assert_eq!(kept(&folder), in_lamps);
    assert_eq!(bench.line(), said("3 models", "Lamps"));
    // The file that has just come is named.
    assert_eq!(
        bench.toasts(),
        ["2 models: Lamps | Written in kassets.toml"]
    );
    // The keys are for the list again.
    assert!(bench.is_in_list());

    // One undo for all of them, and nothing is left of it.
    bench.click("toast-1-action");
    assert_eq!(kept(&folder), None);
    assert!(bench.toasts().is_empty());
    assert_eq!(bench.line(), said("3 models", "2 categories"));

    // A category that was not there.
    bench.file_in_new("To mend");
    assert_eq!(bench.line(), said("3 models", "To mend"));
    let to_mend = files.map(|file| format!("\"{file}\" = \"To mend\""));
    assert_eq!(
        kept(&folder),
        rules(&to_mend.each_ref().map(String::as_str))
    );
}

#[gpui_kit::test]
fn a_model_out_of_sight_is_not_changed(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let files = ["chairs/oak.glb", "chairs/pine.glb", "lamps/brass.glb"];
    let folder = bench.folder("opened", &files);
    bench.open(&folder);
    bench.press("end");
    // Of several, those that are not found are not chosen any more, even once they are again.
    bench.press("ctrl-a");
    assert_eq!(bench.chosen(), Some(folder.join("lamps/brass.glb")));
    bench.press("ctrl-f");
    bench.write("oak");
    assert_eq!(bench.line(), said("oak", "Chairs"));
    assert_eq!(bench.chosen(), Some(folder.join("chairs/oak.glb")));
    bench.press("escape");
    assert_eq!((bench.names().len(), bench.line().0), (3, "oak".into()));

    // One alone stays in the picture and on the line, and cannot be changed.
    bench.write("brass");
    assert_eq!(bench.names(), ["brass"]);
    assert_eq!(bench.line(), said("oak", "Chairs"));
    bench.click("category");
    assert!(!bench.sees("category-menu"));
    bench.ask_for("To mend");
    bench.settle();
    assert_eq!(kept(&folder), None);

    // In sight again, it can.
    bench.press("ctrl-f");
    bench.press("escape");
    bench.file_in_new("To mend");
    assert_eq!(kept(&folder), rules(&[r#""chairs/oak.glb" = "To mend""#]));
}

#[gpui_kit::test]
fn changes_are_undone_the_last_one_first(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["chairs/a.glb", "lamps/b.glb"]);
    bench.open(&folder);
    bench.file_in_new("To mend");
    let one = rules(&[r#""chairs/a.glb" = "To mend""#]);
    assert_eq!(kept(&folder), one);
    // In the tab of the other one, which is now before it. The file is not named twice.
    bench.press("up");
    bench.press("enter");
    bench.file_in("To mend");
    assert_eq!(bench.line(), said("b", "To mend"));
    assert_eq!(bench.toasts(), ["b: To mend"]);
    assert_ne!(kept(&folder), one);

    // Four seconds later, the keys still undo.
    bench.pass(4100);
    bench.settle();
    assert!(bench.toasts().is_empty());
    bench.press("ctrl-z");
    assert_eq!(bench.line(), said("b", "Lamps"));
    assert_eq!(kept(&folder), one);

    // While something is typed they are for the text, even once it has nothing more to undo.
    bench.press("ctrl-f");
    bench.write("a");
    for _ in 0..3 {
        bench.press("ctrl-z");
    }
    assert_eq!(kept(&folder), one);
    bench.press("escape");
    bench.press("escape");
    for _ in 0..2 {
        bench.press("ctrl-z");
        assert_eq!(kept(&folder), None);
    }
}

#[gpui_kit::test]
fn a_change_made_meanwhile_is_kept(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["chairs/a.glb", "lamps/b.glb"]);
    bench.open(&folder);
    let by_hand = "# mine\n[categories]\n\"lamps/\" = \"Lights\"\n";
    fs::write(folder.join(FILE), by_hand).unwrap();
    bench.file_in_new("To mend");
    let both = by_hand.replace("\"lamps/\"", "\"chairs/a.glb\" = \"To mend\"\n\"lamps/\"");
    assert_eq!(kept(&folder), Some(both));
    bench.press("up");
    assert_eq!(bench.line(), said("b", "Lights"));
    bench.press("ctrl-z");
    assert_eq!(kept(&folder).as_deref(), Some(by_hand));

    // What was changed again elsewhere is not undone.
    bench.file_in("Chairs");
    let again = "[categories]\n\"lamps/b.glb\" = \"Elsewhere\"\n";
    fs::write(folder.join(FILE), again).unwrap();
    bench.press("ctrl-z");
    assert_eq!(kept(&folder).as_deref(), Some(again));
    assert_eq!(bench.line(), said("b", "Elsewhere"));
}

#[gpui_kit::test]
fn a_file_that_cannot_be_written_says_so(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["chairs/a.glb", "lamps/b.glb"]);
    let file = folder.join(FILE);
    fs::write(&file, "# mine\n").unwrap();
    let allow = |mode| fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o444);
    bench.open(&folder);
    bench.file_in("Lamps");
    assert_eq!(kept(&folder).as_deref(), Some("# mine\n"));
    // The choice goes back.
    assert_eq!(bench.line(), said("a", "Chairs"));
    let toasts = bench.toasts();
    let why = "The category was not changed | kassets.toml: the file cannot be written: ";
    assert_eq!(toasts, [format!("{why}it is read-only")]);

    // Nothing was done: there is nothing to undo, and it can be tried again.
    allow(0o644);
    bench.press("ctrl-z");
    bench.file_in("Lamps");
    assert_eq!(bench.line(), said("a", "Lamps"));
    // The first rule of a file that was there.
    assert_eq!(bench.toasts(), ["a: Lamps | Written in kassets.toml"]);
}

#[gpui_kit::test]
fn a_file_that_is_not_understood_is_said(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["chairs/a.glb"]);
    fs::write(folder.join(FILE), "a = 1\ncategories = 3\n").unwrap();
    bench.open(&folder);
    assert_eq!(bench.label("line-name"), "a");
    assert!(!bench.sees("category"));
    let missing = bench.read(Library::missing).unwrap();
    assert!(
        missing.starts_with("No category is shown. kassets.toml: ") && missing.contains("line 2"),
        "{missing}"
    );
}

#[gpui_kit::test]
fn limits_that_are_not_understood_take_no_category(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["chairs/a.glb"]);
    let limits = "[limits]\ntriangle = 3\n";
    fs::write(folder.join(FILE), limits).unwrap();
    bench.open(&folder);
    assert_eq!(bench.read(Library::missing), None);
    assert_eq!(bench.line(), said("a", "Chairs"));
    bench.ask_for("Seats");
    bench.settle();
    assert_eq!(bench.line(), said("a", "Seats"));
    let filed = format!("{limits}\n[categories]\n\"chairs/a.glb\" = \"Seats\"\n");
    assert_eq!(kept(&folder), Some(filed));
}

#[gpui_kit::test]
fn a_change_is_written_even_when_another_folder_is_opened(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["chairs/a.glb"]);
    let next = bench.folder("next", &["lamps/b.glb"]);
    bench.open(&folder);
    bench.ask_for("To mend");
    bench.ask_for("Seats");
    bench.open(&next);
    assert_eq!(kept(&folder), rules(&[r#""chairs/a.glb" = "Seats""#]));
    assert_eq!(bench.line(), said("b", "Lamps"));
    // What was done in the folder before is not undone from this one.
    bench.press("ctrl-z");
    assert_eq!(kept(&folder), rules(&[r#""chairs/a.glb" = "Seats""#]));
    assert_eq!(kept(&next), None);
}
