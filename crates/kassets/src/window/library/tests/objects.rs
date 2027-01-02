//! What the models place, as their thumbnails read it: the objects with their pieces folded under them,
//! what is said under the names, in the search and in the panel. What makes the thumbnails is false: it
//! reads what a script places from its comments, and never runs it.

use std::sync::atomic::{AtomicUsize, Ordering};

use gpui_design_system::motion::{HOVER, TOOLTIP};
use kassets_core::facts::Size;
use kassets_core::made_of::Placed;
use kassets_render::thumbnails::{Cache, HEIGHT, Made, Maker, Thumbnail, WIDTH};
use kassets_render::{Filter, Picture};

use super::again::{came, saved};
use super::back::kept;
use super::scripts::{a_box, running};
use super::*;
use crate::window::library::column::Entry;

const UNREADABLE: &str = "-- unreadable";

/// Reads `-- places <path or name> <times>` in a script, and counts the pictures it makes. A script that
/// says `-- unreadable` cannot be read.
struct Placer(Arc<AtomicUsize>);

impl Maker for Placer {
    fn make(&mut self, _: &Folder, path: &Path, _: Filter, _: &dyn Fn() -> bool) -> Made {
        self.0.fetch_add(1, Ordering::Relaxed);
        let text = fs::read_to_string(path).unwrap_or_default();
        if text.contains(UNREADABLE) {
            return Made::Failed("it cannot be read".into());
        }
        let lines = text
            .lines()
            .filter_map(|line| line.strip_prefix("-- places "));
        let placed = lines.filter_map(|said| {
            let (what, times) = said.rsplit_once(' ')?;
            let path = what.ends_with(".kasset").then(|| PathBuf::from(what));
            let name = match &path {
                Some(path) => path.file_stem()?.to_string_lossy().into_owned(),
                None => what.to_owned(),
            };
            let times = times.parse().ok()?;
            Some(Placed { path, name, times })
        });
        let sources = Sources {
            placed: placed.collect(),
            ..Sources::default()
        };
        let picture = Picture {
            width: WIDTH,
            height: HEIGHT,
            rgba: vec![128; (WIDTH * HEIGHT * 4) as usize],
        };
        let size = Size {
            width: 1.0,
            depth: 1.0,
            height: 1.0,
        };
        Made::Right(Thumbnail::Picture(Arc::new(picture)), Some(size), sources)
    }
}

/// A script that gives a box, and says what it places.
fn script(places: &[&str]) -> String {
    let mut text = a_box("1");
    for one in places {
        text.push_str("\n-- places ");
        text.push_str(one);
    }
    text
}

pub(super) const TROLLEY: &str = "carts/trolley.kasset";
const WHEEL: &str = "parts/wheel.kasset";
const HUB: &str = "parts/hub.kasset";

/// A trolley of four wheels, a handle made in its own script, a pallet and a hub; each wheel has its
/// hub.
pub(super) fn trolley() -> Vec<(&'static str, String)> {
    let trolley = [
        "parts/wheel.kasset 4",
        "handle 1",
        "pallet.kasset 1",
        "parts/hub.kasset 1",
    ];
    vec![
        (TROLLEY, script(&trolley)),
        (WHEEL, script(&["parts/hub.kasset 1"])),
        (HUB, script(&[])),
        ("pallet.kasset", script(&[])),
    ]
}

/// A bench whose pictures are made by a [`Placer`], and kept in `cache` when there is one. The scripts
/// are not trusted: none runs.
fn placing(
    home: TempDir,
    cache: Option<&Path>,
    cx: &mut TestAppContext,
) -> (Bench, Arc<AtomicUsize>) {
    let loader = running(&home);
    let made = Arc::new(AtomicUsize::new(0));
    let cache = cache.map(|path| Cache::new(path.to_owned(), 1 << 30, SystemTime::now));
    let placer = Placer(made.clone());
    let thumbnails = Thumbnails::with_maker(cache, 96 << 20, placer, || {}).unwrap();
    let mut bench = bench_at(home, loader, Some(thumbnails), cx);
    bench.calm(true);
    (bench, made)
}

