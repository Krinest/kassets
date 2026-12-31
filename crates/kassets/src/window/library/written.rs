//! The trials of the opened folder on the disk. All that touches it is for the background: the
//! window only gives what there is to write, which costs nothing.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use kassets_core::Folder;
use kassets_core::changes::Changes;
use kassets_core::changes::text::Wrong;
use kassets_core::trials::{Listed, Opened, SetAside, TrialError, TrialFile, Trials};
use kassets_core::variants::Variant;

use super::back::lock;
use crate::output::message_line;
use crate::window::trials::Moved;

/// How long the end of the window waits for the last trials: a disk that does not answer does not
/// hold it.
const AT_THE_END: Duration = Duration::from_secs(2);

/// The opened folder, a model in it, and the file of the variant.
type Key = (PathBuf, PathBuf, Option<String>);

/// What a trial is made on.
#[derive(Clone, Debug)]
pub struct Place {
    /// The opened one.
    pub folder: Folder,
    pub model: PathBuf,
    /// As the window knows it. None for the model as it was opened.
    pub variant: Option<Arc<Variant>>,
}

impl Place {
    fn key(&self) -> Key {
        let (model, variant) = self.name();
        (self.folder.root().to_owned(), model, variant)
    }

    fn open(&self, trials: &Trials) -> Result<Opened, TrialError> {
        match &self.variant {
            Some(variant) => trials.open_on(&self.folder, variant),
            None => trials.open(&self.folder, &self.model),
        }
    }

    /// What tells it from the others of its folder.
    pub fn name(&self) -> (PathBuf, Option<String>) {
        let variant = self.variant.as_ref().map(|it| it.file.clone());
        (self.model.clone(), variant)
    }

    /// What is seen without a trial.
    pub fn as_kept(&self) -> Changes {
        let variant = self.variant.as_ref();
        variant.map(|it| it.changes.clone()).unwrap_or_default()
    }
}

pub struct Disk {
    trials: Trials,
    held: Mutex<HashMap<Key, Held>>,
    /// What is to be written of the trials whose variant is not there any more. Nothing takes one away.
    left: Mutex<HashMap<Key, (Folder, Changes)>>,
    /// Held while a file is read or written: the window never takes it.
    turn: Mutex<()>,
    /// The number of the next gift. None is given twice: a write under way knows its own.
    next: AtomicU64,
}

/// What is known of a trial.
#[derive(Default)]
struct Held {
    /// None until the file is read, and when it cannot be.
    file: Option<Arc<TrialFile>>,
    /// Until it is written.
    given: Option<Given>,
    /// Another window has written something else: the user says which one stays.
    is_disputed: bool,
}

#[derive(Clone)]
struct Given {
    /// Another one for each gift.
    number: u64,
    place: Place,
    changes: Changes,
    /// It is not asked yet which one stays: the file goes on saying what it was tried on.
    moved: Option<Moved>,
    /// The user throws the trial away, whatever is in the file.
    is_thrown: bool,
}

impl Given {
    /// Its file goes away: another one of its model may have what it held from now on.
    fn goes_away(&self) -> bool {
        self.changes == self.place.as_kept()
    }
}

/// What a file had that is to be said.
#[derive(Debug, Default)]
pub struct Heard {
    /// What is left out.
    pub wrong: Vec<Wrong>,
    pub set_aside: Option<SetAside>,
}

pub struct Read {
    pub changes: Changes,
    pub moved: Option<Moved>,
    pub heard: Heard,
}

/// What was tried on a variant that is not there any more, by the name of its file.
pub struct Orphan {
    pub file: String,
    /// It is on the model now. Otherwise something else is tried there, and it waits.
    pub is_brought: bool,
}

pub struct Written {
    pub place: Place,
    pub heard: Heard,
    pub result: Result<(), TrialError>,
}

impl Disk {
    pub fn new(trials: Trials) -> Self {
        Self {
            trials,
            held: Mutex::default(),
            left: Mutex::default(),
            turn: Mutex::default(),
            next: AtomicU64::default(),
        }
    }

    /// What is to be written of a trial, in place of what was given before.
    pub fn give(&self, place: Place, changes: Changes) {
        self.give_on(place, changes, None);
    }

