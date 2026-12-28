//! The size of a folder, or of several models at once, in the row of the bar: what `kassets.toml` says
//! then, what is seen before it is written, and the list of those that are corrected.

use kassets_core::facts::Size;
use kassets_core::project::FILE;
use kassets_render::thumbnails::{Cache, HEIGHT, Made, Maker, Thumbnail, WIDTH};
use kassets_render::{Filter, Picture};

use super::column::model;
use super::line::kept;
use super::sizing::write_box;
use super::*;

/// The width, the height and the depth of each model. Those of `kit/` are a hundred times too small,
/// and none of them reaches a centimetre.
const PACK: [(&str, [f32; 3]); 4] = [
    ("kit/box.gltf", [0.008, 0.006, 0.007]),
    ("kit/seats/chair.gltf", [0.0045, 0.009, 0.005]),
    ("kit/seats/stool.gltf", [0.0045, 0.0075, 0.004]),
    ("table.gltf", [1.6, 0.74, 0.8]),
];
const BOX: &str = "kit/box.gltf";
const CHAIR: &str = "kit/seats/chair.gltf";
const STOOL: &str = "kit/seats/stool.gltf";

/// Gives grey pictures, and the size of each model of [`PACK`] as its file says it.
struct Gauge;

impl Maker for Gauge {
    fn make(&mut self, _: &Folder, path: &Path, _: Filter, _: &dyn Fn() -> bool) -> Made {
        let mut pack = PACK.iter();
        let found = pack.find(|(file, _)| path.ends_with(file));
        let size = found.map(|(_, sides)| {
            let [width, height, depth] = sides.map(|side| (f64::from(side) * 1e6).round() / 1e6);
            Size {
                width,
                depth,
                height,
            }
        });
        let picture = Picture {
            width: WIDTH,
            height: HEIGHT,
            rgba: vec![128; (WIDTH * HEIGHT * 4) as usize],
        };
        let picture = Thumbnail::Picture(Arc::new(picture));
        Made::Right(picture, size, Sources::default())
    }
}

/// A window on these models, once the size of each one is known. The first one is in the picture, and
/// nothing is said of its sizes. `rules` is what the project says before.
fn pack(rules: Option<&str>, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let loader = Loader::new(Limits::default(), 1 << 30, || {}).unwrap();
    let pictures = tempfile::tempdir().unwrap();
    let cache = Cache::new(pictures.path().to_owned(), 1 << 30, SystemTime::now);
    let thumbnails = Thumbnails::with_maker(Some(cache), 96 << 20, Gauge, || {}).unwrap();
    let mut bench = bench_of(loader, Some(thumbnails), cx);
    bench.calm(true);
    // The three lines are long enough to be read, and nothing is over them.
    bench.cx.simulate_resize(size(px(1600.0), px(1000.0)));
    bench.library.update(&mut bench.cx, |library, cx| {
        library
            .view
            .update(cx, |view, cx| view.turn_panel(false, cx));
    });
    let folder = bench.folder("opened", &[]);
    let folder = fs::canonicalize(folder).unwrap();
    for (file, sides) in PACK {
        write_box(&folder.join(file), sides);
    }
    if let Some(rules) = rules {
        fs::write(folder.join(FILE), rules).unwrap();
    }
    bench.open(&folder);
    let files = PACK.map(|(file, _)| folder.join(file));
    bench.wait("the models", |bench| {
        let are_there = |library: &Library| {
            let pictures = library.pictures.as_ref().unwrap();
            files.iter().all(|file| pictures.there(file).is_some())
        };
        bench.shown().as_deref() == Some("box") && bench.read(are_there)
    });
    bench.settle();
    assert_eq!(bench.names(), ["box", "table", "chair", "stool"]);
    (bench, folder)
}

impl Bench {
    /// So many times what its file says, the size that the model is seen in.
    fn factor(&self) -> Option<f64> {
        self.library
            .read_with(&self.cx, |library, cx| library.view.read(cx).pose.factor)
    }

    /// Another model is chosen with the mouse, and is there.
    pub(super) fn goes_to(&mut self, folder: &Path, file: &str) {
        self.click(&model(&folder.join(file)));
        let name = Path::new(file).file_stem().unwrap().to_str();
        self.wait(file, |bench| bench.shown().as_deref() == name);
        self.settle();
    }

    /// Chooses the chair and the stool, which are then in the row.
    fn sizes_two(&mut self, folder: &Path) {
        self.goes_to(folder, CHAIR);
        self.click_with(&folder.join(STOOL), Modifiers::control());
        self.wait("the stool", |bench| {
            bench.shown().as_deref() == Some("stool")
        });
        self.settle();
        self.press("shift-s");
        assert!(self.sees("size-row") && self.is_typed());
    }
}

