//! The movements that a command noted, kept in the cache folder of the user so that the next one takes them
//! without running the script: see `docs/movements.md`. An entry is found by its key, before anything is run,
//! and taken only when its proof holds: each file that its runs read has the content it had, each one that
//! they looked for is still not there, with the same names beside it, each path that they found a file by
//! still leads to that file, and the model at rest has the parts that it moves, under the same paths.
//!
//! The window takes and keeps them too, by the same code: see [`ForWindow`].
//!
//! What is read there is hostile. The store bounds its bytes; each count, index and number is checked here
//! before it is used, and nothing is made past what a noting may make.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kassets_core::by_hand::is_by_hand;
use kassets_core::content::{self, Number};
use kassets_core::glam::{Quat, Vec3};
use kassets_core::motions::{Motion, Noted, Track};
use kassets_core::times;
use kassets_core::trust::{Answer, Runnable, Trust};
use kassets_core::user_cache::{self, Store};
use kassets_core::variants::VARIANTS;
use kassets_core::{Folder, Model};
use kassets_render::{Noter, Running};
use kassets_script::motions::{MOST_MOMENTS, MOST_PLACES, Runs, Unnoted, note_reading};
use kassets_script::{Asked, Files, Made, ScriptError, Stamp, Stop};

/// The folder of the movements in the cache of the user.
const KIND: &str = "motions";
/// Raised when what an entry holds changes its meaning.
const VERSION: u32 = 3;
/// All the entries together: a hinge takes about a kilobyte, a crank some tens.
const LIMIT: u64 = 64 << 20;
/// So many files in one folder are counted in a moment.
const MOST: u64 = 20_000;
/// One entry: some four hundred thousand places of parts. A movement that moves more is noted each time.
const LARGEST: u64 = 16 << 20;
/// The dates of files follow a clock that is late by at most a hundredth of a second: a file that changed
/// just before it was read may have changed just after.
const LATE: i64 = 20_000_000;
/// What is noted faster is noted again: it is not worth an entry.
const QUICKEST: Duration = Duration::from_millis(50);
/// The bytes of the files of a movement that are numbered in a second, at the least.
const NUMBERED_A_SECOND: f64 = 1e9;
/// Asks for every movement to be kept, in a build for tests alone: theirs are noted in a moment.
const KEEP_ALL: &str = "KASSETS_TEST_KEEP_ALL";

/// The movements kept for a script, with what tells this build of Kassets from another.
pub struct Kept {
    store: Arc<Store>,
    program: Arc<[u8]>,
    numbers: Arc<Numbers>,
    /// Whether what is noted in a moment is kept too.
    keeps_all: bool,
}

/// The numbers of the contents of the files, by their real paths, with the stamp each file had before it
/// was read: each is read once in a command, for all its scripts, and again once it changed.
type Numbers = Mutex<HashMap<PathBuf, (Stamp, String)>>;

/// What a movement is, and what it was asked with.
type Asking<'a> = (&'a Motion, &'a Asked);

/// The store of the user, and this build. None without a home, or a program whose file can be told from another.
type OfUser = Option<(Arc<Store>, Arc<[u8]>, Arc<Numbers>)>;

/// What the runs of a script read so far, what its run at rest read when it is known, and when they began.
type Read<'a> = (&'a Files, Option<Files>, SystemTime);

fn store(folder: PathBuf) -> Store {
    Store::new(folder, VERSION, (LIMIT, LARGEST), SystemTime::now).at_most(MOST)
}

