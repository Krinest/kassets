//! The library in a window of GPUI that has no screen, on real folders. The threads of the loader
//! are real ones too: a test asks for their answers itself, as they must not wake its scheduler.

mod again;
mod all_exports;
mod alone;
mod back;
mod bar;
mod behind;
mod both_sides;
mod breaking;
mod by_hand;
mod by_hand_kept;
mod by_mouse;
mod checks;
mod closed_pieces;
mod closing;
mod closing_all;
mod column;
mod command;
mod engine;
mod exports;
mod favourites;
mod filed;
mod files;
mod findings;
mod fixings;
mod folder;
mod following;
mod giving;
mod grid;
mod ground;
mod guests;
mod history;
mod inscribing;
mod keeping;
mod kept;
mod large;
mod limits;
mod line;
mod lines;
mod looks;
mod made_of;
mod marks;
mod motions;
mod narrow;
mod nearing;
mod newer;
mod nothing_lost;
mod objects;
mod openers;
mod panel;
mod pixels;
mod placed;
mod playing;
mod recent;
mod references;
mod scaling;
mod script_side;
mod scripts;
mod sections;
mod settings;
mod settings_kept;
mod sizing;
mod starting;
mod through_the_panel;
mod typing;
mod variants;
mod views;
mod waiting;
mod wrong;
mod zones;

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::sync::mpsc::{self, Receiver as Answers};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Instant, SystemTime};

use gpui_design_system::Identity;
use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    Focusable, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point,
    size,
};
use kassets_core::changes::Places;
use kassets_core::facts::Facts;
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::model::{Mesh, Part, Surface};
use kassets_core::{Limits, Model as Geometry, ReadError, ReadErrorKind, Reading, Sources, state};
use kassets_render::{Camera, Light, Prepared, Ready, Scripted, Shadows, Thumbnails, View};
use tempfile::TempDir;

use super::super::card::SEEN;
use super::super::tests::{COARSE, Screen, demo};
use super::*;

struct Bench {
    library: Entity<Library>,
    cx: VisualTestContext,
    home: TempDir,
    screen: Screen,
    keeper: Arc<Keeper>,
}

/// A window of 1000 x 600 without a folder. Its picture is a coarse one: see
/// [`Bench::draw_whole`].
fn bench(cx: &mut TestAppContext) -> Bench {
    let loader = Loader::new(Limits::default(), 1 << 30, || {}).unwrap();
    bench_with(loader, cx)
}

fn bench_with(loader: Loader, cx: &mut TestAppContext) -> Bench {
    bench_of(loader, None, cx)
}

/// With pictures, when there is something to make them.
fn bench_of(loader: Loader, thumbnails: Option<Thumbnails>, cx: &mut TestAppContext) -> Bench {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    bench_at(tempfile::tempdir().unwrap(), loader, thumbnails, cx)
}

/// A window whose home may hold what another one left. Its light is coarse: see [`bench_lit`].
fn bench_at(
    home: TempDir,
    loader: Loader,
    thumbnails: Option<Thumbnails>,
    cx: &mut TestAppContext,
) -> Bench {
    bench_lit(home, loader, thumbnails, Shadows::COARSE, cx)
}

/// The same with the exact light, for a test that compares its picture with one of the command line,
/// or counts the memory of the card.
fn bench_lit(
    home: TempDir,
    loader: Loader,
    thumbnails: Option<Thumbnails>,
    shadows: Shadows,
    cx: &mut TestAppContext,
) -> Bench {
    let keeper = Arc::new(Keeper::new(state_in(&home)));
    let (keeps, kept) = (keeper.clone(), keeper.window());
    let screen = Screen::lit(shadows);
    screen.plug_a_card();
    let current = screen.current();
    let pictures = thumbnails.map(|thumbnails| Pictures::new(thumbnails, screen.current()));
    let mut built = None;
    let window = cx.open_window(size(px(1000.0), px(600.0)), |window, cx| {
        let view = cx.new(|cx| {
            let mut view = ModelView::new(current, window, cx);
            view.coarse = COARSE;
            view.want_panel(kept.has_panel);
            view
        });
        let library = cx.new(|cx| Library::new(view, loader, pictures, Some(keeps), window, cx));
        bind_keys(&library, window.window_handle(), cx);
        built = Some(library.clone());
        Root::new(library, window, cx)
    });
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    Bench {
        library: built.unwrap(),
        cx,
        home,
        screen,
        keeper,
    }
}

fn state_in(home: &TempDir) -> PathBuf {
    home.path().join("state/kassets/state.toml")
}

