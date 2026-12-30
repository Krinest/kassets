//! The column of the categories, and how they are changed there: with real moves of the mouse, and
//! with the keys alone.

use kassets_core::project::FILE;

use super::again::{came, left};
use super::grid::easel_bench;
use super::line::{kept, rules, said};
use super::*;

impl Bench {
    /// The categories that are in the column, each with its count.
    pub(super) fn categories(&mut self) -> Vec<(String, usize)> {
        let all = self.read(|library| {
            let counts = library.rows.counts().categories.iter();
            let kinds = library.filing.shelf.list().iter().zip(counts);
            let kinds = kinds.map(|(kind, count)| (kind.id, kind.name.clone(), *count));
            kinds.collect::<Vec<_>>()
        });
        let seen = all.into_iter().filter_map(|(id, name, count)| {
            let is_seen = self.sees(&format!("column-{id}"));
            is_seen.then_some((name, count))
        });
        seen.collect()
    }

    /// The element of a category.
    pub(super) fn row(&self, category: &str) -> String {
        let id = self.read(|library| library.filing.shelf.named(category).map(|kind| kind.id));
        format!("column-{}", id.expect("the category is there"))
    }

    pub(super) fn chosen_category(&self) -> Option<String> {
        self.read(|library| library.chosen_category().map(str::to_owned))
    }

    /// Takes something with the mouse, and holds it.
    pub(super) fn lift(&mut self, id: &str) {
        let from = self.bounds(id).center();
        let (button, none) = (MouseButton::Left, Modifiers::none());
        self.cx.simulate_mouse_move(from, None, none);
        self.cx.simulate_mouse_down(from, button, none);
        for step in [4.0, 8.0, 12.0] {
            let at = point(from.x + px(step), from.y);
            self.cx.simulate_mouse_move(at, button, none);
        }
        self.settle();
    }

    fn hold_over(&mut self, id: &str) -> Point<Pixels> {
        let at = self.bounds(id).center();
        self.cx
            .simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
        self.settle();
        at
    }

    pub(super) fn drop_on(&mut self, id: &str) {
        let at = self.hold_over(id);
        self.cx
            .simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        self.settle();
    }

    pub(super) fn right_click(&mut self, id: &str) {
        let at = self.bounds(id).center();
        let (button, none) = (MouseButton::Right, Modifiers::none());
        self.cx.simulate_mouse_down(at, button, none);
        self.cx.simulate_mouse_up(at, button, none);
        self.settle();
    }

    fn is_in_column(&mut self) -> bool {
        let library = self.library.clone();
        self.cx
            .update(|window, cx| library.read(cx).column.focus.is_focused(window))
    }
}

pub(super) fn model(path: &Path) -> String {
    format!("model-{}", path.display())
}

fn all(categories: &[(&str, usize)]) -> Vec<(String, usize)> {
    let categories = categories.iter();
    categories
        .map(|(name, count)| ((*name).to_owned(), *count))
        .collect()
}

#[gpui_kit::test]
fn a_category_shows_its_models_alone(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let files = [
        "beds/oak_bed.glb",
        "chairs/oak.glb",
        "chairs/pine.glb",
        "lamps/brass.glb",
    ];
    let folder = bench.folder("opened", &files);
    bench.open(&folder);
    let whole = all(&[("Beds", 1), ("Chairs", 2), ("Lamps", 1)]);
    assert_eq!(bench.categories(), whole);
    assert_eq!(bench.label("column-all"), "All");
    assert_eq!(bench.names(), ["oak_bed", "oak", "pine", "brass"]);

    // The picture stays, and what is not in sight cannot be changed.
    let chairs = bench.row("Chairs");
    bench.click(&chairs);
    assert_eq!(bench.names(), ["oak", "pine"]);
    assert_eq!(bench.count(), "2");
    assert_eq!(bench.categories(), whole);
    assert_eq!(bench.chosen(), Some(folder.join(files[0])));
    assert!(bench.read(|library| library.changeable().is_empty()));

    // The counts follow what is typed, and what finds nothing leaves.
    bench.press("ctrl-f");
    bench.write("oak");
    assert_eq!(bench.categories(), all(&[("Beds", 1), ("Chairs", 1)]));
    assert_eq!(bench.names(), ["oak"]);
    assert_eq!(bench.read(|library| library.rows.counts().models), 2);
    bench.click("column-all");
    assert_eq!(bench.names(), ["oak", "oak_bed"]);

    // The chosen one stays with nothing, and says where the others are.
    bench.press("ctrl-f");
    bench.press("escape");
    assert_eq!(bench.categories(), whole);
    let lamps = bench.row("Lamps");
    bench.click(&lamps);
    bench.press("ctrl-f");
    bench.write("oak");
    let left = all(&[("Beds", 1), ("Chairs", 1), ("Lamps", 0)]);
    assert_eq!(bench.categories(), left);
    let nothing = bench.label("nothing-found");
    assert_eq!(nothing, "\u{201c}oak\u{201d} is not in Lamps");
    assert_eq!(bench.label("everywhere"), "Everywhere  2");
    bench.click("everywhere");
    assert_eq!(bench.names(), ["oak", "oak_bed"]);
    assert!(bench.is_finding());
}

