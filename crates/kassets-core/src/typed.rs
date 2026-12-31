//! What is typed in the scripts of a project and is not saved: how it is shown and written back, in
//! what it differs from the file, and how it is saved. `docs/scripts.md` says what is promised.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::{fmt, fs, io};

use crate::Folder;
use crate::by_hand::writing::{Change, NotWritten};
use crate::folder::FolderError;
use crate::own_file::refusal;
use crate::rewrite::{self, Step, Why};
use crate::scripts::MOST_BYTES;
use crate::solids::grouped;

/// What some editors write before a text. It is not shown.
const MARK: &str = "\u{feff}";

/// Lines taken away and added that are told one from the other. Past it, all that is between the
/// first change and the last is one change.
const MOST_STEPS: usize = 1_000;

/// The texts that stand for those of the disk, by the real paths of their scripts. A copy costs
/// nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Typed(Arc<BTreeMap<PathBuf, Arc<str>>>);

impl Typed {
    pub fn get(&self, script: &Path) -> Option<&Arc<str>> {
        self.0.get(script)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The same, with this text for a script.
    pub fn with(&self, script: &Path, text: Arc<str>) -> Self {
        let mut texts = BTreeMap::clone(&self.0);
        texts.insert(script.to_owned(), text);
        Self(Arc::new(texts))
    }

    /// The same, where this script is as the disk has it.
    pub fn without(&self, script: &Path) -> Self {
        if !self.0.contains_key(script) {
            return self.clone();
        }
        let mut texts = BTreeMap::clone(&self.0);
        texts.remove(script);
        Self(Arc::new(texts))
    }
}

impl FromIterator<(PathBuf, Arc<str>)> for Typed {
    fn from_iter<T: IntoIterator<Item = (PathBuf, Arc<str>)>>(texts: T) -> Self {
        Self(Arc::new(texts.into_iter().collect()))
    }
}

/// The text of a file as it is shown: its lines end with `\n`.
pub fn shown(file: &str) -> Cow<'_, str> {
    let text = file.strip_prefix(MARK).unwrap_or(file);
    if text.contains("\r\n") {
        Cow::Owned(text.replace("\r\n", "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

/// What a file has to hold for a text that was typed over it. A line that was not touched keeps the
/// end it had, and a new one ends as the one before it.
pub fn written(file: &str, typed: &str) -> String {
    let typed = shown(typed);
    if typed == shown(file) {
        return file.to_owned();
    }
    let text = file.strip_prefix(MARK).unwrap_or(file);
    let mark = &file[..file.len() - text.len()];
    let (long, all) = (text.matches("\r\n").count(), text.matches('\n').count());
    if long == 0 {
        return format!("{mark}{typed}");
    }
    if long == all {
        return format!("{mark}{}", typed.replace('\n', "\r\n"));
    }
    let (before, after) = (lines(text), lines(&typed));
    let bare = |lines: &[&str]| Vec::from_iter(lines.iter().map(|line| parted(line).0.to_owned()));
    let mut own = vec![None; after.len()];
    let changes = changes(&bare(&before), &bare(&after));
    let last = (before.len()..before.len(), after.len()..after.len());
    let (mut from, mut to) = (0, 0);
    for (old, new) in changes.into_iter().chain([last]) {
        // What comes before a change is the same on both sides.
        for (line, own) in before[from..old.start].iter().zip(&mut own[to..new.start]) {
            *own = Some(parted(line).1);
        }
        (from, to) = (old.end, new.end);
    }
    let mut end = before.first().map_or("\n", |line| parted(line).1);
    let mut file = mark.to_owned();
    for (line, own) in after.iter().zip(own) {
        let (words, ending) = parted(line);
        file.push_str(words);
        if !ending.is_empty() {
            // The last line of the file may have had none.
            end = own.filter(|own| !own.is_empty()).unwrap_or(end);
            file.push_str(end);
        }
    }
    file
}

/// A line that is not the same in two texts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Removed(String),
    Added(String),
}

/// The lines that a text takes from its file, and those it brings, in the order they are read.
pub fn changed(file: &str, typed: &str) -> Vec<Line> {
    let (file, typed) = (shown(file), shown(typed));
    let (before, after) = (lines(&file), lines(&typed));
    let mut found = Vec::new();
    for (old, new) in changes(&before, &after) {
        let words = |line: &&str| parted(line).0.to_owned();
        found.extend(before[old].iter().map(words).map(Line::Removed));
        found.extend(after[new].iter().map(words).map(Line::Added));
    }
    found
}

/// The lines of a text, each with its end.
fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// A line without its end, and its end.
fn parted(line: &str) -> (&str, &str) {
    let words = line.strip_suffix('\n').unwrap_or(line);
    let words = match words.len() < line.len() {
        true => words.strip_suffix('\r').unwrap_or(words),
        false => words,
    };
    line.split_at(words.len())
}

/// The places where two lists differ, in both, in order. What is between two of them is the same.
fn changes<T: PartialEq>(before: &[T], after: &[T]) -> Vec<(Range<usize>, Range<usize>)> {
    let start = before.iter().zip(after).take_while(|(a, b)| a == b).count();
    let (old, new) = (&before[start..], &after[start..]);
    let end = old.iter().rev().zip(new.iter().rev());
    let end = end.take_while(|(a, b)| a == b).count();
    let (old, new) = (&old[..old.len() - end], &new[..new.len() - end]);
    let mut changes = Vec::new();
    let (mut a, mut b) = (0, 0);
    for (x, y) in alike(old, new).into_iter().chain([(old.len(), new.len())]) {
        if (a, b) != (x, y) {
            changes.push((start + a..start + x, start + b..start + y));
        }
        (a, b) = (x + 1, y + 1);
    }
    changes
}

/// The places of what two lists have in common, in order, with as few steps from one to the other as
/// can be: this is the algorithm of Myers. Nothing when it takes too many of them.
fn alike<T: PartialEq>(old: &[T], new: &[T]) -> Vec<(usize, usize)> {
    // A diagonal holds the places as far from each other in both lists. After `step` steps, those
    // that can be reached are the ones from `-step` to `step`: they are written from zero, one more
    // on each side, and `row[at]` is how far in `old` the one of `at` goes.
    let most = MOST_STEPS.min(old.len() + new.len());
    let zero = most + 1;
    let mut far = vec![0; 2 * most + 3];
    let mut rows = Vec::new();
    // Whether a diagonal is reached by a line that is added, and from how far.
    let reach = |row: &[usize], at: usize, (first, last): (usize, usize)| {
        let is_added = at == first || (at != last && row[at - 1] < row[at + 1]);
        match is_added {
            true => (true, row[at + 1]),
            false => (false, row[at - 1] + 1),
        }
    };
    for step in 0..=most {
        let ends = (zero - step, zero + step);
        rows.push(far[..ends.1 + 2].to_vec());
        for at in (ends.0..=ends.1).step_by(2) {
            let (_, mut x) = reach(&far, at, ends);
            // `y` is `x` less the diagonal.
            let mut y = x + zero - at;
            while x < old.len() && y < new.len() && old[x] == new[y] {
                (x, y) = (x + 1, y + 1);
            }
            far[at] = x;
            if x < old.len() || y < new.len() {
                continue;
            }
            // Back to the start.
            let mut found = Vec::new();
            let mut at = at;
            for (step, row) in rows.iter().enumerate().rev() {
                let (is_added, from) = reach(row, at, (zero - step, zero + step));
                while x > from {
                    x -= 1;
                    found.push((x, x + zero - at));
                }
                if is_added {
                    at += 1;
                } else {
                    at -= 1;
                    x -= 1;
                }
            }
            found.reverse();
            return found;
        }
    }
    Vec::new()
}

/// Why a script is not saved, or its save not taken back. Nothing is written.
#[derive(Debug)]
pub enum NotSaved {
    /// It is not where it was found in the project.
    Moved,
    /// It does not hold what was read, or saved: something else wrote it.
    Changed,
    /// It was gone, and something has its place, or the one of a folder that leads to it.
    Taken,
    /// Its path or its place.
    File(FolderError),
    /// The text is larger than a script may be.
    TooLarge,
    Io(io::Error),
    /// Something else has to be done first, which this says.
    Refused(String),
}

impl fmt::Display for NotSaved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Moved => f.write_str("the file is not where it was any more"),
            Self::Changed => f.write_str("the file was changed by something else"),
            Self::Taken => f.write_str("something is at its place: it is left as it is"),
            Self::File(error) => error.fmt(f),
            Self::TooLarge => write!(
                f,
                "the text is larger than the {} bytes allowed",
                grouped(MOST_BYTES)
            ),
            Self::Io(error) => write!(f, "it cannot be written: {}", refusal(error)),
            Self::Refused(what) => f.write_str(what),
        }
    }
}

