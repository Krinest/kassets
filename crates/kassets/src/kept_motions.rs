//! The movements that a command noted, kept in the cache folder of the user so that the next one takes them
//! without running the script: see `docs/movements.md`. An entry is found by its key, before anything is run,
//! and taken only when its proof holds: each file that its runs read has the content it had, each one that
//! they looked for is still not there, with the same names beside it, and the model at rest has the parts
//! that it moves, under the same paths.
//!
//! What is read there is hostile. The store bounds its bytes; each count, index and number is checked here
//! before it is used, and nothing is made past what a noting may make.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use kassets_core::by_hand::is_by_hand;
use kassets_core::content::{self, Number};
use kassets_core::glam::{Quat, Vec3};
use kassets_core::motions::{Motion, Noted, Track};
use kassets_core::trust::{Answer, Runnable, Trust};
use kassets_core::user_cache::Store;
use kassets_core::variants::VARIANTS;
use kassets_core::{Folder, Model};
use kassets_script::motions::{MOST_MOMENTS, MOST_PLACES};
use kassets_script::{Asked, Files, Made};

/// The folder of the movements in the cache of the user.
const KIND: &str = "motions";
/// Raised when what an entry holds changes its meaning.
const VERSION: u32 = 1;
/// All the entries together: a hinge takes about a kilobyte, a crank some tens.
const LIMIT: u64 = 256 << 20;
/// One entry: some four hundred thousand places of parts. A movement that moves more is noted each time.
const LARGEST: u64 = 16 << 20;
/// The dates of files follow a clock that is late by at most a hundredth of a second: a file that changed
/// just before it was read may have changed just after.
const LATE: i64 = 20_000_000;

/// The movements kept for a script, with what tells this build of Kassets from another.
pub struct Kept {
    store: Arc<Store>,
    program: Arc<[u8]>,
    /// The numbers of the contents of the files, by their real paths, each read once in a command. None for
    /// one that cannot be read.
    numbers: Mutex<HashMap<PathBuf, Option<String>>>,
}

/// What a movement is, and what it was asked with.
type Asking<'a> = (&'a Motion, &'a Asked);

/// The store of the user, and this build. None without a home, or a program whose file can be told from another.
type OfUser = Option<(Arc<Store>, Arc<[u8]>)>;

fn store(folder: PathBuf) -> Store {
    Store::new(folder, VERSION, (LIMIT, LARGEST), SystemTime::now)
}

impl Kept {
    /// Those of the cache of the user, for a script of a project that is trusted. None for another one, which
    /// gets nothing, and without a home or a program whose file can be told from another.
    pub fn of(runnable: &Runnable) -> Option<Self> {
        let variable = |name: &str| std::env::var_os(name);
        let home = variable("HOME");
        let trust = Trust::of(variable("XDG_STATE_HOME").as_deref(), home.as_deref())?;
        if !matches!(trust.ask(runnable.folder()), Answer::Trusted(_)) {
            return None;
        }
        // One for all the scripts of a command, which count its bytes once.
        static OF_USER: OnceLock<OfUser> = OnceLock::new();
        let of_user = OF_USER.get_or_init(|| {
            let folder =
                Store::folder(variable("XDG_CACHE_HOME").as_deref(), home.as_deref(), KIND)?;
            Some((Arc::new(store(folder)), program()?.into()))
        });
        let (store, program) = of_user.clone()?;
        Some(Self {
            store,
            program,
            numbers: Mutex::default(),
        })
    }