    /// The same on a variant that another one may have changed.
    pub fn give_on(&self, place: Place, changes: Changes, moved: Option<Moved>) {
        let mut held = lock(&self.held);
        let held = held.entry(place.key()).or_default();
        held.given = Some(self.gift(place, changes, moved, false));
    }

    fn gift(&self, place: Place, changes: Changes, moved: Option<Moved>, is_thrown: bool) -> Given {
        Given {
            number: self.next.fetch_add(1, Ordering::Relaxed),
            place,
            changes,
            moved,
            is_thrown,
        }
    }

    /// A trial is thrown away. One that another window has written stays: whether there
    /// is one.
    pub fn throw(&self, place: Place) -> bool {
        let is_disputed = {
            let mut held = lock(&self.held);
            let key = place.key();
            let is_disputed = held.get(&key).is_some_and(|held| held.is_disputed);
            if is_disputed {
                held.remove(&key);
            }
            is_disputed
        };
        if !is_disputed {
            let changes = place.as_kept();
            let mut held = lock(&self.held);
            let held = held.entry(place.key()).or_default();
            held.given = Some(self.gift(place, changes, None, true));
        }
        is_disputed
    }

    /// What the file holds is not what the window goes on from.
    pub fn dispute(&self, place: &Place) {
        if let Some(held) = lock(&self.held).get_mut(&place.key()) {
            held.is_disputed = true;
        }
    }

    /// A trial. What waits to be written is written first, and is the trial when it
    /// cannot be.
    pub fn read(&self, place: &Place) -> Result<Read, TrialError> {
        let _turn = lock(&self.turn);
        let key = place.key();
        let written = self.write_one(&key, false);
        let heard = written.map(|written| written.heard).unwrap_or_default();
        let given = lock(&self.held).get(&key).and_then(|it| it.given.clone());
        if let Some(Given { changes, moved, .. }) = given {
            return Ok(Read {
                changes,
                moved,
                heard,
            });
        }
        let opened = place.open(&self.trials);
        let mut held = lock(&self.held);
        let held = held.entry(key).or_default();
        held.file = None;
        let opened = opened?;
        held.file = Some(Arc::new(opened.file));
        Ok(Read {
            changes: opened.changes,
            moved: opened.has_moved.then_some(Moved(opened.base)),
            heard: Heard {
                wrong: opened.wrong,
                set_aside: opened.set_aside.or(heard.set_aside),
            },
        })
    }

    /// The one of the other window, in place of what waits here.
    pub fn read_other(&self, place: &Place) -> Result<Read, TrialError> {
        lock(&self.held).remove(&place.key());
        self.read(place)
    }

    /// What is to be written of a trial whose variant is not there any more, in the file where it waits.
    /// Nothing takes it away.
    pub fn give_left(&self, folder: &Folder, model: &Path, variant: &str, changes: Changes) {
        let of = Some(variant.to_owned());
        let key = (folder.root().to_owned(), model.to_owned(), of);
        // What was known of it with its variant.
        lock(&self.held).remove(&key);
        lock(&self.left).insert(key, (folder.clone(), changes));
    }

    /// Whether something of a model is still to be written: a file of it that goes away may be the only one that
    /// has it. `held` is what is known of the trials.
    fn is_awaited(&self, (root, model, _): &Key, held: &HashMap<Key, Held>) -> bool {
        let is_of = |key: &Key| key.0 == *root && key.1 == *model;
        let mut all = held.iter().filter(|(key, _)| is_of(key));
        let is_held = all.any(|(_, it)| it.given.as_ref().is_some_and(|it| !it.goes_away()));
        let left = lock(&self.left);
        let mut left = left.iter().filter(|(key, _)| is_of(key));
        is_held || left.any(|(_, (_, changes))| !changes.is_empty())
    }