impl Bench {
    /// A folder of the home, with those files in it. A model of the demo when the name is one.
    fn folder(&self, name: &str, files: &[&str]) -> PathBuf {
        let folder = self.home.path().join(name);
        fs::create_dir_all(&folder).unwrap();
        for file in files {
            let path = folder.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "not a model").unwrap();
        }
        folder
    }

    fn open(&mut self, folder: &Path) {
        let folder = folder.to_owned();
        let open = |library: &mut Library, cx: &mut Context<Library>| library.open(folder, cx);
        self.library.update(&mut self.cx, open);
        self.settle();
    }

    /// Lets the time of the window go by, until nothing moves.
    fn settle(&mut self) {
        for _ in 0..60 {
            self.cx.executor().advance_clock(Duration::from_millis(16));
            self.cx.run_until_parked();
            self.cx.update(|window, cx| window.simulate_next_frame(cx));
            self.cx.run_until_parked();
        }
    }

    fn read<R>(&self, read: impl FnOnce(&Library) -> R) -> R {
        self.library.read_with(&self.cx, |library, _| read(library))
    }

    fn names(&self) -> Vec<String> {
        self.read(|library| {
            let rows = (0..library.rows.len()).filter_map(|index| library.rows.get(index));
            rows.map(|row| row.name.to_string()).collect()
        })
    }

    fn chosen(&self) -> Option<PathBuf> {
        self.read(|library| library.rows.chosen().map(|place| place.path.clone()))
    }

    /// What the field holds.
    fn typed(&self) -> String {
        self.library.read_with(&self.cx, |library, cx| {
            library.finding.input.read(cx).value().to_string()
        })
    }

    /// Whether the keyboard is on the field.
    fn is_finding(&mut self) -> bool {
        let library = self.library.clone();
        self.cx.update(|window, cx| {
            let focus = library.read(cx).finding.input.focus_handle(cx);
            focus.is_focused(window)
        })
    }

    /// Whether the keyboard is on the list.
    fn is_in_list(&mut self) -> bool {
        let library = self.library.clone();
        self.cx
            .update(|window, cx| library.read(cx).list.focus.is_focused(window))
    }

    /// Types where the keyboard is, a letter after the other.
    fn write(&mut self, text: &str) {
        for letter in text.chars() {
            let letter = letter.to_string();
            self.cx.update(|window, cx| window.input(&letter, cx));
            self.cx.run_until_parked();
        }
        self.settle();
    }

    fn label(&mut self, id: &str) -> String {
        let id = SharedString::from(id.to_owned());
        let label = |window: &mut Window| window.find(id).label().map(str::to_owned);
        self.cx
            .update(|window, _| label(window))
            .unwrap_or_default()
    }

    fn count(&self) -> String {
        self.library.read_with(&self.cx, |library, cx| {
            library.count.read(cx).text().to_owned()
        })
    }

    fn told(&self) -> Option<String> {
        self.library.read_with(&self.cx, |library, cx| {
            let page = library.view.read(cx).told()?;
            Some(format!("{}\n{}\n{}", page.title, page.file, page.why))
        })
    }

    /// The name of the model that is in the picture.
    fn shown(&self) -> Option<String> {
        self.library.read_with(&self.cx, |library, cx| {
            let model = library.view.read(cx).shown()?;
            Some(model.name.to_string())
        })
    }

    fn mark(&self, name: &str) -> Option<Mark> {
        self.read(|library| {
            let mut rows = (0..library.rows.len()).filter_map(|index| library.rows.get(index));
            let row = rows
                .find(|row| row.name == name)
                .expect("it is in the list");
            library.rows.mark(&row.place)
        })
    }

    fn draws(&self) -> usize {
        self.library
            .read_with(&self.cx, |library, cx| library.view.read(cx).draws)
    }

    /// Gives the window the answers of the loader until `ready`.
    fn wait(&mut self, what: &str, ready: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !ready(self) {
            assert!(start.elapsed() < Duration::from_secs(60), "{what}");
            thread::sleep(Duration::from_millis(5));
            self.library.update(&mut self.cx, Library::woken);
            self.cx.run_until_parked();
        }
    }

    /// No model is judged as long as it `is_held_back`: what is said meanwhile can be looked at.
    fn holds_judgement(&mut self, is_held_back: bool) {
        let hold = |library: &mut Library, cx: &mut Context<Library>| {
            library
                .view
                .update(cx, |view, cx| view.hold_judgement(is_held_back, cx));
        };
        self.library.update(&mut self.cx, hold);
        self.cx.run_until_parked();
    }

    fn press(&mut self, key: &str) {
        self.cx.update(|window, cx| window.press(key, cx));
        self.settle();
    }

    /// The same, and no time goes by.
    fn tap(&mut self, key: &str) {
        self.cx.update(|window, cx| window.press(key, cx));
        self.cx.run_until_parked();
    }

    /// Lets some time go by, and gives the window its next image.
    fn pass(&mut self, milliseconds: u64) {
        let time = Duration::from_millis(milliseconds);
        self.cx.executor().advance_clock(time);
        self.cx.run_until_parked();
        self.cx.update(|window, cx| window.simulate_next_frame(cx));
        self.cx.run_until_parked();
    }

    fn click(&mut self, id: &str) {
        let id = SharedString::from(id.to_owned());
        self.cx.update(|window, cx| window.click(id, cx));
        self.settle();
    }

    fn sees(&mut self, id: &str) -> bool {
        let id = SharedString::from(id.to_owned());
        self.cx.update(|window, _| window.try_find(id).is_some())
    }

    /// For what is looked for away from the window.
    fn wait_to_see(&mut self, id: &str) {
        let start = Instant::now();
        while !self.sees(id) {
            assert!(start.elapsed() < Duration::from_secs(60), "{id}");
            thread::sleep(Duration::from_millis(5));
            self.library.update(&mut self.cx, Library::woken);
            self.cx.run_until_parked();
        }
    }

    /// For a test that looks at the picture: it has all the pixels of the screen from now on.
    fn draw_whole(&mut self) {
        let whole = |library: &mut Library, cx: &mut Context<Library>| {
            library.view.update(cx, |view, cx| {
                view.coarse = 1;
                cx.notify();
            });
        };
        self.library.update(&mut self.cx, whole);
        self.cx.run_until_parked();
    }

    /// Nothing is animated: one picture for a move and not twenty, which are slow without a card.
    fn calm(&mut self, is_calm: bool) {
        self.cx.update(|_, cx| cx.set_reduce_motion(is_calm));
    }

    fn double_click(&mut self, id: &str) {
        let id = SharedString::from(id.to_owned());
        self.cx.update(|window, cx| window.double_click(id, cx));
    }

    /// On the name of a tab: the middle of a short one is its cross.
    fn on_tab(&mut self, id: &str) -> Point<Pixels> {
        let id = SharedString::from(id.to_owned());
        let bounds = self.cx.update(|window, _| window.find(id).bounds());
        point(bounds.left() + px(12.0), bounds.center().y)
    }

    fn click_tab(&mut self, id: &str) {
        let at = self.on_tab(id);
        self.cx.simulate_click(at, Modifiers::none());
        self.settle();
    }

    /// The names of the tabs beside the library, and which one is shown: 0 for the library.
    fn tabs(&self) -> (Vec<String>, usize) {
        self.read(|library| {
            let names = library.tabs.names();
            let shown = library.tabs.shown();
            let at = library.tabs.ids().iter().position(|id| *id == shown);
            let names = names.iter().map(ToString::to_string).collect();
            (names, at.unwrap())
        })
    }

    /// Where the camera and the light are.
    fn looks(&self) -> (Camera, Light) {
        self.library.read_with(&self.cx, |library, cx| {
            let pose = &library.view.read(cx).pose;
            let now = cx.background_executor().now();
            (pose.camera(now), pose.light(now))
        })
    }

    fn named(&self) -> Option<View> {
        let view = |library: &Library, cx: &App| library.view.read(cx).pose.named();
        self.library.read_with(&self.cx, view)
    }

    /// Reads a folder whose content is said by the test, and is never at an end by itself.
    fn slow_folder(&mut self) -> (async_channel::Sender<News>, PathBuf) {
        let folder = self.folder("slow", &[]);
        let (say, news) = async_channel::unbounded();
        say.try_send(News::Opened(Folder::open(&folder).unwrap(), None))
            .unwrap();
        say.try_send(News::Scripted(false)).unwrap();
        let path = folder.clone();
        self.library
            .update(&mut self.cx, |library, cx| library.follow(path, news, cx));
        (say, folder)
    }
}

fn found(root: &Path, names: impl IntoIterator<Item = String>) -> News {
    let rows = names.into_iter().map(|name| Row::of(root, root.join(name)));
    News::Found {
        rows: rows.collect(),
        unread: Vec::new(),
        is_cut: false,
    }
}

/// Every file under a folder: what it holds, and when it was written.
fn content(folder: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
    let mut all = BTreeMap::new();
    let mut next = vec![folder.to_owned()];
    while let Some(path) = next.pop() {
        let about = fs::symlink_metadata(&path).unwrap();
        let mut bytes = Vec::new();
        if about.is_dir() {
            let inside = fs::read_dir(&path).unwrap();
            next.extend(inside.map(|entry| entry.unwrap().path()));
        } else {
            bytes = fs::read(&path).unwrap();
        }
        all.insert(path, (bytes, about.modified().unwrap()));
    }
    all
}

#[gpui_kit::test]
fn a_folder_lists_its_models_and_nothing_else(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let files = [
        "lamp.glb",
        "notes.txt",
        "seats/Bench.FBX",
        "seats/chair.gltf",
        "seats/chair.png",
        ".kept/hidden.glb",
    ];
    let folder = bench.folder("opened", &files);
    bench.open(&folder);
    // By category, then by name whatever the case.
    assert_eq!(bench.names(), ["lamp", "Bench", "chair"]);
    assert_eq!(bench.count(), "3");
    let said = bench.read(|library| {
        let row = library.rows.get(1).unwrap();
        (row.format, row.folder.clone())
    });
    assert_eq!(said, ("FBX", Some("seats".into())));
}

#[gpui_kit::test]
fn opening_a_folder_changes_nothing_in_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["seats/broken.glb"]);
    let model = "chair_simple.glb";
    fs::copy(demo().join(model), folder.join("seats").join(model)).unwrap();
    let before = content(&folder);
    bench.open(&folder);
    bench.wait("the reason", |bench| bench.told().is_some());
    bench.press("down");
    bench.wait("the picture", |bench| bench.draws() > 0);
    assert_eq!(content(&folder), before);
    // It is kept elsewhere.
    let last = state::last_folder(&state_in(&bench.home)).unwrap();
    assert_eq!(last, Some(fs::canonicalize(folder).unwrap()));
}