impl std::error::Error for NotSaved {}

/// A script that was saved, with what takes it back.
#[derive(Clone, Debug)]
pub struct Saved {
    folder: Folder,
    step: Step,
    /// The folders that were made for it, the first one holding the others.
    made: Vec<PathBuf>,
}

/// Writes a script of a project in place of what was read of it, whole or not at all. `script` is
/// its real path, and `folder` is the one of the project. It is for the background.
pub fn save(folder: &Folder, script: &Path, before: &str, after: &str) -> Result<Saved, NotSaved> {
    if after.len() as u64 > MOST_BYTES {
        return Err(NotSaved::TooLarge);
    }
    let step = Step {
        path: script.to_owned(),
        before: Some(before.into()),
        after: Some(after.into()),
    };
    write(folder, &step)?;
    Ok(Saved {
        folder: folder.clone(),
        step,
        made: Vec::new(),
    })
}

/// Writes files of a project together, all of them or none. One without a `before` is made at its place,
/// over nothing, as [`save_again`] does. All of it is checked before the first one is written. The paths
/// are real ones, each there once. It is for the background.
pub fn save_all(folder: &Folder, changes: &[Change]) -> Result<Vec<Saved>, NotWritten> {
    let mut all: Vec<Saved> = Vec::with_capacity(changes.len());
    let leave = |all: &[Saved]| all.iter().rev().for_each(Saved::leave_folders);
    for change in changes {
        let (path, before) = (&change.path, change.before.as_deref());
        let mut saved = Saved::of(folder, path, before, &change.after);
        let is_ready = match before {
            _ if change.after.len() as u64 > MOST_BYTES => Err(NotSaved::TooLarge),
            Some(_) => is_in_place(folder, path),
            None => make_place(folder, path, &mut saved.made),
        };
        all.push(saved);
        if let Err(why) = is_ready {
            leave(&all);
            return Err(NotWritten {
                path: path.clone(),
                why,
                left: Vec::new(),
            });
        }
    }
    let steps: Vec<Step> = all.iter().map(|saved| saved.step.clone()).collect();
    if let Err(mut stopped) = written_together(&steps) {
        leave(&all);
        let is_new = |step: &Step| step.path == stopped.path && step.before.is_none();
        if matches!(stopped.why, NotSaved::Changed) && steps.iter().any(is_new) {
            stopped.why = NotSaved::Taken;
        }
        return Err(stopped);
    }
    Ok(all)
}

