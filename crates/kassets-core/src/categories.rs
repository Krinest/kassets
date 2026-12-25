//! The category of each model: the name of the folder it is in, unless a rule says otherwise.
//! `docs/kassets-toml.md` says it for whoever uses it. Nothing here touches the disk: `project`
//! keeps the rules.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use unicode_normalization::UnicodeNormalization;

/// The folders whose name says nothing of what they hold: the one above is taken.
const SAY_NOTHING: [&str; 8] = [
    "fbx", "glb", "gltf", "mesh", "meshes", "model", "models", "source",
];

/// The place of the opened folder itself.
const ROOT: &str = "./";

/// The name of a category.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Name {
    shown: String,
    /// Two names with the same one are one category.
    key: String,
}

impl Name {
    /// As it is written.
    fn new(shown: String) -> Self {
        #[cfg(test)]
        work::FOLDED.set(work::FOLDED.get() + 1);
        let accent = |c: &char| matches!(c, '\u{300}'..='\u{36f}');
        let lower = spaced(&shown).to_lowercase();
        let mut key: String = lower.nfd().filter(|c| !accent(c)).collect();
        if key.is_empty() {
            // A folder can be called `_`.
            key.clone_from(&shown);
        }
        Self { shown, key }
    }

    /// None when nothing is typed.
    fn typed(text: &str) -> Option<Self> {
        let shown = tidy(text);
        (!shown.is_empty()).then(|| Self::new(shown))
    }

    /// What the models are called that no folder under `root` names.
    fn of_root(root: &Path) -> Self {
        let name = root.file_name().unwrap_or(root.as_os_str());
        Self::of_folder(&name.to_string_lossy())
    }

    /// `office_chairs` is shown as `Office chairs`.
    fn of_folder(folder: &str) -> Self {
        let spaced = spaced(folder);
        let mut letters = spaced.chars();
        let shown: String = match letters.next() {
            Some(first) => first.to_uppercase().chain(letters).collect(),
            None => folder.to_owned(),
        };
        Self::new(shown)
    }

    fn says_nothing(&self) -> bool {
        SAY_NOTHING.contains(&self.key.as_str())
    }
}

/// One space between the words, none around them, and each accent stored in one way.
fn tidy(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").nfc().collect()
}

fn spaced(name: &str) -> String {
    tidy(&name.replace(['_', '-'], " "))
}

/// The changes made to what the folders say: a category for a place, a folder (`props/chairs/`) or
/// a model (`props/chairs/chair.glb`), from the opened folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    by_place: BTreeMap<String, Name>,
    /// What the opened folder is called by those above it in the project, when its own name says
    /// nothing.
    above: Option<Name>,
}

impl Rules {
    pub fn is_empty(&self) -> bool {
        self.by_place.is_empty()
    }

    /// The places and their category, in the order they are written.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        let rules = self.by_place.iter();
        rules.map(|(place, name)| (place.as_str(), name.shown.as_str()))
    }

    pub fn get(&self, place: &str) -> Option<&str> {
        self.by_place.get(place).map(|name| name.shown.as_str())
    }

    pub(crate) fn set(&mut self, place: &str, category: &str) {
        let name = Name::new(category.to_owned());
        self.by_place.insert(place.to_owned(), name);
    }

    /// Those of the project at `root`, as they are from the folder that is `inside` it.
    pub(crate) fn below(self, root: &Path, inside: &Path) -> Self {
        let Some(own) = inside.file_name() else {
            return self;
        };
        let own = Name::of_folder(&own.to_string_lossy());
        let above = own
            .says_nothing()
            .then(|| given(&Name::of_root(root), parent(inside), &self).name);
        let mut by_place = BTreeMap::new();
        if let Some(folder) = place_of_folder(inside) {
            for (place, name) in self.by_place {
                match place.strip_prefix(&folder) {
                    None => {}
                    Some("") => {
                        by_place.insert(ROOT.to_owned(), name);
                    }
                    // Written by hand (`seats/./`), it is no place from the root either.
                    Some(ROOT) => {}
                    Some(place) => {
                        by_place.insert(place.to_owned(), name);
                    }
                }
            }
        }
        Self { by_place, above }
    }
}

/// What a change does to the rules. It knows what was there, so that it can be undone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// The rule of each place, before and after.
    places: BTreeMap<String, (Option<Name>, Option<Name>)>,
}

