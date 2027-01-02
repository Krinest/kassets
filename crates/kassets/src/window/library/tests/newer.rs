//! The version at the end of the tabs, and a newer one: GitHub is a false `curl` that the test fills,
//! and the program it installs is a file of the test.

use std::fs::File;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use gpui_kit::{ScrollDelta, ScrollEvent};
use kassets_core::state::VersionFound;

use super::kept::chair;
use super::settings::{STOOL, stool};
use super::*;
use crate::update::tests::Home;
use crate::update::{Here, Watch};
use crate::window::library::back::{Day, Keeper, lock};
use crate::window::said::sentence;

/// What the window runs: a published build of the stable channel.
const RUNS: &str = "1.1.0";

impl Bench {
    /// The window is told what it runs, as it starts. `is_started` when it is the start of the window,
    /// whose day is kept: a test that only looks at the pill has none.
    fn is_told_it_runs(&mut self, here: Here, is_started: bool) {
        self.library.update(&mut self.cx, |library, cx| {
            library.follow_versions(here, is_started, cx);
        });
        self.settle();
    }

    /// A folder open in the window, the row of the tabs with it.
    fn with_a_folder(&mut self) -> PathBuf {
        let folder = self.folder("models", &["lamp.glb", "chair.glb"]);
        self.open(&folder);
        folder
    }

    fn bounds_of(&mut self, id: &str) -> gpui_kit::Bounds<Pixels> {
        let id = SharedString::from(id.to_owned());
        self.cx.update(|window, _| window.find(id).bounds())
    }

    /// The stop of the Tab key that has the keyboard, among those of the card.
    fn key_in_card(&mut self) -> String {
        let ids = [
            "version-install",
            "version-notes",
            "version-channels",
            "version-channel-stable",
            "version-channel-beta",
            "version-channel-next",
            "version-looks",
            "version-look",
        ];
        let found = self.cx.update(|window, _| {
            ids.into_iter().find(|id| {
                let found = window.try_find(SharedString::from(*id));
                found.is_some_and(|it| it.try_focused() == Ok(Some(true)))
            })
        });
        found.unwrap_or_default().to_owned()
    }

    /// The same as a click, and no time of the window goes by: it may close.
    fn click_once(&mut self, id: &str) {
        let id = SharedString::from(id.to_owned());
        self.cx.update(|window, cx| window.click(id, cx));
        self.cx.run_until_parked();
    }
}

/// How many times GitHub was asked which versions exist.
fn looked(github: &Home) -> usize {
    let asked = github.asked();
    asked
        .iter()
        .filter(|it| it.contains("api.github.com"))
        .count()
}

fn seconds_ago(seconds: u64) -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    now.as_secs() - seconds
}

#[gpui_kit::test]
fn the_version_is_at_the_end_of_the_tabs(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    // Nothing until the window knows what it runs.
    assert!(!bench.sees("version"));
    let github = Home::new("old");
    bench.is_told_it_runs(github.here(RUNS), false);
    assert_eq!(bench.label("version"), RUNS);
    assert_eq!(looked(&github), 0, "only at the start of the window");

    let tab = bench.bounds_of("tabs-library");
    let version = bench.bounds_of("version");
    assert!(version.left() > tab.right(), "{version:?} {tab:?}");
    assert!(
        version.right() <= px(1000.0) && version.right() > px(900.0),
        "{version:?}"
    );
    let middle = version.center().y;
    assert!(
        tab.top() <= middle && middle <= tab.bottom(),
        "{version:?} {tab:?}"
    );

    // In the tab of a model too, at the same place.
    bench.press("enter");
    assert_eq!(bench.tabs().1, 1);
    assert_eq!(bench.label("version"), RUNS);
    assert_eq!(bench.bounds_of("version"), version);
}

#[gpui_kit::test]
fn a_newer_version_of_the_channel_is_said_until_it_is_answered(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    bench.press("enter");
    let mut github = Home::new("old");
    github.publish("1.2.0");
    bench.is_told_it_runs(github.here(RUNS), true);
    assert_eq!(looked(&github), 1);
    assert_eq!(bench.label("version"), "1.2.0 is out");
    assert!(bench.sees("version-dot-new"));

    // Seen, and left: it stays, in every tab.
    bench.click("version");
    assert_eq!(bench.label("version-title"), "Kassets 1.2.0 is out");
    bench.press("escape");
    assert!(!bench.sees("version-title"));
    bench.click_tab("tabs-library");
    assert_eq!(bench.tabs().1, 0);
    assert_eq!(bench.label("version"), "1.2.0 is out");

    // Answered: it is installed, and the window is to open again.
    bench.click("version");
    bench.click("version-install");
    assert_eq!(bench.label("version"), "Open again for 1.2.0");
}

