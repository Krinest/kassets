//! What is typed in the scripts of a project and is not saved: how it is shown and written back, in
//! what it differs from the file, and how it is saved. `docs/scripts.md` says what is promised.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{fmt, io};

use crate::Folder;
use crate::folder::FolderError;
use crate::rewrite::{self, Step, Why};
use crate::scripts::MOST_BYTES;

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
    /// Its path or its place.
    File(FolderError),
    /// The text is larger than a script may be.
    TooLarge,
    Io(io::Error),
}

impl fmt::Display for NotSaved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Moved => f.write_str("the file is not where it was any more"),
            Self::Changed => f.write_str("the file was changed by something else"),
            Self::File(error) => error.fmt(f),
            Self::TooLarge => write!(f, "the text is larger than the {MOST_BYTES} bytes allowed"),
            Self::Io(error) if error.kind() == io::ErrorKind::StorageFull => {
                f.write_str("the disk is full")
            }
            Self::Io(error) => write!(f, "it cannot be written: {error}"),
        }
    }
}

impl std::error::Error for NotSaved {}

/// A script that was saved, with what takes it back.
#[derive(Clone, Debug)]
pub struct Saved {
    folder: Folder,
    step: Step,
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
    })
}

impl Saved {
    /// A script that was just written where there was nothing: to take it back takes its file away.
    pub fn of_new(folder: &Folder, script: &Path, text: &str) -> Self {
        Self {
            folder: folder.clone(),
            step: Step {
                path: script.to_owned(),
                before: None,
                after: Some(text.into()),
            },
        }
    }

    /// Puts back the bytes of before, unless something else wrote the file since.
    pub fn undo(&self) -> Result<(), NotSaved> {
        write(&self.folder, &self.step.reversed())
    }
}

fn write(folder: &Folder, step: &Step) -> Result<(), NotSaved> {
    // A folder on the way may have become a link to elsewhere.
    if folder.locate(&step.path).map_err(NotSaved::File)? != step.path {
        return Err(NotSaved::Moved);
    }
    rewrite::all(std::slice::from_ref(step)).map_err(|stopped| match stopped.why {
        Why::Changed => NotSaved::Changed,
        Why::Io(error) => NotSaved::Io(error),
    })
}