    /// Those of `folder`, for the build of Kassets that `program` tells.
    #[cfg(test)]
    pub fn new(folder: PathBuf, program: Vec<u8>) -> Self {
        Self {
            store: Arc::new(store(folder)),
            program: program.into(),
            numbers: Mutex::default(),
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

    /// What was noted of a movement of `rest`, when all that it was made from is as it was, with the files
    /// that its runs read. `used` is what the script read in this command so far: one that its runs did not
    /// read, as another file that a link now leads to, makes it another movement.
    pub fn find(
        &self,
        folder: &Folder,
        script: &Path,
        asking: Asking,
        rest: &Made,
        used: &Files,
    ) -> Option<(Noted, Files)> {
        let bytes = self.store.find(&self.key(folder, script, asking))?;
        let mut left = Left(&bytes);
        let proof = left.proof()?;
        let noted = left.noted(&rest.reading.model)?;
        if !left.0.is_empty() || !is_within(used, &proof.files) {
            return None;
        }
        // The disk last: it is what costs.
        let is_same =
            |(file, number): (&PathBuf, &String)| self.number(file).as_ref() == Some(number);
        let is_same = proof.files.read().zip(&proof.numbers).all(is_same);
        let is_missing = |(file, names): (&PathBuf, &String)| is_gone(folder, file, names);
        let is_missing = proof.files.missing.iter().zip(&proof.names).all(is_missing);
        (is_same && is_missing).then_some((noted, proof.files))
    }

    /// Keeps what was noted whole of a movement of `rest`, with what the script read in this command, `used`,
    /// all of it before `began`. Nothing is kept of a script that reads what cannot be proven.
    pub fn keep(
        &self,
        folder: &Folder,
        script: &Path,
        asking: Asking,
        rest: &Made,
        (noted, used, began): (&Noted, &Files, SystemTime),
    ) {
        if !is_proven(folder, used) {
            return;
        }
        let mut bytes = Vec::new();
        for list in [&used.scripts, &used.textures, &used.variants, &used.placed] {
            put_count(&mut bytes, list.len());
            for file in list {
                // One that changed while it was read may have been read either way.
                let Some(number) = self.number(file).filter(|_| is_before(file, began)) else {
                    return;
                };
                put(&mut bytes, file.as_os_str().as_bytes());
                put(&mut bytes, number.as_bytes());
            }
        }
        put_count(&mut bytes, used.missing.len());
        for file in &used.missing {
            put(&mut bytes, file.as_os_str().as_bytes());
            put(&mut bytes, names_beside(folder, file).as_bytes());
        }
        put_noted(&mut bytes, &rest.reading.model, noted);
        self.store.keep(&self.key(folder, script, asking), &bytes);
    }

    fn number(&self, file: &Path) -> Option<String> {
        let mut numbers = self.numbers.lock().unwrap_or_else(PoisonError::into_inner);
        let number = numbers.entry(file.to_owned());
        number
            .or_insert_with(|| content::of_file(file).ok())
            .clone()
    }
}

/// This build: its version and its commit as CI gives them, and the size and the date of its file, which
/// tell two builds of development apart. None when its file cannot be asked.
pub fn program() -> Option<Vec<u8>> {
    let about = fs::metadata(std::env::current_exe().ok()?).ok()?;
    let mut program = Vec::new();
    for said in [
        option_env!("KASSETS_VERSION"),
        option_env!("KASSETS_COMMIT"),
    ] {
        put(&mut program, said.unwrap_or_default().as_bytes());
    }
    program.extend(about.len().to_le_bytes());
    program.extend(about.mtime().to_le_bytes());
    program.extend(about.mtime_nsec().to_le_bytes());
    Some(program)
}

/// Whether all that the runs of a script depend on is in what it read: `ka.file` looks for pictures by their
/// names, and for the records of the exports, in folders that are not listed there; the text of a variant or
/// of places that is missing is said with what the others beside it hold.
fn is_proven(folder: &Folder, used: &Files) -> bool {
    let variants = folder.root().join(VARIANTS);
    let is_said_of_others = |file: &PathBuf| is_by_hand(file) || file.starts_with(&variants);
    used.models.is_empty()
        && used.project.is_none()
        && used.has_all_missing()
        && !used.missing.iter().any(is_said_of_others)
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
    let found = fs::canonicalize(file).map_err(|error| error.kind());
    found == Err(io::ErrorKind::NotFound) && names_beside(folder, file) == names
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
fn put_noted(to: &mut Vec<u8>, model: &Model, noted: &Noted) {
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
/// [`Files::read`], and what they did not find, with the number of the names beside each.
struct Proof {
    files: Files,
    numbers: Vec<String>,
    names: Vec<String>,
}

/// What is left to read of an entry.
struct Left<'a>(&'a [u8]);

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

    fn path(&mut self) -> Option<PathBuf> {
        let path = PathBuf::from(OsStr::from_bytes(self.text()?));
        path.is_absolute().then_some(path)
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

    fn proof(&mut self) -> Option<Proof> {
        let mut numbers = Vec::new();
        let mut lists = [(); 4].map(|()| Vec::new());
        for list in &mut lists {
            for (file, number) in self.list(|left| Some((left.path()?, left.number()?)))? {
                list.push(file);
                numbers.push(number);
            }
        }
        let [scripts, textures, variants, placed] = lists;
        let (missing, names) = self
            .list(|left| Some((left.path()?, left.number()?)))?
            .into_iter()
            .unzip();
        let files = Files {
            scripts,
            textures,
            variants,
            placed,
            missing,
            ..Files::default()
        };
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
    fn noted(&mut self, model: &Model) -> Option<Noted> {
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
    use std::thread;
    use std::time::Duration;

    use kassets_script::motions::Runs;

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

    /// A project with a crank, written long enough before it is run for its date to say so.
    fn project() -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join("kassets.toml"), "").unwrap();
        fs::write(home.path().join("crank.kasset"), CRANK).unwrap();
        thread::sleep(Duration::from_millis(100));
        home
    }

    /// The crank as a command opens it, with its movement and its model at rest.
    fn crank(home: &Path, cache: &Path, program: &[u8]) -> (Script, Motion, Made) {
        let script = Script::named(&home.join("crank.kasset"), None).unwrap();
        let script = script.kept_in(Kept::new(cache.to_owned(), program.to_vec()));
        let (rest, _) = script.run(&Asked::default()).unwrap();
        (script, rest.motions[0].clone(), rest)
    }

    /// What the cache gives of the movement of the crank, without noting it.
    fn found(script: &Script, motion: &Motion, rest: &Made) -> Option<(Noted, Files)> {
        let kept = script.kept()?;
        let asking = (motion, &Asked::default());
        kept.find(script.folder(), script.path(), asking, rest, &script.used())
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
        assert_eq!(files, again.used());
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
}