#[gpui_kit::test]
fn the_card_says_what_changed_in_the_words_of_the_command(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let mut github = Home::new("old");
    for patch in 1..=8 {
        github.publish(&format!("1.1.{patch}"));
    }
    let here = github.here(RUNS);
    let command = here.look(None).unwrap();
    bench.is_told_it_runs(here, true);
    bench.click("version");
    assert_eq!(bench.label("version-title"), "Kassets 1.1.8 is out");
    assert_eq!(
        bench.label("version-sub"),
        "You have 1.1.0, on the stable channel"
    );
    // Six lines of what the command says, the newest first, then how many more.
    let lines: Vec<String> = (0..6)
        .map(|at| bench.label(&format!("version-change-{at}")))
        .collect();
    let said: Vec<String> = command.changes[..6]
        .iter()
        .map(|change| format!("• {change}"))
        .collect();
    assert_eq!(lines, said);
    assert_eq!(lines[0], "• feat: of 1.1.8");
    assert!(!bench.sees("version-change-6"));
    assert_eq!(bench.label("version-more"), "and 2 more");
    assert_eq!(bench.label("version-notes"), "All the notes of 1.1.8");

    // Every stop of the card is reached by Tab, and Escape closes it.
    let mut seen = Vec::new();
    for _ in 0..3 {
        bench.press("tab");
        seen.push(bench.key_in_card());
    }
    seen.sort();
    assert_eq!(
        seen,
        ["version-channels", "version-install", "version-notes"]
    );
    bench.press("escape");
    assert!(!bench.sees("version-install"));
}

#[gpui_kit::test]
fn installing_from_the_card_does_what_the_command_does(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let mut github = Home::new("old");
    github.publish("1.2.0");
    bench.is_told_it_runs(github.here(RUNS), true);
    bench.click("version");
    assert_eq!(bench.label("version-install"), "Install 1.2.0");
    bench.click("version-install");
    assert_eq!(github.installed(), "1.2.0");
    github.nothing_left();
    // The sum, then the archive, as the command asks them.
    let asked = github.asked();
    let downloads: Vec<&String> = asked
        .iter()
        .filter(|it| it.contains("/download/"))
        .collect();
    assert_eq!(downloads.len(), 2, "{asked:?}");
    assert!(downloads[0].ends_with("kassets-1.2.0-x86_64-linux.tar.gz.sha256"));
    assert!(downloads[1].ends_with("kassets-1.2.0-x86_64-linux.tar.gz"));
    assert_eq!(bench.label("version-title"), "Kassets 1.2.0 is installed");
    assert_eq!(
        bench.label("version-sub"),
        "This window goes on with 1.1.0 until it opens again."
    );
    // No channel was chosen: none is kept.
    assert!(!github.settings().exists());
}

#[gpui_kit::test]
fn a_fetch_that_is_stopped_leaves_the_version_as_it_was(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let mut github = Home::new("old");
    github.publish("1.2.0");
    bench.is_told_it_runs(github.here(RUNS), true);
    bench.click("version");
    bench.library.update(&mut bench.cx, |library, cx| {
        library.install_version(cx);
        library.stop_fetching(cx);
    });
    bench.settle();
    assert_eq!(github.installed(), "old");
    github.nothing_left();
    // As it was before the click: it can be installed again.
    assert_eq!(bench.label("version"), "1.2.0 is out");
    assert_eq!(bench.label("version-install"), "Install 1.2.0");
    bench.click("version-install");
    assert_eq!(github.installed(), "1.2.0");
}

#[gpui_kit::test]
fn a_window_that_closes_stops_what_is_fetched(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let mut github = Home::new("old");
    github.publish("1.2.0");
    bench.is_told_it_runs(github.here(RUNS), true);
    bench
        .library
        .update(&mut bench.cx, |library, cx| library.install_version(cx));
    let _home = bench.close();
    // Neither a new program, nor what was on its way beside it.
    assert_eq!(github.installed(), "old");
    github.nothing_left();
}

#[gpui_kit::test]
fn a_failure_that_comes_after_a_stop_is_said(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let mut github = Home::new("old");
    github.publish("1.2.0");
    bench.is_told_it_runs(github.here(RUNS), true);
    bench.click("version");
    // It fails before anything is fetched, so before the stop is looked at.
    fs::write(github.path("offline"), "").unwrap();
    bench.library.update(&mut bench.cx, |library, cx| {
        library.install_version(cx);
        library.stop_fetching(cx);
    });
    bench.settle();
    assert_eq!(github.installed(), "old");
    assert_eq!(bench.label("version"), "1.2.0 not installed");
    let why = bench.label("version-why");
    assert!(why.contains("GitHub cannot be reached"), "{why}");
}

