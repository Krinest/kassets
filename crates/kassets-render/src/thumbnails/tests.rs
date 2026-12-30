//! No time decides of a result: the maker stops at a model that is shut until the test opens it,
//! and the date is the one the test says. The delays are only there for a test that fails to end.

use std::fs;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Instant;

use tempfile::TempDir;

use super::*;

const TOO_LONG: Duration = Duration::from_secs(60);
const LARGE: u64 = 1 << 40;
const A_DAY: Duration = Duration::from_secs(25 * 60 * 60);

/// What becomes of a model that is made.
#[derive(Clone, Copy)]
enum End {
    /// A picture of this grey.
    Grey(u8),
    /// One that weighs more once kept.
    Noise,
    Shapeless,
    Unreadable,
    Failed,
    Panic,
    DeviceLost,
}

#[derive(Default)]
struct Script {
    shut: HashSet<String>,
    ends: HashMap<String, End>,
    /// The pictures are made without a size, as they were before sizes were kept.
    is_old: bool,
    /// The models that were only measured.
    measured: Vec<String>,
}

/// What the test and the maker share.
#[derive(Default)]
struct Stage {
    script: Mutex<Script>,
    changed: Condvar,
}

impl Stage {
    fn shut(&self, name: &str) {
        self.script.lock().unwrap().shut.insert(name.to_owned());
    }

    fn open(&self, name: &str) {
        self.script.lock().unwrap().shut.remove(name);
        self.changed.notify_all();
    }

    fn end(&self, name: &str, end: End) {
        let mut script = self.script.lock().unwrap();
        script.ends.insert(name.to_owned(), end);
    }

    fn is_old(&self, is_old: bool) {
        self.script.lock().unwrap().is_old = is_old;
    }

    /// The names of the models that were measured since the last time.
    fn measured(&self) -> Vec<String> {
        mem::take(&mut self.script.lock().unwrap().measured)
    }

    fn pass(&self, name: &str) -> End {
        let script = self.script.lock().unwrap();
        let is_shut = |script: &mut Script| script.shut.contains(name);
        let waited = self.changed.wait_timeout_while(script, TOO_LONG, is_shut);
        let (script, waited) = waited.unwrap();
        assert!(!waited.timed_out(), "{name} is never opened");
        script.ends.get(name).copied().unwrap_or(End::Grey(100))
    }
}

/// A model `chair` is made of the files `chair.…` beside it.
struct Actor {
    stage: Arc<Stage>,
    begin: mpsc::Sender<String>,
}

impl Maker for Actor {
    fn make(
        &mut self,
        _: &Folder,
        path: &Path,
        textures: Filter,
        go_on: &dyn Fn() -> bool,
    ) -> Made {
        let model = name(path);
        self.begin.send(model.clone()).unwrap();
        let mut files: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|file| name(file).starts_with(&format!("{model}.")))
            .collect();
        files.sort();
        let sources = Sources {
            files,
            ..Sources::default()
        };
        let end = self.stage.pass(&model);
        if !go_on() {
            return Made::GivenUp;
        }
        let pixels = 0..WIDTH * HEIGHT;
        let picture = |rgba: Vec<u8>| {
            let picture = Picture {
                width: WIDTH,
                height: HEIGHT,
                rgba,
            };
            let is_old = self.stage.script.lock().unwrap().is_old;
            let size = (!is_old).then(|| size_of(path));
            Made::Right(Thumbnail::Picture(Arc::new(picture)), size, sources.clone())
        };
        match end {
            End::Grey(grey) if textures == Filter::Sharp => picture(
                pixels
                    .flat_map(|_| [grey / 2, grey / 2, grey / 2, 255])
                    .collect(),
            ),
            End::Grey(grey) => picture(pixels.flat_map(|_| [grey, grey, grey, 255]).collect()),
            End::Noise => {
                let noise = |at: u32| (at.wrapping_mul(2_654_435_761) >> 24) as u8;
                let pixel = |at| [noise(at), noise(at), noise(at), 255];
                picture(pixels.flat_map(pixel).collect())
            }
            End::Shapeless => Made::Right(
                Thumbnail::unshown(Reason::AnimationOnly, "it only moves"),
                None,
                sources.clone(),
            ),
            End::Unreadable => Made::Right(
                Thumbnail::unshown(Reason::Unreadable, "it is cut"),
                None,
                sources.clone(),
            ),
            End::Failed => Made::Failed("no memory left".to_owned()),
            End::Panic => panic!("no luck with {model}"),
            End::DeviceLost => Made::DeviceLost,
        }
    }

    fn measure(
        &mut self,
        _: &Folder,
        path: &Path,
        go_on: &dyn Fn() -> bool,
    ) -> Option<Option<Measures>> {
        let model = name(path);
        let end = self.stage.pass(&model);
        if !go_on() {
            return None;
        }
        self.stage.script.lock().unwrap().measured.push(model);
        assert!(!matches!(end, End::Panic), "no luck");
        Some((!matches!(end, End::Failed)).then(|| Measures {
            size: Some(size_of(path)),
            placed: Vec::new(),
            kind: None,
            standalone: false,
        }))
    }
}

