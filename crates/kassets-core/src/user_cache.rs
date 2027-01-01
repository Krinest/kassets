//! What Kassets keeps in the cache folder of the user for a kind of work, beside the thumbnails: a folder for
//! each version of its entries, and a file for each entry, named after its key. There is no list of them.
//!
//! An entry may go at any time, deleted by the user or by another command that needs room: what is not
//! found is made again. What is found may be damaged, or made by someone else: an entry whose bytes are not
//! whole, or whose key is not the one asked for, is not there. Only its bytes are given: what they say is
//! checked by whoever reads them.

use std::ffi::OsStr;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rustix::fs::OFlags;
use sha2::{Digest, Sha256};

use crate::trust::flags;

const MAGIC: &[u8] = b"kassets entry\n";
/// What was used this recently is the work of now, which no new entry takes the place of: a command, and the one
/// after it. What was made before, even the same day, makes room.
const RECENT: Duration = Duration::from_secs(10 * 60);
/// An entry is marked as used at most this often, so that reading writes almost nothing: well within [`RECENT`],
/// so that what a command takes is still the work of now for the next one.
const MARKED: Duration = Duration::from_secs(5 * 60);
/// What is being written is left that long: a command may be slow, or stopped. A date further to come is a mistake.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// What other commands wrote is counted at least each time this many entries were written.
const COUNTED_EVERY: u32 = 256;

/// Where the entries of one kind are kept, and how much of them.
pub struct Store {
    /// Holds a folder for each version of the entries.
    folder: PathBuf,
    version: u32,
    /// The bytes of all the versions together.
    limit: u64,
    /// The bytes of one entry: none that is larger is written or read.
    largest: u64,
    /// The entries of all the versions together.
    most: u64,
    clock: Box<dyn Fn() -> SystemTime + Send + Sync>,
    /// None until the entries are counted.
    held: Mutex<Option<Held>>,
}

struct Held {
    bytes: u64,
    entries: u64,
    written: u32,
    /// The entries that found no room since they were counted, and the bytes of the first one.
    refused: u32,
    too_large: u64,
}

impl Store {
    /// The folder of a kind, in the cache folder of the user, from `XDG_CACHE_HOME` and `HOME`.
    pub fn folder(cache_home: Option<&OsStr>, home: Option<&OsStr>, kind: &str) -> Option<PathBuf> {
        Some(crate::user_folder(cache_home, home, ".cache")?.join(kind))
    }

    /// Keeps entries of this `version` in `folder`, which is made when there is something to keep: at most
    /// `limit` bytes for all of them, and `largest` for one.
    pub fn new(
        folder: PathBuf,
        version: u32,
        (limit, largest): (u64, u64),
        clock: impl Fn() -> SystemTime + Send + Sync + 'static,
    ) -> Self {
        Self {
            folder,
            version,
            limit,
            largest: largest.min(limit),
            most: u64::MAX,
            clock: Box::new(clock),
            held: Mutex::new(None),
        }
    }

    /// The same, with `most` entries at most: so many files in one folder are counted in a moment.
    pub fn at_most(self, most: u64) -> Self {
        Self { most, ..self }
    }

    /// The name of an entry says nothing of its key, which may be a path of the user.
    fn file(&self, key: &[u8]) -> PathBuf {
        let hash = Sha256::digest(key);
        let name: String = hash[..16]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        self.folder.join(self.version.to_string()).join(name)
    }