/// The folder of these scripts, opened, once what each one places is known, but for those that cannot be
/// read.
pub(super) fn opened(
    files: &[(&str, String)],
    cache: Option<&Path>,
    cx: &mut TestAppContext,
) -> (Bench, PathBuf) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let (mut bench, _) = placing(tempfile::tempdir().unwrap(), cache, cx);
    let folder = bench.folder("opened", &[]);
    for (name, text) in files {
        let file = folder.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let folder = fs::canonicalize(folder).unwrap();
    bench.open(&folder);
    for (name, _) in files.iter().filter(|(_, text)| !text.contains(UNREADABLE)) {
        bench.knows(&folder.join(name));
    }
    (bench, folder)
}

pub(super) fn id(folder: &Path, file: &str) -> String {
    format!("model-{}", folder.join(file).display())
}

impl Bench {
    /// Until what this model places is known.
    fn knows(&mut self, path: &Path) {
        let is_known = |bench: &Self| bench.read(|library| library.rows.placed_of(path).is_some());
        self.wait("what the model places", is_known);
        self.settle();
    }

    /// The rows of the list: an object, then `- wheel` for each of the pieces that are unfolded under it.
    fn rows_said(&self) -> Vec<String> {
        self.read(|library| {
            let lines = library.rows.lines();
            let said = lines.iter().map(|line| {
                let name = &library.rows.of_number(line.at.number).unwrap().name;
                match line.at.under {
                    Some(_) => format!("- {name}"),
                    None => name.to_string(),
                }
            });
            said.collect()
        })
    }

    fn entry(&self) -> Entry {
        self.read(Library::column_entry)
    }

    /// The name of the model the keys are on.
    fn on(&self) -> String {
        self.read(|library| library.rows.chosen_row().unwrap().name.to_string())
    }

    /// The line under the name of a model, as a screen reader has it. Empty without one.
    fn placed_line(&mut self, folder: &Path, file: &str) -> String {
        let line = format!("{}-placed-names", id(folder, file));
        match self.sees(&line) {
            true => self.label(&line),
            false => String::new(),
        }
    }

    fn hover(&mut self, id: &str) {
        let hovered = SharedString::from(id.to_owned());
        self.cx.update(|window, cx| window.hover(hovered, cx));
        self.pass((TOOLTIP + HOVER * 2).as_millis() as u64);
        self.settle();
    }
}

/// The row of a piece under an object.
fn id_under(folder: &Path, object: &str, piece: &str) -> String {
    let object = folder.join(object);
    format!("{}-in-{}", id(folder, piece), object.display())
}

const UNFOLDED: [&str; 4] = ["trolley", "- wheel", "- pallet", "- hub"];

#[gpui_kit::test]
fn the_objects_are_first_and_folded_the_first_time(cx: &mut TestAppContext) {
    let (mut bench, folder) = opened(&trolley(), None, cx);
    assert_eq!(bench.entry(), Entry::Objects);
    // The hub was the first of the list as long as nothing was read.
    assert_eq!(bench.rows_said(), ["trolley"]);
    assert_eq!((bench.on(), bench.count()), ("trolley".into(), "1".into()));
    let objects = bench.bounds("column-objects");
    assert!(objects.top() < bench.bounds("column-all").top());

    // The chevron of the object, which is not a click on it.
    bench.click(&format!("{}-fold", id(&folder, TROLLEY)));
    assert_eq!(bench.rows_said(), UNFOLDED);
    assert_eq!(bench.count(), "1");
    let row = bench.bounds(&id(&folder, TROLLEY));
    let piece = bench.bounds(&id_under(&folder, TROLLEY, WHEEL));
    assert!((piece.top() - row.bottom()).abs() < px(1.0));
    // A screen reader has how many times it is placed, and where else it is.
    let said = format!("tree-{}", id_under(&folder, TROLLEY, WHEEL));
    assert_eq!(bench.label(&said), "wheel, 4 times, places hub");
    let said = format!("tree-{}", id_under(&folder, TROLLEY, HUB));
    assert_eq!(bench.label(&said), "hub, also in wheel");

    // Every model is still there, flat, by category.
    bench.click("column-all");
    assert_eq!(bench.rows_said(), ["trolley", "pallet", "hub", "wheel"]);
}

