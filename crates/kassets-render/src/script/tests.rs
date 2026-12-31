//! Real scripts, run for real. The delays are only there for a test that fails to end, and for the
//! dates of files, which follow a clock that is a little late.

use std::fs;
use std::mem;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::Instant;

use kassets_core::changes::Given as Value;
use kassets_core::changes::{
    Changes, Layer, LayerId, Layers, Mask, Said, Settings, Share, Target, Tint,
};
use kassets_core::glam::Vec3;
use tempfile::TempDir;

use super::*;
use crate::prepared::Shape;
use crate::{
    COLOR_FORMAT, Camera, Counted, Driver, Gpu, Loaded, Loader, Noting, Picture, Renderer, Request,
    Scene, Shards, Times, Told, View, Wanted, Wardrobe,
};

const TOO_LONG: Duration = Duration::from_secs(60);
const ENDLESS: &str = "while true do end return ka.model({})";

struct Bench {
    _home: TempDir,
    folder: Folder,
    scripts: Scripts,
    loader: Loader,
    woken: Receiver<()>,
}

/// A script that gives a box so many metres wide.
fn a_box(width: &str) -> String {
    format!(
        "return ka.model({{ version = 1, make = function()
            return ka.part('box', {{ ka.box({width}, 1, 1) }})
        end }})"
    )
}

impl Bench {
    /// A project that is not trusted yet.
    fn new(files: &[(&str, &str)]) -> Self {
        let home = tempfile::tempdir().unwrap();
        let project = home.path().join("project");
        fs::create_dir(&project).unwrap();
        for (name, text) in files {
            fs::write(project.join(name), text).unwrap();
        }
        let state = home.path().join("state");
        let trust = Trust::of(Some(state.as_os_str()), Some(home.path().as_os_str()));
        let scripts = Scripts::new(trust);
        let (wake, woken) = mpsc::channel();
        let wake = move || {
            let _ = wake.send(());
        };
        let loader = Loader::with_scripts(Limits::default(), 1 << 30, scripts.clone(), wake);
        Self {
            folder: Folder::open(&project).unwrap(),
            _home: home,
            scripts,
            loader: loader.unwrap(),
            woken,
        }
    }

    fn trusted(files: &[(&str, &str)]) -> Self {
        let bench = Self::new(files);
        let Unread::Untrusted(project) = bench.error(files[0].0) else {
            panic!("it is not asked");
        };
        bench.scripts.trust(&project).unwrap();
        bench
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.root().join(name)
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.path(name), text).unwrap();
        // One that is read sooner may have changed again since: it would be read twice.
        thread::sleep(Duration::from_millis(50));
    }

    fn answer(&self) -> Result<Loaded, Unread> {
        loop {
            let woken = self.woken.recv_timeout(TOO_LONG);
            woken.expect("no answer comes");
            if let Some(answer) = self.loader.take() {
                return answer;
            }
        }
    }

    fn ask(&self, name: &str) -> Result<Loaded, Unread> {
        self.loader
            .ask(&self.folder, &self.path(name), &With::default());
        self.answer()
    }

    /// Once something changed.
    fn ask_again(&self, name: &str) -> Result<Loaded, Unread> {
        self.loader
            .ask_again(&self.folder, &self.path(name), &With::default());
        self.answer()
    }

    fn error(&self, name: &str) -> Unread {
        self.ask(name).err().expect("a model is given")
    }

    /// Asks for a script that never ends, until it runs.
    fn begin(&self, name: &str) {
        self.loader
            .ask(&self.folder, &self.path(name), &With::default());
        self.until_run_for(Who::Looked);
    }

    fn until_run_for(&self, who: Who) {
        let start = Instant::now();
        let is_running = || {
            let turns = self.scripts.0.lock();
            turns.running.as_ref().map(|(who, _)| *who)
        };
        while is_running() != Some(who) {
            assert!(start.elapsed() < TOO_LONG, "it is not run");
            thread::sleep(Duration::from_millis(1));
        }
    }
}

fn width(read: Result<Loaded, Unread>) -> f32 {
    let loaded = read.unwrap_or_else(|error| panic!("{error}"));
    loaded.prepared.bounds.unwrap().size().x
}

fn script_error(read: Result<Loaded, Unread>) -> ScriptError {
    match read.err().expect("a model is given") {
        Unread::Script(error) => error,
        other => panic!("{other}"),
    }
}

#[test]
fn a_script_runs_only_once_its_project_is_trusted() {
    // It would never end.
    let bench = Bench::new(&[("a.kasset", ENDLESS), ("b.kasset", &a_box("2"))]);
    for name in ["a.kasset", "b.kasset"] {
        let Unread::Untrusted(project) = bench.error(name) else {
            panic!("it is not asked");
        };
        assert_eq!(project.root, bench.folder.root());
        assert!(project.why.is_none() && project.can_be_trusted());
    }
    let Unread::Untrusted(project) = bench.error("b.kasset") else {
        panic!("it is not asked");
    };
    bench.scripts.trust(&project).unwrap();
    assert_eq!(width(bench.ask_again("b.kasset")), 2.0);
    // It is one of this project, not of another folder.
    let gone = bench.error("gone.kasset");
    assert!(gone.is_not_there(), "{gone}");
}

#[test]
fn nothing_runs_without_a_list_of_the_trusted_projects() {
    let bench = Bench::new(&[("a.kasset", &a_box("1"))]);
    let how = How {
        who: Who::Looked,
        with: &With::default(),
        is_stopped: &|| false,
        breaks: false,
    };
    let (path, mut sources) = (bench.path("a.kasset"), Sources::default());
    let read = Scripts::default().read(
        &bench.folder,
        &path,
        &Limits::default(),
        how,
        &mut sources,
        &|| true,
    );
    let Some(Err(Unread::Untrusted(project))) = read else {
        panic!("it ran");
    };
    assert!(!project.can_be_trusted() && project.why.is_some());
}

#[test]
fn a_model_is_made_of_all_that_its_script_used() {
    let asks = a_box("require('./wide')");
    let bench = Bench::trusted(&[("a.kasset", &asks), ("wide.luau", "return 2")]);
    thread::sleep(Duration::from_millis(50));
    let first = bench
        .ask("a.kasset")
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        first.prepared.bounds.unwrap().size(),
        Vec3::new(2.0, 1.0, 1.0)
    );
    // The same one, which was not run again.
    let same = bench
        .ask_again("a.kasset")
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(same.prepared.id, first.prepared.id);

    bench.write("wide.luau", "return 3");
    assert_eq!(width(bench.ask_again("a.kasset")), 3.0);

    // Wrong, it is said once for all, and followed all the same.
    bench.write("wide.luau", "return 3 +");
    let error = script_error(bench.ask_again("a.kasset"));
    assert_eq!(error.kind, ScriptErrorKind::NotUnderstood);
    assert_eq!(error.file, Path::new("wide.luau"));
    assert_eq!(script_error(bench.ask_again("a.kasset")), error);
    let last = bench.loader.last(&bench.folder, &bench.path("a.kasset"));
    assert_eq!(last.unwrap().prepared.bounds.unwrap().size().x, 3.0);
    bench.write("wide.luau", "return 4");
    assert_eq!(width(bench.ask_again("a.kasset")), 4.0);

    // Gone, then back.
    fs::remove_file(bench.path("wide.luau")).unwrap();
    let error = script_error(bench.ask_again("a.kasset"));
    assert_eq!(error.kind, ScriptErrorKind::Unreadable, "{error}");
    bench.write("wide.luau", "return 5");
    assert_eq!(width(bench.ask_again("a.kasset")), 5.0);
}

