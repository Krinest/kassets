//! What Kassets keeps in the cache folder of the user for a kind of work, beside the thumbnails: a folder for
//! each version of its entries, and a file for each entry, named after its key. There is no list of them.
//!
//! An entry may go at any time, deleted by the user or by another command that needs room: what is not
//! found is made again. What is found may be damaged, or made by someone else: an entry whose bytes are not
//! whole, or whose key is not the one asked for, is not there. Only its bytes are given: what they say is
//! checked by whoever reads them.

use std::ffi::OsStr;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

const MAGIC: &[u8] = b"kassets entry\n";
/// An entry is marked as used at most this often, so that reading writes almost nothing.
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
    clock: Box<dyn Fn() -> SystemTime + Send + Sync>,
    /// None until the entries are counted.
    held: Mutex<Option<Held>>,
}

struct Held {
    bytes: u64,
    written: u32,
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
            clock: Box::new(clock),
            held: Mutex::new(None),
        }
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

    /// The bytes kept under this key, if they are whole. Their entry is then the last used.
    pub fn find(&self, key: &[u8]) -> Option<Vec<u8>> {
        let path = self.file(key);
        let about = fs::symlink_metadata(&path).ok()?;
        // Anything else could keep who opens it waiting, or take all the memory.
        if !about.is_file() || about.len() > self.largest {
            return None;
        }
        let file = File::open(&path).ok()?;
        let mut bytes = Vec::with_capacity(about.len() as usize);
        (&file).take(self.largest).read_to_end(&mut bytes).ok()?;
        let kept = kept_in(&bytes, key)?.to_vec();
        let now = (self.clock)();
        let used = about.modified().unwrap_or(UNIX_EPOCH);
        if now.duration_since(used).is_ok_and(|since| since > DAY) {
            // Without it, the entry only goes sooner.
            let _ = file.set_modified(now);
        }
        Some(kept)
    }

    /// Keeps these bytes under this key, in the place of what was kept there. Whether they are kept: a disk
    /// that is full or cannot be written, or bytes past the limits, are no reason to stop.
    pub fn keep(&self, key: &[u8], bytes: &[u8]) -> bool {
        let Some(whole) = whole(key, bytes) else {
            return false;
        };
        let size = whole.len() as u64;
        if size > self.largest {
            return false;
        }
        let file = self.file(key);
        // First: a folder that cannot be written is not counted for nothing.
        let Ok(beside) = self.beside(&file, &whole) else {
            return false;
        };
        let kept = self.make_room(size) && fs::rename(&beside, &file).is_ok();
        if !kept {
            let _ = fs::remove_file(&beside);
        }
        kept
    }

    /// Writes the bytes beside the entry, under a name that no other thread nor command takes.
    fn beside(&self, file: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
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
            new.write_all(bytes)?;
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

    /// Whether so many bytes more stay within the limit, once the oldest used have gone.
    fn make_room(&self, size: u64) -> bool {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let counted = held
            .as_ref()
            .is_some_and(|held| held.bytes + size <= self.limit && held.written < COUNTED_EVERY);
        if !counted {
            *held = Some(Held {
                bytes: self.clean(size),
                written: 0,
            });
        }
        let Some(held) = held.as_mut() else {
            return false;
        };
        if held.bytes + size > self.limit {
            return false;
        }
        held.bytes += size;
        held.written += 1;
        true
    }

    /// Counts the entries of all the versions, and removes the oldest used when there is no room for `size`
    /// bytes. Then a tenth of the limit is freed at once, so that it is not done for each entry. The bytes
    /// that are left.
    fn clean(&self, size: u64) -> u64 {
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
        if held + size > self.limit {
            files.sort();
            let wanted = self.limit - self.limit / 10;
            for (_, bytes, file) in files {
                if held + size <= wanted {
                    break;
                }
                if fs::remove_file(file).is_ok() {
                    held -= bytes;
                }
            }
        }
        held
    }
}

/// The bytes of an entry: what tells it, the number that says they are whole, the key, then what is kept.
/// None for a key that is too long to be said.
fn whole(key: &[u8], bytes: &[u8]) -> Option<Vec<u8>> {
    let length = u32::try_from(key.len()).ok()?;
    let rest = [&length.to_le_bytes()[..], key, bytes].concat();
    Some([MAGIC, &Sha256::digest(&rest)[..], &rest[..]].concat())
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
            assert_eq!(store.find(&key(0)).as_deref(), Some(&bytes[..]), "{at}");
        }
        assert_eq!(store.find(&key(29)).as_deref(), Some(&bytes[..]));
        assert!(store.find(&key(1)).is_none());
        // Past what one may take, nothing is written.
        assert!(!store.keep(&key(30), &[7; 2_000]));
        assert!(store.find(&key(30)).is_none());
        // Another store of the same folder counts what the first one left.
        let again = Store::new(store.folder.clone(), 1, (5_000, 2_000), SystemTime::now);
        assert!(again.keep(&key(31), &bytes));
        assert!(held(&store.folder) <= 5_000);
        assert_eq!(again.find(&key(31)).as_deref(), Some(&bytes[..]));
    }
}
