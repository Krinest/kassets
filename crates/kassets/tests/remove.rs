//! The entry of the menu and `ka remove`, through the real binary. It is linked into a home of its
//! own, which is all that a command is told: `HOME` is there, and no other variable of the machine.

// The models written by hand are of no use here.
#[allow(dead_code)]
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use kassets_core::Folder;
use kassets_core::changes::{Changes, Said, Settings, Target, Tint};
use kassets_core::state::{self, FolderState};
use kassets_core::trials::Trials;
use kassets_core::unsaved::{Text, Unsaved};
use serde_json::{Value, json};
use tempfile::TempDir;

use common::{document, text};

const ENTRY: &str = ".local/share/applications/kassets.desktop";
const ICON: &str = ".local/share/icons/hicolor/scalable/apps/kassets.svg";
const CACHED: &str = ".cache/kassets/thumbnails/7/0123456789abcdef0123456789abcdef";
const STATE: &str = ".local/state/kassets";

/// A home, and the program in one of its folders.
struct Home {
    /// Removed at the end.
    _folder: TempDir,
    root: PathBuf,
}

impl Home {
    fn new(programs: &str) -> Self {
        // On the disk of the binary, for a link to be enough. A copy would be the size of the
        // program, and could still be open for writing when it is started.
        let folder = TempDir::new_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let root = fs::canonicalize(folder.path()).unwrap();
        fs::create_dir(root.join(programs)).unwrap();
        let program = root.join(programs).join("kassets");
        fs::hard_link(env!("CARGO_BIN_EXE_kassets"), program).unwrap();
        Self {
            _folder: folder,
            root,
        }
    }

    fn at(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn path(&self, name: &str) -> String {
        self.at(name).to_str().unwrap().to_owned()
    }

    fn put(&self, name: &str, content: &str) {
        let path = self.at(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.at(name)).unwrap()
    }

    fn is_there(&self, name: &str) -> bool {
        fs::symlink_metadata(self.at(name)).is_ok()
    }

    /// Runs a program of this home, without a terminal and without a screen.
    fn start(&self, program: &Path, args: &[&str], more: &[(&str, &Path)]) -> Output {
        assert!(program.starts_with(&self.root), "{}", program.display());
        let mut command = Command::new(program);
        command.args(args).current_dir(&self.root).env_clear();
        command.env("HOME", &self.root);
        for (name, folder) in more {
            assert!(folder.starts_with(&self.root), "{}", folder.display());
            command.env(name, folder);
        }
        let output = command.output().unwrap();
        println!("$ ka {}", args.join(" "));
        println!("{}{}", text(&output.stdout), text(&output.stderr));
        output
    }

    fn run(&self, args: &[&str]) -> Output {
        self.start(&self.at("bin/kassets"), args, &[])
    }

    /// What `tools/install.sh` asks of the program it has just put there.
    #[track_caller]
    fn write_entry_of(&self, program: &str) {
        let output = self.start(&self.at(program), &["update", "--desktop-entry"], &[]);
        ended(&output, 0);
    }
}

#[track_caller]
fn ended(output: &Output, code: i32) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
}

/// Every path under a folder, with what each file holds and where each link leads.
fn tree(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    let mut left = vec![folder.to_owned()];
    while let Some(folder) = left.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let entry = entry.unwrap();
            let (path, kind) = (entry.path(), entry.file_type().unwrap());
            let holds = if kind.is_dir() {
                left.push(path.clone());
                Vec::new()
            } else if kind.is_symlink() {
                fs::read_link(&path)
                    .unwrap()
                    .into_os_string()
                    .into_encoded_bytes()
            } else {
                fs::read(&path).unwrap()
            };
            all.insert(path, holds);
        }
    }
    all
}