#[gpui_kit::test]
fn a_setting_that_is_not_kept_leaves_what_was_installed(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let mut github = Home::new("old");
    github.publish("1.2.0");
    bench.is_told_it_runs(github.here(RUNS), true);
    bench.click("version");
    bench.click("version-install");
    assert_eq!(bench.label("version"), "Open again for 1.2.0");
    // A folder in the place of the settings: they can be neither read nor written.
    fs::create_dir_all(github.settings()).unwrap();
    bench.click("version-channels");
    bench.click("version-looks");
    assert_eq!(bench.label("version"), "Open again for 1.2.0");
    assert_eq!(bench.label("version-title"), "Kassets 1.2.0 is installed");
    let toasts = bench.toasts();
    let said = toasts
        .iter()
        .find(|said| said.starts_with("The setting is not kept | "));
    assert!(said.is_some(), "{toasts:?}");
}

#[gpui_kit::test]
fn once_it_is_installed_the_window_opens_again_where_it_was(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let program = bench.follows();
    let folder = bench.with_a_folder();
    bench.press("enter");
    bench.rest();
    let mut github = Home::new("old");
    github.publish("1.2.0");
    bench.is_told_it_runs(github.here(RUNS), true);
    bench.click("version");
    bench.click("version-install");
    assert_eq!(
        bench.label("version-opens"),
        "It opens again on models, with its tabs."
    );
    bench.click_once("version-again");
    let opened = program.opened().expect("it is opened again");
    let root = fs::canonicalize(&folder).unwrap();
    assert_eq!(opened.folder.as_deref(), Some(root.as_path()));
    assert_eq!(opened.tabs.len(), 1);
}

#[gpui_kit::test]
fn open_again_comes_back_on_the_variant_that_was_worn(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let program = bench.follows();
    let (blue, _, on_blue) = bench.tries_twice(&file);
    bench.wears(Some(&blue));
    assert_eq!(bench.tried(), on_blue);
    let mut github = Home::new("old");
    github.publish("1.2.0");
    bench.is_told_it_runs(github.here(RUNS), true);
    bench.click("version");
    bench.click("version-install");
    bench.click_once("version-again");
    assert!(program.opened().is_some(), "it is not opened again");

    let home = bench.left();
    let mut bench = Bench::starts(home, file.parent().unwrap(), cx);
    assert_eq!(bench.worn(), "Variant: Blue, changed");
    assert_eq!(bench.tried(), on_blue);
}

#[gpui_kit::test]
fn a_failure_says_why_and_can_be_tried_again(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let mut github = Home::new("old");
    github.publish("1.2.0");
    bench.is_told_it_runs(github.here(RUNS), true);
    bench.click("version");
    fs::write(github.path("offline"), "").unwrap();
    bench.click("version-install");
    assert_eq!(github.installed(), "old");
    github.nothing_left();
    assert_eq!(bench.label("version"), "1.2.0 not installed");
    assert!(bench.sees("version-dot-fail"));
    assert_eq!(bench.label("version-title"), "1.2.0 is not installed");
    // In the words of the command.
    let why = bench.label("version-why");
    let command = github.here(RUNS).install("1.2.0", None, &Watch::default());
    let said = command.err().unwrap().into_error().message().to_owned();
    assert_eq!(why, sentence(&said));
    assert!(why.contains("GitHub cannot be reached"), "{why}");
    assert_eq!(
        bench.label("version-before"),
        "1.1.0 is as it was. `ka update`, in a terminal, says the same."
    );

    fs::remove_file(github.path("offline")).unwrap();
    bench.click("version-retry");
    assert_eq!(github.installed(), "1.2.0");
    assert_eq!(bench.label("version"), "Open again for 1.2.0");
}

#[gpui_kit::test]
fn it_is_looked_for_once_a_day_and_not_when_it_is_turned_off(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let github = Home::new("old");
    let state = state_in(&bench.home);
    bench.is_told_it_runs(github.here(RUNS), true);
    assert_eq!(looked(&github), 1);
    // Started again the same day.
    bench.is_told_it_runs(github.here(RUNS), true);
    assert_eq!(looked(&github), 1);
    // A day later.
    state::keep_version_looked_at(&state, seconds_ago(DAY_AND_A_BIT)).unwrap();
    bench.is_told_it_runs(github.here(RUNS), true);
    assert_eq!(looked(&github), 2);

    // Turned off, at the foot of the card.
    bench.click("version");
    assert_eq!(
        bench.label("version-channels"),
        "Stable channel · looks once a day"
    );
    bench.click("version-channels");
    bench.click("version-looks");
    assert_eq!(
        fs::read_to_string(github.settings()).unwrap(),
        "look_at_start = false\n"
    );
    assert_eq!(
        bench.label("version-channels"),
        "Stable channel · does not look"
    );
    bench.press("escape");
    state::keep_version_looked_at(&state, seconds_ago(DAY_AND_A_BIT)).unwrap();
    bench.is_told_it_runs(github.here(RUNS), true);
    assert_eq!(looked(&github), 2);
    // What a hand asks is looked at all the same.
    bench.click("version");
    bench.click("version-look");
    assert_eq!(looked(&github), 3);
}