#[gpui_kit::test]
fn the_list_fills_while_the_folder_is_read(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let (say, folder) = bench.slow_folder();
    bench.settle();
    assert!(bench.names().is_empty());
    assert_eq!(bench.count(), "Reading");

    let name = |index: usize| format!("m{index:02}.glb");
    say.try_send(found(&folder, (10..14).map(name))).unwrap();
    bench.settle();
    assert_eq!(bench.count(), "Reading 4");
    // The first one is shown at once.
    assert_eq!(bench.chosen(), Some(folder.join("m10.glb")));

    // The window answers meanwhile, by the keyboard and by the mouse.
    bench.press("down");
    assert_eq!(bench.chosen(), Some(folder.join("m11.glb")));
    let third = folder.join("m12.glb");
    bench.click(&format!("model-{}", third.display()));
    assert_eq!(bench.chosen(), Some(third.clone()));

    // What comes before it moves neither the choice nor what is in sight.
    let first = |library: &Library| {
        let row = library.rows.get(library.list.first()).unwrap();
        row.name.clone()
    };
    say.try_send(found(&folder, (0..10).chain(20..60).map(name)))
        .unwrap();
    bench.settle();
    assert_eq!(bench.count(), "Reading 54");
    assert_eq!(bench.chosen(), Some(third.clone()));
    assert_eq!(bench.read(first), "m10");

    // It waits for the end to say it is whole.
    drop(say);
    bench.settle();
    assert_eq!(bench.count(), "54");
    assert_eq!(bench.chosen(), Some(third));
}

#[gpui_kit::test]
fn a_list_nobody_used_stays_at_its_top(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let (say, folder) = bench.slow_folder();
    say.try_send(found(&folder, ["m.glb".to_owned()])).unwrap();
    bench.settle();
    let before = (0..30).map(|index| format!("a{index}.glb"));
    say.try_send(found(&folder, before)).unwrap();
    bench.settle();
    assert_eq!(bench.read(|library| library.list.first()), 0);
    assert_eq!(bench.chosen(), Some(folder.join("m.glb")));
}

#[gpui_kit::test]
fn an_empty_folder_says_what_is_expected(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    assert!(bench.sees("no-folder") && bench.sees("open-first"));

    let folder = bench.folder("drafts", &["notes.txt"]);
    bench.open(&folder);
    assert!(bench.sees("no-model") && bench.sees("open-another"));
    assert!(bench.sees("no-model-line-0"));
    let said = bench
        .cx
        .update(|window, _| window.find("no-model-line-1").label().map(str::to_owned));
    let said = said.unwrap_or_default();
    assert!(said.contains("FBX") && said.contains("GLB") && said.contains("glTF"));
}

#[gpui_kit::test]
fn a_folder_that_is_gone_is_told_at_start(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.home.path().join("workshop");
    bench.open(&folder);
    assert!(bench.sees("refused") && bench.sees("open-another"));
    let is_gone = |library: &Library| {
        let Page::Refused(path, error) = &library.page else {
            return false;
        };
        *path == folder && error.kind() == io::ErrorKind::NotFound
    };
    assert!(bench.read(is_gone));

    // The disk is there again.
    bench.folder("workshop", &["lamp.glb"]);
    bench.click("open-again");
    assert_eq!(bench.names(), ["lamp"]);
    // The keys are for the list at once.
    assert!(!bench.sees("refused") && bench.sees("models"));

    let file = folder.join("lamp.glb");
    bench.open(&file);
    assert!(bench.sees("refused") && !bench.sees("open-again"));
}

#[gpui_kit::test]
fn opening_another_folder_stops_the_reading_of_the_first(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let (say, slow) = bench.slow_folder();
    say.try_send(found(&slow, ["old.glb".to_owned()])).unwrap();
    bench.settle();
    let other = bench.folder("other", &["new.glb"]);
    bench.open(&other);
    assert_eq!(bench.names(), ["new"]);
    // What reads is told that nobody listens.
    assert!(say.try_send(found(&slow, ["late.glb".to_owned()])).is_err());
}

/// What the reader does with a model, once the test has said it.
#[derive(Clone, Copy)]
enum End {
    /// Gives a box.
    Give,
    Fail(ReadErrorKind),
}

#[derive(Default)]
struct Gates {
    ends: Mutex<HashMap<String, End>>,
    opened: Condvar,
}

/// A loader whose reader stops at each model until the test lets it go.
struct Reader {
    gates: Arc<Gates>,
    /// The names of the models whose reading begins.
    begun: Answers<String>,
    woken: Answers<()>,
}

/// For a test that fails to end.
const TOO_LONG: Duration = Duration::from_secs(60);

fn reader() -> (Loader, Reader) {
    let gates = Arc::new(Gates::default());
    let (begin, begun) = mpsc::channel();
    let (wake, woken) = mpsc::channel();
    let doors = gates.clone();
    let read = move |folder: &Folder, path: &Path, _: &mut Sources, _: &dyn Fn() -> bool| {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        // The test may be over.
        let _ = begin.send(name.clone());
        let ends = doors.ends.lock().unwrap();
        let shut = |ends: &mut HashMap<String, End>| !ends.contains_key(&name);
        let (ends, _) = (doors.opened)
            .wait_timeout_while(ends, TOO_LONG, shut)
            .unwrap();
        let end = ends.get(&name).copied();
        drop(ends);
        Some(match end? {
            End::Give => Ok(a_box(folder)),
            End::Fail(kind) => Err(ReadError {
                file: path.to_owned(),
                kind,
                place: "meshes[2]".to_owned(),
                what: "it is cut".to_owned(),
            }),
        })
    };
    let wake = move || {
        let _ = wake.send(());
    };
    let loader = Loader::with_reader(1 << 30, wake, read).unwrap();
    let reader = Reader {
        gates,
        begun,
        woken,
    };
    (loader, reader)
}

/// A box of the size of a chair: the pictures of a real one take long to decode, each time.
fn a_box(folder: &Folder) -> Ready {
    let corner =
        |index: u32| Vec3::from_array([0_u32, 1, 2].map(|axis| ((index >> axis) & 1) as f32));
    let corners = || (0..8).map(corner);
    let half = Vec3::new(0.5, 0.0, 0.5);
    let surface = Surface {
        positions: corners()
            .map(|corner| (corner - half) * Vec3::new(0.5, 0.9, 0.6))
            .collect(),
        normals: corners()
            .map(|corner| (corner - Vec3::splat(0.5)).normalize())
            .collect(),
        triangles: [
            [0, 4, 6, 2],
            [1, 3, 7, 5],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 2, 3, 1],
            [4, 5, 7, 6],
        ]
        .into_iter()
        .flat_map(|[a, b, c, d]| [[a, b, c], [a, c, d]])
        .collect(),
        ..Surface::default()
    };
    let model = Geometry {
        parts: vec![Part {
            name: "box".into(),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(0),
            volume: None,
        }],
        meshes: vec![Mesh {
            name: "box".into(),
            surfaces: vec![surface],
        }],
        ..Geometry::default()
    };
    let reading = Reading {
        model,
        findings: Vec::new(),
    };
    Ready {
        prepared: Prepared::new(folder, &reading.model, &Limits::default()),
        facts: Arc::new(Facts::of(Path::new("box.glb"), &reading, folder).unwrap()),
        measures: Arc::default(),
        places: Arc::new(Places::of(&reading.model)),
        correction: None,
        script: Scripted::default(),
        model: Arc::new(reading.model),
        spent: Default::default(),
        gaps_wait: false,
        judging: None,
        laid_out: None,
    }
}

impl Reader {
    fn open(&self, name: &str, end: End) {
        let mut ends = self.gates.ends.lock().unwrap();
        ends.insert(name.to_owned(), end);
        self.gates.opened.notify_all();
    }

    /// The next reading of this model stops until it is opened.
    fn shut(&self, name: &str) {
        self.gates.ends.lock().unwrap().remove(name);
    }