/// What the desktop starts, by the rules of the specification: the escapes of any text of an entry
/// are read first, then those of an argument in quotes, then the codes.
fn started(entry: &str, folder: Option<&str>) -> Vec<String> {
    let line = entry.lines().find_map(|line| line.strip_prefix("Exec="));
    let argument = line.unwrap().replace(r"\\", r"\");
    let mut left = argument.strip_prefix('"').unwrap().chars();
    let mut program = String::new();
    loop {
        match left.next().unwrap() {
            '"' => break,
            '\\' => program.push(left.next().unwrap()),
            '%' => {
                assert_eq!(left.next(), Some('%'));
                program.push('%');
            }
            c => program.push(c),
        }
    }
    assert_eq!(left.as_str(), " %f");
    let folder = folder.map(str::to_owned);
    [program].into_iter().chain(folder).collect()
}

fn paths(of: &Value) -> Vec<&str> {
    let all = of.as_array().unwrap().iter();
    all.map(|it| it["path"].as_str().unwrap()).collect()
}

#[test]
fn the_entry_opens_a_folder() {
    let programs = "my \"50%\" `$\\ programs";
    let home = Home::new(programs);
    let program = home.path(&format!("{programs}/kassets"));
    home.write_entry_of(&format!("{programs}/kassets"));
    let entry = home.read(ENTRY);
    println!("{entry}");
    assert!(entry.starts_with("[Desktop Entry]\n"));
    for line in [
        "Type=Application",
        "Name=Kassets",
        "Icon=kassets",
        "Terminal=false",
        "MimeType=inode/directory;",
        // The id of the window.
        "StartupWMClass=kassets",
    ] {
        assert!(entry.lines().any(|it| it == line), "{line}");
    }
    assert!(home.read(ICON).contains("<svg"));

    let opened = |folder: Option<&str>| {
        let words = started(&entry, folder);
        assert_eq!(words[0], program);
        let args: Vec<&str> = words[1..].iter().map(String::as_str).collect();
        home.start(Path::new(&words[0]), &args, &[]).status.code()
    };
    // The folder is there, and only a screen is missing.
    fs::create_dir(home.at("some models")).unwrap();
    assert_eq!(opened(Some(&home.path("some models"))), Some(4));
    assert_eq!(opened(Some(&home.path("nowhere"))), Some(3));
    // From the menu.
    assert_eq!(opened(None), Some(4));

    // Nothing says that folders are to be opened by it.
    let written = tree(&home.at(".local/share"));
    let files = written.keys().filter(|path| path.is_file());
    let files: Vec<_> = files.cloned().collect();
    assert_eq!(files, [home.at(ENTRY), home.at(ICON)]);
    assert!(!home.is_there(".config"));
}

#[test]
fn an_entry_the_user_changed_is_left() {
    let home = Home::new("bin");
    home.write_entry_of("bin/kassets");
    let first = home.read(ENTRY);
    assert_eq!(started(&first, None), [home.path("bin/kassets")]);

    // The program moves: the entry follows it.
    fs::create_dir(home.at("elsewhere")).unwrap();
    fs::rename(home.at("bin/kassets"), home.at("elsewhere/kassets")).unwrap();
    home.write_entry_of("elsewhere/kassets");
    let second = home.read(ENTRY);
    assert_eq!(started(&second, None), [home.path("elsewhere/kassets")]);
    fs::rename(home.at("elsewhere/kassets"), home.at("bin/kassets")).unwrap();

    let mine = second.replace("Name=Kassets", "Name=My models");
    assert_ne!(mine, second);
    home.put(ENTRY, &mine);
    home.write_entry_of("bin/kassets");
    assert_eq!(home.read(ENTRY), mine);

    let output = home.run(&["remove", "--yes", "--json"]);
    ended(&output, 0);
    let entry = home.path(ENTRY);
    assert!(paths(&document(&output)["stays"]).contains(&&*entry));
    assert_eq!(home.read(ENTRY), mine);
    assert!(!home.is_there(ICON));

    // A link is the user's too, and only the link goes.
    fs::rename(home.at(ENTRY), home.at("mine.desktop")).unwrap();
    symlink(home.at("mine.desktop"), home.at(ENTRY)).unwrap();
    home.write_entry_of("bin/kassets");
    assert_eq!(home.read("mine.desktop"), mine);
    let output = home.run(&["remove", "--all", "--yes", "--json"]);
    ended(&output, 0);
    assert!(paths(&document(&output)["takes"]).contains(&&*entry));
    assert!(!home.is_there(ENTRY));
    assert_eq!(home.read("mine.desktop"), mine);
}

#[test]
fn remove_says_what_it_takes_and_what_stays() {
    let home = Home::new("bin");
    home.write_entry_of("bin/kassets");
    home.put(CACHED, "a picture");
    home.put(".config/kassets/settings.toml", "channel = \"next\"\n");
    home.put("project/chair.glb", "a model");
    home.put("project/stool.kasset", "a script");
    let state = home.at(STATE).join("state.toml");
    let project = home.at("project");
    state::keep_last_folder(&state, &project).unwrap();
    state::keep_folder(&state, &project, &FolderState::default()).unwrap();
    let chair = home.at("project/chair.glb");
    let trials = Trials::beside(&state);
    let trial = trials.open(&Folder::open(&project).unwrap(), &chair);
    let mut changes = Changes::default();
    let blue = Settings {
        tint: Some(Said::To(Tint([0, 0, 220]))),
        ..Settings::default()
    };
    changes.put(Target::Model, blue);
    let trial = trial.unwrap().file;
    trial.give(changes);
    trial.write().unwrap();
    let stool = Text {
        script: home.at("project/stool.kasset"),
        model: home.at("project/stool.kasset"),
        base: String::new(),
        text: "typed".into(),
        over: None,
    };
    Unsaved::beside(&state).keep(&stool).unwrap();

    // Nobody is there to answer.
    let all = || [".cache", ".config", ".local", "project"].map(|it| tree(&home.at(it)));
    let before = all();
    for args in [&["remove"][..], &["remove", "--all"], &["remove", "--json"]] {
        let output = home.run(args);
        ended(&output, 2);
        let said = text(&output.stderr);
        assert!(said.contains("nothing is removed"), "{said}");
        assert!(all() == before);
    }

    let output = home.run(&["remove", "--yes"]);
    ended(&output, 0);
    let said = text(&output.stdout);
    let at = |what: &str| {
        let found = said.find(what);
        found.unwrap_or_else(|| panic!("{what} is not said"))
    };
    let stays = at("It leaves:");
    for taken in [ENTRY, ICON, ".cache/kassets"] {
        assert!(at(&home.path(taken)) < stays, "{taken}");
        assert!(!home.is_there(taken), "{taken}");
    }
    for left in [
        // A build that was not published.
        "bin/kassets",
        ".config/kassets",
        STATE,
        "project",
        "project/chair.glb",
        "project/stool.kasset",
    ] {
        assert!(at(&home.path(left)) > stays, "{left}");
        assert!(home.is_there(left), "{left}");
    }
    let state = tree(&home.at(STATE));
    let files = state.keys().filter(|path| path.is_file());
    // The one of the window, of the folder, of the trial and of the text, and a lock.
    assert_eq!(files.count(), 5);

    let output = home.run(&["remove", "--yes", "--json"]);
    ended(&output, 0);
    let found = document(&output);
    assert_eq!(
        (&found["error"], &found["action"]),
        (&json!(null), &json!("nothing"))
    );

    let output = home.run(&["remove", "--all", "--yes", "--json"]);
    ended(&output, 0);
    let found = document(&output);
    assert_eq!(found["action"], "removed");
    let taken = [home.path(".config/kassets"), home.path(STATE)];
    assert_eq!(paths(&found["takes"]), taken);
    assert_eq!(paths(&found["stays"]), [home.path("bin/kassets")]);
    assert_eq!(found["projects"], json!([home.path("project")]));
    let trial = json!({"model": home.path("project/chair.glb"), "variant": null});
    assert_eq!(found["trials"], json!([trial]));
    assert_eq!(found["texts"], json!([home.path("project/stool.kasset")]));
    assert_eq!(found["failed"], json!([]));
    for gone in [".config", ".local", ".cache"] {
        assert!(!home.is_there(gone), "{gone}");
    }
}

#[test]
fn remove_never_touches_a_project() {
    let home = Home::new("bin");
    home.write_entry_of("bin/kassets");
    for file in [
        "kassets.toml",
        "chair.glb",
        "kassets/variants/blue-8s6p.toml",
        "kassets/textures/oak-0123456789abcdef/oak.png",
        "kassets/views/front.toml",
        "kassets/looks/oak.toml",
        "kassets/mine.txt",
    ] {
        home.put(&format!("project/{file}"), file);
    }
    let project = home.at("project");
    let before = tree(&project);

    // Links that lead to it, in place of what Kassets writes.
    let state = home.at(STATE).join("state.toml");
    state::keep_last_folder(&state, &project).unwrap();
    symlink(&project, home.at(STATE).join("pictures")).unwrap();
    home.put(&format!("{STATE}/notes.txt"), "of the user");
    fs::create_dir_all(home.at(".cache/kassets")).unwrap();
    symlink(&project, home.at(".cache/kassets/thumbnails")).unwrap();
    fs::create_dir_all(home.at(".config")).unwrap();
    symlink(project.join("kassets"), home.at(".config/kassets")).unwrap();

    let output = home.run(&["remove", "--all", "--yes", "--json"]);
    ended(&output, 0);
    assert!(tree(&project) == before);
    assert!(!home.is_there(".cache") && !home.is_there(".config"));
    // What it does not know is left, and said.
    let left = tree(&home.at(STATE));
    let notes = format!("{STATE}/notes.txt");
    assert_eq!(left.keys().collect::<Vec<_>>(), [&home.at(&notes)]);
    let found = document(&output);
    assert!(paths(&found["stays"]).contains(&&*home.path(&notes)));

    // Its own folder in the place of those of the user.
    let more = ["XDG_CACHE_HOME", "XDG_CONFIG_HOME", "XDG_STATE_HOME"];
    let more = more.map(|name| (name, &*project));
    let args = ["remove", "--all", "--yes"];
    ended(&home.start(&home.at("bin/kassets"), &args, &more), 0);
    assert!(tree(&project) == before);
}