#[test]
fn a_script_above_the_opened_folder_is_followed_too() {
    let bench = Bench::new(&[("wide.luau", "return 2"), ("kassets.toml", "")]);
    let below = bench.folder.root().join("seats");
    fs::create_dir(&below).unwrap();
    let path = below.join("a.kasset");
    fs::write(&path, a_box("require('../wide')")).unwrap();
    let folder = Folder::open(&below).unwrap();
    let ask = || {
        bench.loader.ask_again(&folder, &path, &With::default());
        bench.answer()
    };
    let Some(Unread::Untrusted(project)) = ask().err() else {
        panic!("it is not asked");
    };
    // What a yes would trust is the whole project.
    assert_eq!(project.root, bench.folder.root());
    bench.scripts.trust(&project).unwrap();
    assert_eq!(width(ask()), 2.0);
    bench.write("wide.luau", "return 3");
    assert_eq!(width(ask()), 3.0);
}

#[test]
fn another_model_asked_for_stops_the_script() {
    let bench = Bench::trusted(&[("a.kasset", ENDLESS), ("b.kasset", &a_box("2"))]);
    bench.begin("a.kasset");
    let start = Instant::now();
    assert_eq!(width(bench.ask("b.kasset")), 2.0);
    // The one before would have taken all the time that a script has.
    let least = kassets_script::Limits::default().time;
    assert!(start.elapsed() < least, "{:?}", start.elapsed());
}

#[test]
fn a_script_stopped_by_hand_stays_so() {
    let bench = Bench::trusted(&[("a.kasset", ENDLESS)]);
    bench.begin("a.kasset");
    bench.loader.stop();
    let error = script_error(bench.answer());
    assert_eq!(error.kind, ScriptErrorKind::Stopped);
    // Something else changed on the disk: it is not run again for that.
    let start = Instant::now();
    assert_eq!(script_error(bench.ask_again("a.kasset")), error);
    let least = kassets_script::Limits::default().time;
    assert!(start.elapsed() < least, "{:?}", start.elapsed());
    // The user asks for it: it is.
    bench.begin("a.kasset");
    bench.loader.stop();
}

#[test]
fn a_script_stopped_before_it_runs_stays_so() {
    let bench = Bench::trusted(&[("a.kasset", ENDLESS), ("b.kasset", &a_box("2"))]);
    let start = Instant::now();
    let with = With::default();
    (bench.loader).ask(&bench.folder, &bench.path("a.kasset"), &with);
    bench.loader.stop();
    let error = script_error(bench.answer());
    assert_eq!(error.kind, ScriptErrorKind::Stopped);
    let least = kassets_script::Limits::default().time;
    assert!(start.elapsed() < least, "{:?}", start.elapsed());
    // Only that one was stopped.
    assert_eq!(width(bench.ask("b.kasset")), 2.0);
}

#[test]
fn a_small_picture_lets_the_model_that_is_looked_at_go_first() {
    let bench = Bench::trusted(&[("a.kasset", ENDLESS), ("b.kasset", &a_box("2"))]);
    let (scripts, folder) = (bench.scripts.clone(), bench.folder.clone());
    let path = bench.path("a.kasset");
    // As a thumbnail asks: it is held as long as a model is read.
    let is_held = Arc::new(Mutex::new(()));
    let holds = is_held.clone();
    let thread = thread::spawn(move || {
        let mut sources = Sources::default();
        let go_on = || {
            let _held = holds.lock();
            true
        };
        let limits = Limits::default();
        let small = How {
            who: Who::Small,
            with: &With::default(),
            is_stopped: &|| false,
            breaks: false,
        };
        let read = scripts.read(&folder, &path, &limits, small, &mut sources, &go_on);
        read.is_none()
    });
    bench.until_run_for(Who::Small);
    let held = is_held.lock().unwrap();
    assert_eq!(width(bench.ask("b.kasset")), 2.0);
    drop(held);
    assert!(thread.join().unwrap(), "it was not given up");
}

const RED_BOX: &str = "\
version = 1
name = \"Red\"
model = \"box.kasset\"

[settings]
width = 2.0
";

const SHELF_OF_ONE: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('shelf', { require('./box.kasset'):make({}, { variant = 'red-1a2b' }) })
end })";

const BOX: &str = "\
return ka.model({
	version = 1,
	settings = { ka.length('width', 1, { min = 1, max = 5 }) },
	make = function(s) return ka.part('box', { ka.box(s.width, 1, 1) }) end,
})";

#[test]
fn a_variant_that_is_placed_is_followed() {
    let bench = Bench::trusted(&[("a.kasset", SHELF_OF_ONE), ("box.kasset", BOX)]);
    let file = "kassets/variants/red-1a2b.toml";
    // It is waited for where it would be.
    let error = script_error(bench.ask_again("a.kasset"));
    assert_eq!(
        error.what,
        "box.kasset has no variant \"red-1a2b\": there is none"
    );
    fs::create_dir_all(bench.path("kassets/variants")).unwrap();
    bench.write(file, RED_BOX);
    let first = bench
        .ask_again("a.kasset")
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(first.prepared.bounds.unwrap().size().x, 2.0);
    let same = bench
        .ask_again("a.kasset")
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(same.prepared.id, first.prepared.id);
    bench.write(file, &RED_BOX.replace("2.0", "3.0"));
    assert_eq!(width(bench.ask_again("a.kasset")), 3.0);
}

/// What a trial says of the setting `width`.
fn wide(width: f64) -> With {
    let mut with = With::default();
    (with.kept).put("width", Some(Value::Number(width)), &["width"]);
    with
}

#[test]
fn a_hand_sees_what_is_being_made_then_the_last_value() {
    // Long enough for the hand to go on meanwhile.
    let slow = "return ka.model({ version = 1, settings = { ka.length('width', 1, { min = 0.5, max = 9 }) },\n\
                make = function(s)\n\
                local sum = 0\n\
                for i = 1, 20000000 do sum += i end\n\
                return ka.part('top', { ka.box(s.width, 0.1, 1) })\n\
                end })";
    let bench = Bench::trusted(&[("a.kasset", slow)]);
    let path = bench.path("a.kasset");
    bench.begin("a.kasset");
    for width in [2.0, 3.0, 4.0] {
        bench.loader.follow(&bench.folder, &path, &wide(width));
        assert!(bench.loader.is_awaited());
    }
    assert_eq!(width(bench.answer()), 1.0);
    let last = bench.answer();
    let settings = |read: &Result<Loaded, Unread>| read.as_ref().unwrap().script.settings.clone();
    assert_eq!(settings(&last)[0].value, Value::Number(4.0));
    assert_eq!(width(last), 4.0);
    assert!(!bench.loader.is_awaited());

    // One that was seen comes back as it is.
    let first = bench
        .ask("a.kasset")
        .unwrap_or_else(|error| panic!("{error}"));
    bench.loader.follow(&bench.folder, &path, &wide(4.0));
    assert_eq!(width(bench.answer()), 4.0);
    let same = bench
        .ask("a.kasset")
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(same.prepared.id, first.prepared.id);
}