/// A model is as many metres high as its file has bytes.
fn size_of(path: &Path) -> Size {
    Size {
        width: 1.0,
        depth: 0.5,
        height: fs::metadata(path).map_or(0.0, |about| about.len() as f64),
    }
}

fn name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

/// What stays when a window is closed: the folder, the cache and the date.
struct Home {
    home: TempDir,
    now: Arc<Mutex<SystemTime>>,
    stage: Arc<Stage>,
    limit: u64,
}

impl Home {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join("models")).unwrap();
        Self {
            home,
            now: Arc::new(Mutex::new(SystemTime::now())),
            stage: Arc::default(),
            limit: LARGE,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        let models = fs::canonicalize(self.home.path().join("models")).unwrap();
        models.join(name)
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.path(name), text).unwrap();
    }

    /// The models of these names, made if they are not there.
    fn models(&self, names: &[&str]) -> Vec<PathBuf> {
        for name in names {
            if !self.path(name).exists() {
                self.write(name, name);
            }
        }
        names.iter().map(|name| self.path(name)).collect()
    }

    fn cache(&self) -> PathBuf {
        self.home.path().join("cache/kassets/thumbnails")
    }

    /// The files of the cache, by their size.
    fn kept(&self) -> Vec<(PathBuf, u64)> {
        let folder = self.cache().join(VERSION.to_string());
        let files = fs::read_dir(folder).into_iter().flatten();
        files
            .map(|file| {
                let file = file.unwrap();
                (file.path(), file.metadata().unwrap().len())
            })
            .collect()
    }

    fn a_day_later(&self) {
        *self.now.lock().unwrap() += A_DAY;
    }

    /// A window on the folder.
    fn window(&self) -> Window<'_> {
        self.window_with(LARGE)
    }

    fn window_with(&self, memory: u64) -> Window<'_> {
        let now = self.now.clone();
        let cache = Cache::new(self.cache(), self.limit, move || *now.lock().unwrap());
        let (begin, begun) = mpsc::channel();
        let (wake, woken) = mpsc::channel();
        let actor = Actor {
            stage: self.stage.clone(),
            begin,
        };
        let wake = move || {
            let _ = wake.send(());
        };
        let thumbnails = Thumbnails::with_maker(Some(cache), memory, actor, wake).unwrap();
        let window = Window {
            home: self,
            thumbnails,
            begun,
            woken,
        };
        window.open();
        window
    }
}

struct Window<'a> {
    home: &'a Home,
    thumbnails: Thumbnails,
    /// The names of the models whose making begins.
    begun: Receiver<String>,
    woken: Receiver<()>,
}

impl Window<'_> {
    /// As after a change in the folder.
    fn open(&self) {
        let folder = Folder::open(&self.home.path("")).unwrap();
        self.thumbnails.open(&folder);
    }

    fn see(&self, names: &[&str]) {
        self.thumbnails.in_sight(&self.home.models(names));
    }

    fn next_begun(&self) -> String {
        self.begun.recv_timeout(TOO_LONG).expect("nothing is made")
    }

    fn get(&self, name: &str) -> Option<Thumbnail> {
        self.thumbnails.get(&self.home.path(name))
    }

    fn height(&self, name: &str) -> Option<f64> {
        let size = self.thumbnails.size(&self.home.path(name));
        size.map(|size| size.height)
    }

    /// Waits until nothing is left to do.
    fn settle(&self) {
        self.until("something is still to be done", |state| {
            let is_busy = |known: &Known| matches!(known.step, Step::Looking | Step::Making);
            let lists = [&state.sight, &state.others];
            state.touched.is_empty()
                && !state.is_finding
                && lists.iter().all(|list| list.to_look.is_empty())
                && lists.iter().all(|list| list.to_make.is_empty())
                && !state.known.values().any(is_busy)
        });
    }

    fn until(&self, what: &str, is_so: impl Fn(&State) -> bool) {
        let start = Instant::now();
        while !is_so(&self.thumbnails.shared.lock()) {
            assert!(start.elapsed() < TOO_LONG, "{what}");
            thread::yield_now();
        }
    }

    /// The names of the models that were made since the last time, once all is done.
    fn made(&self) -> Vec<String> {
        self.settle();
        self.begun.try_iter().collect()
    }

    /// The grey of a picture, a little changed by its file.
    fn grey(&self, name: &str) -> u8 {
        match self.get(name) {
            Some(Thumbnail::Picture(picture)) => {
                assert_eq!((picture.width, picture.height), (WIDTH, HEIGHT));
                picture.rgba[0]
            }
            other => panic!("{name} has no picture: {other:?}"),
        }
    }

    fn sentence(&self, name: &str) -> String {
        match self.get(name) {
            Some(Thumbnail::Unshown { reason, what }) => {
                assert_eq!(reason, Reason::Unreadable);
                what.to_string()
            }
            other => panic!("{name} is shown: {:?}", other.is_some()),
        }
    }

    fn device_comes_back(&self) {
        self.thumbnails.shared.lock().drawable = true;
        self.thumbnails.shared.changed.notify_all();
    }
}

