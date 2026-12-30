//! The thumbnails kept on the disk: a file for each model, in the cache folder of the user.
//!
//! There is no list of them. A file is named after the opened folder and the model, and says what
//! the model and the files it is made of were; its date is the day it was last used. A file is
//! written beside, then renamed, so two windows may write the same one.
//!
//! What is found there may be damaged, or made by someone else: a file that is not exactly what
//! would have been written is not there.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder};
use kassets_core::facts::Size;
use kassets_core::made_of::{ModelKind, Placed, Placing};
use kassets_core::{Folder, Sources, pictures_named};

use super::{HEIGHT, Reason, TEXTURE, Thumbnail, VERSION, WIDTH};
use crate::{Filter, Picture, pixels};

/// Of a JPEG: nothing is seen of the loss at this size.
const QUALITY: u8 = 90;
/// No file that is written is larger, and none that is larger is read.
const LARGEST: u64 = 4 << 20;
/// A picture is marked as used at most this often, so that looking at a folder writes almost
/// nothing.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// What another window wrote is counted at least each time this many files were written.
const COUNTED_EVERY: u32 = 256;
/// The dates of files follow a clock that is late by at most a hundredth of a second: a file that
/// changed just before it was read may have changed just after.
const LATE: i64 = 20_000_000;
const MAGIC: &[u8; 16] = b"kassets picture\n";

/// Where thumbnails are kept, and how much of them.
pub struct Cache {
    /// Holds a folder for each version of the pictures.
    folder: PathBuf,
    limit: u64,
    clock: Box<dyn Fn() -> SystemTime + Send + Sync>,
    /// The sizes of the pictures that are written there, in pixels.
    is_right: fn((u32, u32)) -> bool,
    /// The program that runs. A model that could not be shown is tried again by another one, which
    /// may read more.
    program: Stamp,
    /// None until the files are counted.
    held: Mutex<Option<Held>>,
}

struct Held {
    bytes: u64,
    written: u32,
}

/// The size and the date of a file, which tell whether it changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    size: u64,
    /// In nanoseconds, from 1970.
    date: i64,
}

impl Stamp {
    /// There is no such file.
    const GONE: Self = Self {
        size: u64::MAX,
        date: i64::MIN,
    };
    /// The file changed while it was read: which one was read is not known. Equal to no file.
    const UNSURE: Self = Self {
        size: u64::MAX,
        date: i64::MAX,
    };

    pub fn of(path: &Path) -> Self {
        fs::metadata(path).map_or(Self::GONE, |about| Self {
            size: about.len(),
            date: about.modified().map_or(0, nanoseconds),
        })
    }

    /// The one of a file that was read after `began`.
    pub fn of_read(path: &Path, began: SystemTime) -> Self {
        let Ok(about) = fs::metadata(path) else {
            return Self::GONE;
        };
        // The date of the last change of any kind: a file put in the place of another one keeps the
        // date it was written at, not this one.
        let changed = about
            .ctime()
            .saturating_mul(1_000_000_000)
            .saturating_add(about.ctime_nsec());
        if changed.saturating_add(LATE) >= nanoseconds(began) {
            return Self::UNSURE;
        }
        Self::of(path)
    }
}

fn nanoseconds(date: SystemTime) -> i64 {
    let number = |time: Duration| i64::try_from(time.as_nanos()).unwrap_or(i64::MAX - 1);
    match date.duration_since(UNIX_EPOCH) {
        Ok(after) => number(after),
        Err(before) => -number(before.duration()),
    }
}

/// What a model and the files it is made of were when it was read.
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    model: Stamp,
    /// From the opened folder, when they are in it.
    files: Vec<(PathBuf, Stamp)>,
    /// Files of geometry that were not there, as the model writes them.
    missing: Vec<String>,
    names: Vec<String>,
    /// Those the folder held for these names.
    pictures: u128,
    /// The one that the file of the model says, never the one that the project corrects. None without
    /// a shape, and with a picture that was kept before sizes were.
    pub(super) size: Option<Size>,
    /// What the model places itself, with its own settings, and what its script says of it. None for a
    /// picture that was kept before all of it was.
    pub(super) placed: Option<Placing>,
}

