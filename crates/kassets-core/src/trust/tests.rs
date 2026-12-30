use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::thread;

use tempfile::TempDir;

use super::*;

/// A machine of its own: a home, and a project that is not in it.
struct Desk {
    dir: TempDir,
}

impl Desk {
    fn new() -> Self {
        let desk = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        desk.folder("home");
        desk.project("work/workshop");
        desk
    }

    fn path(&self, path: &str) -> PathBuf {
        fs::canonicalize(self.dir.path()).unwrap().join(path)
    }

    fn folder(&self, path: &str) -> PathBuf {
        let path = self.path(path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn project(&self, path: &str) -> PathBuf {
        let root = self.folder(path);
        fs::write(root.join(project::FILE), "").unwrap();
        fs::write(root.join("chair.kasset"), "return ka.model({})").unwrap();
        root
    }

    /// As a new start of Kassets.
    fn trust(&self) -> Trust {
        let home = self.path("home");
        Trust::of(None, Some(home.as_os_str())).unwrap()
    }

    fn with_state(&self, state: &Path) -> Trust {
        let home = self.path("home");
        Trust::of(Some(state.as_os_str()), Some(home.as_os_str())).unwrap()
    }

    fn write_list(&self, text: impl AsRef<[u8]>) {
        let file = self.trust().file();
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, text).unwrap();
        set_mode(&file, 0o600);
    }
}

fn open(path: &Path) -> Folder {
    Folder::open(path).unwrap()
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn mode_of(path: &Path) -> u32 {
    fs::metadata(path).unwrap().mode() & 0o7777
}

#[track_caller]
fn question(trust: &Trust, folder: &Path) -> Question {
    match trust.ask(&open(folder)) {
        Answer::Not(question) => question,
        Answer::Trusted(trusted) => panic!("trusted: {}", trusted.root().display()),
    }
}

fn is_trusted(trust: &Trust, folder: &Path) -> bool {
    matches!(trust.ask(&open(folder)), Answer::Trusted(_))
}

fn say_yes(trust: &Trust, folder: &Path) -> Trusted {
    trust.trust(&question(trust, folder)).unwrap()
}

/// A list that trusts these, as Kassets writes it.
fn list_of(projects: &[&Path]) -> String {
    let projects = projects
        .iter()
        .map(|it| format!("{:?}", it.to_str().unwrap()));
    let projects: Vec<String> = projects.collect();
    format!("version = 1\nprojects = [{}]\n", projects.join(", "))
}

#[test]
fn a_project_is_not_trusted_at_first() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    let question = question(&desk.trust(), &workshop);
    assert_eq!(question.root(), workshop);
    assert!(question.why().is_none(), "{:?}", question.why());
    // To ask writes nothing.
    assert_eq!(fs::read_dir(desk.path("home")).unwrap().count(), 0);
}

#[test]
fn a_trusted_project_stays_so_at_the_next_start() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    let seats = desk.folder("work/workshop/seats");
    assert_eq!(say_yes(&desk.trust(), &workshop).root(), workshop);

    let Answer::Trusted(trusted) = desk.trust().ask(&open(&seats)) else {
        panic!("its folder is not trusted");
    };
    assert_eq!(trusted.root(), workshop);
    let script = trusted.script(&workshop.join("chair.kasset")).unwrap();
    assert_eq!(script.folder().root(), workshop);
    assert_eq!(script.path(), workshop.join("chair.kasset"));
    assert_eq!(desk.trust().projects().unwrap(), [workshop]);
}

#[test]
fn a_file_of_the_project_cannot_trust_it() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    let list = list_of(&[&workshop]);
    for path in [
        "trusted.toml",
        "kassets.toml",
        "kassets/trusted.toml",
        ".local/state/kassets/trusted.toml",
    ] {
        let path = workshop.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, &list).unwrap();
        set_mode(&path, 0o600);
        let question = question(&desk.trust(), &workshop);
        assert!(question.why().is_none(), "{:?}", question.why());
    }
}

#[test]
fn a_link_to_a_trusted_project_is_the_same_project() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    let link = desk.path("shortcut");
    symlink(&workshop, &link).unwrap();
    // Said yes to by the link, found by the path, and the other way round.
    say_yes(&desk.trust(), &link);
    assert_eq!(desk.trust().projects().unwrap(), [workshop.as_path()]);
    assert!(is_trusted(&desk.trust(), &workshop));
    assert!(is_trusted(&desk.trust(), &link));
    assert_eq!(desk.trust().remove(&link).unwrap(), [workshop.as_path()]);
    assert!(!is_trusted(&desk.trust(), &workshop));
}