#[gpui_kit::test]
fn models_dropped_on_a_category_go_there(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let files = ["chairs/a.glb", "chairs/b.glb", "lamps/c.glb"];
    let folder = bench.folder("opened", &files);
    let [a, _, c] = files.map(|file| model(&folder.join(file)));
    bench.open(&folder);
    // Those that are chosen go together. A place for a new one is only there meanwhile.
    bench.press("shift-down");
    assert!(!bench.sees("column-new"));
    bench.lift(&a);
    assert!(bench.sees("column-new"));
    let lamps = bench.row("Lamps");
    bench.hold_over(&lamps);
    assert_eq!(kept(&folder), None);
    bench.drop_on(&lamps);
    assert!(!bench.sees("column-new"));
    let in_lamps = rules(&[r#""chairs/a.glb" = "Lamps""#, r#""chairs/b.glb" = "Lamps""#]);
    assert_eq!(kept(&folder), in_lamps);
    assert_eq!(bench.categories(), all(&[("Lamps", 3)]));
    let told = ["2 models: Lamps | Written in kassets.toml"];
    assert_eq!(bench.toasts(), told);

    // One undo for both.
    bench.click("toast-1-action");
    assert_eq!(kept(&folder), None);
    assert_eq!(bench.categories(), all(&[("Chairs", 2), ("Lamps", 1)]));

    // Where they are already, nothing is done.
    let chairs = bench.row("Chairs");
    bench.lift(&a);
    bench.drop_on(&chairs);
    assert_eq!(kept(&folder), None);
    assert!(bench.toasts().is_empty());

    // One that is not chosen goes alone, in a category that is named at once.
    bench.lift(&c);
    bench.drop_on("column-new-place");
    assert!(bench.sees("column-new-rename"));
    assert_eq!(kept(&folder), None);
    bench.write("To mend");
    bench.press("enter");
    assert_eq!(kept(&folder), rules(&[r#""lamps/c.glb" = "To mend""#]));
    assert_eq!(bench.categories(), all(&[("Chairs", 2), ("To mend", 1)]));
    assert_eq!(bench.line(), said("2 models", "Chairs"));
    assert!(!bench.sees("column-new"));

    // The name is given up: so is the category.
    bench.lift(&c);
    bench.drop_on("column-new-place");
    bench.write("Lost");
    bench.press("escape");
    assert!(!bench.sees("column-new"));
    assert_eq!(bench.categories(), all(&[("Chairs", 2), ("To mend", 1)]));
}

#[gpui_kit::test]
fn a_category_is_renamed_in_place(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.cx.update(|window, _| window.activate_window());
    let folder = bench.folder("opened", &["chairs/a.glb", "chairs/b.glb", "lamps/c.glb"]);
    bench.open(&folder);
    let chairs = bench.row("Chairs");
    bench.double_click(&chairs);
    bench.settle();
    assert!(bench.sees(&format!("{chairs}-rename")));
    bench.write("Seats");
    bench.press("enter");
    assert_eq!(kept(&folder), rules(&[r#""chairs/" = "Seats""#]));
    assert_eq!(bench.categories(), all(&[("Lamps", 1), ("Seats", 2)]));
    // It is the same one: it stays the chosen one.
    assert_eq!(bench.row("Seats"), chairs);
    assert_eq!(bench.chosen_category().as_deref(), Some("Seats"));
    assert_eq!(bench.names(), ["a", "b"]);
    let told = ["Chairs is now Seats | Written in kassets.toml"];
    assert_eq!(bench.toasts(), told);

    // A name that is taken, whatever its case: one goes into the other.
    bench.double_click(&chairs);
    bench.settle();
    bench.write("LAMPS");
    bench.press("enter");
    assert_eq!(kept(&folder), rules(&[r#""chairs/" = "Lamps""#]));
    assert_eq!(bench.categories(), all(&[("Lamps", 3)]));
    assert_eq!(bench.chosen_category().as_deref(), Some("Lamps"));
    assert_eq!(bench.toasts(), ["Seats is now in Lamps"]);
    bench.press("ctrl-z");
    assert_eq!(bench.categories(), all(&[("Lamps", 1), ("Seats", 2)]));

    // The same with the mouse, and nothing on itself.
    let (lamps, seats) = (bench.row("Lamps"), bench.row("Seats"));
    bench.lift(&lamps);
    assert!(!bench.sees("column-new"));
    bench.drop_on(&lamps);
    assert_eq!(bench.categories().len(), 2);
    bench.lift(&lamps);
    bench.drop_on(&seats);
    assert_eq!(bench.categories(), all(&[("Seats", 3)]));
    assert_eq!(bench.toasts(), ["Lamps is now in Seats"]);
}

#[gpui_kit::test]
fn every_change_can_be_undone(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.cx.update(|window, _| window.activate_window());
    let files = ["chairs/a.glb", "chairs/b.glb", "lamps/c.glb"];
    let folder = bench.folder("opened", &files);
    bench.open(&folder);
    let before = all(&[("Chairs", 2), ("Lamps", 1)]);
    let mut steps = vec![(kept(&folder), before.clone())];

    // Models moved, a category renamed, one that goes into another, then what the folders say.
    let lamps = bench.row("Lamps");
    bench.lift(&model(&folder.join(files[0])));
    bench.drop_on(&lamps);
    steps.push((kept(&folder), bench.categories()));
    bench.double_click(&lamps);
    bench.settle();
    bench.write("Lights");
    bench.press("enter");
    steps.push((kept(&folder), bench.categories()));
    let chairs = bench.row("Chairs");
    bench.lift(&chairs);
    let lights = bench.row("Lights");
    bench.drop_on(&lights);
    assert_eq!(bench.categories(), all(&[("Lights", 3)]));
    steps.push((kept(&folder), bench.categories()));
    bench.right_click(&lights);
    bench.click("column-reset");
    assert_eq!((kept(&folder), bench.categories()), (None, before));
    assert_eq!(bench.toasts(), ["Lights: as the folders"]);

    // It is offered for four seconds, and the keys do it after.
    bench.pass(2500);
    assert_eq!(bench.toasts().len(), 1);
    bench.pass(1600);
    bench.settle();
    assert!(bench.toasts().is_empty());
    assert_eq!(steps.len(), 4);
    while let Some(step) = steps.pop() {
        bench.press("ctrl-z");
        assert_eq!((kept(&folder), bench.categories()), step);
    }
    assert_eq!(kept(&folder), None);

    // What cannot be written is put back, and why is said.
    let file = folder.join(FILE);
    fs::write(&file, "# mine\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).unwrap();
    let lamps = bench.row("Lamps");
    bench.click("column-all");
    bench.lift(&model(&folder.join(files[0])));
    bench.drop_on(&lamps);
    let whole = all(&[("Chairs", 2), ("Lamps", 1)]);
    assert_eq!(bench.categories(), whole);
    let why = "The category was not changed | kassets.toml: the file cannot be written: ";
    assert_eq!(bench.toasts(), [format!("{why}it is read-only")]);
}

#[gpui_kit::test]
fn categories_are_changed_by_the_keyboard(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.cx.update(|window, _| window.activate_window());
    let folder = bench.folder("opened", &["chairs/a.glb", "lamps/b.glb", "lamps/c.glb"]);
    bench.open(&folder);
    // The column is one stop of Tab, before the search and the list.
    let stops = (0..8).take_while(|_| {
        let is_there = bench.is_in_column();
        if !is_there {
            bench.press("shift-tab");
        }
        !is_there
    });
    assert!(stops.count() < 8);
    // `Checks` is between `All` and them.
    bench.press("down");
    assert!(bench.sees("check-project"));
    bench.press("down");
    assert_eq!(bench.chosen_category().as_deref(), Some("Chairs"));
    bench.press("down");
    assert_eq!(bench.chosen_category().as_deref(), Some("Lamps"));
    assert_eq!(bench.names(), ["b", "c"]);
    bench.press("home");
    assert_eq!((bench.chosen_category(), bench.names().len()), (None, 3));
    // What is for the engine is the last one, under the categories.
    bench.press("end");
    bench.press("up");

    // Letters are for the name while it is typed.
    bench.press("f2");
    bench.write("cg");
    assert!(!bench.sees("category-menu"));
    bench.press("enter");
    assert_eq!(kept(&folder), rules(&[r#""lamps/" = "cg""#]));
    assert!(bench.is_in_column());
    bench.press("ctrl-z");

    bench.press("menu");
    assert!(bench.sees("column-rename") && !bench.sees("column-reset"));
    bench.press("escape");
    assert!(!bench.sees("column-rename") && bench.is_in_column());

    // The models of the list, without the mouse.
    bench.press("enter");
    assert!(bench.is_in_list());
    bench.press("ctrl-a");
    bench.press("c");
    assert!(bench.sees("category-menu"));
    bench.write("Chairs");
    bench.press("enter");
    let in_chairs = rules(&[r#""lamps/b.glb" = "Chairs""#, r#""lamps/c.glb" = "Chairs""#]);
    assert_eq!(kept(&folder), in_chairs);
    // The category that was looked at has no model left: every model is there.
    assert_eq!(bench.chosen_category(), None);
    assert_eq!(bench.names(), ["a", "b", "c"]);
}

#[gpui_kit::test]
fn a_category_is_asked_for_by_its_name(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let (say, folder) = bench.slow_folder();
    let names = ["chairs/a.glb", "lamps/b.glb"].map(Into::into);
    say.try_send(found(&folder, names)).unwrap();
    bench.settle();
    let choose = |bench: &mut Bench, name: Option<&str>| {
        let name = name.map(str::to_owned);
        let choose = |library: &mut Library, cx: &mut Context<Library>| {
            library.choose_category(name, cx);
        };
        bench.library.update(&mut bench.cx, choose);
        bench.settle();
    };
    // It waits for the categories.
    choose(&mut bench, Some("LAMPS"));
    assert_eq!(bench.names(), ["a", "b"]);
    drop(say);
    bench.settle();
    assert_eq!(bench.chosen_category().as_deref(), Some("Lamps"));
    assert_eq!(bench.names(), ["b"]);
    choose(&mut bench, None);
    assert_eq!(bench.names(), ["a", "b"]);
    // One that is gone.
    choose(&mut bench, Some("Beds"));
    assert_eq!((bench.chosen_category(), bench.names().len()), (None, 2));
}

#[gpui_kit::test]
fn files_without_a_shape_are_no_models(cx: &mut TestAppContext) {
    let cache = tempfile::tempdir().unwrap();
    let (mut bench, easel) = easel_bench(Some(cache.path()), cx);
    let folder = bench.folder("opened", &["chairs/a.glb", "moves/walk.glb", "moves/z.glb"]);
    bench.open(&folder);
    assert!(!bench.sees("column-animations"));
    easel.allow(usize::MAX);
    bench.wait_for_pictures("what walk is", |bench| {
        bench.read(|library| library.rows.counts().shapeless == 1)
    });
    assert!(bench.sees("column-animations"));
    assert_eq!(bench.names(), ["a", "z"]);
    assert_eq!(bench.categories(), all(&[("Chairs", 1), ("Moves", 1)]));
    bench.click("column-animations");
    assert_eq!(bench.names(), ["walk"]);
    bench.click("column-all");

    // It is no category.
    bench.lift(&model(&folder.join("chairs/a.glb")));
    bench.drop_on("column-animations");
    assert_eq!(kept(&folder), None);
}

#[gpui_kit::test]
fn a_model_that_comes_is_in_its_category_and_leaves_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["chairs/a.glb", "chairs/b.glb", "lamps/c.glb"]);
    let file = |name: &str| folder.join(name);
    bench.open(&folder);
    for name in ["beds/d.glb", "chairs/ab.glb"] {
        bench.changed(&came(&file(name)));
    }
    bench.settle();
    let more = all(&[("Beds", 1), ("Chairs", 3), ("Lamps", 1)]);
    assert_eq!(bench.categories(), more);
    assert_eq!(bench.names(), ["d", "a", "ab", "b", "c"]);
    assert_eq!(bench.read(|library| library.rows.counts().models), 5);
    assert_eq!(bench.chosen(), Some(file("chairs/a.glb")));

    // The category that is looked at stays the same while others come and go.
    let lamps = bench.row("Lamps");
    bench.click(&lamps);
    bench.changed(&came(&file("lamps/e.glb")));
    bench.changed(&left(&file("beds/d.glb")));
    bench.wait_for_the_absent();
    assert_eq!(bench.categories(), all(&[("Chairs", 3), ("Lamps", 2)]));
    assert_eq!(bench.chosen_category().as_deref(), Some("Lamps"));
    assert_eq!(bench.names(), ["c", "e"]);
    // Its last models leave, and it goes with them.
    for name in ["lamps/c.glb", "lamps/e.glb"] {
        bench.changed(&left(&file(name)));
    }
    bench.wait_for_the_absent();
    assert_eq!(bench.categories(), all(&[("Chairs", 3)]));
    assert_eq!(bench.chosen_category(), None);
    assert_eq!(bench.names(), ["a", "ab", "b"]);

    // The chosen one stays where it was, counted once, and is not carried.
    bench.changed(&came(&file("beds/d.glb")));
    bench.changed(&left(&file("chairs/a.glb")));
    bench.wait_for_the_absent();
    assert!(bench.sees("line-lost"));
    assert_eq!(bench.names(), ["d", "a", "ab", "b"]);
    assert_eq!(bench.categories(), all(&[("Beds", 1), ("Chairs", 3)]));
    let beds = bench.row("Beds");
    bench.lift(&model(&file("chairs/a.glb")));
    assert!(!bench.sees("column-new"));
    bench.drop_on(&beds);
    assert_eq!(kept(&folder), None);

    // It leaves once another is chosen, which is still the one that is changed.
    bench.click(&model(&file("chairs/b.glb")));
    assert_eq!(bench.names(), ["d", "ab", "b"]);
    assert_eq!(bench.categories(), all(&[("Beds", 1), ("Chairs", 2)]));
    bench.lift(&model(&file("chairs/b.glb")));
    bench.drop_on(&beds);
    assert_eq!(kept(&folder), rules(&[r#""chairs/b.glb" = "Beds""#]));
    assert_eq!(bench.categories(), all(&[("Beds", 2), ("Chairs", 1)]));
}

#[gpui_kit::test]
fn what_is_looked_at_stays_when_a_category_comes(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let names: Vec<_> = (0..60).map(|at| format!("lamps/m{at:02}.glb")).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let folder = bench.folder("opened", &names);
    bench.open(&folder);
    bench.read(|library| library.list.scroll_to(10.0 * ROW + 10.0));
    bench.cx.update(|window, _| window.refresh());
    bench.settle();
    // The one before it is under the name of the category.
    let first = model(&folder.join(names[10]));
    let top = bench.bounds(&first).top();
    let bed = folder.join("beds/a.glb");
    bench.changed(&came(&bed));
    bench.settle();
    assert_eq!(bench.read(|library| library.rows.groups().len()), 2);
    assert_eq!(bench.bounds(&first).top(), top);
    bench.changed(&left(&bed));
    bench.wait_for_the_absent();
    assert_eq!(bench.read(|library| library.rows.groups().len()), 1);
    assert_eq!(bench.bounds(&first).top(), top);
    // It leaves too: the next one takes its place.
    bench.changed(&left(&folder.join(names[10])));
    bench.wait_for_the_absent();
    let next = model(&folder.join(names[11]));
    assert_eq!(bench.bounds(&next).top(), top);
}