impl Version {
    /// `model` is what the model was before `began`, when its reading began.
    pub fn new(
        folder: &Folder,
        path: &Path,
        model: Stamp,
        sources: Sources,
        began: SystemTime,
    ) -> Self {
        let files = sources.files.into_iter().map(|file| {
            let stamp = Stamp::of_read(&file, began);
            // A script may ask for one of its project that is above the opened folder: its whole path
            // stays.
            let inside = file.strip_prefix(folder.root()).unwrap_or(&file);
            (inside.to_owned(), stamp)
        });
        // What came just after it was looked for is seen as a change too.
        let mut missing = sources.missing;
        missing.sort();
        missing.dedup();
        let model = if Stamp::of(path) == model {
            model
        } else {
            Stamp::UNSURE
        };
        Self {
            model,
            files: files.collect(),
            missing,
            pictures: named(folder, path, &sources.names),
            names: sources.names,
            size: None,
            placed: Some(Placing {
                placed: sources.placed.into(),
                kind: sources.kind,
                standalone: sources.standalone,
            }),
        }
    }

    /// What the model places itself, and what it says it is. None when it is not known.
    pub fn placed(&self) -> Option<&Placing> {
        self.placed.as_ref()
    }

    /// The files the model is made of, itself aside, from the opened folder when they are in it.
    pub fn files(&self) -> impl Iterator<Item = &Path> {
        self.files.iter().map(|(file, _)| file.as_path())
    }

    /// Whether the model is made of one of these files, from the opened folder.
    pub fn uses(&self, files: &HashSet<&Path>) -> bool {
        let mut own = self.files.iter();
        own.any(|(file, _)| files.contains(file.as_path()))
    }

    /// Whether nothing changed since. It costs one question to the disk for the model and one for
    /// each file it is made of; no file is opened.
    pub fn is_current(&self, folder: &Folder, path: &Path) -> bool {
        let files = || {
            let mut files = self.files.iter();
            files.all(|(file, stamp)| Stamp::of(&folder.root().join(file)) == *stamp)
        };
        Stamp::of(path) == self.model
            && files()
            && self.still_missing(folder, path)
            && named(folder, path, &self.names) == self.pictures
    }

    fn still_missing(&self, folder: &Folder, path: &Path) -> bool {
        if self.missing.is_empty() {
            return true;
        }
        let Ok(real) = folder.locate(path) else {
            return false;
        };
        let from = real.parent().unwrap_or(folder.root());
        let mut missing = self.missing.iter();
        missing.all(|written| folder.find_uri(from, written).is_err())
    }
}

/// A number for the pictures that the folder holds for these names of a model. The folder is listed
/// from the disk once for all of them.
fn named(folder: &Folder, path: &Path, names: &[String]) -> u128 {
    let files = pictures_named(folder, path, names);
    let mut hash = Fnv::new();
    for file in &files {
        let inside = file.strip_prefix(folder.root()).unwrap_or(file);
        hash.add(inside.as_os_str().as_bytes());
        hash.add(&[0]);
    }
    hash.0
}

/// FNV-1a on 128 bits: the same on every machine and in every version, for names and damages. It
/// proves nothing about who wrote a file.
struct Fnv(u128);

impl Fnv {
    fn new() -> Self {
        Self(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d)
    }

    fn add(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u128::from(byte);
            self.0 = self
                .0
                .wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
        }
    }

    fn of(bytes: &[u8]) -> u128 {
        let mut hash = Self::new();
        hash.add(bytes);
        hash.0
    }
}

impl Cache {
    /// Keeps at most `limit` bytes in this folder, which is made when there is something to keep.
    pub fn new(
        folder: PathBuf,
        limit: u64,
        clock: impl Fn() -> SystemTime + Send + Sync + 'static,
    ) -> Self {
        let program = std::env::current_exe();
        Self {
            folder,
            limit,
            clock: Box::new(clock),
            is_right: |size| size == (WIDTH, HEIGHT),
            program: program.map_or(Stamp::GONE, |program| Stamp::of(&program)),
            held: Mutex::new(None),
        }
    }