#[gpui_kit::test]
fn a_piece_of_two_objects_is_one_model_in_both(cx: &mut TestAppContext) {
    let leg = "parts/leg.kasset";
    let files = [
        ("stool.kasset", script(&["parts/leg.kasset 3"])),
        ("table.kasset", script(&["parts/leg.kasset 4"])),
        (leg, script(&[])),
    ];
    let (mut bench, folder) = opened(&files, None, cx);
    for object in ["stool.kasset", "table.kasset"] {
        bench.click(&format!("{}-fold", id(&folder, object)));
    }
    assert_eq!(bench.rows_said(), ["stool", "- leg", "table", "- leg"]);
    for (object, index) in [("stool.kasset", 1), ("table.kasset", 3)] {
        bench.click(&id_under(&folder, object, leg));
        bench.read(|library| {
            let rows = &library.rows;
            assert_eq!((rows.chosen_index(), rows.count_chosen()), (Some(index), 1));
            assert!(
                [1, 3]
                    .iter()
                    .all(|at| rows.is_chosen(rows.get(*at).unwrap()))
            );
        });
        // Its tab, which is the same one from both.
        bench.press("enter");
        assert_eq!(bench.tabs(), (vec!["leg".to_owned()], 1));
        bench.press("ctrl-pageup");
        assert_eq!(bench.tabs().1, 0);
    }
}

#[gpui_kit::test]
fn a_piece_that_is_found_says_its_object(cx: &mut TestAppContext) {
    let (mut bench, folder) = opened(&trolley(), None, cx);
    bench.press("ctrl-f");
    bench.write("hub");
    // It is found from the objects, in a row of its own, then those that place it.
    let mut found = bench.rows_said();
    found[1..].sort();
    assert_eq!(found, ["hub", "trolley", "wheel"]);
    let said = bench.label(&id(&folder, HUB));
    assert_eq!(said, "hub, in trolley · wheel");
    // One that is there for what it places says that.
    assert_eq!(bench.placed_line(&folder, WHEEL), "hub");

    // Once it is chosen, its object unfolds when the search is emptied.
    bench.click(&id(&folder, HUB));
    bench.press("escape");
    assert_eq!(bench.rows_said(), UNFOLDED);
    assert_eq!(bench.on(), "hub");
}

#[gpui_kit::test]
fn a_model_that_is_not_read_yet_is_in_the_list(cx: &mut TestAppContext) {
    let files = [
        (TROLLEY, script(&["parts/wheel.kasset 4"])),
        (WHEEL, format!("{}\n{UNREADABLE}", a_box("1"))),
    ];
    let (mut bench, folder) = opened(&files, None, cx);
    assert_eq!(bench.rows_said(), ["trolley", "wheel"]);
    let said = "1 model not read yet: in the list until it is";
    assert_eq!(bench.label("awaited"), said);

    let wheel = folder.join(WHEEL);
    fs::write(&wheel, script(&[])).unwrap();
    bench.changed(&saved(&wheel));
    bench.knows(&wheel);
    assert_eq!(bench.rows_said(), ["trolley"]);
    assert!(!bench.sees("awaited"));
}

#[gpui_kit::test]
fn a_grid_unfolds_an_object_in_a_band(cx: &mut TestAppContext) {
    let (mut bench, folder) = opened(&trolley(), None, cx);
    bench.press("g");
    assert!(bench.read(|library| library.widths.is_grid()));
    let tile = id(&folder, TROLLEY);
    assert!(bench.sees(&format!("{tile}-fold")));
    assert!(!bench.sees("models-band-0"));

    bench.press("space");
    assert_eq!(bench.rows_said(), UNFOLDED);
    let (tile, band) = (bench.bounds(&tile), bench.bounds("models-band-0"));
    assert!(band.top() >= tile.bottom());
    for piece in [WHEEL, HUB] {
        let piece = bench.bounds(&id_under(&folder, TROLLEY, piece));
        assert!(piece.top() > band.top() && piece.bottom() < band.bottom());
        assert!(piece.size.width < tile.size.width);
    }

    // The keys go into it, and fold it from there.
    bench.press("down");
    assert_ne!(bench.on(), "trolley");
    bench.press("space");
    assert_eq!(
        (bench.rows_said(), bench.on()),
        (vec!["trolley".into()], "trolley".into())
    );
    assert!(!bench.sees("models-band-0"));
}