#[test]
fn a_folder_around_a_trusted_project_is_not_trusted() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    say_yes(&desk.trust(), &workshop);
    assert!(is_trusted(&desk.trust(), &workshop));
    let beside = desk.project("work/workshop-2");
    for folder in [desk.path("work"), beside] {
        assert!(!is_trusted(&desk.trust(), &folder), "{folder:?}");
    }
}

#[test]
fn a_damaged_list_trusts_nobody() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    let good = list_of(&[&workshop]);
    desk.write_list(&good);
    assert!(is_trusted(&desk.trust(), &workshop));

    let path = workshop.to_str().unwrap();
    let deep = format!("{good}a = {}1{}\n", "[".repeat(5000), "]".repeat(5000));
    let large = format!("{good}#{}", " ".repeat(MOST_BYTES));
    let mut not_utf_8 = good.clone().into_bytes();
    not_utf_8.extend(b"# \xff\n");
    for (way, bytes) in [
        ("empty", Vec::new()),
        ("cut", good.as_bytes()[..good.len() - 3].to_vec()),
        ("twice", format!("{good}{good}").into_bytes()),
        ("too deep", deep.into_bytes()),
        ("too large", large.into_bytes()),
        ("not UTF-8", not_utf_8),
        ("no version", format!("projects = [{path:?}]\n").into()),
        ("version 0", good.replace("= 1", "= 0").into()),
        ("a text for version", good.replace("= 1", "= \"1\"").into()),
        ("no list", "version = 1\n".into()),
        (
            "a text",
            format!("version = 1\nprojects = {path:?}\n").into(),
        ),
        ("a number in it", good.replace("[", "[3, ").into()),
        ("a relative path", good.replace("[", "[\"a\", ").into()),
    ] {
        desk.write_list(&bytes);
        let question = question(&desk.trust(), &workshop);
        let why = question.why();
        assert!(
            matches!(why, Some(TrustError::Damaged(_))),
            "{way}: {why:?}"
        );
        assert!(desk.trust().projects().is_err(), "{way}");
        // To ask leaves it as it is.
        assert!(fs::read(desk.trust().file()).unwrap() == bytes, "{way}");
    }
}

#[test]
fn a_yes_sets_a_damaged_list_aside() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    desk.write_list("projects = ");
    say_yes(&desk.trust(), &workshop);
    assert_eq!(desk.trust().projects().unwrap(), [workshop]);
    let aside = desk.trust().file().with_added_extension("damaged");
    assert_eq!(fs::read_to_string(aside).unwrap(), "projects = ");
}

#[test]
fn a_list_of_a_later_version_trusts_nobody_and_is_left() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    let text = list_of(&[&workshop]).replace("= 1", "= 2");
    desk.write_list(&text);
    let question = question(&desk.trust(), &workshop);
    assert!(matches!(question.why(), Some(TrustError::Newer(2))));
    let yes = desk.trust().trust(&question);
    assert!(matches!(yes, Err(TrustError::Newer(2))), "{yes:?}");
    let removed = desk.trust().remove(&workshop);
    assert!(matches!(removed, Err(TrustError::Newer(2))), "{removed:?}");
    assert_eq!(fs::read_to_string(desk.trust().file()).unwrap(), text);
}

#[test]
fn a_list_that_is_not_only_ours_trusts_nobody() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    desk.write_list(list_of(&[&workshop]));
    let file = desk.trust().file();
    let folder = file.parent().unwrap().to_owned();
    let refused = || {
        let question = question(&desk.trust(), &workshop);
        let why = question.why();
        assert!(matches!(why, Some(TrustError::NotOurs(_))), "{why:?}");
        let yes = desk.trust().trust(&question);
        assert!(matches!(yes, Err(TrustError::NotOurs(_))), "{yes:?}");
    };
    for mode in [0o620, 0o602, 0o666] {
        set_mode(&file, mode);
        refused();
    }
    set_mode(&file, 0o600);
    set_mode(&folder, 0o777);
    refused();
    set_mode(&folder, 0o700);
    assert!(is_trusted(&desk.trust(), &workshop));

    // A link, which may lead to a file of the project.
    let elsewhere = workshop.join("list.toml");
    fs::rename(&file, &elsewhere).unwrap();
    symlink(&elsewhere, &file).unwrap();
    refused();

    // The files of the system are those of another user, whoever may write in them.
    let system = fs::metadata("/etc/passwd").unwrap();
    if fs::metadata(&workshop).unwrap().uid() != system.uid() {
        assert!(is_ours(Path::new("/etc/passwd"), &system, ALL).is_err());
    }
}