    /// Either those that take a file away, or the others, which are to be the first. One that takes a file away
    /// waits for the next time as long as something of its model does.
    fn write_left(&self, goes_away: bool) {
        let _turn = lock(&self.turn);
        let left: Vec<_> = {
            let held = lock(&self.held);
            let keys: Vec<Key> = lock(&self.left)
                .iter()
                .filter(|(_, (_, changes))| changes.is_empty() == goes_away)
                .map(|(key, _)| key.clone())
                .collect();
            let now = keys
                .into_iter()
                .filter(|key| !goes_away || !self.is_awaited(key, &held));
            let now: Vec<Key> = now.collect();
            let mut waiting = lock(&self.left);
            now.into_iter()
                .filter_map(|key| waiting.remove_entry(&key))
                .collect()
        };
        for (key, (folder, changes)) in left {
            let (_, model, variant) = &key;
            let variant = variant.as_deref().unwrap_or_default();
            let opened = self.trials.open_left(&folder, model, variant);
            let written = opened.and_then(|opened| {
                opened.file.give(changes.clone());
                opened.file.write()
            });
            if let Err(error) = written {
                say(model, &error);
                // It waits for the next time, unless something else was given meanwhile.
                lock(&self.left).entry(key).or_insert((folder, changes));
            }
        }
    }

    /// Whether what waited for a variant that is not there any more was given up, in a file that is still to go.
    fn is_given_up(&self, folder: &Folder, model: &Path, variant: &str) -> bool {
        let of = Some(variant.to_owned());
        let key = (folder.root().to_owned(), model.to_owned(), of);
        let left = lock(&self.left);
        left.get(&key).is_some_and(|(_, it)| it.is_empty())
    }

    /// What waits on a model for the variants that are not there any more, by the names of their files.
    pub fn waits(&self, folder: &Folder, model: &Path) -> Vec<(String, Changes)> {
        self.write_left(false);
        self.write_left(true);
        let real = fs::canonicalize(model).unwrap_or_else(|_| model.to_owned());
        let listed = self.list(folder);
        let _turn = lock(&self.turn);
        let variants = listed.of(&real).iter().filter_map(|it| it.variant.as_ref());
        let gone = variants.filter(|variant| !variant.is_there);
        let gone = gone.filter(|variant| !self.is_given_up(folder, model, &variant.file));
        let left = gone.filter_map(|variant| {
            let opened = self.trials.open_left(folder, model, &variant.file);
            let opened = opened.map_err(|error| say(model, &error)).ok()?;
            let is_any = !opened.changes.is_empty();
            is_any.then(|| (variant.file.clone(), opened.changes))
        });
        left.collect()
    }

    /// What was tried on the variants of a model that are not there any more. The first is tried on the
    /// model from now on, when nothing else is: `own` is what was read of it. The others wait in their
    /// files, and nothing is lost if this is cut in the middle.
    pub fn bring_orphans(&self, place: &Place, own: &mut Read) -> Vec<Orphan> {
        // One that was thrown away is not to come back.
        self.write_left(false);
        self.write_left(true);
        let real = fs::canonicalize(&place.model).unwrap_or_else(|_| place.model.clone());
        let listed = self.list(&place.folder);
        let variants = listed.of(&real).iter().filter_map(|it| it.variant.as_ref());
        let gone = variants.filter(|variant| !variant.is_there);
        let gone =
            gone.filter(|variant| !self.is_given_up(&place.folder, &place.model, &variant.file));
        let orphans = gone.filter_map(|variant| self.bring(place, &variant.file, own));
        orphans.collect()
    }

    fn bring(&self, place: &Place, file: &str, own: &mut Read) -> Option<Orphan> {
        let _turn = lock(&self.turn);
        let opened = self.trials.open_left(&place.folder, &place.model, file);
        let opened = match opened {
            Ok(opened) => opened,
            Err(error) => {
                say(&place.model, &error);
                return None;
            }
        };
        if opened.changes.is_empty() {
            return None;
        }
        let key = place.key();
        let is_free = own.changes.is_empty() && {
            let mut held = lock(&self.held);
            let held = held.entry(key.clone()).or_default();
            let is_free = held.given.is_none();
            if is_free {
                held.given = Some(self.gift(place.clone(), opened.changes.clone(), None, false));
            }
            is_free
        };
        if is_free {
            own.changes = opened.changes.clone();
            let written = self.write_one(&key, false);
            if written.is_none_or(|written| written.result.is_err()) {
                // It is still in its own file, and what waits is written later.
                return Some(Orphan {
                    file: file.to_owned(),
                    is_brought: true,
                });
            }
        }
        // It may have been cut just before this, the last time.
        let is_brought = own.changes == opened.changes;
        let held = lock(&self.held).get(&key).map(|it| it.given.is_some());
        if is_brought && held != Some(true) {
            opened.file.give(Changes::default());
            if let Err(error) = opened.file.write() {
                say(&place.model, &error);
            }
        }
        Some(Orphan {
            file: file.to_owned(),
            is_brought,
        })
    }