/// Puts back what files held before they were written together: all of them, or none when something else
/// wrote one of them since. The last one that was written is the first to go back.
pub fn undo_all(saved: &[Saved]) -> Result<(), NotWritten> {
    for one in saved {
        is_in_place(&one.folder, &one.step.path).map_err(|why| NotWritten {
            path: one.step.path.clone(),
            why,
            left: Vec::new(),
        })?;
    }
    let back: Vec<Step> = saved.iter().rev().map(|one| one.step.reversed()).collect();
    written_together(&back)?;
    saved.iter().rev().for_each(Saved::leave_folders);
    Ok(())
}

/// Whether a script of a project is not at its place any more: nothing leads to its text. When the
/// disk does not say it, it may be there.
pub fn is_gone(folder: &Folder, script: &Path) -> bool {
    match folder.locate(script) {
        Ok(real) => real != script,
        Err(FolderError::Io(_)) => false,
        Err(_) => true,
    }
}

/// Writes a script of a project that is gone at its place again, over nothing: neither a file that
/// came back, nor a link, wherever it leads. The folders that are missing are made, in the project
/// alone. `script` is the real path it had. It is for the background.
pub fn save_again(folder: &Folder, script: &Path, text: &str) -> Result<Saved, NotSaved> {
    save_again_while(folder, script, text, || {})
}

/// `meanwhile` is what happens before the file is written: nothing, but for a test.
fn save_again_while(
    folder: &Folder,
    script: &Path,
    text: &str,
    meanwhile: impl FnOnce(),
) -> Result<Saved, NotSaved> {
    if text.len() as u64 > MOST_BYTES {
        return Err(NotSaved::TooLarge);
    }
    let mut saved = Saved::of_new(folder, script, text);
    let done = make_place_while(folder, script, &mut saved.made, meanwhile).and_then(|()| {
        rewritten(&saved.step).map_err(|why| match why {
            NotSaved::Changed => NotSaved::Taken,
            why => why,
        })
    });
    if let Err(why) = done {
        saved.leave_folders();
        return Err(why);
    }
    Ok(saved)
}

/// Makes the folders that lead to a file that is not there, and says which.
fn make_place(folder: &Folder, file: &Path, made: &mut Vec<PathBuf>) -> Result<(), NotSaved> {
    make_place_while(folder, file, made, || {})
}

