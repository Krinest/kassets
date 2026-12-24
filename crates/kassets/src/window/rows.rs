//! The models of the list, sorted by name or searched, and those that are chosen: plain values,
//! which know nothing of a window.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::mem;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use gpui_kit::SharedString;
use kassets_core::search::{Entry, Index, Query};

use super::choice::{Choice, How};
use crate::output::shown;

/// The words of a search that are looked for alone when nothing is found.
pub const ALONE: usize = 6;

/// The place of a model that is not in the list.
const NOWHERE: usize = usize::MAX;

/// Where a model is in the list. It stays the same while others come before it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// In lowercase.
    name: String,
    pub path: PathBuf,
}

impl Place {
    fn of(path: PathBuf) -> Self {
        Self {
            name: name_of(&path).to_lowercase(),
            path,
        }
    }
}

/// The file without its extension.
fn name_of(path: &Path) -> String {
    shown(&path.file_stem().unwrap_or_default().to_string_lossy())
}

#[derive(Clone)]
pub struct Row {
    pub place: Place,
    /// The file without its extension.
    pub name: SharedString,
    pub format: &'static str,
    /// From the opened folder. None when the model is directly in it.
    pub folder: Option<SharedString>,
    /// When it came in the list.
    pub arrived: Option<Instant>,
    /// When it began to leave it.
    pub leaving: Option<Instant>,
    /// It is not in the folder any more, and stays as long as it is the chosen one.
    pub is_lost: bool,
    /// Its name as it is searched, until the index takes it.
    entry: Option<Entry>,
    /// Its number in the index: it stays the same while others come and go, and is the one it has
    /// when it comes back.
    pub number: usize,
}

impl Row {
    pub fn of(root: &Path, path: PathBuf) -> Self {
        #[cfg(test)]
        MADE.set(MADE.get() + 1);
        let text = |path: &Path| shown(&path.to_string_lossy());
        let extension = path.extension().unwrap_or_default();
        let is = |known: &str| extension.eq_ignore_ascii_case(known);
        let below = path.strip_prefix(root).unwrap_or(&path);
        let entry = Entry::new(below.to_owned());
        let folder = path.parent().and_then(|at| at.strip_prefix(root).ok());
        let folder = folder.filter(|folder| !folder.as_os_str().is_empty());
        Self {
            name: name_of(&path).into(),
            format: if is("fbx") {
                "FBX"
            } else if is("glb") {
                "GLB"
            } else {
                "glTF"
            },
            folder: folder.map(|folder| text(folder).into()),
            arrived: None,
            leaving: None,
            is_lost: false,
            entry: Some(entry),
            number: 0,
            place: Place::of(path),
        }
    }
}

#[cfg(test)]
thread_local! {
    /// The rows that were prepared.
    pub static MADE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// What was seen of a model once it was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// It cannot be read.
    Unreadable,
    /// It is shown without some of its textures.
    Incomplete,
}

/// The list is what is found while something is looked for, else every model.
#[derive(Default)]
pub struct Rows {
    /// Every model, by its name.
    list: Vec<Row>,
    index: Index,
    /// Where each model of the index is in `list`.
    places: Vec<usize>,
    /// The numbers of those that left.
    left: HashMap<PathBuf, usize>,
    /// What is typed.
    text: String,
    query: Option<Query>,
    /// Where those that are found are in `list`, the best first.
    found: Option<Vec<usize>>,
    /// The number of each model of the list, which it keeps wherever it goes.
    order: Rc<[usize]>,
    alone: Vec<(String, usize)>,
    choice: Choice,
    /// Those with nothing to say have none.
    marks: HashMap<PathBuf, Mark>,
    /// The searches made since the start.
    #[cfg(test)]
    pub searches: usize,
}

impl Rows {
    /// The list is already sorted: the sort finds it as one run, and only merges the new ones.
    /// One that is there already stays as it is. Whether there are more models than before.
    pub fn add(&mut self, mut rows: Vec<Row>) -> bool {
        let mut is_back = false;
        rows.retain(|row| {
            let Some(at) = self.at(&row.place) else {
                return true;
            };
            let there = &mut self.list[at];
            there.leaving = None;
            is_back |= mem::take(&mut there.is_lost);
            false
        });
        if rows.is_empty() {
            return is_back;
        }
        let mut back = HashSet::new();
        for row in &mut rows {
            if let Some(number) = self.left.remove(&row.place.path) {
                row.number = number;
                // The index has it.
                row.entry = None;
                back.insert(number);
            } else {
                row.number = self.places.len();
                self.places.push(NOWHERE);
            }
        }
        if !back.is_empty() {
            self.index.come_back(&back);
        }
        self.index
            .add(rows.iter_mut().filter_map(|row| row.entry.take()));
        self.list.extend(rows);
        self.list.sort_by(|one, other| one.place.cmp(&other.place));
        self.put();
        true
    }