#[gpui_kit::test]
fn the_keys_unfold_and_fold(cx: &mut TestAppContext) {
    let (mut bench, _) = opened(&trolley(), None, cx);
    bench.press("right");
    assert_eq!((bench.rows_said().len(), bench.on()), (4, "trolley".into()));
    bench.press("right");
    assert_eq!(bench.on(), "wheel");
    bench.press("down");
    assert_eq!(bench.on(), "pallet");
    bench.press("end");
    assert_eq!(bench.on(), "hub");
    bench.press("left");
    assert_eq!((bench.rows_said().len(), bench.on()), (4, "trolley".into()));
    bench.press("left");
    assert_eq!(bench.rows_said(), ["trolley"]);

    bench.press("space");
    assert_eq!(bench.rows_said(), UNFOLDED);
    bench.press("down");
    // From a piece, which goes with the others.
    bench.press("space");
    assert_eq!(
        (bench.rows_said(), bench.on()),
        (vec!["trolley".into()], "trolley".into())
    );

    bench.press("right");
    bench.press("right");
    bench.press("enter");
    assert_eq!(bench.tabs(), (vec!["wheel".to_owned()], 1));
}

#[gpui_kit::test]
fn what_is_unfolded_is_there_again_the_next_time(cx: &mut TestAppContext) {
    let cache = tempfile::tempdir().unwrap();
    let (mut bench, folder) = opened(&trolley(), Some(cache.path()), cx);
    bench.press("right");
    bench.press("right");
    let home = bench.close();
    let left = kept(&home, &folder).unwrap();
    assert_eq!(left.entry.as_deref(), Some("objects"));
    assert_eq!(left.unfolded, [PathBuf::from(TROLLEY)].into());

    let (mut bench, _) = placing(home, Some(cache.path()), cx);
    bench.open(&folder);
    bench.knows(&folder.join(TROLLEY));
    bench.knows(&folder.join(WHEEL));
    assert_eq!(
        (bench.rows_said(), bench.on()),
        (UNFOLDED.map(String::from).into(), "wheel".into())
    );

    // So is another entry.
    bench.click("column-all");
    let home = bench.close();
    let (mut bench, _) = placing(home, Some(cache.path()), cx);
    bench.open(&folder);
    bench.knows(&folder.join(TROLLEY));
    assert_eq!(bench.entry(), Entry::All);
    // Nothing of it is in the project.
    assert!(!folder.join("kassets.toml").exists());
}

#[gpui_kit::test]
fn without_an_assembly_there_is_no_objects(cx: &mut TestAppContext) {
    let files = [(HUB, script(&[])), ("pallet.kasset", script(&["handle 1"]))];
    let (mut bench, folder) = opened(&files, None, cx);
    assert!(!bench.sees("column-objects"));
    assert_eq!(bench.entry(), Entry::All);
    assert_eq!(bench.names(), ["pallet", "hub"]);
    // Nobody chose it: the objects are still for the first time there are some.
    assert_eq!(bench.read(Library::entry_word), None);

    let wheel = folder.join(WHEEL);
    fs::write(&wheel, script(&["parts/hub.kasset 1"])).unwrap();
    bench.changed(&came(&wheel));
    bench.knows(&wheel);
    // It comes, and the list stays what it was.
    assert!(bench.sees("column-objects"));
    assert_eq!(bench.entry(), Entry::All);
    bench.click("column-objects");
    assert_eq!(bench.rows_said(), ["pallet", "wheel"]);
}