    /// Waits until the reading of this model begins.
    fn begins(&self, name: &str) {
        assert_eq!(self.begun.recv_timeout(TOO_LONG).as_deref(), Ok(name));
    }

    /// Waits for an answer and gives it to the window, which has not worked on it yet.
    fn answers(&self, bench: &mut Bench) {
        self.woken.recv_timeout(TOO_LONG).expect("no answer comes");
        bench.library.update(&mut bench.cx, Library::answered);
    }

    fn answers_and_settles(&self, bench: &mut Bench) {
        self.answers(bench);
        bench.settle();
    }
}

#[gpui_kit::test]
fn only_the_last_choice_is_shown(cx: &mut TestAppContext) {
    let (loader, reader) = reader();
    let mut bench = bench_with(loader, cx);
    let names: Vec<_> = (0..10).map(|index| format!("m{index}.glb")).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let folder = bench.folder("opened", &names);
    bench.open(&folder);
    reader.begins("m0");
    for index in 1..10 {
        bench.tap("down");
        // Then all the readers are held.
        if index < 3 {
            reader.begins(&format!("m{index}"));
        }
    }
    assert_eq!(bench.chosen(), Some(folder.join("m9.glb")));

    // The answers come in disorder, and the models between were never read.
    reader.open("m1", End::Give);
    reader.begins("m9");
    assert_eq!(bench.shown(), None);
    reader.open("m0", End::Fail(ReadErrorKind::Damaged));
    reader.open("m9", End::Give);
    reader.answers_and_settles(&mut bench);
    assert_eq!(bench.shown().as_deref(), Some("m9"));
    assert_eq!(bench.draws(), 1);
    reader.open("m2", End::Give);
    bench.settle();
    assert_eq!(bench.shown().as_deref(), Some("m9"));
    assert_eq!((bench.told(), bench.mark("m0")), (None, None));
    assert!(reader.begun.try_recv().is_err() && reader.woken.try_recv().is_err());
}

#[gpui_kit::test]
fn a_slow_model_blocks_nothing(cx: &mut TestAppContext) {
    let (loader, reader) = reader();
    let mut bench = bench_with(loader, cx);
    // One picture for a move and not twenty: they are slow without a card.
    bench.cx.update(|_, cx| cx.set_reduce_motion(true));
    let folder = bench.folder("opened", &["a.glb", "b.glb", "c.glb"]);
    bench.open(&folder);
    reader.begins("a");
    // Nothing is there yet: that it comes is said in the middle.
    assert!(bench.sees("coming"));
    reader.open("a", End::Give);
    reader.answers_and_settles(&mut bench);
    assert_eq!(bench.shown().as_deref(), Some("a"));
    assert!(!bench.sees("coming"));

    bench.tap("down");
    reader.begins("b");
    bench.pass(100);
    assert!(!bench.sees("coming"), "it blinks");
    bench.pass(30);
    bench.pass(30);
    assert!(bench.sees("coming"));

    // The one before is still there, and can be turned. The list answers.
    assert_eq!(bench.shown().as_deref(), Some("a"));
    let draws = bench.draws();
    bench.press("4");
    assert!(bench.draws() > draws);
    bench.press("down");
    assert_eq!(bench.chosen(), Some(folder.join("c.glb")));
    reader.begins("c");
    bench.press("up");
    assert_eq!(bench.chosen(), Some(folder.join("b.glb")));

    reader.open("b", End::Give);
    reader.answers_and_settles(&mut bench);
    assert_eq!(bench.shown().as_deref(), Some("b"));
    assert!(!bench.sees("coming"));
    let named = |library: &Library, cx: &App| library.view.read(cx).pose.named();
    let named = bench.library.read_with(&bench.cx, named);
    assert_eq!(named, Some(View::Back));
    // Its reader would hold the end of the test.
    reader.open("c", End::Give);
}

#[gpui_kit::test]
fn a_model_that_fails_leaves_the_window_usable(cx: &mut TestAppContext) {
    let (loader, reader) = reader();
    let mut bench = bench_with(loader, cx);
    let folder = bench.folder("opened", &["seats/a.glb", "seats/b.glb"]);
    reader.open("a", End::Fail(ReadErrorKind::Damaged));
    reader.open("b", End::Give);
    bench.open(&folder);
    reader.answers_and_settles(&mut bench);
    // Which file, where in it, why, and what to do.
    let said = bench.told().unwrap();
    let expected = "a cannot be read\nseats/a.glb\nmeshes[2]: it is cut. Copy it again";
    assert!(said.starts_with(expected), "{said}");
    assert!(bench.sees("not-shown"));
    assert_eq!((bench.shown(), bench.draws()), (None, 0));

    bench.press("down");
    reader.answers_and_settles(&mut bench);
    assert_eq!(bench.shown().as_deref(), Some("b"));
    assert!(bench.told().is_none() && !bench.sees("not-shown"));
    // The list still says which one it is.
    assert_eq!(bench.mark("a"), Some(Mark::Unreadable));
    assert_eq!(bench.mark("b"), None);

    // It is exported again meanwhile.
    bench.press("up");
    reader.answers_and_settles(&mut bench);
    assert!(bench.sees("not-shown"));
    reader.open("a", End::Give);
    bench.click("read-again");
    reader.answers_and_settles(&mut bench);
    assert_eq!(bench.shown().as_deref(), Some("a"));
    assert_eq!((bench.told(), bench.mark("a")), (None, None));
}

#[gpui_kit::test]
fn the_memory_of_the_models_seen_is_bounded(cx: &mut TestAppContext) {
    let (loader, reader) = reader();
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let home = tempfile::tempdir().unwrap();
    let mut bench = bench_lit(home, loader, None, Shadows::EXACT, cx);
    let names = ["a", "b", "c", "d", "e", "f", "g"];
    let files = names.map(|name| format!("{name}.glb"));
    let files: Vec<_> = files.iter().map(String::as_str).collect();
    let folder = bench.folder("opened", &files);
    for name in names {
        reader.open(name, End::Give);
    }
    bench.open(&folder);
    let seen = |bench: &Bench| {
        bench.library.read_with(&bench.cx, |library, cx| {
            library.view.read(cx).card().unwrap().seen()
        })
    };
    let mut most = 0;
    for (index, name) in names.into_iter().enumerate() {
        if index > 0 {
            bench.press("down");
        }
        reader.begins(name);
        reader.answers_and_settles(&mut bench);
        assert_eq!(bench.shown().as_deref(), Some(name));
        let (count, memory) = seen(&bench);
        assert!(memory <= SEEN, "{memory} bytes for {count} models");
        most = most.max(count);
    }
    assert!((1..6).contains(&most), "{most} models on the card");
    assert_eq!(seen(&bench).0, most);

    // One of those comes back at once: it is neither read nor sent.
    bench.tap("up");
    reader.answers(&mut bench);
    assert_eq!(bench.shown().as_deref(), Some("f"));
    // One that has left the card is sent again, and not read.
    bench.press("home");
    reader.answers(&mut bench);
    assert_eq!(bench.shown().as_deref(), Some("f"));
    bench.settle();
    assert_eq!(bench.shown().as_deref(), Some("a"));
    assert!(reader.begun.try_recv().is_err());
}

/// Chosen, left, then chosen again before the other one was read.
#[gpui_kit::test]
fn a_model_chosen_again_does_not_blink(cx: &mut TestAppContext) {
    let (loader, reader) = reader();
    let mut bench = bench_with(loader, cx);
    // One picture for a move and not twenty: they are slow without a card.
    bench.cx.update(|_, cx| cx.set_reduce_motion(true));
    let folder = bench.folder("opened", &["a.glb", "b.glb"]);
    reader.open("a", End::Give);
    bench.open(&folder);
    reader.begins("a");
    reader.answers_and_settles(&mut bench);
    bench.press("4");
    let draws = bench.draws();

    bench.tap("down");
    reader.begins("b");
    bench.tap("up");
    reader.answers(&mut bench);
    for _ in 0..20 {
        bench.pass(16);
        assert!(!bench.sees("coming"));
    }
    assert_eq!(bench.shown().as_deref(), Some("a"));
    assert_eq!(bench.draws(), draws);
    reader.open("b", End::Give);
}

