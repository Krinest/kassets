//! The files a run went through.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// A script may look for names without end.
const MOST_MISSING: usize = 1_000;

/// What a script used, by the real paths: the model is right as long as they do not change. Filled as
/// far as the run went, also when it ends with an error.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Files {
    /// The one that was run, then those it asked for, in the order they were first read.
    pub scripts: Vec<PathBuf>,
    /// Those of its materials, whether a shape wears them or not.
    pub textures: Vec<PathBuf>,
    /// The files of the variants that were asked for, whether they are right or not. Their pictures are
    /// among the textures.
    pub variants: Vec<PathBuf>,
    /// The files that [`ka.file`](crate::api) placed, whether they could be read or not, the files that
    /// hold their data, and the record that refused one as an export. Their pictures are among the
    /// textures.
    pub models: Vec<PathBuf>,
    /// The texts of the places that a hand gave to the pieces of a model, whether they are right or not.
    pub placed: Vec<PathBuf>,
    /// The `kassets.toml` that gave its size to a file that was placed: the model is made again when it
    /// changes. It is not among those that are read: an export counts the sizes alone.
    pub project: Option<PathBuf>,
    /// Scripts, textures, variants and files that were not found: the script may be right once they come.
    pub missing: Vec<PathBuf>,
    /// The scripts, textures and placed texts that were found by a path that is not their real one: the path
    /// as it was written, whole, with the real path that was read. The same path reads another file once a
    /// link on its way, in the project or above it, leads elsewhere.
    pub ways: Vec<(PathBuf, PathBuf)>,
    /// How the scripts, textures, variants and placed texts were on the disk as they were read: None for
    /// one that a run saw otherwise than another, or that was not a plain file.
    pub stamps: Vec<(PathBuf, Option<Stamp>)>,
}

/// What the disk says of a file, taken before it is read: another content written in it, or another
/// file put in its place, gives another stamp on a disk that dates its changes to the nanosecond. No
/// clock is compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    device: u64,
    inode: u64,
    size: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl Stamp {
    /// None for what is not a plain file, or cannot be asked.
    pub fn of(file: &Path) -> Option<Self> {
        let about = fs::metadata(file).ok()?;
        about.is_file().then(|| Self {
            device: about.dev(),
            inode: about.ino(),
            size: about.len(),
            modified: (about.mtime(), about.mtime_nsec()),
            changed: (about.ctime(), about.ctime_nsec()),
        })
    }

    pub fn size(&self) -> u64 {
        self.size
    }
}

impl Files {
    /// All those that were read, the scripts first.
    pub fn read(&self) -> impl Iterator<Item = &PathBuf> {
        let scripts = self.scripts.iter();
        let others = self.textures.iter().chain(&self.variants);
        scripts
            .chain(others)
            .chain(&self.models)
            .chain(&self.placed)
    }

    /// What was read and what was not found, after `before`, each once.
    pub fn after(&self, mut before: Vec<PathBuf>) -> Vec<PathBuf> {
        for file in self.read().chain(&self.missing) {
            add(&mut before, file);
        }
        before
    }

    /// How a file was when the runs read it. None for one that they did not read; Some(None) for one that
    /// they saw otherwise from a run to another, or that was not a plain file.
    pub fn stamp_of(&self, file: &Path) -> Option<Option<Stamp>> {
        let mut stamps = self.stamps.iter();
        stamps.find_map(|(it, stamp)| (it == file).then_some(*stamp))
    }

    /// About what it holds in memory, in bytes.
    pub fn weight(&self) -> usize {
        let path = |it: &PathBuf| size_of::<PathBuf>() + it.as_os_str().len();
        let lists = [
            &self.scripts,
            &self.textures,
            &self.variants,
            &self.models,
            &self.placed,
            &self.missing,
        ];
        let lists: usize = lists
            .into_iter()
            .flatten()
            .chain(&self.project)
            .map(path)
            .sum();
        let ways: usize = self
            .ways
            .iter()
            .map(|(whole, real)| path(whole) + path(real))
            .sum();
        let stamp = size_of::<Option<Stamp>>();
        let stamps: usize = self.stamps.iter().map(|(it, _)| path(it) + stamp).sum();
        size_of::<Self>() + lists + ways + stamps
    }

