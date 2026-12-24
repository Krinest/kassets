//! The trials of the opened folder on the disk. All that touches it is for the background: the
//! window only gives what there is to write, which costs nothing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use kassets_core::Folder;
use kassets_core::changes::Changes;
use kassets_core::changes::text::Wrong;
use kassets_core::trials::{Listed, SetAside, TrialError, TrialFile, Trials};

use super::back::lock;
use crate::output::message_line;

/// How long the end of the window waits for the last trials: a disk that does not answer does not
/// hold it.
const AT_THE_END: Duration = Duration::from_secs(2);

/// The opened folder, and a model in it.
type Key = (PathBuf, PathBuf);

pub struct Disk {
    trials: Trials,
    held: Mutex<HashMap<Key, Held>>,
    /// Held while a file is read or written: the window never takes it.
    turn: Mutex<()>,
    /// The number of the next gift. None is given twice: a write under way knows its own.
    next: AtomicU64,
}

/// What is known of the trial of a model.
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
    folder: Folder,
    changes: Changes,
    /// The user throws the trial away, whatever is in the file.
    is_thrown: bool,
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
    pub heard: Heard,
}

pub struct Written {
    pub folder: Folder,
    pub model: PathBuf,
    pub heard: Heard,
    pub result: Result<(), TrialError>,
}

fn key(folder: &Folder, model: &Path) -> Key {
    (folder.root().to_owned(), model.to_owned())
}

impl Disk {
    pub fn new(trials: Trials) -> Self {
        Self {
            trials,
            held: Mutex::default(),
            turn: Mutex::default(),
            next: AtomicU64::default(),
        }
    }

    /// What is to be written of a model, in place of what was given before.
    pub fn give(&self, folder: &Folder, model: &Path, changes: Changes) {
        self.put(folder, model, changes, false);
    }

    /// The trial of a model is thrown away. One that another window has written stays: whether there
    /// is one.
    pub fn throw(&self, folder: &Folder, model: &Path) -> bool {
        let is_disputed = {
            let mut held = lock(&self.held);
            let key = key(folder, model);
            let is_disputed = held.get(&key).is_some_and(|held| held.is_disputed);
            if is_disputed {
                held.remove(&key);
            }
            is_disputed
        };
        if !is_disputed {
            self.put(folder, model, Changes::default(), true);
        }
        is_disputed
    }

    fn put(&self, folder: &Folder, model: &Path, changes: Changes, is_thrown: bool) {
        let mut held = lock(&self.held);
        let held = held.entry(key(folder, model)).or_default();
        held.given = Some(Given {
            number: self.next.fetch_add(1, Ordering::Relaxed),
            folder: folder.clone(),
            changes,
            is_thrown,
        });
    }

    /// What the file holds is not what the window goes on from.
    pub fn dispute(&self, folder: &Folder, model: &Path) {
        if let Some(held) = lock(&self.held).get_mut(&key(folder, model)) {
            held.is_disputed = true;
        }
    }

    /// The trial of a model. What waits to be written is written first, and is the trial when it
    /// cannot be.
    pub fn read(&self, folder: &Folder, model: &Path) -> Result<Read, TrialError> {
        let _turn = lock(&self.turn);
        let key = key(folder, model);
        let written = self.write_one(&key, false);
        let heard = written.map(|written| written.heard).unwrap_or_default();
        let given = lock(&self.held).get(&key).and_then(|it| it.given.clone());
        if let Some(Given { changes, .. }) = given {
            return Ok(Read { changes, heard });
        }
        let opened = self.trials.open(folder, model);
        let mut held = lock(&self.held);
        let held = held.entry(key).or_default();
        held.file = None;
        let opened = opened?;
        held.file = Some(Arc::new(opened.file));
        Ok(Read {
            changes: opened.changes,
            heard: Heard {
                wrong: opened.wrong,
                set_aside: opened.set_aside.or(heard.set_aside),
            },
        })
    }

    /// The one of the other window, in place of what waits here.
    pub fn read_other(&self, folder: &Folder, model: &Path) -> Result<Read, TrialError> {
        lock(&self.held).remove(&key(folder, model));
        self.read(folder, model)
    }

    /// Writes all that waits. What cannot be written waits for the next time.
    pub fn write(&self) -> Vec<Written> {
        let _turn = lock(&self.turn);
        let held = lock(&self.held);
        let waiting = held.iter().filter(|(_, held)| held.given.is_some());
        let mut waiting: Vec<Key> = waiting.map(|(key, _)| key.clone()).collect();
        drop(held);
        waiting.sort();
        let written = waiting.iter().map(|key| self.write_one(key, false));
        written.flatten().collect()
    }