/// As with a key held down.
#[gpui_kit::test]
fn a_model_about_to_be_there_is_seen_on_the_way(cx: &mut TestAppContext) {
    let (loader, reader) = reader();
    let mut bench = bench_with(loader, cx);
    let folder = bench.folder("opened", &["a.glb", "b.glb", "c.glb"]);
    reader.open("b", End::Give);
    bench.open(&folder);
    reader.begins("a");
    bench.tap("down");
    reader.begins("b");
    // It is read, and not sent yet.
    reader.answers(&mut bench);
    assert_eq!(bench.shown(), None);
    bench.tap("down");
    reader.begins("c");
    assert_eq!(bench.shown().as_deref(), Some("b"));

    // The one that is chosen is still waited for.
    bench.settle();
    assert!(bench.sees("coming"));
    reader.open("c", End::Give);
    reader.answers_and_settles(&mut bench);
    assert_eq!(bench.shown().as_deref(), Some("c"));
    reader.open("a", End::Give);
}

/// A triangle, with a picture that is not there.
const NO_PICTURE: &str = r#"{
    "asset": { "version": "2.0" },
    "nodes": [{ "mesh": 0 }],
    "meshes": [{ "primitives": [{
        "attributes": { "POSITION": 0, "TEXCOORD_0": 1 }, "material": 0
    }] }],
    "materials": [{ "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } } }],
    "textures": [{ "source": 0 }],
    "images": [{ "uri": "maps/paint.png" }],
    "accessors": [
        { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
          "min": [0, 0, 0], "max": [1, 1, 0] },
        { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC2" }
    ],
    "bufferViews": [
        { "buffer": 0, "byteLength": 36 },
        { "buffer": 0, "byteOffset": 36, "byteLength": 24 }
    ],
    "buffers": [{ "byteLength": 60, "uri": "triangle.bin" }]
}"#;

/// A folder with that triangle.
fn plate(bench: &Bench) -> PathBuf {
    let folder = bench.folder("opened", &["plate.gltf"]);
    fs::write(folder.join("plate.gltf"), NO_PICTURE).unwrap();
    let corners = [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let values = corners.into_iter().chain([0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    let bytes: Vec<u8> = values.flat_map(f32::to_le_bytes).collect();
    fs::write(folder.join("triangle.bin"), bytes).unwrap();
    folder
}

#[gpui_kit::test]
fn a_model_without_its_textures_is_shown_and_says_so(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = plate(&bench);
    bench.open(&folder);
    bench.wait("the picture", |bench| bench.draws() > 0);
    bench.settle();
    assert_eq!(bench.told(), None);
    assert_eq!(bench.mark("plate"), Some(Mark::Incomplete));
    // Beside the list, there is no room for the panel: its button says it.
    assert!(!bench.sees("findings"));
    let label = "Show the panel, 2 things to know";
    assert_eq!(bench.label("panel-button"), label);
    bench.click("panel-button");
    assert_eq!(bench.label("panel-button"), "Show the panel");
    assert_eq!(bench.label("findings"), "2 things to know");

    // What is done on it is not done on the picture.
    let draws = bench.draws();
    bench.click("findings");
    let said = bench.label("finding-NotFound");
    assert_eq!(said, "The texture \"paint.png\" is left out");
    assert_eq!(bench.draws(), draws);
}

#[gpui_kit::test]
fn the_keys_of_the_picture_work_from_the_list(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["b.glb"]);
    fs::copy(demo().join("chair_simple.glb"), folder.join("a.glb")).unwrap();
    bench.open(&folder);
    bench.wait("the picture", |bench| bench.draws() > 0);
    let named = |bench: &Bench| {
        let view = |library: &Library, cx: &App| library.view.read(cx).pose.named();
        bench.library.read_with(&bench.cx, view)
    };
    bench.press("4");
    assert_eq!(named(&bench), Some(View::Back));
    // The list has this one, which would turn the model.
    bench.press("down");
    assert_eq!(bench.chosen(), Some(folder.join("b.glb")));
    assert_eq!(named(&bench), Some(View::Back));
}

/// The answer to a model of the folder that was there before is for nobody.
#[gpui_kit::test]
fn a_model_of_the_folder_before_is_not_shown(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["a.glb"]);
    bench.open(&folder);
    let empty = bench.folder("empty", &[]);
    bench.open(&empty);
    thread::sleep(Duration::from_millis(300));
    bench.library.update(&mut bench.cx, Library::answered);
    assert_eq!(bench.told(), None);
}

#[gpui_kit::test]
fn only_the_rows_in_sight_are_built(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let (say, folder) = bench.slow_folder();
    let names = (0..20_000).map(|index| format!("set{}/m{index:05}.glb", index % 300));
    say.try_send(found(&folder, names)).unwrap();
    drop(say);
    bench.settle();
    assert_eq!(bench.count(), "20,000");

    let built = |bench: &Bench| bench.read(|library| library.built);
    let before = built(&bench);
    bench.cx.update(|window, _| window.refresh());
    bench.cx.run_until_parked();
    let once = built(&bench) - before;
    assert!(before > 0);
    // The height of the window, and the row that is measured.
    assert!(once <= 600 / ROW as usize + 4, "{once} rows");

    bench.press("end");
    // Of the last category, by its name.
    let last = folder.join("set99/m19899.glb");
    assert_eq!(bench.chosen(), Some(last.clone()));
    assert!(bench.sees(&format!("model-{}", last.display())));
    assert!(built(&bench) < 3_000, "{} rows", built(&bench));
    bench.press("pageup");
    bench.press("home");
    assert_eq!(bench.chosen(), Some(folder.join("set0/m00000.glb")));
    assert_eq!(bench.read(|library| library.list.scrolled()), 0.0);
}

#[gpui_kit::test]
fn a_still_library_draws_nothing(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["a.glb", "b.glb"]);
    bench.open(&folder);
    bench.wait("the reason", |bench| bench.told().is_some());
    bench.settle();
    let built = bench.read(|library| library.built);
    bench.cx.executor().advance_clock(Duration::from_secs(60));
    bench.cx.run_until_parked();
    let frames = |bench: &mut Bench| bench.cx.update(|window, cx| window.simulate_next_frame(cx));
    assert_eq!(frames(&mut bench), 0);
    assert_eq!(bench.read(|library| library.built), built);
}

#[gpui_kit::test]
fn two_models_of_the_same_name_are_told_apart(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["new/chair.glb", "old/chair.glb", "chair.fbx"]);
    bench.open(&folder);
    assert_eq!(bench.names(), ["chair", "chair", "chair"]);
    let mut said = bench.read(|library| {
        let row = |index| library.rows.get(index).unwrap();
        [0, 1, 2].map(|index| {
            let folder = row(index).folder.as_ref().map(ToString::to_string);
            (row(index).format, folder)
        })
    });
    said.sort();
    let of = |folder: &str| Some(folder.to_owned());
    assert_eq!(
        said,
        [("FBX", None), ("GLB", of("new")), ("GLB", of("old"))]
    );
    // One is chosen, not the three.
    for _ in 0..2 {
        bench.press("down");
    }
    assert_eq!(bench.read(|library| library.rows.chosen_index()), Some(2));
}

#[gpui_kit::test]
fn a_name_that_is_not_text_is_shown_and_does_not_harm(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.home.path().join(OsStr::from_bytes(b"od\xffd"));
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join(OsStr::from_bytes(b"ch\xffir\n.glb")), "").unwrap();
    bench.open(&folder);
    assert_eq!(bench.names(), ["ch\u{fffd}ir\\n"]);
    bench.wait("the reason", |bench| bench.told().is_some());
}

