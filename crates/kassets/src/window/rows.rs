//! The models of the list, sorted by name or searched, all of them or those of a category, and those
//! that are chosen: plain values, which know nothing of a window. The variants of the models are rows
//! too, beside them and not among them. A model has a row for each object it is folded under.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::mem;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use gpui_kit::SharedString;
use kassets_core::exports::Filed;
use kassets_core::made_of::Placing;
use kassets_core::scripts::is_script;
use kassets_core::search::{Entry, Index, Query};

use super::choice::{At, Choice, How};
use super::tabs::end;
use super::variants::{Named, in_order};
use crate::output::shown;

/// The words of a search that are looked for alone when nothing is found.
pub const ALONE: usize = 6;

/// The place of a model that is not in the list.
const NOWHERE: usize = usize::MAX;

/// The numbers of the variants go from here: no folder has as many models.
const VARIANTS: usize = 1 << 31;

/// The keys of the rows that are folded under an object go from here.
const PIECES: usize = 3 << 30;

/// Where a model is in the list. It stays the same while others come before it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// In lowercase.
    name: String,
    pub path: PathBuf,
    /// The file of a variant of the model at this path. None for the model.
    pub variant: Option<SharedString>,
}

impl Place {
    fn of(path: PathBuf) -> Self {
        Self {
            name: name_of(&path).to_lowercase(),
            path,
            variant: None,
        }
    }

    /// The same model with another of its variants, or none.
    pub fn wearing(self, variant: Option<SharedString>) -> Self {
        Self { variant, ..self }
    }
}

impl Row {
    /// What tells its element from the others.
    pub fn id(&self) -> String {
        let path = self.place.path.to_string_lossy();
        match &self.place.variant {
            Some(file) => format!("model-{path}#{file}"),
            None => format!("model-{path}"),
        }
    }

    /// Whether it is a model of the project. A file is one only in a folder that has no script.
    pub fn is_script(&self) -> bool {
        is_script(&self.place.path)
    }

    /// Its name, and what tells it from another model of the same name.
    pub fn said(&self) -> SharedString {
        match &self.apart {
            Some(apart) => format!("{} · {apart}", self.name).into(),
            None => self.name.clone(),
        }
    }
}

/// The file without its extension.
pub fn name_of(path: &Path) -> String {
    shown(&path.file_stem().unwrap_or_default().to_string_lossy())
}

#[derive(Clone)]
pub struct Row {
    pub place: Place,
    /// The file without its extension, or the name of a variant.
    pub name: SharedString,
    pub format: &'static str,
    /// From the opened folder. None when the model is directly in it. For a variant, its model.
    pub folder: Option<SharedString>,
    /// When it came in the list.
    pub arrived: Option<Instant>,
    /// When it began to leave it.
    pub leaving: Option<Instant>,
    /// It is not in the folder any more, and stays as long as it is the chosen one. For a variant, its
    /// model is not: it stays, as it can be given to another one.
    pub is_lost: bool,
    /// Only right for a row of the list: a tab has its own copy.
    pub is_favourite: bool,
    /// It is under the script it was exported from, and not in the list. The same.
    pub is_export: bool,
    /// What tells it apart from the others of the same name, if any. Only right for a row of the
    /// list too.
    pub apart: Option<SharedString>,
    /// Its name as it is searched, until the index takes it.
    entry: Option<Entry>,
    /// How many variants it has, when they are known. Only right for a row of the list too.
    pub variants: usize,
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
            } else if is("kasset") {
                "KASSET"
            } else {
                "glTF"
            },
            folder: folder.map(|folder| text(folder).into()),
            arrived: None,
            leaving: None,
            is_lost: false,
            is_favourite: false,
            is_export: false,
            apart: None,
            entry: Some(entry),
            variants: 0,
            number: 0,
            place: Place::of(path),
        }
    }
}

/// What tells each of these models of the same name from the others: its folder, or its format when
/// others are in its folder, or both when neither is enough. A long folder is only said by as much
/// of its end as no other has.
fn apart(models: &[&Row]) -> Vec<SharedString> {
    let mut formats: HashMap<&str, usize> = HashMap::new();
    let mut folders: HashMap<Option<&Path>, usize> = HashMap::new();
    // A file of each folder whose end is still the one of another.
    let mut alike: HashMap<Option<&Path>, &Path> = HashMap::new();
    for row in models {
        let file = row.place.path.as_path();
        *formats.entry(row.format).or_default() += 1;
        *folders.entry(file.parent()).or_default() += 1;
        alike.insert(file.parent(), file);
    }
    // Thousands may have the same name: they are counted, not compared with each other.
    let mut ends: HashMap<Option<&Path>, String> = HashMap::new();
    let mut length = 1;
    while !alike.is_empty() {
        let mut counts: HashMap<PathBuf, usize> = HashMap::new();
        for file in alike.values() {
            *counts.entry(end(file, length)).or_default() += 1;
        }
        alike.retain(|folder, file| {
            let last = end(file, length);
            let is_alone = counts[&last] == 1;
            if is_alone {
                ends.insert(*folder, shown(&last.to_string_lossy()));
            }
            !is_alone
        });
        length += 1;
    }
    let said = models.iter().map(|row| -> SharedString {
        let folder = row.place.path.parent();
        match (folders[&folder], formats[row.format]) {
            (1, _) => ends[&folder].clone().into(),
            (_, 1) => row.format.into(),
            _ => format!("{} · {}", ends[&folder], row.format).into(),
        }
    });
    said.collect()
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

/// What the list is about. A file without a shape is no model, and is only with the others so.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Part {
    #[default]
    Models,
    /// Also those without a shape.
    Favourites,
    /// Those that no other one places, each with what it places folded under it.
    Objects,
    /// Those whose size the project corrects, together by what corrects them.
    Corrected,
    /// The variants, and not the models.
    Variants,
    /// By its place among the categories: its objects, and its pieces whose objects are in others.
    Category(usize),
    /// Those that no script made, in a folder that has scripts.
    Files,
    Shapeless,
}

impl Part {
    /// Whether it is of the models: the files are among them as long as there is no script.
    fn has_models(self) -> bool {
        matches!(
            self,
            Self::Models | Self::Favourites | Self::Objects | Self::Category(_)
        )
    }
}

/// How many there are of each part, of those that are found: the models of the first level.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub models: usize,
    pub objects: usize,
    pub favourites: usize,
    pub corrected: usize,
    pub variants: usize,
    pub categories: Vec<usize>,
    pub files: usize,
    pub shapeless: usize,
}