    /// The bytes kept under this key, if they are whole and `room` holds the bytes of their file, which are
    /// all that is read. Their entry is then the last used. One of another user is not there: it could be
    /// made to be taken.
    pub fn find(&self, key: &[u8], room: impl FnOnce(u64) -> bool) -> Option<Vec<u8>> {
        let path = self.file(key);
        // What is checked is what was opened: a link, or a pipe, does not make it wait.
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(flags(OFlags::NOFOLLOW | OFlags::NONBLOCK))
            .open(&path)
            .ok()?;
        let about = file.metadata().ok()?;
        let is_ours = about.uid() == rustix::process::geteuid().as_raw();
        // Anything else could keep who reads it waiting, or take all the memory.
        if !about.is_file() || about.len() > self.largest || !is_ours || !room(about.len()) {
            return None;
        }
        let mut bytes = Vec::with_capacity(about.len() as usize);
        (&file).take(about.len()).read_to_end(&mut bytes).ok()?;
        // Without a copy: an entry may be most of what may be read at once.
        let at = bytes.len() - kept_in(&bytes, key)?.len();
        bytes.drain(..at);
        let now = (self.clock)();
        let used = about.modified().unwrap_or(UNIX_EPOCH);
        if now.duration_since(used).is_ok_and(|since| since > MARKED) {
            // Without it, the entry only goes sooner.
            let _ = file.set_modified(now);
        }
        Some(bytes)
    }

    /// Keeps these bytes under this key, in the place of what was kept there. Whether they are kept: a disk
    /// that is full or cannot be written, or bytes past the limits, are no reason to stop.
    pub fn keep(&self, key: &[u8], bytes: &[u8]) -> bool {
        let Some(heading) = heading(key, bytes) else {
            return false;
        };
        // Written one after the other, never together: an entry may be most of what may be made at once.
        let whole = [&heading[..], key, bytes];
        let size = whole.iter().map(|it| it.len() as u64).sum::<u64>();
        if size > self.largest {
            return false;
        }
        let file = self.file(key);
        let replaced = fs::symlink_metadata(&file).ok().filter(|it| it.is_file());
        if replaced.is_none() && self.is_full(size) {
            return false;
        }
        // First: a folder that cannot be written is not counted for nothing.
        let Ok(beside) = self.beside(&file, &whole) else {
            return false;
        };
        let kept =
            self.make_room(size, replaced.map(|it| it.len())) && fs::rename(&beside, &file).is_ok();
        if !kept {
            let _ = fs::remove_file(&beside);
        }
        kept
    }