/// A box so many metres wide, with a picture for its colour.
const PAINTED: &str = "return ka.model({ version = 1,
    settings = { ka.length('width', 1, { min = 0.5, max = 200 }) },
    make = function(s)
        local cloth = ka.material('cloth', { texture = { color = './cloth.png' } })
        return ka.part('box', { ka.box(s.width, 1, 1):paint(cloth) })
    end })";

fn cloth(path: &Path, color: [u8; 3]) {
    let picture = image::RgbImage::from_pixel(64, 64, image::Rgb(color));
    picture.save(path).unwrap();
    // The next reading must not take it for one that changed meanwhile.
    thread::sleep(Duration::from_millis(50));
}

#[test]
fn a_picture_that_did_not_change_is_neither_decoded_nor_sent_again() {
    let bench = Bench::trusted(&[("a.kasset", PAINTED)]);
    let (path, file) = (bench.path("a.kasset"), bench.path("cloth.png"));
    cloth(&file, [200, 40, 30]);
    let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
    let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    let common = &renderer.common;
    let make = |value: f64| {
        bench.loader.follow(&bench.folder, &path, &wide(value));
        let loaded = bench.answer().unwrap_or_else(|error| panic!("{error}"));
        let scene = Scene::new(common, &loaded.prepared, 16, &|| true);
        (loaded, scene.unwrap_or_else(|_| panic!("it is not sent")))
    };
    let own = |loaded: &Loaded| loaded.prepared.pictures.last().unwrap().clone();

    let mut before = make(1.0);
    let first = own(&before.0);
    // Only the last model that is given holds them.
    let pixels = first.there().unwrap();
    // Each lock on its own: it is held to the end of what it is asked in.
    let sent = common.sent().count;
    let there = common.sent().there();
    // The usual ones, and its own.
    assert_eq!((sent, there), (4, 4));
    for step in 1..=100 {
        let now = make(1.0 + f64::from(step));
        assert_eq!(now.0.prepared.bounds.unwrap().size().x, 1.0 + step as f32);
        assert!(
            Arc::ptr_eq(&own(&now.0), &first),
            "decoded again, at {step}"
        );
        let count = common.sent().count;
        assert_eq!(count, sent, "sent again, at {step}");
        assert_eq!(common.sent().there(), there);
        mem::replace(&mut before, now).1.free();
    }

    // Under the same name, another picture is another one.
    cloth(&file, [30, 40, 200]);
    let now = make(150.0);
    let other = own(&now.0);
    assert!(!Arc::ptr_eq(&other, &first));
    assert!(other.there().unwrap().levels != pixels.levels);
    assert_eq!(common.sent().count, sent + 1);
    // Nothing is left of those that nobody has.
    drop((before, now));
    drop(make(151.0));
    assert_eq!(common.sent().there(), 0);
}

/// Where the time goes from a value to its model, of the chair of the project.
#[test]
fn the_chair_is_made_with_another_width() {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo");
    let texts = ["chair.kasset", "caster.kasset"].map(|name| {
        let text = fs::read_to_string(demo.join(name)).unwrap();
        (name, text)
    });
    let bench = Bench::trusted(&texts.each_ref().map(|(name, text)| (*name, &**text)));
    fs::create_dir(bench.path("textures")).unwrap();
    for texture in fs::read_dir(demo.join("textures")).unwrap() {
        let texture = texture.unwrap();
        let to = bench.path("textures").join(texture.file_name());
        fs::copy(texture.path(), to).unwrap();
    }
    let path = bench.path("chair.kasset");
    for detail in [Detail::Fine, Detail::Light] {
        for width in [0.52, 0.56, 0.6] {
            let mut with = wide(width);
            with.detail = detail;
            let start = Instant::now();
            bench.loader.follow(&bench.folder, &path, &with);
            let loaded = bench.answer().unwrap_or_else(|error| panic!("{error}"));
            let whole = start.elapsed();
            assert_eq!(loaded.script.with, with);
            let took = loaded.script.took;
            let rest = whole.saturating_sub(took.script + took.shapes);
            println!(
                "a width of the chair, {detail:?}: {whole:?}, of which {took:?}, and {rest:?} to prepare"
            );
        }
    }
}

/// A door that a setting opens: its leaf and the handle on it turn, its frame stays.
const DOOR: &str = "return ka.model({ version = 1,
    settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
    make = function(s)
        local wood = ka.material('wood', { tint = '#8a6a4a', roughness = 0.6 })
        local steel = ka.material('steel', { tint = '#8d9096', roughness = 0.35, metallic = 1 })
        local side = ka.box(0.06, 2.1, 0.12, { round = 0.005 }):paint(wood)
        local frame = ka.part('frame', {
            side:move(-0.48, 1.05, 0),
            side:move(0.48, 1.05, 0),
            ka.box(1.02, 0.06, 0.12, { round = 0.005 }):move(0, 2.13, 0):paint(wood),
        })
        local handle = ka.part('handle', { ka.box(0.12, 0.02, 0.03, { round = 0.008 }):paint(steel) })
        local leaf = ka.part('leaf', {
            ka.box(0.9, 2.05, 0.04, { round = 0.003 }):move(0.45, 1.025, 0):paint(wood),
            handle:move(0.8, 1.0, 0.035),
        })
        return ka.part('door', { frame, leaf:turn('y', -s.open):move(-0.45, 0, 0) })
    end })";

/// The same door in a building of a hundred parts that do not move.
const BUILDING: &str = "local door = require('./door.kasset')
return ka.model({ version = 1,
    settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
    make = function(s)
        local stone = ka.material('stone', { tint = '#b8b2a7', roughness = 0.8 })
        local glass = ka.material('glass', { tint = '#9fb4c0', roughness = 0.1, opacity = 0.4 })
        local bar = ka.box(1.2, 0.08, 0.2, { round = 0.01 }):paint(stone)
        local side = ka.box(0.08, 1.2, 0.2, { round = 0.01 }):paint(stone)
        local pane = ka.box(1.1, 1.1, 0.02):paint(glass)
        local parts = { door:make({ open = s.open }):named('door'):move(0, 0, 0.3) }
        for floor = 1, 4 do
            for at = 1, 24 do
                local frame = { bar:move(0, -0.6, 0), bar:move(0, 0.6, 0), side:move(-0.6, 0, 0), side:move(0.6, 0, 0), pane }
                local window = ka.part('window_' .. floor .. '_' .. at, frame)
                table.insert(parts, window:move((at - 12.5) * 1.6, floor * 3, 0.1))
            end
        end
        table.insert(parts, ka.part('wall', { ka.box(40, 14, 0.2):move(0, 7, 0):paint(stone) }))
        return ka.part('building', parts)
    end })";