    /// Writes all that waits. What cannot be written waits for the next time.
    ///
    /// The files that go away are the last, and wait too when another one of their model cannot be written:
    /// what one of them held may be in another one from now on, and is lost in neither if this is cut in the
    /// middle.
    pub fn write(&self) -> Vec<Written> {
        self.write_left(false);
        let written = self.write_held();
        self.write_left(true);
        written
    }

    fn write_held(&self) -> Vec<Written> {
        let _turn = lock(&self.turn);
        let held = lock(&self.held);
        let waiting = held.iter().filter_map(|(key, held)| {
            let given = held.given.as_ref()?;
            Some((given.goes_away(), key.clone()))
        });
        let mut waiting: Vec<(bool, Key)> = waiting.collect();
        drop(held);
        waiting.sort();
        let written = waiting.iter().map(|(_, key)| self.write_one(key, false));
        written.flatten().collect()
    }

    /// Has the files of the trials of these models changed by something else than what they are given:
    /// what waits is written first, and once it is done they are read again. None when some of it cannot
    /// be written, and nothing is done: it would be lost.
    pub fn aside<T, E>(
        &self,
        models: &[PathBuf],
        work: impl FnOnce(&Trials) -> Result<T, E>,
    ) -> (Vec<Written>, Option<Result<T, E>>) {
        let written = self.write();
        let _turn = lock(&self.turn);
        let is_of = |key: &Key| models.contains(&key.1);
        let held = lock(&self.held);
        let mut all = held.iter();
        let is_waiting = all.any(|(key, held)| is_of(key) && held.given.is_some());
        if is_waiting || lock(&self.left).keys().any(is_of) {
            return (written, None);
        }
        drop(held);
        let done = work(&self.trials);
        if done.is_ok() {
            lock(&self.held).retain(|key, _| !is_of(key));
        }
        (written, Some(done))
    }

    /// The one of this window, in place of what another has written.
    pub fn write_over(&self, place: &Place) -> Option<Written> {
        let _turn = lock(&self.turn);
        self.write_one(&place.key(), true)
    }

    /// None when nothing is to be written, or not yet.
    fn write_one(&self, key: &Key, is_over: bool) -> Option<Written> {
        let (given, file, is_disputed) = {
            let all = lock(&self.held);
            let held = all.get(key)?;
            let given = held.given.clone()?;
            // What the user throws away is in no other one.
            let is_last = given.goes_away() && !given.is_thrown && !is_over;
            if is_last && self.is_awaited(key, &all) {
                return None;
            }
            (given, held.file.clone(), held.is_disputed)
        };
        let mut heard = Heard::default();
        let result = match is_disputed && !is_over {
            true => Err(TrialError::Changed),
            false => self.write_given(key, &given, file, is_over, &mut heard),
        };
        if let Some(held) = lock(&self.held).get_mut(key) {
            match &result {
                Ok(()) => {
                    held.is_disputed = false;
                    // What was given meanwhile is for the next time.
                    held.given.take_if(|it| it.number == given.number);
                }
                Err(TrialError::Changed) => held.is_disputed = true,
                Err(_) => {}
            }
        }
        Some(Written {
            place: given.place,
            heard,
            result,
        })
    }

