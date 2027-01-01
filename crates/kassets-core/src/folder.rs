//! The opened folder: the only place files are read from.

use std::collections::{HashMap, VecDeque};
use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::iter;
use std::mem;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use percent_encoding::percent_decode_str;

use crate::solids::grouped;
use crate::textures::Index;
use crate::{engine, is_model, is_texture, references, scripts, variants};

/// How many files are looked at before those that are wanted are given: each may be a question to a
/// network disk.
const AT_ONCE: usize = 500;

/// How many links the system follows on the way to a file before it says that they turn in a circle.
const MOST_LINKS: usize = 40;

/// The folder opened by the user. Every file a model names goes through it.
#[derive(Clone, Debug)]
pub struct Folder {
    root: PathBuf,
    /// How many entries a search sees, and how many folders deep it goes.
    most_entries: usize,
    deepest: usize,
    /// The folders already listed, shared by the clones: many models are read from one folder,
    /// which may be a whole home or a network disk.
    listed: Arc<Mutex<HashMap<PathBuf, Listed>>>,
    /// The names of those files, sorted once for all the models.
    indexed: Arc<Mutex<Indexes>>,
    /// Where the folders that were met on the way to a file lead, when they are links: each is asked of the
    /// disk once, for all the runs.
    links: Arc<Mutex<HashMap<PathBuf, Option<PathBuf>>>>,
    is_project: bool,
}

/// Empty until the disk answers.
type Listed = Arc<OnceLock<Arc<Listing>>>;

/// By the folder they start from, and whether the folders under it are in.
type Indexes = HashMap<(PathBuf, bool), Arc<Index>>;

/// What a folder held when it was first listed, sorted.
#[derive(Debug, Default)]
pub(crate) struct Listing {
    pub files: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
    /// It holds more than a search sees: none of it is given, as which part would be read first
    /// depends on the disk.
    pub too_many: bool,
    /// The folder, or an entry of it, could not be read.
    unread: bool,
    /// What [`Folder::nearest_with_a_model`] answered.
    nearest_with_a_model: OnceLock<Option<Arc<Path>>>,
}

/// What is under a folder.
pub(crate) struct Walk {
    /// Every entry that is not a folder, the nearest first.
    pub files: Vec<PathBuf>,
    /// A limit was reached: some were not seen.
    pub cut: bool,
}

/// One folder of a walk.
struct Step {
    /// Empty when a limit was reached.
    listing: Arc<Listing>,
    /// The folder, when it could not be read.
    unread: Option<PathBuf>,
    cut: bool,
}

/// Models, or textures, of the opened folder.
#[derive(Debug, Default)]
pub struct Files {
    /// Their paths, sorted.
    pub files: Vec<PathBuf>,
    /// The folders that could not be read: what they hold is not listed.
    pub unread: Vec<PathBuf>,
    /// The folder is too large or too deep: some of it was not seen.
    pub cut: bool,
}

pub type Models = Files;

/// Why a file of the folder is not read.
#[derive(Debug)]
pub enum FolderError {
    /// It is an address, not a path: `http:`, `file:`…
    Address,
    /// The path, or the link it goes through, leaves the opened folder.
    Outside,
    NotFound,
    /// A folder, a device…
    NotAFile,
    TooLarge {
        size: u64,
        most: u64,
    },
    Io(io::Error),
}

impl fmt::Display for FolderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Address => f.write_str("it is an address, and only files are read"),
            Self::Outside => f.write_str("it is outside the opened folder"),
            Self::NotFound => f.write_str("the file is not found"),
            Self::NotAFile => f.write_str("it is not a file"),
            Self::TooLarge { size, most } => {
                write!(
                    f,
                    "the file has {} bytes, more than the {} allowed",
                    grouped(*size),
                    grouped(*most)
                )
            }
            Self::Io(error) => write!(f, "the file cannot be read: {error}"),
        }
    }
}

impl Files {
    fn all_of(parts: impl Iterator<Item = Self>) -> Self {
        let mut all = Self::default();
        for some in parts {
            all.files.extend(some.files);
            all.unread.extend(some.unread);
            all.cut |= some.cut;
        }
        all.files.sort();
        all
    }
}

impl std::error::Error for FolderError {}