/// Two doors in a block of four hundred windows that do not move: one opens as the other closes.
const BLOCK: &str = "local door = require('./door.kasset')
return ka.model({ version = 1,
    settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
    make = function(s)
        local stone = ka.material('stone', { tint = '#b8b2a7', roughness = 0.8 })
        local glass = ka.material('glass', { tint = '#9fb4c0', roughness = 0.1, opacity = 0.4 })
        local bar = ka.box(1.2, 0.08, 0.2, { round = 0.01 }):paint(stone)
        local side = ka.box(0.08, 1.2, 0.2, { round = 0.01 }):paint(stone)
        local pane = ka.box(1.1, 1.1, 0.02):paint(glass)
        local parts = {
            door:make({ open = s.open }):named('front'):move(-2, 0, 0.3),
            door:make({ open = 90 - s.open }):named('back'):move(2, 0, 0.3),
        }
        for floor = 1, 8 do
            for at = 1, 50 do
                local frame = { bar:move(0, -0.6, 0), bar:move(0, 0.6, 0), side:move(-0.6, 0, 0), side:move(0.6, 0, 0), pane }
                local window = ka.part('window_' .. floor .. '_' .. at, frame)
                table.insert(parts, window:move((at - 25.5) * 1.6, floor * 3, 0.1))
            end
        end
        table.insert(parts, ka.part('wall', { ka.box(82, 26, 0.2):move(0, 13, 0):paint(stone) }))
        return ka.part('block', parts)
    end })";

fn opened(degrees: f64) -> With {
    let mut with = With::default();
    (with.kept).put("open", Some(Value::Number(degrees)), &["open"]);
    with
}

/// Where the time of a pose goes, as the window says it with `KASSETS_TIMES`, of a door alone and of the
/// same door in its building. The project asks how far the pieces are from each other: that waits for the
/// hand, and is measured after, on the model that is there.
#[test]
fn a_door_is_timed_alone_and_in_its_building() {
    let bench = Bench::trusted(&[
        ("door.kasset", DOOR),
        ("building.kasset", BUILDING),
        ("block.kasset", BLOCK),
        ("kassets.toml", "[limits]\napart = 0.002\n"),
    ]);
    let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
    let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    let ms = |time: Duration| time.as_secs_f64() * 1e3;
    let models = [
        ("door.kasset", 4),
        ("building.kasset", 102),
        ("block.kasset", 410),
    ];
    for (name, parts) in models {
        let path = bench.path(name);
        // As the window keeps the pose before while the next one comes.
        let mut before: Option<Scene> = None;
        for degrees in [0.0, 10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0] {
            let start = Instant::now();
            bench.loader.follow(&bench.folder, &path, &opened(degrees));
            let loaded = bench.answer().unwrap_or_else(|error| panic!("{error}"));
            let made = start.elapsed();
            assert_eq!(loaded.script.with, opened(degrees));
            assert_eq!(loaded.model.parts.len(), parts, "{name}");
            assert!(loaded.gaps_wait && !loaded.measures.is_measured_apart());
            let scene = Scene::new(&renderer.common, &loaded.prepared, 16, &|| true);
            let scene = scene.unwrap_or_else(|_| panic!("it is not sent"));
            let all = start.elapsed();
            let times = Times {
                took: loaded.script.took,
                spent: loaded.spent,
                sent: all - made,
                all,
            };
            let (took, spent) = (times.took, times.spent);
            let parts = [
                took.script,
                took.shapes,
                spent.meshes,
                spent.pictures,
                spent.facts,
                spent.measures,
                spent.gaps,
                times.sent,
            ];
            let counted: Duration = parts.iter().sum();
            assert!(counted <= all, "{times}");
            let rest = ms(all - counted);
            // What a mesh is known by, which is part of `meshes`.
            let start = Instant::now();
            for mesh in &loaded.model.meshes {
                std::hint::black_box(mesh.number());
            }
            let compared = ms(start.elapsed());
            let start = Instant::now();
            let judging = loaded.judging.as_ref().expect("it is judged at rest");
            let (_, measures) = judging.judge(&|| true).expect("it is wanted");
            assert!(measures.is_measured_apart());
            let judged = ms(start.elapsed());
            println!(
                "{name} open {degrees}: {times}, of which {rest:.1} said by none and {compared:.1} to \
                 compare; then at rest, judged {judged:.1} ms"
            );
            if let Some(before) = before.replace(scene) {
                before.free();
            }
        }
        if let Some(before) = before {
            before.free();
        }
    }
}

/// What is written in a file is made from nothing, and leaves nothing.
#[test]
fn a_hand_takes_the_shapes_of_the_pose_before() {
    let bench = Bench::trusted(&[("door.kasset", DOOR)]);
    let path = bench.path("door.kasset");
    let made = || bench.scripts.0.remembered.made();
    let written = bench
        .scripts
        .make(&bench.folder, &path, &Asked::default(), &|| true);
    assert!(matches!(written, Some(Ok(_))));
    assert_eq!(made(), 0);
    let follow = |degrees| {
        let with = opened(degrees);
        bench.loader.follow(&bench.folder, &path, &with);
        bench.answer().unwrap_or_else(|error| panic!("{error}"));
    };
    follow(0.0);
    let first = made();
    assert!(first > 0);
    follow(30.0);
    assert_eq!(made(), first, "the door turns, and no shape changed");
}

/// Whether two lists hold the same values, and not only equal ones.
fn all_shared<T>(one: &[Arc<T>], other: &[Arc<T>]) -> bool {
    one.len() == other.len()
        && one
            .iter()
            .zip(other)
            .all(|(one, other)| Arc::ptr_eq(one, other))
}

#[test]
fn a_pose_that_only_moves_parts_sends_no_mesh() {
    let bench = Bench::trusted(&[("door.kasset", DOOR)]);
    let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
    let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    let common = &renderer.common;
    let path = bench.path("door.kasset");
    let make = |degrees: f64| {
        bench.loader.follow(&bench.folder, &path, &opened(degrees));
        let loaded = bench.answer().unwrap_or_else(|error| panic!("{error}"));
        let scene = Scene::new(common, &loaded.prepared, 16, &|| true);
        (loaded, scene.unwrap_or_else(|_| panic!("it is not sent")))
    };
    let shut = make(0.0);
    let sent = common.shapes().count;
    let count = shut.0.prepared.shapes.len();
    assert!(count > 1 && sent == count, "{sent} sent");
    let open = make(40.0);
    assert!(shut.0.model.parts != open.0.model.parts, "nothing moved");
    // Neither laid out, nor sent again.
    assert!(all_shared(&shut.0.prepared.shapes, &open.0.prepared.shapes));
    assert_eq!(common.shapes().count, sent);
    let on_card = |scene: &Scene| scene.shapes.iter().flatten().cloned().collect::<Vec<_>>();
    assert!(all_shared(&on_card(&shut.1), &on_card(&open.1)));

    // They are counted once.
    let mut counted = Counted::default();
    assert_eq!(shut.1.memory_beside(&mut counted), shut.1.memory);
    let shapes: u64 = on_card(&open.1).iter().map(|shape| shape.memory).sum();
    assert!(shapes > 0);
    assert_eq!(open.1.memory_beside(&mut counted), open.1.memory - shapes);

    // What no scene has leaves the card.
    assert_eq!(common.shapes().there(), count);
    for (_, scene) in [shut, open] {
        scene.free();
    }
    assert_eq!(common.shapes().there(), 0);
}