const DAY_AND_A_BIT: u64 = 25 * 60 * 60;

/// Looks as the window does at start, when it was never done: `found` is what GitHub gives.
fn looks_once(keeper: &Keeper, found: Option<VersionFound>) -> Day<()> {
    keeper.look_once_a_day(|| 42, |then, _| then.is_none(), || ((), found))
}

#[test]
fn the_day_is_kept_under_the_lock_of_the_state() {
    let home = tempfile::tempdir().unwrap();
    let keeper = Arc::new(Keeper::new(state_in(&home)));
    let held = lock(&keeper.files);
    let asking = {
        let keeper = keeper.clone();
        thread::spawn(move || looks_once(&keeper, None))
    };
    thread::sleep(Duration::from_millis(300));
    // What the window writes meanwhile is not written over.
    assert!(!asking.is_finished(), "it waits for the lock");
    drop(held);
    assert!(matches!(asking.join().unwrap(), Day::Looked(())));
    assert_eq!(state::version_looked_at(&state_in(&home)), Some(42));
    assert!(matches!(looks_once(&keeper, None), Day::Known(None)));
    assert_eq!(state::version_looked_at(&state_in(&home)), Some(42));
}

#[test]
fn a_window_that_closes_while_it_asks_does_not_make_the_next_ask_again() {
    let home = tempfile::tempdir().unwrap();
    let state = state_in(&home);
    let found = VersionFound {
        from: RUNS.into(),
        channel: "stable".into(),
        to: "1.2.0".into(),
        ..VersionFound::default()
    };
    // The time is there while the question is asked, and what it finds is not yet.
    let keeper = Keeper::new(state.clone());
    let asked = keeper.look_once_a_day(
        || 42,
        |then, _| then.is_none(),
        || {
            assert_eq!(state::version_looked_at(&state), Some(42));
            assert_eq!(state::version_found(&state), None);
            ((), Some(found.clone()))
        },
    );
    assert!(matches!(asked, Day::Looked(())));
    assert_eq!(state::version_found(&state), Some(found));

    // One that is closed while it asks never gives an answer.
    let home = tempfile::tempdir().unwrap();
    let state = state_in(&home);
    let dying = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let keeper = Keeper::new(state.clone());
        let look = || -> ((), Option<VersionFound>) { panic!("the window is closed") };
        keeper.look_once_a_day(|| 42, |then, _| then.is_none(), look)
    }));
    assert!(dying.is_err());
    // The next one is told that it was looked for, and that nothing was found.
    assert!(matches!(
        looks_once(&Keeper::new(state), None),
        Day::Known(None)
    ));
}

#[test]
fn the_clock_is_read_once_the_folder_is_held() {
    let home = tempfile::tempdir().unwrap();
    let state = state_in(&home);
    let folder = state.parent().unwrap().to_owned();
    fs::create_dir_all(&folder).unwrap();
    let held = File::open(&folder).unwrap();
    held.lock().unwrap();
    let is_read = Arc::new(AtomicUsize::new(0));
    let asking = {
        let (keeper, is_read) = (Keeper::new(state), is_read.clone());
        thread::spawn(move || {
            let now = || {
                is_read.fetch_add(1, Ordering::SeqCst);
                42
            };
            keeper.look_once_a_day(now, |then, now| then.is_none() && now == 42, || ((), None))
        })
    };
    thread::sleep(Duration::from_millis(300));
    // A clock that is read before the wait sees a second that is gone when its turn comes.
    assert_eq!(is_read.load(Ordering::SeqCst), 0);
    drop(held);
    assert!(matches!(asking.join().unwrap(), Day::Looked(())));
    assert_eq!(is_read.load(Ordering::SeqCst), 1);
}