fn is_near(a: u8, b: u8) -> bool {
    a.abs_diff(b) <= 2
}

#[test]
fn a_picture_is_made_once() {
    let home = Home::new();
    home.stage.end("chair", End::Grey(180));
    let window = home.window();
    assert_eq!(window.get("chair"), None);
    home.stage.shut("chair");
    window.see(&["chair"]);
    // It is told that it begins, then that it is there.
    window.woken.recv_timeout(TOO_LONG).unwrap();
    let is_being_made = || window.thumbnails.is_being_made(&home.path("chair"));
    assert!(is_being_made());
    home.stage.open("chair");
    window.woken.recv_timeout(TOO_LONG).unwrap();
    assert!(!is_being_made());
    assert!(is_near(window.grey("chair"), 180));
    assert_eq!(window.made(), ["chair"]);

    assert_eq!(window.height("chair"), Some(5.0));

    // Seen again, then after the folder was opened again.
    window.see(&[]);
    window.see(&["chair"]);
    assert_eq!(window.made(), [] as [&str; 0]);
    window.open();
    assert_eq!(window.made(), [] as [&str; 0]);
    drop(window);

    // At the next start, it comes from the disk. So does one that no longer fits in memory.
    let window = home.window_with(1);
    for _ in 0..2 {
        window.see(&["chair"]);
        window.settle();
        assert!(is_near(window.grey("chair"), 180));
        window.see(&["table"]);
        window.settle();
        assert_eq!(window.get("chair"), None);
        // Its size takes no room, and stays.
        assert_eq!(window.height("chair"), Some(5.0));
    }
    assert_eq!(window.made(), ["table"]);
}

#[test]
fn a_picture_without_a_size_gets_one() {
    let home = Home::new();
    home.stage.is_old(true);
    let models = home.models(&["box", "stool"]);
    let window = home.window();
    window.see(&["box", "stool"]);
    assert_eq!(window.made(), ["box", "stool"]);
    assert_eq!(window.height("box"), None);
    drop(window);

    // The picture is there while the model is read, and is not said to be made.
    home.stage.is_old(false);
    home.stage.shut("box");
    let window = home.window();
    window.see(&["box"]);
    window.until("it is not measured", |state| {
        let mut known = state.known.values();
        known.any(|known| known.step == Step::Making)
    });
    assert!(is_near(window.grey("box"), 100));
    assert_eq!(window.height("box"), None);
    assert!(!window.thumbnails.is_being_made(&home.path("box")));
    // One out of sight gets its own too.
    window.thumbnails.in_folder(&models);
    home.stage.open("box");
    assert_eq!(window.made(), [] as [&str; 0]);
    assert_eq!(home.stage.measured(), ["box", "stool"]);
    assert_eq!(window.height("box"), Some(3.0));
    assert_eq!(window.height("stool"), Some(5.0));
    assert!(is_near(window.grey("box"), 100));
    drop(window);

    // They are kept, and known without being in sight.
    let window = home.window();
    window.thumbnails.in_folder(&models);
    assert_eq!(window.made(), [] as [&str; 0]);
    assert_eq!(window.height("stool"), Some(5.0));
    assert_eq!(home.stage.measured(), [] as [&str; 0]);
}

#[test]
fn a_picture_whose_size_is_not_found_stays() {
    let home = Home::new();
    home.stage.is_old(true);
    let window = home.window();
    window.see(&["box", "chair", "stool"]);
    assert_eq!(window.made(), ["box", "chair", "stool"]);
    drop(window);

    home.stage.is_old(false);
    home.stage.end("box", End::Failed);
    home.stage.end("stool", End::Panic);
    home.stage.end("chair", End::Grey(200));
    home.stage.shut("chair");
    let window = home.window();
    window.see(&["box", "stool", "chair"]);
    window.until("the chair is not measured", |state| {
        let known = state.known.get(home.path("chair").as_path());
        known.is_some_and(|known| known.step == Step::Making)
    });
    // Saved meanwhile, it is not the one of the picture any more: another picture is made.
    home.write("chair", "another chair");
    home.stage.open("chair");
    assert_eq!(window.made(), ["chair"]);
    assert!(is_near(window.grey("chair"), 200));
    assert_eq!(window.height("chair"), Some(13.0));
    assert!(is_near(window.grey("box"), 100));
    assert!(is_near(window.grey("stool"), 100));
    assert_eq!(window.height("box"), None);
    // It was looked for once.
    window.see(&[]);
    window.see(&["box"]);
    assert_eq!(window.made(), [] as [&str; 0]);
    assert_eq!(home.stage.measured(), ["box", "stool", "chair"]);
}