    fn write_given(
        &self,
        key: &Key,
        given: &Given,
        file: Option<Arc<TrialFile>>,
        is_over: bool,
        heard: &mut Heard,
    ) -> Result<(), TrialError> {
        let file = match file {
            Some(file) => file,
            // It could not be read before.
            None => {
                let opened = given.place.open(&self.trials)?;
                let file = Arc::new(opened.file);
                if let Some(held) = lock(&self.held).get_mut(key) {
                    held.file = Some(file.clone());
                }
                *heard = Heard {
                    wrong: opened.wrong,
                    set_aside: opened.set_aside,
                };
                let is_as_kept = opened.changes == given.place.as_kept();
                let is_other = !is_as_kept && opened.changes != given.changes;
                if is_other && !is_over && !given.is_thrown {
                    return Err(TrialError::Changed);
                }
                file
            }
        };
        match (&given.place.variant, &given.moved) {
            // It may have been kept over since the file was read.
            (Some(variant), None) => file.stands_on(variant),
            // The file may have been taken away since, and be made again.
            (_, Some(moved)) => file.stood_on(moved.0.clone()),
            (None, None) => {}
        }
        file.give(given.changes.clone());
        match is_over {
            true => file.write_over(),
            false => file.write(),
        }
    }

    /// Another folder is opened. What could not be written still waits.
    pub fn leave(&self) {
        for written in self.write() {
            written.say();
        }
        lock(&self.held).retain(|_, held| held.given.is_some());
    }

    /// The trials of a folder.
    pub fn list(&self, folder: &Folder) -> Listed {
        self.trials.list(folder).unwrap_or_else(|error| {
            let what = format!("the trials are not listed: {error}");
            message_line("warning", None, None, &what);
            Listed::default()
        })
    }

    /// Writes what the window left as it closed.
    pub fn end(self: Arc<Self>) {
        self.end_within(AT_THE_END);
    }

    fn end_within(self: Arc<Self>, time: Duration) {
        let is_written = lock(&self.held).values().all(|held| held.given.is_none());
        if is_written && lock(&self.left).is_empty() {
            return;
        }
        let (say, written) = mpsc::channel();
        // It is left behind when it takes too long: the process ends without it.
        thread::spawn(move || {
            self.leave();
            let _ = say.send(());
        });
        if written.recv_timeout(time).is_err() {
            let what = "the last trials are not written: the disk does not answer";
            message_line("warning", None, None, what);
        }
    }
}

impl Written {
    /// Where there is no window to say it.
    pub fn say(&self) {
        if let Err(error) = &self.result {
            say(&self.place.model, error);
        }
    }
}