#[test]
fn two_windows_at_once_ask_once() {
    let home = tempfile::tempdir().unwrap();
    let asked = Arc::new(AtomicUsize::new(0));
    let found = VersionFound {
        from: RUNS.into(),
        channel: "stable".into(),
        to: "1.2.0".into(),
        ..VersionFound::default()
    };
    // Each its own keeper, as each process has.
    let windows: Vec<_> = (0..2)
        .map(|_| {
            let keeper = Keeper::new(state_in(&home));
            let (asked, found) = (asked.clone(), found.clone());
            thread::spawn(move || {
                let day = keeper.look_once_a_day(
                    || 42,
                    |then, _| then.is_none(),
                    || {
                        asked.fetch_add(1, Ordering::SeqCst);
                        // GitHub takes its time.
                        thread::sleep(Duration::from_millis(300));
                        ((), Some(found.clone()))
                    },
                );
                match day {
                    Day::Looked(()) => Some(found),
                    Day::Known(known) => known,
                }
            })
        })
        .collect();
    for window in windows {
        assert_eq!(window.join().unwrap(), Some(found.clone()));
    }
    assert_eq!(asked.load(Ordering::SeqCst), 1);

    // One that dies while it asks holds nothing back: here a process that holds the folder, as a
    // window does while it asks.
    let home = tempfile::tempdir().unwrap();
    let folder = state_in(&home).parent().unwrap().to_owned();
    fs::create_dir_all(&folder).unwrap();
    let mut dying = Command::new("flock")
        .arg("--close")
        .arg(&folder)
        .args(["sleep", "60"])
        .process_group(0)
        .spawn()
        .unwrap();
    let is_held = || File::open(&folder).unwrap().try_lock().is_err();
    let start = Instant::now();
    while !is_held() {
        assert!(start.elapsed() < Duration::from_secs(10), "it holds it");
        thread::sleep(Duration::from_millis(10));
    }
    let asking = thread::spawn(move || looks_once(&Keeper::new(state_in(&home)), None));
    thread::sleep(Duration::from_millis(300));
    assert!(!asking.is_finished(), "it waits for the other");
    let group = format!("-{}", dying.id());
    Command::new("kill")
        .args(["-KILL", "--", group.as_str()])
        .status()
        .unwrap();
    dying.wait().unwrap();
    assert!(matches!(asking.join().unwrap(), Day::Looked(())));
}

#[gpui_kit::test]
fn a_version_found_earlier_today_is_said_without_asking(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let mut github = Home::new("old");
    github.publish("1.2.0");
    bench.is_told_it_runs(github.here(RUNS), true);
    assert_eq!(looked(&github), 1);
    // Another window, later the same day.
    bench.is_told_it_runs(github.here(RUNS), true);
    assert_eq!(looked(&github), 1);
    assert_eq!(bench.label("version"), "1.2.0 is out");
    bench.click("version");
    assert_eq!(bench.label("version-change-0"), "• feat: of 1.2.0");
    bench.click("version-install");
    assert_eq!(github.installed(), "1.2.0");
    bench.press("escape");
    // The install asks for the list again, as the command does.
    let asked = looked(&github);

    // What was found for another version is not said of this one.
    bench.is_told_it_runs(github.here("1.2.0"), true);
    assert_eq!(looked(&github), asked);
    assert_eq!(bench.label("version"), "1.2.0");
    // The state as a Kassets before it writes it: the time alone. Nothing is asked, nothing is said.
    let state = state_in(&bench.home);
    state::keep_version_looked_at(&state, seconds_ago(60)).unwrap();
    bench.is_told_it_runs(github.here(RUNS), true);
    assert_eq!(looked(&github), asked);
    assert_eq!(bench.label("version"), RUNS);
}

#[gpui_kit::test]
fn what_a_look_that_is_asked_for_finds_is_said_by_the_next_window(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let mut github = Home::new("old");
    // The window started, and the answer that day is that nothing is out.
    fs::write(github.path("releases-1.json"), "[]").unwrap();
    bench.is_told_it_runs(github.here(RUNS), true);
    assert_eq!(looked(&github), 1);
    assert_eq!(bench.label("version"), RUNS);
    // A hand asks, and GitHub says more.
    github.publish("1.2.0");
    bench.click("version");
    bench.click("version-look");
    assert_eq!(looked(&github), 2);
    bench.press("escape");
    assert_eq!(bench.label("version"), "1.2.0 is out");
    // A window that starts later says it, and asks nothing.
    bench.is_told_it_runs(github.here(RUNS), true);
    assert_eq!(looked(&github), 2);
    assert_eq!(bench.label("version"), "1.2.0 is out");
    // A look that finds nothing takes it away, for the window after it too: one that did not read
    // the day, and is quiet, asks by a hand.
    fs::write(github.path("releases-1.json"), "[]").unwrap();
    bench.is_told_it_runs(github.here(RUNS), false);
    assert_eq!(bench.label("version"), RUNS);
    bench.click("version");
    bench.click("version-look");
    assert_eq!(looked(&github), 3);
    bench.press("escape");
    bench.is_told_it_runs(github.here(RUNS), true);
    assert_eq!(looked(&github), 3);
    assert_eq!(bench.label("version"), RUNS);
}

