//! What the models place, as their thumbnails read it: under their names, in the column, in the
//! search and in the panel. What makes the thumbnails is false: it reads what a script places from its
//! comments, and never runs it.

use std::sync::atomic::{AtomicUsize, Ordering};

use gpui_design_system::motion::{HOVER, TOOLTIP};
use kassets_core::facts::Size;
use kassets_core::made_of::{ModelKind, Placed};
use kassets_render::thumbnails::{Cache, HEIGHT, Made, Maker, Thumbnail, WIDTH};
use kassets_render::{Filter, Picture};

use super::again::{came, saved};
use super::scripts::{a_box, running};
use super::*;

const UNREADABLE: &str = "-- unreadable";

/// Reads `-- places <path or name> <times>` and `-- kind <word>` in a script, and counts the pictures it
/// makes. A script that says `-- unreadable` cannot be read.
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
        let kind = text.lines().find_map(|line| line.strip_prefix("-- kind "));
        let sources = Sources {
            placed: placed.collect(),
            kind: kind.and_then(ModelKind::of_word),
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

const TROLLEY: &str = "carts/trolley.kasset";
const WHEEL: &str = "parts/wheel.kasset";
const HUB: &str = "parts/hub.kasset";

/// A trolley of four wheels, a handle made in its own script, a pallet and a hub; each wheel has its
/// hub.
fn trolley() -> Vec<(&'static str, String)> {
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
fn opened(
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

fn id(folder: &Path, file: &str) -> String {
    format!("model-{}", folder.join(file).display())
}

impl Bench {
    /// Until what this model places is known.
    fn knows(&mut self, path: &Path) {
        let is_known = |bench: &Self| bench.read(|library| library.rows.placed_of(path).is_some());
        self.wait("what the model places", is_known);
        self.settle();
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

#[gpui_kit::test]
fn a_model_that_places_others_says_which_ones(cx: &mut TestAppContext) {
    let (mut bench, folder) = opened(&trolley(), None, cx);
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
    assert!(bench.sees(&sign));
    bench.hover(&sign);
    // The folder that the row does not say is under it.
    let said = "wheel \u{d7}4, handle, pallet, hub\ncarts";
    assert_eq!(bench.label(&format!("{sign}-tooltip")), said);
    // A model that places nothing has no sign.
    assert!(!bench.sees(&format!("{}-placed", id(&folder, HUB))));
}

#[gpui_kit::test]
fn the_assemblies_are_over_the_categories(cx: &mut TestAppContext) {
    let files = [(HUB, script(&[])), ("pallet.kasset", script(&[]))];
    let (mut bench, folder) = opened(&files, None, cx);
    // Only when there is one.
    assert!(!bench.sees("column-assemblies"));

    for (name, text) in trolley().into_iter().take(2) {
        let path = folder.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        bench.changed(&came(&path));
    }
    bench.settle();
    bench.knows(&folder.join(TROLLEY));
    bench.knows(&folder.join(WHEEL));
    assert!(bench.sees("column-assemblies"));
    assert_eq!(bench.read(|library| library.rows.counts().assemblies), 2);
    // Under all the models and the favourites, as the variants are.
    let all = bench.bounds("column-all");
    assert!(bench.bounds("column-assemblies").top() > all.top());

    bench.click("column-assemblies");
    let mut names = bench.names();
    names.sort();
    assert_eq!(names, ["trolley", "wheel"]);
    assert_eq!(bench.count(), "2");
}

#[gpui_kit::test]
fn the_list_shows_the_kind_that_is_said(cx: &mut TestAppContext) {
    // An assembly that places nothing with its own settings, and an asset that places two wheels.
    let files = [
        ("yard.kasset", format!("{}\n-- kind assembly", script(&[]))),
        (
            "crate.kasset",
            format!("{}\n-- kind asset", script(&["parts/wheel.kasset 2"])),
        ),
        (WHEEL, script(&[])),
    ];
    let (mut bench, folder) = opened(&files, None, cx);
    bench.knows(&folder.join("crate.kasset"));
    bench.knows(&folder.join(WHEEL));
    // What is placed is still said, from the reading.
    assert_eq!(bench.placed_line(&folder, "crate.kasset"), "wheel");

    assert!(bench.sees("column-assemblies"));
    assert_eq!(bench.read(|library| library.rows.counts().assemblies), 1);
    bench.click("column-assemblies");
    assert_eq!(bench.names(), ["yard"]);
}

#[gpui_kit::test]
fn a_search_finds_an_assembly_by_what_it_places(cx: &mut TestAppContext) {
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