#[gpui_kit::test]
fn a_model_that_places_others_says_which_ones(cx: &mut TestAppContext) {
    let (mut bench, folder) = opened(&trolley(), None, cx);
    bench.click("column-all");
    let row = id(&folder, TROLLEY);
    assert_eq!(bench.placed_line(&folder, TROLLEY), "wheel · handle · +2");
    // It takes the place of the folder.
    assert!(!bench.sees(&format!("{row}-folder")));
    // A model that places nothing says its folder, and nothing more.
    assert_eq!(bench.placed_line(&folder, HUB), "");
    assert!(bench.sees(&format!("{}-folder", id(&folder, HUB))));
    assert_eq!(bench.placed_line(&folder, WHEEL), "hub");

    // The tile says the same.
    bench.press("g");
    assert!(bench.read(|library| library.widths.is_grid()));
    assert_eq!(bench.placed_line(&folder, TROLLEY), "wheel · handle · +2");
    bench.press("g");

    // With another model of the same name, the folder stays, and the line goes after it.
    let other = folder.join("old/trolley.kasset");
    fs::create_dir_all(other.parent().unwrap()).unwrap();
    fs::write(&other, script(&[])).unwrap();
    bench.changed(&came(&other));
    bench.knows(&other);
    assert_eq!(bench.label(&format!("{row}-folder")), "carts");
    assert_eq!(bench.placed_line(&folder, TROLLEY), "wheel · handle · +2");
}

#[gpui_kit::test]
fn the_tooltip_says_how_many_of_each(cx: &mut TestAppContext) {
    let (mut bench, folder) = opened(&trolley(), None, cx);
    let sign = format!("{}-placed", id(&folder, TROLLEY));
    // Among the objects, what unfolds one is there instead.
    assert!(!bench.sees(&sign));
    bench.click("column-all");
    assert!(bench.sees(&sign));
    bench.hover(&sign);
    // The folder that the row does not say is under it.
    let said = "wheel \u{d7}4, handle, pallet, hub\ncarts";
    assert_eq!(bench.label(&format!("{sign}-tooltip")), said);
    // A model that places nothing has no sign.
    assert!(!bench.sees(&format!("{}-placed", id(&folder, HUB))));
}

#[gpui_kit::test]
fn a_search_finds_a_model_by_what_it_places(cx: &mut TestAppContext) {
    let (mut bench, folder) = opened(&trolley(), None, cx);
    bench.wait("the wheel", |bench| {
        bench.read(|library| library.rows.placed_of(&folder.join(WHEEL)).is_some())
    });
    bench.press("ctrl-f");
    bench.write("wheel");
    // Those found by their names first.
    assert_eq!(bench.names(), ["wheel", "trolley"]);
    for _ in 0.."wheel".len() {
        bench.press("backspace");
    }
    // A model made in the script that places it is found by its name.
    bench.write("handle");
    assert_eq!(bench.names(), ["trolley"]);
}

#[gpui_kit::test]
fn no_script_runs_for_the_list(cx: &mut TestAppContext) {
    let cache = tempfile::tempdir().unwrap();
    let (bench, folder) = opened(&trolley(), Some(cache.path()), cx);
    let home = bench.close();

    // Another start: what was kept is enough, and no picture is made again.
    let (mut bench, made) = placing(home, Some(cache.path()), cx);
    bench.open(&folder);
    bench.knows(&folder.join(TROLLEY));
    assert_eq!(bench.placed_line(&folder, TROLLEY), "wheel · handle · +2");
    assert_eq!(made.load(Ordering::Relaxed), 0);
    // Nothing was run: the project is not trusted.
    bench.wait("the question", Bench::is_asked_to_run);
}

#[gpui_kit::test]
fn the_line_goes_when_the_script_places_nothing_any_more(cx: &mut TestAppContext) {
    let (mut bench, folder) = opened(&trolley(), None, cx);
    let row = id(&folder, TROLLEY);
    assert_eq!(bench.placed_line(&folder, TROLLEY), "wheel · handle · +2");

    let path = folder.join(TROLLEY);
    fs::write(&path, script(&[])).unwrap();
    bench.changed(&saved(&path));
    let is_empty = |bench: &Bench| {
        let placed = bench.read(|library| library.rows.placed_of(&path).cloned());
        placed.is_some_and(|placed| placed.placed.is_empty())
    };
    bench.wait("the script read again", is_empty);
    bench.settle();
    assert_eq!(bench.placed_line(&folder, TROLLEY), "");
    assert!(!bench.sees(&format!("{row}-placed")));
    assert_eq!(bench.label(&format!("{row}-folder")), "carts");
}