#[gpui_kit::test]
fn what_is_missing_from_the_list_is_said(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["a.glb", "locked/b.glb"]);
    let locked = folder.join("locked");
    let allow = |mode| fs::set_permissions(&locked, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o000);
    let is_locked = fs::read_dir(&locked).is_err();
    bench.open(&folder);
    allow(0o755);
    // An administrator reads everything.
    if is_locked {
        let said = bench.read(Library::missing);
        assert_eq!(said, Some("1 folder cannot be read.".into()));
        assert_eq!(bench.names(), ["a"]);
    }
}

#[gpui_kit::test]
fn a_folder_is_chosen_with_the_desktop(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["lamp.glb"]);
    bench.press("ctrl-o");
    assert!(bench.cx.did_prompt_for_paths());
    let chosen = folder.clone();
    bench.cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        Some(vec![chosen])
    });
    bench.settle();
    assert_eq!(bench.names(), ["lamp"]);

    // By the name of the folder too. Nothing changes when the user gives up.
    bench.click("folder");
    assert!(bench.cx.did_prompt_for_paths());
    bench.cx.simulate_path_prompt_response(|_| None);
    bench.settle();
    assert_eq!(bench.names(), ["lamp"]);

    let refused = Err("no portal".to_owned());
    bench.library.update(&mut bench.cx, |library, cx| {
        library.folder_chosen(refused, cx);
    });
    let notice = bench.read(|library| library.notice);
    assert!(notice.unwrap().contains("ka <folder>"));
}

#[gpui_kit::test]
fn the_list_follows_what_is_typed(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let files = [
        "armchair.glb",
        "chair.fbx",
        "chairs/stool.glb",
        "lamp.glb",
        "old_chair.glb",
    ];
    let folder = bench.folder("opened", &files);
    bench.open(&folder);
    // Those of the folder itself after the chairs.
    let all = ["stool", "armchair", "chair", "lamp", "old_chair"];
    assert_eq!(bench.names(), all);
    bench.press("down");

    bench.press("ctrl-f");
    bench.write("chair");
    // The best first.
    assert_eq!(bench.names(), ["chair", "old_chair", "armchair", "stool"]);
    assert_eq!(bench.count(), "4");
    // The names are looked through once for each key.
    assert_eq!(bench.read(|library| library.rows.searches), 5);

    // The picture is still of the one that was chosen, even once it is not in the list.
    let first = Some(folder.join("armchair.glb"));
    assert_eq!(bench.chosen(), first);
    bench.write("s");
    assert_eq!(bench.names(), ["stool"]);
    assert_eq!(bench.count(), "1");
    let index = |library: &Library| library.rows.chosen_index();
    assert_eq!((bench.chosen(), bench.read(index)), (first.clone(), None));
    let named = bench.read(|library| library.rows.chosen_row().unwrap().name.clone());
    assert_eq!(named, "armchair");

    for _ in 0.."chairs".len() {
        bench.press("backspace");
    }
    assert_eq!(bench.names(), all);
    assert_eq!((bench.chosen(), bench.read(index)), (first, Some(1)));
}

#[gpui_kit::test]
fn what_is_found_grows_with_the_list(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let (say, folder) = bench.slow_folder();
    let names = |names: &[&str]| found(&folder, names.iter().map(ToString::to_string));
    let first = ["b_lamp.glb", "desk.glb", "lamp_2.glb"];
    say.try_send(names(&first)).unwrap();
    bench.settle();
    bench.press("ctrl-f");
    bench.write("lamp");
    assert_eq!(bench.names(), ["lamp_2", "b_lamp"]);
    assert_eq!(bench.count(), "Reading 3");
    bench.press("up");
    let chosen = Some(folder.join("lamp_2.glb"));
    assert_eq!(bench.chosen(), chosen);

    say.try_send(names(&["a_lamp.glb", "lamp.glb", "stool.glb"]))
        .unwrap();
    bench.settle();
    assert_eq!(bench.names(), ["lamp", "lamp_2", "a_lamp", "b_lamp"]);
    assert_eq!(
        (bench.chosen(), bench.count()),
        (chosen, "Reading 6".into())
    );

    // More may come: that there is nothing is only said at the end.
    bench.write(" oak");
    assert!(bench.names().is_empty() && !bench.sees("nothing-found"));
    drop(say);
    bench.settle();
    assert!(bench.sees("nothing-found"));
    assert_eq!(bench.count(), "0");
}

#[gpui_kit::test]
fn a_search_survives_a_change_of_tab(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["desk.glb", "lamp.glb", "old_lamp.glb"]);
    bench.open(&folder);
    bench.press("ctrl-f");
    bench.write("lamp");
    let other = folder.join("old_lamp.glb");
    bench.click(&format!("model-{}", other.display()));
    bench.press("enter");
    assert_eq!(bench.tabs(), (vec!["old_lamp".to_owned()], 1));
    assert!(!bench.is_finding() && !bench.sees("models"));

    bench.press("ctrl-tab");
    assert_eq!(bench.tabs().1, 0);
    assert!(bench.is_in_list());
    assert_eq!(bench.chosen(), Some(other));
    assert_eq!(bench.typed(), "lamp");
    assert_eq!(bench.names(), ["lamp", "old_lamp"]);

    // The search is asked for from the tab of a model: the library comes back.
    for key in ["ctrl-f", "/"] {
        bench.press("ctrl-tab");
        assert_eq!(bench.tabs().1, 1);
        bench.press(key);
        assert_eq!(bench.tabs().1, 0, "{key}");
        assert!(bench.is_finding(), "{key}");
        assert_eq!(bench.typed(), "lamp");
    }

    // What the field holds is replaced by what is typed.
    bench.write("desk");
    assert_eq!(bench.typed(), "desk");
    assert_eq!(bench.names(), ["desk"]);

    let next = bench.folder("next", &["stool.glb"]);
    bench.open(&next);
    assert_eq!(
        (bench.typed(), bench.names()),
        ("".into(), vec!["stool".into()])
    );
}

#[gpui_kit::test]
fn nothing_found_offers_what_does(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let files = ["chair.glb", "wood/chair_2.glb", "wood/desk.glb"];
    let folder = bench.folder("opened", &files);
    bench.open(&folder);
    let chosen = bench.chosen();
    bench.press("ctrl-f");
    bench.write("chair wood velvet");
    assert!(bench.names().is_empty());
    assert_eq!(bench.count(), "0");
    let said = bench.label("nothing-found");
    assert_eq!(said, "\u{201c}chair wood velvet\u{201d} is not in opened");
    // Each word alone, but for the one that finds nothing.
    assert_eq!(bench.label("alone-0"), "chair  2");
    assert_eq!(bench.label("alone-1"), "wood  2");
    assert!(!bench.sees("alone-2"));
    assert_eq!(bench.chosen(), chosen);

    bench.click("alone-1");
    assert_eq!(bench.typed(), "wood");
    assert_eq!(bench.names(), ["chair_2", "desk"]);
    assert!(bench.is_finding() && !bench.sees("nothing-found"));

    // A word that is looked for alone is not offered again.
    bench.press("ctrl-f");
    bench.write("velvet");
    assert!(bench.sees("nothing-found") && !bench.sees("alone-0"));
    bench.click("empty-search");
    assert_eq!((bench.typed(), bench.count()), ("".into(), "3".into()));
    assert!(bench.is_finding());
}