#[gpui_kit::test]
fn several_models_are_corrected_at_once(cx: &mut TestAppContext) {
    let (mut bench, folder) = pack(None, cx);
    bench.sizes_two(&folder);
    let about = "2 models: 2 models, a line for each";
    assert_eq!(bench.label("size-row-about"), about);
    assert_eq!(bench.label("size-row-file"), "0.8 cm – 0.9 cm");

    // What is typed is seen at once, and written by Enter alone.
    bench.write("100");
    assert_eq!(bench.label("size-row-gives"), "75 cm – 90 cm");
    assert_eq!(bench.label("size-correct"), "Correct 2");
    bench.reads(["45 cm", "40 cm", "75 cm"]);
    assert_eq!(kept(&folder), None);
    let before = bench.reading();
    bench.press("enter");
    bench.wait_for_another(before);
    let lines = |stool: &str| {
        let text = format!("[scale]\n\"{CHAIR}\" = 100\n\"{STOOL}\" = {stool}\n");
        Some(text)
    };
    assert_eq!(kept(&folder), lines("100"));
    assert!(!bench.sees("size-row"));
    bench.reads(["45 cm", "40 cm", "75 cm"]);
    bench.has_said("2 models are ×100 their files | Written in kassets.toml");
    // One step for all of them.
    let before = bench.reading();
    bench.press("ctrl-z");
    bench.wait_for_another(before);
    assert_eq!(kept(&folder), None);
    bench.has_said("The sizes are as they were | Written in kassets.toml");

    // The same length for each is another factor for each.
    bench.press("shift-s");
    bench.write("90 cm");
    assert_eq!(bench.label("size-row-gives"), "×100 – ×120");
    bench.reads(["54 cm", "48 cm", "90 cm"]);
    let before = bench.reading();
    bench.press("enter");
    bench.wait_for_another(before);
    assert_eq!(kept(&folder), lines("120"));
    bench.has_said("2 models are 90 cm high | Written in kassets.toml");

    // What something else has changed since stays, and the rest is taken back.
    bench.project_says(&folder, &lines("80").unwrap());
    bench.settle();
    bench.press("ctrl-z");
    assert_eq!(kept(&folder), Some(format!("[scale]\n\"{STOOL}\" = 80\n")));
}

#[gpui_kit::test]
fn a_folder_is_proposed_from_the_notice(cx: &mut TestAppContext) {
    let (mut bench, folder) = pack(None, cx);
    assert_eq!(bench.label("size-strange"), "0.8 cm wide");
    bench.click("size-strange-correct");
    // The highest folder where no model has an ordinary size, tried at once.
    let about = "kit/: 3 models, and those added later";
    assert_eq!(bench.label("size-row-about"), about);
    assert_eq!(bench.label("size-row-gives"), "75 cm – 90 cm");
    bench.reads(["80 cm", "70 cm", "60 cm"]);
    assert!(!bench.sees("size-strange"));
    assert_eq!(kept(&folder), None);

    // The others are seen in their new size before anything is written.
    bench.goes_to(&folder, CHAIR);
    bench.reads(["45 cm", "50 cm", "90 cm"]);
    bench.goes_to(&folder, "table.gltf");
    bench.reads(["1.6 m", "80 cm", "74 cm"]);
    assert_eq!(kept(&folder), None);
    bench.goes_to(&folder, STOOL);
    let before = bench.reading();
    bench.click("size-correct");
    bench.wait_for_another(before);
    assert_eq!(kept(&folder).as_deref(), Some("[scale]\n\"kit/\" = 100\n"));
    bench.has_said("3 models of kit/ are ×100 their files | Written in kassets.toml");
    assert_eq!(bench.label("size-pill"), "Size corrected ×100, by kit/");

    // From what is over the picture, the row is for what corrects it.
    bench.click("size-pill");
    bench.click("size-of");
    assert_eq!(bench.label("size-row-about"), about);
}

#[gpui_kit::test]
fn a_length_is_refused_for_a_folder(cx: &mut TestAppContext) {
    let (mut bench, folder) = pack(None, cx);
    bench.press("shift-s");
    bench.reads(["80 cm", "70 cm", "60 cm"]);
    bench.press("ctrl-a");
    bench.write("90 cm");
    let why = "A folder has no length: type how many times.";
    assert_eq!(bench.label("size-row-refused"), why);
    // The model has the size of its file again.
    assert_eq!(bench.factor(), Some(1.0));
    bench.press("enter");
    assert!(bench.sees("size-row") && bench.is_typed());
    assert_eq!(kept(&folder), None);

    // The same text makes sense for the model alone.
    bench.press("up");
    assert!(!bench.sees("size-row-refused"));
    let about = "This model: 1 model, with a line of its own";
    assert_eq!(bench.label("size-row-about"), about);
    bench.reads(["1.2 m", "1.05 m", "90 cm"]);
    let before = bench.reading();
    bench.press("enter");
    bench.wait_for_another(before);
    let line = format!("[scale]\n\"{BOX}\" = 150\n");
    assert_eq!(kept(&folder), Some(line));
}

