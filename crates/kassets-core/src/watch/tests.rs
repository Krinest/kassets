//! The time is given to [`Tree`], and the events of inotify are there as soon as the call that
//! made them returns: nothing here sleeps.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::symlink;
use std::sync::mpsc::{self, RecvTimeoutError};

use tempfile::TempDir;

use super::*;

/// Only to fail instead of hanging.
const NEVER: Duration = Duration::from_secs(30);

struct Watching {
    /// Holds the folder, and what is beside it.
    home: TempDir,
    root: PathBuf,
    tree: Tree,
    clock: Instant,
}

impl Watching {
    /// Watches a folder holding these files.
    fn over(files: &[&str]) -> Self {
        Self::with(files, Settings::default())
    }

    fn with(files: &[&str], settings: Settings) -> Self {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().canonicalize().unwrap().join("opened");
        fs::create_dir(&root).unwrap();
        for file in files {
            write(&root.join(file), "first");
        }
        let folder = Folder::open(&root).unwrap().searching_at_most(100_000, 3);
        let clock = Instant::now();
        let tree = Tree::start(folder, settings, clock, &AtomicBool::new(false)).unwrap();
        Self {
            home,
            root,
            tree,
            clock,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    /// A file or a folder outside the opened one.
    fn beside(&self, name: &str) -> PathBuf {
        self.home.path().join(name)
    }

    /// Takes the events in, `later` after the last time.
    fn read(&mut self, later: Duration) {
        self.clock += later;
        self.tree.read(self.clock, &AtomicBool::new(false)).unwrap();
    }

    fn tell(&mut self, later: Duration) -> Option<Changes> {
        self.clock += later;
        self.tree.tell(self.clock)
    }

    /// What is told once quiet, after what was just done.
    fn settle(&mut self) -> Changes {
        self.read(Duration::ZERO);
        self.tell(QUIET).unwrap_or_default()
    }

    fn names(&self, paths: &BTreeSet<PathBuf>) -> Vec<String> {
        let name = |path: &PathBuf| path.strip_prefix(&self.root).unwrap().display().to_string();
        paths.iter().map(name).collect()
    }

    /// What was added, changed and removed, once quiet.
    fn told(&mut self) -> [Vec<String>; 3] {
        let changes = self.settle();
        assert!(!changes.list_again && !changes.gone && changes.unwatched.is_none());
        [changes.added, changes.changed, changes.removed].map(|paths| self.names(&paths))
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mounts: Mounts::default(),
            most_watches: usize::MAX,
        }
    }
}

fn write(path: &Path, what: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, what).unwrap();
}

fn append(path: &Path, what: &str) {
    let mut file = OpenOptions::new().append(true).open(path).unwrap();
    file.write_all(what.as_bytes()).unwrap();
}

/// Watching, with the first word already taken.
fn watching(files: &[&str]) -> Watching {
    let mut watching = Watching::over(files);
    let first = watching.tell(Duration::ZERO).unwrap();
    assert_eq!(
        first,
        Changes {
            began: true,
            ..Changes::default()
        }
    );
    watching
}

fn nothing() -> [Vec<String>; 3] {
    [vec![], vec![], vec![]]
}

#[test]
fn a_file_saved_in_several_writes_is_told_once() {
    let mut it = watching(&[]);
    let half = QUIET / 2;
    let mut file = File::create(it.path("chair.fbx")).unwrap();
    file.write_all(b"one").unwrap();
    it.read(Duration::ZERO);
    assert_eq!(it.tell(half), None);
    file.write_all(b"two").unwrap();
    it.read(Duration::ZERO);
    // Quiet since the first write, not since the last.
    assert_eq!(it.tell(half), None);
    // A write whose event is not read yet: the size moved.
    file.write_all(b"three").unwrap();
    assert_eq!(it.tell(QUIET), None);
    it.read(Duration::ZERO);
    let told = it.tell(QUIET).unwrap();
    assert_eq!(it.names(&told.added), ["chair.fbx"]);
    assert!(told.changed.is_empty() && told.removed.is_empty());
    assert_eq!(it.tell(QUIET), None);
}

#[test]
fn a_file_replaced_by_a_rename_is_a_change() {
    let mut it = watching(&["chair.glb", "wood.png"]);
    // Written beside, then renamed over it.
    write(&it.path("chair.glb.tmp"), "second");
    fs::rename(it.path("chair.glb.tmp"), it.path("chair.glb")).unwrap();
    assert_eq!(it.told(), [vec![], vec!["chair.glb".to_owned()], vec![]]);
    // The old one put aside, the new one written, the old one removed.
    fs::rename(it.path("wood.png"), it.path("wood.png~")).unwrap();
    it.read(Duration::ZERO);
    write(&it.path("wood.png"), "second");
    fs::remove_file(it.path("wood.png~")).unwrap();
    assert_eq!(it.told(), [vec![], vec!["wood.png".to_owned()], vec![]]);
}