fn make_place_while(
    folder: &Folder,
    file: &Path,
    made: &mut Vec<PathBuf>,
    meanwhile: impl FnOnce(),
) -> Result<(), NotSaved> {
    let below = file.strip_prefix(folder.root()).ok();
    let is_plain = |below: &&Path| {
        let mut names = below.components();
        names.all(|name| matches!(name, Component::Normal(_)))
    };
    let below = below.filter(is_plain).and_then(Path::parent);
    let below = below.ok_or(NotSaved::File(FolderError::Outside))?;
    make_folders(folder.root(), below, made)?;
    meanwhile();
    let parent = folder.root().join(below);
    // One of them may have become a link to elsewhere.
    match fs::canonicalize(&parent).map_err(NotSaved::Io)? == parent {
        true => Ok(()),
        false => Err(NotSaved::Taken),
    }
}

/// Makes the folders of a path that are missing, one in the other, and says which.
fn make_folders(root: &Path, below: &Path, made: &mut Vec<PathBuf>) -> Result<(), NotSaved> {
    let mut at = root.to_owned();
    for name in below {
        at.push(name);
        match fs::create_dir(&at) {
            Ok(()) => made.push(at.clone()),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                // A link is not entered, wherever it leads.
                if !fs::symlink_metadata(&at).map_err(NotSaved::Io)?.is_dir() {
                    return Err(NotSaved::Taken);
                }
            }
            Err(error) => return Err(NotSaved::Io(error)),
        }
    }
    Ok(())
}

impl Saved {
    /// A script that was just written where there was nothing: to take it back takes its file away.
    pub fn of_new(folder: &Folder, script: &Path, text: &str) -> Self {
        Self::of(folder, script, None, text)
    }

    /// A file that was just written with others, over what it held before. To take it back puts that there
    /// again, or takes the file away when there was none.
    pub fn of(folder: &Folder, file: &Path, before: Option<&str>, after: &str) -> Self {
        Self {
            folder: folder.clone(),
            step: Step {
                path: file.to_owned(),
                before: before.map(Into::into),
                after: Some(after.into()),
            },
            made: Vec::new(),
        }
    }

    /// Puts back the bytes of before, unless something else wrote the file since. The folders that
    /// were made for it go with it.
    pub fn undo(&self) -> Result<(), NotSaved> {
        write(&self.folder, &self.step.reversed())?;
        self.leave_folders();
        Ok(())
    }

    /// Takes away the folders that were made, but for those that hold something.
    fn leave_folders(&self) {
        for made in self.made.iter().rev() {
            // It refuses one that is not empty.
            let _ = fs::remove_dir(made);
        }
    }
}

fn write(folder: &Folder, step: &Step) -> Result<(), NotSaved> {
    is_in_place(folder, &step.path)?;
    rewritten(step)
}

/// A folder on the way may have become a link to elsewhere.
fn is_in_place(folder: &Folder, file: &Path) -> Result<(), NotSaved> {
    match folder.locate(file).map_err(NotSaved::File)? == file {
        true => Ok(()),
        false => Err(NotSaved::Moved),
    }
}

fn rewritten(step: &Step) -> Result<(), NotSaved> {
    written_together(std::slice::from_ref(step)).map_err(|stopped| stopped.why)
}

fn written_together(steps: &[Step]) -> Result<(), NotWritten> {
    rewrite::all(steps).map_err(|stopped| NotWritten {
        path: stopped.path,
        why: match stopped.why {
            Why::Changed => NotSaved::Changed,
            Why::Io(error) => NotSaved::Io(error),
        },
        left: stopped.left,
    })
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn what_comes_while_a_script_is_made_again_is_left() {
        let home = tempfile::tempdir().unwrap();
        let home = fs::canonicalize(home.path()).unwrap();
        let (root, elsewhere) = (home.join("project"), home.join("elsewhere"));
        for folder in [&root, &elsewhere] {
            fs::create_dir(folder).unwrap();
        }
        let folder = Folder::open(&root).unwrap();
        let seats = root.join("seats");
        let script = seats.join("chair.kasset");

        let comes = || fs::write(&script, "theirs").unwrap();
        let refused = save_again_while(&folder, &script, "mine", comes).unwrap_err();
        assert!(matches!(refused, NotSaved::Taken), "{refused}");
        // Nor is its folder taken away, as it holds something now.
        assert_eq!(fs::read_to_string(&script).unwrap(), "theirs");
        assert_eq!(fs::read_dir(&seats).unwrap().count(), 1);
        fs::remove_dir_all(&seats).unwrap();

        let turns = || {
            fs::remove_dir(&seats).unwrap();
            symlink(&elsewhere, &seats).unwrap();
        };
        let refused = save_again_while(&folder, &script, "mine", turns).unwrap_err();
        assert!(matches!(refused, NotSaved::Taken), "{refused}");
        assert!(seats.is_symlink() && fs::read_dir(&elsewhere).unwrap().count() == 0);
    }
}
