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
fn a_script_is_told_as_a_model_is() {
    let mut it = watching(&["chair.kasset"]);
    write(&it.path(".chair.kasset.swp"), "second");
    fs::rename(it.path(".chair.kasset.swp"), it.path("chair.kasset")).unwrap();
    write(&it.path("caster.luau"), "first");
    let [added, changed] = ["caster.luau", "chair.kasset"].map(|name| vec![name.to_owned()]);
    assert_eq!(it.told(), [added, changed, vec![]]);
}

#[test]
fn a_file_of_places_is_told_and_no_other_toml() {
    let mut it = watching(&["yard.kasset", "yard.placed.toml", "Cargo.toml"]);
    write(&it.path("yard.placed.toml"), "second");
    write(&it.path("Cargo.toml"), "second");
    assert_eq!(
        it.told(),
        [vec![], vec!["yard.placed.toml".to_owned()], vec![]]
    );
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

/// Watching a folder of a project that has these files: its root is over the opened folder.
fn below(files: &[&str], opened: &str) -> (Watching, PathBuf) {
    let mut it = Watching::over(files);
    let root = it.root.clone();
    it.root = root.join(opened);
    fs::create_dir_all(&it.root).unwrap();
    let folder = Folder::open(&it.root)
        .unwrap()
        .searching_at_most(100_000, 3);
    let never = AtomicBool::new(false);
    it.tree = Tree::start(folder, Settings::default(), it.clock, &never).unwrap();
    assert!(it.tell(Duration::ZERO).unwrap().began);
    (it, root)
}

/// As Kassets writes a file: beside, then renamed.
fn save(path: &Path, what: &str) {
    let beside = path.with_file_name(".being-written");
    write(&beside, what);
    fs::rename(beside, path).unwrap();
}

fn variants() -> Changes {
    Changes {
        variants: true,
        ..Changes::default()
    }
}

fn views() -> Changes {
    Changes {
        views: true,
        ..Changes::default()
    }
}

#[test]
fn a_variant_written_by_another_is_told() {
    let mut it = watching(&["kassets/variants/blue.toml", "chair.glb"]);
    let folder = it.path("kassets/variants");
    save(&folder.join("blue.toml"), "second");
    assert_eq!(it.settle(), variants());
    append(&folder.join("blue.toml"), "by hand");
    assert_eq!(it.settle(), variants());
    fs::rename(folder.join("blue.toml"), folder.join("teal.toml")).unwrap();
    assert_eq!(it.settle(), variants());
    fs::remove_file(folder.join("teal.toml")).unwrap();
    assert_eq!(it.settle(), variants());

    // What is no variant: another name, a hidden file, a folder inside, another project.
    write(&folder.join("notes.txt"), "text");
    write(&folder.join(".hidden.toml"), "hidden");
    write(&folder.join("old/blue.toml"), "deeper");
    write(&it.path("inner/kassets/variants/red.toml"), "theirs");
    assert_eq!(it.settle(), Changes::default());
    // Made and removed before it is quiet.
    write(&folder.join("passing.toml"), "passing");
    it.read(Duration::ZERO);
    fs::remove_file(folder.join("passing.toml")).unwrap();
    assert_eq!(it.settle(), Changes::default());

    // A picture kept for a variant is told as any picture, and as one of the project.
    write(&it.path("kassets/textures/wool/wool.png"), "picture");
    let told = it.settle();
    assert!(told.textures && !told.variants);
    assert_eq!(it.names(&told.added), ["kassets/textures/wool/wool.png"]);
}

#[test]
fn a_view_written_by_another_is_told() {
    let mut it = watching(&["kassets/views/front.toml"]);
    let folder = it.path("kassets/views");
    save(&folder.join("front.toml"), "second");
    assert_eq!(it.settle(), views());
    write(&folder.join("back.toml"), "new");
    assert_eq!(it.settle(), views());
    fs::remove_file(folder.join("front.toml")).unwrap();
    assert_eq!(it.settle(), views());
    fs::remove_dir_all(folder).unwrap();
    assert_eq!(it.settle(), views());
}

#[test]
fn a_look_written_by_another_is_told() {
    let looks = || Changes {
        looks: true,
        ..Changes::default()
    };
    let mut it = watching(&["kassets/looks/tan.toml"]);
    save(&it.path("kassets/looks/tan.toml"), "second");
    assert_eq!(it.settle(), looks());
    fs::remove_dir_all(it.path("kassets/looks")).unwrap();
    assert_eq!(it.settle(), looks());

    // From a folder of the project too.
    let (mut it, root) = below(&["kassets.toml", "seats/chair.fbx"], "seats");
    write(&root.join("kassets/looks/tan.toml"), "first");
    assert_eq!(it.settle(), looks());
}

#[test]
fn a_reference_written_by_another_is_told() {
    let references = || Changes {
        references: true,
        ..Changes::default()
    };
    let mut it = watching(&["kassets/references/photo.toml", "wool.png"]);
    save(&it.path("kassets/references/photo.toml"), "second");
    assert_eq!(it.settle(), references());
    // Its picture is no texture.
    write(&it.path("kassets/references/photo.png"), "picture");
    assert_eq!(it.settle(), references());
    save(&it.path("kassets/references/photo.png"), "another");
    assert_eq!(it.settle(), references());
    fs::remove_dir_all(it.path("kassets/references")).unwrap();
    assert_eq!(it.settle(), references());

    // From a folder of the project too.
    let (mut it, root) = below(&["kassets.toml", "seats/chair.fbx"], "seats");
    write(&root.join("kassets/references/photo.toml"), "first");
    assert_eq!(it.settle(), references());
}

#[test]
fn the_first_variant_of_a_project_is_told() {
    // At the root, which has nothing of Kassets yet.
    let mut it = watching(&["chair.glb"]);
    write(&it.path("kassets/variants/blue.toml"), "first");
    assert_eq!(it.settle(), variants());
    fs::remove_dir_all(it.path("kassets")).unwrap();
    assert_eq!(it.settle(), variants());

    // Under it: `kassets/` comes after the watch began, a folder at a time.
    let (mut it, root) = below(&["kassets.toml"], "seats");
    for folder in ["kassets", "kassets/variants"] {
        fs::create_dir(root.join(folder)).unwrap();
        assert_eq!(it.settle(), Changes::default());
    }
    save(&root.join("kassets/variants/blue.toml"), "first");
    assert_eq!(it.settle(), variants());
    // And with what it holds already.
    fs::remove_dir_all(root.join("kassets")).unwrap();
    assert_eq!(it.settle(), variants());
    write(&it.beside("kept/variants/red.toml"), "made elsewhere");
    fs::rename(it.beside("kept"), root.join("kassets")).unwrap();
    assert_eq!(it.settle(), variants());
}

#[test]
fn those_of_a_root_above_are_told_alone() {
    let files = [
        "kassets.toml",
        "kassets/variants/blue.toml",
        "kassets/views/front.toml",
        "kassets/looks/tan.toml",
        "kassets/references/photo.toml",
        "kassets/textures/wool/wool.png",
        "lamps/lamp.fbx",
        "seats/chair.fbx",
    ];
    let (mut it, root) = below(&files, "seats");
    // The opened folder, the root, and six folders of Kassets.
    assert_eq!((it.tree.watched.len(), it.tree.kept.len()), (1, 6));
    save(&root.join("kassets/variants/blue.toml"), "second");
    assert_eq!(it.settle(), variants());
    save(&root.join("kassets/views/front.toml"), "second");
    assert_eq!(it.settle(), views());
    let textures = || Changes {
        textures: true,
        ..Changes::default()
    };
    // As Kassets copies them: a hidden folder that gets its name once it is whole.
    write(&root.join("kassets/textures/.copy-a/silk.png"), "picture");
    assert_eq!(it.settle(), Changes::default());
    let copy = root.join("kassets/textures/silk");
    fs::rename(root.join("kassets/textures/.copy-a"), &copy).unwrap();
    assert_eq!(it.settle(), textures());
    fs::remove_dir_all(&copy).unwrap();
    assert_eq!(it.settle(), textures());

    // Nothing else of the root.
    write(&root.join("loose.fbx"), "model");
    write(&root.join("lamps/other.fbx"), "model");
    write(&root.join("lamps/kassets/variants/red.toml"), "theirs");
    write(&root.join("kassets/notes.toml"), "text");
    write(&root.join("kassets/other/more.toml"), "text");
    assert_eq!(it.settle(), Changes::default());

    // A link is not followed.
    write(&it.beside("elsewhere/red.toml"), "outside");
    fs::remove_dir_all(root.join("kassets/variants")).unwrap();
    assert_eq!(it.settle(), variants());
    symlink(it.beside("elsewhere"), root.join("kassets/variants")).unwrap();
    assert_eq!(it.settle(), Changes::default());
    write(&it.beside("elsewhere/green.toml"), "outside");
    assert_eq!(it.settle(), Changes::default());

    // The opened folder gets its own: it is the root from now on.
    write(&it.path("kassets/variants/mine.toml"), "first");
    let told = it.settle();
    assert!(told.rules && told.variants && told.views && told.textures);
    assert!(told.added.is_empty());
}

#[test]
fn a_record_of_an_export_is_told() {
    let exports = || Changes {
        exports: true,
        ..Changes::default()
    };
    let record = "kassets/exports/chair-9d1c.toml";
    let mut it = watching(&[record, "chair.kasset"]);
    save(&it.path(record), "second");
    assert_eq!(it.settle(), exports());
    fs::remove_file(it.path(record)).unwrap();
    assert_eq!(it.settle(), exports());

    // From a folder of the project too, where the folder of the records may come later.
    let (mut it, root) = below(&["kassets.toml", "seats/chair.kasset"], "seats");
    write(&root.join(record), "first");
    let told = it.settle();
    assert!(told.exports && !told.variants, "{told:?}");
    assert!(told.added.is_empty());
    save(&root.join(record), "second");
    assert_eq!(it.settle(), exports());
    // Neither what is beside it, nor the file that is exported there.
    write(&root.join("kassets/exports/notes.txt"), "text");
    write(&root.join("lamps/lamp.glb"), "model");
    assert_eq!(it.settle(), Changes::default());
    fs::remove_dir_all(root.join("kassets")).unwrap();
    assert_eq!(it.settle(), exports());
}

#[test]
fn a_switch_of_branch_is_told_once() {
    let files = [
        "kassets.toml",
        "kassets/variants/blue.toml",
        "kassets/views/front.toml",
        "seats/chair.fbx",
    ];
    let (mut it, root) = below(&files, "seats");
    // Git removes a folder that empties, and makes it again for the other branch.
    fs::remove_dir_all(root.join("kassets")).unwrap();
    it.read(Duration::ZERO);
    assert_eq!(it.tell(QUIET / 2), None);
    for n in 0..300 {
        write(&root.join(format!("kassets/variants/{n}.toml")), "other");
        if n % 100 == 0 {
            it.read(QUIET / 2);
            assert_eq!(it.tell(Duration::ZERO), None);
        }
    }
    write(&root.join("kassets/views/back.toml"), "other");
    write(&root.join("kassets/textures/wool/wool.png"), "picture");
    let told = it.settle();
    let kinds = Changes {
        variants: true,
        views: true,
        textures: true,
        ..Changes::default()
    };
    assert_eq!(told, kinds);
    assert_eq!(it.tell(QUIET), None);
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
        variants: true,
        ..Changes::default()
    });
    changes.then(Changes {
        views: true,
        textures: true,
        ..Changes::default()
    });
    assert!(changes.variants && changes.views && changes.textures);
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
