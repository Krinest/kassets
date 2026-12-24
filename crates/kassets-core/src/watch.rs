//! Tells what changed in the opened folder, once it is quiet. Linux, through inotify.
//!
//! inotify watches one folder at a time: each folder the listing enters is watched. What an event
//! says is not believed, it only marks a path: what is told is the difference between the files
//! known and what the disk holds once [`QUIET`] has passed without a change. So a file written
//! beside and renamed is a change, and one made and removed meanwhile is nothing.
//!
//! The `kassets.toml` of the project counts too. When it is in a folder above, that one is watched
//! alone: not what is under it, and nothing else in it is told.
//!
//! One thread does all of it, and nothing but names, sizes and dates is read.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::mem;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use inotify::{EventMask, Inotify, WatchDescriptor, WatchMask};
use rustix::event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll};

use crate::folder::{Folder, is_hidden, listing_of};
use crate::is_model;
use crate::project::{self, FILE};
use crate::roles::PICTURES;

/// How long without a change, and with sizes that no longer move, before it is told. Longer than
/// the pauses of an export that writes in several times, short enough to seem at once.
pub const QUIET: Duration = Duration::from_millis(500);

/// What changed since the last time it was taken. The paths are those of the models, pictures and
/// `.bin` files, as [`Folder::models`] gives them.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub added: BTreeSet<PathBuf>,
    pub changed: BTreeSet<PathBuf>,
    pub removed: BTreeSet<PathBuf>,
    /// The `kassets.toml` of the project was written, or came, or went away: read the rules again.
    pub rules: bool,
    /// A variant of the project was written, renamed or removed: list them again.
    pub variants: bool,
    /// The same for its views.
    pub views: bool,
    /// The pictures kept in the project for its variants came, changed or went away.
    pub textures: bool,
    /// The watch has begun: what is listed from now on misses no change. Told once.
    pub began: bool,
    /// Some changes were lost: list the folder again.
    pub list_again: bool,
    /// The opened folder itself was moved or deleted. Nothing more will be told.
    pub gone: bool,
    /// Some or all of the folder is not watched, and has to be listed again on request. Told once.
    pub unwatched: Option<Unwatched>,
}

/// Why changes are not all told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unwatched {
    /// The system watches no more folders.
    Limit,
    /// A network disk does not tell what others change on it.
    Network,
    Failed(io::ErrorKind),
}

impl Changes {
    /// Adds what happened after it.
    fn then(&mut self, later: Self) {
        for path in later.added {
            // Gone and back before it was taken.
            if self.removed.remove(&path) {
                self.changed.insert(path);
            } else {
                self.added.insert(path);
            }
        }
        for path in later.changed {
            if !self.added.contains(&path) {
                self.changed.insert(path);
            }
        }
        for path in later.removed {
            self.changed.remove(&path);
            if !self.added.remove(&path) {
                self.removed.insert(path);
            }
        }
        self.rules |= later.rules;
        self.variants |= later.variants;
        self.views |= later.views;
        self.textures |= later.textures;
        self.began |= later.began;
        self.list_again |= later.list_again;
        self.gone |= later.gone;
        self.unwatched = self.unwatched.or(later.unwatched);
    }
}

/// Watches a folder in the background. Dropping it ends its thread, and waits for nothing.
pub struct Watcher {
    shared: Arc<Shared>,
}

struct Shared {
    changes: Mutex<Option<Changes>>,
    closed: AtomicBool,
    /// Written to take the thread out of its wait.
    stop: OwnedFd,
}

impl Shared {
    fn changes(&self) -> MutexGuard<'_, Option<Changes>> {
        // Nothing that can panic is done while it is held.
        self.changes.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Watcher {
    /// Never waits for the disk. `wake` is called in another thread each time there is something
    /// to take: it should do no more than tell the window to call [`Self::take`].
    pub fn new(folder: &Folder, wake: impl Fn() + Send + 'static) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            changes: Mutex::default(),
            closed: AtomicBool::new(false),
            stop: eventfd(0, EventfdFlags::CLOEXEC)?,
        });
        let folder = folder.clone();
        let theirs = shared.clone();
        let thread = thread::Builder::new().name("watch the folder".into());
        thread.spawn(move || watch(folder, &theirs, &wake))?;
        Ok(Self { shared })
    }

    /// What changed since the last call, if anything did. Never waits.
    pub fn take(&self) -> Option<Changes> {
        self.shared.changes().take()
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Relaxed);
        // It cannot fail: the counter is far from full.
        let _ = rustix::io::write(&self.shared.stop, &1_u64.to_ne_bytes());
    }
}

