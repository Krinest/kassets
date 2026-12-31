//! Several files written together: all of them, or none.
//!
//! The disk has no step for that. So all is checked, then all that is new is written beside, and
//! only then does each file take its place, which is one rename. When one of them cannot, those
//! before it are put back. A machine that stops in the middle leaves each file whole, the one of
//! before or the new one.

use std::fs::{self, File};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use tempfile::TempPath;

use crate::{own_file, project};

/// A file as it is before, and as it is after. None is without a file.
#[derive(Clone, Debug)]
pub struct Step {
    pub path: PathBuf,
    pub before: Option<Vec<u8>>,
    pub after: Option<Vec<u8>>,
}

/// Why nothing was written.
#[derive(Debug)]
pub struct Stopped {
    pub path: PathBuf,
    pub why: Why,
    /// The files that could not be put back: they are the new ones, or somebody else's.
    pub left: Vec<PathBuf>,
}

#[derive(Debug)]
pub enum Why {
    /// It does not hold what it did when it was read.
    Changed,
    Io(io::Error),
}

impl From<io::Error> for Why {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl Step {
    pub fn reversed(&self) -> Self {
        Self {
            path: self.path.clone(),
            before: self.after.clone(),
            after: self.before.clone(),
        }
    }

    /// A date says less than what the file holds. A link is not what was read.
    fn is_as_read(&self) -> Result<(), Why> {
        let is_same = !self.path.is_symlink() && holds(&self.path, self.before.as_deref())?;
        is_same.then_some(()).ok_or(Why::Changed)
    }

    /// Writes what is new beside the file. It is closed: there may be more of them than a program
    /// can hold open.
    fn prepare(&self) -> Result<Option<TempPath>, Why> {
        let Some(after) = &self.after else {
            project::rights_of(&self.path)?;
            return Ok(None);
        };
        let beside = project::write_beside(&self.path, after)?;
        Ok(Some(beside.into_temp_path()))
    }

    fn place(&self, beside: Option<TempPath>) -> Result<(), Why> {
        self.is_as_read()?;
        let placed = match beside {
            None => return fs::remove_file(&self.path).map_err(Why::Io),
            Some(beside) if self.before.is_some() => beside.persist(&self.path),
            Some(beside) => beside.persist_noclobber(&self.path),
        };
        placed.map_err(|error| match error.error.kind() {
            io::ErrorKind::AlreadyExists => Why::Changed,
            _ => Why::Io(error.error),
        })
    }
}

/// Whether a file holds these bytes, or is not there when it is None. No more is read than it takes to
/// know it: a model that was exported may be large.
pub(crate) fn holds(path: &Path, bytes: Option<&[u8]>) -> io::Result<bool> {
    // Before it is opened: a pipe would wait for ever.
    match fs::metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(bytes.is_none()),
        Err(error) => return Err(error),
        Ok(known) if !known.is_file() => {
            let what = format!("{} is not a file", path.display());
            return Err(own_file::invalid(what));
        }
        Ok(_) => {}
    }
    let Some(bytes) = bytes else {
        return Ok(false);
    };
    let mut there = Vec::new();
    let most = bytes.len() as u64 + 1;
    File::open(path)?.take(most).read_to_end(&mut there)?;
    Ok(there == bytes)
}

/// Does all the steps, or none of them.
pub fn all(steps: &[Step]) -> Result<(), Stopped> {
    all_with(steps, |_| {})
}

/// `meanwhile` is what happens just before a file takes its place: nothing, but for a test.
pub(crate) fn all_with(steps: &[Step], mut meanwhile: impl FnMut(&Path)) -> Result<(), Stopped> {
    let stopped = |step: &Step, why| Stopped {
        path: step.path.clone(),
        why,
        left: Vec::new(),
    };
    for step in steps {
        step.is_as_read().map_err(|why| stopped(step, why))?;
    }
    let mut ready = Vec::new();
    for step in steps {
        ready.push(step.prepare().map_err(|why| stopped(step, why))?);
    }
    for (rank, (step, beside)) in steps.iter().zip(ready).enumerate() {
        meanwhile(&step.path);
        if let Err(why) = step.place(beside) {
            let mut stopped = stopped(step, why);
            for done in steps[..rank].iter().rev() {
                let back = done.reversed();
                if back.prepare().and_then(|it| back.place(it)).is_err() {
                    stopped.left.push(back.path);
                }
            }
            return Err(stopped);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_cannot_be_written_puts_the_others_back() {
        let home = tempfile::tempdir().unwrap();
        let place = |name: &str| home.path().join(name);
        let text = |name: &str| fs::read_to_string(place(name)).ok();
        let step = |name: &str, before: Option<&str>, after: Option<&str>| Step {
            path: place(name),
            before: before.map(Into::into),
            after: after.map(Into::into),
        };
        // One is written over, one is made, one is taken away, and the last one stops it all.
        let steps = [
            step("a", Some("1"), Some("2")),
            step("b", None, Some("2")),
            step("c", Some("1"), None),
            step("d", Some("1"), Some("2")),
        ];
        let start = || {
            for name in ["a", "c", "d"] {
                fs::write(place(name), "1").unwrap();
            }
            let _ = fs::remove_file(place("b"));
        };
        let all_of = || ["a", "b", "c", "d"].map(text);
        let [one, two, mine] = ["1", "2", "mine"].map(|text| move || Some(text.to_owned()));

        start();
        let stopped = all_with(&steps, |path| {
            if path.ends_with("d") {
                assert_eq!(all_of()[..3], [two(), two(), None]);
                fs::write(path, "mine").unwrap();
            }
        });
        let stopped = stopped.unwrap_err();
        assert!(matches!(stopped.why, Why::Changed), "{stopped:?}");
        assert!(stopped.path == place("d") && stopped.left.is_empty());
        assert_eq!(all_of(), [one(), None, one(), mine()]);
        // Nothing is left beside.
        assert_eq!(fs::read_dir(home.path()).unwrap().count(), 3);

        // Somebody writes in one that is done: it is theirs, and it is said.
        start();
        let stopped = all_with(&steps, |path| {
            if path.ends_with("d") {
                fs::write(place("a"), "mine").unwrap();
                fs::write(path, "mine").unwrap();
            }
        });
        assert_eq!(stopped.unwrap_err().left, [place("a")]);
        assert_eq!(all_of(), [mine(), None, one(), mine()]);

        // What is not as it was read is seen before anything is written.
        start();
        fs::write(place("c"), "mine").unwrap();
        let stopped = all_with(&steps, |_| panic!("nothing is written"));
        assert_eq!(stopped.unwrap_err().path, place("c"));

        start();
        all(&steps).unwrap();
        assert_eq!(all_of(), [two(), two(), None, two()]);
        let back: Vec<Step> = steps.iter().rev().map(Step::reversed).collect();
        all(&back).unwrap();
        assert_eq!(all_of(), [one(), None, one(), one()]);
    }
}