#[gpui_kit::test]
fn an_older_version_is_not_announced(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let mut github = Home::new("old");
    github.publish("1.2.0");
    // A beta, on the stable channel.
    fs::create_dir_all(github.settings().parent().unwrap()).unwrap();
    fs::write(github.settings(), "channel = \"stable\"\n").unwrap();
    bench.is_told_it_runs(github.here("1.3.0-beta.1"), true);
    assert_eq!(looked(&github), 1);
    assert_eq!(bench.label("version"), "1.3.0-beta.1");
    assert!(!bench.sees("version-dot-new"));
    // The card alone offers it, and asks.
    bench.click("version");
    assert_eq!(
        bench.label("version-older"),
        "1.2.0 is older than 1.3.0-beta.1. Install it?"
    );
    assert_eq!(bench.label("version-install"), "Install 1.2.0");
}

#[gpui_kit::test]
fn the_card_does_not_say_out_of_an_older_version(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let mut github = Home::new("old");
    github.publish("1.2.0");
    fs::create_dir_all(github.settings().parent().unwrap()).unwrap();
    fs::write(github.settings(), "channel = \"stable\"\n").unwrap();
    bench.is_told_it_runs(github.here("1.3.0-beta.1"), true);
    bench.click("version");
    assert_eq!(
        bench.label("version-title"),
        "1.2.0 is the last stable version"
    );
    assert_eq!(bench.label("version-install"), "Install 1.2.0");
}

#[gpui_kit::test]
fn no_network_is_said_in_plain_words(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let mut github = Home::new("old");
    github.publish("1.2.0");
    bench.is_told_it_runs(github.here(RUNS), true);
    bench.click("version");
    fs::write(github.path("offline"), "").unwrap();
    bench.click("version-install");
    let plain = "The releases cannot be read: GitHub cannot be reached, there is no network.";
    let curl = "curl: (6) Could not resolve host: api.github.com";
    assert_eq!(bench.label("version-why"), plain);
    assert_eq!(bench.label("version-detail"), curl);
    // The command says the same sentence, and the words of curl under it.
    let command = github.here(RUNS).install("1.2.0", None, &Watch::default());
    let error = command.err().unwrap().into_error();
    assert_eq!(sentence(error.message()), plain);
    assert_eq!(error.detail(), Some(curl));
    bench.press("escape");

    // GitHub answers something else than the list of the versions.
    let github = Home::new("old");
    fs::write(github.path("releases-1.json"), "<html>").unwrap();
    bench.is_told_it_runs(github.here(RUNS), false);
    bench.click("version");
    bench.click("version-look");
    assert_eq!(
        bench.label("version-sub"),
        "The releases cannot be read: GitHub answered something else than the list of the versions."
    );
    assert_eq!(
        bench.label("version-detail"),
        "expected value at line 1 column 1"
    );
}

#[gpui_kit::test]
fn a_setting_that_is_tried_is_said_so_once_a_version_is_installed(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    bench.drags("width", &[0.2, 0.4]);
    let mut github = Home::new("old");
    github.publish("1.2.0");
    bench.is_told_it_runs(github.here(RUNS), true);
    bench.click("version");
    bench.click("version-install");
    let opens = bench.label("version-opens");
    assert!(opens.ends_with("Nothing of this is lost:"), "{opens}");
    assert_eq!(bench.label("version-kept-0"), "a.kasset, 1 setting tried");
}

#[gpui_kit::test]
fn what_is_tried_on_a_variant_is_counted_too(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    // On the model, and on one of its variants, whose parts are not known: the model alone would not
    // say them.
    bench.tries_twice(&file);
    let mut github = Home::new("old");
    github.publish("1.2.0");
    bench.is_told_it_runs(github.here(RUNS), true);
    bench.click("version");
    bench.click("version-install");
    let said = bench.label("version-kept-0");
    assert_eq!(said, "chair.glb, some parts, 2 parts tried");
}

#[gpui_kit::test]
fn a_download_does_not_draw_the_model_again(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    let mut github = Home::new("old");
    github.publish("1.2.0");
    let size = github.here(RUNS).look(None).unwrap().size.unwrap();
    bench.is_told_it_runs(github.here(RUNS), true);
    assert_eq!(bench.label("version"), "1.2.0 is out");
    bench.settle();
    let draws = bench.draws();
    let watch = Arc::new(Watch::default());
    bench.library.update(&mut bench.cx, |library, cx| {
        library.fetch_as_told(watch.clone(), cx);
    });
    let mut said = Vec::new();
    for tenth in 1..=9 {
        watch.fetched.store(size * tenth / 10, Ordering::Relaxed);
        bench.pass(100);
        said.push(bench.label("version"));
    }
    // The row follows it, step by step.
    said.dedup();
    assert_eq!(said.len(), 9, "{said:?}");
    assert!(said[0].starts_with("Fetching 1.2.0, "), "{said:?}");
    assert_eq!(bench.draws(), draws, "the same picture");
    watch.stop.store(true, Ordering::Relaxed);
}

