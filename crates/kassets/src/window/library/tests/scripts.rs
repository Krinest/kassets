//! Scripts, run for real, as models of the library. What changes on the disk is said by the test but
//! where the watch is the matter. The time is the one of the window, but for the runs themselves.

use kassets_core::trust::Trust;
use kassets_render::Scripts;

use super::again::{came, left, saved};
use super::*;
use crate::window::view::RUN_LATE;

/// It goes on until it is stopped, or for all the time that a script has: five seconds.
pub(super) const ENDLESS: &str = "while true do end\nreturn ka.model({})";

/// A script that gives a box so many metres wide, beside another part.
pub(super) fn a_box(width: &str) -> String {
    format!(
        "return ka.model({{ version = 1, make = function()\n\
         return ka.part('stool', {{\n\
         ka.part('top', {{ ka.box({width}, 0.1, 1) }}),\n\
         ka.part('foot', {{ ka.box(0.1, 1, 0.1) }}) }})\n\
         end }})"
    )
}

/// Runs the scripts of the projects that are trusted in this home.
pub(super) fn running(home: &TempDir) -> Loader {
    running_with(home, || {})
}

/// The same, and says when an answer is there.
pub(super) fn running_with(home: &TempDir, wake: impl Fn() + Send + Sync + 'static) -> Loader {
    let trust = Trust::of(
        Some(home.path().join("state").as_os_str()),
        Some(home.path().as_os_str()),
    );
    let scripts = Scripts::new(trust);
    Loader::with_scripts(Limits::default(), 1 << 30, scripts, wake).unwrap()
}

/// A folder with these scripts, whose project is not trusted.
pub(super) fn scripts(files: &[(&str, &str)], cx: &mut TestAppContext) -> (Bench, PathBuf) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let home = tempfile::tempdir().unwrap();
    let loader = running(&home);
    let mut bench = bench_at(home, loader, None, cx);
    bench.calm(true);
    let folder = bench.folder("opened", &[]);
    for (name, text) in files {
        let file = folder.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    // As the list gives its paths.
    let folder = fs::canonicalize(folder).unwrap();
    (bench, folder)
}

/// The same, opened, and its project is trusted by a click.
pub(super) fn trusted(files: &[(&str, &str)], cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = scripts(files, cx);
    bench.open(&folder);
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    bench.click("run-scripts");
    (bench, folder)
}

/// Puts the demo chair in a folder, with what it uses.
fn furnish(folder: &Path) {
    fs::create_dir(folder.join("textures")).unwrap();
    for texture in fs::read_dir(demo().join("textures")).unwrap() {
        let texture = texture.unwrap();
        let to = folder.join("textures").join(texture.file_name());
        fs::copy(texture.path(), to).unwrap();
    }
    for name in ["chair.luau", "caster.luau"] {
        fs::copy(demo().join(name), folder.join(name)).unwrap();
    }
}

/// The demo chair and its caster, opened and trusted. The caster is there.
pub(super) fn workshop(cx: &mut TestAppContext) -> Bench {
    let (mut bench, folder) = scripts(&[], cx);
    furnish(&folder);
    bench.open(&folder);
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    bench.click("run-scripts");
    bench.wait("the caster", |bench| bench.shown().is_some());
    bench.settle();
    bench.press("down");
    bench
}

impl Bench {
    pub(super) fn is_asked_to_run(&self) -> bool {
        let title = self.told().unwrap_or_default();
        title.starts_with("Run ")
    }

    /// What is said over the last model of a script that does not give one any more.
    pub(super) fn wrong(&self) -> Option<(String, String)> {
        self.library.read_with(&self.cx, |library, cx| {
            let wrong = library.view.read(cx).wrong()?;
            Some((wrong.title.to_string(), wrong.what.to_string()))
        })
    }

    /// The width of what is in the picture.
    pub(super) fn width(&self) -> f32 {
        self.library.read_with(&self.cx, |library, cx| {
            let model = library.view.read(cx).shown().expect("a model");
            (*model.ready).as_ref().bounds.unwrap().size().x
        })
    }

    pub(super) fn chosen_pieces(&self) -> Vec<kassets_render::PieceKey> {
        self.library
            .read_with(&self.cx, |library, cx| library.view.read(cx).parts.pieces())
    }

    /// A script is saved, and the watch says it. A run sooner than that may take it for one that
    /// changed again since: files are dated by a clock that is a little late.
    pub(super) fn save(&mut self, file: &Path, text: &str) {
        fs::write(file, text).unwrap();
        thread::sleep(Duration::from_millis(50));
        self.changed(&saved(file));
    }