    /// The same folder, limit and cleaning, for the pictures of textures: they have the shape of
    /// what they show.
    pub(super) fn of_textures(self) -> Self {
        Self {
            is_right: |(width, height)| width.max(height) <= TEXTURE,
            ..self
        }
    }

    /// The folder of the thumbnails, from `XDG_CACHE_HOME` and `HOME`.
    pub fn folder(cache_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
        Some(kassets_core::user_folder(cache_home, home, ".cache")?.join("thumbnails"))
    }

    /// Smooth ones have the names they had before there were others.
    fn file(&self, folder: &Folder, path: &Path, textures: Filter) -> PathBuf {
        let mut hash = Fnv::new();
        hash.add(folder.root().as_os_str().as_bytes());
        hash.add(&[0]);
        hash.add(path.as_os_str().as_bytes());
        if textures == Filter::Sharp {
            hash.add(b"\0sharp");
        }
        let name = format!("{:032x}", hash.0);
        self.folder.join(VERSION.to_string()).join(name)
    }

    /// What is kept of a model, if it is still right. The picture is only decoded when it is
    /// `shown`.
    pub(super) fn find(
        &self,
        folder: &Folder,
        path: &Path,
        textures: Filter,
        shown: bool,
    ) -> Option<(Version, Option<Thumbnail>)> {
        let (file, about, bytes) = opened(&self.file(folder, path, textures))?;
        let (version, kept) = self.read(folder, path, &bytes)?;
        if !version.is_current(folder, path) {
            return None;
        }
        let thumbnail = match kept {
            // It costs nothing to give, and says which files are no models.
            Kept::Unshown(thumbnail) if !shown => return Some((version, Some(thumbnail))),
            Kept::Picture(_) if !shown => return Some((version, None)),
            Kept::Unshown(thumbnail) => thumbnail,
            Kept::Picture(jpeg) => Thumbnail::Picture(Arc::new(decoded(jpeg, self.is_right)?)),
        };
        let now = (self.clock)();
        let used = about.modified().ok()?;
        if now.duration_since(used).is_ok_and(|since| since > DAY) {
            // Without it, the picture only goes sooner.
            let _ = file.set_modified(now);
        }
        Some((version, Some(thumbnail)))
    }

    /// What a model places itself, and what it says it is, as it was kept with its picture of either
    /// kind, if that is still right. No picture is decoded, and nothing is written.
    pub fn placed(&self, folder: &Folder, path: &Path) -> Option<Placing> {
        [Filter::Smooth, Filter::Sharp]
            .into_iter()
            .find_map(|textures| {
                let (_, _, bytes) = opened(&self.file(folder, path, textures))?;
                let (version, _) = self.read(folder, path, &bytes)?;
                let placed = version.placed.clone()?;
                version.is_current(folder, path).then_some(placed)
            })
    }

    /// Keeps what was made of a model. Whether it is kept: a disk that is full or cannot be written
    /// is no reason to stop.
    pub(super) fn keep(
        &self,
        folder: &Folder,
        path: &Path,
        textures: Filter,
        version: &Version,
        thumbnail: &Thumbnail,
    ) -> bool {
        let Some(bytes) = self.written(folder, path, version, thumbnail) else {
            return false;
        };
        let size = bytes.len() as u64;
        self.make_room(size)
            && self
                .write(&self.file(folder, path, textures), &bytes)
                .is_ok()
    }

    /// Adds its size, and what it places, to a picture that is kept without them, and is not made again.
    /// Whether the disk still takes what is written: a file that is gone, or is another one, has nothing
    /// to be given.
    pub(super) fn keep_measures(
        &self,
        folder: &Folder,
        path: &Path,
        textures: Filter,
        version: &Version,
    ) -> bool {
        let file = self.file(folder, path, textures);
        let with_size = || {
            let (_, _, bytes) = opened(&file)?;
            let (mut kept, Kept::Picture(jpeg)) = self.read(folder, path, &bytes)? else {
                return None;
            };
            kept.size = version.size;
            kept.placed.clone_from(&version.placed);
            if kept != *version {
                return None;
            }
            let mut to = described(folder, path, version);
            put_picture(&mut to, jpeg, version);
            whole(&to)
        };
        let Some(bytes) = with_size() else {
            return true;
        };
        self.make_room(bytes.len() as u64) && self.write(&file, &bytes).is_ok()
    }