/// A table so wide, and legs that stay as they are.
const TABLE: &str = "return ka.model({ version = 1,
    settings = { ka.length('width', 1, { min = 0.5, max = 4 }) },
    make = function(s)
        local wood = ka.material('wood', { tint = '#8a6a4a', roughness = 0.6 })
        local parts = { ka.part('top', { ka.box(s.width, 0.05, 0.8):move(0, 0.7, 0):paint(wood) }) }
        for at = 1, 6 do
            local leg = ka.box(0.05, 0.7, 0.05):move(at * 0.1, 0.35, 0)
            table.insert(parts, ka.part('leg_' .. at, { leg }))
        end
        return ka.part('table', parts)
    end })";

#[test]
fn a_shape_that_changes_is_sent_alone() {
    let bench = Bench::trusted(&[("table.kasset", TABLE)]);
    let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
    let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    let common = &renderer.common;
    let path = bench.path("table.kasset");
    let make = |width: f64| {
        bench.loader.follow(&bench.folder, &path, &wide(width));
        let loaded = bench.answer().unwrap_or_else(|error| panic!("{error}"));
        let scene = Scene::new(common, &loaded.prepared, 16, &|| true);
        (loaded, scene.unwrap_or_else(|_| panic!("it is not sent")))
    };
    let narrow = make(1.0);
    let sent = common.shapes().count;
    let count = narrow.0.prepared.shapes.len();
    assert!(count > 1 && sent == count, "{sent} sent");
    let wider = make(2.0);
    assert_eq!(common.shapes().count, sent + 1);
    let [before, now] = [&narrow, &wider].map(|(loaded, _)| &loaded.prepared.shapes);
    let other = (before.iter().zip(now.iter())).filter(|(one, other)| !Arc::ptr_eq(*one, *other));
    let other: Vec<_> = other.collect();
    assert_eq!(other.len(), 1);
    let width = |shape: &Arc<Shape>| {
        let x = shape.vertices.iter().map(|vertex| vertex[0]);
        x.clone().fold(f32::MIN, f32::max) - x.fold(f32::MAX, f32::min)
    };
    let (one, wider_one) = other[0];
    assert_eq!(width(wider_one), 2.0 * width(one));

    // Nor is one that comes back.
    let back = make(1.0);
    assert!(all_shared(
        &narrow.0.prepared.shapes,
        &back.0.prepared.shapes
    ));
    assert_eq!(common.shapes().count, sent + 1);
    for (_, scene) in [narrow, wider, back] {
        scene.free();
    }
    assert_eq!(common.shapes().there(), 0);
}

/// A gate whose leaf turns, beside things of glass, of cloth and of stone.
const GATE: &str = "return ka.model({ version = 1,
    settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
    make = function(s)
        local wood = ka.material('wood', { tint = '#8a6a4a', roughness = 0.6 })
        local glass = ka.material('glass', { tint = '#9fb4c0', roughness = 0.1, opacity = 0.4 })
        local cloth = ka.material('cloth', { texture = { color = './cloth.png' } })
        local leaf = ka.part('leaf', {
            ka.box(0.9, 2, 0.04, { round = 0.01 }):move(0.45, 1, 0):paint(wood),
        })
        return ka.part('gate', {
            ka.part('post', { ka.box(0.1, 2.2, 0.1):move(-0.05, 1.1, 0):paint(wood) }),
            ka.part('pane', { ka.box(1, 1, 0.02):move(0.5, 1, -0.4):paint(glass) }),
            ka.part('mat', { ka.box(1.2, 0.02, 0.8):move(0.4, 0.01, 0.3):paint(cloth) }),
            ka.part('stone', { ka.box(0.3, 0.3, 0.3):move(1.2, 0.15, 0.5) }),
            leaf:turn('y', -s.open),
        })
    end })";

/// What a hand changed on the gate: layers and worn edges on its leaf, its post in another material,
/// and its stone hidden.
fn by_hand(model: &Model) -> Changes {
    let path = |name: &str| {
        let part = model.parts.iter().position(|part| part.name == name);
        Target::Object(model.part_path(part.expect(name)))
    };
    let tint = |color| Settings {
        tint: Some(Said::To(Tint(color))),
        ..Settings::default()
    };
    let layer = |id, mask, strength, settings| Layer {
        id: LayerId::new(id).unwrap(),
        name: "made".into(),
        strength: Share::new(strength).unwrap(),
        mask,
        settings,
    };
    let list = vec![
        layer(1, Mask::Everywhere, 0.5, tint([20, 40, 220])),
        layer(2, Mask::Edges, 1.0, tint([250, 240, 230])),
    ];
    let mut changes = Changes::default();
    let layers = Layers {
        list,
        ..Layers::default()
    };
    changes.put_layers(path("leaf"), layers);
    let metal = Settings {
        metallic: Some(Said::To(Share::new(1.0).unwrap())),
        ..tint([30, 160, 60])
    };
    changes.put(path("post"), metal);
    let hidden = Settings {
        hidden: true,
        ..Settings::default()
    };
    changes.put(path("stone"), hidden);
    changes
}

/// A picture of the gate open so wide, with what a hand changed, on a card that had it at the other
/// angles before: with what is still there of them. And how many shapes that one sent.
fn gate(gpu: &Gpu, before: &[f64], degrees: f64) -> (Picture, usize) {
    let bench = Bench::trusted(&[("gate.kasset", GATE)]);
    cloth(&bench.path("cloth.png"), [200, 40, 30]);
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    let (wake, woken) = mpsc::channel();
    let wake = move || {
        let _ = wake.send(());
    };
    let wardrobe = Wardrobe::new(&renderer.uploader(), Limits::default(), 1 << 26, wake).unwrap();
    let path = bench.path("gate.kasset");
    let make = |degrees: f64| {
        bench.loader.follow(&bench.folder, &path, &opened(degrees));
        let loaded = bench.answer().unwrap_or_else(|error| panic!("{error}"));
        let scene = renderer.upload(&loaded.prepared);
        (loaded, scene.unwrap_or_else(|error| panic!("{error}")))
    };
    let kept: Vec<_> = before.iter().map(|degrees| make(*degrees)).collect();
    let sent = renderer.common.shapes().count;
    let (loaded, mut scene) = make(degrees);
    let sent = renderer.common.shapes().count - sent;
    let looks = loaded.places.looks(&by_hand(&loaded.model));
    while wardrobe.dress(&mut scene, &bench.folder, &looks).is_waiting {
        woken.recv_timeout(TOO_LONG).expect("it never comes");
    }
    assert!(scene.has_masks());
    let bounds = loaded.prepared.bounds.unwrap();
    let request = Request::new(Camera::named(View::Front, &bounds, 1.0), 128, 128);
    let picture = renderer.picture(&scene, &request).unwrap();
    for (_, scene) in kept.into_iter().chain([(loaded, scene)]) {
        scene.free();
    }
    (picture, sent)
}

#[test]
fn the_picture_is_that_of_a_model_made_from_nothing() {
    let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
    let (alone, sent) = gate(&gpu, &[], 40.0);
    assert!(sent > 0);
    let (after, sent) = gate(&gpu, &[0.0, 20.0], 40.0);
    // Nothing was sent for it.
    assert_eq!(sent, 0);
    assert!(after == alone, "it is not the same");
}