#[gpui_kit::test]
fn without_a_network_nothing_is_said(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let github = Home::new("old");
    fs::write(github.path("offline"), "").unwrap();
    bench.is_told_it_runs(github.here(RUNS), true);
    assert_eq!(looked(&github), 1);
    assert_eq!(bench.label("version"), RUNS);
    assert!(bench.toasts().is_empty());
    bench.click("version");
    assert_eq!(
        bench.label("version-sub"),
        "Looked for at start, once a day at most."
    );

    // Asked by a hand, it says why.
    bench.click("version-look");
    let why = bench.label("version-sub");
    assert!(why.contains("GitHub cannot be reached"), "{why}");
    assert_eq!(bench.label("version"), RUNS);
}

#[gpui_kit::test]
fn a_channel_that_is_chosen_is_looked_at_and_kept_once_installed(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let mut github = Home::new("old");
    github.publish("1.2.0-beta.1");
    bench.is_told_it_runs(github.here(RUNS), true);
    // Nothing newer in the stable channel.
    assert_eq!(bench.label("version"), RUNS);
    bench.click("version");
    bench.click("version-channels");
    assert_eq!(
        bench.label("version-channel-said"),
        "The versions that were tried and accepted. The fewest changes."
    );
    assert!(!bench.sees("version-channel-kept"));
    bench.click("version-channel-beta");
    assert_eq!(looked(&github), 2);
    assert_eq!(bench.label("version"), "1.2.0-beta.1 is out");
    assert_eq!(
        bench.label("version-sub"),
        "You have 1.1.0, on the beta channel"
    );
    // Looked at, and not kept: `ka update` in a terminal looks at the stable channel still.
    assert!(!github.settings().exists());
    assert_eq!(
        bench.label("version-channel-kept"),
        "Looked at here. Kept once a version of it is installed, as ka update --channel keeps it."
    );
    bench.press("escape");
    assert!(!github.settings().exists());
    // Installed: kept, as the command keeps it.
    bench.click("version");
    bench.click("version-install");
    assert_eq!(github.installed(), "1.2.0-beta.1");
    assert_eq!(
        fs::read_to_string(github.settings()).unwrap(),
        "channel = \"beta\"\n"
    );

    // A channel that gives an older version says so, and asks.
    bench.press("escape");
    let mut github = Home::new("old");
    github.publish("1.2.0");
    bench.is_told_it_runs(github.here("1.3.0-beta.1"), true);
    bench.click("version");
    bench.click("version-look");
    assert_eq!(bench.label("version"), "1.3.0-beta.1");
    assert_eq!(
        bench.label("version-older"),
        "1.2.0 is older than 1.3.0-beta.1. Install it?"
    );
}

#[gpui_kit::test]
fn a_version_of_a_package_is_not_looked_for(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let mut github = Home::new("old");
    github.publish("1.2.0");
    let elsewhere = tempfile::tempdir().unwrap();
    let file = github.path("bin/ka");
    let here = Here::given(
        RUNS,
        file,
        github.path("curl"),
        github.settings(),
        elsewhere.path().into(),
    );
    bench.is_told_it_runs(here, true);
    assert_eq!(looked(&github), 0);
    assert_eq!(bench.label("version"), RUNS);
    bench.click("version");
    assert_eq!(
        bench.label("version-sub"),
        "From a package of the system: it is updated with the other packages, not from here."
    );
    assert!(!bench.sees("version-look") && !bench.sees("version-channels"));
}

/// The window is made as low as the trial found it, and the card of a version with many notes is
/// open, its channels unfolded.
fn unfolded_in_a_low_window(bench: &mut Bench) -> Home {
    bench.with_a_folder();
    bench.cx.simulate_resize(size(px(640.0), px(420.0)));
    let mut github = Home::new("old");
    let notes: String = (0..9).map(|at| format!("- feat: change {at}\n")).collect();
    github.publish_saying("1.2.0", "kassets 1.2.0 (beta, 0123456789ab)", &notes);
    bench.is_told_it_runs(github.here(RUNS), true);
    bench.click("version");
    bench.click("version-channels");
    github
}