impl Change {
    fn between(before: &Rules, after: &Rules) -> Self {
        let places = before.by_place.keys().chain(after.by_place.keys());
        let of = |rules: &Rules, place: &str| rules.by_place.get(place).cloned();
        let places = places.map(|p| (p.clone(), (of(before, p), of(after, p))));
        Self {
            places: places.filter(|(_, (was, is))| was != is).collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.places.is_empty()
    }

    /// The change that takes this one back.
    pub fn undo(&self) -> Self {
        let places = self.places.iter();
        Self {
            places: places
                .map(|(place, (was, is))| (place.clone(), (is.clone(), was.clone())))
                .collect(),
        }
    }

    /// The same change by the paths from the root of the project, made from the folder that is
    /// `inside` it. None when the path of that folder cannot be written.
    pub(crate) fn at_root(&self, inside: &Path) -> Option<Self> {
        let folder = place_of_folder(inside)?;
        if folder == ROOT {
            return Some(self.clone());
        }
        let places = self.places.iter().map(|(place, names)| {
            let place = match place.as_str() {
                ROOT => folder.clone(),
                place => format!("{folder}{place}"),
            };
            (place, names.clone())
        });
        Some(Self {
            places: places.collect(),
        })
    }

    /// The rules once changed. A place whose rule is not the one this change knew was changed
    /// elsewhere since: it stays so.
    pub fn applied(&self, rules: &Rules) -> Rules {
        let mut rules = rules.clone();
        for (place, (was, is)) in &self.places {
            if rules.by_place.get(place) != was.as_ref() {
                continue;
            }
            match is {
                Some(name) => rules.by_place.insert(place.clone(), name.clone()),
                None => rules.by_place.remove(place),
            };
        }
        rules
    }
}

/// Why a change cannot be made.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The name given is empty.
    NoName,
    NoCategory(String),
    /// The name of the model, or of the folder, cannot be written in a text file.
    NotText(PathBuf),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoName => f.write_str("a category needs a name"),
            Self::NoCategory(name) => write!(f, "no category is named {name}"),
            Self::NotText(path) => write!(
                f,
                "{}: its name is not UTF-8, so its category cannot be kept",
                path.display()
            ),
        }
    }
}

impl std::error::Error for Refusal {}

/// One category, and its models.
#[derive(Clone, Debug)]
pub struct Category {
    pub name: String,
    /// Their ranks in the list the categories were made from.
    pub models: Vec<usize>,
    key: String,
}

impl Category {
    /// What [`key`] gives for its name.
    pub fn key(&self) -> &str {
        &self.key
    }
}

/// What tells the names of two categories apart, whatever their accents and their case. None when
/// nothing is typed.
pub fn key(name: &str) -> Option<String> {
    Some(shown_and_key(name)?.1)
}

/// The same, with the name as it is to be shown.
pub(crate) fn shown_and_key(name: &str) -> Option<(String, String)> {
    let Name { shown, key } = Name::typed(name)?;
    Some((shown, key))
}

/// The categories of the models of a folder.
#[derive(Clone, Debug)]
pub struct Categories {
    /// What the name of the opened folder says.
    folder: Name,
    /// What it is called without a rule: its name, or the one of a folder above in the project.
    root: Name,
    models: Arc<[PathBuf]>,
    rules: Rules,
    /// By name, whatever the accents and the case.
    list: Vec<Category>,
    /// The rank in `list` of the category of each model.
    of: Vec<usize>,
}

/// The name a folder gives to its models.
struct Given {
    /// Where it comes from: the folder, or one above. None when it cannot be written.
    place: Option<String>,
    folder: PathBuf,
    name: Name,
    by_rule: bool,
}

impl Categories {
    /// `models` are paths from `root`, the opened folder, sorted.
    pub fn new(root: &Path, models: Vec<PathBuf>, rules: Rules) -> Self {
        Self::build(Name::of_root(root), models.into(), rules)
    }

    /// The same models under other rules.
    pub fn with(&self, rules: Rules) -> Self {
        Self::build(self.folder.clone(), self.models.clone(), rules)
    }

    fn build(folder: Name, models: Arc<[PathBuf]>, rules: Rules) -> Self {
        let root = rules.above.as_ref().unwrap_or(&folder).clone();
        // Each folder is looked at once, however many models it holds.
        let mut folders: HashMap<&Path, Given> = HashMap::new();
        let mut drafts: HashMap<&str, (bool, Category)> = HashMap::new();
        let mut names = Vec::with_capacity(models.len());
        for model in models.iter() {
            let folder = parent(model);
            folders
                .entry(folder)
                .or_insert_with(|| given(&root, folder, &rules));
        }
        for model in models.iter() {
            let own = place_of(model).and_then(|place| rules.by_place.get(&place));
            let folder = &folders[parent(model)];
            names.push(match own {
                Some(name) => (name, true),
                None => (&folder.name, folder.by_rule),
            });
        }
        for (rank, (name, by_rule)) in names.into_iter().enumerate() {
            let (chosen, category) = drafts.entry(&name.key).or_insert_with(|| {
                let category = Category {
                    name: name.shown.clone(),
                    models: Vec::new(),
                    key: name.key.clone(),
                };
                (by_rule, category)
            });
            // Folders write one name in several ways: what was typed is shown rather.
            if by_rule && !*chosen {
                *chosen = true;
                category.name.clone_from(&name.shown);
            }
            category.models.push(rank);
        }
        let mut list: Vec<Category> = drafts.into_values().map(|(_, category)| category).collect();
        list.sort_by(|a, b| a.key.cmp(&b.key));
        let mut of = vec![0; models.len()];
        for (rank, category) in list.iter().enumerate() {
            for &model in &category.models {
                of[model] = rank;
            }
        }
        drop(folders);
        Self {
            folder,
            root,
            models,
            rules,
            list,
            of,
        }
    }