    /// Writes these bytes, one after the other, beside the entry, under a name that no other thread nor command
    /// takes.
    fn beside(&self, file: &Path, whole: &[&[u8]]) -> io::Result<PathBuf> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let folder = file.parent().expect("it is in the one of its version");
        // What is in there says what the user has.
        let mut private = DirBuilder::new();
        private.recursive(true).mode(0o700).create(folder)?;
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        let beside = folder.join(format!(".{}-{next}", std::process::id()));
        let written = (|| {
            let mut new = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&beside)?;
            for bytes in whole {
                new.write_all(bytes)?;
            }
            // It is not forced to the disk: an entry that is cut is seen when it is read.
            new.set_modified((self.clock)())
        })();
        match written {
            Ok(()) => Ok(beside),
            Err(error) => {
                let _ = fs::remove_file(&beside);
                Err(error)
            }
        }
    }

    /// Whether there was no room for one of so many bytes when they were last counted, as all of them were used in the
    /// last minutes: it is then neither written nor are they counted again for it, but once in a while.
    fn is_full(&self, size: u64) -> bool {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(held) = held
            .as_mut()
            .filter(|held| held.refused > 0 && size >= held.too_large)
        else {
            return false;
        };
        held.refused += 1;
        held.refused <= COUNTED_EVERY
    }

    /// Whether an entry of so many bytes more stays within the limits, once the oldest used have gone. It
    /// may take the place of one of `replaced` bytes, which then goes.
    fn make_room(&self, size: u64, replaced: Option<u64>) -> bool {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let (gone, one) = replaced.map_or((0, 0), |bytes| (bytes, 1));
        let is_within = |held: &Held| {
            held.bytes.saturating_sub(gone) + size <= self.limit
                && held.entries.saturating_sub(one) < self.most
        };
        let counted = held
            .as_ref()
            .is_some_and(|held| is_within(held) && held.written < COUNTED_EVERY);
        if !counted {
            let (bytes, entries) = self.clean(size);
            *held = Some(Held {
                bytes,
                entries,
                written: 0,
                refused: 0,
                too_large: 0,
            });
        }
        let Some(held) = held.as_mut() else {
            return false;
        };
        if !is_within(held) {
            (held.refused, held.too_large) = (1, size);
            return false;
        }
        held.bytes = held.bytes.saturating_sub(gone) + size;
        held.entries = held.entries.saturating_sub(one) + 1;
        held.written += 1;
        true
    }

    /// Counts the entries of all the versions, and removes the oldest used when there is no room for one
    /// of `size` bytes. Then a tenth of the limits is freed at once, so that it is not done for each
    /// entry. The bytes and the entries that are left.
    fn clean(&self, size: u64) -> (u64, u64) {
        let now = (self.clock)();
        let mut files = Vec::new();
        let mut held = 0;
        let versions = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        for version in versions {
            let is_version = version
                .file_name()
                .to_str()
                .is_some_and(|name| name.parse::<u32>().is_ok());
            if !is_version || !version.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let entries = fs::read_dir(version.path()).into_iter().flatten().flatten();
            for entry in entries {
                let Ok(about) = entry.metadata() else {
                    continue;
                };
                if !about.is_file() {
                    continue;
                }
                let used = about.modified().unwrap_or(UNIX_EPOCH);
                // Being written, or left by a command that was stopped.
                if entry.file_name().as_bytes().starts_with(b".") {
                    if now.duration_since(used).is_ok_and(|since| since > DAY) {
                        let _ = fs::remove_file(entry.path());
                    }
                    continue;
                }
                held += about.len();
                // A date to come is a mistake, and would keep the entry for ever.
                let used = if used <= now + DAY { used } else { UNIX_EPOCH };
                files.push((used, about.len(), entry.path()));
            }
        }
        let mut entries = files.len() as u64;
        if held + size > self.limit || entries >= self.most {
            files.sort();
            let wanted = self.limit - self.limit / 10;
            let most = self.most - self.most / 10;
            for (used, bytes, file) in files {
                // The work of now, which a new entry is not worth. It is not kept.
                let is_recent = now.duration_since(used).is_ok_and(|since| since < RECENT);
                if held + size <= wanted && entries < most || is_recent {
                    break;
                }
                if fs::remove_file(file).is_ok() {
                    held -= bytes;
                    entries -= 1;
                }
            }
        }
        (held, entries)
    }
}

/// What an entry begins with: what tells it, the number that says it is whole, then the length of the key,
/// which the key and what is kept follow. None for a key that is too long to be said.
fn heading(key: &[u8], bytes: &[u8]) -> Option<Vec<u8>> {
    let length = u32::try_from(key.len()).ok()?.to_le_bytes();
    let sum = Sha256::new()
        .chain_update(length)
        .chain_update(key)
        .chain_update(bytes)
        .finalize();
    Some([MAGIC, &sum[..], &length[..]].concat())
}