    /// Each model of the list is where it is.
    fn put(&mut self) {
        for (at, row) in self.list.iter().enumerate() {
            self.places[row.number] = at;
        }
        self.seek();
    }

    /// Takes models out of the list, and says the numbers of those that left it. They are not chosen
    /// any more, but for one that is chosen alone: it stays, and is said to be lost.
    pub fn remove(&mut self, paths: &[PathBuf]) -> HashSet<usize> {
        let places = paths.iter().filter_map(|path| self.at_path(path));
        let mut out: HashSet<usize> = places.map(|at| self.list[at].number).collect();
        if self.choice.count() > 1 {
            let sight = self.order.iter().copied();
            let sight: Vec<usize> = sight.filter(|one| !out.contains(one)).collect();
            self.choice.keep(&sight);
        }
        if let Some(on) = self.choice.on().filter(|on| out.contains(on)) {
            out.remove(&on);
            let row = &mut self.list[self.places[on]];
            row.is_lost = true;
            row.leaving = None;
        }
        if out.is_empty() {
            return out;
        }
        for number in &out {
            let path = &self.list[self.places[*number]].place.path;
            self.marks.remove(path);
            self.left.insert(path.clone(), *number);
            self.places[*number] = NOWHERE;
        }
        self.list.retain(|row| !out.contains(&row.number));
        self.index.leave(&out);
        self.put();
        out
    }

    /// A model begins to leave. Not one that did already, nor the one that is chosen alone.
    pub fn fade(&mut self, path: &Path, now: Instant) -> bool {
        let Some(at) = self.at_path(path) else {
            return false;
        };
        let is_alone = self.choice.count() < 2;
        let row = &mut self.list[at];
        if row.leaving.is_some() || (is_alone && self.choice.on() == Some(row.number)) {
            return false;
        }
        row.leaving = Some(now);
        true
    }

    fn at_path(&self, path: &Path) -> Option<usize> {
        self.at(&Place::of(path.to_owned()))
    }

    /// Whether a model is no longer in the folder.
    pub fn is_lost(&self, place: &Place) -> bool {
        self.at(place).is_none_or(|at| self.list[at].is_lost)
    }

    /// The one that was chosen as it left the folder, once another is.
    pub fn lost_behind(&self) -> Option<&Path> {
        let on = self.choice.on();
        let mut lost = self.list.iter().filter(|row| row.is_lost);
        let lost = lost.find(|row| Some(row.number) != on);
        lost.map(|row| &*row.place.path)
    }

    /// Looks for what is typed. Whether it is something else than before.
    pub fn search(&mut self, text: &str) -> bool {
        if self.text == text {
            return false;
        }
        text.clone_into(&mut self.text);
        self.query = Query::new(text);
        self.seek();
        // What is out of sight is not chosen any more: nothing is changed there.
        if self.choice.count() > 1 {
            self.choice.keep(&self.order);
        }
        true
    }