    pub(super) fn wait_for_width(&mut self, width: f32) {
        self.wait("the new model", |bench| {
            assert!(bench.shown().is_some() && bench.told().is_none());
            (bench.width() - width).abs() < 1e-4
        });
        self.settle();
    }
}

#[gpui_kit::test]
fn a_script_is_listed_and_a_helper_is_not(cx: &mut TestAppContext) {
    let model = a_box("1");
    let files = [
        ("stool.luau", &*model),
        ("wide.luau", "-- For ka.model(..) of stool.luau.\nreturn 2"),
        ("notes.txt", &*model),
    ];
    let (mut bench, folder) = scripts(&files, cx);
    bench.open(&folder);
    assert_eq!(bench.names(), ["stool"]);
    assert_eq!(bench.count(), "1");
    let format = bench.read(|library| library.rows.get(0).unwrap().format);
    assert_eq!(format, "LUAU");

    // It becomes one, and another comes with a helper of its own.
    fs::write(folder.join("wide.luau"), &model).unwrap();
    bench.changed(&saved(&folder.join("wide.luau")));
    bench.settle();
    assert_eq!(bench.names(), ["stool", "wide"]);
    for (name, text) in [("bench.luau", &*model), ("long.luau", "return 3")] {
        fs::write(folder.join(name), text).unwrap();
        bench.changed(&came(&folder.join(name)));
    }
    bench.settle();
    assert_eq!(bench.names(), ["bench", "stool", "wide"]);

    // It is a helper again: it leaves the list, a moment later.
    fs::write(folder.join("wide.luau"), "return 2").unwrap();
    bench.changed(&saved(&folder.join("wide.luau")));
    bench.pass(6_000);
    bench.settle();
    assert_eq!(bench.names(), ["bench", "stool"]);
}

#[gpui_kit::test]
fn the_library_follows_a_module_that_changes(cx: &mut TestAppContext) {
    let model = a_box("1");
    let common = "local M = {}\n\
        function M.model(make) return ka.model({ version = 1, make = make }) end\n\
        return M";
    let base = "local base = require('./base')\n\
        return { model = function(make) return base.model(make) end }";
    let through = "local common = require('./common')\nreturn common.model(function() end)";
    let files = [
        ("a.luau", &*model),
        ("common.luau", common),
        ("seats/bench.luau", "return require('../common').model(f)"),
        ("stool.luau", through),
    ];
    let (mut bench, folder) = scripts(&files, cx);
    bench.open(&folder);
    // By category, then by name.
    assert_eq!(bench.names(), ["a", "stool", "bench"]);
    assert_eq!(bench.chosen(), Some(folder.join("a.luau")));

    // It gives models no more: those that use it leave the list, a moment later.
    let module = folder.join("common.luau");
    fs::write(&module, "return {}").unwrap();
    bench.changed(&saved(&module));
    bench.wait_for_the_absent();
    assert_eq!(bench.names(), ["a"]);
    // It gives them through another one, which is not there yet.
    fs::write(&module, base).unwrap();
    bench.changed(&saved(&module));
    bench.wait_for_the_absent();
    assert_eq!(bench.names(), ["a"]);
    fs::write(folder.join("base.luau"), common).unwrap();
    bench.changed(&came(&folder.join("base.luau")));
    bench.settle();
    assert_eq!(bench.names(), ["a", "stool", "bench"]);
    // That one is gone.
    fs::remove_file(folder.join("base.luau")).unwrap();
    bench.changed(&left(&folder.join("base.luau")));
    bench.wait_for_the_absent();
    assert_eq!(bench.names(), ["a"]);

    // One that is looked at stays: what is wrong is said in its place.
    fs::write(&module, common).unwrap();
    bench.changed(&saved(&module));
    bench.settle();
    bench.press("down");
    assert_eq!(bench.chosen(), Some(folder.join("stool.luau")));
    fs::write(&module, "return {}").unwrap();
    bench.changed(&saved(&module));
    bench.wait_for_the_absent();
    assert_eq!(bench.names(), ["a", "stool"]);
}