/// The thread.
fn watch(folder: Folder, shared: &Shared, wake: &dyn Fn()) {
    let tell = |changes: Changes| {
        shared.changes().get_or_insert_default().then(changes);
        wake();
    };
    // A table that cannot be read names no network disk.
    let mounts = fs::read("/proc/self/mountinfo").unwrap_or_default();
    let settings = Settings {
        mounts: Mounts::read(&mounts),
        most_watches: usize::MAX,
    };
    let failed = |error: io::Error| Changes {
        unwatched: Some(Unwatched::Failed(error.kind())),
        ..Changes::default()
    };
    let mut tree = match Tree::start(folder, settings, Instant::now(), &shared.closed) {
        Ok(tree) => tree,
        Err(error) => return tell(failed(error)),
    };
    while !shared.closed.load(Ordering::Relaxed) {
        if let Some(changes) = tree.tell(Instant::now()) {
            tell(changes);
        }
        let left = tree
            .due()
            .map(|due| due.saturating_duration_since(Instant::now()));
        let left = left.and_then(|left| Timespec::try_from(left).ok());
        let mut fds = [
            PollFd::from_borrowed_fd(tree.inotify.as_fd(), PollFlags::IN),
            PollFd::new(&shared.stop, PollFlags::IN),
        ];
        match poll(&mut fds, left.as_ref()) {
            Ok(_) | Err(rustix::io::Errno::INTR) => {}
            Err(error) => return tell(failed(error.into())),
        }
        if let Err(error) = tree.read(Instant::now(), &shared.closed) {
            return tell(failed(error));
        }
    }
}

struct Settings {
    mounts: Mounts,
    most_watches: usize,
}

/// Where each kind of file system is mounted.
#[derive(Default)]
struct Mounts(Vec<(PathBuf, bool)>);

impl Mounts {
    /// From the text of `/proc/self/mountinfo`.
    fn read(table: &[u8]) -> Self {
        let mount = |line: &[u8]| {
            let mut fields = line.split(|byte| *byte == b' ');
            let point = unescaped(fields.nth(4)?);
            let kind = fields.skip_while(|field| *field != b"-").nth(1)?;
            let network = matches!(
                kind,
                b"nfs" | b"nfs4" | b"cifs" | b"smb3" | b"smbfs" | b"9p" | b"ceph" | b"afs"
            ) || matches!(
                kind,
                b"fuse.sshfs" | b"fuse.rclone" | b"fuse.glusterfs" | b"fuse.s3fs"
            );
            Some((PathBuf::from(OsString::from_vec(point)), network))
        };
        Self(
            table
                .split(|byte| *byte == b'\n')
                .filter_map(mount)
                .collect(),
        )
    }

    fn is_network(&self, folder: &Path) -> bool {
        let over = self.0.iter().filter(|(point, _)| folder.starts_with(point));
        // The deepest one, and of two at one place the last mounted.
        let mount = over.max_by_key(|(point, _)| point.components().count());
        mount.is_some_and(|(_, network)| *network)
    }
}

/// A space, a tab, a line end and a backslash are written `\040`.
fn unescaped(field: &[u8]) -> Vec<u8> {
    let mut clear = Vec::with_capacity(field.len());
    let mut rest = field;
    while let Some((&byte, after)) = rest.split_first() {
        let code = after.get(..3).filter(|_| byte == b'\\').and_then(|digits| {
            let digits = std::str::from_utf8(digits).ok()?;
            u8::from_str_radix(digits, 8).ok()
        });
        clear.push(code.unwrap_or(byte));
        rest = if code.is_some() { &after[3..] } else { after };
    }
    clear
}

/// What a file is known by.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    size: u64,
    date: Option<SystemTime>,
}

struct Watched {
    path: PathBuf,
    depth: usize,
}