#[test]
fn a_model_added_or_removed_is_told() {
    let mut it = watching(&["old/table.fbx"]);
    write(&it.path("chair.gltf"), "model");
    write(&it.path("chair.bin"), "shape");
    let added = vec!["chair.bin".to_owned(), "chair.gltf".to_owned()];
    assert_eq!(it.told(), [added, vec![], vec![]]);
    fs::remove_file(it.path("chair.gltf")).unwrap();
    assert_eq!(it.told(), [vec![], vec![], vec!["chair.gltf".to_owned()]]);

    // A new folder, holding files before it is watched, and one written after.
    write(&it.path("new/deep/lamp.fbx"), "model");
    let added = vec!["new/deep/lamp.fbx".to_owned()];
    assert_eq!(it.told(), [added, vec![], vec![]]);
    write(&it.path("new/deep/shade.PNG"), "picture");
    let added = vec!["new/deep/shade.PNG".to_owned()];
    assert_eq!(it.told(), [added, vec![], vec![]]);

    // A folder moved inside, moved out, deleted.
    fs::rename(it.path("new"), it.path("kept")).unwrap();
    let moved = |to: &str| {
        vec![
            format!("{to}/deep/lamp.fbx"),
            format!("{to}/deep/shade.PNG"),
        ]
    };
    assert_eq!(it.told(), [moved("kept"), vec![], moved("new")]);
    append(&it.path("kept/deep/lamp.fbx"), "more");
    let changed = vec!["kept/deep/lamp.fbx".to_owned()];
    assert_eq!(it.told(), [vec![], changed, vec![]]);
    fs::rename(it.path("kept"), it.beside("away")).unwrap();
    assert_eq!(it.told(), [vec![], vec![], moved("kept")]);
    append(&it.beside("away/deep/lamp.fbx"), "more");
    assert_eq!(it.told(), nothing());
    fs::remove_dir_all(it.path("old")).unwrap();
    let removed = vec!["old/table.fbx".to_owned()];
    assert_eq!(it.told(), [vec![], vec![], removed]);
}

#[test]
fn an_opened_folder_that_is_moved_is_told() {
    let mut it = watching(&["chair.fbx"]);
    fs::rename(&it.root, it.beside("elsewhere")).unwrap();
    let told = it.settle();
    assert!(told.gone);
    assert_eq!(it.names(&told.removed), ["chair.fbx"]);
}

#[test]
fn a_file_of_the_root_that_changes_is_seen_from_below() {
    let mut it = watching(&["seats/chair.fbx", "lamps/lamp.fbx", "kassets.toml"]);
    let file = it.path(FILE);
    let lamps = it.path("lamps");
    // From the root, its own file is told in the same way.
    write(&file, "# mine");
    assert!(it.settle().rules);

    it.root = it.path("seats");
    let folder = Folder::open(&it.root).unwrap();
    let never = AtomicBool::new(false);
    it.tree = Tree::start(folder, Settings::default(), it.clock, &never).unwrap();
    assert!(it.tell(Duration::ZERO).unwrap().began);
    let rules = || Changes {
        rules: true,
        ..Changes::default()
    };
    write(&file, "# again");
    it.read(Duration::ZERO);
    assert_eq!(it.tell(QUIET / 2), None);
    assert_eq!(it.tell(QUIET / 2), Some(rules()));
    // As Kassets writes it.
    write(&file.with_extension("new"), "# more");
    fs::rename(file.with_extension("new"), &file).unwrap();
    assert_eq!(it.settle(), rules());

    // Nothing else is told of the folders around.
    write(&lamps.join("other.fbx"), "model");
    write(&file.with_file_name("loose.fbx"), "model");
    write(&lamps.join(FILE), "");
    assert_eq!(it.settle(), Changes::default());

    // It goes, and comes back.
    fs::remove_file(&file).unwrap();
    assert_eq!(it.settle(), rules());
    write(&file, "# back");
    assert_eq!(it.settle(), rules());
    // One of its own.
    write(&it.path(FILE), "");
    assert_eq!(it.settle(), rules());
}

#[test]
fn what_the_listing_does_not_see_is_not_told() {
    let mut it = watching(&[".git/a.png", "a/b/c/seen.fbx"]);
    write(&it.beside("outside.fbx"), "model");
    // Hidden, too deep, not a kind that is told, and a link that leaves.
    write(&it.path(".git/b.png"), "picture");
    write(&it.path(".new/c.fbx"), "model");
    write(&it.path("a/b/c/d/deep.fbx"), "model");
    write(&it.path("notes.txt"), "text");
    symlink(it.beside("outside.fbx"), it.path("away.fbx")).unwrap();
    symlink(it.path("a"), it.path("linked.fbx")).unwrap();
    assert_eq!(it.told(), nothing());
    // A folder behind a link is not watched.
    fs::create_dir(it.beside("library")).unwrap();
    symlink(it.beside("library"), it.path("library")).unwrap();
    assert_eq!(it.told(), nothing());
    write(&it.beside("library/e.fbx"), "model");
    assert_eq!(it.told(), nothing());
    // What is made and removed before it is quiet.
    write(&it.path("passing.fbx"), "model");
    it.read(Duration::ZERO);
    fs::remove_file(it.path("passing.fbx")).unwrap();
    assert_eq!(it.told(), nothing());
    // And the listing agrees.
    let folder = Folder::open(&it.root)
        .unwrap()
        .searching_at_most(100_000, 3);
    assert_eq!(folder.models().files, [it.path("a/b/c/seen.fbx")]);
}