#[gpui_kit::test]
fn a_script_asks_before_it_runs(cx: &mut TestAppContext) {
    let model = a_box("1");
    let (mut bench, folder) = scripts(&[("a.luau", &model), ("b.luau", &model)], cx);
    bench.open(&folder);
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    let said = bench.told().unwrap();
    assert!(said.starts_with("Run a.luau?\na.luau\n"), "{said}");
    assert!(said.contains("has no network"), "{said}");
    assert_eq!(bench.label("run-scripts"), "Run the scripts of opened");
    assert!(!bench.sees("read-again"));
    // It is not one that cannot be read.
    assert_eq!((bench.shown(), bench.mark("a")), (None, None));
    // Nothing was said to be trusted meanwhile.
    let list = bench.home.path().join("state/kassets/trusted.toml");
    assert!(!list.exists());
    assert_eq!(content(&folder).len(), 3);

    bench.click("run-scripts");
    bench.wait("the model", |bench| bench.shown().is_some());
    bench.settle();
    assert_eq!((bench.told(), bench.shown()), (None, Some("a".into())));
    assert!(list.exists());
    // Asked once for the whole project.
    bench.press("down");
    bench.wait("the other", |bench| {
        assert!(!bench.is_asked_to_run());
        bench.shown().as_deref() == Some("b")
    });
}

#[gpui_kit::test]
fn a_project_that_cannot_be_trusted_has_no_button(cx: &mut TestAppContext) {
    let (mut bench, folder) = scripts(&[("a.luau", &a_box("1"))], cx);
    // A list of a later Kassets.
    let state = bench.home.path().join("state/kassets");
    fs::create_dir_all(&state).unwrap();
    fs::write(state.join("trusted.toml"), "version = 1000\n").unwrap();
    bench.open(&folder);
    bench.wait("the reason", |bench| bench.told().is_some());
    bench.settle();
    let said = bench.told().unwrap();
    assert!(said.starts_with("a.luau is not run\n"), "{said}");
    assert!(said.contains("version 1000"), "{said}");
    assert!(!bench.sees("run-scripts") && bench.sees("read-again"));
}

#[gpui_kit::test]
fn a_script_shows_its_model(cx: &mut TestAppContext) {
    let (mut bench, folder) = scripts(&[], cx);
    furnish(&folder);
    bench.open(&folder);
    // The caster is a model too, and the first one.
    assert_eq!(bench.names(), ["caster", "chair"]);
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    bench.click("run-scripts");
    bench.wait("the caster", |bench| bench.shown().is_some());

    let start = Instant::now();
    bench.press("down");
    bench.wait("the chair", |bench| {
        bench.shown().as_deref() == Some("chair")
    });
    println!("click -> model of the chair: {:?}", start.elapsed());
    bench.settle();
    assert_eq!((bench.told(), bench.wrong()), (None, None));
    // All its textures are there.
    assert_eq!(bench.mark("chair"), None);
    assert!(bench.draws() > 0);

    // As any other: its parts, a change that is compared, and the eye level.
    bench.press("p");
    bench.press("down");
    bench.press("down");
    assert!(!bench.chosen_pieces().is_empty());
    bench.click("part-metal-track");
    let is_changed = |bench: &Bench| {
        bench.library.read_with(&bench.cx, |library, cx| {
            !library.view.read(cx).trials.changes().is_empty()
        })
    };
    assert!(is_changed(&bench));
    assert!(bench.sees("before"));

    // Saved, it is the same model: what is tried stays, and where it is seen from too.
    let (looks, pieces) = (bench.looks(), bench.chosen_pieces());
    let first = bench.reading();
    let text = fs::read_to_string(folder.join("chair.luau")).unwrap();
    let start = Instant::now();
    bench.save(&folder.join("chair.luau"), &format!("{text}\n"));
    bench.wait_for_another(first);
    println!("save -> new model of the chair: {:?}", start.elapsed());
    assert_eq!((bench.looks(), bench.chosen_pieces()), (looks, pieces));
    assert!(is_changed(&bench));
}

/// From the disk to the picture: the watch is a real one.
#[gpui_kit::test]
fn a_script_saved_elsewhere_is_seen_at_once(cx: &mut TestAppContext) {
    let (mut bench, folder) = scripts(&[("a.luau", &a_box("1"))], cx);
    bench
        .library
        .update(&mut bench.cx, |library, _| library.watch(|| {}));
    bench.open(&folder);
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    bench.click("run-scripts");
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    for key in ["4", "right", "+"] {
        bench.press(key);
    }
    bench.press("p");
    bench.press("down");
    let (light, pieces) = (bench.looks().1, bench.chosen_pieces());
    assert!(!pieces.is_empty());

    // Written beside, then renamed, as many editors do.
    let start = Instant::now();
    let beside = folder.join(".a.luau.swp");
    fs::write(&beside, a_box("2")).unwrap();
    fs::rename(&beside, folder.join("a.luau")).unwrap();
    bench.wait_for_width(2.0);
    println!("save -> new model of a box: {:?}", start.elapsed());
    assert_eq!((bench.looks().1, bench.chosen_pieces()), (light, pieces));
    assert!(!bench.sees("coming") && !bench.is_gone());
    assert_eq!(bench.names(), ["a"]);
}