/// What is kept in the bytes of an entry, if they are whole and of this key.
fn kept_in<'a>(bytes: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    let bytes = bytes.strip_prefix(MAGIC)?;
    let (sum, rest) = bytes.split_first_chunk::<32>()?;
    if Sha256::digest(rest)[..] != sum[..] {
        return None;
    }
    let (length, rest) = rest.split_first_chunk::<4>()?;
    let (kept_key, kept) = rest.split_at_checked(u32::from_le_bytes(*length) as usize)?;
    (kept_key == key).then_some(kept)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    /// The bytes of the entries on the disk.
    fn held(folder: &Path) -> u64 {
        let versions = fs::read_dir(folder).into_iter().flatten().flatten();
        let entries =
            versions.flat_map(|it| fs::read_dir(it.path()).into_iter().flatten().flatten());
        entries.map(|it| it.metadata().unwrap().len()).sum()
    }

    #[test]
    fn the_cache_holds_within_its_bytes() {
        let folder = tempfile::tempdir().unwrap();
        let days = Arc::new(AtomicU64::new(0));
        let clock = {
            let days = Arc::clone(&days);
            move || {
                UNIX_EPOCH
                    + Duration::from_secs(1 << 30)
                    + DAY * days.load(Ordering::Relaxed) as u32
            }
        };
        let store = Store::new(folder.path().join("kind"), 1, (10_000, 2_000), clock);
        let key = |at: usize| format!("entry {at}").into_bytes();
        let bytes = vec![7; 900];
        for at in 0..30 {
            // Two days later each time: the first one is found on the way, and is the last used.
            days.fetch_add(2, Ordering::Relaxed);
            assert!(store.keep(&key(at), &bytes), "{at}");
            assert!(held(&store.folder) <= 10_000, "{at}");
            assert_eq!(
                store.find(&key(0), |_| true).as_deref(),
                Some(&bytes[..]),
                "{at}"
            );
        }
        assert_eq!(store.find(&key(29), |_| true).as_deref(), Some(&bytes[..]));
        assert!(store.find(&key(1), |_| true).is_none());
        // Past what one may take, nothing is written.
        assert!(!store.keep(&key(30), &[7; 2_000]));
        assert!(store.find(&key(30), |_| true).is_none());
        // Another store of the same folder counts what the first one left.
        let again = Store::new(store.folder.clone(), 1, (5_000, 2_000), SystemTime::now);
        assert!(again.keep(&key(31), &bytes));
        assert!(held(&store.folder) <= 5_000);
        assert_eq!(again.find(&key(31), |_| true).as_deref(), Some(&bytes[..]));
    }

    /// A clock that goes on by days when it is told to.
    fn by_days() -> (
        Arc<AtomicU64>,
        impl Fn() -> SystemTime + Send + Sync + 'static,
    ) {
        let days = Arc::new(AtomicU64::new(0));
        let clock = {
            let days = Arc::clone(&days);
            move || {
                UNIX_EPOCH
                    + Duration::from_secs(1 << 30)
                    + DAY * days.load(Ordering::Relaxed) as u32
            }
        };
        (days, clock)
    }

    /// The entries on the disk.
    fn count(folder: &Path) -> usize {
        let entries = fs::read_dir(folder.join("1"))
            .into_iter()
            .flatten()
            .flatten();
        let names = entries.map(|it| it.file_name());
        names.filter(|it| !it.as_bytes().starts_with(b".")).count()
    }

    #[test]
    fn the_cache_holds_within_its_count() {
        let folder = tempfile::tempdir().unwrap();
        let limits = (1 << 20, 1 << 10);
        let (days, clock) = by_days();
        let store = Store::new(folder.path().join("kind"), 1, limits, clock).at_most(10);
        let key = |at: usize| format!("entry {at}").into_bytes();
        for at in 0..30 {
            days.fetch_add(2, Ordering::Relaxed);
            assert!(store.keep(&key(at), b"moves"), "{at}");
            assert!(count(&store.folder) <= 10, "{at}");
        }
        assert!(store.find(&key(29), |_| true).is_some());
        // What was used in the last minutes is not taken away for a new one.
        for at in 30..50 {
            store.keep(&key(at), b"moves");
        }
        assert!(store.find(&key(29), |_| true).is_some());
        assert!(!store.keep(&key(50), b"moves"));
        assert!(count(&store.folder) <= 10);

        // One that takes the place of another is not one more.
        let two = Store::new(folder.path().join("two"), 1, limits, SystemTime::now).at_most(2);
        assert!(two.keep(&key(0), b"first"));
        for _ in 0..10 {
            assert!(two.keep(&key(1), b"again"));
        }
        assert!(two.find(&key(0), |_| true).is_some(), "the first one stays");
    }

    /// A clock that goes on by minutes when it is told to.
    fn at_minutes(minutes: &Arc<AtomicU64>) -> impl Fn() -> SystemTime + Send + Sync + 'static {
        let minutes = Arc::clone(minutes);
        move || UNIX_EPOCH + Duration::from_secs((1 << 30) + 60 * minutes.load(Ordering::Relaxed))
    }

    #[test]
    fn an_entry_is_marked_as_used_once_in_some_minutes() {
        let folder = tempfile::tempdir().unwrap();
        let minutes = Arc::new(AtomicU64::new(0));
        let store = Store::new(
            folder.path().join("kind"),
            1,
            (10_000, 2_000),
            at_minutes(&minutes),
        );
        assert!(store.keep(b"key", b"moves"));
        let date = || {
            fs::metadata(store.file(b"key"))
                .unwrap()
                .modified()
                .unwrap()
        };
        let written = date();
        minutes.fetch_add(2, Ordering::Relaxed);
        assert!(store.find(b"key", |_| true).is_some());
        assert_eq!(date(), written, "a moment later, nothing is written");
        minutes.fetch_add(6, Ordering::Relaxed);
        assert!(store.find(b"key", |_| true).is_some());
        assert_eq!(date(), (store.clock)());
    }

    #[test]
    fn a_project_of_a_third_of_the_cache_changed_six_times_is_always_kept() {
        let folder = tempfile::tempdir().unwrap();
        let minutes = Arc::new(AtomicU64::new(0));
        // Some 1,065 bytes an entry: 30 of them fit.
        let (limits, bytes) = ((33_000, 2_000), vec![7; 1_000]);
        for change in 0..6 {
            // An afternoon: each change some minutes after the one before, all the same day.
            minutes.fetch_add(20, Ordering::Relaxed);
            let store = Store::new(folder.path().join("kind"), 1, limits, at_minutes(&minutes));
            let key = |part: usize| format!("change {change} part {part}").into_bytes();
            for part in 0..10 {
                assert!(store.keep(&key(part), &bytes), "{change}: {part}");
            }
            for part in 0..10 {
                let found = store.find(&key(part), |_| true);
                assert!(found.is_some(), "{change}: {part}");
            }
            assert!(held(&store.folder) <= limits.0, "{change}");
        }
    }

    #[test]
    fn a_project_larger_than_the_cache_takes_the_same_entries_each_time() {
        let folder = tempfile::tempdir().unwrap();
        let minutes = Arc::new(AtomicU64::new(0));
        let (limits, bytes) = ((33_000, 2_000), vec![7; 1_000]);
        let key = |part: usize| format!("part {part}").into_bytes();
        let mut first = Vec::new();
        for asked in 0..3 {
            // An hour after the one before: nothing of it is of the last minutes.
            minutes.fetch_add(60, Ordering::Relaxed);
            let store = Store::new(folder.path().join("kind"), 1, limits, at_minutes(&minutes));
            // As a build asks for its parts: one that is not found is made and kept.
            let found: Vec<bool> = (0..40)
                .map(|part| {
                    let is_found = store.find(&key(part), |_| true).is_some();
                    if !is_found {
                        store.keep(&key(part), &bytes);
                    }
                    is_found
                })
                .collect();
            match asked {
                0 => assert!(!found.contains(&true)),
                1 => first = found,
                _ => assert_eq!(found, first),
            }
        }
        // What fits, but for the tenth that is freed at once.
        let taken = first.iter().filter(|it| **it).count();
        assert!((27..40).contains(&taken), "{taken}");
    }

    #[test]
    fn an_entry_dated_to_come_goes_first() {
        let folder = tempfile::tempdir().unwrap();
        let (days, clock) = by_days();
        days.store(10, Ordering::Relaxed);
        let store = Store::new(folder.path().join("kind"), 1, (10_000, 2_000), clock).at_most(3);
        let key = |at: usize| format!("entry {at}").into_bytes();
        for at in 0..3 {
            assert!(store.keep(&key(at), b"moves"));
        }
        let later = (store.clock)() + DAY * 100;
        let file = OpenOptions::new().write(true).open(store.file(&key(0)));
        file.unwrap().set_modified(later).unwrap();
        // Another command, which counts them again.
        let (same_day, clock) = by_days();
        same_day.store(10, Ordering::Relaxed);
        let again = Store::new(store.folder.clone(), 1, (10_000, 2_000), clock).at_most(3);
        assert!(again.keep(&key(3), b"moves"));
        assert!(store.find(&key(0), |_| true).is_none());
        for at in 1..4 {
            assert!(store.find(&key(at), |_| true).is_some(), "{at}");
        }
    }
}