/// The watched folders and what is known of their files. It waits for nothing and has no clock:
/// the time is given to it.
struct Tree {
    folder: Folder,
    settings: Settings,
    inotify: Inotify,
    watched: HashMap<WatchDescriptor, Watched>,
    descriptors: BTreeMap<PathBuf, WatchDescriptor>,
    /// The root of the project, when it is above the opened folder.
    above: Option<(PathBuf, WatchDescriptor)>,
    /// The files as they were last told.
    known: BTreeMap<PathBuf, Stamp>,
    /// Those that something happened to, and what they were then.
    marked: BTreeMap<PathBuf, Option<Stamp>>,
    /// When the last change was seen.
    last: Instant,
    /// What waits for no quiet.
    now: Changes,
    list_again: bool,
    /// Something happened to the `kassets.toml` of the project.
    are_rules_due: bool,
    said_unwatched: bool,
}

impl Tree {
    fn start(
        folder: Folder,
        settings: Settings,
        now: Instant,
        closed: &AtomicBool,
    ) -> io::Result<Self> {
        let mut tree = Self {
            folder,
            settings,
            inotify: Inotify::init()?,
            watched: HashMap::new(),
            descriptors: BTreeMap::new(),
            above: None,
            known: BTreeMap::new(),
            marked: BTreeMap::new(),
            last: now,
            now: Changes::default(),
            list_again: false,
            are_rules_due: false,
            said_unwatched: false,
        };
        tree.watch_project();
        tree.scan_all(closed);
        tree.now.began = true;
        Ok(tree)
    }