#[test]
fn each_way_to_see_textures_has_its_pictures() {
    let home = Home::new();
    let window = home.window();
    window.see(&["chair", "lamp"]);
    assert_eq!(window.made(), ["chair", "lamp"]);
    let smooth = home.kept();

    // The one from before is there until the new one is.
    home.stage.shut("chair");
    window.thumbnails.draw_textures(Filter::Sharp);
    assert_eq!(window.next_begun(), "chair");
    assert!(is_near(window.grey("chair"), 100));
    home.stage.open("chair");
    assert_eq!(window.made(), ["lamp"]);
    assert!(is_near(window.grey("chair"), 50) && is_near(window.grey("lamp"), 50));

    // Those of both are kept: nothing is made to go back, nor at the next start.
    assert_eq!(home.kept().len(), 4);
    assert!(smooth.iter().all(|file| home.kept().contains(file)));
    window.thumbnails.draw_textures(Filter::Smooth);
    assert_eq!(window.made(), [] as [&str; 0]);
    assert!(is_near(window.grey("chair"), 100));
    drop(window);
    let window = home.window();
    window.thumbnails.draw_textures(Filter::Sharp);
    window.see(&["chair"]);
    assert_eq!(window.made(), [] as [&str; 0]);
    assert!(is_near(window.grey("chair"), 50));

    // It changes while one is being made: that one is made again.
    home.stage.shut("table");
    window.see(&["table"]);
    assert_eq!(window.next_begun(), "table");
    window.thumbnails.draw_textures(Filter::Smooth);
    home.stage.open("table");
    assert_eq!(window.made(), ["table"]);
    assert!(is_near(window.grey("table"), 100));
}

#[test]
fn a_model_that_changed_gets_a_new_picture() {
    let home = Home::new();
    home.write("chair.wood.png", "wood");
    let window = home.window();
    window.see(&["chair", "table"]);
    assert_eq!(window.made(), ["chair", "table"]);

    // The one from before is there until the new one is.
    home.stage.end("chair", End::Grey(200));
    home.stage.shut("chair");
    home.write("chair", "another chair");
    window.open();
    assert_eq!(window.next_begun(), "chair");
    assert!(is_near(window.grey("chair"), 100));
    home.stage.open("chair");
    assert_eq!(window.made(), [] as [&str; 0]);
    assert!(is_near(window.grey("chair"), 200));

    // A file it is made of, which changes only by its date, then goes. While no window is open too.
    let wood = home.path("chair.wood.png");
    let file = fs::File::options().write(true).open(&wood).unwrap();
    file.set_modified(SystemTime::UNIX_EPOCH).unwrap();
    window.open();
    assert_eq!(window.made(), ["chair"]);
    drop(window);
    fs::remove_file(&wood).unwrap();
    let window = home.window();
    window.see(&["chair", "table"]);
    assert_eq!(window.made(), ["chair"]);
}

#[test]
fn a_file_saved_again_has_only_its_models_made_again() {
    let home = Home::new();
    home.write("chair.wood.png", "wood");
    let window = home.window();
    let all = home.models(&["chair", "lamp", "table"]);
    window.see(&["table"]);
    window.settle();
    window.thumbnails.in_folder(&all);
    assert_eq!(window.made().len(), 3);

    // One that is not in sight is made after the one that is.
    let save = |name: &str| {
        home.write(name, "saved by another tool");
        home.path(name)
    };
    let saved = [save("chair.wood.png"), save("table")];
    // Written just before it is read, it may be another one.
    thread::sleep(Duration::from_millis(50));
    window.thumbnails.look_again(&saved);
    assert_eq!(window.made(), ["table", "chair"]);
    // Told again, and nothing changed.
    window.thumbnails.look_again(&saved);
    assert_eq!(window.made(), [] as [&str; 0]);

    // Saved once more while it is made: the one from before is there until the last is.
    home.stage.end("table", End::Grey(200));
    home.stage.shut("table");
    home.write("table", "one more");
    window.thumbnails.look_again(&saved[1..]);
    assert_eq!(window.next_begun(), "table");
    assert!(is_near(window.grey("table"), 100));
    home.write("table", "and another, longer");
    window.thumbnails.look_again(&saved[1..]);
    home.stage.open("table");
    assert_eq!(window.made(), ["table"]);
    assert!(is_near(window.grey("table"), 200));
}