    fn write(&self, file: &Path, bytes: &[u8]) -> io::Result<()> {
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
            // It is not forced to the disk: a file that is cut is seen when it is read.
            new.set_modified((self.clock)())?;
            fs::rename(&beside, file)
        })();
        if written.is_err() {
            let _ = fs::remove_file(&beside);
        }
        written
    }

    /// Whether so many bytes more stay within the limit, once the oldest used have gone.
    fn make_room(&self, size: u64) -> bool {
        if size > self.limit.min(LARGEST) {
            return false;
        }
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

    /// Counts the files of all the versions, and removes the oldest used when there is no room for
    /// `size` bytes. Then a tenth of the limit is freed at once, so that it is not done for each
    /// picture. The bytes that are left.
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
                let is_beside = entry.file_name().as_bytes().starts_with(b".");
                // Left by a window that was stopped.
                if is_beside && now.duration_since(used).is_ok_and(|since| since > DAY) {
                    let _ = fs::remove_file(entry.path());
                    continue;
                }
                held += about.len();
                if !is_beside {
                    // A date to come is a mistake, and would keep the file for ever.
                    let is_known = used <= now + DAY;
                    let used = if is_known { used } else { UNIX_EPOCH };
                    files.push((used, about.len(), entry.path()));
                }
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

/// What a file holds, before a picture is decoded.
enum Kept<'a> {
    Picture(&'a [u8]),
    Unshown(Thumbnail),
}

const PICTURE: u8 = 0;

impl Cache {
    /// The bytes of the file of a model. None when they are too many.
    fn written(
        &self,
        folder: &Folder,
        path: &Path,
        version: &Version,
        thumbnail: &Thumbnail,
    ) -> Option<Vec<u8>> {
        let mut to = described(folder, path, version);
        match thumbnail {
            Thumbnail::Picture(picture) => put_picture(&mut to, &encoded(picture)?, version),
            Thumbnail::Unshown { reason, what } => {
                to.push(match reason {
                    Reason::AnimationOnly => 1,
                    Reason::NothingShown => 2,
                    Reason::Unreadable => 3,
                    // Never kept.
                    Reason::NotRun => return None,
                });
                put_stamp(&mut to, self.program);
                put(&mut to, what.as_bytes());
            }
        }
        whole(&to)
    }

    fn read<'a>(
        &self,
        folder: &Folder,
        path: &Path,
        bytes: &'a [u8],
    ) -> Option<(Version, Kept<'a>)> {
        let bytes = bytes.strip_prefix(MAGIC)?;
        let (hash, bytes) = bytes.split_first_chunk()?;
        if u128::from_le_bytes(*hash) != Fnv::of(bytes) {
            return None;
        }
        let mut from = Left(bytes);
        let is_for = from.text()? == folder.root().as_os_str().as_bytes()
            && from.text()? == path.as_os_str().as_bytes();
        if !is_for {
            return None;
        }
        let model = from.stamp()?;
        // Nothing is asked for in advance: a count may be any number.
        let mut files = Vec::new();
        for _ in 0..from.count()? {
            let file = Path::new(OsStr::from_bytes(from.text()?));
            // Nothing is asked about a file outside the folder.
            let inside = file
                .components()
                .all(|step| matches!(step, Component::Normal(_)));
            if !inside {
                return None;
            }
            files.push((file.to_owned(), from.stamp()?));
        }
        let mut lists = [Vec::new(), Vec::new()];
        for list in &mut lists {
            for _ in 0..from.count()? {
                list.push(String::from_utf8(from.text()?.to_vec()).ok()?);
            }
        }
        let [missing, names] = lists;
        let mut version = Version {
            model,
            files,
            missing,
            names,
            pictures: u128::from_le_bytes(from.some()?),
            size: None,
            placed: None,
        };
        let [kind] = from.some()?;
        let kept = if kind == PICTURE {
            let jpeg = from.text()?;
            // It ended here before sizes were kept, then before what a model places was, then before
            // what it says it is, then before whether it is of use alone: it is read again for all.
            if !from.0.is_empty() {
                version.size = from.size()?;
            }
            if !from.0.is_empty() {
                let placed = from.placed()?;
                if !from.0.is_empty() {
                    let kind = from.model_kind()?;
                    if !from.0.is_empty() {
                        let standalone = from.standalone()?;
                        version.placed = Some(Placing {
                            placed,
                            kind,
                            standalone,
                        });
                    }
                }
            }
            Kept::Picture(jpeg)
        } else {
            let reason = match kind {
                1 => Reason::AnimationOnly,
                2 => Reason::NothingShown,
                3 => Reason::Unreadable,
                _ => return None,
            };
            if from.stamp()? != self.program {
                return None;
            }
            let what = std::str::from_utf8(from.text()?).ok()?;
            // Nothing is shown of it, and nothing is said to be placed. One that cannot be read may place
            // something.
            version.placed = (reason != Reason::Unreadable).then(Placing::nothing);
            Kept::Unshown(Thumbnail::Unshown {
                reason,
                what: what.into(),
            })
        };
        from.0.is_empty().then_some((version, kept))
    }
}