    /// The one of this window, in place of what another has written.
    pub fn write_over(&self, folder: &Folder, model: &Path) -> Option<Written> {
        let _turn = lock(&self.turn);
        self.write_one(&key(folder, model), true)
    }

    fn write_one(&self, key: &Key, is_over: bool) -> Option<Written> {
        let (given, file, is_disputed) = {
            let held = lock(&self.held);
            let held = held.get(key)?;
            (held.given.clone()?, held.file.clone(), held.is_disputed)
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
            folder: given.folder,
            model: key.1.clone(),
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
                let opened = self.trials.open(&given.folder, &key.1)?;
                let file = Arc::new(opened.file);
                if let Some(held) = lock(&self.held).get_mut(key) {
                    held.file = Some(file.clone());
                }
                *heard = Heard {
                    wrong: opened.wrong,
                    set_aside: opened.set_aside,
                };
                let is_other = !opened.changes.is_empty() && opened.changes != given.changes;
                if is_other && !is_over && !given.is_thrown {
                    return Err(TrialError::Changed);
                }
                file
            }
        };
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

    /// The models of a folder that have a trial.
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
        if lock(&self.held).values().all(|held| held.given.is_none()) {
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
            say(&self.model, error);
        }
    }
}

pub fn say(model: &Path, error: &TrialError) {
    let what = format!("its trial is not kept: {error}");
    message_line("warning", Some(&model.to_string_lossy()), None, &what);
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Instant;

    use kassets_core::changes::{Settings, Target};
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
    fn home() -> (TempDir, Folder, PathBuf) {
        let home = tempfile::tempdir().unwrap();
        let models = home.path().join("models");
        fs::create_dir(&models).unwrap();
        fs::write(models.join("chair.glb"), "not a model").unwrap();
        let folder = Folder::open(&models).unwrap();
        let model = folder.root().join("chair.glb");
        (home, folder, model)
    }

    fn disk(home: &TempDir) -> Disk {
        Disk::new(Trials::beside(&home.path().join("state/state.toml")))
    }

    #[test]
    fn what_waits_is_read_before_the_disk() {
        let (home, folder, model) = home();
        // The folder of the trials cannot be made.
        fs::write(home.path().join("state"), "a file").unwrap();
        let one = disk(&home);
        one.give(&folder, &model, hidden("leg"));
        assert!(one.write()[0].result.is_err());
        assert_eq!(one.read(&folder, &model).unwrap().changes, hidden("leg"));
        // It is written once it can be.
        fs::remove_file(home.path().join("state")).unwrap();
        assert!(one.write()[0].result.is_ok());
        assert!(one.write().is_empty());
        let other = disk(&home);
        assert_eq!(other.read(&folder, &model).unwrap().changes, hidden("leg"));
    }

    #[test]
    fn a_trial_that_was_not_read_is_not_covered() {
        let (home, folder, model) = home();
        let one = disk(&home);
        one.give(&folder, &model, hidden("leg"));
        assert!(one.write()[0].result.is_ok());

        let two = disk(&home);
        two.give(&folder, &model, hidden("seat"));
        for _ in 0..2 {
            let written = two.write();
            assert!(matches!(written[0].result, Err(TrialError::Changed)));
        }
        assert_eq!(
            disk(&home).read(&folder, &model).unwrap().changes,
            hidden("leg")
        );
        assert!(two.write_over(&folder, &model).unwrap().result.is_ok());
        assert_eq!(
            disk(&home).read(&folder, &model).unwrap().changes,
            hidden("seat")
        );
        // It is thrown away without being read.
        let three = disk(&home);
        assert!(!three.throw(&folder, &model));
        assert!(three.write()[0].result.is_ok());
        assert!(three.list(&folder).models.is_empty());
    }

    #[test]
    fn a_gift_is_never_taken_for_another() {
        let (home, folder, model) = home();
        let disk = disk(&home);
        let number = || {
            let held = lock(&disk.held);
            held[&key(&folder, &model)].given.as_ref().unwrap().number
        };
        disk.give(&folder, &model, hidden("leg"));
        let first = number();
        // What was known is dropped, while the first may still be on its way to the disk.
        disk.dispute(&folder, &model);
        assert!(disk.throw(&folder, &model));
        disk.give(&folder, &model, hidden("seat"));
        assert_ne!(number(), first);
    }

    #[test]
    fn a_disk_that_does_not_answer_does_not_hold_the_end() {
        let (home, folder, model) = home();
        let disk = Arc::new(disk(&home));
        disk.give(&folder, &model, hidden("leg"));
        let turn = lock(&disk.turn);
        let start = Instant::now();
        disk.clone().end_within(Duration::from_millis(50));
        assert!(start.elapsed() < Duration::from_secs(20));
        drop(turn);
    }
}