#[test]
fn a_model_that_left_is_not_made_and_keeps_its_picture() {
    let home = Home::new();
    let window = home.window();
    window.see(&["chair"]);
    assert_eq!(window.made(), ["chair"]);
    let chair = [home.path("chair")];
    window.thumbnails.in_folder(&chair);
    fs::remove_file(&chair[0]).unwrap();
    window.thumbnails.without(&chair);
    window.open();
    assert_eq!(window.made(), [] as [&str; 0]);
    assert!(is_near(window.grey("chair"), 100));

    // It is back, with another one.
    let came = home.models(&["chair", "lamp"]);
    home.write("chair", "not the same");
    window.thumbnails.also(&came);
    window.thumbnails.look_again(&came);
    let mut made = window.made();
    made.sort();
    assert_eq!(made, ["chair", "lamp"]);
}

#[test]
fn a_model_that_changes_while_it_is_read_is_looked_at_again() {
    let home = Home::new();
    home.write("chair.wood.png", "wood");
    let window = home.window();
    for changed in ["chair", "chair.wood.png"] {
        home.stage.shut("chair");
        window.see(&["chair"]);
        assert_eq!(window.next_begun(), "chair");
        home.write(changed, "written while it was read");
        home.stage.open("chair");
        assert_eq!(window.made(), [] as [&str; 0]);
        assert!(is_near(window.grey("chair"), 100));
        // It is not known which one was read. Long enough after, it is.
        thread::sleep(Duration::from_millis(50));
        window.open();
        assert_eq!(window.made(), ["chair"], "{changed}");
        window.open();
        assert_eq!(window.made(), [] as [&str; 0]);
        // For the next one.
        home.write("chair", "one more");
        window.see(&[]);
        window.open();
    }
}

#[test]
fn what_is_in_sight_is_made_first() {
    let home = Home::new();
    home.stage.shut("a");
    let window = home.window();
    let all = home.models(&["a", "b", "c", "d", "e", "f"]);
    window.thumbnails.in_folder(&all);
    assert_eq!(window.next_begun(), "a");
    window.until("the others are not looked at", |state| {
        state.others.to_make.len() == 5
    });
    window.see(&["e", "d"]);
    window.see(&["f", "d"]);
    window.until("they are not looked at", |state| {
        state.sight.to_make.len() == 2
    });
    home.stage.open("a");
    // Those that were in sight for a moment wait for their turn.
    assert_eq!(window.made(), ["f", "d", "b", "c", "e"]);

    // Out of the folder and of the sight, a model is given up.
    home.stage.shut("g");
    window.see(&["g", "h"]);
    assert_eq!(window.next_begun(), "g");
    window.see(&["i"]);
    home.stage.open("g");
    assert_eq!(window.made(), ["i"]);
    assert_eq!(window.get("g"), None);
    // It can be asked for again.
    window.see(&["g"]);
    assert_eq!(window.made(), ["g"]);
}

#[test]
fn another_folder_forgets_what_was_asked_for() {
    let home = Home::new();
    home.stage.shut("a");
    let window = home.window();
    window.see(&["a", "b"]);
    window.thumbnails.in_folder(&home.models(&["a", "b", "c"]));
    assert_eq!(window.next_begun(), "a");
    let other = tempfile::tempdir().unwrap();
    window.thumbnails.open(&Folder::open(other.path()).unwrap());
    home.stage.open("a");
    assert_eq!(window.made(), [] as [&str; 0]);
    assert_eq!(window.get("a"), None);
}

#[test]
fn a_model_that_cannot_be_shown_is_not_tried_again() {
    let home = Home::new();
    home.stage.end("cut", End::Unreadable);
    let window = home.window();
    window.see(&["cut"]);
    assert_eq!(window.made(), ["cut"]);
    assert_eq!(window.sentence("cut"), "it is cut");
    drop(window);

    let window = home.window();
    window.see(&["cut"]);
    assert_eq!(window.made(), [] as [&str; 0]);
    assert_eq!(window.sentence("cut"), "it is cut");

    home.stage.end("cut", End::Grey(50));
    home.write("cut", "whole again");
    window.open();
    assert_eq!(window.made(), ["cut"]);
    assert!(is_near(window.grey("cut"), 50));
}