/// A file of the cache, and what it holds.
fn opened(file: &Path) -> Option<(File, fs::Metadata, Vec<u8>)> {
    let about = fs::symlink_metadata(file).ok()?;
    // Anything else could keep who opens it waiting.
    if !about.is_file() || about.len() > LARGEST {
        return None;
    }
    let file = File::open(file).ok()?;
    let mut bytes = Vec::with_capacity(about.len() as usize);
    (&file).take(LARGEST).read_to_end(&mut bytes).ok()?;
    Some((file, about, bytes))
}

/// How the file of a model begins, before what there is to show.
fn described(folder: &Folder, path: &Path, version: &Version) -> Vec<u8> {
    let mut to = Vec::new();
    put(&mut to, folder.root().as_os_str().as_bytes());
    put(&mut to, path.as_os_str().as_bytes());
    put_stamp(&mut to, version.model);
    put_count(&mut to, version.files.len());
    for (file, stamp) in &version.files {
        put(&mut to, file.as_os_str().as_bytes());
        put_stamp(&mut to, *stamp);
    }
    for list in [&version.missing, &version.names] {
        put_count(&mut to, list.len());
        for text in list {
            put(&mut to, text.as_bytes());
        }
    }
    to.extend(version.pictures.to_le_bytes());
    to
}

/// The size comes after the picture, then what the model places, then what it says it is, then whether
/// it is of use alone, so that a picture kept before they were is still read. A size that is not known is
/// one that makes no sense.
fn put_picture(to: &mut Vec<u8>, jpeg: &[u8], version: &Version) {
    to.push(PICTURE);
    put(to, jpeg);
    if version.size.is_none() && version.placed.is_none() {
        return;
    }
    let size = version
        .size
        .map(|size| [size.width, size.depth, size.height]);
    for side in size.unwrap_or([f64::NAN; 3]) {
        to.extend(side.to_le_bytes());
    }
    if let Some(Placing {
        placed,
        kind,
        standalone,
    }) = &version.placed
    {
        put_count(to, placed.len());
        for one in placed.iter() {
            match &one.path {
                Some(path) => {
                    to.push(1);
                    put(to, path.as_os_str().as_bytes());
                }
                None => to.push(0),
            }
            put(to, one.name.as_bytes());
            to.extend(one.times.to_le_bytes());
        }
        to.push(match kind {
            None => 0,
            Some(ModelKind::Asset) => 1,
            Some(ModelKind::Assembly) => 2,
        });
        to.push(u8::from(*standalone));
    }
}

/// The bytes of a file, with the number that says they are whole. None when they are too many.
fn whole(bytes: &[u8]) -> Option<Vec<u8>> {
    let whole = [&MAGIC[..], &Fnv::of(bytes).to_le_bytes(), bytes].concat();
    (whole.len() as u64 <= LARGEST).then_some(whole)
}