impl From<io::Error> for FolderError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => Self::NotFound,
            _ => Self::Io(error),
        }
    }
}

impl Folder {
    pub fn open(root: &Path) -> io::Result<Self> {
        let root = fs::canonicalize(root)?;
        if !root.is_dir() {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        Ok(Self {
            root,
            most_entries: 100_000,
            deepest: 16,
            listed: Arc::default(),
            indexed: Arc::default(),
            links: Arc::default(),
            is_project: false,
        })
    }

    /// The same folder, that is a project when Kassets keeps nothing around it: the user gave it, or
    /// it was found to be one. The repository it is in is then not looked for.
    pub fn known_as_project(self) -> Self {
        Self {
            is_project: true,
            ..self
        }
    }

    pub(crate) fn is_project(&self) -> bool {
        self.is_project
    }

    /// The same folder, where a search for textures sees at most `entries` files and folders, and
    /// goes at most `depth` folders down.
    pub fn searching_at_most(self, entries: usize, depth: usize) -> Self {
        Self {
            most_entries: entries,
            deepest: depth,
            listed: Arc::default(),
            indexed: Arc::default(),
            links: Arc::default(),
            ..self
        }
    }

    /// The same folder, which asks the disk again for what it holds. The disk is not asked here.
    pub fn listed_again(&self) -> Self {
        self.clone()
            .searching_at_most(self.most_entries, self.deepest)
    }

    /// Whether they give the same lists, read from the disk once for both.
    pub(crate) fn has_lists_of(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.listed, &other.listed)
    }

    pub(crate) fn search_limits(&self) -> (usize, usize) {
        (self.most_entries, self.deepest)
    }

    /// What is directly in a folder of the opened one. It is read from the disk once: open the
    /// folder again to see what was added since.
    pub(crate) fn list(&self, folder: &Path) -> Arc<Listing> {
        let listed = {
            // A panic cannot leave the map half written.
            let mut listed = self.listed.lock().unwrap_or_else(PoisonError::into_inner);
            listed.entry(folder.to_owned()).or_default().clone()
        };
        // Out of the lock: whoever reads a model does not wait for another folder of a slow disk.
        let read = || Arc::new(listing_of(folder, self.most_entries));
        listed.get_or_init(read).clone()
    }

    /// The files directly in a folder, or all those under it, by their names. Built once, as the
    /// listings are.
    pub(crate) fn index(&self, from: &Path, under: bool) -> Arc<Index> {
        let key = (from.to_owned(), under);
        let mut indexed = self.indexed.lock().unwrap_or_else(PoisonError::into_inner);
        let index = indexed.entry(key).or_insert_with(|| {
            Arc::new(if under {
                let Walk { mut files, cut } = self.walk(from);
                // To keep a variant changes no model: a copy is not the picture one looks for, nor
                // a second one that leaves none sure. Nor is the picture of a reference.
                files.retain(|file| !variants::is_copy(file) && !references::is_kept(file));
                Index::of(&files, cut)
            } else {
                let listing = self.list(from);
                Index::of(&listing.files, listing.too_many)
            })
        });
        index.clone()
    }

    /// The nearest folder that holds a model, from this one of the opened folder up to its root. It
    /// is looked for once, as the listings are: many models look at the same pictures. A search that
    /// saw a file has listed all the folders above it, so its limits change nothing here.
    pub(crate) fn nearest_with_a_model(&self, folder: &Path) -> Option<Arc<Path>> {
        let listing = self.list(folder);
        let find = || {
            if self.holds_a_model(&listing) {
                return Some(Arc::from(folder));
            }
            let above = folder.parent().filter(|it| it.starts_with(&self.root))?;
            self.nearest_with_a_model(above)
        };
        listing.nearest_with_a_model.get_or_init(find).clone()
    }

    /// Whether one of its files would be given by [`Self::models_and_scripts`].
    fn holds_a_model(&self, listing: &Listing) -> bool {
        let mut models =
            (listing.files.iter()).filter(|file| is_model(file) || scripts::is_script(file));
        models.any(|file| !self.leaves_out(file))
    }