#[test]
fn a_list_that_cannot_be_read_trusts_nobody() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    let file = desk.trust().file();
    fs::create_dir_all(&file).unwrap();
    assert!(question(&desk.trust(), &workshop).why().is_some());
    fs::remove_dir(&file).unwrap();

    // It would make the reading wait for ever.
    rustix::fs::mkfifoat(
        rustix::fs::CWD,
        &file,
        rustix::fs::Mode::from_raw_mode(0o600),
    )
    .unwrap();
    assert!(question(&desk.trust(), &workshop).why().is_some());
    fs::remove_file(&file).unwrap();

    // The state folder is a file.
    let state = desk.path("state");
    fs::write(&state, "").unwrap();
    assert!(
        question(&desk.with_state(&state), &workshop)
            .why()
            .is_some()
    );
}

#[test]
fn a_project_cannot_bring_its_own_state_folder() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    let state = desk.folder("work/workshop/state");
    let inner = state.join("kassets");
    fs::create_dir(&inner).unwrap();
    let file = inner.join(FILE);
    fs::write(&file, list_of(&[&workshop])).unwrap();
    set_mode(&file, 0o600);
    // By the variable, then by a link in the state folder of the user.
    let link = desk.path("link");
    symlink(&state, &link).unwrap();
    for state in [&state, &link] {
        let question = question(&desk.with_state(state), &workshop);
        let why = question.why();
        assert!(matches!(why, Some(TrustError::ListInProject)), "{why:?}");
    }

    // Nor does a yes make one there.
    let trust = desk.with_state(&workshop.join("later/state"));
    let yes = trust.trust(&question(&trust, &workshop));
    assert!(matches!(yes, Err(TrustError::ListInProject)), "{yes:?}");
    assert!(!workshop.join("later").exists());
}

#[test]
fn a_home_folder_and_what_holds_it_are_never_trusted() {
    let desk = Desk::new();
    let home = desk.path("home");
    // As written by hand, or by a home that was elsewhere then.
    desk.write_list(list_of(&[&home, &desk.path(""), Path::new("/")]));
    for folder in [home.clone(), desk.path(""), PathBuf::from("/")] {
        let question = question(&desk.trust(), &folder);
        let why = question.why();
        assert!(matches!(why, Some(TrustError::TooWide)), "{why:?}");
        let yes = desk.trust().trust(&question);
        assert!(matches!(yes, Err(TrustError::TooWide)), "{yes:?}");
    }
    // A file of Kassets in the home makes it the root of what it holds.
    fs::write(home.join(project::FILE), "").unwrap();
    let inside = desk.folder("home/downloads");
    assert_eq!(question(&desk.trust(), &inside).root(), home);
    // A home that is a link is the one it leads to.
    let link = desk.path("link");
    symlink(&home, &link).unwrap();
    let trust = Trust::of(None, Some(link.as_os_str())).unwrap();
    let question = question(&trust, &home);
    assert!(matches!(question.why(), Some(TrustError::TooWide)));
}

#[test]
fn without_a_home_there_is_no_list() {
    let state = Some(OsStr::new("/state"));
    assert!(Trust::of(state, None).is_none());
    assert!(Trust::of(state, Some(OsStr::new("home"))).is_none());
    // As the XDG specification says, a relative state folder does not count.
    let trust = Trust::of(Some(OsStr::new("state")), Some(OsStr::new("/h"))).unwrap();
    let file = Path::new("/h/.local/state/kassets/trusted.toml");
    assert_eq!(trust.file(), file);
}

#[test]
fn a_folder_where_everybody_writes_is_never_trusted() {
    let desk = Desk::new();
    let shared = desk.project("shared");
    set_mode(&shared, 0o1777);
    desk.write_list(list_of(&[&shared]));
    let question = question(&desk.trust(), &shared);
    assert!(matches!(question.why(), Some(TrustError::Shared)));
}