#[test]
fn a_folder_that_cannot_be_watched_says_so() {
    let limit = Settings {
        most_watches: 1,
        ..Settings::default()
    };
    let mut it = Watching::with(&["chair.fbx", "a/lamp.fbx"], limit);
    let first = it.tell(Duration::ZERO).unwrap();
    assert_eq!(first.unwatched, Some(Unwatched::Limit));
    // Once: not for the next folder. What is watched is still told.
    write(&it.path("b/table.fbx"), "model");
    write(&it.path("sofa.fbx"), "model");
    assert_eq!(it.told(), [vec!["sofa.fbx".to_owned()], vec![], vec![]]);
    let folder = Folder::open(&it.root).unwrap();
    assert_eq!(folder.models().files.len(), 4);

    let table = b"1 0 8:1 / / rw - ext4 /dev/a rw\n\
                  2 1 0:5 / /mnt/a\\040share rw shared:1 - nfs4 host:/x rw\n";
    let mounts = Mounts::read(table);
    assert!(mounts.is_network(Path::new("/mnt/a share/models")));
    assert!(!mounts.is_network(Path::new("/mnt/a")));
    let network = Settings {
        mounts: Mounts::read(b"1 0 0:5 / / rw - cifs //host/x rw\n"),
        ..Settings::default()
    };
    let mut it = Watching::with(&["a/lamp.fbx"], network);
    let first = it.tell(Duration::ZERO).unwrap();
    assert_eq!(first.unwatched, Some(Unwatched::Network));
    write(&it.path("chair.fbx"), "model");
    assert_eq!(it.settle(), Changes::default());

    // What the system answers at its limit (ENOSPC).
    let full = io::Error::from_raw_os_error(rustix::io::Errno::NOSPC.raw_os_error());
    assert_eq!(why(&full), Some(Unwatched::Limit));
}

#[test]
fn a_queue_that_overflows_says_list_again() {
    let mut it = watching(&["chair.fbx"]);
    let most = fs::read_to_string("/proc/sys/fs/inotify/max_queued_events").unwrap();
    let most: usize = most.trim().parse().unwrap();
    for n in 0..=most {
        File::create(it.path(&format!("{n}.txt"))).unwrap();
    }
    // Both lost with the rest.
    write(&it.path("new/lamp.fbx"), "model");
    let told = it.settle();
    assert!(told.list_again);
    assert!(told.added.is_empty() && told.removed.is_empty());
    // The folder made meanwhile is watched.
    append(&it.path("new/lamp.fbx"), "more");
    assert_eq!(it.told(), [vec![], vec!["new/lamp.fbx".to_owned()], vec![]]);
}

#[test]
fn what_is_not_taken_yet_is_added_up() {
    let path = |name: &str| BTreeSet::from([PathBuf::from(name)]);
    let mut changes = Changes {
        added: path("new"),
        removed: path("back"),
        ..Changes::default()
    };
    changes.then(Changes {
        added: path("back"),
        changed: path("new"),
        ..Changes::default()
    });
    assert_eq!(
        (&changes.added, &changes.changed),
        (&path("new"), &path("back"))
    );
    assert!(changes.removed.is_empty());
    changes.then(Changes {
        removed: path("new"),
        ..Changes::default()
    });
    assert!(changes.added.is_empty() && changes.removed.is_empty());
}

/// The thread, with the real clock: it waits for the wake, however long that takes.
#[test]
fn the_thread_wakes_once_it_is_quiet() {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let (woken, wakes) = mpsc::channel();
    let watcher = Watcher::new(&folder, move || woken.send(()).unwrap()).unwrap();
    wakes.recv_timeout(NEVER).unwrap();
    assert!(watcher.take().unwrap().began);
    write(&folder.root().join("chair.fbx"), "model");
    wakes.recv_timeout(NEVER).unwrap();
    let told = watcher.take().unwrap();
    assert_eq!(
        told.added,
        BTreeSet::from([folder.root().join("chair.fbx")])
    );
    assert_eq!(watcher.take(), None);
}

#[test]
fn dropping_it_ends_its_thread() {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let (woken, wakes) = mpsc::channel();
    // The thread owns what wakes: the channel closes when it ends.
    let watcher = Watcher::new(&folder, move || woken.send(()).unwrap()).unwrap();
    wakes.recv_timeout(NEVER).unwrap();
    drop(watcher);
    assert_eq!(
        wakes.recv_timeout(NEVER),
        Err(RecvTimeoutError::Disconnected)
    );
}