    /// Every model under the folder. A linked folder is not followed, a hidden one is not entered,
    /// and a link that leads out of the folder is left out.
    pub fn models(&self) -> Models {
        Files::all_of(self.models_as_read())
    }

    /// The same, with the [scripts](scripts::is_script), which give a model.
    pub fn models_and_scripts(&self) -> Models {
        Files::all_of(self.models_and_scripts_as_read())
    }

    /// Whether one of them is a script. It stops at the first one it finds.
    pub fn has_script(&self) -> bool {
        self.steps(&self.root).any(|step| {
            let mut files = step.listing.files.iter();
            files.any(|file| scripts::is_script(file) && !self.leaves_out(file))
        })
    }

    /// Every [helper](scripts::is_helper) under the folder, sorted. None is read.
    pub fn helpers(&self) -> Vec<PathBuf> {
        let mut all = Vec::new();
        for step in self.steps(&self.root) {
            let files = step.listing.files.iter();
            let helpers = files.filter(|file| scripts::is_helper(file) && !self.leaves_out(file));
            all.extend(helpers.cloned());
        }
        all.sort();
        all
    }

    /// The files under the folder that should be named as scripts, with that name, sorted: see
    /// [`scripts::misnamed`]. Each helper is read, so it is for the background.
    pub fn misnamed(&self) -> Vec<(PathBuf, PathBuf)> {
        let mut all = Vec::new();
        for step in self.steps(&self.root) {
            for file in &step.listing.files {
                // What is left out is not read.
                if self.leaves_out(file) {
                    continue;
                }
                let right = scripts::misnamed(self, file);
                all.extend(right.map(|right| (file.clone(), right)));
            }
        }
        all.sort();
        all
    }

    /// Every texture under the folder, in the same way, without the pictures of the references. No
    /// picture is opened.
    pub fn textures(&self) -> Files {
        Files::all_of(self.textures_as_read())
    }

    /// The same models, a few at a time while the folders are read, the nearest first. Something
    /// is given for each folder, a model or not: whoever asks can stop there.
    pub fn models_as_read(&self) -> impl Iterator<Item = Models> {
        self.files_as_read(is_model)
    }

    /// The same models, and the [scripts](scripts::is_script): none is read.
    pub fn models_and_scripts_as_read(&self) -> impl Iterator<Item = Models> {
        self.files_as_read(|file| is_model(file) || scripts::is_script(file))
    }

    /// The textures, given as the models are. Both are listed from the disk once.
    pub fn textures_as_read(&self) -> impl Iterator<Item = Files> {
        self.files_as_read(|file| is_texture(file) && !references::is_kept(file))
    }

    fn files_as_read(
        &self,
        mut is_wanted: impl FnMut(&Path) -> bool,
    ) -> impl Iterator<Item = Files> {
        let all = self.steps(&self.root).flat_map(|step| {
            let mut unread = Vec::from_iter(step.unread);
            let parts = step.listing.files.len().div_ceil(AT_ONCE).max(1);
            (0..parts).map(move |part| {
                let files = step.listing.files.iter().skip(part * AT_ONCE);
                Files {
                    files: files.take(AT_ONCE).cloned().collect(),
                    unread: mem::take(&mut unread),
                    cut: step.cut,
                }
            })
        });
        all.map(move |mut some| {
            some.files
                .retain(|file| is_wanted(file) && !self.leaves_out(file));
            some
        })
    }

    /// Whether an entry that is not a folder is no file of this one. A link to a folder is listed as
    /// a file. What cannot be opened is kept: it is a model with an error.
    pub(crate) fn leaves_out(&self, file: &Path) -> bool {
        let left_out = |e| matches!(e, FolderError::Outside | FolderError::NotAFile);
        self.locate(file).is_err_and(left_out)
    }

    /// What is under a folder, itself included.
    pub(crate) fn walk(&self, from: &Path) -> Walk {
        let mut files = Vec::new();
        let mut cut = false;
        for step in self.steps(from) {
            files.extend_from_slice(&step.listing.files);
            cut |= step.cut;
        }
        Walk { files, cut }
    }