    fn seek(&mut self) {
        self.alone.clear();
        let Some(query) = &self.query else {
            self.found = None;
            self.order = self.list.iter().map(|row| row.number).collect();
            return;
        };
        #[cfg(test)]
        {
            self.searches += 1;
        }
        self.order = self.index.numbers(query).into_iter().collect();
        let places = self.order.iter().map(|number| self.places[*number]);
        let found: Vec<usize> = places.collect();
        if found.is_empty() {
            self.alone = self.count_alone();
        }
        self.found = Some(found);
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn query(&self) -> Option<&Query> {
        self.query.as_ref()
    }

    /// When nothing is found, each word that is typed and how many models it finds alone, but for
    /// those that find none either.
    pub fn alone(&self) -> &[(String, usize)] {
        &self.alone
    }

    fn count_alone(&self) -> Vec<(String, usize)> {
        let mut words: Vec<&str> = Vec::new();
        for word in self.text.split_whitespace() {
            if !words.contains(&word) {
                words.push(word);
            }
            if words.len() == ALONE {
                break;
            }
        }
        if words.len() < 2 {
            // It is the whole of what was looked for.
            return Vec::new();
        }
        let counted = words.into_iter().filter_map(|word| {
            let count = self.index.count(&Query::new(word)?);
            (count > 0).then(|| (word.to_owned(), count))
        });
        counted.collect()
    }

    /// How many models are in the list.
    pub fn len(&self) -> usize {
        self.found.as_ref().map_or(self.list.len(), Vec::len)
    }

    /// How many there are, found or not.
    pub fn total(&self) -> usize {
        self.list.len()
    }

    pub fn get(&self, index: usize) -> Option<&Row> {
        let at = match &self.found {
            Some(found) => *found.get(index)?,
            None => index,
        };
        self.list.get(at)
    }

    /// The number of each model of the list, in its order.
    pub fn order(&self) -> Rc<[usize]> {
        self.order.clone()
    }

    /// None when it is not in the list, or not found.
    pub fn index_of(&self, place: &Place) -> Option<usize> {
        let at = self.at(place)?;
        match &self.found {
            Some(found) => found.iter().position(|one| *one == at),
            None => Some(at),
        }
    }

    /// Where it is among all the models.
    fn at(&self, place: &Place) -> Option<usize> {
        let order = |row: &Row| -> Ordering { row.place.cmp(place) };
        self.list.binary_search_by(order).ok()
    }

    pub fn number_of(&self, place: &Place) -> Option<usize> {
        self.at(place).map(|at| self.list[at].number)
    }

    /// A model of the folder, found or not.
    pub fn find(&self, path: &Path) -> Option<&Row> {
        self.at_path(path).map(|at| &self.list[at])
    }

    /// Every model of the folder, by its number.
    pub fn paths(&self) -> Vec<(usize, PathBuf)> {
        let rows = self.list.iter().filter(|row| !row.is_lost);
        rows.map(|row| (row.number, row.place.path.clone()))
            .collect()
    }

    /// The one the keys are on, whose picture is shown.
    pub fn chosen(&self) -> Option<&Place> {
        self.chosen_row().map(|row| &row.place)
    }

    /// It stays the chosen one when what is typed does not find it.
    pub fn chosen_row(&self) -> Option<&Row> {
        self.list.get(*self.places.get(self.choice.on()?)?)
    }

    pub fn chosen_number(&self) -> Option<usize> {
        self.choice.on()
    }

    /// How many are chosen.
    pub fn count_chosen(&self) -> usize {
        self.choice.count()
    }

    pub fn is_chosen(&self, row: &Row) -> bool {
        self.choice.has(row.number)
    }

    /// The numbers of those that are chosen. Several are all in the list, and one alone may not be.
    pub fn chosen_numbers(&self) -> Vec<usize> {
        self.choice.numbers().collect()
    }

    pub fn chosen_index(&self) -> Option<usize> {
        self.index_of(self.chosen()?)
    }

    pub fn mark(&self, place: &Place) -> Option<Mark> {
        self.marks.get(&place.path).copied()
    }

    /// Marks a model, or takes its mark away. Whether something changed.
    pub fn set_mark(&mut self, path: PathBuf, mark: Option<Mark>) -> bool {
        let before = match mark {
            Some(mark) => self.marks.insert(path, mark),
            None => self.marks.remove(&path),
        };
        before != mark
    }

    /// Whether the keys are on another one.
    pub fn choose(&mut self, index: usize, how: How) -> bool {
        let Some(number) = self.get(index).map(|row| row.number) else {
            return false;
        };
        self.change(|rows, choice| choice.choose(number, how, || rows.order.to_vec()))
    }

    /// Chooses a model alone, also when it is not found. Whether there is one.
    pub fn choose_path(&mut self, path: &Path) -> bool {
        let Some(number) = self.find(path).map(|row| row.number) else {
            return false;
        };
        self.change(|_, choice| choice.choose(number, How::Alone, Vec::new));
        true
    }

    /// Chooses all that is in the list. Whether the keys are on another one.
    pub fn choose_all(&mut self) -> bool {
        self.change(|rows, choice| {
            let is_there = |one: &usize| !rows.list[rows.places[*one]].is_lost;
            let sight: Vec<usize> = rows.order.iter().copied().filter(is_there).collect();
            choice.choose_all(&sight);
        })
    }

    /// Comes back to the one the keys are on.
    pub fn choose_one(&mut self) {
        self.choice.choose_one();
    }

    fn change(&mut self, change: impl FnOnce(&Self, &mut Choice)) -> bool {
        let mut choice = mem::take(&mut self.choice);
        let before = choice.on();
        change(self, &mut choice);
        self.choice = choice;
        self.choice.on() != before
    }
}
