//! A disk without room, a process that is killed, and a folder that is away: what was on the disk is
//! whole, and what was given is not lost.
//!
//! What needs a process of its own is a test that is left out, run again by another one.
//!
//! The disk without room is a limit on the size of a file, which takes no right: a write goes half
//! way, then is refused (EFBIG). A scene of the window has a disk that is truly full (ENOSPC).

#![cfg(target_os = "linux")]

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use kassets_core::Folder;
use kassets_core::categories::{Categories, Rules};
use kassets_core::changes::{Changes, Settings, Target};
use kassets_core::eyes::EyeLevel;
use kassets_core::state::{self, FolderState};
use kassets_core::trials::Trials;
use kassets_core::unsaved::{Text, Unsaved, number_of};
use kassets_core::variants::Variants;
use kassets_core::views::Views;
use kassets_core::{project, typed};
use rustix::process::{Resource, Rlimit, setrlimit};

/// Where the process apart works, and the first number it writes.
const HOME: &str = "KASSETS_TEST_HOME";
const FIRST: &str = "KASSETS_TEST_FIRST";

/// Fewer bytes than the smallest file that is written here.
const NO_ROOM: u64 = 16;

const BEFORE: &str = "return 1\n";

/// A project with a box and a script, and a state folder beside it.
struct Desk {
    root: PathBuf,
}

impl Desk {
    fn at(home: &Path) -> Self {
        let root = fs::canonicalize(home).unwrap();
        fs::create_dir_all(root.join("project")).unwrap();
        if !root.join("project/box.glb").exists() {
            fs::write(root.join("project/box.glb"), "content").unwrap();
            fs::write(root.join("project/post.kasset"), BEFORE).unwrap();
        }
        Self { root }
    }

    fn state(&self) -> PathBuf {
        self.root.join("state/kassets/state.toml")
    }

    fn folder(&self) -> Folder {
        Folder::open(&self.root.join("project")).unwrap()
    }

    fn model(&self) -> PathBuf {
        self.root.join("project/box.glb")
    }

    fn text(&self, text: String) -> Text {
        Text {
            script: self.root.join("project/post.kasset"),
            model: self.root.join("project/post.kasset"),
            base: number_of(BEFORE),
            text: text.into(),
            over: None,
        }
    }

    /// Every file, but for the locks: they hold nothing.
    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        let mut next = vec![self.root.clone()];
        while let Some(folder) = next.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    next.push(path);
                } else if path.file_name() != Some(OsStr::new(".lock")) {
                    let bytes = fs::read(&path).unwrap();
                    files.insert(path, bytes);
                }
            }
        }
        files
    }
}

/// Changes that no other number gives.
fn hidden(number: u32) -> Changes {
    let mut changes = Changes::default();
    let settings = Settings {
        hidden: true,
        ..Settings::default()
    };
    changes.put(Target::Object(format!("box/{number}")), settings);
    changes
}

/// A test of this file that is left out, in a process where a file that is too large is an error and
/// not the end.
fn apart(name: &str, home: &Path) -> Command {
    let mut command = Command::new("sh");
    command
        .args(["-c", "trap '' XFSZ; exec \"$@\"", "sh"])
        .arg(env::current_exe().unwrap())
        .args(["--exact", name, "--ignored", "--nocapture"])
        .env(HOME, home);
    command
}

/// Whether there is room on the disk, for this process.
fn has_room(has_room: bool) {
    let limit = Rlimit {
        current: (!has_room).then_some(NO_ROOM),
        maximum: None,
    };
    setrlimit(Resource::Fsize, limit).unwrap();
}

#[test]
fn a_full_disk_keeps_the_trial_and_the_file() {
    let home = tempfile::tempdir().unwrap();
    let done = apart("all_is_written_without_room", home.path()).output();
    let done = done.unwrap();
    let said = [done.stdout, done.stderr].map(|it| String::from_utf8_lossy(&it).into_owned());
    assert!(done.status.success(), "{}", said.join("\n"));
    assert!(said[0].contains("9 were refused"), "{}", said[0]);
}

/// What is written, by its name.
type Write<'a> = (&'a str, Box<dyn Fn() -> Result<(), String> + 'a>);

fn told<T, E: ToString>(done: Result<T, E>) -> Result<(), String> {
    done.map(|_| ()).map_err(|why| why.to_string())
}