/// A row of the list, as it is drawn: one that is folded away is still drawn for a moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub at: At,
    /// What tells it from every other row, wherever it goes.
    pub key: usize,
    /// Whether what it places is under it. None when it holds nothing.
    pub unfolded: Option<bool>,
    /// How many times its object places it.
    pub times: u32,
    /// Nothing more is under its object.
    pub is_last: bool,
}

/// What the models of the list place of each other, by their numbers: a model that leaves keeps its
/// own, and has them again when it comes back.
#[derive(Default)]
struct Links {
    /// What each one places, in the order of its parts, and how many times.
    pieces: HashMap<usize, Vec<(usize, u32)>>,
    /// Those that place each one, by name.
    users: HashMap<usize, Vec<usize>>,
}

/// The list is what is found while something is looked for, else every model, by category once they
/// are known.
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
    /// The numbers of those that are found, the best first.
    found: Option<Vec<usize>>,
    /// Those of them that are only found by what they place.
    found_by_piece: HashSet<usize>,
    part: Part,
    /// The place of the category of each model, by its number, and how many categories there are.
    /// None for one that left, or that has just come.
    categories: Vec<Option<usize>>,
    kinds: usize,
    /// The numbers of the files without a shape.
    shapeless: HashSet<usize>,
    /// Whether their model is there or not.
    favourites: HashSet<PathBuf>,
    /// What corrects the size of each model, by its number: the rank of its group in the list.
    corrected: HashMap<usize, usize>,
    /// The variants of each model, by its path.
    named: HashMap<PathBuf, Vec<Named>>,
    /// What each model places itself, and what it says it is, by its path, as far as it is known.
    placed: HashMap<PathBuf, Placing>,
    /// The folder that what is placed is named from.
    root: PathBuf,
    links: Links,
    /// Whether a model places another one of the list.
    has_pieces: bool,
    /// How many scripts of the folder are not read yet, and how many of them are in the list for that.
    unread: usize,
    awaited: usize,
    /// The objects that are unfolded, there or not.
    unfolded: BTreeSet<PathBuf>,
    /// What is placed, as it is looked for, and the model that places each one of it.
    placed_index: Index,
    placing: Vec<PathBuf>,
    /// The models that are not there any more and that have variants, by their numbers: they are not in
    /// `list`, unless one is still chosen.
    gone: HashMap<usize, Row>,
    /// The same as rows, those of a model one after the other, as they are looked for, and where each
    /// one is, by its number.
    variants: Vec<Row>,
    variants_index: Index,
    variants_at: HashMap<usize, usize>,
    /// What each number over [`VARIANTS`] is of: the number of a model, and a file.
    numbers: Vec<(usize, SharedString)>,
    numbered: HashMap<(usize, SharedString), usize>,
    /// The numbers of the variants that are found, or of all of them.
    found_variants: Vec<usize>,
    /// The files that are exports, each with its script.
    exports: Filed,
    /// Every model came: a script that is not there is not on its way.
    is_whole: bool,
    /// Whether the folder has a script, as it was told before the models came.
    expected: Option<bool>,
    /// Whether the files are apart from the models, which are then the scripts. None as long as it is
    /// not known: the files are nowhere meanwhile, for the list not to change under the eyes.
    are_apart: Option<bool>,
    /// The numbers of the exports that are about to go under their script, and of the files that came
    /// out from under it.
    going: Vec<usize>,
    out: Vec<usize>,
    /// The number of each model of the first level, in the order of the list. A model keeps its own
    /// wherever it goes.
    tops: Vec<usize>,
    /// The rows that are shown: those, each followed by what is unfolded under it.
    lines: Rc<[Line]>,
    /// Where each one is in `lines`, and the first one of each model that is under an object.
    shown: HashMap<At, usize>,
    first_under: HashMap<usize, usize>,
    /// The key of each row that was under an object.
    keys: HashMap<At, usize>,
    /// The categories the list is cut in, the numbers of the models when it is of variants, or the ranks
    /// of what corrects them, each with how many rows it has.
    groups: Vec<(usize, usize)>,
    counts: Counts,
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
            if is_back {
                self.follow_exports();
                self.follow_models();
                self.look_at(self.part);
            }
            return is_back;
        }
        let mut back = HashSet::new();
        for row in &mut rows {
            row.is_favourite = self.favourites.contains(&row.place.path);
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

    /// Whether the folder has a script is known before its models are.
    pub fn expect_scripts(&mut self, are_there: bool) {
        self.expected = Some(are_there);
        self.look_at(self.part);
    }

    /// Every model of the folder is there.
    pub fn end(&mut self) {
        self.is_whole = true;
        self.follow_exports();
        self.look_at(self.part);
        // They came with the others.
        self.out.clear();
    }

    /// The exports are these now. Whether some are to go under their script, or to come out from there:
    /// [`Self::follow_exports`] does it.
    pub fn set_exports(&mut self, exports: Filed) -> bool {
        self.exports = exports;
        let under = self.under();
        let is_other = |row: &Row| row.is_export != under.contains(&row.number);
        self.list.iter().any(|row| !row.is_lost && is_other(row))
    }

    /// Those of the list that are to go under their script begin to leave it, when they are few.
    /// Whether some do.
    pub fn fade_exports(&mut self, most: usize, now: Instant) -> bool {
        self.stay();
        let under = self.under().into_iter();
        let going = under.filter(|number| self.index_of_number(*number).is_some());
        let going: Vec<usize> = going.collect();
        if going.len() > most {
            return false;
        }
        for number in &going {
            self.list[self.places[*number]].leaving = Some(now);
        }
        self.going = going;
        !self.going.is_empty()
    }

    /// Exports go under their scripts, and what is an export no more comes out.
    pub fn follow_exports(&mut self) {
        if self.sort_exports() {
            self.tell_apart();
            self.list_variants(None);
            self.seek();
            self.leave_hidden();
        }
    }

    /// The numbers of those whose script is there: nothing else would show the others.
    fn under(&self) -> HashSet<usize> {
        let is_there = |script: &Path| match self.find(script) {
            Some(row) => !row.is_lost,
            None => !self.is_whole,
        };
        let exports = self.exports.iter();
        let exports = exports.filter(|(_, script)| is_there(script));
        exports
            .filter_map(|(file, _)| Some(self.find(file)?.number))
            .collect()
    }

    /// None is about to go any more.
    fn stay(&mut self) {
        for number in mem::take(&mut self.going) {
            if let Some(row) = self.list.get_mut(self.places[number]) {
                row.leaving = None;
            }
        }
    }

    /// Whether some went under their script, or came out. The list is to be filled again then.
    fn sort_exports(&mut self) -> bool {
        self.stay();
        let under = self.under();
        let (mut went, mut out) = (HashSet::new(), HashSet::new());
        for row in &mut self.list {
            let is_export = under.contains(&row.number);
            // One that is lost stays where it is until it leaves.
            if row.is_lost || row.is_export == is_export {
                continue;
            }
            row.is_export = is_export;
            let of = if is_export { &mut went } else { &mut out };
            of.insert(row.number);
        }
        if !went.is_empty() {
            self.index.leave(&went);
        }
        if !out.is_empty() {
            self.index.come_back(&out);
        }
        self.out.extend(&out);
        !(went.is_empty() && out.is_empty())
    }

    /// The files that came out from under their script since the last time. They are said to have just
    /// come, when they are few.
    pub fn take_out(&mut self, most: usize, now: Instant) -> Vec<PathBuf> {
        let mut out = mem::take(&mut self.out);
        out.retain(|number| self.of_number(*number).is_some_and(|row| !row.is_export));
        let is_few = out.len() <= most;
        let out = out.into_iter().map(|number| {
            let row = &mut self.list[self.places[number]];
            row.arrived = is_few.then_some(now);
            row.place.path.clone()
        });
        out.collect()
    }

    /// Whether a file is under its script.
    pub fn is_export(&self, path: &Path) -> bool {
        self.find(path).is_some_and(|row| row.is_export)
    }

    /// The script that a file is under.
    pub fn script_of(&self, path: &Path) -> Option<&Path> {
        let script = self.exports.get(path)?;
        self.is_export(path).then_some(script)
    }

    /// Those of the same name are one after the other. It is about the whole folder: what a model
    /// says does not change with what is looked for. A script is only told from other scripts: no file
    /// is beside it in the list.
    fn tell_apart(&mut self) {
        let is_same = |one: &Row, other: &Row| one.place.name == other.place.name;
        for models in self.list.chunk_by_mut(is_same) {
            // An export is not beside its script.
            let there: Vec<&Row> = models.iter().filter(|row| !row.is_export).collect();
            let scripts = there.iter().copied().filter(|row| row.is_script());
            let scripts: Vec<&Row> = scripts.collect();
            let of = |models: &[&Row]| match models.len() {
                0 | 1 => vec![None; models.len()],
                _ => apart(models).into_iter().map(Some).collect(),
            };
            let (mut said, mut of_scripts) = (of(&there).into_iter(), of(&scripts).into_iter());
            for row in models {
                row.apart = None;
                if !row.is_export {
                    let among_all = said.next().flatten();
                    row.apart = match row.is_script() {
                        true => of_scripts.next().flatten(),
                        false => among_all,
                    };
                }
            }
        }
    }

    /// Each model of the list is where it is.
    fn put(&mut self) {
        for (at, row) in self.list.iter().enumerate() {
            self.places[row.number] = at;
        }
        self.link();
        let is_other = self.sort_exports();
        self.tell_apart();
        self.list_variants(None);
        self.seek();
        if is_other {
            self.leave_hidden();
        }
    }

    /// These models are not on the disk any more, and have variants, which stay. To call before the variants
    /// are given.
    pub fn set_gone(&mut self, gone: Vec<Row>) {
        self.gone.clear();
        for mut row in gone {
            let path = row.place.path.clone();
            let there = self.at_path(&path).map(|at| self.list[at].number);
            row.number = match there.or_else(|| self.left.get(&path).copied()) {
                Some(number) => number,
                None => {
                    // As one that was there and left: it has its number when it comes back.
                    let number = self.places.len();
                    self.places.push(NOWHERE);
                    self.index.add(row.entry.take());
                    self.index.leave(&HashSet::from([number]));
                    self.left.insert(path, number);
                    number
                }
            };
            row.entry = None;
            row.is_lost = true;
            self.gone.insert(row.number, row);
        }
    }

    /// These are the variants of the models, by their paths. Those that are new are said to have come
    /// `now`.
    pub fn set_variants(&mut self, named: HashMap<PathBuf, Vec<Named>>, now: Option<Instant>) {
        self.named = named;
        self.list_variants(now);
        self.seek();
        self.leave_hidden();
    }

    /// The variants that are not among these begin to leave the list. Whether some that are shown do.
    pub fn fade_variants(&mut self, named: &HashMap<PathBuf, Vec<Named>>, now: Instant) -> bool {
        let mut is_one = false;
        for row in &mut self.variants {
            let mut all = named.get(&row.place.path).into_iter().flatten();
            let is_there = all.any(|it| row.place.variant.as_ref() == Some(&it.file));
            row.leaving = (!is_there).then(|| row.leaving.unwrap_or(now));
            is_one |= !is_there && self.shown.contains_key(&At::top(row.number));
        }
        is_one
    }

    /// Whether a model has a variant, found or not.
    pub fn has_variant(&self) -> bool {
        !self.variants.is_empty()
    }

    /// What the models of the folder `root` place themselves, by their paths, as far as it is known. The
    /// list follows it, and so does what places each one. It is only made again when this changes.
    pub fn set_placed(&mut self, root: &Path, placed: HashMap<PathBuf, Placing>) {
        let (mut searched, mut placing) = (Vec::new(), Vec::new());
        for (user, all) in &placed {
            for one in all.placed.iter() {
                // A model that stays in its script is found by its name.
                searched.push(one.path.clone().unwrap_or_else(|| one.name.clone().into()));
                placing.push(user.clone());
            }
        }
        self.placed = placed;
        root.clone_into(&mut self.root);
        self.link();
        self.placed_index = Index::new(searched);
        self.placing = placing;
        self.seek();
        self.leave_hidden();
    }

    /// Finds again which models of the list place which: to call when they are others.
    fn link(&mut self) {
        let mut links = Links::default();
        for (path, placing) in &self.placed {
            let Some(user) = self.number_at(path) else {
                continue;
            };
            let pieces = placing.placed.iter().filter_map(|one| {
                // One that stays in the script that places it is no model of the list.
                let piece = self.number_at(&self.root.join(one.path.as_ref()?))?;
                Some((piece, one.times))
            });
            let pieces: Vec<(usize, u32)> = pieces.collect();
            for (piece, _) in &pieces {
                links.users.entry(*piece).or_default().push(user);
            }
            if !pieces.is_empty() {
                links.pieces.insert(user, pieces);
            }
        }
        for users in links.users.values_mut() {
            users.sort_by_key(|user| self.places[*user]);
        }
        self.links = links;
    }

    /// The number of a model that is in the list, or that left it.
    fn number_at(&self, path: &Path) -> Option<usize> {
        let there = self.find(path).map(|row| row.number);
        there.or_else(|| self.left.get(path).copied())
    }

    /// The models of the folder that place this one, by name, as far as it is known.
    fn placers(&self, model: usize) -> impl Iterator<Item = usize> + '_ {
        let users = self.links.users.get(&model).into_iter().flatten();
        users.copied().filter(move |user| self.is_there(*user))
    }

    /// What is under a model once it is unfolded, and how many times it places each. An export has no row:
    /// it is under its script.
    fn pieces(&self, model: usize) -> impl Iterator<Item = (usize, u32)> + '_ {
        let pieces = self.links.pieces.get(&model).into_iter().flatten();
        let pieces = pieces.copied().filter(move |(piece, _)| {
            let row = self.list.get(self.places[*piece]);
            row.is_some_and(|row| !row.is_export)
        });
        pieces.filter(move |_| self.is_there(model))
    }

    /// How many models are under this one once it is unfolded.
    pub fn count_pieces(&self, model: usize) -> usize {
        self.pieces(model).count()
    }

    /// Whether a model is in the folder, and not under its script.
    fn is_there(&self, model: usize) -> bool {
        let row = self.of_number(model);
        row.is_some_and(|row| !row.is_lost && !row.is_export)
    }

    /// Whether a model of the list places another one.
    pub fn has_pieces(&self) -> bool {
        self.has_pieces
    }

    /// Whether a model is a script that is not known to place something or nothing.
    fn is_unread(&self, row: &Row) -> bool {
        row.is_script() && !self.placed.contains_key(&row.place.path)
    }

    /// Whether a model is a whole object: no other one is known to place it, or its script says that it
    /// is one. One that is not read yet is among them, in case it says so.
    fn is_object(&self, model: usize) -> bool {
        let Some(row) = self.of_number(model) else {
            return false;
        };
        let placing = self.placed.get(&row.place.path);
        placing.is_some_and(|it| it.standalone)
            || self.is_unread(row)
            || self.placers(model).next().is_none()
    }

    /// Whether a model of this category places the model: it is a piece there, even when that one is a
    /// piece of something else.
    fn is_held_in(&self, model: usize, category: usize) -> bool {
        let is_in = |user: usize| self.categories.get(user) == Some(&Some(category));
        self.placers(model).any(is_in)
    }

    /// The models that place the one of a row, when the row says it: under an object, the other ones. For
    /// a piece that is found, or that is in a category without its objects, all of them.
    pub fn placed_in(&self, line: Line) -> Vec<&Row> {
        let At { number, under } = line.at;
        let is_apart = match &self.found {
            Some(_) => !self.found_by_piece.contains(&number),
            None => self.is_tree(),
        };
        if under.is_none() && (!is_apart || self.is_object(number)) {
            return Vec::new();
        }
        let others = self.placers(number).filter(|user| Some(*user) != under);
        others.filter_map(|user| self.of_number(user)).collect()
    }

    /// What a model places itself, when it is known.
    pub fn placed_of(&self, path: &Path) -> Option<&Placing> {
        self.placed.get(path)
    }

    /// The models of the folder that place this one, by name, as far as it is known.
    pub fn users_of(&self, path: &Path) -> Vec<&Row> {
        let users = self.number_at(path).into_iter();
        let users = users.flat_map(|model| self.placers(model));
        users.filter_map(|user| self.of_number(user)).collect()
    }

    /// How many scripts of the folder are not known to place something or nothing: they were not read.
    pub fn unknown(&self) -> usize {
        self.unread
    }

    /// How many models are in the list of the objects as long as they are not read.
    pub fn awaited(&self) -> usize {
        self.awaited
    }

    /// Whether the folder was said to have a script before the models came.
    pub fn expects_scripts(&self) -> bool {
        self.expected == Some(true)
    }

    /// The models that place what is looked for and are not among `found`, the best first, by their
    /// numbers.
    fn placing_found(&self, query: &Query, found: &[usize]) -> Vec<usize> {
        let mut had: HashSet<usize> = found.iter().copied().collect();
        let entries = self.placed_index.numbers(query).into_iter();
        let rows = entries.filter_map(|entry| self.find(self.placing.get(entry)?));
        let rows = rows.filter(|row| !row.is_export && !row.is_lost);
        let numbers = rows.map(|row| row.number);
        numbers.filter(|number| had.insert(*number)).collect()
    }

    /// The models are others: so are their variants.
    fn follow_models(&mut self) {
        if !self.named.is_empty() {
            self.list_variants(None);
            self.seek();
        }
    }

    /// Makes the rows of the variants again. When the one the keys are on is gone, they are on its model.
    fn list_variants(&mut self, now: Option<Instant>) {
        let before = mem::take(&mut self.variants).into_iter();
        let before: HashMap<usize, Option<Instant>> =
            before.map(|row| (row.number, row.arrived)).collect();
        for row in &mut self.list {
            row.variants = 0;
        }
        let mut all = Vec::new();
        let named = mem::take(&mut self.named);
        for (path, variants) in &named {
            let model = match self.at_path(path) {
                Some(at) => {
                    let row = &mut self.list[at];
                    if row.is_export || row.is_lost && !self.gone.contains_key(&row.number) {
                        continue;
                    }
                    row.variants = variants.len();
                    row.clone()
                }
                None => {
                    let gone = self.left.get(path).and_then(|it| self.gone.get(it));
                    let Some(row) = gone else { continue };
                    row.clone()
                }
            };
            for Named { file, name } in variants {
                let number = self.number_variant(model.number, file);
                all.push(Row {
                    place: Place {
                        variant: Some(file.clone()),
                        ..model.place.clone()
                    },
                    name: shown(name).into(),
                    folder: Some(model.said()),
                    arrived: before.get(&number).copied().unwrap_or(now),
                    leaving: None,
                    is_favourite: false,
                    apart: None,
                    entry: None,
                    variants: 0,
                    number,
                    ..model.clone()
                });
            }
        }
        self.named = named;
        all.sort_by_cached_key(|row| {
            let (model, file) = &self.numbers[row.number - VARIANTS];
            // Those of the models that are gone are the last.
            (
                row.is_lost,
                self.places[*model],
                *model,
                in_order(&row.name),
                file.clone(),
            )
        });
        // The model stands for the folders: its name finds its variants too.
        let paths = all.iter().map(|row| {
            let model = row.place.path.with_extension("");
            let root = Path::new("/");
            model
                .strip_prefix(root)
                .unwrap_or(&model)
                .join(row.name.replace('/', " "))
        });
        self.variants_index = Index::new(paths);
        let places = all.iter().enumerate().map(|(at, row)| (row.number, at));
        self.variants_at = places.collect();
        self.variants = all;
        if let Some(on) = self.choice.on().filter(|on| self.of_number(*on).is_none()) {
            let model = At::top(self.model_of(on));
            self.choice.choose(model, How::Alone, Vec::new);
        }
    }

    fn number_variant(&mut self, model: usize, file: &SharedString) -> usize {
        let key = (model, file.clone());
        *self.numbered.entry(key).or_insert_with_key(|key| {
            self.numbers.push(key.clone());
            VARIANTS + self.numbers.len() - 1
        })
    }

    /// The number of a model, or the one of the model of a variant.
    fn model_of(&self, number: usize) -> usize {
        match number.checked_sub(VARIANTS) {
            Some(at) => self.numbers[at].0,
            None => number,
        }
    }

    /// Takes models out of the list. They are not chosen any more, but for one that is chosen alone:
    /// it stays, and is said to be lost.
    pub fn remove(&mut self, paths: &[PathBuf]) {
        let places = paths.iter().filter_map(|path| self.at_path(path));
        let mut out: HashSet<usize> = places.map(|at| self.list[at].number).collect();
        if let Some(on) = self.choice.on().map(|on| self.model_of(on))
            && out.contains(&on)
            && self.choice.count() == 1
            && !self.gone.contains_key(&on)
        {
            // Its variant goes with it, unless it is known to stay.
            self.choice.choose(self.row_of(on), How::Alone, Vec::new);
        }
        if self.choice.count() > 1 {
            let mut sight = self.sight();
            sight.retain(|row| !out.contains(&row.number));
            self.choice.keep(&sight);
        }
        if let Some(on) = self.choice.on().filter(|on| out.contains(on)) {
            out.remove(&on);
            let row = &mut self.list[self.places[on]];
            row.is_lost = true;
            row.leaving = None;
        }
        if out.is_empty() {
            // The exports of a script that is lost are files, and so is the list without a script.
            self.follow_exports();
            self.follow_models();
            return self.look_at(self.part);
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
    }

    /// A model begins to leave. Not one that did already, nor the one that is chosen alone.
    pub fn fade(&mut self, path: &Path, now: Instant) -> bool {
        let Some(at) = self.at_path(path) else {
            return false;
        };
        let is_alone = self.choice.count() < 2;
        let on = self.choice.on().map(|on| self.model_of(on));
        let row = &mut self.list[at];
        if row.leaving.is_some() || (is_alone && on == Some(row.number)) {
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
        let on = self.choice.on().map(|on| self.model_of(on));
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
        self.leave_hidden();
        true
    }

    /// The categories are others: the place of that of each model among the `kinds`, by the number
    /// of the model, and what the list is about then.
    pub fn file(&mut self, categories: &[Option<usize>], kinds: usize, part: Part) {
        self.categories = categories.to_owned();
        self.kinds = kinds;
        self.look_at(part);
    }

    /// The list is about this now.
    pub fn look_at(&mut self, part: Part) {
        self.part = part;
        self.fill();
        self.leave_hidden();
    }

    /// The files that are seen to have no shape.
    pub fn set_shapeless(&mut self, paths: &[PathBuf]) {
        let paths: HashSet<&PathBuf> = paths.iter().collect();
        let those = self.list.iter().map(|row| (&row.place.path, row.number));
        // One that left may come back.
        let those = those.chain(self.left.iter().map(|(path, number)| (path, *number)));
        let those = those.filter(|(path, _)| paths.contains(path));
        self.shapeless = those.map(|(_, number)| number).collect();
        self.look_at(self.part);
    }

    /// What corrects each model that the project corrects, by its number.
    pub fn set_corrected(&mut self, corrected: HashMap<usize, usize>) {
        self.corrected = corrected;
        self.look_at(self.part);
    }

    pub fn is_corrected_by(&self, corrected: &HashMap<usize, usize>) -> bool {
        self.corrected == *corrected
    }

    /// Whether the project corrects a model, found or not.
    pub fn has_corrected(&self) -> bool {
        !self.corrected.is_empty()
    }

    /// The favourites that were kept. To call before any model is there.
    pub fn set_favourites(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        self.favourites = paths.into_iter().collect();
    }

    /// These models, by their numbers, become favourites or no longer are. Those that are chosen stay
    /// so even when they leave the list by it: the same gesture brings them back.
    pub fn favour(&mut self, models: &[usize], are_favourites: bool) {
        for number in models {
            let row = &mut self.list[self.places[*number]];
            row.is_favourite = are_favourites;
            if are_favourites {
                self.favourites.insert(row.place.path.clone());
            } else {
                self.favourites.remove(&row.place.path);
            }
        }
        self.fill();
    }

    /// Whether these models, by their numbers, are all favourites.
    pub fn are_favourites(&self, models: &[usize]) -> bool {
        let is_one = |model: &usize| self.of_number(*model).is_some_and(|row| row.is_favourite);
        models.iter().all(is_one)
    }

    /// Whether there is a favourite, found or not. A file that is apart is not with them.
    pub fn has_favourite(&self) -> bool {
        let mut favourites = self.list.iter().filter(|row| row.is_favourite);
        favourites.any(|row| !row.is_export && !self.is_aside(row))
    }

    /// Whether the files are apart from the models, in a place of their own.
    pub fn are_apart(&self) -> bool {
        self.are_apart == Some(true)
    }

    /// Whether this one is not with the models, or not yet.
    fn is_aside(&self, row: &Row) -> bool {
        self.are_apart != Some(false) && !row.is_script()
    }

    fn is_a_file(&self, row: &Row) -> bool {
        self.are_apart() && !row.is_script() && !self.shapeless.contains(&row.number)
    }

    /// The files that are apart, by name, found or not.
    pub fn files(&self) -> impl Iterator<Item = &Row> {
        let there = self.list.iter().filter(|row| !row.is_export);
        there.filter(move |row| self.is_a_file(row))
    }

    /// The models and the files that are in the folder, by name, found or not.
    pub fn there_now(&self) -> impl Iterator<Item = &Path> {
        let is_there =
            |row: &&Row| !row.is_lost && !row.is_export && !self.shapeless.contains(&row.number);
        let there = self.list.iter().filter(is_there);
        there.map(|row| row.place.path.as_path())
    }

    /// The scripts, by name, found or not.
    pub fn scripts(&self) -> impl Iterator<Item = &Row> {
        self.list.iter().filter(|row| row.is_script())
    }

    /// Whether the model the keys are on is a file that is apart.
    pub fn is_on_a_file(&self) -> bool {
        self.chosen_row()
            .is_some_and(|row| !row.is_export && self.is_a_file(row))
    }

    /// Whether a category, by its place, has a model, found or not: the files that are apart are none.
    pub fn has_model_in(&self, category: usize) -> bool {
        let is_in = |row: &Row| self.categories.get(row.number) == Some(&Some(category));
        let mut models = self.list.iter().filter(|row| !row.is_export);
        models.any(|row| is_in(row) && !self.is_aside(row))
    }

    /// The first script that is in the list puts the files apart, and the last one that leaves the
    /// folder brings them back. What is looked at stays so: the list goes where it is.
    fn part_files(&mut self) {
        let is_there = |row: &Row| {
            let category = || self.categories.get(row.number).copied().flatten();
            // One that has just come is in the list with its category.
            row.is_script() && !row.is_lost && (self.kinds == 0 || category().is_some())
        };
        let before = self.are_apart;
        self.are_apart = match self.list.iter().any(is_there) {
            true => Some(true),
            false if self.is_whole => Some(false),
            false => self.expected,
        };
        match (before, self.are_apart) {
            (Some(false), Some(true)) if self.part.has_models() && self.is_on_a_file() => {
                self.part = Part::Files;
            }
            (Some(true), Some(false)) if self.part == Part::Files => self.part = Part::Models,
            _ => {}
        }
    }

    /// What is out of sight is not chosen any more: nothing is changed there.
    fn leave_hidden(&mut self) {
        if self.choice.count() > 1 {
            self.choice.keep(&self.sight());
        }
    }

    /// The rows of the list, in its order.
    fn sight(&self) -> Vec<At> {
        self.lines.iter().map(|line| line.at).collect()
    }

    /// The row of the keys when they are on this model, or the one it has alone.
    fn row_of(&self, model: usize) -> At {
        let on = self.choice.row().filter(|row| row.number == model);
        on.unwrap_or(At::top(model))
    }

    /// Looks for the words.
    fn seek(&mut self) {
        self.alone.clear();
        #[cfg(test)]
        if self.query.is_some() {
            self.searches += 1;
        }
        let found = self.query.as_ref().map(|query| {
            let found = self.index.numbers(query);
            let placing = self.placing_found(query, &found);
            (found, placing)
        });
        self.found_by_piece.clear();
        self.found = found.map(|(mut found, placing)| {
            // Then those that place what is looked for.
            self.found_by_piece.extend(&placing);
            found.extend(placing);
            found
        });
        self.found_variants = match &self.query {
            Some(query) => self.seek_variants(query),
            None => self.variants.iter().map(|row| row.number).collect(),
        };
        if self.found.as_ref().is_some_and(Vec::is_empty) && self.found_variants.is_empty() {
            self.alone = self.count_alone();
        }
        self.fill();
    }

    /// The variants that hold every word, one of them at least in their own name: what is only the
    /// one of their model finds it, and not all it has.
    fn seek_variants(&self, query: &Query) -> Vec<usize> {
        let found = self.variants_index.numbers(query).into_iter();
        let found = found.map(|at| &self.variants[at]);
        let found = found.filter(|row| !query.marks(&row.name).is_empty());
        found.map(|row| row.number).collect()
    }

    /// Puts in the list what it is about, and counts the rest.
    fn fill(&mut self) {
        self.part_files();
        let mut users = self.links.pieces.keys();
        self.has_pieces = users.any(|user| self.pieces(*user).next().is_some());
        let there = self.list.iter();
        let there = there.filter(|row| !row.is_lost && !row.is_export);
        self.unread = there.filter(|row| self.is_unread(row)).count();
        let is_searched = self.found.is_some();
        let is_filed = self.kinds > 0;
        let mut counts = Counts {
            categories: vec![0; self.kinds],
            ..Counts::default()
        };
        let there = self.list.iter().filter(|row| !row.is_export);
        let every = || there.map(|row| row.number).collect();
        let every: Vec<usize> = self.found.clone().unwrap_or_else(every);
        let mut order = Vec::with_capacity(every.len());
        for number in every {
            let category = self.categories.get(number).copied().flatten();
            // It has just come: it is in the list as soon as its category is known.
            if is_filed && category.is_none() {
                continue;
            }
            let is_aside = self.of_number(number).is_some_and(|row| self.is_aside(row));
            let is_favourite = !is_aside && self.are_favourites(&[number]);
            counts.favourites += usize::from(is_favourite);
            let is_shapeless = self.shapeless.contains(&number);
            let is_corrected = !is_shapeless && self.corrected.contains_key(&number);
            counts.corrected += usize::from(is_corrected);
            // What is found is flat, and is looked for everywhere.
            let is_first = is_searched || self.is_object(number);
            let is_object = !is_shapeless && !is_aside && is_first;
            counts.objects += usize::from(is_object);
            // One that a model of its category places is not whole there.
            let is_in_its = !is_shapeless
                && !is_aside
                && category.is_some_and(|at| is_first || !self.is_held_in(number, at));
            if is_shapeless {
                counts.shapeless += 1;
            } else if is_aside {
                counts.files += usize::from(self.are_apart());
            } else {
                counts.models += 1;
                if let Some(category) = category.filter(|_| is_in_its) {
                    counts.categories[category] += 1;
                }
            }
            let is_in = match self.part {
                Part::Models => !is_shapeless && !is_aside,
                Part::Favourites => is_favourite,
                Part::Objects => is_object,
                Part::Corrected => is_corrected,
                Part::Variants => false,
                Part::Category(at) => is_in_its && category == Some(at),
                Part::Files => !is_shapeless && is_aside && self.are_apart(),
                Part::Shapeless => is_shapeless,
            };
            if is_in {
                order.push(number);
            }
        }
        for number in &self.found_variants {
            let model = self.model_of(*number);
            let category = self.categories.get(model).copied().flatten();
            if is_filed && category.is_none() && !self.gone.contains_key(&model) {
                continue;
            }
            counts.variants += 1;
            if !is_searched && self.part != Part::Variants {
                continue;
            }
            let is_aside = self.of_number(model).is_some_and(|row| self.is_aside(row));
            let is_favourite = !is_aside && self.are_favourites(&[model]);
            let is_shapeless = self.shapeless.contains(&model);
            // Those that are found are with the models, after them.
            if is_searched {
                counts.favourites += usize::from(is_favourite);
                if is_aside {
                    counts.files += usize::from(!is_shapeless && self.are_apart());
                } else if !is_shapeless {
                    counts.models += 1;
                    counts.objects += 1;
                    if let Some(category) = category {
                        counts.categories[category] += 1;
                    }
                }
            }
            let is_in = match self.part {
                Part::Variants => true,
                Part::Models | Part::Objects => !is_shapeless && !is_aside,
                Part::Favourites => is_favourite,
                Part::Category(at) => !is_shapeless && !is_aside && category == Some(at),
                Part::Files => !is_shapeless && is_aside && self.are_apart(),
                Part::Shapeless | Part::Corrected => false,
            };
            if is_in {
                order.push(*number);
            }
        }
        self.groups.clear();
        let is_cut = matches!(self.part, Part::Models | Part::Favourites);
        if is_filed && self.found.is_none() && is_cut {
            // By name in each.
            order.sort_by_key(|number| self.categories[*number]);
            let groups = order
                .chunk_by(|one, other| self.categories[*one] == self.categories[*other])
                .filter_map(|group| Some((self.categories[group[0]]?, group.len())));
            self.groups = groups.collect();
        }
        if self.part == Part::Variants && !is_searched {
            let groups = order
                .chunk_by(|one, other| self.model_of(*one) == self.model_of(*other))
                .map(|group| (self.model_of(group[0]), group.len()));
            self.groups = groups.collect();
        }
        if self.part == Part::Corrected && !is_searched {
            let rank = |number: &usize| self.corrected[number];
            // By name in each.
            order.sort_by_key(rank);
            let groups = order
                .chunk_by(|one, other| rank(one) == rank(other))
                .map(|group| (rank(&group[0]), group.len()));
            self.groups = groups.collect();
        }
        let is_awaited = |number: &&usize| {
            let row = self.of_number(**number);
            row.is_some_and(|row| self.is_unread(row))
        };
        self.awaited = match self.is_tree() {
            true => order.iter().filter(is_awaited).count(),
            false => 0,
        };
        self.tops = order;
        self.counts = counts;
        self.lay();
    }

    /// Whether the rows of the list hold others. What is found is flat.
    pub fn is_tree(&self) -> bool {
        let holds = match self.part {
            Part::Objects => true,
            Part::Category(_) => self.has_pieces,
            _ => false,
        };
        holds && self.found.is_none()
    }

    /// Puts the rows of the list one after the other. What is chosen stays in view: the first object that
    /// places it is unfolded when it has no row of its own.
    fn lay(&mut self) {
        self.lay_out();
        if let Some(object) = self.folded_over_chosen() {
            self.unfolded.insert(object);
            self.lay_out();
        }
    }

    fn folded_over_chosen(&self) -> Option<PathBuf> {
        let on = self.choice.on().filter(|_| self.is_tree())?;
        if self.index_of_number(on).is_some() {
            return None;
        }
        let is_shown = |user: &usize| self.shown.contains_key(&At::top(*user));
        let object = self.placers(on).find(is_shown)?;
        self.of_number(object).map(|row| row.place.path.clone())
    }

    fn lay_out(&mut self) {
        let is_tree = self.is_tree();
        let tops = mem::take(&mut self.tops);
        let mut lines = Vec::with_capacity(tops.len());
        for object in &tops {
            let pieces: Vec<(usize, u32)> = match is_tree {
                true => self.pieces(*object).collect(),
                false => Vec::new(),
            };
            let path = self.of_number(*object).map(|row| &row.place.path);
            let is_unfolded =
                !pieces.is_empty() && path.is_some_and(|path| self.unfolded.contains(path));
            lines.push(Line {
                at: At::top(*object),
                key: *object,
                unfolded: (!pieces.is_empty()).then_some(is_unfolded),
                times: 1,
                is_last: false,
            });
            if !is_unfolded {
                continue;
            }
            let count = pieces.len();
            for (rank, (piece, times)) in pieces.into_iter().enumerate() {
                let at = At {
                    number: piece,
                    under: Some(*object),
                };
                let next = PIECES + self.keys.len();
                lines.push(Line {
                    at,
                    key: *self.keys.entry(at).or_insert(next),
                    unfolded: None,
                    times,
                    is_last: rank + 1 == count,
                });
            }
        }
        self.tops = tops;
        self.shown.clear();
        self.first_under.clear();
        for (index, line) in lines.iter().enumerate() {
            self.shown.insert(line.at, index);
            if line.at.under.is_some() {
                self.first_under.entry(line.at.number).or_insert(index);
            }
        }
        self.lines = lines.into();
    }

    /// Unfolds an object, or folds it: when the keys are on one of its pieces, it is then chosen.
    pub fn fold(&mut self, object: usize, is_unfolded: bool) {
        let Some(path) = self.of_number(object).map(|row| row.place.path.clone()) else {
            return;
        };
        if is_unfolded {
            self.unfolded.insert(path);
        } else {
            let on = self.chosen_index().and_then(|index| self.lines.get(index));
            if on.is_some_and(|line| line.at.under == Some(object)) {
                self.choice.choose(At::top(object), How::Alone, Vec::new);
            }
            self.unfolded.remove(&path);
        }
        self.lay();
        self.leave_hidden();
    }

    /// The objects that were unfolded, there or not.
    pub fn set_unfolded(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        self.unfolded = paths.into_iter().collect();
        self.lay();
    }

    pub fn unfolded(&self) -> &BTreeSet<PathBuf> {
        &self.unfolded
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
            let query = Query::new(word)?;
            let found = self.index.numbers(&query);
            let placing = self.placing_found(&query, &found).len();
            let count = found.len() + placing + self.seek_variants(&query).len();
            (count > 0).then(|| (word.to_owned(), count))
        });
        counted.collect()
    }

    /// How many rows are in the list.
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// The numbers of the models of the first level, in the order of the list: what is unfolded under them
    /// is not counted.
    pub fn tops(&self) -> &[usize] {
        &self.tops
    }

    /// How many there are, in the list or not, but for the exports.
    pub fn total(&self) -> usize {
        self.list.iter().filter(|row| !row.is_export).count()
    }

    pub fn counts(&self) -> &Counts {
        &self.counts
    }

    /// What the list is about.
    pub fn part(&self) -> Part {
        self.part
    }

    /// The categories the list is cut in, by their places, and how many models each has there. For
    /// variants, it is cut in models, by their numbers, and for those that are corrected, by the ranks that
    /// [`Self::set_corrected`] was given.
    pub fn groups(&self) -> &[(usize, usize)] {
        &self.groups
    }

    pub fn get(&self, index: usize) -> Option<&Row> {
        self.of_number(self.lines.get(index)?.at.number)
    }

    pub fn line(&self, index: usize) -> Option<Line> {
        self.lines.get(index).copied()
    }

    pub fn of_number(&self, number: usize) -> Option<&Row> {
        match number < VARIANTS {
            true => {
                let there = self.list.get(*self.places.get(number)?);
                there.or_else(|| self.gone.get(&number))
            }
            false => self.variants.get(*self.variants_at.get(&number)?),
        }
    }

    /// The rows of the list, in its order.
    pub fn lines(&self) -> Rc<[Line]> {
        self.lines.clone()
    }

    /// None when it is not in the list. The first row of a model that is under objects only.
    pub fn index_of(&self, place: &Place) -> Option<usize> {
        self.index_of_number(self.number_of(place)?)
    }

    fn index_of_number(&self, number: usize) -> Option<usize> {
        let top = self.shown.get(&At::top(number));
        top.or_else(|| self.first_under.get(&number)).copied()
    }

    /// What tells the element of a row from the others. None when its model left.
    pub fn id_of(&self, row: At) -> Option<String> {
        let id = self.of_number(row.number)?.id();
        let Some(object) = row.under.and_then(|object| self.of_number(object)) else {
            return Some(id);
        };
        Some(format!("{id}-in-{}", object.place.path.to_string_lossy()))
    }

    /// Where a row is now, or else another one of its model.
    pub fn index_at(&self, row: At) -> Option<usize> {
        let same = self.shown.get(&row).copied();
        same.or_else(|| self.index_of_number(row.number))
    }

    /// Where it is among all the models.
    fn at(&self, place: &Place) -> Option<usize> {
        let order = |row: &Row| -> Ordering { row.place.cmp(place) };
        self.list.binary_search_by(order).ok()
    }

    pub fn number_of(&self, place: &Place) -> Option<usize> {
        let Some(variant) = &place.variant else {
            return self.at(place).map(|at| self.list[at].number);
        };
        let model = match self.find(&place.path) {
            Some(row) => row.number,
            None => *self.left.get(&place.path)?,
        };
        let number = self.numbered.get(&(model, variant.clone()))?;
        self.variants_at.contains_key(number).then_some(*number)
    }

    /// A model of the folder, found or not.
    pub fn find(&self, path: &Path) -> Option<&Row> {
        self.at_path(path).map(|at| &self.list[at])
    }

    /// Every model, with its number, but for the exports. One that is lost keeps its category meanwhile.
    pub fn every(&self) -> Vec<(usize, PathBuf)> {
        let rows = self.list.iter().filter(|row| !row.is_export);
        rows.map(|row| (row.number, row.place.path.clone()))
            .collect()
    }

    /// The models that have a size, with their numbers: neither those that left, nor the exports, nor the
    /// files without a shape.
    pub fn shaped(&self) -> Vec<(usize, PathBuf)> {
        let rows = self
            .list
            .iter()
            .filter(|row| !row.is_lost && !row.is_export);
        rows.filter(|row| !self.shapeless.contains(&row.number))
            .map(|row| (row.number, row.place.path.clone()))
            .collect()
    }

    /// Of these models, by their numbers, those that are in the folder, and not under their script. A
    /// variant stands for its model.
    pub fn there(&self, mut models: Vec<usize>) -> Vec<usize> {
        if models.iter().any(|number| *number >= VARIANTS) {
            let of = models.iter().map(|number| self.model_of(*number));
            let of: HashSet<usize> = of.collect();
            models = of.into_iter().collect();
        }
        let is_there = |row: &Row| !row.is_lost && !row.is_export;
        models.retain(|model| self.of_number(*model).is_some_and(is_there));
        models
    }

    /// Every model of the folder, with its number, the exports too.
    pub fn paths(&self) -> Vec<(usize, PathBuf)> {
        let rows = self.list.iter().filter(|row| !row.is_lost);
        rows.map(|row| (row.number, row.place.path.clone()))
            .collect()
    }

    /// The one the keys are on, whose picture is shown: a model, or one of its variants.
    pub fn chosen(&self) -> Option<&Place> {
        self.of_number(self.choice.on()?).map(|row| &row.place)
    }

    /// The model the keys are on, or the one of the variant they are on. It stays the chosen one when it
    /// is not in the list any more.
    pub fn chosen_row(&self) -> Option<&Row> {
        self.of_number(self.model_of(self.choice.on()?))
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
        self.index_at(self.choice.row()?)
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
        let Some(row) = self.lines.get(index).map(|line| line.at) else {
            return false;
        };
        self.change(|rows, choice| choice.choose(row, how, || rows.sight()))
    }

    /// Chooses a model alone, also when it is not found. Whether there is one. Its object is unfolded when
    /// it is folded under one.
    pub fn choose_path(&mut self, path: &Path) -> bool {
        let Some(number) = self.find(path).map(|row| row.number) else {
            return false;
        };
        let row = self.row_of(number);
        self.change(|_, choice| choice.choose(row, How::Alone, Vec::new));
        if self.is_tree() && self.chosen_index().is_none() {
            self.lay();
        }
        true
    }

    /// The keys go from a row of a model to another one of it, when both are its variants or itself. Not
    /// when several are chosen.
    pub fn choose_place(&mut self, place: &Place) -> bool {
        match self.number_of(place).filter(|_| self.choice.count() < 2) {
            Some(number) => {
                let row = self.row_of(number);
                self.change(|_, choice| choice.choose(row, How::Alone, Vec::new))
            }
            None => false,
        }
    }

    /// What is chosen, to come back to it.
    pub fn choice(&self) -> Choice {
        self.choice.clone()
    }

    /// Chooses again what was chosen before, but for what left the list since. Whether the keys are on
    /// another one.
    pub fn choose_as(&mut self, before: &Choice) -> bool {
        let is_there = before.on().is_some_and(|on| self.of_number(on).is_some());
        is_there
            && self.change(|rows, choice| {
                *choice = before.clone();
                if choice.count() > 1 {
                    choice.keep(&rows.sight());
                }
            })
    }

    /// None is chosen any more: the one that was may leave the list.
    pub fn choose_none(&mut self) {
        self.choice = Choice::default();
    }

    /// Chooses all that is in the list. Whether the keys are on another one.
    pub fn choose_all(&mut self) -> bool {
        self.change(|rows, choice| {
            let is_lost = |row: &At| rows.of_number(row.number).is_none_or(|row| row.is_lost);
            let mut sight = rows.sight();
            sight.retain(|row| !is_lost(row));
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

#[cfg(test)]
mod tests;