#[test]
fn a_root_that_moves_is_asked_again() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    let seats = desk.folder("work/workshop/seats");
    say_yes(&desk.trust(), &workshop);
    assert!(is_trusted(&desk.trust(), &seats));

    // Below: it is a project of its own when it is opened.
    let below = seats.join(project::FILE);
    fs::write(&below, "").unwrap();
    assert_eq!(question(&desk.trust(), &seats).root(), seats);
    assert!(is_trusted(&desk.trust(), &workshop));
    fs::remove_file(&below).unwrap();

    // So is a repository that was cloned there.
    fs::create_dir(seats.join(".git")).unwrap();
    assert_eq!(question(&desk.trust(), &seats).root(), seats);

    // Above, once the folder has nothing of Kassets itself.
    fs::remove_file(workshop.join(project::FILE)).unwrap();
    assert!(is_trusted(&desk.trust(), &workshop));
    fs::write(desk.path("work").join(project::FILE), "").unwrap();
    assert_eq!(question(&desk.trust(), &workshop).root(), desk.path("work"));

    // It is taken back all the same.
    assert_eq!(desk.trust().remove(&workshop).unwrap(), [workshop]);
}

#[test]
fn a_trust_does_not_grow_to_the_repository_around() {
    let desk = Desk::new();
    let repository = desk.folder("work/repository");
    let seats = desk.folder("work/repository/seats");
    say_yes(&desk.trust(), &seats);
    assert!(is_trusted(&desk.trust(), &seats));

    // It is the project now, and nobody said yes to it.
    fs::write(repository.join(".git"), "gitdir: elsewhere").unwrap();
    for folder in [&seats, &repository] {
        assert_eq!(question(&desk.trust(), folder).root(), repository);
    }
    say_yes(&desk.trust(), &seats);
    assert!(is_trusted(&desk.trust(), &repository));

    // Both are taken back from the folder.
    let mut gone = desk.trust().remove(&seats).unwrap();
    gone.sort();
    assert_eq!(gone, [repository, seats]);
}

#[test]
fn a_yes_is_for_the_folder_that_was_asked_for() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    let trust = desk.trust();
    let asked = question(&trust, &workshop);
    // Another folder at the same path, then a link.
    fs::rename(&workshop, desk.path("work/before")).unwrap();
    desk.project("work/workshop");
    let yes = trust.trust(&asked);
    assert!(matches!(yes, Err(TrustError::Moved)), "{yes:?}");
    fs::rename(&workshop, desk.path("work/other")).unwrap();
    symlink(desk.path("work/other"), &workshop).unwrap();
    let yes = trust.trust(&asked);
    assert!(matches!(yes, Err(TrustError::Moved)), "{yes:?}");
    assert!(trust.projects().unwrap().is_empty());
}

#[test]
fn a_trusted_path_that_becomes_a_link_trusts_nothing_else() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    let other = desk.project("other");
    say_yes(&desk.trust(), &workshop);
    // Opened before, asked after.
    let opened = open(&workshop);
    fs::rename(&workshop, desk.path("work/before")).unwrap();
    symlink(&other, &workshop).unwrap();
    assert!(matches!(desk.trust().ask(&opened), Answer::Not(_)));
    assert_eq!(question(&desk.trust(), &workshop).root(), other);
}

#[test]
fn a_new_folder_at_a_trusted_path_is_trusted() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    say_yes(&desk.trust(), &workshop);
    fs::remove_dir_all(&workshop).unwrap();
    assert_eq!(desk.trust().projects().unwrap(), [workshop.as_path()]);
    desk.project("work/workshop");
    assert!(is_trusted(&desk.trust(), &workshop));
}

#[test]
fn a_path_that_is_not_utf_8_is_never_taken_for_another() {
    let desk = Desk::new();
    let work = desk.path("work");
    // What a careless reading makes of both.
    let replaced = desk.project("work/a\u{fffd}");
    say_yes(&desk.trust(), &replaced);
    for name in [b"a\xff", b"a\xfe"] {
        let root = work.join(OsStr::from_bytes(name));
        fs::create_dir(&root).unwrap();
        let question = question(&desk.trust(), &root);
        assert_eq!(question.root(), root);
        assert!(matches!(question.why(), Some(TrustError::NotUtf8)));
        let yes = desk.trust().trust(&question);
        assert!(matches!(yes, Err(TrustError::NotUtf8)), "{yes:?}");
    }
    assert_eq!(desk.trust().projects().unwrap(), [replaced]);
}

#[test]
fn a_path_is_compared_to_the_letter() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    let other = desk.project("work/Workshop");
    say_yes(&desk.trust(), &workshop);
    assert!(!is_trusted(&desk.trust(), &other));
    let path = workshop.to_str().unwrap();
    for written in [format!("{path}/"), format!("{path}/../workshop")] {
        desk.write_list(list_of(&[Path::new(&written)]));
        assert!(!is_trusted(&desk.trust(), &workshop), "{written}");
    }
    // Whatever is in a name, it is read back.
    let odd = desk.project("work/a \"b\"\n', \\ é");
    say_yes(&desk.trust(), &odd);
    assert!(is_trusted(&desk.trust(), &odd));
}