    /// Takes in every event that is there.
    fn read(&mut self, now: Instant, closed: &AtomicBool) -> io::Result<()> {
        let mut buffer = [0; 4096];
        while !closed.load(Ordering::Relaxed) {
            let events = match self.inotify.read_events(&mut buffer) {
                Ok(events) => events,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) => return Err(error),
            };
            let events: Vec<_> = events
                .map(|event| (event.wd, event.mask, event.name.map(ToOwned::to_owned)))
                .collect();
            for (descriptor, mask, name) in events {
                self.take_in(&descriptor, mask, name, now, closed);
            }
        }
        Ok(())
    }

    fn take_in(
        &mut self,
        descriptor: &WatchDescriptor,
        mask: EventMask,
        name: Option<OsString>,
        now: Instant,
        closed: &AtomicBool,
    ) {
        if mask.contains(EventMask::Q_OVERFLOW) {
            // Folders may have been made meanwhile: all is looked at again.
            self.forget_all();
            self.scan_all(closed);
            self.list_again = true;
            self.last = now;
            return;
        }
        let is_rules = name.as_deref() == Some(OsStr::new(FILE));
        if self.above.as_ref().is_some_and(|(_, d)| d == descriptor) {
            if is_rules {
                self.are_rules_due = true;
                self.last = now;
            }
            return;
        }
        // None for a folder that is no longer watched.
        let Some(watched) = self.watched.get(descriptor) else {
            return;
        };
        let (depth, is_root) = (watched.depth, watched.path == self.folder.root());
        let self_gone = EventMask::DELETE_SELF | EventMask::MOVE_SELF | EventMask::UNMOUNT;
        if is_root && mask.intersects(self_gone | EventMask::IGNORED) {
            self.gone();
            return;
        }
        if mask.contains(EventMask::IGNORED) {
            let path = watched.path.clone();
            self.forget(&path);
            self.last = now;
            return;
        }
        let Some(name) = name else {
            return;
        };
        let path = watched.path.join(&name);
        let came = mask.intersects(EventMask::CREATE | EventMask::MOVED_TO);
        let left = mask.intersects(EventMask::DELETE | EventMask::MOVED_FROM);
        if mask.contains(EventMask::ISDIR) {
            if is_hidden(&name) {
                return;
            }
            if left {
                self.forget(&path);
            }
            if came && depth < self.folder.search_limits().1 {
                // What it already holds was made before it was watched.
                self.scan(path, depth + 1, true, closed);
            }
        } else if is_told(&path) {
            self.mark(path);
        } else if is_root && is_rules {
            self.are_rules_due = true;
        } else {
            // A file that is never told does not delay the others.
            return;
        }
        self.last = now;
    }

    fn mark(&mut self, path: PathBuf) {
        let stamp = self.stamp(&path);
        self.marked.insert(path, stamp);
    }

    /// The file as the listing sees it, if it does.
    fn stamp(&self, path: &Path) -> Option<Stamp> {
        let mut found = fs::symlink_metadata(path).ok()?;
        if found.is_symlink() {
            if self.folder.leaves_out(path) {
                return None;
            }
            // A broken link stays one: a model with an error.
            found = fs::metadata(path).unwrap_or(found);
        }
        (!found.is_dir()).then(|| Stamp {
            size: found.len(),
            date: found.modified().ok(),
        })
    }

    /// Watches the root of the project when it is above the opened folder. The one before is still
    /// watched when no other one took its place: its file may come back.
    fn watch_project(&mut self) {
        let root = project::root_of(&self.folder);
        let is_watched = self.above.as_ref().is_some_and(|(path, _)| path == root);
        if root == self.folder.root() || is_watched {
            return;
        }
        let mask = WatchMask::CREATE
            | WatchMask::CLOSE_WRITE
            | WatchMask::DELETE
            | WatchMask::MOVED_FROM
            | WatchMask::MOVED_TO
            | WatchMask::ONLYDIR
            | WatchMask::DONT_FOLLOW;
        // Without it the models are told all the same, and the file is read before any change.
        let added = self.inotify.watches().add(root, mask).ok();
        let above = added.map(|descriptor| (root.to_owned(), descriptor));
        if let Some((_, before)) = mem::replace(&mut self.above, above) {
            let _ = self.inotify.watches().remove(before);
        }
    }

    fn scan_all(&mut self, closed: &AtomicBool) {
        let root = self.folder.root().to_owned();
        self.scan(root, 0, false, closed);
        if self.watched.is_empty() && fs::metadata(self.folder.root()).is_err() {
            self.gone();
        }
    }

    /// Watches a folder and those under it, the nearest first, as the listing walks them. Their
    /// files are marked, or else known already.
    fn scan(&mut self, from: PathBuf, depth: usize, mark: bool, closed: &AtomicBool) {
        let (most_entries, deepest) = self.folder.search_limits();
        let mut left = most_entries;
        let mut next = VecDeque::from([(from, depth)]);
        while let Some((path, depth)) = next.pop_front() {
            if closed.load(Ordering::Relaxed) {
                return;
            }
            if self.settings.mounts.is_network(&path) {
                self.say(Unwatched::Network);
                continue;
            }
            if self.watched.len() >= self.settings.most_watches {
                self.say(Unwatched::Limit);
                return;
            }
            // Watched before it is listed: nothing falls between the two.
            if let Err(error) = self.add(&path, depth) {
                match why(&error) {
                    Some(Unwatched::Limit) => return self.say(Unwatched::Limit),
                    Some(why) => self.say(why),
                    None => {}
                }
                continue;
            }
            let listing = listing_of(&path, most_entries);
            let seen = listing.files.len() + listing.folders.len();
            if listing.too_many || seen > left {
                return;
            }
            left -= seen;
            for file in listing.files.into_iter().filter(|file| is_told(file)) {
                if mark {
                    self.mark(file);
                } else if let Some(stamp) = self.stamp(&file) {
                    self.known.insert(file, stamp);
                }
            }
            if depth < deepest {
                let folders = listing.folders.into_iter();
                next.extend(folders.map(|folder| (folder, depth + 1)));
            }
        }
    }

    fn add(&mut self, path: &Path, depth: usize) -> io::Result<()> {
        let mut mask = WatchMask::CREATE
            | WatchMask::DELETE
            | WatchMask::MODIFY
            | WatchMask::MOVED_FROM
            | WatchMask::MOVED_TO
            | WatchMask::ONLYDIR
            | WatchMask::DONT_FOLLOW;
        if path == self.folder.root() {
            mask |= WatchMask::DELETE_SELF | WatchMask::MOVE_SELF;
        }
        let descriptor = self.inotify.watches().add(path, mask)?;
        let path = path.to_owned();
        let watched = Watched {
            path: path.clone(),
            depth,
        };
        // The system knows a folder by itself, not by its path: it may have been moved here.
        if let Some(before) = self.watched.insert(descriptor.clone(), watched)
            && before.path != path
        {
            self.descriptors.remove(&before.path);
        }
        self.descriptors.insert(path, descriptor);
        Ok(())
    }

    /// Stops watching a folder that left, and those under it. Their files are looked at again.
    fn forget(&mut self, folder: &Path) {
        // Paths are ordered by their parts: what is under a folder follows it.
        let under: Vec<_> = self
            .descriptors
            .range(folder.to_owned()..)
            .take_while(|(path, _)| path.starts_with(folder))
            .map(|(path, _)| path.clone())
            .collect();
        for path in under {
            if let Some(descriptor) = self.descriptors.remove(&path) {
                self.watched.remove(&descriptor);
                // Already done by the system when the folder was deleted.
                let _ = self.inotify.watches().remove(descriptor);
            }
        }
        let files: Vec<_> = self
            .known
            .range(folder.to_owned()..)
            .take_while(|(path, _)| path.starts_with(folder))
            .map(|(path, _)| path.clone())
            .collect();
        for file in files {
            self.mark(file);
        }
    }

    fn forget_all(&mut self) {
        for (descriptor, _) in self.watched.drain() {
            let _ = self.inotify.watches().remove(descriptor);
        }
        self.descriptors.clear();
        self.known.clear();
        self.marked.clear();
    }

    fn gone(&mut self) {
        self.now.gone = true;
        self.now
            .removed
            .extend(mem::take(&mut self.known).into_keys());
        self.forget_all();
        if let Some((_, above)) = self.above.take() {
            let _ = self.inotify.watches().remove(above);
        }
        self.list_again = false;
        self.are_rules_due = false;
    }

    fn say(&mut self, why: Unwatched) {
        if !mem::replace(&mut self.said_unwatched, true) {
            self.now.unwatched = Some(why);
        }
    }

    /// When [`Self::tell`] has something to say, if no event comes before.
    fn due(&self) -> Option<Instant> {
        if self.now != Changes::default() {
            return Some(self.last);
        }
        let is_due = self.list_again || self.are_rules_due || !self.marked.is_empty();
        is_due.then(|| self.last + QUIET)
    }

    /// What is to be told at this time.
    fn tell(&mut self, now: Instant) -> Option<Changes> {
        let mut changes = mem::take(&mut self.now);
        if now.saturating_duration_since(self.last) >= QUIET && self.is_still(now) {
            changes.list_again |= mem::take(&mut self.list_again);
            if mem::take(&mut self.are_rules_due) {
                changes.rules = true;
                // The project may be another one now.
                self.watch_project();
            }
            for (path, _) in mem::take(&mut self.marked) {
                match (self.stamp(&path), self.known.contains_key(&path)) {
                    (Some(stamp), known) => {
                        self.known.insert(path.clone(), stamp);
                        if known {
                            changes.changed.insert(path);
                        } else {
                            changes.added.insert(path);
                        }
                    }
                    (None, true) => {
                        self.known.remove(&path);
                        changes.removed.insert(path);
                    }
                    (None, false) => {}
                }
            }
        }
        (changes != Changes::default()).then_some(changes)
    }

    /// Whether no marked file moved since it was last looked at. One that did starts the wait
    /// again: not every write is an event, on a mapped file for one.
    fn is_still(&mut self, now: Instant) -> bool {
        let moved: Vec<_> = self
            .marked
            .iter()
            .filter_map(|(path, before)| {
                let stamp = self.stamp(path);
                (stamp != *before).then(|| (path.clone(), stamp))
            })
            .collect();
        let still = moved.is_empty();
        if !still {
            self.last = now;
            self.marked.extend(moved);
        }
        still
    }
}

/// A model, or a file a model may use.
fn is_told(path: &Path) -> bool {
    let kind = |extension: &str| {
        let is = |wanted: &&str| extension.eq_ignore_ascii_case(wanted);
        is(&"bin") || PICTURES.iter().any(is)
    };
    is_model(path) || path.extension().and_then(|e| e.to_str()).is_some_and(kind)
}

/// Why a folder is not watched. None when the listing cannot read it either, or it is no longer
/// there.
fn why(error: &io::Error) -> Option<Unwatched> {
    use io::ErrorKind::{NotADirectory, NotFound, PermissionDenied};
    // The limit of inotify is said as a full disk.
    match error.kind() {
        NotFound | NotADirectory | PermissionDenied => None,
        io::ErrorKind::StorageFull => Some(Unwatched::Limit),
        other => Some(Unwatched::Failed(other)),
    }
}

#[cfg(test)]
mod tests;