#[gpui_kit::test]
fn the_list_can_be_searched_with_the_keys_alone(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let names: Vec<_> = (0..40).map(|index| format!("m{index:02}.glb")).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let folder = bench.folder("opened", &names);
    fs::copy(demo().join("chair_simple.glb"), folder.join("a4.glb")).unwrap();
    bench.open(&folder);
    bench.wait("the picture", |bench| bench.draws() > 0);
    let named = |bench: &Bench| {
        let view = |library: &Library, cx: &App| library.view.read(cx).pose.named();
        bench.library.read_with(&bench.cx, view)
    };
    let before = named(&bench);

    // The keys of the picture are letters like others there.
    bench.press("/");
    assert!(bench.is_finding());
    assert_eq!(bench.typed(), "");
    bench.write("4se/");
    assert_eq!((bench.typed(), named(&bench)), ("4se/".into(), before));

    // Escape empties the field, then goes back to the list.
    bench.press("escape");
    assert_eq!(bench.typed(), "");
    assert!(bench.is_finding());
    bench.press("escape");
    assert!(bench.is_in_list());

    // The arrows move in what is found, and the field keeps the keyboard.
    bench.press("ctrl-f");
    bench.write("m1");
    let at = |name: &str| Some(folder.join(name));
    assert_eq!(bench.chosen(), at("a4.glb"));
    bench.press("enter");
    assert_eq!(bench.chosen(), at("m10.glb"));
    assert_eq!(bench.tabs(), (vec!["m10".to_owned()], 1));
    bench.press("ctrl-f");
    for (key, name) in [
        ("down", "m11.glb"),
        ("down", "m12.glb"),
        ("up", "m11.glb"),
        // Those of the text.
        ("home", "m11.glb"),
        ("end", "m11.glb"),
        ("pagedown", "m19.glb"),
        ("pageup", "m10.glb"),
    ] {
        bench.press(key);
        assert_eq!(bench.chosen(), at(name), "{key}");
        assert!(bench.is_finding(), "{key}");
    }
    assert_eq!(bench.typed(), "m1");

    // From the list, Escape empties the field and stays there. The button of a new script is
    // on the way.
    for _ in 0..2 {
        bench.press("tab");
    }
    assert!(bench.is_in_list());
    bench.press("escape");
    assert_eq!(bench.typed(), "");
    assert!(bench.is_in_list());

    // What is offered is reached too: an empty list is not on the way.
    bench.press("/");
    bench.write("m2 oak");
    for key in ["tab", "tab", "enter"] {
        bench.press(key);
    }
    assert_eq!(bench.typed(), "m2");
    assert_eq!(bench.names().len(), 10);
    assert!(bench.is_finding());
}

#[gpui_kit::test]
fn a_long_list_is_searched_without_being_built(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let (say, folder) = bench.slow_folder();
    let names = (0..20_000).map(|index| format!("set{}/m{index:05}.glb", index % 300));
    say.try_send(found(&folder, names)).unwrap();
    drop(say);
    bench.settle();
    bench.press("end");
    // Of the last category, by its name.
    let last = folder.join("set99/m19899.glb");
    assert_eq!(bench.chosen(), Some(last.clone()));

    bench.press("ctrl-f");
    bench.write("set");
    assert_eq!(bench.count(), "20,000");
    assert_eq!(bench.read(|library| library.rows.searches), 3);
    // The best are in sight, not where the list was.
    assert_eq!(bench.read(|library| library.list.scrolled()), 0.0);
    let built = |bench: &Bench| bench.read(|library| library.built);
    let before = built(&bench);
    bench.cx.update(|window, _| window.refresh());
    bench.cx.run_until_parked();
    let once = built(&bench) - before;
    assert!(once <= 600 / ROW as usize + 4, "{once} rows");

    // Once the field is empty, the chosen one is in sight again.
    bench.press("escape");
    assert!(bench.sees(&format!("model-{}", last.display())));
}

/// A folder of boxes, the first of which is shown.
fn chairs(names: &[&str], cx: &mut TestAppContext) -> (Bench, Reader, PathBuf) {
    let (loader, reader) = reader();
    let mut bench = bench_with(loader, cx);
    // GPUI tells of a focus that leaves only in an active window.
    bench.cx.update(|window, _| window.activate_window());
    bench.calm(true);
    for name in names {
        reader.open(name, End::Give);
    }
    let files: Vec<_> = names.iter().map(|name| format!("{name}.glb")).collect();
    let files: Vec<_> = files.iter().map(String::as_str).collect();
    let folder = bench.folder("opened", &files);
    bench.open(&folder);
    reader.begins(names[0]);
    reader.answers_and_settles(&mut bench);
    assert_eq!(bench.shown().as_deref(), Some(names[0]));
    (bench, reader, folder)
}

impl Reader {
    /// Goes to another model, or to another tab, and waits for its picture.
    fn after(&self, bench: &mut Bench, act: impl FnOnce(&mut Bench)) {
        act(bench);
        self.answers_and_settles(bench);
    }

    fn press(&self, bench: &mut Bench, key: &str) {
        self.after(bench, |bench| bench.press(key));
    }
}

#[gpui_kit::test]
fn opening_a_model_keeps_its_camera(cx: &mut TestAppContext) {
    let (mut bench, reader, folder) = chairs(&["a", "b"], cx);
    for key in ["4", "right", "+", "l"] {
        bench.press(key);
    }
    let before = bench.looks();
    assert_eq!(bench.named(), None);

    bench.calm(false);
    bench.double_click(&format!("model-{}", folder.join("a.glb").display()));
    for step in 0..4 {
        bench.pass(50);
        assert_eq!(bench.looks(), before);
        assert_eq!(bench.shown().as_deref(), Some("a"));
        assert!(!bench.sees("coming") && bench.told().is_none());
        // It slides: it is not gone at once.
        assert!(bench.sees("models"), "{step}");
    }
    bench.settle();
    assert_eq!(bench.tabs(), (vec!["a".to_owned()], 1));
    assert_eq!(bench.looks(), before);
    assert!(!bench.sees("models"));
    // It is the same model: it was not even asked for.
    assert!(reader.woken.try_recv().is_err() && reader.begun.try_recv().is_err());
    // Behind, it is still the chosen one.
    assert_eq!(bench.chosen(), Some(folder.join("a.glb")));

    // The keys are for the picture at once.
    bench.calm(true);
    bench.press("up");
    assert_ne!(bench.looks(), before);
    // The library was left as it was.
    reader.press(&mut bench, "ctrl-tab");
    assert_eq!(bench.tabs().1, 0);
    assert_eq!(bench.looks(), before);
    assert!(bench.sees("models"));
}

#[gpui_kit::test]
fn a_model_already_opened_is_shown_not_opened_twice(cx: &mut TestAppContext) {
    let (mut bench, reader, folder) = chairs(&["a", "b"], cx);
    bench.press("enter");
    bench.press("4");
    let opened = (vec!["a".to_owned()], 1);
    assert_eq!(bench.tabs(), opened);

    reader.press(&mut bench, "ctrl-tab");
    assert_eq!(bench.named(), Some(View::ThreeQuarters));
    reader.press(&mut bench, "enter");
    assert_eq!(bench.tabs(), opened);
    assert_eq!(bench.named(), Some(View::Back));

    reader.press(&mut bench, "ctrl-tab");
    let row = format!("model-{}", folder.join("a.glb").display());
    reader.after(&mut bench, |bench| bench.double_click(&row));
    assert_eq!(bench.tabs(), opened);
    assert_eq!(bench.named(), Some(View::Back));
}