#[test]
fn a_project_is_taken_back() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    let seats = desk.folder("work/workshop/seats");
    let other = desk.project("other");
    assert!(desk.trust().remove(&workshop).unwrap().is_empty());
    assert_eq!(fs::read_dir(desk.path("home")).unwrap().count(), 0);

    say_yes(&desk.trust(), &workshop);
    say_yes(&desk.trust(), &other);
    // From a folder of it.
    assert_eq!(desk.trust().remove(&seats).unwrap(), [workshop.as_path()]);
    assert!(!is_trusted(&desk.trust(), &workshop));
    assert!(is_trusted(&desk.trust(), &other));

    // When it is gone from the disk.
    fs::remove_dir_all(&other).unwrap();
    assert_eq!(desk.trust().remove(&other).unwrap(), [other]);
    assert!(desk.trust().projects().unwrap().is_empty());
}

#[test]
fn the_list_is_for_the_user_alone_and_keeps_what_it_does_not_know() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    let other = desk.project("other");
    say_yes(&desk.trust(), &workshop);
    let file = desk.trust().file();
    assert_eq!(mode_of(&file), 0o600);
    assert_eq!(mode_of(file.parent().unwrap()), 0o700);

    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, format!("# mine\n{text}later = 3\n")).unwrap();
    set_mode(&file, 0o644);
    say_yes(&desk.trust(), &other);
    assert_eq!(mode_of(&file), 0o600);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("# mine\n"), "{text}");
    assert!(text.contains("later = 3\n"), "{text}");
    assert_eq!(desk.trust().projects().unwrap(), [workshop, other]);
}

#[test]
fn a_list_that_cannot_be_written_stays_whole() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    // Nearly full: one more path would make it a list that nobody can read.
    let room = " ".repeat(MOST_BYTES - 40);
    let full = format!("version = 1\nprojects = []\n#{room}");
    desk.write_list(&full);
    let yes = desk.trust().trust(&question(&desk.trust(), &workshop));
    assert!(matches!(yes, Err(TrustError::Full)), "{yes:?}");
    let file = desk.trust().file();
    assert!(fs::read_to_string(&file).unwrap() == full);
    assert!(!is_trusted(&desk.trust(), &workshop));
    // The list and its lock: nothing half written is left.
    assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 2);
}

#[test]
fn two_that_write_at_once_lose_nothing() {
    let desk = Desk::new();
    let old: Vec<PathBuf> = (0..8).map(|n| desk.project(&format!("old-{n}"))).collect();
    let new: Vec<PathBuf> = (0..8).map(|n| desk.project(&format!("new-{n}"))).collect();
    for project in &old {
        say_yes(&desk.trust(), project);
    }
    let desk = &desk;
    thread::scope(|scope| {
        for (old, new) in old.iter().zip(&new) {
            scope.spawn(move || desk.trust().remove(old).unwrap());
            scope.spawn(move || say_yes(&desk.trust(), new));
        }
    });
    let mut projects = desk.trust().projects().unwrap();
    projects.sort();
    assert_eq!(projects, new);
}

#[test]
fn a_run_that_is_asked_for_once_writes_nothing() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    let seats = desk.folder("work/workshop/seats");
    let trusted = Trusted::for_this_run(&open(&seats)).unwrap();
    assert_eq!(trusted.root(), workshop);
    assert_eq!(fs::read_dir(desk.path("home")).unwrap().count(), 0);
    assert!(!is_trusted(&desk.trust(), &workshop));
}

#[test]
fn a_script_that_is_named_runs_and_reaches_its_project_only() {
    let desk = Desk::new();
    let workshop = desk.path("work/workshop");
    let seats = desk.folder("work/workshop/seats");
    let chair = workshop.join("chair.kasset");
    let script = Runnable::named(&open(&seats), &chair).unwrap();
    assert_eq!(script.path(), chair);
    assert_eq!(script.folder().root(), workshop);
    assert!(!is_trusted(&desk.trust(), &workshop));

    // Neither by its path nor by a link does a project give a script of another one.
    let other = desk.project("other").join("chair.kasset");
    let link = workshop.join("link.kasset");
    symlink(&other, &link).unwrap();
    let trusted = Trusted::for_this_run(&open(&workshop)).unwrap();
    for path in [&other, &link] {
        let script = trusted.script(path);
        assert!(matches!(script, Err(FolderError::Outside)), "{script:?}");
    }
}