    /// By name. None is empty.
    pub fn list(&self) -> &[Category] {
        &self.list
    }

    /// The category of a model, by its rank in the list given.
    pub fn of(&self, model: usize) -> &Category {
        &self.list[self.of[model]]
    }

    /// The category a name goes to, whatever its accents and its case. Cheap: a window asks at each
    /// key whether the name typed is taken.
    pub fn named(&self, name: &str) -> Option<&Category> {
        self.by_key(&Name::typed(name)?.key)
    }

    fn by_key(&self, key: &str) -> Option<&Category> {
        let found = self.list.binary_search_by(|c| c.key.as_str().cmp(key));
        Some(&self.list[found.ok()?])
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    /// Puts models in a category, a new one if there is none of that name. A model put back where
    /// its folder is follows it again.
    pub fn move_to(&self, models: &[usize], category: &str) -> Result<Change, Refusal> {
        let mut to = Name::typed(category).ok_or(Refusal::NoName)?;
        if let Some(there) = self.by_key(&to.key) {
            to.shown.clone_from(&there.name);
        }
        let mut rules = self.rules.clone();
        let mut folders: HashMap<&Path, bool> = HashMap::new();
        for &model in models {
            if self.of(model).key == to.key {
                continue;
            }
            let path = &self.models[model];
            let place = place_of(path).ok_or_else(|| Refusal::NotText(path.clone()))?;
            let folder = parent(path);
            let there = folders
                .entry(folder)
                .or_insert_with(|| given(&self.root, folder, &self.rules).name.key == to.key);
            if *there {
                rules.by_place.remove(&place);
            } else {
                rules.by_place.insert(place, to.clone());
            }
        }
        Ok(Change::between(&self.rules, &rules))
    }

    /// Renames a category. A name already taken by another merges it into that one.
    pub fn rename(&self, category: &str, name: &str) -> Result<Change, Refusal> {
        let mut to = Name::typed(name).ok_or(Refusal::NoName)?;
        let from = self
            .named(category)
            .ok_or_else(|| Refusal::NoCategory(category.to_owned()))?;
        if let Some(there) = self.by_key(&to.key).filter(|c| c.key != from.key) {
            to.shown.clone_from(&there.name);
        }
        if to.shown == from.name {
            return Ok(Change::between(&self.rules, &self.rules));
        }
        // A folder that is called so already needs no rule, even when it writes the name another
        // way, as long as the name is shown as asked.
        let rules = self.renamed(from, &to, |own| own.key == to.key)?;
        let after = self.with(rules);
        let shown = after.by_key(&to.key).map(|c| c.name.as_str());
        let rules = if shown == Some(to.shown.as_str()) {
            after.rules
        } else {
            self.renamed(from, &to, |own| *own == to)?
        };
        Ok(Change::between(&self.rules, &rules))
    }

    /// The rules that give `to` to all that gives `from`. `enough` says whether a place that has
    /// no rule is called well enough.
    fn renamed(
        &self,
        from: &Category,
        to: &Name,
        enough: impl Fn(&Name) -> bool,
    ) -> Result<Rules, Refusal> {
        let mut rules = self.rules.clone();
        let mut places = BTreeSet::new();
        // Also those of what is not there now: it comes back with the others.
        for (place, name) in &self.rules.by_place {
            if name.key == from.key {
                places.insert(place.clone());
            }
        }
        let mut folders = HashSet::new();
        for &model in &from.models {
            let path = &self.models[model];
            let own = || rules.by_place.contains_key(&place_of(path)?).then_some(());
            if own().is_some() || !folders.insert(parent(path)) {
                continue;
            }
            let given = given(&self.root, parent(path), &self.rules);
            places.insert(given.place.ok_or(Refusal::NotText(given.folder))?);
        }
        // A folder comes before what it holds, whose name may depend on it.
        for place in places {
            rules.by_place.remove(&place);
            let folder = match place.strip_suffix('/') {
                Some(folder) => Path::new(folder),
                None => parent(Path::new(&place)),
            };
            if !enough(&given(&self.root, folder, &rules).name) {
                rules.by_place.insert(place, to.clone());
            }
        }
        Ok(rules)
    }

    /// Takes back all that was changed about a category: what was put in it leaves it, and the
    /// folders called so have their name and their models again.
    pub fn reset(&self, category: &str) -> Result<Change, Refusal> {
        let key = Name::typed(category).ok_or(Refusal::NoName)?.key;
        let mut rules = self.rules.clone();
        rules.by_place.retain(|_, name| name.key != key);
        let mut known = rules != self.rules || self.by_key(&key).is_some();
        let mut folders: HashMap<&Path, bool> = HashMap::new();
        for model in self.models.iter() {
            let folder = parent(model);
            let called_so = *folders.entry(folder).or_insert_with(|| {
                let way = way(&self.root, folder);
                let called_so = way.last().is_some_and(|(_, name)| name.key == key);
                if called_so {
                    for place in way.iter().filter_map(|(folder, _)| place_of_folder(folder)) {
                        rules.by_place.remove(&place);
                    }
                }
                called_so
            });
            if called_so {
                known = true;
                if let Some(place) = place_of(model) {
                    rules.by_place.remove(&place);
                }
            }
        }
        if !known {
            return Err(Refusal::NoCategory(category.to_owned()));
        }
        Ok(Change::between(&self.rules, &rules))
    }

    /// Takes back every change.
    pub fn reset_all(&self) -> Change {
        Change::between(&self.rules, &Rules::default())
    }
}

/// The folders that may name a model of `folder`, the nearest first: it, then those above while the
/// name says nothing. The last one says something, or is the opened folder.
fn way<'a>(root: &Name, folder: &'a Path) -> Vec<(&'a Path, Name)> {
    let mut way = Vec::new();
    let mut folder = folder;
    loop {
        let Some(name) = folder.file_name() else {
            way.push((folder, root.clone()));
            return way;
        };
        let name = Name::of_folder(&name.to_string_lossy());
        let goes_on = name.says_nothing();
        way.push((folder, name));
        if !goes_on {
            return way;
        }
        folder = parent(folder);
    }
}