pub fn say(model: &Path, error: &TrialError) {
    let what = format!("its trial is not kept: {error}");
    message_line("warning", Some(&model.to_string_lossy()), None, &what);
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use kassets_core::changes::{Settings, Target};
    use kassets_core::variants::Variants;
    use tempfile::TempDir;

    use super::*;

    fn hidden(object: &str) -> Changes {
        let mut changes = Changes::default();
        let settings = Settings {
            hidden: true,
            ..Settings::default()
        };
        changes.put(Target::Object(object.to_owned()), settings);
        changes
    }

    /// A folder with a model, and the state folder beside it.
    fn home() -> (TempDir, Place) {
        let home = tempfile::tempdir().unwrap();
        let models = home.path().join("models");
        fs::create_dir(&models).unwrap();
        fs::write(models.join("chair.glb"), "not a model").unwrap();
        let folder = Folder::open(&models).unwrap();
        let place = Place {
            model: folder.root().join("chair.glb"),
            variant: None,
            folder,
        };
        (home, place)
    }

    fn disk(home: &TempDir) -> Disk {
        Disk::new(Trials::beside(&home.path().join("state/state.toml")))
    }

    #[test]
    fn what_waits_is_read_before_the_disk() {
        let (home, place) = home();
        // The folder of the trials cannot be made.
        fs::write(home.path().join("state"), "a file").unwrap();
        let one = disk(&home);
        one.give(place.clone(), hidden("leg"));
        assert!(one.write()[0].result.is_err());
        assert_eq!(one.read(&place).unwrap().changes, hidden("leg"));
        // It is written once it can be.
        fs::remove_file(home.path().join("state")).unwrap();
        assert!(one.write()[0].result.is_ok());
        assert!(one.write().is_empty());
        let other = disk(&home);
        assert_eq!(other.read(&place).unwrap().changes, hidden("leg"));
    }

    #[test]
    fn what_waits_for_a_variant_is_given_up_and_comes_back() {
        let (home, place) = home();
        let one = disk(&home);
        let variants = Variants::of(&place.folder).unwrap();
        let blue = variants.keep(&place.model, "Blue", &hidden("leg")).unwrap();
        let on_blue = Place {
            variant: Some(Arc::new(blue.clone())),
            ..place.clone()
        };
        one.give(on_blue, hidden("arm"));
        one.write();
        assert!(one.waits(&place.folder, &place.model).is_empty());
        variants.delete(&blue).unwrap();
        let waits = [(blue.file.clone(), hidden("arm"))];
        assert_eq!(one.waits(&place.folder, &place.model), waits);

        // Given up, it does not come to the model, written or not.
        one.give_left(&place.folder, &place.model, &blue.file, Changes::default());
        let mut own = one.read(&place).unwrap();
        assert!(one.bring_orphans(&place, &mut own).is_empty());
        assert!(own.changes.is_empty());
        one.give_left(&place.folder, &place.model, &blue.file, hidden("arm"));
        one.write();
        assert_eq!(disk(&home).waits(&place.folder, &place.model), waits);
    }

    #[test]
    fn a_trial_that_was_not_read_is_not_covered() {
        let (home, place) = home();
        let one = disk(&home);
        one.give(place.clone(), hidden("leg"));
        assert!(one.write()[0].result.is_ok());

        let two = disk(&home);
        two.give(place.clone(), hidden("seat"));
        for _ in 0..2 {
            let written = two.write();
            assert!(matches!(written[0].result, Err(TrialError::Changed)));
        }
        assert_eq!(disk(&home).read(&place).unwrap().changes, hidden("leg"));
        assert!(two.write_over(&place).unwrap().result.is_ok());
        assert_eq!(disk(&home).read(&place).unwrap().changes, hidden("seat"));
        // It is thrown away without being read.
        let three = disk(&home);
        assert!(!three.throw(place.clone()));
        assert!(three.write()[0].result.is_ok());
        assert!(three.list(&place.folder).models.is_empty());
    }

    #[test]
    fn a_trial_goes_once_its_variant_is_kept_over() {
        let (home, mut place) = home();
        let variants = Variants::of(&place.folder).unwrap();
        let blue = variants.keep(&place.model, "Blue", &hidden("leg")).unwrap();
        place.variant = Some(Arc::new(blue));
        let one = disk(&home);
        one.give(place.clone(), hidden("seat"));
        assert!(one.write()[0].result.is_ok());
        assert_eq!(one.read(&place).unwrap().changes, hidden("seat"));
        // The one of the model as opened is another.
        let opened = Place {
            variant: None,
            ..place.clone()
        };
        assert!(one.read(&opened).unwrap().changes.is_empty());

        let before = place.clone();
        let blue = place.variant.as_ref().unwrap();
        let over = variants.keep_over(blue, &hidden("seat")).unwrap();
        place.variant = Some(Arc::new(over));
        one.give(place.clone(), hidden("seat"));
        assert!(one.write()[0].result.is_ok());
        assert!(one.list(&place.folder).models.is_empty());

        // The variant is taken back, and what was tried on it is there again.
        one.give(before.clone(), hidden("seat"));
        assert!(one.write()[0].result.is_ok());
        assert_eq!(one.list(&place.folder).models.len(), 1);
        let read = disk(&home).read(&before).unwrap();
        assert_eq!(read.changes, hidden("seat"));
    }

    #[test]
    fn a_file_that_goes_away_is_the_last_that_is_written() {
        let (home, place) = home();
        let one = disk(&home);
        one.give(place.clone(), hidden("leg"));
        assert!(one.write()[0].result.is_ok());
        let variants = Variants::of(&place.folder).unwrap();
        let tall = variants.keep(&place.model, "Tall", &hidden("leg")).unwrap();
        let on_tall = Place {
            variant: Some(Arc::new(tall.clone())),
            ..place.clone()
        };
        // What was tried on the model is on the variant from now on.
        one.give(place.clone(), Changes::default());
        one.give(on_tall, hidden("arm"));
        let written = one.write();
        assert!(written.iter().all(|written| written.result.is_ok()));
        let order: Vec<Option<String>> = written.iter().map(|it| it.place.name().1).collect();
        assert_eq!(order, [Some(tall.file), None]);
    }

    /// The files of the trials.
    fn files(home: &TempDir) -> Vec<PathBuf> {
        let all = fs::read_dir(home.path().join("state/trials")).unwrap();
        let all = all.map(|file| file.unwrap().path());
        all.filter(|file| file.extension().is_some_and(|it| it == "toml"))
            .collect()
    }

    #[test]
    fn a_file_waits_to_go_away_until_what_it_had_is_written_elsewhere() {
        let (home, place) = home();
        let variants = Variants::of(&place.folder).unwrap();
        let [tall, blue] = ["Tall", "Blue"].map(|name| {
            let kept = variants.keep(&place.model, name, &hidden("leg")).unwrap();
            Place {
                variant: Some(Arc::new(kept)),
                ..place.clone()
            }
        });
        let before = disk(&home);
        before.give(tall.clone(), hidden("arm"));
        assert!(before.write()[0].result.is_ok());
        // This one is not to be written over.
        let later = files(&home).remove(0);
        let text = fs::read_to_string(&later).unwrap();
        fs::write(&later, text.replace("version = 1", "version = 99")).unwrap();
        before.give(place.clone(), hidden("seat"));
        before.give(blue.clone(), hidden("back"));
        assert!(before.write().iter().all(|it| it.result.is_ok()));
        let blue = blue.variant.unwrap();
        variants.delete(&blue).unwrap();
        let bytes = || {
            let all = files(&home).into_iter();
            all.map(|file| (fs::read(&file).unwrap(), file))
                .collect::<HashMap<_, _>>()
        };
        let as_they_were = bytes();
        assert_eq!(as_they_were.len(), 3);

        // What was tried on the model, and on a variant that is gone, is on Tall from now on.
        let one = disk(&home);
        assert_eq!(one.read(&place).unwrap().changes, hidden("seat"));
        one.give(place.clone(), Changes::default());
        one.give_left(&place.folder, &place.model, &blue.file, Changes::default());
        one.give(tall.clone(), hidden("seat"));
        for _ in 0..2 {
            let written = one.write();
            assert_eq!(written.len(), 1);
            assert!(matches!(written[0].result, Err(TrialError::Later(..))));
            // Neither is given back meanwhile, nor taken away as it is asked for.
            let mut own = one.read(&place).unwrap();
            assert!(own.changes.is_empty());
            assert!(one.waits(&place.folder, &place.model).is_empty());
            assert!(one.bring_orphans(&place, &mut own).is_empty());
            assert_eq!(bytes(), as_they_were);
        }

        // The next try does both.
        fs::remove_file(&later).unwrap();
        assert!(one.write().iter().all(|it| it.result.is_ok()));
        assert_eq!(files(&home), [later]);
        assert_eq!(disk(&home).read(&tall).unwrap().changes, hidden("seat"));
    }

    #[test]
    fn a_gift_is_never_taken_for_another() {
        let (home, place) = home();
        let disk = disk(&home);
        let number = || {
            let held = lock(&disk.held);
            held[&place.key()].given.as_ref().unwrap().number
        };
        disk.give(place.clone(), hidden("leg"));
        let first = number();
        // What was known is dropped, while the first may still be on its way to the disk.
        disk.dispute(&place);
        assert!(disk.throw(place.clone()));
        disk.give(place.clone(), hidden("seat"));
        assert_ne!(number(), first);
    }

    #[test]
    fn a_disk_that_does_not_answer_does_not_hold_the_end() {
        let (home, place) = home();
        let disk = Arc::new(disk(&home));
        disk.give(place.clone(), hidden("leg"));
        let turn = lock(&disk.turn);
        let start = Instant::now();
        disk.clone().end_within(Duration::from_millis(50));
        assert!(start.elapsed() < Duration::from_secs(20));
        drop(turn);
    }
}