    /// A folder and those under it, the nearest first. No link to a folder is followed, and no
    /// hidden folder is entered.
    fn steps(&self, from: &Path) -> impl Iterator<Item = Step> {
        let mut left = self.most_entries;
        let mut next = VecDeque::from([(from.to_owned(), 0)]);
        iter::from_fn(move || {
            let (folder, depth) = next.pop_front()?;
            let mut listing = self.list(&folder);
            let unread = listing.unread.then_some(folder);
            let seen = listing.files.len() + listing.folders.len();
            let mut cut = listing.too_many || seen > left;
            if cut {
                next.clear();
                listing = Arc::default();
            } else {
                left -= seen;
                if depth < self.deepest {
                    let folders = listing.folders.iter();
                    next.extend(folders.map(|folder| (folder.clone(), depth + 1)));
                } else {
                    cut = !listing.folders.is_empty();
                }
            }
            Some(Step {
                listing,
                unread,
                cut,
            })
        })
    }

    /// The real path of the folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The real path of a file, once every link is followed, if it is in the folder.
    pub fn locate(&self, path: &Path) -> Result<PathBuf, FolderError> {
        let real = fs::canonicalize(path)?;
        if !real.starts_with(&self.root) {
            return Err(FolderError::Outside);
        }
        if !real.is_file() {
            return Err(FolderError::NotAFile);
        }
        Ok(real)
    }

    /// The file a model names by a path, from the real folder the model is in.
    pub fn find(&self, from: &Path, written: &str) -> Result<PathBuf, FolderError> {
        match scheme(written) {
            // The drive of another system.
            Some(name) if name.len() == 1 => Err(FolderError::Outside),
            Some(_) => Err(FolderError::Address),
            None => self.find_path(from, written),
        }
    }

    /// The file a model names by a relative address, where a space is written `%20`.
    pub fn find_uri(&self, from: &Path, written: &str) -> Result<PathBuf, FolderError> {
        if scheme(written).is_some() {
            return self.find(from, written);
        }
        let decoded = percent_decode_str(written)
            .decode_utf8()
            .map_err(|_| FolderError::NotFound)?;
        self.find_path(from, &decoded)
    }

    /// The whole path of what a model names by a relative address, whether it is there or not. None
    /// for an address of another kind, and for one that leaves the opened folder by its name alone.
    pub fn whole_uri(&self, from: &Path, written: &str) -> Option<PathBuf> {
        if scheme(written).is_some() {
            return None;
        }
        let decoded = percent_decode_str(written).decode_utf8().ok()?;
        self.whole(from, &decoded)
    }

    fn find_path(&self, from: &Path, written: &str) -> Result<PathBuf, FolderError> {
        // What leaves the folder by its name alone is refused before the disk is asked: a path can
        // be enough to wake a network drive.
        let path = self.whole(from, written).ok_or(FolderError::Outside)?;
        self.locate(&path)
    }

    /// The whole path of what is named from a real folder, whether it is there or not. None when it
    /// leaves the opened folder by its name alone.
    pub fn whole(&self, from: &Path, written: &str) -> Option<PathBuf> {
        // Many tools write the separators of Windows, wherever they run.
        let written = written.replace('\\', "/");
        let path = without_dots(&from.join(written))?;
        path.starts_with(&self.root).then_some(path)
    }

    /// The links met on the way to a path of the folder, each with where it leads, as far as the way stays in
    /// the folder: once one leads elsewhere, another file is read by the same path. The file itself is looked
    /// at each time, a folder once.
    pub fn links_to(&self, whole: &Path) -> Vec<(PathBuf, PathBuf)> {
        let steps = |path: &Path| -> Vec<PathBuf> {
            let steps = path.components().rev();
            steps.map(|it| PathBuf::from(it.as_os_str())).collect()
        };
        let (mut links, mut at) = (Vec::new(), PathBuf::new());
        // The next last.
        let mut left = steps(whole);
        while let Some(step) = left.pop() {
            match step.components().next() {
                Some(Component::Normal(name)) => at.push(name),
                Some(Component::ParentDir) => {
                    at.pop();
                    continue;
                }
                Some(root @ (Component::RootDir | Component::Prefix(_))) => {
                    at.push(root);
                    continue;
                }
                Some(Component::CurDir) | None => continue,
            }
            if !at.starts_with(&self.root) || at == self.root {
                // The root is real: no folder above it is a link. Past it, the way leads out.
                match self.root.starts_with(&at) {
                    true => continue,
                    false => break,
                }
            }
            let to = match left.is_empty() {
                true => fs::read_link(&at).ok(),
                false => self.link_of(&at),
            };
            let Some(to) = to else {
                continue;
            };
            if links.len() == MOST_LINKS {
                break;
            }
            links.push((at.clone(), to.clone()));
            at.pop();
            left.extend(steps(&to));
        }
        links
    }