/// What is judged of a model that a hand moved is what is judged of the same model read at rest, to the
/// last digit, and none of it was on the way to its picture.
#[test]
fn a_model_that_follows_a_hand_is_judged_once_it_rests() {
    let bench = Bench::trusted(&[
        ("block.kasset", BLOCK),
        ("door.kasset", DOOR),
        ("kassets.toml", "[limits]\napart = 0.002\n"),
    ]);
    let path = bench.path("block.kasset");
    bench.loader.follow(&bench.folder, &path, &opened(30.0));
    let held = bench.answer().unwrap_or_else(|error| panic!("{error}"));
    assert!(held.facts.findings.is_empty());
    assert_eq!(held.spent.measures + held.spent.gaps, Duration::ZERO);
    let judging = held.judging.as_ref().expect("it is judged at rest");
    assert!(judging.judge(&|| false).is_none(), "judged for nobody");
    assert!(held.judged().is_none());
    let (facts, measures) = judging.judge(&|| true).expect("it is wanted");
    // Once: it comes back with the model.
    let again = held.judged().expect("it was judged");
    assert!(Arc::ptr_eq(&again.0, &facts) && Arc::ptr_eq(&again.1, &measures));

    let beside = bench.loader.beside().unwrap();
    beside.ask(&bench.folder, &path, &opened(30.0));
    let at_rest = loop {
        let woken = bench.woken.recv_timeout(TOO_LONG);
        woken.expect("no answer comes");
        if let Some(answer) = beside.take() {
            break answer.unwrap_or_else(|error| panic!("{error}"));
        }
    };
    assert!(at_rest.judging.is_none());
    assert!(at_rest.measures.is_measured_apart());
    assert_eq!(format!("{facts:?}"), format!("{:?}", at_rest.facts));
    assert_eq!(format!("{measures:?}"), format!("{:?}", at_rest.measures));
}

#[test]
fn the_address_of_a_file_is_found_again() {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let root = folder.root();
    let from = root.join("seats/old");
    fs::create_dir_all(&from).unwrap();
    fs::create_dir_all(root.join("maps")).unwrap();
    for name in [
        "seats/old/a b.kasset",
        "seats/100%25.kasset",
        "maps/c:d.png",
    ] {
        let file = root.join(name);
        let written = address(&from, &file).unwrap();
        assert!(folder.find_uri(&from, &written).is_err());
        fs::write(&file, "").unwrap();
        let found = folder.find_uri(&from, &written);
        assert_eq!(found.unwrap(), file, "{written}");
    }
}

#[test]
fn a_model_to_write_waits_for_those_that_are_looked_at() {
    let bench = Bench::trusted(&[
        ("a.kasset", &a_box("1")),
        ("long.kasset", ENDLESS),
        ("wide.kasset", &a_box("require('./size')")),
        ("size.luau", "return 2"),
    ]);
    let is_wanted = AtomicBool::new(true);
    let (scripts, folder) = (&bench.scripts, &bench.folder);
    let [long, wide] = ["long.kasset", "wide.kasset"].map(|name| bench.path(name));
    let make = |path: &Path| {
        let go_on = || is_wanted.load(Ordering::Relaxed);
        scripts.make(folder, path, &Asked::default(), &go_on)
    };
    thread::scope(|scope| {
        let long = scope.spawn(|| make(&long));
        bench.until_run_for(Who::Small);
        // It is stopped for the one that is looked at, and is not given up.
        assert_eq!(width(bench.ask("a.kasset")), 1.0);
        bench.until_run_for(Who::Small);
        assert!(!long.is_finished());
        is_wanted.store(false, Ordering::Relaxed);
        assert!(long.join().unwrap().is_none());
    });

    is_wanted.store(true, Ordering::Relaxed);
    let made = make(&wide).expect("it is wanted").unwrap();
    let bounds = made.made.reading.model.bounds().unwrap();
    assert_eq!(bounds.size().x, 2.0);
    assert_eq!(made.script, wide);
    assert_eq!(made.folder.root(), bench.folder.root());
    let used = ["wide.kasset", "size.luau"].map(|name| bench.path(name));
    assert_eq!(made.files.scripts, used);
}

/// A door that opens and closes, as wide as a setting that is no movement says.
const MOVING: &str = "return ka.model({ version = 1,
    settings = {
        ka.angle('open', 0, { min = 0, max = 90 }),
        ka.length('width', 0.9, { min = 0.5, max = 2 }),
    },
    motions = {
        ka.motion('open', 'open', 0, 90, { seconds = 1 }),
        ka.motion('close', 'open', 90, 0, { seconds = 2 }),
    },
    make = function(s)
        local leaf = ka.part('leaf', { ka.box(s.width, 2, 0.04):move(s.width / 2, 1, 0) })
        return ka.part('door', {
            ka.part('frame', { ka.box(0.1, 2.2, 0.1):move(-0.05, 1.1, 0) }),
            leaf:turn('y', -s.open):move(s.width - 0.9, 0, 0),
        })
    end })";

/// A wheel whose script never ends once it turns.
const STUCK: &str = "return ka.model({ version = 1,
    settings = { ka.angle('turn', 0, { min = 0, max = 90 }) },
    motions = { ka.motion('turn', 'turn', 0, 90, { seconds = 1 }) },
    make = function(s)
        while s.turn > 0 do end
        return ka.part('cart', { ka.part('wheel', { ka.box(1, 1, 0.1) }):turn('z', s.turn) })
    end })";

/// What becomes of a movement once it is no longer waited for.
fn noted(loaded: &Loaded, motion: &str) -> Noting {
    let start = Instant::now();
    loop {
        match loaded.noting(motion).expect("it is declared") {
            Noting::Waits | Noting::Coming => {}
            other => return other,
        }
        assert!(start.elapsed() < TOO_LONG, "it is never noted");
        thread::sleep(Duration::from_millis(1));
    }
}

fn noted_well(loaded: &Loaded, motion: &str) -> Arc<Noted> {
    match noted(loaded, motion) {
        Noting::Noted(noted) => noted,
        other => panic!("{other:?}"),
    }
}

/// How many times the loader looked at the movements of a model, and how many it noted.
fn notings(bench: &Bench) -> [usize; 2] {
    bench.loader.notings()
}