fn variable(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

/// One for all the scripts of a process, which count its bytes once.
fn of_user() -> OfUser {
    static OF_USER: OnceLock<OfUser> = OnceLock::new();
    let of_user = OF_USER.get_or_init(|| {
        let home = variable("HOME");
        let folder = Store::folder(variable("XDG_CACHE_HOME").as_deref(), home.as_deref(), KIND)?;
        Some((Arc::new(store(folder)), program()?.into(), Arc::default()))
    });
    of_user.clone()
}

fn trust_of_user() -> Option<Trust> {
    Trust::of(
        variable("XDG_STATE_HOME").as_deref(),
        variable("HOME").as_deref(),
    )
}

/// It asks the disk.
fn is_trusted(trust: Option<&Trust>, runnable: &Runnable) -> bool {
    trust.is_some_and(|trust| matches!(trust.ask(runnable.folder()), Answer::Trusted(_)))
}

fn keeps_all() -> bool {
    cfg!(debug_assertions) && variable(KEEP_ALL).is_some()
}

impl Kept {
    /// Those of the cache of the user, for a script of a project that is trusted. None for another one, which
    /// gets nothing, and without a home or a program whose file can be told from another.
    pub fn of(runnable: &Runnable) -> Option<Self> {
        if !is_trusted(trust_of_user().as_ref(), runnable) {
            return None;
        }
        let (store, program, numbers) = of_user()?;
        Some(Self {
            store,
            program,
            numbers,
            keeps_all: keeps_all(),
        })
    }

    /// Notes a movement of `rest`, the model of `script` as asked, with `run`: what was noted before is taken
    /// from `kept` when its proof holds, with the files that its runs read, and what is noted whole is kept
    /// there. `read` says what is proven against: see [`Self::find`]; what the run at rest read, when it is
    /// known, is what an entry lists with the runs that the movement took.
    pub fn note(
        kept: Option<&Self>,
        (folder, script): (&Folder, &Path),
        (motion, asked): Asking,
        rest: &Made,
        (used, first, began): Read,
        runs: &mut Runs,
        run: impl Fn(&Asked) -> Result<(Made, Files), ScriptError> + Sync,
    ) -> Result<(Noted, Option<Files>), Unnoted> {
        let asking = (motion, asked);
        let found = kept.and_then(|kept| kept.find(folder, script, asking, rest, (used, began)));
        if let Some((noted, files)) = found {
            times::kept();
            return Ok((noted, Some(files)));
        }
        let (noted, taken, work) = note_reading(motion, rest, asked, &Stop::default(), runs, run)?;
        if let Some(kept) = kept {
            // What the model at rest and the runs that the movement took read, those of another movement too,
            // and nothing that other runs of the command did: an export from the entry lists what one without
            // it would.
            let mut read = first.unwrap_or_else(|| used.clone());
            read.also(&taken);
            // Its work, and not the time on the wall: a machine with more cores keeps what another keeps.
            let noting = (&noted, &read, began, work);
            kept.keep(folder, script, asking, rest, noting);
        }
        Ok((noted, None))
    }

    /// Those of `folder`, for the build of Kassets that `program` tells.
    #[cfg(test)]
    pub fn new(folder: PathBuf, program: Vec<u8>) -> Self {
        Self {
            store: Arc::new(store(folder)),
            program: program.into(),
            numbers: Arc::default(),
            keeps_all: true,
        }
    }

    /// The key of a movement of a script, by its real path in the project of `folder`.
    fn key(&self, folder: &Folder, script: &Path, (motion, asked): Asking) -> Vec<u8> {
        let mut key = Vec::new();
        put(&mut key, &self.program);
        put(&mut key, folder.root().as_os_str().as_bytes());
        put(&mut key, script.as_os_str().as_bytes());
        // As Rust writes them: each number to the bit, each text quoted, each map in its order.
        put(&mut key, format!("{motion:?}").as_bytes());
        put(&mut key, format!("{asked:?}").as_bytes());
        key
    }

    /// What an entry of a movement is of: the script and the name of the movement. The last one noted stands for
    /// the others, of other settings or of texts of before, in a cache that is full.
    fn thing(script: &Path, (motion, _): Asking) -> u64 {
        user_cache::number_of(&[script.as_os_str().as_bytes(), motion.name.as_bytes()])
    }

    /// What was noted of a movement of `rest`, when all that it was made from is as it was, with the files
    /// that its runs read. `used` is what the script read in this command so far, since `began`: one that
    /// its runs did not read, as another file that a link now leads to, makes it another movement.
    pub fn find(
        &self,
        folder: &Folder,
        script: &Path,
        asking: Asking,
        rest: &Made,
        (used, began): (&Files, SystemTime),
    ) -> Option<(Noted, Files)> {
        let bytes = self.store.find(
            Self::thing(script, asking),
            &self.key(folder, script, asking),
            |_| true,
        )?;
        let mut left = Left(&bytes);
        let proof = left.proof(folder.root())?;
        let noted = left.noted(&rest.reading.model)?;
        // The system follows the links as they are now, wherever they are: a link turned, made or
        // undone on the way reads another file by the same path.
        let leads = |(whole, real): &(PathBuf, PathBuf)| {
            fs::canonicalize(whole).is_ok_and(|it| it == *real)
        };
        if !left.0.is_empty()
            || !is_within(used, &proof.files)
            || !proof.files.ways.iter().all(leads)
        {
            return None;
        }
        // The disk last: it is what costs.
        let is_same = |(file, number): (&PathBuf, &String)| {
            self.number_as_read(file, used, began).as_ref() == Some(number)
        };
        let is_same = proof.files.read().zip(&proof.numbers).all(is_same);
        let is_missing = |(file, names): (&PathBuf, &String)| is_gone(folder, file, names);
        let is_missing = proof.files.missing.iter().zip(&proof.names).all(is_missing);
        (is_same && is_missing).then_some((noted, proof.files))
    }

    /// Keeps what was noted whole of a movement of `rest`, in `noting`, with what its runs read, `used`,
    /// all of it before `began`. Nothing is kept of a script that reads what cannot be proven, nor of a
    /// movement that is noted again faster than it is proven.
    pub fn keep(
        &self,
        folder: &Folder,
        script: &Path,
        asking: Asking,
        rest: &Made,
        (noted, used, began, noting): (&Noted, &Files, SystemTime, Duration),
    ) {
        let stamps = used.read().filter_map(|file| used.stamp_of(file).flatten());
        let bytes = stamps.map(|it| it.size()).sum::<u64>();
        if !is_proven(folder, used) || !(self.keeps_all || is_worth(bytes, noting)) {
            return;
        }
        let mut bytes = Vec::new();
        for list in [&used.scripts, &used.textures, &used.variants, &used.placed] {
            put_count(&mut bytes, list.len());
            for file in list {
                // One that changed while it was read may have been read either way.
                let number = self.number_as_read(file, used, began);
                let Some(number) = number.filter(|_| used.stamp_of(file).is_some()) else {
                    return;
                };
                put(&mut bytes, file.as_os_str().as_bytes());
                put(&mut bytes, number.as_bytes());
            }
        }
        put_count(&mut bytes, used.missing.len());
        for file in &used.missing {
            // A link that leads out, or a folder, is noted with them, and cannot be proven so.
            if !is_not_found(file) {
                return;
            }
            put(&mut bytes, file.as_os_str().as_bytes());
            put(&mut bytes, names_beside(folder, file).as_bytes());
        }
        put_count(&mut bytes, used.ways.len());
        for (whole, real) in &used.ways {
            put(&mut bytes, whole.as_os_str().as_bytes());
            put(&mut bytes, real.as_os_str().as_bytes());
        }
        put_noted(&mut bytes, &rest.reading.model, noted);
        let key = self.key(folder, script, asking);
        self.store.keep(Self::thing(script, asking), &key, &bytes);
    }

    /// The number of a file that is as it was since before `began`, and as the runs that read it in this
    /// command, `used`, saw it. None for one that changed meanwhile.
    fn number_as_read(&self, file: &Path, used: &Files, began: SystemTime) -> Option<String> {
        let (stamp, number) = self.number(file)?;
        let is_as_read = used.stamp_of(file).is_none_or(|read| read == Some(stamp));
        (is_as_read && is_before(file, began)).then_some(number)
    }

    /// The number of the content of a plain file, with its stamp before it was read. None for anything
    /// else, which may keep whoever opens it waiting, and for a file that changed while it was read.
    fn number(&self, file: &Path) -> Option<(Stamp, String)> {
        let stamp = Stamp::of(file)?;
        let known = lock(&self.numbers).get(file).cloned();
        if let Some(known) = known.filter(|(known, _)| *known == stamp) {
            return Some(known);
        }
        let number = content::of_file(file).ok()?;
        if Stamp::of(file)? != stamp {
            return None;
        }
        lock(&self.numbers).insert(file.to_owned(), (stamp, number.clone()));
        Some((stamp, number))
    }
}

/// What the window notes its movements with: the cache of the commands, and the same proof, by the same
/// code. A window stays open for hours: the trust is asked again for each movement, and the files are
/// numbered once for the movements of one model at rest, never taken from a rest before.
pub struct ForWindow {
    trust: Option<Trust>,
    /// The store, and this build.
    kept: Option<(Arc<Store>, Arc<[u8]>)>,
    /// The numbers of the files for the movements of one model at rest, by when its run began: as a command has
    /// them for one, and nothing of a model that was read before.
    numbers: Mutex<Option<(SystemTime, Arc<Numbers>)>>,
    keeps_all: bool,
}

impl ForWindow {
    /// Those of the user, as the commands find them.
    pub fn of_user() -> Self {
        Self {
            trust: trust_of_user(),
            kept: of_user().map(|(store, program, _)| (store, program)),
            numbers: Mutex::default(),
            keeps_all: keeps_all(),
        }
    }

    /// Those of `folder`, for the build that `program` tells, in a project that `trust` trusts.
    #[cfg(test)]
    pub fn new(trust: Option<Trust>, folder: PathBuf, program: Vec<u8>) -> Self {
        Self {
            trust,
            kept: Some((Arc::new(store(folder)), program.into())),
            numbers: Mutex::default(),
            keeps_all: true,
        }
    }

    /// None for texts that were typed and not saved, which no command runs, and in a project that is not
    /// trusted. `began` is when the run of its model at rest did.
    fn kept(&self, script: &Runnable, began: SystemTime) -> Option<Kept> {
        if !script.typed().is_empty() || !is_trusted(self.trust.as_ref(), script) {
            return None;
        }
        let (store, program) = self.kept.clone()?;
        let mut numbers = lock(&self.numbers);
        let (_, numbers) = match numbers.take_if(|(of, _)| *of == began) {
            Some(same) => numbers.insert(same),
            None => numbers.insert((began, Arc::default())),
        };
        Some(Kept {
            store,
            program,
            numbers: numbers.clone(),
            keeps_all: self.keeps_all,
        })
    }
}

impl Noter for ForWindow {
    fn note(
        &self,
        (script, motion, asked): (&Runnable, &Motion, &Asked),
        (rest, (read, began)): (&Made, (&Files, SystemTime)),
        runs: &mut Runs,
        run: &Running<'_>,
    ) -> Result<Noted, Unnoted> {
        let kept = self.kept(script, began);
        let of = (script.folder(), script.path());
        // What the run at rest read, as a command that notes this movement alone.
        let read = (read, Some(read.clone()), began);
        let (noted, _) = Kept::note(kept.as_ref(), of, (motion, asked), rest, read, runs, run)?;
        Ok(noted)
    }
}

fn lock<T>(it: &Mutex<T>) -> MutexGuard<'_, T> {
    it.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether a movement is worth an entry: not one that is noted in a moment, nor one whose files, of so
/// many `bytes`, take longer to number than it takes to note it.
fn is_worth(bytes: u64, noting: Duration) -> bool {
    let numbering = Duration::from_secs_f64(bytes as f64 / NUMBERED_A_SECOND);
    noting >= QUICKEST && numbering < noting
}

/// This build: its version and its commit as CI gives them, and the size, the dates and the place on the
/// disk of its file, which tell two builds of development apart: a copy keeps the date of a change of
/// its content, never that of its own writing. None when its file cannot be asked.
pub fn program() -> Option<Vec<u8>> {
    let about = fs::metadata(std::env::current_exe().ok()?).ok()?;
    let mut program = Vec::new();
    for said in [
        option_env!("KASSETS_VERSION"),
        option_env!("KASSETS_COMMIT"),
        Some(env!("CARGO_PKG_VERSION")),
    ] {
        put(&mut program, said.unwrap_or_default().as_bytes());
    }
    for number in [about.dev(), about.ino(), about.len()] {
        program.extend(number.to_le_bytes());
    }
    for number in [
        about.mtime(),
        about.mtime_nsec(),
        about.ctime(),
        about.ctime_nsec(),
    ] {
        program.extend(number.to_le_bytes());
    }
    Some(program)
}

/// Whether all that the runs of a script depend on is in what it read: `ka.file` looks for pictures by their
/// names, and for the records of the exports, in folders that are not listed there; the text of a variant or
/// of places that is missing is said with what the others beside it hold. A variant that is a link is
/// refused, but numbered by what it leads to: put a file in its place, and it is read. Files found by more
/// paths than there are files are not kept: an entry that is read holds no more.
fn is_proven(folder: &Folder, used: &Files) -> bool {
    let variants = folder.root().join(VARIANTS);
    let is_said_of_others = |file: &PathBuf| is_by_hand(file) || file.starts_with(&variants);
    let is_link = |file: &PathBuf| fs::symlink_metadata(file).is_ok_and(|it| it.is_symlink());
    used.models.is_empty()
        && used.project.is_none()
        && used.has_all_missing()
        && !used.missing.iter().any(is_said_of_others)
        && !used.variants.iter().any(is_link)
        && used.ways.len() <= used.read().count()
}

/// Whether what the script read in this command is among what the runs of a movement read.
fn is_within(used: &Files, kept: &Files) -> bool {
    let is_kept = |file: &PathBuf| kept.read().any(|it| it == file);
    let is_missing = |file: &PathBuf| kept.missing.contains(file);
    used.models.is_empty()
        && used.project.is_none()
        && used.read().all(is_kept)
        && used.missing.iter().all(is_missing)
}

/// Whether a file that was looked for is still not there, with the same names beside it, which a script
/// may be told.
fn is_gone(folder: &Folder, file: &Path, names: &str) -> bool {
    is_not_found(file) && names_beside(folder, file) == names
}

fn is_not_found(file: &Path) -> bool {
    let found = fs::canonicalize(file).map_err(|error| error.kind());
    found == Err(io::ErrorKind::NotFound)
}

/// A number for the names beside a file, as a script that does not find it is told of them.
fn names_beside(folder: &Folder, file: &Path) -> String {
    let mut number = Number::default();
    for name in folder.names_beside(file) {
        number.add(name.as_bytes());
        number.add(&[0]);
    }
    number.digits()
}

/// Whether the content of a file is as it was since before `began`.
fn is_before(file: &Path, began: SystemTime) -> bool {
    let Ok(about) = fs::metadata(file) else {
        return false;
    };
    // The date of the last change of any kind: a file put in the place of another one keeps the date it was
    // written at, not this one.
    let changed = about.ctime().saturating_mul(1_000_000_000);
    let changed = changed.saturating_add(about.ctime_nsec());
    let began = began
        .duration_since(UNIX_EPOCH)
        .map_or(0, |it| it.as_nanos());
    i128::from(changed.saturating_add(LATE)) < began as i128
}

/// The moments, then the pieces that stay, then the tracks, each part with its path in the model at rest.
/// Each number as its bits.
pub(crate) fn put_noted(to: &mut Vec<u8>, model: &Model, noted: &Noted) {
    put_count(to, model.parts.len());
    put_count(to, noted.times.len());
    to.extend(noted.times.iter().flat_map(|it| it.to_bits().to_le_bytes()));
    put_count(to, noted.values.len());
    to.extend(
        noted
            .values
            .iter()
            .flat_map(|it| it.to_bits().to_le_bytes()),
    );
    put_count(to, noted.stays.len());
    for part in &noted.stays {
        put_part(to, model, *part);
    }
    put_count(to, noted.tracks.len());
    for track in &noted.tracks {
        put_part(to, model, track.part);
        let translations = track.translations.iter().map(|it| it.to_array());
        let rotations = track.rotations.iter().map(|it| it.to_array());
        let scales = track.scales.iter().map(|it| it.to_array());
        put_count(to, track.translations.len());
        to.extend(
            translations
                .flatten()
                .flat_map(|it| it.to_bits().to_le_bytes()),
        );
        put_count(to, track.rotations.len());
        to.extend(
            rotations
                .flatten()
                .flat_map(|it| it.to_bits().to_le_bytes()),
        );
        put_count(to, track.scales.len());
        to.extend(scales.flatten().flat_map(|it| it.to_bits().to_le_bytes()));
    }
}

fn put_part(to: &mut Vec<u8>, model: &Model, part: usize) {
    put_count(to, part);
    put(to, model.part_path(part).as_bytes());
}

fn put(to: &mut Vec<u8>, bytes: &[u8]) {
    put_count(to, bytes.len());
    to.extend(bytes);
}

/// One that is too large for its place makes an entry that is not read.
fn put_count(to: &mut Vec<u8>, count: usize) {
    to.extend(u32::try_from(count).unwrap_or(u32::MAX).to_le_bytes());
}

/// What the runs of a movement read, with the number of the content of each file in the order of
/// [`Files::read`], what they did not find, with the number of the names beside each, and the paths that
/// they found a file by that are not its real one.
pub(crate) struct Proof {
    files: Files,
    numbers: Vec<String>,
    names: Vec<String>,
}

/// What is left to read of an entry.
pub(crate) struct Left<'a>(pub(crate) &'a [u8]);