#[test]
fn a_file_without_a_shape_is_told_from_the_models() {
    let home = Home::new();
    home.stage.end("walk", End::Shapeless);
    let names = ["chair", "walk"];
    let shapeless = |window: &Window, round: &mut Option<u64>| window.thumbnails.shapeless(round);
    let window = home.window();
    let mut round = None;
    assert_eq!(shapeless(&window, &mut round), Some(Vec::new()));
    window.thumbnails.in_folder(&home.models(&names));
    assert_eq!(window.made(), names);
    let walk = Some(vec![home.path("walk")]);
    assert_eq!(shapeless(&window, &mut round), walk);
    assert_eq!(shapeless(&window, &mut round), None);
    drop(window);

    // It is kept, and known without being in sight.
    let window = home.window();
    let mut round = None;
    window.thumbnails.in_folder(&home.models(&names));
    assert_eq!(window.made(), [] as [&str; 0]);
    assert_eq!(shapeless(&window, &mut round), walk);

    home.stage.end("walk", End::Grey(50));
    home.write("walk", "with a shape");
    window.open();
    assert_eq!(window.made(), ["walk"]);
    assert_eq!(shapeless(&window, &mut round), Some(Vec::new()));
}

#[test]
fn a_failure_that_is_not_the_one_of_the_model_is_not_kept() {
    let home = Home::new();
    home.stage.end("large", End::Failed);
    home.stage.end("odd", End::Panic);
    let window = home.window();
    window.see(&["large", "odd", "chair"]);
    assert_eq!(window.made(), ["large", "odd", "chair"]);
    assert_eq!(window.sentence("large"), "no memory left");
    let what = "Kassets failed while reading it: no luck with odd";
    assert_eq!(window.sentence("odd"), what);
    window.see(&["large"]);
    assert_eq!(window.made(), [] as [&str; 0]);
    window.see(&["large", "odd", "chair"]);
    window.open();
    assert_eq!(window.made(), ["large", "odd"]);
}

#[test]
fn a_lost_device_does_not_lose_what_was_asked_for() {
    let home = Home::new();
    home.stage.end("b", End::DeviceLost);
    let window = home.window();
    window.see(&["a", "b", "c"]);
    let names: Vec<_> = (0..2).map(|_| window.next_begun()).collect();
    assert_eq!(names, ["a", "b"]);
    window.until("the device is not lost", |state| !state.drawable);
    home.stage.end("b", End::Grey(30));
    window.device_comes_back();
    assert_eq!(window.made(), ["b", "c"]);
    assert!(is_near(window.grey("b"), 30));

    // One that loses it each time does not take the others with it.
    home.stage.end("bad", End::DeviceLost);
    window.see(&["bad", "d"]);
    for _ in 0..MOST_LOST {
        assert_eq!(window.next_begun(), "bad");
        window.until("the device is not lost", |state| !state.drawable);
        window.device_comes_back();
    }
    assert_eq!(window.made(), ["d"]);
    let what = "the graphics device was lost each time it was drawn";
    assert_eq!(window.sentence("bad"), what);
}

#[test]
fn nothing_is_made_while_the_model_looked_at_is_read() {
    let home = Home::new();
    let window = home.window();
    home.stage.shut("a");
    window.see(&["a", "b"]);
    assert_eq!(window.next_begun(), "a");
    let hold = window.thumbnails.hold();
    let other = window.thumbnails.hold();
    home.stage.open("a");
    drop(hold);
    // It waits between two steps, and is not lost.
    assert!(window.get("a").is_none() && window.begun.try_recv().is_err());
    drop(other);
    assert_eq!(window.made(), ["b"]);
    assert!(window.get("a").is_some());
}

#[test]
fn the_cache_never_grows_past_its_limit() {
    let mut home = Home::new();
    let names: Vec<_> = (0..12).map(|index| format!("model {index}")).collect();
    for name in &names {
        home.stage.end(name, End::Noise);
    }
    let window = home.window();
    window.see(&[&names[0]]);
    window.settle();
    let one = home.kept()[0].1;
    drop(window);
    // Four of them and a half, with the pictures of another version.
    home.limit = one * 9 / 2;
    let before = home.cache().join((VERSION - 1).to_string());
    fs::create_dir(&before).unwrap();
    fs::write(before.join("old"), vec![0; one as usize]).unwrap();
    fs::write(home.cache().join("not ours"), "").unwrap();

    for name in &names[1..] {
        home.a_day_later();
        let window = home.window();
        // The first one is looked at every day.
        window.see(&[&names[0], name]);
        assert_eq!(window.made(), [name.as_str()]);
        assert!(window.get(name).is_some());
        let held: u64 = home.kept().iter().map(|kept| kept.1).sum();
        assert!(held > one && held <= home.limit, "{held} of {}", home.limit);
    }
    assert!(!before.join("old").exists());
    assert!(home.cache().join("not ours").exists());

    // In one go, without a new start.
    let window = home.window();
    let models: Vec<_> = names.iter().map(|name| home.path(name)).collect();
    window.thumbnails.in_folder(&models);
    window.settle();
    let held: u64 = home.kept().iter().map(|kept| kept.1).sum();
    assert!(held > one && held <= home.limit, "{held} of {}", home.limit);
}