    /// Where a folder leads, when it is a link.
    fn link_of(&self, folder: &Path) -> Option<PathBuf> {
        let mut known = self.links.lock().unwrap_or_else(PoisonError::into_inner);
        let known = known.entry(folder.to_owned());
        known.or_insert_with(|| fs::read_link(folder).ok()).clone()
    }

    /// The names of the files in the folder of a path, to propose one when that path is wrong. None
    /// for a folder that is not in the opened one, once links are followed.
    pub fn names_beside(&self, path: &Path) -> Vec<String> {
        let folder = path.parent().and_then(|it| fs::canonicalize(it).ok());
        let Some(folder) = folder.filter(|it| it.starts_with(&self.root)) else {
            return Vec::new();
        };
        let listing = self.list(&folder);
        let names = listing.files.iter().filter_map(|file| file.file_name());
        names
            .filter_map(|name| Some(name.to_str()?.to_owned()))
            .collect()
    }

    /// The bytes of a file of the folder, if it has no more than `most`.
    pub fn read(&self, path: &Path, most: u64) -> Result<Vec<u8>, FolderError> {
        read_at_most(&self.locate(path)?, most)
    }
}

/// The bytes of a file that was located, if it has no more than `most`.
pub(crate) fn read_at_most(real: &Path, most: u64) -> Result<Vec<u8>, FolderError> {
    let file = File::open(real)?;
    let size = file.metadata()?.len();
    if size > most {
        return Err(FolderError::TooLarge { size, most });
    }
    let mut bytes = Vec::new();
    // Asked for in one piece: a machine that does not have it says so, and is not stopped.
    let size = usize::try_from(size).unwrap_or(usize::MAX);
    let room = bytes.try_reserve_exact(size);
    room.map_err(|_| io::Error::from(io::ErrorKind::OutOfMemory))?;
    // The file may grow while it is read.
    file.take(most).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// A folder that is not entered.
pub(crate) fn is_hidden(name: &OsStr) -> bool {
    name.as_encoded_bytes().starts_with(b".")
}

/// A folder that cannot be read holds nothing. Nor does the build of a project for an engine: its models
/// are those of the scripts, and are made again.
pub(crate) fn listing_of(folder: &Path, most: usize) -> Listing {
    let mut listing = Listing::default();
    let Ok(entries) = fs::read_dir(folder) else {
        listing.unread = true;
        return listing;
    };
    for (seen, entry) in entries.enumerate() {
        if seen == most {
            return Listing {
                too_many: true,
                ..Listing::default()
            };
        }
        // The type of the entry itself: a link to a folder is not a folder here.
        let Ok((entry, kind)) = entry.and_then(|e| e.file_type().map(|kind| (e, kind))) else {
            listing.unread = true;
            continue;
        };
        if !kind.is_dir() {
            listing.files.push(entry.path());
        } else if !is_hidden(&entry.file_name()) {
            listing.folders.push(entry.path());
        }
    }
    let has_ignored = |file: &PathBuf| file.ends_with(".gitignore");
    if listing.files.iter().any(has_ignored) && engine::is_build(folder) {
        return Listing::default();
    }
    listing.files.sort();
    listing.folders.sort();
    listing
}

/// The `http` of `http://…`. A drive, `C:`, looks like one.
fn scheme(written: &str) -> Option<&str> {
    let (name, _) = written.split_once(':')?;
    let known = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.');
    (name.starts_with(|c: char| c.is_ascii_alphabetic()) && name.chars().all(known)).then_some(name)
}

/// The path with its `.` and `..` resolved by name. None when it climbs above the root.
fn without_dots(path: &Path) -> Option<PathBuf> {
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !clean.pop() {
                    return None;
                }
            }
            other => clean.push(other),
        }
    }
    Some(clean)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder that holds everything a list has to sort out. The second one is beside it.
    fn a_folder() -> (tempfile::TempDir, Folder) {
        let home = tempfile::tempdir().unwrap();
        let place = |path: &str| {
            let path = home.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "content").unwrap();
        };
        for path in [
            "opened/lamp.glb",
            "opened/notes.txt",
            "opened/seats/CHAIR.FBX",
            "opened/seats/chair.png",
            "opened/seats/old/chair.gltf",
            "opened/.kept/hidden.glb",
            "elsewhere/away.glb",
        ] {
            place(path);
        }
        fs::create_dir(home.path().join("opened/folder.glb")).unwrap();
        #[cfg(unix)]
        for (to, link) in [
            ("elsewhere", "opened/linked"),
            ("elsewhere", "opened/linked.glb"),
            ("elsewhere/away.glb", "opened/away.glb"),
            ("opened/lamp.glb", "opened/seats/lamp.glb"),
            ("nowhere.glb", "opened/seats/lost.glb"),
        ] {
            std::os::unix::fs::symlink(home.path().join(to), home.path().join(link)).unwrap();
        }
        let folder = Folder::open(&home.path().join("opened")).unwrap();
        (home, folder)
    }

    fn names(folder: &Folder, files: &[PathBuf]) -> Vec<String> {
        let from_root = |file: &PathBuf| file.strip_prefix(folder.root()).unwrap().to_owned();
        let names = files.iter().map(from_root);
        names.map(|name| name.to_str().unwrap().into()).collect()
    }

    #[test]
    fn a_folder_lists_its_models_and_nothing_else() {
        let (_home, folder) = a_folder();
        let models = folder.models();
        assert_eq!(
            names(&folder, &models.files),
            [
                "lamp.glb",
                "seats/CHAIR.FBX",
                "seats/lamp.glb",
                "seats/lost.glb",
                "seats/old/chair.gltf",
            ]
        );
        assert!(models.unread.is_empty() && !models.cut);
    }

    #[test]
    fn a_script_is_given_with_the_models_and_a_helper_is_not() {
        let (_home, folder) = a_folder();
        let write = |name: &str, text: &str| fs::write(folder.root().join(name), text).unwrap();
        write("seats/stool.kasset", "return 5");
        write("seats/feet.luau", "return ka.model({})");
        let all = folder.models_and_scripts().files;
        let all = names(&folder, &all);
        assert!(all.contains(&"seats/stool.kasset".to_owned()), "{all:?}");
        // The commands only know files of models.
        assert_eq!(all.len(), folder.models().files.len() + 1);
    }

    #[test]
    fn the_models_are_given_folder_by_folder_while_they_are_read() {
        let (_home, folder) = a_folder();
        let mut steps = folder.models_as_read();
        assert_eq!(names(&folder, &steps.next().unwrap().files), ["lamp.glb"]);
        // Only what was asked for is read.
        let not_read_yet = folder.root().join("seats/late.glb");
        fs::write(&not_read_yet, "content").unwrap();
        // A folder without a model gives a step too.
        assert!(steps.next().unwrap().files.is_empty());
        let seats = steps.next().unwrap().files;
        assert!(seats.contains(&not_read_yet), "{seats:?}");
        assert_eq!(steps.count(), 1);
    }

    #[test]
    fn a_large_folder_is_given_in_parts() {
        let home = tempfile::tempdir().unwrap();
        for index in 0..AT_ONCE + 1 {
            fs::write(home.path().join(format!("{index}.glb")), "").unwrap();
        }
        let folder = Folder::open(home.path()).unwrap();
        let parts: Vec<_> = folder.models_as_read().map(|m| m.files.len()).collect();
        assert_eq!(parts, [AT_ONCE, 1]);
        assert_eq!(folder.models().files.len(), AT_ONCE + 1);
    }

    #[test]
    fn what_is_not_seen_is_said() {
        let (_home, folder) = a_folder();
        let shallow = folder.clone().searching_at_most(100, 1).models();
        assert!(shallow.cut);
        assert_eq!(shallow.files.len(), 4);
        let small = folder.searching_at_most(1, 16).models();
        assert!(small.cut && small.files.is_empty());
    }
}