#[test]
#[ignore = "it is run in a process of its own"]
fn all_is_written_without_room() {
    let Some(home) = env::var_os(HOME) else {
        return;
    };
    let desk = Desk::at(Path::new(&home));
    let (folder, model, state) = (desk.folder(), desk.model(), desk.state());
    // There is one of each before.
    let trial = Trials::beside(&state).open(&folder, &model).unwrap().file;
    trial.give(hidden(1));
    trial.write().unwrap();
    let texts = Unsaved::beside(&state);
    texts.keep(&desk.text("return 2\n".into())).unwrap();
    let left = |words: &str| FolderState {
        words: words.to_owned(),
        ..FolderState::default()
    };
    state::keep_folder(&state, folder.root(), &left("box")).unwrap();
    state::keep_last_folder(&state, folder.root()).unwrap();
    let variants = Variants::of(&folder).unwrap();
    let blue = variants.keep(&model, "Blue", &hidden(1)).unwrap();
    let views = Views::of(&folder);
    let near = views.keep("Near", EyeLevel::default(), 0.0, false).unwrap();
    let categories = Categories::new(folder.root(), vec![model.clone()], Rules::default());
    let filed = categories.move_to(&[0], "Crates").unwrap();
    project::keep(&folder, &filed).unwrap();
    let categories = Categories::new(
        folder.root(),
        vec![model.clone()],
        project::read(&folder).unwrap(),
    );
    let filed = categories.move_to(&[0], "Boxes").unwrap();
    let script = folder.root().join("post.kasset");

    // Given once: the second write has nothing else than what the first one could not write.
    trial.give(hidden(2));
    let favourites = [PathBuf::from("box.glb")];
    let writes: [Write<'_>; 9] = [
        ("a trial", Box::new(|| told(trial.write()))),
        (
            "a text",
            Box::new(|| told(texts.keep(&desk.text("return 3\n".into())))),
        ),
        (
            "a folder",
            Box::new(|| told(state::keep_folder(&state, folder.root(), &left("post")))),
        ),
        (
            "the favourites",
            Box::new(|| {
                let root = folder.root();
                told(state::keep_favourites(&state, root, &favourites, true))
            }),
        ),
        (
            "the last folder",
            Box::new(|| told(state::keep_last_folder(&state, Path::new("/another")))),
        ),
        (
            "a variant",
            Box::new(|| told(variants.keep_over(&blue, &hidden(3)))),
        ),
        (
            "a view",
            Box::new(|| told(views.rename(&near, "Nearer than before"))),
        ),
        (
            "kassets.toml",
            Box::new(|| told(project::keep(&folder, &filed))),
        ),
        (
            "a script",
            Box::new(|| told(typed::save(&folder, &script, BEFORE, "return 4 -- post\n"))),
        ),
    ];
    for (what, write) in &writes {
        let before = desk.files();
        has_room(false);
        let done = write();
        has_room(true);
        assert!(done.is_err(), "{what} is written");
        // Neither cut, nor something beside.
        assert!(desk.files() == before, "{what}: the files are others");
        write().unwrap_or_else(|why| panic!("{what}: {why}"));
        assert!(desk.files() != before, "{what} is not written");
    }
    let again = Trials::beside(&state).open(&folder, &model).unwrap();
    assert_eq!(again.changes, hidden(2));
    println!("{} were refused", writes.len());
}

#[test]
fn a_killed_window_comes_back_as_it_was() {
    let home = tempfile::tempdir().unwrap();
    let desk = Desk::at(home.path());
    for round in 1..=8_u32 {
        let mut process = apart("all_is_written_until_the_end", home.path())
            .env(FIRST, (round * 1_000).to_string())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(process.stdout.take().unwrap()).lines();
        let mut last = None;
        // Another moment each time.
        let number = |line: String| line.rsplit_once("kept ")?.1.parse::<u32>().ok();
        for line in lines.by_ref() {
            last = number(line.unwrap()).or(last);
            if last.is_some_and(|last| last % 1_000 >= round) {
                break;
            }
        }
        // It is SIGKILL.
        process.kill().unwrap();
        process.wait().unwrap();
        for line in lines {
            last = number(line.unwrap()).or(last);
        }
        let last = last.expect("nothing was written");

        // All that was said to be kept is there. What was being written is, or is not.
        let (folder, state) = (desk.folder(), desk.state());
        let trial = Trials::beside(&state).open(&folder, &desk.model()).unwrap();
        assert!(trial.wrong.is_empty() && trial.set_aside.is_none());
        let all = [hidden(last), hidden(last + 1)];
        assert!(all.contains(&trial.changes), "{last}: {:?}", trial.changes);
        let texts = Unsaved::beside(&state).list(&folder).unwrap();
        assert!(texts.unread.is_empty(), "{:?}", texts.unread);
        let all = [last, last + 1].map(|it| desk.text(format!("return {it}\n")));
        assert!(texts.texts.iter().all(|text| all.contains(text)));
        assert_eq!(texts.texts.len(), 1);
        let left = state::folder(&state, folder.root()).unwrap().unwrap();
        assert!([last, last + 1].contains(&left.words.parse().unwrap()));
    }
}

#[test]
#[ignore = "it is run in a process of its own"]
fn all_is_written_until_the_end() {
    let Some(home) = env::var_os(HOME) else {
        return;
    };
    let first: u32 = env::var(FIRST).unwrap().parse().unwrap();
    let desk = Desk::at(Path::new(&home));
    let (folder, state) = (desk.folder(), desk.state());
    let trial = Trials::beside(&state).open(&folder, &desk.model());
    let (trial, texts) = (trial.unwrap().file, Unsaved::beside(&state));
    for number in first..first + 1_000 {
        trial.give(hidden(number));
        trial.write().unwrap();
        texts
            .keep(&desk.text(format!("return {number}\n")))
            .unwrap();
        let left = FolderState {
            words: number.to_string(),
            ..FolderState::default()
        };
        state::keep_folder(&state, folder.root(), &left).unwrap();
        // It ends here too when nobody listens any more.
        println!("kept {number}");
    }
}

/// The place where a disk was mounted would hold a view and nothing else, and the disk could be
/// taken for one that is there again.
#[test]
fn nothing_is_made_where_a_folder_was() {
    let home = tempfile::tempdir().unwrap();
    let desk = Desk::at(home.path());
    let views = Views::of(&desk.folder());
    let project = desk.root.join("project");
    fs::rename(&project, desk.root.join("away")).unwrap();
    let kept = views.keep("Near", EyeLevel::default(), 0.0, false);
    assert!(kept.is_err() && !project.exists(), "{kept:?}");
    fs::rename(desk.root.join("away"), &project).unwrap();
    views.keep("Near", EyeLevel::default(), 0.0, false).unwrap();
}