#[test]
fn a_cache_deleted_or_damaged_is_made_again() {
    let home = Home::new();
    let window = home.window();
    window.see(&["a"]);
    assert_eq!(window.made(), ["a"]);
    // While the window is open.
    fs::remove_dir_all(home.home.path().join("cache")).unwrap();
    window.see(&["b"]);
    assert_eq!(window.made(), ["b"]);
    assert_eq!(home.kept().len(), 1);
    drop(window);

    let window = home.window();
    window.see(&["a", "b"]);
    assert_eq!(window.made(), ["a"]);
    drop(window);
    for (file, size) in home.kept() {
        let file = fs::File::options().write(true).open(file).unwrap();
        file.set_len(size - 1).unwrap();
    }
    let window = home.window();
    window.see(&["a", "b"]);
    assert_eq!(window.made(), ["a", "b"]);
    drop(window);
    let window = home.window();
    window.see(&["a", "b"]);
    assert_eq!(window.made(), [] as [&str; 0]);
}

#[test]
fn a_cache_that_cannot_be_written_only_loses_the_cache() {
    let home = Home::new();
    // A file where its folder should be.
    fs::write(home.home.path().join("cache"), "").unwrap();
    let window = home.window();
    window.thumbnails.in_folder(&home.models(&["b", "c", "d"]));
    window.see(&["a"]);
    window.until("no picture comes", |state| {
        state.known.values().any(|known| known.thumbnail.is_some())
    });
    window.until("it is not said that nothing is kept", |state| !state.keeps);
    // In memory they are still known, and the others are not made only to be lost.
    window.open();
    window.see(&["a", "d"]);
    let both = ["a", "d"].map(|name| home.path(name));
    window.until("those in sight are not made", |state| {
        let known = |path: &PathBuf| state.known.get(path.as_path());
        let mut both = both.iter().map(known);
        both.all(|known| known.is_some_and(|known| known.thumbnail.is_some()))
    });
    let made: Vec<_> = window.begun.try_iter().collect();
    assert_eq!(made.iter().filter(|name| *name == "a").count(), 1);
}

#[test]
fn nothing_is_written_in_the_opened_folder() {
    let home = Home::new();
    home.stage.end("cut", End::Unreadable);
    home.write("chair.wood.png", "wood");
    let models = home.models(&["chair", "cut"]);
    let look = || {
        let folder = home.path("");
        let mut seen = vec![(folder.clone(), fs::metadata(&folder).unwrap().modified())];
        for entry in fs::read_dir(&folder).unwrap() {
            let entry = entry.unwrap();
            seen.push((entry.path(), entry.metadata().unwrap().modified()));
        }
        seen.sort_by(|a, b| a.0.cmp(&b.0));
        seen.into_iter()
            .map(|(path, date)| (path, date.unwrap()))
            .collect::<Vec<_>>()
    };
    let before = look();
    for _ in 0..2 {
        let window = home.window();
        window.thumbnails.in_sight(&models);
        window.settle();
        assert!(window.get("chair").is_some() && window.get("cut").is_some());
    }
    assert_eq!(look(), before);
    assert_eq!(home.kept().len(), 2);
}

#[test]
fn the_memory_of_the_pictures_is_bounded() {
    let home = Home::new();
    let one = u64::from(WIDTH * HEIGHT * 4);
    let window = home.window_with(one * 2);
    window.see(&["a", "b"]);
    window.settle();
    window.see(&["c"]);
    window.settle();
    // One of those out of sight left.
    let held = ["a", "b"].map(|name| window.get(name).is_some());
    assert_eq!(held.iter().filter(|held| **held).count(), 1);
    assert!(window.get("c").is_some());
    let state = window.thumbnails.shared.lock();
    let pictures = state.known.values().filter_map(|k| k.thumbnail.as_ref());
    assert_eq!(pictures.map(Thumbnail::memory).sum::<u64>(), state.held);
    assert_eq!(state.held, one * 2);
}

#[test]
fn a_picture_made_out_of_sight_waits_on_the_disk() {
    let home = Home::new();
    let window = home.window();
    let models = home.models(&["chair", "lamp", "table"]);
    // Read just after it was written, a model may be another one: its picture would stay in memory.
    thread::sleep(Duration::from_millis(50));
    window.see(&["chair"]);
    window.settle();
    window.thumbnails.in_folder(&models);
    assert_eq!(window.made().len(), 3);
    let one = u64::from(WIDTH * HEIGHT * 4);
    assert_eq!(window.thumbnails.shared.lock().held, one);
    assert_eq!(window.get("table"), None);

    // It is found again, and not made.
    window.see(&["table"]);
    assert_eq!(window.made(), [] as [&str; 0]);
    assert!(is_near(window.grey("table"), 100));
}