/// Waits until the loader looked at the movements of models so many times.
fn looked_at(bench: &Bench, times: usize) {
    let start = Instant::now();
    while notings(bench)[0] < times {
        assert!(start.elapsed() < TOO_LONG, "they are not looked at");
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn the_movements_are_noted_once_and_leave_for_what_is_asked() {
    let bench = Bench::trusted(&[("door.kasset", MOVING), ("stuck.kasset", STUCK)]);
    let door = bench
        .ask("door.kasset")
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(door.noting("open"), Some(Noting::Waits));
    assert_eq!(door.noting("width"), None);
    bench.loader.note(&door);
    let open = noted_well(&door, "open");
    let close = noted_well(&door, "close");
    assert_eq!((open.seconds(), close.seconds()), (1.0, 2.0));
    assert_eq!(open.tracks.len(), 1);

    // Once: asked again, nothing is noted.
    looked_at(&bench, 1);
    let before = notings(&bench);
    bench.loader.note(&door);
    looked_at(&bench, 2);
    assert_eq!(notings(&bench)[1], before[1]);
    // Neither at another value of its setting: a door left half open is the same door.
    bench
        .loader
        .follow(&bench.folder, &bench.path("door.kasset"), &opened(45.0));
    let half = bench.answer().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(half.script.with, opened(45.0));
    let Some(Noting::Noted(same)) = half.noting("open") else {
        panic!("it is not there");
    };
    assert!(Arc::ptr_eq(&same, &open));

    // It leaves for what is asked, in the middle of a run that would not end.
    let stuck = bench
        .ask("stuck.kasset")
        .unwrap_or_else(|error| panic!("{error}"));
    bench.loader.note(&stuck);
    let start = Instant::now();
    while stuck.noting("turn") != Some(Noting::Coming) {
        assert!(start.elapsed() < TOO_LONG, "it is not noted");
        thread::sleep(Duration::from_millis(1));
    }
    bench.until_run_for(Who::Small);
    thread::sleep(Duration::from_millis(100));
    let again = bench
        .ask("door.kasset")
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(again.noting("close"), Some(Noting::Noted(close)));
    let start = Instant::now();
    while stuck.noting("turn") == Some(Noting::Coming) {
        assert!(start.elapsed() < TOO_LONG, "it does not leave");
        thread::sleep(Duration::from_millis(1));
    }
    // Not refused for its time: it left before.
    assert_eq!(stuck.noting("turn"), Some(Noting::Waits));
}

#[test]
fn another_setting_has_its_movements_noted_again() {
    let bench = Bench::trusted(&[("door.kasset", MOVING)]);
    let door = bench
        .ask("door.kasset")
        .unwrap_or_else(|error| panic!("{error}"));
    bench.loader.note(&door);
    let open = noted_well(&door, "open");
    bench
        .loader
        .ask(&bench.folder, &bench.path("door.kasset"), &wide(1.5));
    let wider = bench.answer().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(wider.noting("open"), Some(Noting::Waits));
    bench.loader.note(&wider);
    let wider_open = noted_well(&wider, "open");
    assert!(*wider_open != *open, "it is noted as it was");
    assert_eq!(wider_open.times, open.times);
    // The first one is still known to the door as it was.
    assert_eq!(door.noting("open"), Some(Noting::Noted(open)));
}

#[test]
fn what_is_noted_is_shared_within_the_ends_of_its_movement() {
    // The bolt goes out only past the end of the movement: noted at 110, it would be shown out at 45.
    let door = "return ka.model({ version = 1,
        settings = { ka.angle('open', 0, { min = 0, max = 120 }) },
        motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
        make = function(s)
            local bolt = ka.part('bolt', { ka.box(0.1, 0.1, 0.1) })
            return ka.part('door', {
                ka.part('frame', { ka.box(0.1, 2.2, 0.1) }),
                ka.part('leaf', { ka.box(0.9, 2, 0.04):move(0.45, 1, 0) }):turn('y', -s.open),
                bolt:move(s.open > 100 and 0.2 or 0, 1, 0),
            })
        end })";
    let bench = Bench::trusted(&[("door.kasset", door)]);
    let path = bench.path("door.kasset");
    let shut = bench
        .ask("door.kasset")
        .unwrap_or_else(|error| panic!("{error}"));
    bench.loader.note(&shut);
    let open = noted_well(&shut, "open");
    bench.loader.follow(&bench.folder, &path, &opened(45.0));
    let half = bench.answer().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(half.noting("open"), Some(Noting::Noted(open.clone())));
    // Past its end, it is another model of the movement.
    bench.loader.follow(&bench.folder, &path, &opened(110.0));
    let past = bench.answer().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(past.noting("open"), Some(Noting::Waits));
    bench.loader.note(&past);
    let past_open = noted_well(&past, "open");
    assert!(!Arc::ptr_eq(&past_open, &open));
    // And what it noted there is not given back within the ends.
    bench.loader.follow(&bench.folder, &path, &opened(60.0));
    let within = bench.answer().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(within.noting("open"), Some(Noting::Noted(open)));
}

#[test]
fn a_latch_that_goes_has_the_movement_noted_again() {
    // The leaf comes after the latch: without it, it has another place among the parts.
    let door = "return ka.model({ version = 1,
        settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
        motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
        make = function(s)
            local parts = { ka.part('frame', { ka.box(0.1, 2.2, 0.1) }) }
            if s.open == 0 then
                table.insert(parts, ka.point('latch'):move(0.05, 1, 0):holds('frame', 'leaf'))
            end
            table.insert(parts, ka.part('leaf', { ka.box(0.9, 2, 0.04):move(0.5, 1, 0) }):turn('y', -s.open))
            return ka.part('door', parts)
        end })";
    let bench = Bench::trusted(&[("door.kasset", door)]);
    let path = bench.path("door.kasset");
    let shut = bench
        .ask("door.kasset")
        .unwrap_or_else(|error| panic!("{error}"));
    bench.loader.note(&shut);
    assert_eq!(noted_well(&shut, "open").tracks[0].part, 3);
    bench.loader.follow(&bench.folder, &path, &opened(45.0));
    let half = bench.answer().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(half.noting("open"), Some(Noting::Waits));
    bench.loader.note(&half);
    let open = noted_well(&half, "open");
    assert_eq!(open.tracks[0].part, 2);
    // From then on, it is the same door.
    bench.loader.follow(&bench.folder, &path, &opened(60.0));
    let more = bench.answer().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(more.noting("open"), Some(Noting::Noted(open)));
}

#[test]
fn a_movement_that_is_refused_says_why() {
    let lid = "return ka.model({ version = 1,
        settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
        motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
        make = function(s)
            return ka.part('lid', { ka.box(1, 0.1, 1):turn('x', s.open) })
        end })";
    let bench = Bench::trusted(&[("lid.kasset", lid)]);
    let loaded = bench
        .ask("lid.kasset")
        .unwrap_or_else(|error| panic!("{error}"));
    bench.loader.note(&loaded);
    let why = "the movement open changes the shape of lid at open = 22.5";
    assert_eq!(noted(&loaded, "open"), Noting::Refused(why.to_owned()));
    // It keeps its sentence, and is not noted again.
    looked_at(&bench, 1);
    let before = notings(&bench);
    // Not even for a hand that is on its setting.
    bench.loader.want(first("open", true));
    bench.loader.note(&loaded);
    looked_at(&bench, 2);
    assert_eq!(notings(&bench)[1], before[1]);
    assert_eq!(loaded.noting("open"), Some(Noting::Refused(why.to_owned())));
}

#[test]
fn what_a_hand_needs_to_move_pieces_comes_with_the_model() {
    let yard = "local crate = require('./crate.kasset')
        return ka.model({ version = 1, placed = './yard.placed.toml', make = function()
            return ka.part('yard', { crate:make():named('crate_1') })
        end })";
    let plain = yard.replace("placed = './yard.placed.toml', ", "");
    let moved = "version = 1\n\n[[placed]]\nkey = \"yard/crate_1\"\nat = [1, 0, 0]\n";
    let bench = Bench::trusted(&[
        ("yard.kasset", yard),
        ("crate.kasset", &a_box("1")),
        ("yard.placed.toml", moved),
    ]);
    let loaded = bench.ask("yard.kasset").unwrap();
    let script = &loaded.script;
    let asked = script.by_hand.as_ref().expect("it asks for them");
    assert!(asked.path.ends_with("yard.placed.toml"));
    assert_eq!(script.stands.pieces.len(), 1);
    assert_eq!(script.stands.parts.len(), loaded.model.parts.len());

    let path = bench.path("yard.kasset");
    let asks = |typed: Typed| bench.scripts.asks_for_places(&bench.folder, &path, &typed);
    let places = bench.path("yard.placed.toml");
    assert_eq!(asks(Typed::default()), Ok(Some(places)));
    let typed = Typed::default().with(&path, plain.into());
    assert_eq!(asks(typed), Ok(None));
    let typed = Typed::default().with(&path, "return ka.nothing".into());
    assert!(asks(typed).is_err());
}