impl<'a> Left<'a> {
    fn some<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (some, left) = self.0.split_first_chunk()?;
        self.0 = left;
        Some(*some)
    }

    fn count(&mut self) -> Option<usize> {
        self.some().map(|it| u32::from_le_bytes(it) as usize)
    }

    fn text(&mut self) -> Option<&'a [u8]> {
        let length = self.count()?;
        let (text, left) = self.0.split_at_checked(length)?;
        self.0 = left;
        Some(text)
    }

    /// A path in the project of `root`: nothing out of it is opened because an entry says so.
    fn path(&mut self, root: &Path) -> Option<PathBuf> {
        let path = PathBuf::from(OsStr::from_bytes(self.text()?));
        let is_down = |it: Component| matches!(it, Component::RootDir | Component::Normal(_));
        let is_inside = path.starts_with(root) && path.components().all(is_down);
        is_inside.then_some(path)
    }

    fn number(&mut self) -> Option<String> {
        String::from_utf8(self.text()?.to_vec()).ok()
    }

    /// A list of so many as it says. Nothing is asked for in advance: a count may be any number, and each
    /// one takes some bytes.
    fn list<T>(&mut self, mut each: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let mut all = Vec::new();
        for _ in 0..self.count()? {
            all.push(each(self)?);
        }
        Some(all)
    }

    /// What the runs of a movement of the project of `root` read.
    pub(crate) fn proof(&mut self, root: &Path) -> Option<Proof> {
        let mut numbers = Vec::new();
        let mut lists = [(); 4].map(|()| Vec::new());
        for list in &mut lists {
            for (file, number) in self.list(|left| Some((left.path(root)?, left.number()?)))? {
                list.push(file);
                numbers.push(number);
            }
        }
        let [scripts, textures, variants, placed] = lists;
        let (missing, names) = self
            .list(|left| Some((left.path(root)?, left.number()?)))?
            .into_iter()
            .unzip();
        let ways = self.list(|left| Some((left.path(root)?, left.path(root)?)))?;
        let files = Files {
            scripts,
            textures,
            variants,
            placed,
            missing,
            ways,
            ..Files::default()
        };
        // Each path is asked of the disk: no more of them than files, as an entry that is kept holds.
        if files.ways.len() > files.read().count() {
            return None;
        }
        Some(Proof {
            files,
            numbers,
            names,
        })
    }

    fn finite<const N: usize>(&mut self) -> Option<[f32; N]> {
        let mut numbers = [0.0; N];
        for number in &mut numbers {
            *number = f32::from_bits(u32::from_le_bytes(self.some()?));
        }
        numbers.iter().all(|it| it.is_finite()).then_some(numbers)
    }

    /// A part of `model` that has the path it had.
    fn part(&mut self, model: &Model) -> Option<usize> {
        let part = self.count()?;
        let path = self.text()?;
        let is_same = part < model.parts.len() && model.part_path(part).as_bytes() == path;
        is_same.then_some(part)
    }

    /// What was noted, of the parts of `model`, if it could be: as many moments as a noting makes at most,
    /// in their order, and the parts in theirs.
    pub(crate) fn noted(&mut self, model: &Model) -> Option<Noted> {
        if self.count()? != model.parts.len() {
            return None;
        }
        let times = self.list(|left| Some(left.finite::<1>()?[0]))?;
        let moments = times.len();
        let values = self.list(|left| {
            let value = f64::from_bits(u64::from_le_bytes(left.some()?));
            value.is_finite().then_some(value)
        })?;
        if !(2..=MOST_MOMENTS + 1).contains(&moments)
            || values.len() != moments
            || !times.windows(2).all(|two| two[0] < two[1])
        {
            return None;
        }
        let stays = self.list(|left| left.part(model))?;
        let mut places = 0;
        let tracks = self.list(|left| {
            let part = left.part(model)?;
            places += moments;
            if places > MOST_PLACES {
                return None;
            }
            let translations = left.list(|left| Some(Vec3::from_array(left.finite()?)))?;
            let rotations = left.list(|left| Some(Quat::from_array(left.finite()?)))?;
            let scales = left.list(|left| Some(Vec3::from_array(left.finite()?)))?;
            let is_whole = translations.len() == moments
                && rotations.len() == moments
                && (scales.len() == 1 || scales.len() == moments);
            is_whole.then_some(Track {
                part,
                translations,
                rotations,
                scales,
            })
        })?;
        let goes_up = |one: &usize, other: &usize| one < other;
        let parts = tracks.iter().map(|it| it.part).collect::<Vec<_>>();
        let are_in_order = stays.is_sorted_by(goes_up) && parts.is_sorted_by(goes_up);
        are_in_order.then_some(Noted {
            times,
            values,
            tracks,
            stays,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::thread;
    use std::time::Instant;

    use kassets_core::Limits;
    use kassets_render::{Loader, Noting, Scripts, With};
    use kassets_script::Given;
    use kassets_script::motions::note;

    use super::*;
    use crate::script::Script;

    /// A crank, whose pivot goes round: many moments, and parts that do not move.
    const CRANK: &str = "return ka.model({ version = 1,
        settings = { ka.angle('turn', 0, { min = 0, max = 360 }) },
        motions = { ka.motion('turn', 'turn', 0, 360, { seconds = 2 }) },
        make = function(s)
            local arm = ka.part('arm', { ka.box(0.3, 0.05, 0.05):move(0.15, 0, 0) }):move(0.2, 0, 0):turn('z', s.turn)
            return ka.part('frame', { ka.part('post', { ka.box(0.1, 1, 0.1) }), arm:move(0, 1, 0) })
        end })";

    /// A hatch whose runs read ratio.luau up to `open = 90`, which the model at rest, at 0, does not: `close`
    /// takes what `open` ran, and `swing` nothing of it.
    const HATCH: &str = "return ka.model({ version = 1,
        settings = { ka.angle('open', 0, { min = 0, max = 180 }) },
        motions = {
            ka.motion('open', 'open', 0, 90, { seconds = 1 }),
            ka.motion('close', 'open', 90, 0, { seconds = 1 }),
            ka.motion('swing', 'open', 100, 180, { seconds = 1 }),
        },
        make = function(s)
            local k = if s.open > 0 and s.open <= 90 then require('./ratio.luau') else 1
            local lid = ka.part('lid', { ka.box(1, 0.04, 1):move(0, 0, 0.5) }):turn('x', -s.open * k)
            return ka.part('hatch', { ka.part('frame', { ka.box(1.1, 0.3, 0.05) }), lid:move(0, 0.32, -0.5) })
        end })";

    /// A project with these files, written long enough before they are run for their dates to say so.
    fn project_of(files: &[(&str, &str)]) -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join("kassets.toml"), "").unwrap();
        for (name, text) in files {
            let path = home.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        thread::sleep(Duration::from_millis(100));
        home
    }

    /// A project with a crank.
    fn project() -> tempfile::TempDir {
        project_of(&[("crank.kasset", CRANK)])
    }

    /// The crank as a command opens it, with its movement and its model at rest.
    fn crank(home: &Path, cache: &Path, program: &[u8]) -> (Script, Motion, Made) {
        let script = Script::named(&home.join("crank.kasset"), None).unwrap();
        let script = script.kept_in(Kept::new(cache.to_owned(), program.to_vec()));
        let (rest, _) = script.run(&Asked::default()).unwrap();
        (script, rest.motions[0].clone(), rest)
    }

    /// The hatch as a command opens it, with its model at rest.
    fn hatch(home: &Path, cache: &Path) -> (Script, Made) {
        let script = Script::named(&home.join("hatch.kasset"), None).unwrap();
        let script = script.kept_in(Kept::new(cache.to_owned(), b"one".to_vec()));
        let (rest, _) = script.run(&Asked::default()).unwrap();
        (script, rest)
    }

    /// What the cache gives of the movement of the crank, without noting it.
    fn found(script: &Script, motion: &Motion, rest: &Made) -> Option<(Noted, Files)> {
        let kept = script.kept()?;
        let asking = (motion, &Asked::default());
        let used = script.used();
        kept.find(
            script.folder(),
            script.path(),
            asking,
            rest,
            (&used, SystemTime::now()),
        )
    }

    /// The movement of the crank, noted without the cache.
    fn noted(script: &Script, motion: &Motion, rest: &Made, asked: &Asked) -> Noted {
        let run = |asked: &Asked| script.run(asked).map(|(made, _)| made);
        let runs = &mut Runs::new(1);
        note(motion, rest, asked, &Stop::default(), runs, run).unwrap()
    }

    /// Keeps for the movement of the crank an entry whose runs read the scripts of `read`, and nothing
    /// else, with what was noted of it.
    fn forge(script: &Script, motion: &Motion, rest: &Made, read: &[(&Path, String)]) {
        let noted = noted(script, motion, rest, &Asked::default());
        let mut bytes = Vec::new();
        put_count(&mut bytes, read.len());
        for (file, number) in read {
            put(&mut bytes, file.as_os_str().as_bytes());
            put(&mut bytes, number.as_bytes());
        }
        // No texture, variant, placed text, missing file nor link.
        for _ in 0..5 {
            put_count(&mut bytes, 0);
        }
        put_noted(&mut bytes, &rest.reading.model, &noted);
        let kept = script.kept().unwrap();
        let asking = (motion, &Asked::default());
        let key = kept.key(script.folder(), script.path(), asking);
        assert!(
            kept.store
                .keep(Kept::thing(script.path(), asking), &key, &bytes)
        );
    }

    /// How many entries the cache holds.
    fn entries(cache: &Path) -> usize {
        let entries = fs::read_dir(cache.join(VERSION.to_string()))
            .into_iter()
            .flatten();
        entries.count()
    }

    /// What files list, without how they were on the disk.
    fn listed(files: &Files) -> Files {
        Files {
            stamps: Vec::new(),
            ..files.clone()
        }
    }

    /// A state folder where the project of `root` is trusted, or not any more.
    fn trusting(root: &Path) -> tempfile::TempDir {
        let state = tempfile::tempdir().unwrap();
        trust(state.path(), root);
        state
    }

    fn trust_in(state: &Path) -> Option<Trust> {
        Trust::of(Some(state.as_os_str()), Some(state.as_os_str()))
    }

    fn trust(state: &Path, root: &Path) {
        let trust = trust_in(state).unwrap();
        let Answer::Not(question) = trust.ask(&Folder::open(root).unwrap()) else {
            panic!("it is trusted already");
        };
        trust.trust(&question).unwrap();
    }

    /// The noter of the window, which counts the runs of the movements. With `forgets`, the project is taken
    /// from the list of the trusted ones once its model at rest is run, before anything is looked for.
    struct Counted {
        window: ForWindow,
        runs: Arc<AtomicUsize>,
        forgets: Option<(Trust, PathBuf)>,
        /// A file that somebody writes again at the same moment, with this text.
        writes: Option<(PathBuf, String)>,
    }

    impl Noter for Counted {
        fn note(
            &self,
            of: (&Runnable, &Motion, &Asked),
            rest: (&Made, (&Files, SystemTime)),
            runs: &mut Runs,
            run: &Running<'_>,
        ) -> Result<Noted, Unnoted> {
            if let Some((trust, root)) = &self.forgets {
                trust.remove(root).unwrap();
            }
            if let Some((file, text)) = &self.writes {
                fs::write(file, text).unwrap();
            }
            let counted = |asked: &Asked| {
                self.runs.fetch_add(1, Ordering::Relaxed);
                run(asked)
            };
            self.window.note(of, rest, runs, &counted)
        }
    }

    /// The window of `state`, with the cache of `cache`, whose runs of movements are counted in `runs`.
    fn window(state: &Path, cache: &Path, runs: &Arc<AtomicUsize>) -> Counted {
        Counted {
            window: ForWindow::new(trust_in(state), cache.to_owned(), b"one".to_vec()),
            runs: runs.clone(),
            forgets: None,
            writes: None,
        }
    }

    /// Until `what` gives something.
    fn waited<T>(mut what: impl FnMut() -> Option<T>) -> T {
        let until = Instant::now() + Duration::from_secs(120);
        loop {
            if let Some(it) = what() {
                return it;
            }
            assert!(Instant::now() < until, "nothing came");
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// The crank opened in a window of `state`, whose movement is noted by `noter`: what it became.
    fn in_window(home: &Path, state: &Path, noter: Counted) -> Noted {
        let scripts = Scripts::new(trust_in(state));
        scripts.note_with(Arc::new(noter));
        let loader = Loader::with_scripts(Limits::default(), 1 << 30, scripts, || {}).unwrap();
        let folder = Folder::open(home).unwrap();
        loader.ask(
            &folder,
            &folder.root().join("crank.kasset"),
            &With::default(),
        );
        let loaded = waited(|| loader.take()).unwrap();
        loader.note(&loaded);
        let noting = waited(|| {
            let noting = loaded.noting("turn").unwrap();
            (!matches!(noting, Noting::Waits | Noting::Coming)).then_some(noting)
        });
        let Noting::Noted(noted) = noting else {
            panic!("{noting:?}");
        };
        (*noted).clone()
    }

    /// The bytes of the entry of the movement of the crank.
    fn entry(script: &Script, motion: &Motion) -> Vec<u8> {
        let kept = script.kept().unwrap();
        let asking = (motion, &Asked::default());
        let key = kept.key(script.folder(), script.path(), asking);
        let thing = Kept::thing(script.path(), asking);
        kept.store.find(thing, &key, |_| true).unwrap()
    }

    #[test]
    fn a_model_opened_after_validate_plays_its_movements_at_once() {
        let (home, cache) = (project(), tempfile::tempdir().unwrap());
        let state = trusting(home.path());
        // As `ka validate` notes it.
        let (script, motion, rest) = crank(home.path(), cache.path(), b"one");
        let noted = script.note(&motion, &rest, &Asked::default(), &mut Runs::new(1));
        let noted = noted.unwrap();
        assert_eq!(entries(cache.path()), 1);

        let runs = Arc::default();
        let shown = in_window(
            home.path(),
            state.path(),
            window(state.path(), cache.path(), &runs),
        );
        assert_eq!(
            runs.load(Ordering::Relaxed),
            0,
            "the movement was run again"
        );
        assert_eq!(format!("{shown:?}"), format!("{noted:?}"));
    }

    #[test]
    fn movements_noted_in_the_window_are_taken_by_the_next_command() {
        let home = project();
        let state = trusting(home.path());
        let (cache, alone) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let runs = Arc::default();
        let shown = in_window(
            home.path(),
            state.path(),
            window(state.path(), cache.path(), &runs),
        );
        assert!(runs.load(Ordering::Relaxed) > 0);
        assert_eq!(entries(cache.path()), 1);

        let (script, motion, rest) = crank(home.path(), cache.path(), b"one");
        let (taken, files) = found(&script, &motion, &rest).unwrap();
        assert_eq!(format!("{taken:?}"), format!("{shown:?}"));
        // To the byte what a command that noted it alone keeps, and lists.
        let (command, _, rest) = crank(home.path(), alone.path(), b"one");
        command
            .note(&motion, &rest, &Asked::default(), &mut Runs::new(1))
            .unwrap();
        assert_eq!(entry(&script, &motion), entry(&command, &motion));
        assert_eq!(listed(&files), listed(&command.used()));
    }

    #[test]
    fn an_untrusted_project_keeps_no_movement_in_the_window() {
        let home = project();
        let state = trusting(home.path());
        let root = Folder::open(home.path()).unwrap().root().to_owned();
        let forgotten = |cache: &Path, runs: &Arc<AtomicUsize>| Counted {
            forgets: Some((trust_in(state.path()).unwrap(), root.clone())),
            ..window(state.path(), cache, runs)
        };
        // Its scripts ran, and it is not trusted any more when what they noted would be kept.
        let (cache, runs) = (tempfile::tempdir().unwrap(), Arc::default());
        in_window(home.path(), state.path(), forgotten(cache.path(), &runs));
        assert!(runs.load(Ordering::Relaxed) > 0);
        assert_eq!(entries(cache.path()), 0, "it was kept");

        // Nor is what a command kept taken.
        trust(state.path(), &root);
        let (script, motion, rest) = crank(home.path(), cache.path(), b"one");
        let noted = script.note(&motion, &rest, &Asked::default(), &mut Runs::new(1));
        noted.unwrap();
        assert_eq!(entries(cache.path()), 1);
        let runs = Arc::default();
        in_window(home.path(), state.path(), forgotten(cache.path(), &runs));
        assert!(runs.load(Ordering::Relaxed) > 0, "it was taken");
    }

    /// The model at rest is the one of a text that is not there any more.
    #[test]
    fn a_script_changed_once_its_model_is_shown_is_neither_taken_nor_kept() {
        let home = project();
        let state = trusting(home.path());
        let cache = tempfile::tempdir().unwrap();
        let (script, motion, rest) = crank(home.path(), cache.path(), b"one");
        let noted = script.note(&motion, &rest, &Asked::default(), &mut Runs::new(1));
        noted.unwrap();
        assert_eq!(entries(cache.path()), 1);
        let runs = Arc::default();
        let changed = Counted {
            writes: Some((
                home.path().join("crank.kasset"),
                format!("{CRANK}\n-- Once more.\n"),
            )),
            ..window(state.path(), cache.path(), &runs)
        };
        in_window(home.path(), state.path(), changed);
        assert!(runs.load(Ordering::Relaxed) > 0, "it was taken");
        assert_eq!(entries(cache.path()), 1, "it was kept");
    }

    #[test]
    fn what_is_read_back_plays_as_what_was_noted() {
        let (home, cache) = (project(), tempfile::tempdir().unwrap());
        let (script, motion, rest) = crank(home.path(), cache.path(), b"one");
        let noted = script.note(&motion, &rest, &Asked::default(), &mut Runs::new(1));
        let noted = noted.unwrap();
        assert!(noted.times.len() > 5, "{}", noted.times.len());

        // Another command.
        let (again, _, rest) = crank(home.path(), cache.path(), b"one");
        let (read, files) = found(&again, &motion, &rest).unwrap();
        assert_eq!(listed(&files), listed(&again.used()));
        // To the bit: a zero under a minus is written so, and a NaN would not be equal.
        assert_eq!(format!("{read:?}"), format!("{noted:?}"));
        for step in 0..=250 {
            let at = step as f32 / 100.0 - 0.25;
            let places = |noted: &Noted| format!("{:?}", noted.at(at).collect::<Vec<_>>());
            assert_eq!(places(&read), places(&noted), "{at}");
        }
        let became = [Some(0), Some(1), Some(2)];
        let clip = |noted: &Noted| format!("{:?}", noted.of_parts(&became));
        assert_eq!(clip(&read), clip(&noted));
    }

    #[test]
    fn another_version_of_kassets_notes_it_again() {
        let (home, cache) = (project(), tempfile::tempdir().unwrap());
        let noted_by = |program: &[u8]| {
            let (script, motion, rest) = crank(home.path(), cache.path(), program);
            let was_kept = found(&script, &motion, &rest).is_some();
            let noted = script.note(&motion, &rest, &Asked::default(), &mut Runs::new(1));
            (was_kept, noted.unwrap())
        };
        let (was_kept, first) = noted_by(b"one");
        assert!(!was_kept);
        let (was_kept, same) = noted_by(b"one");
        assert!(was_kept);
        assert_eq!(same, first);
        let (was_kept, other) = noted_by(b"two");
        assert!(!was_kept, "another build finds nothing of the one before");
        assert_eq!(other, first);
        // What each one noted is kept beside the other.
        assert!(noted_by(b"two").0);
        assert!(noted_by(b"one").0);
    }

    #[test]
    fn a_file_changed_while_it_was_noted_is_not_kept() {
        let (home, cache) = (project(), tempfile::tempdir().unwrap());
        let (script, motion, rest) = crank(home.path(), cache.path(), b"one");
        let asked = Asked::default();
        let noted = noted(&script, &motion, &rest, &asked);
        let kept = script.kept().unwrap();
        let keep = |used: &Files, began: SystemTime| {
            let noting = (&noted, used, began, Duration::from_secs(1));
            kept.keep(
                script.folder(),
                script.path(),
                (&motion, &asked),
                &rest,
                noting,
            );
        };
        // Read with one text, numbered with another of as many bytes, under dates that say nothing of it:
        // a clock or a disk that is late.
        let read = script.used();
        fs::write(script.path(), CRANK.replace("0.3", "0.4")).unwrap();
        thread::sleep(Duration::from_millis(100));
        let later = SystemTime::now() + Duration::from_secs(3600);
        keep(&read, later);
        assert_eq!(entries(cache.path()), 0, "the stamp changed");

        // Read and numbered as it is, but changed after the script first ran.
        let (again, _, _) = crank(home.path(), cache.path(), b"one");
        keep(&again.used(), UNIX_EPOCH + Duration::from_secs(1));
        assert_eq!(entries(cache.path()), 0, "its date comes after");
        keep(&again.used(), SystemTime::now());
        assert_eq!(entries(cache.path()), 1);
    }

    #[test]
    fn a_file_changed_since_the_model_at_rest_was_read_is_not_taken() {
        let (home, cache) = (project(), tempfile::tempdir().unwrap());
        // This command read it first.
        let (early, motion, rest) = crank(home.path(), cache.path(), b"one");
        let path = early.path().to_owned();
        fs::write(&path, CRANK.replace("0.3", "0.4")).unwrap();
        thread::sleep(Duration::from_millis(100));
        // Another one keeps the movement of the new text.
        let (late, _, late_rest) = crank(home.path(), cache.path(), b"one");
        let noted = late.note(&motion, &late_rest, &Asked::default(), &mut Runs::new(1));
        noted.unwrap();
        assert_eq!(entries(cache.path()), 1);
        assert!(found(&late, &motion, &late_rest).is_some());
        // The first one's model at rest is of the old text: the movement of the new one is not its own.
        assert!(found(&early, &motion, &rest).is_none());
    }

    #[test]
    fn a_path_out_of_the_project_is_never_opened() {
        let (home, cache) = (project(), tempfile::tempdir().unwrap());
        let out = tempfile::tempdir().unwrap();
        let away = out.path().canonicalize().unwrap().join("away.luau");
        fs::write(&away, "return 1").unwrap();
        thread::sleep(Duration::from_millis(100));
        let (script, motion, rest) = crank(home.path(), cache.path(), b"one");
        let number = |file: &Path| content::of_file(file).unwrap();
        let read = [
            (script.path(), number(script.path())),
            (away.as_path(), number(&away)),
        ];
        forge(&script, &motion, &rest, &read);
        let (again, _, rest) = crank(home.path(), cache.path(), b"one");
        assert!(found(&again, &motion, &rest).is_none());
        // The same entry, of what is in the project, is taken: only the path out refuses it.
        forge(&script, &motion, &rest, &read[..1]);
        assert!(found(&again, &motion, &rest).is_some());
    }

    #[test]
    fn a_pipe_is_never_opened() {
        let (home, cache) = (project(), tempfile::tempdir().unwrap());
        let (script, motion, rest) = crank(home.path(), cache.path(), b"one");
        let pipe = script.folder().root().join("pipe.luau");
        let made = Command::new("mkfifo").arg(&pipe).status().unwrap();
        assert!(made.success());
        let number = content::of_file(script.path()).unwrap();
        let read = [(script.path(), number), (pipe.as_path(), "0".repeat(64))];
        forge(&script, &motion, &rest, &read);
        let (home, cache) = (home.path().to_owned(), cache.path().to_owned());
        let (said, heard) = mpsc::channel();
        // Left to itself: one that waits for ever would keep the test waiting too.
        thread::spawn(move || {
            let (again, motion, rest) = crank(&home, &cache, b"one");
            let _ = said.send(found(&again, &motion, &rest).is_none());
        });
        let is_none = heard.recv_timeout(Duration::from_secs(30));
        assert_eq!(is_none, Ok(true), "a pipe was opened");
    }

    #[test]
    fn a_link_turned_to_another_file_notes_it_again() {
        let hinged = CRANK.replace("s.turn)", "s.turn * require('./hinge.luau'))");
        let home = project_of(&[
            ("crank.kasset", hinged.as_str()),
            ("one.luau", "return 1.0"),
            ("two.luau", "return 0.5"),
        ]);
        let cache = tempfile::tempdir().unwrap();
        let hinge = home.path().join("hinge.luau");
        symlink("one.luau", &hinge).unwrap();
        let (script, motion, rest) = crank(home.path(), cache.path(), b"one");
        script
            .note(&motion, &rest, &Asked::default(), &mut Runs::new(1))
            .unwrap();
        let (again, _, rest) = crank(home.path(), cache.path(), b"one");
        assert!(found(&again, &motion, &rest).is_some());
        // Both files are as they were: only what the script read tells it.
        fs::remove_file(&hinge).unwrap();
        symlink("two.luau", &hinge).unwrap();
        let (turned, _, rest) = crank(home.path(), cache.path(), b"one");
        assert!(found(&turned, &motion, &rest).is_none());
    }

    #[test]
    fn a_link_turned_to_another_file_that_the_runs_alone_read_notes_it_again() {
        // The model at rest, at 0, goes through neither link.
        let through =
            "if s.turn > 0 then require('./hinge.luau') * require('./lib/ratio.luau') else 1";
        let hinged = CRANK.replace("s.turn)", &format!("s.turn * ({through}))"));
        let home = project_of(&[
            ("crank.kasset", hinged.as_str()),
            ("one.luau", "return 1.0"),
            ("two.luau", "return 0.5"),
            ("one/ratio.luau", "return 1.0"),
            ("two/ratio.luau", "return 0.5"),
        ]);
        let (root, cache) = (home.path(), tempfile::tempdir().unwrap());
        symlink("one.luau", root.join("hinge.luau")).unwrap();
        symlink("one", root.join("lib")).unwrap();
        let (script, motion, rest) = crank(root, cache.path(), b"one");
        script
            .note(&motion, &rest, &Asked::default(), &mut Runs::new(1))
            .unwrap();
        // A link to a file, then one to a folder, whose files are as they were.
        for (link, other) in [("hinge.luau", "two.luau"), ("lib", "two")] {
            let link = root.join(link);
            let was = fs::read_link(&link).unwrap();
            fs::remove_file(&link).unwrap();
            symlink(other, &link).unwrap();
            let (turned, _, rest) = crank(root, cache.path(), b"one");
            assert!(found(&turned, &motion, &rest).is_none(), "{link:?}");
            fs::remove_file(&link).unwrap();
            symlink(was, &link).unwrap();
            let (back, _, rest) = crank(root, cache.path(), b"one");
            assert!(found(&back, &motion, &rest).is_some(), "{link:?}");
        }
    }

    /// A crank whose runs alone read `knob`, which the model at rest, at 0, does not.
    fn knobbed(knob: &str) -> String {
        let through = format!("if s.turn > 0 then require('./{knob}') else 1");
        CRANK.replace("s.turn)", &format!("s.turn * ({through}))"))
    }

    #[test]
    fn a_link_above_the_project_turned_on_the_way_of_an_absolute_link_notes_it_again() {
        let crank_text = knobbed("knob.luau");
        let home = project_of(&[
            ("crank.kasset", crank_text.as_str()),
            ("one/knob.luau", "return 1.0"),
            ("two/knob.luau", "return 0.5"),
        ]);
        let (root, cache) = (home.path(), tempfile::tempdir().unwrap());
        // The project opened under a folder that is a link, as a shell that keeps its links writes it.
        let above = tempfile::tempdir().unwrap();
        let alias = above.path().join("alias");
        symlink(root, &alias).unwrap();
        let select = root.join("sel");
        symlink("one", &select).unwrap();
        symlink(alias.join("sel/knob.luau"), root.join("knob.luau")).unwrap();
        let (script, motion, rest) = crank(root, cache.path(), b"one");
        script
            .note(&motion, &rest, &Asked::default(), &mut Runs::new(1))
            .unwrap();
        // The link that is read first is as it was: the one after it, met through the folder above, is not.
        fs::remove_file(&select).unwrap();
        symlink("two", &select).unwrap();
        let (turned, _, rest) = crank(root, cache.path(), b"one");
        assert!(found(&turned, &motion, &rest).is_none());
        fs::remove_file(&select).unwrap();
        symlink("one", &select).unwrap();
        let (back, _, rest) = crank(root, cache.path(), b"one");
        assert!(found(&back, &motion, &rest).is_some());
    }

    #[test]
    fn a_folder_that_becomes_a_link_notes_it_again() {
        let crank_text = knobbed("a/b/knob.luau");
        let home = project_of(&[
            ("crank.kasset", crank_text.as_str()),
            ("x/knob.luau", "return 1.0"),
            ("s/x/knob.luau", "return 0.5"),
        ]);
        let (root, cache) = (home.path(), tempfile::tempdir().unwrap());
        // Each b climbs out of the folder it is in: following what it leads to leaves that folder.
        for folder in ["a", "s/a"] {
            fs::create_dir_all(root.join(folder)).unwrap();
            symlink("../x", root.join(folder).join("b")).unwrap();
        }
        let (script, motion, rest) = crank(root, cache.path(), b"one");
        script
            .note(&motion, &rest, &Asked::default(), &mut Runs::new(1))
            .unwrap();
        // b, and where it leads, are as they were: the folder that holds it is not.
        let (plain, linked) = (root.join("a"), root.join("a.plain"));
        fs::rename(&plain, &linked).unwrap();
        symlink("s/a", &plain).unwrap();
        let (turned, _, rest) = crank(root, cache.path(), b"one");
        assert!(found(&turned, &motion, &rest).is_none());
        fs::remove_file(&plain).unwrap();
        fs::rename(&linked, &plain).unwrap();
        let (back, _, rest) = crank(root, cache.path(), b"one");
        assert!(found(&back, &motion, &rest).is_some());
    }

    #[test]
    fn an_entry_holds_what_its_own_runs_read() {
        let lamp = CRANK
            .replace("settings = {", "settings = { ka.switch('lamp', false),")
            .replace(
                "make = function(s)",
                "make = function(s)\n            if s.lamp then require('./lamp.luau') end",
            );
        let home = project_of(&[("crank.kasset", lamp.as_str()), ("lamp.luau", "return 1")]);
        let cache = tempfile::tempdir().unwrap();
        let (script, motion, rest) = crank(home.path(), cache.path(), b"one");
        // Another run of the command, before the movement is noted, reads another file.
        let lit = Asked {
            settings: [("lamp".to_owned(), Given::Switch(true))].into(),
            ..Asked::default()
        };
        script.run(&lit).unwrap();
        script
            .note(&motion, &rest, &Asked::default(), &mut Runs::new(1))
            .unwrap();

        let (again, _, rest) = crank(home.path(), cache.path(), b"one");
        let (_, files) = found(&again, &motion, &rest).unwrap();
        // As a command that notes it without the cache.
        let (cold, _, rest) = crank(home.path(), tempfile::tempdir().unwrap().path(), b"one");
        noted(&cold, &motion, &rest, &Asked::default());
        assert_eq!(listed(&files), listed(&cold.used()));
    }

    #[test]
    fn a_movement_that_took_the_runs_of_another_keeps_what_they_read() {
        let home = project_of(&[("hatch.kasset", HATCH), ("ratio.luau", "return 0.5")]);
        let cache = tempfile::tempdir().unwrap();
        let (script, rest) = hatch(home.path(), cache.path());
        let runs = &mut Runs::new(1);
        for motion in &rest.motions[..2] {
            script.note(motion, &rest, &Asked::default(), runs).unwrap();
        }
        // Another command, which asks for close alone: its model at rest does not read ratio.luau.
        let (again, rest) = hatch(home.path(), cache.path());
        let (_, files) = found(&again, &rest.motions[1], &rest).unwrap();
        let ratio = again.folder().root().join("ratio.luau");
        assert!(files.scripts.contains(&ratio), "{:?}", files.scripts);
        fs::write(&ratio, "return 1.0").unwrap();
        let (changed, rest) = hatch(home.path(), cache.path());
        assert!(found(&changed, &rest.motions[1], &rest).is_none());
    }

    #[test]
    fn a_movement_that_took_nothing_of_another_does_not_list_its_files() {
        let home = project_of(&[("hatch.kasset", HATCH), ("ratio.luau", "return 0.5")]);
        let cache = tempfile::tempdir().unwrap();
        let (script, rest) = hatch(home.path(), cache.path());
        let runs = &mut Runs::new(1);
        for motion in [&rest.motions[0], &rest.motions[2]] {
            script.note(motion, &rest, &Asked::default(), runs).unwrap();
        }
        let (again, rest) = hatch(home.path(), cache.path());
        let (_, files) = found(&again, &rest.motions[2], &rest).unwrap();
        // As a command that notes it alone, without the cache.
        let (cold, rest) = hatch(home.path(), tempfile::tempdir().unwrap().path());
        noted(&cold, &rest.motions[2], &rest, &Asked::default());
        assert_eq!(listed(&files), listed(&cold.used()));
    }

    #[test]
    fn what_cannot_be_proven_is_not_kept() {
        let home = project();
        let folder = Folder::open(home.path()).unwrap();
        let root = folder.root();
        let variants = root.join(VARIANTS);
        fs::create_dir_all(&variants).unwrap();
        fs::write(variants.join("oak.toml"), "").unwrap();
        symlink("oak.toml", variants.join("linked.toml")).unwrap();
        let cases = [
            (
                "a variant",
                true,
                Files {
                    variants: vec![variants.join("oak.toml")],
                    ..Files::default()
                },
            ),
            (
                "a file placed",
                false,
                Files {
                    models: vec![root.join("chair.glb")],
                    ..Files::default()
                },
            ),
            (
                "a size of the project",
                false,
                Files {
                    project: Some(root.join("kassets.toml")),
                    ..Files::default()
                },
            ),
            (
                "a missing variant",
                false,
                Files {
                    missing: vec![variants.join("elm.toml")],
                    ..Files::default()
                },
            ),
            (
                "missing places",
                false,
                Files {
                    missing: vec![root.join("yard.placed.toml")],
                    ..Files::default()
                },
            ),
            (
                "a variant that is a link",
                false,
                Files {
                    variants: vec![variants.join("linked.toml")],
                    ..Files::default()
                },
            ),
        ];
        for (what, is, files) in cases {
            assert_eq!(is_proven(&folder, &files), is, "{what}");
        }
        let all_missing = (0..1_000).map(|at| root.join(format!("{at}.luau")));
        let all_missing = Files {
            missing: all_missing.collect(),
            ..Files::default()
        };
        assert!(!is_proven(&folder, &all_missing));
    }

    #[test]
    fn a_part_under_another_path_is_another_model() {
        let (home, cache) = (project(), tempfile::tempdir().unwrap());
        let (script, motion, rest) = crank(home.path(), cache.path(), b"one");
        let noted = noted(&script, &motion, &rest, &Asked::default());
        let model = &rest.reading.model;
        let mut bytes = Vec::new();
        put_noted(&mut bytes, model, &noted);
        assert_eq!(Left(&bytes).noted(model), Some(noted));
        let mut renamed = model.clone();
        let arm = renamed
            .parts
            .iter_mut()
            .find(|it| it.name == "arm")
            .unwrap();
        arm.name = "lever".to_owned();
        assert_eq!(Left(&bytes).noted(&renamed), None);
    }

    #[test]
    fn the_key_tells_the_movement_and_the_project() {
        let (home, cache) = (project(), tempfile::tempdir().unwrap());
        let (script, motion, _) = crank(home.path(), cache.path(), b"one");
        let kept = script.kept().unwrap();
        let asked = Asked::default();
        let key =
            |folder: &Folder, motion: &Motion| kept.key(folder, script.path(), (motion, &asked));
        let first = key(script.folder(), &motion);
        let shorter = Motion {
            to: 180.0,
            ..motion.clone()
        };
        assert_ne!(key(script.folder(), &shorter), first);
        let other = project();
        assert_ne!(key(&Folder::open(other.path()).unwrap(), &motion), first);
        assert_eq!(key(script.folder(), &motion), first);
    }

    #[test]
    fn what_is_noted_in_a_moment_is_not_kept() {
        let millis = Duration::from_millis;
        assert!(!is_worth(0, millis(49)));
        assert!(is_worth(0, millis(50)));
        // A gigabyte a second.
        assert!(!is_worth(100_000_000, millis(60)));
        assert!(is_worth(10_000_000, millis(60)));
    }
}