#[gpui_kit::test]
fn an_open_model_says_what_uses_it(cx: &mut TestAppContext) {
    let mut files = trolley();
    files.push(("cart.kasset", format!("{}\n{UNREADABLE}", a_box("1"))));
    let (mut bench, folder) = opened(&files, None, cx);
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    bench.click("run-scripts");
    bench.resize(1500.0, 1200.0);

    bench.click("column-all");
    bench.click(&id(&folder, WHEEL));
    bench.wait("the wheel", |bench| {
        bench.shown().as_deref() == Some("wheel")
    });
    bench.settle();
    // In its tab, chosen whole: the panel says its numbers, and what it is made of.
    bench.press("enter");
    bench.click_row(0);
    assert!(bench.sees("used-by"), "nothing says what uses the wheel");
    assert_eq!(bench.label("used-by-0"), "Open trolley");
    assert!(!bench.sees("used-by-1"));
    // The cart could not be read: it may use it too.
    assert_eq!(bench.label("used-by-unknown"), "1 model is not read yet");

    // Each one opens.
    bench.click("used-by-0");
    bench.wait("the trolley", |bench| {
        bench.shown().as_deref() == Some("trolley")
    });
    assert!(bench.tabs().0.contains(&"trolley".to_owned()));
}

#[gpui_kit::test]
fn objects_are_counted_once_they_are_read(cx: &mut TestAppContext) {
    let files = [
        (TROLLEY, script(&["parts/wheel.kasset 4"])),
        (WHEEL, format!("{}\n{UNREADABLE}", a_box("1"))),
    ];
    let (mut bench, folder) = opened(&files, None, cx);
    let said = |bench: &Bench| {
        let counts = |library: &Library| library.rows.counts().objects;
        bench.read(|library| {
            library
                .count_said(Entry::Objects, counts(library))
                .to_string()
        })
    };
    // The wheel is among the objects as long as nobody knows that the trolley places it: a number
    // would fall then.
    assert_eq!(bench.rows_said(), ["trolley", "wheel"]);
    assert_eq!(said(&bench), "");

    let wheel = folder.join(WHEEL);
    fs::write(&wheel, script(&[])).unwrap();
    bench.changed(&saved(&wheel));
    bench.knows(&wheel);
    assert_eq!(bench.rows_said(), ["trolley"]);
    assert_eq!(said(&bench), "1");
}

#[gpui_kit::test]
fn a_model_to_put_down_has_its_picture(cx: &mut TestAppContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let (mut bench, _) = placing(tempfile::tempdir().unwrap(), None, cx);
    let folder = bench.folder("opened", &[]);
    // More scripts than the list has in sight: the last ones never were there.
    fs::write(folder.join("a_yard.kasset"), a_box("1")).unwrap();
    for rank in 0..40 {
        fs::write(folder.join(format!("crate_{rank:02}.kasset")), a_box("1")).unwrap();
    }
    let folder = fs::canonicalize(folder).unwrap();
    bench.open(&folder);
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    bench.click("run-scripts");
    bench.wait("the model", |bench| {
        bench.shown().as_deref() == Some("a_yard")
    });
    bench.press("enter");
    bench.rests();
    super::by_hand::enters(&mut bench);
    let last = folder.join("crate_39.kasset");
    let pictures = |library: &Library| library.pictures.as_ref().unwrap().there(&last).is_some();
    assert!(!bench.read(pictures), "it was in sight in the list");

    bench.click("put-down-open");
    let offered = super::by_hand::of_view(&bench, ModelView::offered_pictures);
    assert!(
        offered.iter().any(|(file, _)| &**file == "crate_39.kasset"),
        "{offered:?}"
    );
    bench.wait_for_pictures("the pictures of the list", |bench| {
        let offered = super::by_hand::of_view(bench, ModelView::offered_pictures);
        offered.iter().all(|(_, has)| *has)
    });
}