/// Four gates, each with its setting and its movement. The runs that open the first or the third are
/// long enough for something else to be asked meanwhile.
const YARD: &str = "local settings, motions = {}, {}
    for i = 1, 4 do
        settings[i] = ka.angle('gate_' .. i, 0, { min = 0, max = 90 })
        motions[i] = ka.motion('open_' .. i, 'gate_' .. i, 0, 90, { seconds = 1 })
    end
    return ka.model({ version = 1, settings = settings, motions = motions, make = function(s)
        if s.gate_1 > 0 or s.gate_3 > 0 then
            local sum = 0
            for i = 1, 2000000 do sum += i end
        end
        local all = {}
        for i = 1, 4 do
            local leaf = ka.part('leaf_' .. i, { ka.box(0.9, 2, 0.04):move(0.45, 1, 0) })
            table.insert(all, leaf:turn('y', -s['gate_' .. i]):move(i * 2, 0, 0))
        end
        return ka.part('yard', all)
    end })";

const OPENS: [&str; 4] = ["open_1", "open_2", "open_3", "open_4"];

/// The runs of a gate that turns in its place: five moments, and three looks between two of them.
const OF_A_GATE: usize = 17;

fn first(motion: &str, is_held: bool) -> Wanted {
    Wanted {
        first: vec![motion.to_owned()],
        is_held,
    }
}

fn yard(bench: &Bench) -> Loaded {
    let read = bench.ask("yard.kasset");
    read.unwrap_or_else(|error| panic!("{error}"))
}

/// How many runs were made to note movements.
fn runs(bench: &Bench) -> usize {
    bench.scripts.0.noted.load(Ordering::Relaxed)
}

fn until_begun(loaded: &Loaded, motion: &str) {
    let start = Instant::now();
    while loaded.noting(motion) == Some(Noting::Waits) {
        assert!(start.elapsed() < TOO_LONG, "{motion} is not begun");
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn the_run_at_rest_is_made_once_for_all_the_movements() {
    let noted_from = |wanted: Wanted| {
        let bench = Bench::trusted(&[("yard.kasset", YARD)]);
        let yard = yard(&bench);
        bench.loader.want(wanted);
        bench.loader.note(&yard);
        let noted = OPENS.map(|motion| noted_well(&yard, motion));
        assert!(noted.iter().all(|noted| noted.times.len() == 5));
        assert_eq!(runs(&bench), 1 + OPENS.len() * OF_A_GATE);
        (noted, bench.loader.tried())
    };
    let (as_written, order) = noted_from(Wanted::default());
    assert_eq!(order, OPENS);
    // What is noted does not go by the order.
    let (same, order) = noted_from(first("open_4", false));
    assert_eq!(order, ["open_4", "open_1", "open_2", "open_3"]);
    assert_eq!(same, as_written);
}

#[test]
fn a_movement_that_is_asked_for_while_others_wait_goes_before_them() {
    let bench = Bench::trusted(&[("yard.kasset", YARD)]);
    let yard = yard(&bench);
    bench.loader.note(&yard);
    until_begun(&yard, "open_1");
    // As a window says it, at each move.
    for _ in 0..100 {
        bench.loader.want(first("open_4", false));
    }
    bench.loader.note(&yard);
    looked_at(&bench, 2);
    // The one that was on its way came to its end, and nothing began again.
    let order = ["open_1", "open_4", "open_2", "open_3"];
    assert_eq!(bench.loader.tried(), order);
    assert_eq!(runs(&bench), 1 + OPENS.len() * OF_A_GATE);
}

#[test]
fn a_movement_goes_on_while_the_hand_moves_its_own_setting() {
    let bench = Bench::trusted(&[("yard.kasset", YARD)]);
    let shut = yard(&bench);
    bench.loader.want(first("open_3", true));
    bench.loader.note(&shut);
    until_begun(&shut, "open_3");
    let mut half = With::default();
    (half.kept).put("gate_3", Some(Value::Number(45.0)), &["gate_3"]);
    let path = bench.path("yard.kasset");
    bench.loader.follow(&bench.folder, &path, &half);
    let half = bench.answer().unwrap_or_else(|error| panic!("{error}"));
    // The value was given before the end, and what was noted meanwhile was not lost.
    let open = noted_well(&half, "open_3");
    assert!(Arc::ptr_eq(&open, &noted_well(&shut, "open_3")));
    looked_at(&bench, 1);
    assert_eq!(runs(&bench), 1 + OF_A_GATE);
    // The others wait for the hand, for the model of its last value too.
    bench.loader.note(&half);
    looked_at(&bench, 2);
    assert_eq!(bench.loader.tried(), ["open_3"]);
    // Once it is off, they are noted.
    bench.loader.want(Wanted::default());
    bench.loader.note(&half);
    looked_at(&bench, 3);
    assert_eq!(
        bench.loader.tried(),
        ["open_3", "open_1", "open_2", "open_4"]
    );
}

/// A cube so many metres wide, to be broken into pieces of this size.
fn a_cube_to_break(width: &str, size: &str) -> String {
    format!(
        "local concrete = ka.matter('concrete', {{ pieces = {size} }})
        return ka.model({{ version = 1, make = function()
            return ka.part('crate', {{ ka.box({width}, {width}, {width}) }}, {{ matter = concrete }})
        end }})"
    )
}

#[test]
fn a_model_that_is_to_be_broken_ends_the_breaking_of_the_one_before() {
    // The first is in 1,728 pieces, which take far longer than all of the second.
    let (large, small) = (a_cube_to_break("12", "1"), a_cube_to_break("1", "0.5"));
    let bench = Bench::trusted(&[("yard.kasset", &*large), ("crate.kasset", &*small)]);
    let read = |name: &str| {
        let read = bench.ask(name);
        read.unwrap_or_else(|error| panic!("{error}"))
    };
    let (large, small) = (read("yard.kasset"), read("crate.kasset"));
    let until = |shards: &Shards, is_so: &dyn Fn(&Told) -> bool| {
        let start = Instant::now();
        loop {
            let told = shards.told();
            if is_so(&told) {
                return told;
            }
            assert!(start.elapsed() < TOO_LONG, "it does not come");
            thread::sleep(Duration::from_millis(1));
        }
    };
    let changes = Changes::default();
    let first = bench.loader.shatter(&large, &changes, None);
    // What is to be broken is found: it is being broken.
    until(&first, &|told| !told.breaks.is_empty());
    let second = bench.loader.shatter(&small, &changes, None);
    let told = until(&second, &|told| told.end.is_some());
    assert!(matches!(told.end, Some(Ok(_))));
    let [Some(Ok(pieces))] = &told.breaks[..] else {
        panic!("it breaks in one way");
    };
    assert_eq!(pieces.broken.pieces.len(), 8);

    // One thread breaks: that of the first is over, and gave nothing, nor an error.
    let told = first.told();
    assert!(told.end.is_none() && matches!(told.breaks[..], [None]));
}