#[gpui_kit::test]
fn a_model_with_its_own_line_is_not_counted(cx: &mut TestAppContext) {
    let own = format!("[scale]\n\"{STOOL}\" = 120\n");
    let (mut bench, folder) = pack(Some(&own), cx);
    bench.press("shift-s");
    let about = "kit/: 2 models, and those added later · 1 keeps its own size";
    assert_eq!(bench.label("size-row-about"), about);
    assert_eq!(bench.label("size-correct"), "Correct 2");
    // It keeps its size while the folder is tried, and after.
    bench.goes_to(&folder, STOOL);
    bench.reads(["54 cm", "48 cm", "90 cm"]);
    bench.goes_to(&folder, CHAIR);
    let before = bench.reading();
    // From the list, where the models are walked through.
    bench.press("enter");
    bench.wait_for_another(before);
    assert_eq!(bench.tabs().0, Vec::<String>::new());
    let both = format!("[scale]\n\"kit/\" = 100\n\"{STOOL}\" = 120\n");
    assert_eq!(kept(&folder), Some(both));
    bench.goes_to(&folder, STOOL);
    assert_eq!(bench.label("size-pill"), "Size corrected ×120");
}

#[gpui_kit::test]
fn giving_up_restores_the_size_and_the_view(cx: &mut TestAppContext) {
    let (mut bench, folder) = pack(None, cx);
    for key in ["right", "+"] {
        bench.press(key);
    }
    let looks = bench.looks();
    let is_as_before = |bench: &mut Bench| {
        assert!(!bench.sees("size-row") && bench.numbers().is_empty());
        assert_eq!(bench.looks(), looks);
        assert_eq!(bench.named(), None);
        assert_eq!(kept(&folder), None);
    };
    // Its sizes come with the row, and go with it.
    bench.press("shift-s");
    bench.reads(["80 cm", "70 cm", "60 cm"]);
    assert_ne!(bench.looks(), looks);
    bench.press("escape");
    is_as_before(&mut bench);

    // The model that was chosen comes back too, from another one of the folder.
    bench.press("shift-s");
    bench.goes_to(&folder, CHAIR);
    bench.press("4");
    bench.press("escape");
    bench.wait("the box", |bench| bench.shown().as_deref() == Some("box"));
    bench.settle();
    assert_eq!(bench.chosen(), Some(folder.join(BOX)));
    is_as_before(&mut bench);
    assert_eq!(bench.label("size-strange"), "0.8 cm wide");
}

#[gpui_kit::test]
fn the_corrected_models_are_listed(cx: &mut TestAppContext) {
    let (mut bench, folder) = pack(None, cx);
    assert!(!bench.sees("column-corrected"));
    let rules = "[scale]\n\"kit/\" = 100\n\"kit/seats/chair.gltf\" = 1\n\"table.gltf\" = 0.5\n";
    bench.project_says(&folder, rules);
    bench.settle();
    // Together by what corrects them. One that is as its file is not there.
    bench.click("column-corrected");
    assert_eq!(bench.names(), ["box", "stool", "table"]);
    let groups = bench.read(|library| library.rows.groups().to_vec());
    assert_eq!(groups, [(0, 2), (1, 1)]);
    assert_eq!(bench.count(), "3");

    // Without anything to say, it goes away.
    bench.project_says(&folder, "");
    bench.settle();
    assert!(!bench.sees("column-corrected"));
    assert_eq!(bench.names(), ["box", "table", "chair", "stool"]);
}

#[gpui_kit::test]
fn a_category_that_is_a_folder_takes_its_line(cx: &mut TestAppContext) {
    let rules = format!("[categories]\n\"{BOX}\" = \"Loose\"\n\"table.gltf\" = \"Loose\"\n");
    let (mut bench, folder) = pack(None, cx);
    let seats = bench.row("Seats");
    bench.right_click(&seats);
    bench.click("column-size");
    let about = "seats/: 2 models, and those added later";
    assert_eq!(bench.label("size-row-about"), about);
    bench.press("escape");

    // Models of several folders have a line each.
    fs::write(folder.join(FILE), rules).unwrap();
    bench.rules_change();
    let loose = bench.row("Loose");
    bench.right_click(&loose);
    bench.click("column-size");
    let about = "2 models: 2 models, a line for each";
    assert_eq!(bench.label("size-row-about"), about);
}