/// Whether `id` is in the window, and in the area that scrolls it when it is in one: all of it, or
/// only its first line (`first_line`) for a stop that is taller than what the area leaves it.
fn is_in_sight(bench: &mut Bench, id: &str, first_line: bool) -> bool {
    let it = bench.bounds_of(id);
    let window = bench.cx.update(|window, _| window.viewport_size());
    let holder = match id {
        "version-notes" => "version-middle",
        "version-looks" | "version-channel-stable" | "version-channel-beta" => {
            "version-channels-body"
        }
        _ => "",
    };
    let (top, bottom) = match bench.sees(holder) {
        true => {
            let area = bench.bounds_of(holder);
            (area.top(), area.bottom().min(window.height - px(4.0)))
        }
        false => (px(0.0), window.height - px(4.0)),
    };
    let end = match first_line {
        true => it.top() + px(20.0),
        false => it.bottom(),
    };
    it.top() >= top && end <= bottom && it.bottom() > it.top()
}

#[gpui_kit::test]
fn the_card_of_a_version_scrolls_in_a_low_window(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let _github = unfolded_in_a_low_window(&mut bench);
    // The head and the button that matters stay in sight, whatever is unfolded.
    for id in ["version-title", "version-install", "version-channels"] {
        assert!(is_in_sight(&mut bench, id, false), "{id}");
    }
    // The wheel over the channels brings the switch into sight.
    let at = bench.bounds_of("version-channel-beta").center();
    bench.cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.0), px(-10_000.0))),
        ..ScrollEvent::default()
    });
    bench.settle();
    assert!(is_in_sight(&mut bench, "version-looks", false));
    assert!(is_in_sight(&mut bench, "version-install", false));

    // The keys bring what they go to into sight too.
    bench.press("escape");
    bench.click("version");
    for _ in 0..12 {
        bench.press("tab");
        let key = bench.key_in_card();
        if key.is_empty() {
            continue;
        }
        let is_in = is_in_sight(&mut bench, &key, true);
        let (it, area) = (
            bench.bounds_of(&key),
            bench.bounds_of("version-channels-body"),
        );
        assert!(is_in, "{key} {it:?} in {area:?}");
    }
}

#[gpui_kit::test]
fn what_unfolds_the_channels_has_its_chevron(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let mut github = Home::new("old");
    github.publish("1.2.0");
    bench.is_told_it_runs(github.here(RUNS), true);
    bench.click("version");
    // Folded and unfolded, at the end of the line, inside it.
    for is_unfolded in [false, true] {
        assert_eq!(bench.sees("version-looks"), is_unfolded);
        assert!(bench.sees("version-channels-chevron"));
        let (line, chevron) = (
            bench.bounds_of("version-channels"),
            bench.bounds_of("version-channels-chevron"),
        );
        assert!(chevron.left() > line.center().x, "{chevron:?} {line:?}");
        assert!(chevron.right() <= line.right(), "{chevron:?} {line:?}");
        assert!(chevron.top() >= line.top() && chevron.bottom() <= line.bottom());
        // A click on it is one on the line.
        bench.click("version-channels-chevron");
    }
    assert!(!bench.sees("version-looks"));
}

#[gpui_kit::test]
fn a_channel_that_cannot_be_asked_keeps_what_was_found(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.with_a_folder();
    let mut github = Home::new("old");
    github.publish("1.2.0");
    bench.is_told_it_runs(github.here(RUNS), true);
    assert_eq!(bench.label("version"), "1.2.0 is out");
    bench.click("version");
    bench.click("version-channels");

    // Without network, the beta channel says nothing of what the stable channel gave.
    fs::write(github.path("offline"), "").unwrap();
    bench.click("version-channel-beta");
    assert_eq!(bench.label("version"), RUNS);
    assert!(!bench.sees("version-install"));
    let why = bench.label("version-sub");
    assert!(why.contains("GitHub cannot be reached"), "{why}");

    // Back on the stable one, what was found for it is said still, and that the look failed too.
    bench.click("version-channel-stable");
    assert_eq!(bench.label("version"), "1.2.0 is out");
    assert_eq!(bench.label("version-title"), "Kassets 1.2.0 is out");
    assert_eq!(bench.label("version-install"), "Install 1.2.0");
    let why = bench.label("version-unreached");
    assert!(why.contains("GitHub cannot be reached"), "{why}");

    // An answer that says there is nothing newer takes it away.
    fs::remove_file(github.path("offline")).unwrap();
    fs::write(github.path("releases-1.json"), "[]").unwrap();
    bench.click("version-channel-beta");
    bench.click("version-channel-stable");
    assert_eq!(bench.label("version"), RUNS);
    assert!(!bench.sees("version-install"));
    assert!(!bench.sees("version-unreached"));
}