#[test]
fn a_picture_in_sight_is_never_let_go() {
    let home = Home::new();
    let window = home.window_with(u64::from(WIDTH * HEIGHT * 4));
    window.see(&["a", "b", "c"]);
    window.settle();
    assert!(["a", "b", "c"].map(|name| window.get(name).is_some()) == [true; 3]);
}

// ---------------------------------------------------------------- those of textures

/// The home of a window that shows textures, whose folder is `models` too.
fn of_textures(home: &Home, limits: Limits) -> (Thumbnails, Receiver<()>) {
    let (wake, woken) = mpsc::channel();
    let wake = move || {
        let _ = wake.send(());
    };
    let thumbnails = Thumbnails::of_textures(Some(home.cache()), limits, wake).unwrap();
    thumbnails.open(&Folder::open(&home.path("")).unwrap());
    (thumbnails, woken)
}

fn wait_for(thumbnails: &Thumbnails, woken: &Receiver<()>, path: &Path) -> Thumbnail {
    let start = Instant::now();
    loop {
        if let Some(thumbnail) = thumbnails.get(path) {
            return thumbnail;
        }
        assert!(start.elapsed() < TOO_LONG, "{} has nothing", name(path));
        let _ = woken.recv_timeout(Duration::from_millis(50));
    }
}

fn paint(path: &Path, (width, height): (u32, u32), rgba: [u8; 4]) {
    let mut picture = png::Encoder::new(fs::File::create(path).unwrap(), width, height);
    picture.set_color(png::ColorType::Rgba);
    let mut picture = picture.write_header().unwrap();
    let pixels = rgba.repeat((width * height) as usize);
    picture.write_image_data(&pixels).unwrap();
}

#[test]
fn a_texture_has_a_small_picture_of_its_shape() {
    let home = Home::new();
    let [wide, small, cut] = ["wide.png", "small.png", "cut.png"].map(|name| home.path(name));
    paint(&wide, (1200, 300), [200, 40, 40, 0]);
    paint(&small, (3, 5), [10, 200, 40, 255]);
    fs::write(&cut, &fs::read(&wide).unwrap()[..60]).unwrap();
    let out = home.home.path().join("elsewhere.png");
    paint(&out, (300, 300), [0, 0, 250, 255]);
    let out = fs::canonicalize(out).unwrap();
    let link = home.path("link.png");
    std::os::unix::fs::symlink(&out, &link).unwrap();

    for time in ["made", "kept"] {
        let (textures, woken) = of_textures(&home, Limits::default());
        textures.in_sight(&[
            wide.clone(),
            small.clone(),
            cut.clone(),
            out.clone(),
            link.clone(),
        ]);
        let shown = |path: &Path| match wait_for(&textures, &woken, path) {
            Thumbnail::Picture(picture) => {
                let [red, green, blue, alpha] = picture.rgba[..4].try_into().unwrap();
                ((picture.width, picture.height), [red, green, blue], alpha)
            }
            other => panic!("{time}: {} has {other:?}", name(path)),
        };
        let expected = [
            (&wide, (150, 37), [200, 40, 40]),
            (&small, (3, 5), [10, 200, 40]),
            (&out, (150, 150), [0, 0, 250]),
        ];
        for (path, size, colour) in expected {
            let (is, seen, alpha) = shown(path);
            assert_eq!((is, alpha), (size, 255), "{time}: {}", name(path));
            let is_near = |(a, b): (u8, u8)| a.abs_diff(b) <= 6;
            assert!(
                seen.into_iter().zip(colour).all(is_near),
                "{time}: {seen:?}"
            );
        }
        // Neither stops the others. The link is one of the folder, and leads out of it.
        for path in [&cut, &link] {
            let thumbnail = wait_for(&textures, &woken, path);
            let is_unreadable = matches!(
                thumbnail,
                Thumbnail::Unshown {
                    reason: Reason::Unreadable,
                    ..
                }
            );
            assert!(is_unreadable, "{time}: {}", name(path));
        }
        assert_eq!(home.kept().len(), 5);
    }
}

#[test]
fn a_texture_that_takes_too_much_memory_is_not_decoded() {
    let home = Home::new();
    let [large, small] = ["large.png", "small.png"].map(|name| home.path(name));
    paint(&large, (400, 400), [9, 9, 9, 255]);
    paint(&small, (20, 20), [9, 9, 9, 255]);
    let limits = Limits {
        memory: 100_000,
        ..Limits::default()
    };
    let (textures, woken) = of_textures(&home, limits);
    textures.in_sight(&[large.clone(), small.clone()]);
    let Thumbnail::Unshown { what, .. } = wait_for(&textures, &woken, &large) else {
        panic!("it is shown");
    };
    assert_eq!(&*what, "its 400 x 400 pixels take too much memory");
    let small = wait_for(&textures, &woken, &small);
    assert!(matches!(small, Thumbnail::Picture(_)));
}