#[gpui_kit::test]
fn a_script_saved_wrong_keeps_the_last_model_and_says_the_line(cx: &mut TestAppContext) {
    let model = a_box("1");
    let (mut bench, folder) = trusted(&[("a.luau", &model), ("b.luau", &model)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    let first = bench.reading();
    let file = folder.join("a.luau");

    bench.save(
        &file,
        "local wide = 1\nlocal high = = 2\nreturn ka.model({})",
    );
    bench.wait("the error", |bench| bench.wrong().is_some());
    bench.settle();
    let (title, what) = bench.wrong().unwrap();
    assert_eq!(
        title,
        "Line 2 stops the script: this is the last model it gave"
    );
    assert!(what.contains("'='"), "{what}");
    assert!(bench.sees("wrong"));
    assert_eq!((bench.reading(), bench.told()), (first, None));
    assert_eq!(bench.mark("a"), Some(Mark::Unreadable));

    // It comes back with the last model too, and its line.
    bench.press("down");
    bench.wait("the other", |bench| bench.shown().as_deref() == Some("b"));
    bench.settle();
    assert_eq!(bench.wrong(), None);
    bench.press("up");
    bench.wait("the first", |bench| bench.shown().as_deref() == Some("a"));
    bench.settle();
    assert_eq!(bench.wrong(), Some((title, what)));

    // Right again.
    bench.save(&file, &a_box("3"));
    bench.wait_for_width(3.0);
    assert_eq!((bench.wrong(), bench.mark("a")), (None, None));

    // One that never gave a model says it in the place of the picture.
    let other = folder.join("c.luau");
    fs::write(&other, "local a\nlocal b = a.b\nreturn ka.model({})").unwrap();
    bench.changed(&came(&other));
    bench.settle();
    bench.press("end");
    bench.wait("the reason", |bench| bench.told().is_some());
    bench.settle();
    let said = bench.told().unwrap();
    assert!(
        said.starts_with("c cannot be read\nc.luau\nLine 2: "),
        "{said}"
    );
    assert!(bench.sees("read-again"));
}

#[gpui_kit::test]
fn another_script_it_uses_is_followed_too(cx: &mut TestAppContext) {
    let model = a_box("require('./wide')");
    let (mut bench, folder) = trusted(&[("a.luau", &model), ("wide.luau", "return 1")], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    let wide = folder.join("wide.luau");
    bench.save(&wide, "return 2");
    bench.wait_for_width(2.0);

    // The one that is wrong is the one that is named, and once corrected the model is there.
    bench.save(&wide, "local a = 1\nreturn a +");
    bench.wait("the error", |bench| bench.wrong().is_some());
    let (title, _) = bench.wrong().unwrap();
    let expected = "Line 2 of wide.luau stops the script: this is the last model it gave";
    assert_eq!(title, expected);
    assert_eq!(bench.width(), 2.0);
    bench.save(&wide, "return 3");
    bench.wait_for_width(3.0);
    assert_eq!(bench.wrong(), None);
}

/// Every way to a first picture: a project that was just trusted, another model, a tab, a folder that
/// opens. It is said in the middle of nothing, beside `Stop` once there is something to stop.
#[gpui_kit::test]
fn a_script_that_is_awaited_is_said(cx: &mut TestAppContext) {
    let model = a_box("1");
    let files = [
        ("a.luau", ENDLESS),
        ("b.luau", ENDLESS),
        ("c.luau", &*model),
    ];
    let (mut bench, folder) = trusted(&files, cx);
    assert!(bench.sees("coming") && bench.sees("running"));
    assert_eq!((bench.told(), bench.shown()), (None, None));
    // The error takes its place.
    bench.click("stop-script");
    bench.wait("the end", |bench| bench.told().is_some());
    bench.settle();
    assert!(!bench.sees("coming"));

    // As late as for a file, and before the run is said.
    bench.tap("down");
    bench.pass(100);
    assert!(!bench.sees("coming"), "it blinks");
    bench.pass(30);
    bench.pass(30);
    assert!(bench.sees("coming") && !bench.sees("running"));

    // Its tab.
    bench.press("enter");
    assert_eq!(bench.tabs().1, 1);
    assert!(bench.sees("coming"));

    // The folder, whose scripts may run already.
    let other = bench.folder("other", &[]);
    bench.open(&other);
    assert!(!bench.sees("coming"));
    bench.open(&folder);
    bench.settle();
    assert!(bench.sees("coming"));
    assert_eq!((bench.told(), bench.shown()), (None, None));

    // Until the first picture.
    bench.press("ctrl-pageup");
    bench.press("end");
    assert!(bench.sees("coming"));
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    assert_eq!(bench.shown().as_deref(), Some("c"));
    assert!(!bench.sees("coming"));

    // Over a picture it leaves its place to what stops the run.
    bench.tap("up");
    bench.pass(130);
    bench.pass(30);
    assert!(bench.sees("coming") && !bench.sees("running"));
    bench.settle();
    assert!(!bench.sees("coming") && bench.sees("running"));
}

#[gpui_kit::test]
fn another_model_chosen_stops_the_run(cx: &mut TestAppContext) {
    let model = a_box("1");
    let (mut bench, _) = trusted(&[("a.luau", &model), ("b.luau", ENDLESS)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();

    bench.tap("down");
    // One that is quick is not said to run.
    bench.pass(RUN_LATE.as_millis() as u64 / 2);
    assert!(!bench.sees("running"));
    bench.pass(RUN_LATE.as_millis() as u64);
    bench.pass(200);
    assert!(bench.sees("running") && bench.sees("stop-script"));
    let start = Instant::now();
    bench.press("up");
    bench.wait("the first", |bench| {
        bench.read(|library| library.again.asked.is_none())
    });
    bench.settle();
    assert!(!bench.sees("running"));
    assert_eq!(bench.shown().as_deref(), Some("a"));
    // The one before does not go on for all the time it has: the next script has its turn.
    bench.press("down");
    bench.read(|library| library.loader.stop());
    bench.wait("the end", |bench| bench.told().is_some());
    let least = Duration::from_secs(5);
    assert!(start.elapsed() < least, "{:?}", start.elapsed());
}

#[gpui_kit::test]
fn a_run_is_stopped_by_hand(cx: &mut TestAppContext) {
    let model = a_box("1");
    let (mut bench, folder) = trusted(&[("a.luau", &model)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    let first = bench.reading();

    // It is saved with a mistake that never ends: the last model stays, and nothing is dimmed.
    bench.save(&folder.join("a.luau"), ENDLESS);
    bench.pass(RUN_LATE.as_millis() as u64);
    bench.pass(200);
    assert!(bench.sees("running") && !bench.sees("coming"));
    assert_eq!(bench.reading(), first);
    let start = Instant::now();
    bench.click("stop-script");
    bench.wait("the end", |bench| bench.wrong().is_some());
    assert!(start.elapsed() < Duration::from_secs(4));
    bench.settle();
    assert!(!bench.sees("running"));
    let (title, _) = bench.wrong().unwrap();
    assert_eq!(title, "Stopped: this is the last model it gave");
    assert!(bench.is_in_list());

    // A save during a run is what counts, and starts it again.
    bench.save(&folder.join("a.luau"), &format!("{ENDLESS} --"));
    let start = Instant::now();
    bench.save(&folder.join("a.luau"), &a_box("2"));
    bench.wait_for_width(2.0);
    assert!(start.elapsed() < Duration::from_secs(4));
}

/// Zones are weights on the triangles of a file: the next setting would change those of a script.
#[gpui_kit::test]
fn a_script_has_no_zone(cx: &mut TestAppContext) {
    let (mut bench, _) = trusted(&[("stool.luau", &a_box("1"))], cx);
    bench.wait("the model", |bench| bench.shown().is_some());
    bench.settle();
    bench.press("p");
    bench.press("down");
    let chosen = bench.chosen_pieces();
    assert!(!chosen.is_empty());

    // The key of the mockup, which chooses a zone.
    bench.press("z");
    bench.settle();
    assert_eq!(bench.chosen_pieces(), chosen);
    assert!(!bench.sees("choose-zone") && !bench.sees("part-zone"));
}