#[gpui_kit::test]
fn closing_a_tab_goes_back_to_the_one_before(cx: &mut TestAppContext) {
    let (mut bench, reader, folder) = chairs(&["a", "b", "c"], cx);
    bench.press("enter");
    for name in ["b", "c"] {
        reader.press(&mut bench, "ctrl-shift-tab");
        while bench.tabs().1 != 0 {
            reader.press(&mut bench, "ctrl-shift-tab");
        }
        reader.press(&mut bench, "down");
        bench.press("enter");
        assert_eq!(bench.shown().as_deref(), Some(name));
    }
    let names = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(bench.tabs(), (names(&["a", "b", "c"]), 3));

    // Not to its neighbour.
    reader.after(&mut bench, |bench| bench.click_tab("tabs-1"));
    assert_eq!(bench.shown().as_deref(), Some("a"));
    reader.press(&mut bench, "ctrl-w");
    assert_eq!(bench.tabs(), (names(&["b", "c"]), 2));
    assert_eq!(bench.shown().as_deref(), Some("c"));
    bench.press("4");
    assert_eq!(bench.named(), Some(View::Back));

    // One that is not shown leaves the others as they are.
    let (at, button) = (bench.on_tab("tabs-2"), MouseButton::Middle);
    bench.cx.simulate_mouse_down(at, button, Modifiers::none());
    bench.cx.simulate_mouse_up(at, button, Modifiers::none());
    bench.settle();
    assert_eq!(bench.tabs(), (names(&["c"]), 1));
    bench.press("2");
    assert_eq!(bench.named(), Some(View::Front));

    // By the cross, to the library: its list has the keys.
    reader.after(&mut bench, |bench| bench.click("tabs-3-close"));
    assert_eq!(bench.tabs(), (names(&[]), 0));
    reader.press(&mut bench, "up");
    assert_eq!(bench.chosen(), Some(folder.join("b.glb")));
    // The library stays.
    bench.press("ctrl-w");
    assert_eq!(bench.tabs(), (names(&[]), 0));
}

#[gpui_kit::test]
fn each_tab_keeps_its_own_camera_and_light(cx: &mut TestAppContext) {
    let (mut bench, reader, _) = chairs(&["a", "b"], cx);
    let library = bench.looks();
    bench.press("enter");
    for key in ["2", "left", "+", "l"] {
        bench.press(key);
    }
    let first = bench.looks();

    reader.press(&mut bench, "ctrl-tab");
    assert_eq!(bench.looks(), library);
    reader.press(&mut bench, "down");
    bench.press("enter");
    for key in ["3", "up", "shift-l"] {
        bench.press(key);
    }
    let second = bench.looks();
    assert!(first != second && first.1 != second.1);

    for (tab, name, looks) in [("tabs-1", "a", first), ("tabs-2", "b", second)] {
        reader.after(&mut bench, |bench| bench.click_tab(tab));
        assert_eq!(bench.shown().as_deref(), Some(name));
        assert_eq!(bench.looks(), looks);
    }
    reader.after(&mut bench, |bench| bench.click_tab("tabs-library"));
    assert_eq!(bench.looks(), library);
}

#[gpui_kit::test]
fn tabs_are_opened_changed_and_closed_by_the_keyboard(cx: &mut TestAppContext) {
    let (mut bench, reader, _) = chairs(&["a", "b"], cx);
    // What the keys of the picture do right after each change.
    let answers = |bench: &mut Bench, key: &str, view: View| {
        bench.press(key);
        assert_eq!(bench.named(), Some(view));
    };
    bench.press("enter");
    assert_eq!(bench.tabs().1, 1);
    answers(&mut bench, "4", View::Back);
    reader.press(&mut bench, "ctrl-tab");
    assert_eq!(bench.tabs().1, 0);
    // The list has the keyboard again.
    reader.press(&mut bench, "down");
    bench.press("enter");
    assert_eq!((bench.tabs().1, bench.shown().as_deref()), (2, Some("b")));
    answers(&mut bench, "2", View::Front);
    for (key, tab) in [
        ("ctrl-shift-tab", 1),
        ("ctrl-pagedown", 2),
        ("ctrl-pageup", 1),
        ("ctrl-pageup", 0),
        // Round the ends.
        ("ctrl-pageup", 2),
    ] {
        reader.press(&mut bench, key);
        assert_eq!(bench.tabs().1, tab, "{key}");
    }
    answers(&mut bench, "3", View::Right);

    // The row of the tabs is before the picture, and keeps the keyboard.
    bench.press("shift-tab");
    for (key, tab) in [("left", 1), ("home", 0), ("end", 2), ("left", 1)] {
        reader.press(&mut bench, key);
        assert_eq!(bench.tabs().1, tab, "{key}");
    }
    answers(&mut bench, "5", View::Left);
    reader.press(&mut bench, "delete");
    assert_eq!(bench.tabs(), (vec!["b".to_owned()], 1));
    answers(&mut bench, "6", View::Top);
    reader.press(&mut bench, "ctrl-w");
    assert_eq!(bench.tabs(), (Vec::new(), 0));
    answers(&mut bench, "2", View::Front);
}

/// The model is not read yet, then it cannot be.
#[gpui_kit::test]
fn a_tab_may_be_opened_before_its_model_is_there(cx: &mut TestAppContext) {
    let (mut bench, reader, _) = chairs(&["a"], cx);
    let folder = bench.folder("other", &["b.glb", "c.glb"]);
    bench.open(&folder);
    reader.begins("b");
    bench.press("enter");
    assert_eq!(bench.tabs(), (vec!["b".to_owned()], 1));
    assert!(bench.sees("coming"));
    reader.open("b", End::Fail(ReadErrorKind::Damaged));
    reader.answers_and_settles(&mut bench);
    assert!(bench.sees("not-shown"));

    // Another one is chosen in the library, and the page is only in the tab.
    reader.press(&mut bench, "ctrl-tab");
    reader.open("c", End::Give);
    reader.press(&mut bench, "down");
    assert!(!bench.sees("not-shown"));
    assert_eq!(bench.mark("b"), Some(Mark::Unreadable));
    reader.press(&mut bench, "ctrl-tab");
    assert!(bench.sees("not-shown"));
    reader.open("b", End::Give);
    reader.after(&mut bench, |bench| bench.click("read-again"));
    assert_eq!(bench.shown().as_deref(), Some("b"));
    assert_eq!(bench.mark("b"), None);
    assert_eq!(bench.chosen(), Some(folder.join("c.glb")));
}

#[gpui_kit::test]
fn opening_another_folder_closes_the_tabs(cx: &mut TestAppContext) {
    let (mut bench, reader, _) = chairs(&["a"], cx);
    let library = bench.looks();
    bench.press("enter");
    bench.press("l");
    let other = bench.folder("other", &["a.glb"]);
    bench.open(&other);
    reader.answers_and_settles(&mut bench);
    assert_eq!(bench.tabs(), (Vec::new(), 0));
    assert_eq!(bench.shown().as_deref(), Some("a"));
    assert_eq!(bench.looks(), library);
    // The keys are for the list.
    bench.press("enter");
    assert_eq!(bench.tabs().1, 1);
}

#[gpui_kit::test]
fn a_number_being_typed_does_not_go_to_another_tab(cx: &mut TestAppContext) {
    let (mut bench, reader, _) = chairs(&["a"], cx);
    let eyes = |bench: &Bench| {
        let eyes = |library: &Library, cx: &App| library.view.read(cx).pose.eyes();
        bench.library.read_with(&bench.cx, eyes)
    };
    bench.press("e");
    let before = eyes(&bench);
    bench.press("enter");
    bench.click("eye-height-text");
    bench.press("ctrl-a");
    bench.cx.update(|window, cx| window.input("3", cx));
    reader.press(&mut bench, "ctrl-tab");
    assert_eq!(eyes(&bench), before);
    bench.press("4");
    assert_eq!(bench.named(), Some(View::Back));
}