/// The nearest rule wins, then the name of the folder that says something.
fn given(root: &Name, folder: &Path, rules: &Rules) -> Given {
    let mut way = way(root, folder);
    for (folder, _) in &way {
        let place = place_of_folder(folder);
        if let Some(name) = place.as_ref().and_then(|place| rules.by_place.get(place)) {
            return Given {
                folder: folder.to_path_buf(),
                name: name.clone(),
                by_rule: true,
                place,
            };
        }
    }
    let (folder, name) = way.pop().unwrap_or((Path::new(""), root.clone()));
    Given {
        place: place_of_folder(folder),
        folder: folder.to_owned(),
        name,
        by_rule: false,
    }
}

/// The folder of a path. That of the opened folder is itself, the empty path.
fn parent(path: &Path) -> &Path {
    path.parent().unwrap_or(Path::new(""))
}

/// How a path is written in a rule: with `/` on every system. None when it is not UTF-8.
pub(crate) fn place_of(path: &Path) -> Option<String> {
    let steps = path.components().filter(|c| *c != Component::CurDir);
    let steps: Option<Vec<&str>> = steps.map(|step| step.as_os_str().to_str()).collect();
    Some(steps?.join("/"))
}

pub(crate) fn place_of_folder(folder: &Path) -> Option<String> {
    let place = place_of(folder)?;
    Some(match place.as_str() {
        "" => ROOT.to_owned(),
        _ => place + "/",
    })
}

/// What it costs, counted rather than timed, so that its test never fails by chance.
#[cfg(test)]
mod work {
    use std::cell::Cell;

    thread_local! {
        pub static FOLDED: Cell<usize> = const { Cell::new(0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_thousand_models_cost_no_more_than_their_folders() {
        let model = |i| PathBuf::from(format!("pack/kind_{}/fbx/{i}.glb", i % 100));
        let categories = {
            work::FOLDED.set(0);
            let models = (0..10_000).map(model).collect();
            Categories::new(Path::new("/opened"), models, Rules::default())
        };
        assert_eq!(categories.list().len(), 100);
        // The opened folder, then `fbx` and the one above it for each of the hundred.
        assert_eq!(work::FOLDED.get(), 201);

        // At each key of a rename: the name typed, and nothing else.
        work::FOLDED.set(0);
        assert!(categories.named("KIND 12").is_some());
        assert_eq!(work::FOLDED.get(), 1);

        // Once it is said: the folders of that category, before and after.
        work::FOLDED.set(0);
        let change = categories.rename("Kind 12", "Seats").unwrap();
        assert_eq!(change.places.len(), 1);
        assert!(work::FOLDED.get() < 250, "{}", work::FOLDED.get());
    }
}