    /// Whether all that was not found is listed: past so many, no more is.
    pub fn has_all_missing(&self) -> bool {
        self.missing.len() < MOST_MISSING
    }

    /// With those of another run of the same script.
    pub fn also(&mut self, other: &Self) {
        for file in &other.scripts {
            add(&mut self.scripts, file);
        }
        for file in &other.textures {
            add(&mut self.textures, file);
        }
        for file in &other.variants {
            add(&mut self.variants, file);
        }
        for file in &other.models {
            add(&mut self.models, file);
        }
        for file in &other.placed {
            add(&mut self.placed, file);
        }
        if self.project.is_none() {
            self.project.clone_from(&other.project);
        }
        for file in &other.missing {
            if self.missing.len() < MOST_MISSING {
                add(&mut self.missing, file);
            }
        }
        for way in &other.ways {
            add_way(&mut self.ways, way);
        }
        for (file, stamp) in &other.stamps {
            put_stamp(&mut self.stamps, file, *stamp);
        }
    }
}

/// Shared with whoever waits for the run, which may be left to itself.
#[derive(Clone, Default)]
pub struct Used(Arc<Mutex<Files>>);

impl Used {
    /// Before it is read.
    pub fn script(&self, path: &Path) {
        let stamp = Stamp::of(path);
        let mut files = self.lock();
        add(&mut files.scripts, path);
        put_stamp(&mut files.stamps, path, stamp);
    }

    /// Before anything of it is read.
    pub fn texture(&self, path: &Path) {
        let stamp = Stamp::of(path);
        let mut files = self.lock();
        add(&mut files.textures, path);
        put_stamp(&mut files.stamps, path, stamp);
    }

    /// With the stamp it had before it was read.
    pub fn variant(&self, path: &Path, stamp: Option<Stamp>) {
        let mut files = self.lock();
        add(&mut files.variants, path);
        put_stamp(&mut files.stamps, path, stamp);
    }

    pub fn model(&self, path: &Path) {
        add(&mut self.lock().models, path);
    }

    /// Before it is read.
    pub fn placed(&self, path: &Path) {
        let stamp = Stamp::of(path);
        let mut files = self.lock();
        add(&mut files.placed, path);
        put_stamp(&mut files.stamps, path, stamp);
    }

    /// The real path that was found by `whole`, the path that was written, before it is read.
    pub fn way(&self, whole: &Path, real: &Path) {
        // Following the real path is following the written one.
        if whole != real {
            add_way(&mut self.lock().ways, &(whole.to_owned(), real.to_owned()));
        }
    }

    pub fn project(&self, path: &Path) {
        self.lock().project = Some(path.to_owned());
    }

    pub fn missing(&self, path: &Path) {
        let mut files = self.lock();
        if files.missing.len() < MOST_MISSING {
            add(&mut files.missing, path);
        }
    }

    pub fn so_far(&self) -> Files {
        self.lock().clone()
    }

    fn lock(&self) -> MutexGuard<'_, Files> {
        // A panic cannot leave a list half written.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn add(files: &mut Vec<PathBuf>, path: &Path) {
    if !files.iter().any(|known| known == path) {
        files.push(path.to_owned());
    }
}

fn add_way(ways: &mut Vec<(PathBuf, PathBuf)>, way: &(PathBuf, PathBuf)) {
    if !ways.contains(way) {
        ways.push(way.clone());
    }
}

/// A file seen otherwise than before has no stamp any more: it may have been read either way.
fn put_stamp(stamps: &mut Vec<(PathBuf, Option<Stamp>)>, path: &Path, stamp: Option<Stamp>) {
    match stamps.iter_mut().find(|(it, _)| it == path) {
        Some((_, known)) if *known != stamp => *known = None,
        Some(_) => {}
        None => stamps.push((path.to_owned(), stamp)),
    }
}