fn put(to: &mut Vec<u8>, bytes: &[u8]) {
    put_count(to, bytes.len());
    to.extend(bytes);
}

/// One that is too large for its place makes a file that is too large to be kept.
fn put_count(to: &mut Vec<u8>, count: usize) {
    to.extend(u32::try_from(count).unwrap_or(u32::MAX).to_le_bytes());
}

fn put_stamp(to: &mut Vec<u8>, stamp: Stamp) {
    to.extend(stamp.size.to_le_bytes());
    to.extend(stamp.date.to_le_bytes());
}

/// What is left to read.
struct Left<'a>(&'a [u8]);

impl<'a> Left<'a> {
    fn some<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (some, left) = self.0.split_first_chunk()?;
        self.0 = left;
        Some(*some)
    }

    fn count(&mut self) -> Option<u32> {
        self.some().map(u32::from_le_bytes)
    }

    fn text(&mut self) -> Option<&'a [u8]> {
        let length = self.count()? as usize;
        let (text, left) = self.0.split_at_checked(length)?;
        self.0 = left;
        Some(text)
    }

    fn stamp(&mut self) -> Option<Stamp> {
        Some(Stamp {
            size: u64::from_le_bytes(self.some()?),
            date: i64::from_le_bytes(self.some()?),
        })
    }

    /// What a model places. A path that goes out of the folder is no path of a model of it.
    fn placed(&mut self) -> Option<Arc<[Placed]>> {
        // Nothing is asked for in advance: a count may be any number.
        let mut placed = Vec::new();
        for _ in 0..self.count()? {
            let [has_path] = self.some()?;
            let path = match has_path {
                0 => None,
                1 => {
                    let path = Path::new(OsStr::from_bytes(self.text()?));
                    let mut steps = path.components();
                    if !steps.all(|step| matches!(step, Component::Normal(_))) {
                        return None;
                    }
                    Some(path.to_owned())
                }
                _ => return None,
            };
            let name = String::from_utf8(self.text()?.to_vec()).ok()?;
            let times = u32::from_le_bytes(self.some()?);
            placed.push(Placed { path, name, times });
        }
        Some(placed.into())
    }

    /// What a script says its model is: None inside when it says nothing.
    fn model_kind(&mut self) -> Option<Option<ModelKind>> {
        let [kind] = self.some()?;
        match kind {
            0 => Some(None),
            1 => Some(Some(ModelKind::Asset)),
            2 => Some(Some(ModelKind::Assembly)),
            _ => None,
        }
    }

    /// Whether a script says that its model is of use alone.
    fn standalone(&mut self) -> Option<bool> {
        let [standalone] = self.some()?;
        match standalone {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    /// None inside when it makes no sense: the picture is right all the same.
    fn size(&mut self) -> Option<Option<Size>> {
        let mut side = || self.some().map(f64::from_le_bytes);
        let [width, depth, height] = [side()?, side()?, side()?];
        let is_side = |side: &f64| (0.0..=f64::from(f32::MAX)).contains(side);
        let is_right = [width, depth, height].iter().all(is_side);
        Some(is_right.then_some(Size {
            width,
            depth,
            height,
        }))
    }
}

/// The background fills the picture: its opacity says nothing.
fn encoded(picture: &Picture) -> Option<Vec<u8>> {
    let pixels = picture.rgba.as_chunks::<4>().0;
    let rgb: Vec<u8> = pixels.iter().flat_map(|&[r, g, b, _]| [r, g, b]).collect();
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, QUALITY)
        .write_image(&rgb, picture.width, picture.height, ExtendedColorType::Rgb8)
        .ok()?;
    Some(bytes)
}

fn decoded(jpeg: &[u8], is_right: fn((u32, u32)) -> bool) -> Option<Picture> {
    let header = pixels::header(jpeg, false).ok()?;
    // Known before a pixel is decoded.
    if !is_right((header.width, header.height)) {
        return None;
    }
    Some(Picture {
        width: header.width,
        height: header.height,
        rgba: pixels::decode(jpeg, &header).ok()?,
    })
}

#[cfg(test)]
mod tests;
