//! The parts of the model that is shown, as its file nests them, and those that are chosen. Plain
//! values, which know nothing of a window.

mod kept;
mod made_of;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use gpui_kit::SharedString;
use kassets_core::Model;
use kassets_core::changes::{Changes, Given, PieceTried, Target, TriedVariant};
use kassets_core::declared::Setting;
use kassets_core::facts::Facts;
use kassets_core::made_of::{MadeWith, ValueFrom};
use kassets_core::same::Same;
use kassets_core::search::{Index, Query};
use kassets_core::solids::grouped;
use kassets_render::PieceKey;
use kassets_script::{Calls, Line, Lines};

use super::choice::How;
use super::settings::title;
use crate::output::shown;
pub use kept::{KeptParts, Looked, Row};
use made_of::Asked;
pub use made_of::Source;

/// With more pieces than this, a model comes with its objects folded and has a search.
const MANY: usize = 24;

/// The objects that are said to hold a part, at most: the nearest ones.
const HOLDERS: usize = 6;

/// The pieces that something is tried on and that are counted by their names. Past it, they are counted
/// together.
const COUNTED: usize = 3;

/// How many of the changed parts are named, at most.
const LISTED: usize = 12;

/// The letters of a label that are read among other words.
const LONGEST_LABEL: usize = 40;

/// How the first row is said, with the name of the model beside.
pub const WHOLE: &str = "Whole model";

/// All that can be chosen in a model.
#[derive(Default)]
pub struct Tree {
    /// Each one is followed by those it holds. The first is the whole model.
    parts: Vec<Part>,
    materials: Vec<SharedString>,
    /// The key of each material, as the changes say it.
    keys: Vec<String>,
    /// The path of the object that all the others are in, when there is one: it has no row, for it
    /// is the whole model under another name.
    root: Option<String>,
    /// What it is made of, the script itself first. Empty for one that is made of itself alone.
    sources: Vec<Source>,
    /// Each way that they were asked for.
    asked: Vec<Asked>,
    has_labels: bool,
    /// The rows of the objects that show nothing and hold nothing.
    points: Vec<usize>,
    /// How many objects the model has.
    objects: usize,
    // What follows is found by the first that asks, or away from the window: see `with_all_found`.
    /// The row of each occurrence, by its key.
    by_key: OnceLock<HashMap<String, usize>>,
    /// See [`Self::places`].
    places: OnceLock<HashMap<Target, usize>>,
    /// See [`Self::folded_at_first`].
    folded: OnceLock<HashSet<usize>>,
    /// See [`Self::index`].
    index: OnceLock<Index>,
    /// The thread that found it all.
    #[cfg(test)]
    found_in: OnceLock<std::thread::ThreadId>,
}

/// How many of each: `2 parts, 1 setting`. What is not there is not said.
pub fn of_each(counts: &[(usize, &str)]) -> String {
    let there = counts.iter().filter(|(count, _)| *count > 0);
    let said = there.map(|(count, what)| match count {
        1 => format!("1 {what}"),
        many => format!("{} {what}s", grouped(*many as u64)),
    });
    said.collect::<Vec<_>>().join(", ")
}

/// What of the list is not as it was kept.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unkept {
    /// The rows that are not as they were kept.
    pub rows: HashSet<usize>,
    /// The rows that hold such a part and are not one themselves.
    pub holding: HashSet<usize>,
    /// How many parts are changed.
    pub count: usize,
    /// The names of the first of them.
    pub names: Vec<SharedString>,
    /// The settings of the script that are not as they were kept, by their names.
    pub settings: Vec<SharedString>,
    /// The pieces of an assembly that something is tried on. No variant keeps it.
    pub pieces: Vec<UnkeptPiece>,
}

/// What is tried on a piece of an assembly.
#[derive(Clone, Debug, PartialEq)]
pub struct UnkeptPiece {
    /// What it is called.
    pub name: SharedString,
    /// The names of its settings.
    pub settings: Vec<SharedString>,
    /// Another variant is tried on it, or none.
    pub has_variant: bool,
}

/// What a piece is called, by its key: its own name, without what holds it.
pub fn last_step(key: &str) -> SharedString {
    shown(key.rsplit('/').next().unwrap_or(key)).into()
}

/// The pieces that something is tried on in these changes, as a sentence says them, and whether they are
/// several.
pub fn pieces_said(changes: &Changes) -> Option<(String, bool)> {
    let count = changes.placed().len();
    let said = match count {
        0 => return None,
        1..=COUNTED => {
            let names = changes
                .placed()
                .keys()
                .map(|key| last_step(key).to_string());
            names.collect::<Vec<_>>().join(", ")
        }
        many => format!("{} pieces", grouped(many as u64)),
    };
    Some((said, count > 1))
}

/// What is said of the pieces that a variant did not keep: `by` is the script that places them, when it is
/// known.
pub fn still_tried(changes: &Changes, by: Option<&str>) -> Option<String> {
    let (names, are_many) = pieces_said(changes)?;
    let (are, them) = if are_many {
        ("are", "them")
    } else {
        ("is", "it")
    };
    let by = by.map_or_else(|| format!("the script that places {them}"), str::to_owned);
    Some(format!(
        "{names} {are} still tried: only {by} or its places can keep {them}."
    ))
}

impl Unkept {
    /// What is not kept as it is read, and how much more there is.
    pub fn listed(&self) -> Vec<SharedString> {
        let settings = self.settings.iter().map(|name| title(name));
        let pieces = self.pieces.iter().map(|piece| {
            let variant = piece.has_variant.then(|| SharedString::from("Variant"));
            let settings = piece.settings.iter().map(|it| title(it));
            let all: Vec<SharedString> = variant.into_iter().chain(settings).collect();
            format!("{}: {}", piece.name, all.join(", ")).into()
        });
        let all = settings.chain(pieces).chain(self.names.iter().cloned());
        let mut all: Vec<SharedString> = all.collect();
        all.truncate(LISTED);
        let count = self.settings.len() + self.pieces.len() + self.count;
        let more = count.saturating_sub(all.len());
        if more > 0 {
            all.push(format!("and {} more", grouped(more as u64)).into());
        }
        all
    }

    /// How many of each: `2 parts, 1 setting, 1 setting of lamp_2`. None when nothing can be counted.
    pub fn counted(&self) -> Option<String> {
        let said = of_each(&[(self.count, "part"), (self.settings.len(), "setting")]);
        let both = |settings: usize, variant: String| {
            let settings = of_each(&[(settings, "setting")]);
            let both = [settings, variant].into_iter().filter(|it| !it.is_empty());
            both.collect::<Vec<_>>().join(" and ")
        };
        let pieces: Vec<String> = match self.pieces.len() {
            0..=COUNTED => {
                let each = self.pieces.iter().map(|piece| {
                    let variant = if piece.has_variant { "the variant" } else { "" };
                    let what = both(piece.settings.len(), variant.to_owned());
                    format!("{what} of {}", piece.name)
                });
                each.collect()
            }
            many => {
                let settings = self.pieces.iter().map(|it| it.settings.len()).sum();
                let variants = self.pieces.iter().filter(|it| it.has_variant).count();
                let what = both(settings, of_each(&[(variants, "variant")]));
                vec![format!("{what} of {} pieces", grouped(many as u64))]
            }
        };
        let all = (!said.is_empty()).then_some(said).into_iter();
        let all: Vec<String> = all.chain(pieces).collect();
        (!all.is_empty()).then(|| all.join(", "))
    }
}

/// The whole model, an object, or the material of one object. An object that holds nothing and has
/// one material is one part with it.
#[derive(PartialEq)]
pub struct Part {
    /// Its key, for an object of a script.
    pub name: SharedString,
    /// The text that its script gives to read in place of its name.
    pub label: Option<SharedString>,
    pub target: Target,
    /// How deep it is, from 1. What is right under the whole model is beside it.
    pub level: usize,
    /// None for the whole model only.
    up: Option<usize>,
    /// The index after the last one it holds.
    end: usize,
    /// What the renderer calls it, when it is the material of one object.
    pub piece: Option<PieceKey>,
    /// The other ones, for a zone over several materials: it is changed as a whole.
    rest: Vec<PieceKey>,
    /// Its place among the parts of the model, when it is an object and not only a material of it. That
    /// of the single root for the whole model.
    object: Option<usize>,
    /// The place of the way it was asked for among those of the tree, when it is an occurrence.
    source: Option<usize>,
}

impl Part {
    /// The key of the material it is.
    fn material(&self) -> Option<&String> {
        match &self.target {
            Target::MaterialOf { material, .. } => Some(material),
            _ => None,
        }
    }

    /// Its label, then its name, which the changes hold on to. Its name alone when it has no label.
    pub fn read(&self) -> SharedString {
        match &self.label {
            Some(label) => format!("{label} · {}", self.name).into(),
            None => self.name.clone(),
        }
    }

    /// The same among other words, which a long label would hide.
    pub fn read_shortly(&self) -> SharedString {
        let label = self.label.as_deref().unwrap_or_default();
        let cut = label.char_indices().nth(LONGEST_LABEL);
        match cut {
            Some((at, _)) => format!("{}… · {}", label[..at].trim_end(), self.name).into(),
            None => self.read(),
        }
    }

    /// Whether it is a zone. What holds one does not count it: a zone is over what is there already.
    pub fn is_zone(&self) -> bool {
        matches!(self.target, Target::Zone { .. })
    }

    /// Its own pieces, without those of what it holds.
    fn own(&self) -> impl Iterator<Item = PieceKey> + '_ {
        self.piece.into_iter().chain(self.rest.iter().copied())
    }
}

/// A zone of an object, as the list has it.
struct Zoned {
    /// The object it is on.
    on: usize,
    name: String,
    pieces: Vec<PieceKey>,
}

impl Tree {
    /// `name` is the one of the model.
    pub fn of(name: &SharedString, facts: &Facts) -> Self {
        Self::made(name, facts, &[])
    }

    /// The same with the zones of a model, each under what it is on, in their order.
    pub fn with_zones(name: &SharedString, facts: &Facts, model: &Model) -> Self {
        let zones = model.zones.iter().flatten().filter_map(|zone| {
            let mesh = &model.meshes[model.parts[zone.part].mesh?];
            let mut pieces: Vec<PieceKey> = Vec::new();
            for surface in &mesh.surfaces {
                let piece = PieceKey {
                    part: zone.part,
                    material: surface.material,
                };
                if !pieces.contains(&piece) {
                    pieces.push(piece);
                }
            }
            Some(Zoned {
                on: zone.on,
                name: model.parts[zone.part].name.clone(),
                pieces,
            })
        });
        Self::made(name, facts, &zones.collect::<Vec<_>>())
    }

    fn made(name: &SharedString, facts: &Facts, zones: &[Zoned]) -> Self {
        let objects = &facts.parts;
        let places = objects.iter().zip(0..);
        let places: HashMap<&str, usize> = places.map(|(it, at)| (it.path.as_str(), at)).collect();
        let keys = facts.materials.iter().zip(0..);
        let keys: HashMap<&str, usize> = keys.map(|(it, at)| (it.key.as_str(), at)).collect();
        let materials = facts.materials.iter().map(|it| said(&it.name, &it.key));
        let materials: Vec<SharedString> = materials.collect();

        let (mut sources, asked) = made_of::of(facts, &places);
        let is_assembly = !sources.is_empty();

        let mut held = vec![Vec::new(); objects.len()];
        let mut roots = Vec::new();
        for (at, object) in objects.iter().enumerate() {
            let holder = object.parent.as_deref().and_then(|path| places.get(path));
            match holder {
                Some(holder) => held[*holder].push(at),
                None => roots.push(at),
            }
        }

        let root = match roots[..] {
            [root] => Some(root),
            _ => None,
        };
        let mut points = Vec::new();
        let mut parts = vec![Part {
            name: name.clone(),
            label: None,
            target: Target::Model,
            level: 1,
            up: None,
            end: 1,
            piece: None,
            rest: Vec::new(),
            object: root,
            source: None,
        }];
        // Each with what holds it. The next one is the last.
        let mut next: Vec<(usize, usize)> = roots.into_iter().rev().map(|at| (at, 0)).collect();
        while let Some((at, up)) = next.pop() {
            let object = &objects[at];
            let step = object.path.rsplit('/').next().unwrap_or_default();
            let name = said(&object.name, step);
            let level = if up == 0 { 1 } else { parts[up].level + 1 };
            // The single root has no row: what it holds, its materials too, comes right under the
            // whole model.
            let is_root = root == Some(at);
            let label = object.label.as_deref().filter(|_| !is_root);
            let label = label.map(|label| SharedString::from(shown(label)));
            let worn = object.materials.iter();
            let worn = worn.filter_map(|key| Some((key.clone(), Some(*keys.get(key.as_str())?))));
            let bare = object.is_partly_bare.then(|| (String::new(), None));
            let worn: Vec<(String, Option<usize>)> = worn.chain(bare).collect();
            let is_one = !is_root && worn.len() == 1 && held[at].is_empty();
            let of_object = if is_root { 0 } else { parts.len() };
            let source = object.source.filter(|_| is_assembly && !is_root);
            if let Some(source) = source {
                sources[asked[source].source].rows.push(parts.len());
            }
            if worn.is_empty() && held[at].is_empty() && !is_root {
                points.push(parts.len());
            }
            if !is_one && !is_root {
                parts.push(Part {
                    name: name.clone(),
                    label: label.clone(),
                    target: Target::Object(object.path.clone()),
                    level,
                    up: Some(up),
                    end: of_object + 1,
                    piece: None,
                    rest: Vec::new(),
                    object: Some(at),
                    source,
                });
            }
            let has_one = worn.len() == 1;
            for (key, material) in worn {
                let end = parts.len() + 1;
                let (name, level, up) = match is_one {
                    true => (name.clone(), level, up),
                    false => {
                        let level = if is_root { level } else { level + 1 };
                        (named(&materials, material), level, of_object)
                    }
                };
                parts.push(Part {
                    name,
                    label: label.clone().filter(|_| is_one),
                    target: Target::MaterialOf {
                        object: object.path.clone(),
                        material: key,
                    },
                    level,
                    up: Some(up),
                    end,
                    piece: Some(PieceKey { part: at, material }),
                    rest: Vec::new(),
                    object: is_one.then_some(at),
                    source: source.filter(|_| is_one),
                });
            }
            // Under the only material there is, or else under the object.
            let under = if has_one { parts.len() - 1 } else { of_object };
            for zone in zones.iter().filter(|zone| zone.on == at) {
                parts.push(Part {
                    name: shown(&zone.name).into(),
                    label: None,
                    target: Target::Zone {
                        object: object.path.clone(),
                        zone: zone.name.clone(),
                    },
                    level: if under == 0 {
                        1
                    } else {
                        parts[under].level + 1
                    },
                    up: Some(under),
                    end: parts.len() + 1,
                    piece: zone.pieces.first().copied(),
                    rest: zone.pieces.iter().skip(1).copied().collect(),
                    object: None,
                    source: None,
                });
            }
            next.extend(held[at].iter().rev().map(|inside| (*inside, of_object)));
        }
        // Those it holds come after it: they are done first.
        for at in (1..parts.len()).rev() {
            if let Some(up) = parts[at].up {
                parts[up].end = parts[up].end.max(parts[at].end);
            }
        }
        let root = root.map(|at| objects[at].path.clone());
        Self {
            parts,
            materials,
            keys: facts.materials.iter().map(|it| it.key.clone()).collect(),
            root,
            sources,
            asked,
            has_labels: objects.iter().any(|object| object.label.is_some()),
            points,
            objects: objects.len(),
            by_key: OnceLock::new(),
            places: OnceLock::new(),
            folded: OnceLock::new(),
            index: OnceLock::new(),
            #[cfg(test)]
            found_in: OnceLock::new(),
        }
    }

    /// The same, with all that goes through its rows once: whoever shows it does not wait for it. Not what a
    /// search looks in, which few models need: each value of a setting would wait for it.
    pub fn with_all_found(self) -> Self {
        self.by_key();
        self.places();
        self.folded_at_first();
        #[cfg(test)]
        let _ = self.found_in.set(std::thread::current().id());
        self
    }

    /// About how many bytes it takes, with what was found of it.
    pub fn bytes(&self) -> usize {
        let names = |target: &Target| match target {
            Target::Model => 0,
            Target::Material(name) | Target::Object(name) => name.len(),
            Target::MaterialOf { object, material } => object.len() + material.len(),
            Target::Zone { object, zone } => object.len() + zone.len(),
        };
        let parts = self.parts.iter().map(|part| {
            let label = part.label.as_ref().map_or(0, |label| label.len());
            let texts = part.name.len() + label + names(&part.target);
            size_of::<Part>() + texts + size_of_val(&*part.rest)
        });
        let by_key = self.by_key.get().map_or(0, |rows| {
            let keys: usize = rows.keys().map(String::len).sum();
            keys + rows.capacity() * size_of::<(String, usize)>()
        });
        let places = self.places.get().map_or(0, |rows| {
            let names: usize = rows.keys().map(names).sum();
            names + rows.capacity() * size_of::<(Target, usize)>()
        });
        let folded = self.folded.get().map_or(0, HashSet::capacity) * size_of::<usize>();
        parts.sum::<usize>() + by_key + places + folded
    }

    #[cfg(test)]
    pub fn found_in(&self) -> Option<std::thread::ThreadId> {
        self.found_in.get().copied()
    }

    /// Whether the model has this name.
    pub fn is_called(&self, name: &SharedString) -> bool {
        self.parts.first().is_some_and(|whole| whole.name == *name)
    }

    /// Whether all that is said of its rows, by their numbers, is as true of those of another one.
    pub fn has_rows_of(&self, other: &Self) -> bool {
        self.root == other.root && self.parts == other.parts
    }

    /// Whether a part has a label, listed or not.
    pub fn has_labels(&self) -> bool {
        self.has_labels
    }

    /// The rows of its points: the objects that show nothing and hold nothing.
    pub fn points(&self) -> &[usize] {
        &self.points
    }

    /// The place among the parts of the model of the object that a row is, or that its material or its
    /// zone is of. None for the whole of a model that has several roots.
    pub fn object_of(&self, row: usize) -> Option<usize> {
        let part = self.parts.get(row)?;
        match part.is_zone() {
            true => self.object_of(part.up?),
            false => part.object.or(part.piece.map(|piece| piece.part)),
        }
    }

    /// What the model is made of, the script itself first. Empty for one that is made of itself alone.
    pub fn sources(&self) -> &[Source] {
        &self.sources
    }

    /// Where an occurrence came from. None for any other row, that of the whole model too.
    pub fn source_of(&self, row: usize) -> Option<&Source> {
        let asked = self.asked.get(self.parts.get(row)?.source?)?;
        self.sources.get(asked.source)
    }

    /// What an occurrence was made with. None for any other row.
    pub fn made_with(&self, row: usize) -> Option<&Arc<MadeWith>> {
        let asked = self.asked.get(self.parts.get(row)?.source?)?;
        Some(&asked.made_with)
    }

    /// The key of an occurrence, which is the path of its part. None for any other row.
    pub fn piece_key(&self, row: usize) -> Option<&str> {
        let part = self.parts.get(row).filter(|part| part.source.is_some())?;
        match &part.target {
            Target::Object(object) | Target::MaterialOf { object, .. } => Some(object),
            Target::Model | Target::Material(_) | Target::Zone { .. } => None,
        }
    }

    /// The row of an occurrence, by its key.
    pub fn piece(&self, key: &str) -> Option<usize> {
        self.by_key().get(key).copied()
    }

    fn by_key(&self) -> &HashMap<String, usize> {
        self.by_key.get_or_init(|| {
            let mut rows = HashMap::new();
            for row in 0..self.parts.len() {
                if let Some(key) = self.piece_key(row) {
                    rows.entry(key.to_owned()).or_insert(row);
                }
            }
            rows
        })
    }

    /// The occurrence that a place which is not there any more was of. One that is one part with its
    /// material has another place once a setting gives it another material.
    pub fn piece_of(&self, gone: &Target) -> Option<usize> {
        match gone {
            Target::Object(object) | Target::MaterialOf { object, .. } => self.piece(object),
            Target::Model | Target::Material(_) | Target::Zone { .. } => None,
        }
    }

    /// How many occurrences a line of a script placed, without those that they hold.
    pub fn placed_by(&self, line: Line, lines: &Lines) -> usize {
        let is_by = |row: usize| {
            let object = self.parts[row].object.into_iter();
            let mut calls = object.flat_map(|at| lines.of_part(at));
            calls.any(|calls| calls.contains(&line))
        };
        let all = (1..self.parts.len()).filter(|row| self.source_of(*row).is_some());
        let all = all.filter(|row| is_by(*row) && !self.around(*row).is_some_and(is_by));
        all.count()
    }

    /// The nearest occurrence that a row is in, without itself. None for one that only the script
    /// itself makes.
    fn around(&self, row: usize) -> Option<usize> {
        self.above(row).find(|up| self.source_of(*up).is_some())
    }

    /// What says whose a row is, where its name is not enough: the nearest occurrence that it is in,
    /// or the part that holds it.
    pub fn whose(&self, row: usize) -> Option<&Part> {
        let up = self.around(row).or_else(|| self.parts.get(row)?.up)?;
        self.parts.get(up)
    }

    /// The rows that are folded until a hand unfolds them: all but those that hold an occurrence.
    fn folded_at_first(&self) -> &HashSet<usize> {
        self.folded.get_or_init(|| {
            let mut holds = vec![false; self.parts.len()];
            // Those it holds come after it.
            for (at, part) in self.parts.iter().enumerate().rev() {
                if let Some(up) = part.up {
                    holds[up] |= holds[at] || part.source.is_some();
                }
            }
            let rows = 0..self.parts.len();
            rows.filter(|row| self.is_branch(*row) && !holds[*row])
                .collect()
        })
    }

    /// What a search looks in: [the paths](Self::paths), then [the labels](Self::labels).
    fn index(&self) -> &Index {
        (self.index).get_or_init(|| Index::new(self.paths().chain(self.labels())))
    }

    pub fn get(&self, part: usize) -> Option<&Part> {
        self.parts.get(part)
    }

    /// The pieces of a part, and of all it holds but the zones.
    pub fn pieces(&self, part: usize) -> impl Iterator<Item = PieceKey> + '_ {
        let end = self.parts.get(part).map_or(part, |it| it.end);
        let inside = self.parts.get(part..end).unwrap_or_default();
        let inside = inside.iter().enumerate();
        let counted = inside.filter(|(at, it)| *at == 0 || !it.is_zone());
        counted.flat_map(|(_, it)| it.own())
    }

    /// What a zone is over, when it is one part with its material.
    pub fn under_zone(&self, zone: PieceKey) -> Option<PieceKey> {
        let zone = self.parts.get(self.at(zone)?).filter(|it| it.is_zone())?;
        self.parts.get(zone.up?)?.piece
    }

    /// The lines of the scripts that made a part and all it holds, each once: first where it was made,
    /// or for a material of an object where the first shape that wears it was. None for the whole
    /// model, which all of the script makes.
    pub fn lines_of(&self, part: usize, lines: &Lines) -> Vec<Line> {
        let end = self.parts.get(part).filter(|_| part > 0);
        let inside = end.and_then(|it| self.parts.get(part..it.end));
        let mut seen = HashSet::new();
        let mut found = Vec::new();
        let mut add = |calls: &Calls| {
            found.extend(calls.iter().filter(|line| seen.insert(**line)));
        };
        for row in inside.unwrap_or_default() {
            row.object
                .iter()
                .flat_map(|at| lines.of_part(*at))
                .for_each(&mut add);
            if let Some(PieceKey { part, material }) = row.piece {
                lines.of_shapes(part, material).for_each(&mut add);
                lines.of_part(part).for_each(&mut add);
            }
        }
        found
    }

    /// The pieces that a line of a script makes, alone or with others.
    pub fn made_by(&self, script: &Path, line: u32, lines: &Lines) -> Vec<PieceKey> {
        let is_it = |it: &Line| it.line == line && lines.is_of(*it, script);
        let leads = |calls: &Calls| calls.iter().any(is_it);
        let mut made = Vec::new();
        let mut at = 0;
        while let Some(row) = self.parts.get(at) {
            let mut own = row.object.iter().flat_map(|at| lines.of_part(*at));
            if own.any(leads) {
                // With all it holds.
                made.extend(self.pieces(at));
                at = row.end;
                continue;
            }
            made.extend(row.piece.filter(|piece| {
                let mut shapes = lines.of_shapes(piece.part, piece.material);
                shapes.any(leads)
            }));
            at += 1;
        }
        made
    }

    /// The pieces of a material, wherever they are.
    fn of_material(&self, material: Option<usize>) -> impl Iterator<Item = PieceKey> + '_ {
        self.pieces(0)
            .filter(move |piece| piece.material == material)
    }

    /// How many materials the model has.
    pub fn materials(&self) -> usize {
        self.materials.len()
    }

    /// The key of a material, as the changes say it: empty for the surfaces that have none.
    fn key_of(&self, material: Option<usize>) -> &str {
        let key = material.and_then(|material| self.keys.get(material));
        key.map_or("", String::as_str)
    }

    /// How many pieces the model has.
    pub fn count(&self) -> usize {
        self.pieces(0).count()
    }

    /// How many parts it has: its objects, as `ka inspect` and the limits count them.
    pub fn objects(&self) -> usize {
        self.objects
    }

    /// What these rows are, with all they hold: `2 parts, 1 material`. A material counts when its
    /// object does not, and a zone when it is one of them.
    fn counted(&self, rows: &[usize]) -> String {
        if rows == [0] {
            return of_each(&[(self.objects, "part")]);
        }
        let held = |row: &usize| *row..self.parts.get(*row).map_or(*row, |it| it.end);
        let all: HashSet<usize> = rows.iter().flat_map(held).collect();
        let is_object = |row: &usize| self.parts[*row].object.is_some();
        let is_zone = |row: &usize| self.parts[*row].is_zone();
        let objects = all.iter().filter(|row| is_object(row)).count();
        let zones = rows.iter().filter(|row| is_zone(row)).count();
        let materials = all.iter().filter(|row| !is_object(row) && !is_zone(row));
        // Those of the one object that is chosen are said: it is a single part.
        let is_one = rows.len() == 1 && objects == 1;
        let is_apart = |row: &&usize| self.parts[**row].up.is_none_or(|up| !all.contains(&up));
        let materials = materials.filter(|row| is_one || is_apart(row)).count();
        of_each(&[(objects, "part"), (materials, "material"), (zones, "zone")])
    }

    /// The material of one object that a piece is.
    pub fn target_of(&self, piece: PieceKey) -> Option<&Target> {
        self.at(piece).map(|at| &self.parts[at].target)
    }

    /// The row of a piece.
    pub fn at(&self, piece: PieceKey) -> Option<usize> {
        let mut parts = self.parts.iter();
        parts.position(|part| part.own().any(|own| own == piece))
    }

    /// The piece itself, or one of its part when no row has it: what is between two broken pieces may show a
    /// material that the part has nowhere else.
    pub fn known(&self, piece: PieceKey) -> PieceKey {
        if self.at(piece).is_some() {
            return piece;
        }
        let other = self.pieces(0).find(|other| other.part == piece.part);
        other.unwrap_or(piece)
    }

    /// The rows of the pieces that are inside a place. `places` are those of [`Self::places`].
    pub fn inside(&self, target: &Target, places: &HashMap<Target, usize>) -> Vec<usize> {
        let rows = match target {
            Target::Model | Target::Material(_) => 0..self.parts.len(),
            Target::Object(_) | Target::MaterialOf { .. } | Target::Zone { .. } => {
                match places.get(target) {
                    Some(at) => *at..self.parts[*at].end,
                    None => 0..0,
                }
            }
        };
        let is_in = |part: &Part| match target {
            Target::Material(key) => part.material() == Some(key),
            Target::Zone { .. } => part.piece.is_some(),
            _ => part.piece.is_some() && !part.is_zone(),
        };
        rows.filter(|at| is_in(&self.parts[*at])).collect()
    }

    /// The rows nothing is seen of, and how many pieces are hidden.
    pub fn hidden(&self, is_hidden: impl Fn(PieceKey) -> bool) -> (HashSet<usize>, usize) {
        // Of the rows before each one: the pieces, and those that are hidden.
        let mut before = vec![(0, 0)];
        for part in &self.parts {
            let (mut pieces, mut hidden) = before[before.len() - 1];
            let own = part.piece.filter(|_| !part.is_zone());
            pieces += usize::from(own.is_some());
            hidden += usize::from(own.is_some_and(&is_hidden));
            before.push((pieces, hidden));
        }
        let is_all = |(at, part): &(usize, &Part)| {
            if part.is_zone() {
                return part.piece.is_some_and(&is_hidden);
            }
            let (from, to) = (before[*at], before[part.end]);
            to.0 > from.0 && to.0 - from.0 == to.1 - from.1
        };
        let rows = self.parts.iter().enumerate().filter(is_all);
        let rows: HashSet<usize> = rows.map(|(at, _)| at).collect();
        // One that goes with its object is not said beside it.
        let is_alone = |at: &&usize| {
            let zone = self.parts.get(**at).filter(|it| it.is_zone());
            let up = zone.and_then(|it| it.up);
            up.is_some_and(|up| !rows.contains(&up))
        };
        let zones = rows.iter().filter(is_alone).count();
        (rows, before[self.parts.len()].1 + zones)
    }

    /// What is not as it was kept, from the pieces that do not look the same and the places that
    /// something else is said of. A row is changed when all its pieces are, or when something else
    /// is said of it and one of them is.
    pub fn unkept(
        &self,
        is_changed: impl Fn(PieceKey) -> bool,
        is_said: impl Fn(&Target) -> bool,
    ) -> Unkept {
        let mut unkept = Unkept::default();
        // Of the rows before each one: the pieces, and those that are changed.
        let mut before = vec![(0, 0)];
        for part in &self.parts {
            let (mut pieces, mut changed) = before[before.len() - 1];
            pieces += usize::from(part.piece.is_some());
            // What a zone does not say is as under it: that is changed there.
            let is_own = match part.is_zone() {
                true => is_said(&part.target),
                false => part.piece.is_some_and(&is_changed),
            };
            if is_own {
                changed += 1;
                if unkept.names.len() < LISTED {
                    unkept.names.push(self.name_in_list(part));
                }
            }
            before.push((pieces, changed));
        }
        unkept.count = before[self.parts.len()].1;
        let root = self.root.clone().map(Target::Object);
        for (at, part) in self.parts.iter().enumerate() {
            let (from, to) = (before[at], before[part.end]);
            let (pieces, changed) = (to.0 - from.0, to.1 - from.1);
            if changed == 0 {
                continue;
            }
            let is_root = |root: &Target| at == 0 && is_said(root);
            if changed == pieces || is_said(&part.target) || root.as_ref().is_some_and(is_root) {
                unkept.rows.insert(at);
            } else {
                unkept.holding.insert(at);
            }
        }
        unkept
    }

    /// Says of the pieces that something is tried on that they are not kept: `tried` has what, by their
    /// keys.
    pub fn say_tried(&self, tried: &BTreeMap<String, PieceTried>, unkept: &mut Unkept) {
        for (key, tried) in tried {
            let names = tried
                .settings
                .iter()
                .map(|(name, _)| name.to_owned().into());
            unkept.pieces.push(UnkeptPiece {
                name: last_step(key),
                settings: names.collect(),
                has_variant: tried.variant != TriedVariant::AsPlaced,
            });
            let Some(row) = self.piece(key) else {
                continue;
            };
            unkept.holding.remove(&row);
            unkept.rows.insert(row);
            let above = self.above(row).filter(|up| !unkept.rows.contains(up));
            let above: Vec<usize> = above.collect();
            unkept.holding.extend(above);
        }
    }

    /// How a part is read out of the tree: a material is said with the object it is of.
    fn name_in_list(&self, part: &Part) -> SharedString {
        let holder = part.up.and_then(|up| self.parts.get(up));
        let holder = holder.filter(|holder| match (&holder.target, &part.target) {
            (
                Target::Object(holder),
                Target::MaterialOf { object, .. } | Target::Zone { object, .. },
            ) => holder == object,
            (Target::MaterialOf { .. }, Target::Zone { .. }) => true,
            _ => false,
        });
        match holder {
            Some(holder) => format!("{} / {}", holder.read_shortly(), part.name).into(),
            None => part.read_shortly(),
        }
    }

    /// The name of a row out of the tree.
    pub fn title(&self, row: usize) -> Option<SharedString> {
        match row {
            0 => Some(WHOLE.into()),
            _ => self.parts.get(row).map(|part| self.name_in_list(part)),
        }
    }

    /// The rows of the pieces that have each material, by its place in the model.
    pub fn by_material(&self) -> HashMap<usize, Vec<usize>> {
        let mut rows: HashMap<usize, Vec<usize>> = HashMap::new();
        for (at, part) in self.parts.iter().enumerate() {
            let piece = part.piece.filter(|_| !part.is_zone());
            if let Some(material) = piece.and_then(|piece| piece.material) {
                rows.entry(material).or_default().push(at);
            }
        }
        rows
    }

    /// Those that hold some of these rows, but for the whole model.
    pub fn holding(&self, rows: &HashSet<usize>) -> HashSet<usize> {
        let above = rows.iter().flat_map(|row| self.above(*row));
        above.filter(|up| *up > 0).collect()
    }

    /// Those that hold a part, from the nearest one to the whole model.
    fn above(&self, part: usize) -> impl Iterator<Item = usize> + '_ {
        let up = |part: usize| self.parts.get(part).and_then(|it| it.up);
        std::iter::successors(up(part), move |at| up(*at))
    }

    /// The first of them that is seen to be more than the part. One that is all there is to see is
    /// the whole model.
    fn holder(&self, part: usize) -> Option<usize> {
        let zone = self.parts.get(part).filter(|it| it.is_zone());
        if let Some(zone) = zone {
            return zone.up;
        }
        let own = self.pieces(part).count();
        let holder = self.above(part).find(|at| self.pieces(*at).count() > own)?;
        let is_all = self.pieces(holder).count() == self.count();
        Some(if is_all { 0 } else { holder })
    }

    /// Whether a part is another one, or in it.
    pub fn is_in(&self, part: usize, other: usize) -> bool {
        self.parts
            .get(other)
            .is_some_and(|it| (other..it.end).contains(&part))
    }

    /// Whether it holds others in the list. The whole model does not fold.
    fn is_branch(&self, part: usize) -> bool {
        part > 0 && self.parts.get(part).is_some_and(|it| it.end > part + 1)
    }

    /// Each part by its names. An object that is one part with its material has both.
    pub fn places(&self) -> &HashMap<Target, usize> {
        self.places.get_or_init(|| {
            let mut places = HashMap::new();
            for (at, part) in self.parts.iter().enumerate() {
                if let Target::MaterialOf { object, .. } = &part.target {
                    places.entry(Target::Object(object.clone())).or_insert(at);
                }
                places.insert(part.target.clone(), at);
            }
            // What a trial or a variant says of the single root is said of all there is.
            if let Some(root) = &self.root {
                places.insert(Target::Object(root.clone()), 0);
            }
            places
        })
    }

    /// Where the search looks for each part but the whole model: its name comes last.
    fn paths(&self) -> impl Iterator<Item = PathBuf> + '_ {
        self.parts.iter().skip(1).map(|part| match &part.target {
            Target::MaterialOf { object, material } => {
                let up = part.up.and_then(|up| self.parts.get(up));
                let is_row_of_material = up.is_some_and(|up| match &up.target {
                    Target::Object(holder) => holder == object,
                    // A material of the single root.
                    Target::Model => self.root.as_ref() == Some(object),
                    _ => false,
                });
                match is_row_of_material {
                    true => format!("{object}/{material}").into(),
                    false => format!("{material}/{object}").into(),
                }
            }
            Target::Object(path) => path.into(),
            Target::Zone { object, zone } => format!("{object}/{zone}").into(),
            Target::Model | Target::Material(_) => PathBuf::new(),
        })
    }

    /// The same for the parts that have a label, in the order of [`Self::labelled`]: the label comes last,
    /// and the names are before it, for words of both to find it.
    fn labels(&self) -> impl Iterator<Item = PathBuf> + '_ {
        let parts = self.paths().zip(self.parts.iter().skip(1));
        parts.filter_map(|(path, part)| Some(path.join(part.label.as_ref()?.replace('/', " "))))
    }

    /// The rows that have a label.
    fn labelled(&self) -> impl Iterator<Item = usize> + '_ {
        let rows = self.parts.iter().enumerate();
        rows.filter(|(_, part)| part.label.is_some())
            .map(|(row, _)| row)
    }
}

/// A name as it is read, with what tells it from the others of the same name in its key: `leg#2`,
/// or `#1` when it has none.
fn said(name: &str, key: &str) -> SharedString {
    let rank = key.find('#').map_or("", |at| &key[at..]);
    shown(&format!("{name}{rank}")).into()
}

fn named(materials: &[SharedString], material: Option<usize>) -> SharedString {
    let name = material.and_then(|material| materials.get(material));
    name.cloned().unwrap_or("No material".into())
}

/// What is said of what is chosen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    /// Its label, when it has one.
    pub name: SharedString,
    /// Its own name when its label is said in place of it. The place then ends with it.
    pub key: Option<SharedString>,
    /// The name of the model, beside the whole of it.
    pub of: Option<SharedString>,
    /// The objects it is in.
    pub place: Option<SharedString>,
    /// What it is made of.
    pub what: SharedString,
    /// What contains it, up to the whole model.
    pub holder: Option<SharedString>,
    /// How many objects have its material, when others do.
    pub everywhere: Option<usize>,
    /// The objects that are the same as it, when there are.
    pub same: Option<Twins>,
    /// Where it came from, when it is an occurrence.
    pub occurrence: Option<Occurrence>,
    /// The nearest occurrence that it is in, or that all of them are in.
    pub around: Option<Around>,
    /// What the occurrences that are chosen were made with, when they are all of one script that has
    /// settings.
    pub placed: Option<Arc<Placed>>,
}

/// The settings of the script of the occurrences that are chosen, with the values they were made with.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// In the order and the groups of the script.
    pub settings: Arc<[Setting]>,
    /// Those of each setting, in the same order.
    pub values: Vec<PlacedValue>,
    /// That of the first one, without its folders: `tray.kasset`.
    pub source: SharedString,
    /// The script whose line placed the first one, without its folders.
    pub by: SharedString,
    /// The variant that the first one was given.
    pub variant: Option<SharedString>,
    /// How many occurrences are chosen.
    pub count: usize,
    /// The key of the only one that is chosen, and what it is made with now.
    pub piece: Option<(SharedString, Arc<MadeWith>)>,
    /// What the variants of the only one are of, from the opened folder: its script, or the file it is.
    /// None for a model that stays in its script, which has none, and for several.
    pub model: Option<PathBuf>,
}

/// The value of a setting over the occurrences that are chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedValue {
    /// The lowest of a number, else the first one.
    pub low: Given,
    /// The highest of a number, else the first one.
    pub high: Given,
    /// All of them have the same.
    pub is_alike: bool,
    /// Some of them read it.
    pub is_read: bool,
    /// None when they do not all have it from the same place.
    pub from: Option<ValueFrom>,
}

/// The occurrence that what is chosen is in, as its row says it.
#[derive(Clone, Debug, PartialEq)]
pub struct Around {
    /// Its label, else its key.
    pub name: SharedString,
    /// The name of its source without its folders: `lamp.kasset`, or `street.kasset:5`.
    pub source: SharedString,
    /// The same with them.
    pub made_by: SharedString,
}

/// What an occurrence came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Occurrence {
    /// That of its source.
    pub name: SharedString,
    /// How many occurrences that source has in the list, with itself.
    pub count: usize,
    /// Its source has no tab: it is a line of a script.
    pub is_line: bool,
    /// Its script can be opened with the values it was made with: it is no line of a script nor a
    /// file, and it has settings or a variant.
    pub can_be_placed: bool,
}

/// A material of what the look is of, with the pieces that have it there.
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    /// As the changes say it: empty for the surfaces that have none.
    pub key: String,
    pub name: SharedString,
    pub pieces: Vec<PieceKey>,
}

/// How many times an object is there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Twins {
    /// With itself.
    pub count: usize,
    /// Those that are as in a mirror from it.
    pub mirrored: usize,
    /// They are those of the model that is shown. Before, they are what was said of the same part
    /// when its file was read the last time, for nothing to blink.
    pub are_known: bool,
}

/// Those of the model that is shown: which are chosen, folded or found.
#[derive(Default)]
pub struct Parts {
    tree: Arc<Tree>,
    /// The keys of the list are on the last one.
    chosen: Vec<usize>,
    /// Where a choice made with Shift starts from.
    from: Option<usize>,
    /// The piece under the last click in the view.
    clicked: Option<usize>,
    /// The key of the material that is chosen wherever it is: all its pieces are.
    material: Option<String>,
    folded: HashSet<usize>,
    /// What is looked for, and what is found, the best first. None when nothing is looked for.
    words: String,
    found: Option<Vec<usize>>,
    /// The objects of the model that are the same. None until they were compared.
    same: Option<Arc<Same>>,
    /// What was said of the part that was chosen when its file was read again.
    same_before: Option<(Target, Twins)>,
    /// The material that the look of what is chosen is narrowed to, by its key. What is chosen does
    /// not change for it.
    reach: Option<String>,
}

impl Parts {
    /// Those of a model that takes the place of the one before. When it is the same one, read again,
    /// what was chosen is found by its names.
    pub fn show(&mut self, tree: Arc<Tree>, is_same: bool) {
        let before = mem::take(self);
        self.tree = tree;
        if is_same {
            self.same_before = before.on().and_then(|on| {
                let target = before.tree.get(on)?.target.clone();
                Some((target, before.twins()?))
            });
            let places = self.tree.places();
            let now = |old: &usize| places.get(&before.tree.get(*old)?.target).copied();
            // An occurrence stays chosen, whatever its settings make of it. It comes first: what was its only
            // material has the same place once it has a row under it.
            let chosen_now = |old: &usize| {
                let is_piece = before.tree.piece_key(*old).is_some();
                let piece = || self.tree.piece_of(&before.tree.get(*old)?.target);
                is_piece.then(piece).flatten().or_else(|| now(old))
            };
            let mut seen = HashSet::new();
            let chosen = before.chosen.iter().filter_map(chosen_now);
            self.chosen = chosen.filter(|part| seen.insert(*part)).collect();
            self.from = before.from.as_ref().and_then(chosen_now);
            self.clicked = before.clicked.as_ref().and_then(now);
            self.folded = before.folded.iter().filter_map(now).collect();
            if !self.tree.sources.is_empty() {
                // One that was not there comes folded, as the others did.
                let known = before.tree.places();
                let tree = self.tree.clone();
                let new = tree.folded_at_first().iter().copied();
                let new = new.filter(|row| !known.contains_key(&tree.parts[*row].target));
                self.folded.extend(new);
            }
            if let Some(key) = before.material {
                self.take_material(key);
            }
            // It is gone with its material, if it is.
            self.reach = before.reach;
            self.search(&before.words);
        } else if self.is_many() || !self.tree.sources.is_empty() {
            self.folded = self.tree.folded_at_first().clone();
        }
    }

    pub fn tree(&self) -> &Arc<Tree> {
        &self.tree
    }

    /// Whether the list needs a search.
    pub fn is_many(&self) -> bool {
        self.tree.count() > MANY
    }

    pub fn chosen(&self) -> &[usize] {
        &self.chosen
    }

    /// The one the keys of the list are on.
    pub fn on(&self) -> Option<usize> {
        self.chosen.last().copied()
    }

    /// All that is outlined.
    pub fn pieces(&self) -> Vec<PieceKey> {
        let mut seen = HashSet::new();
        let pieces = self.chosen.iter().flat_map(|part| self.tree.pieces(*part));
        pieces.filter(|piece| seen.insert(*piece)).collect()
    }

    /// The rows of the list: what is found, or else what is not folded.
    pub fn rows(&self) -> Vec<usize> {
        if let Some(found) = &self.found {
            return found.clone();
        }
        let mut rows = Vec::new();
        let mut at = 0;
        while let Some(part) = self.tree.get(at) {
            rows.push(at);
            at = match self.folded.contains(&at) {
                true => part.end,
                false => at + 1,
            };
        }
        rows
    }

    /// None for a row that does not fold.
    pub fn unfolded(&self, part: usize) -> Option<bool> {
        let is_branch = self.tree.is_branch(part);
        is_branch.then(|| !self.folded.contains(&part))
    }

    pub fn fold(&mut self, part: usize, unfolds: bool) {
        match unfolds {
            true => self.folded.remove(&part),
            false => self.folded.insert(part),
        };
    }

    pub fn words(&self) -> &str {
        &self.words
    }

    /// How many are found. None when nothing is looked for.
    pub fn found(&self) -> Option<usize> {
        self.found.as_ref().map(Vec::len)
    }

    pub fn search(&mut self, words: &str) {
        self.words = words.to_owned();
        self.found = Query::new(words).map(|query| {
            let tree = &self.tree;
            // The whole model has no number there, and a part that has a label has two.
            let rows: Vec<usize> = (1..tree.parts.len()).chain(tree.labelled()).collect();
            let mut seen = HashSet::new();
            let found = tree.index().numbers(&query).into_iter();
            found
                .map(|number| rows[number])
                .filter(|row| seen.insert(*row))
                .collect()
        });
    }

    /// Chooses a row of the list.
    pub fn choose(&mut self, part: usize, how: How) {
        // The list may have been drawn for the model before.
        if self.tree.get(part).is_none() {
            return;
        }
        self.clicked = None;
        self.material = None;
        self.reach = None;
        match how {
            How::Alone => self.chosen = vec![part],
            How::Also => match self.chosen.iter().position(|one| *one == part) {
                Some(at) => {
                    self.chosen.remove(at);
                }
                None => self.chosen.push(part),
            },
            How::UpTo => {
                let rows = self.rows();
                let at = |part: usize| rows.iter().position(|row| *row == part);
                let Some(to) = at(part) else { return };
                let from = self.from.and_then(at).unwrap_or(to);
                self.chosen = rows[from.min(to)..=from.max(to)].to_vec();
                if to < from {
                    self.chosen.reverse();
                }
                self.from = rows.get(from).copied();
                return;
            }
        }
        self.from = self.on();
    }

    /// A click in the view, on a piece or beside the model. The first one takes the piece, the next
    /// one on it what contains it, up to the whole model.
    pub fn click(&mut self, piece: Option<PieceKey>, how: How) {
        let Some(part) = piece.and_then(|piece| self.tree.at(piece)) else {
            if how == How::Alone {
                self.clear();
            }
            return;
        };
        if how != How::Alone {
            self.choose(part, how);
            return self.reveal();
        }
        let wider = match self.chosen[..] {
            [one] if one == part => self.tree.holder(one),
            [one] if self.clicked == Some(part) && self.tree.is_in(part, one) => {
                self.tree.holder(one)
            }
            _ => None,
        };
        self.choose(wider.unwrap_or(part), How::Alone);
        self.clicked = Some(part);
        self.reveal();
    }

    /// What contains the one that is chosen.
    pub fn holder(&self) -> Option<usize> {
        match self.chosen[..] {
            [one] => self.tree.holder(one),
            _ => None,
        }
    }

    /// Chooses it. A click at the same place then goes on from there.
    pub fn widen(&mut self) {
        if let Some(holder) = self.holder() {
            let clicked = self.clicked;
            self.choose(holder, How::Alone);
            self.clicked = clicked;
            self.reveal();
        }
    }

    /// How many objects have the material of all that is chosen, when others do.
    fn everywhere(&self) -> Option<usize> {
        let pieces = self.pieces();
        let material = pieces.first()?.material;
        if pieces.iter().any(|piece| piece.material != material) {
            return None;
        }
        let count = self.tree.of_material(material).count();
        (count > pieces.len()).then_some(count)
    }

    /// Chooses the material of what is chosen, wherever it is.
    pub fn choose_material(&mut self) {
        if self.everywhere().is_none() {
            return;
        }
        // They all have it.
        let piece = self.pieces().first().copied();
        let row = piece.and_then(|piece| self.tree.get(self.tree.at(piece)?));
        if let Some(key) = row.and_then(Part::material).cloned() {
            self.take_material(key);
        }
    }

    /// Chooses the material that the look is narrowed to, wherever it is.
    pub fn choose_reached(&mut self) {
        if let Some(key) = self.reach().map(str::to_owned) {
            self.take_material(key);
        }
    }

    /// How many pieces of the model have the material the look is narrowed to.
    pub fn reached_everywhere(&self) -> usize {
        let Some(key) = self.reach() else { return 0 };
        let pieces = self.tree.pieces(0);
        pieces
            .filter(|piece| self.tree.key_of(piece.material) == key)
            .count()
    }

    /// Whether the objects have to be compared for what is chosen to be said.
    pub fn wants_same(&self) -> bool {
        self.same.is_none() && matches!(self.chosen[..], [one] if one > 0)
    }

    /// The objects of the model that is shown were compared.
    pub fn knows_same(&mut self, same: Arc<Same>) {
        self.same = Some(same);
        self.same_before = None;
    }

    /// The other rows that are the same as the one that is chosen, or have the same material on such
    /// an object, each with whether it is as in a mirror.
    fn others_same(&self) -> Vec<(usize, bool)> {
        let row = match self.chosen[..] {
            [one] if one > 0 && self.material.is_none() => self.tree.get(one),
            _ => None,
        };
        let row = row.filter(|row| !row.is_zone());
        let Some((row, same)) = row.zip(self.same.as_ref()) else {
            return Vec::new();
        };
        let Some(object) = row.object.or(row.piece.map(|piece| piece.part)) else {
            return Vec::new();
        };
        let others = same.others(object).map(|twin| (twin.part, twin.mirrored));
        let others: HashMap<usize, bool> = others.collect();
        if others.is_empty() {
            return Vec::new();
        }
        let as_this_one = |other: &Part| match (row.object, row.piece) {
            (None, Some(own)) => {
                let piece = other.piece.filter(|piece| piece.material == own.material);
                piece.map(|piece| piece.part)
            }
            _ => other.object,
        };
        let rows = self.tree.parts.iter().enumerate().skip(1);
        rows.filter_map(|(at, other)| Some((at, *others.get(&as_this_one(other)?)?)))
            .collect()
    }

    fn twins(&self) -> Option<Twins> {
        if self.same.is_none() {
            let row = self.tree.get(self.on()?)?;
            let is_alone = self.chosen.len() == 1;
            let before = self.same_before.as_ref().filter(|_| is_alone);
            return before
                .filter(|(target, _)| *target == row.target)
                .map(|(_, twins)| Twins {
                    are_known: false,
                    ..*twins
                });
        }
        let others = self.others_same();
        (!others.is_empty()).then(|| Twins {
            count: others.len() + 1,
            mirrored: others.iter().filter(|(_, mirrored)| *mirrored).count(),
            are_known: true,
        })
    }

    /// Chooses all that are the same as the one that is chosen.
    pub fn choose_same(&mut self) {
        let others = self.others_same();
        let Some(on) = self.on().filter(|_| !others.is_empty()) else {
            return;
        };
        self.choose_with(on, others.into_iter().map(|(at, _)| at).collect());
    }

    /// Chooses other rows with the one that is chosen: the keys of the list stay on it.
    fn choose_with(&mut self, on: usize, others: Vec<usize>) {
        self.reach = None;
        self.chosen = others;
        self.chosen.push(on);
        self.from = Some(on);
        self.clicked = None;
        self.unfold_chosen();
        self.reveal();
    }

    /// Where the row that is chosen came from, when it is an occurrence.
    pub fn source(&self) -> Option<&Source> {
        match self.chosen[..] {
            [one] if self.material.is_none() => self.tree.source_of(one),
            _ => None,
        }
    }

    /// What the row that is chosen was made with, when it is an occurrence.
    pub fn made_with(&self) -> Option<&Arc<MadeWith>> {
        match self.chosen[..] {
            [one] if self.material.is_none() => self.tree.made_with(one),
            _ => None,
        }
    }

    /// The nearest occurrence that all that is chosen is in.
    fn around(&self) -> Option<usize> {
        let mut each = self.chosen.iter().map(|row| self.tree.around(*row));
        let first = each.next()??;
        each.all(|row| row == Some(first)).then_some(first)
    }

    /// Chooses the nearest occurrence that all that is chosen is in.
    pub fn choose_around(&mut self) {
        let Some(row) = self.around() else { return };
        self.choose(row, How::Alone);
        self.reveal();
    }

    fn said_around(&self) -> Option<Around> {
        let row = self.around()?;
        let (part, source) = (self.tree.get(row)?, self.tree.source_of(row)?);
        Some(Around {
            name: part.label.as_ref().unwrap_or(&part.name).clone(),
            source: source.short.clone(),
            made_by: source.name.clone(),
        })
    }

    /// What the occurrences that are chosen were made with. None unless each row is one, all of the
    /// same script, which has settings, or there is only one, whose model may have variants. Each way
    /// they were asked for is read once: its occurrences were made with the same values.
    fn placed(&self) -> Option<Arc<Placed>> {
        if self.material.is_some() {
            return None;
        }
        let (mut seen, mut ranks) = (HashSet::new(), Vec::new());
        for row in &self.chosen {
            let rank = self.tree.parts.get(*row)?.source?;
            if seen.insert(rank) {
                ranks.push(rank);
            }
        }
        let made = ranks.iter().map(|rank| {
            let asked = self.tree.asked.get(*rank)?;
            Some((self.tree.sources.get(asked.source)?, &*asked.made_with))
        });
        let made: Vec<(&Source, &MadeWith)> = made.collect::<Option<_>>()?;
        let &(first, first_with) = made.first()?;
        let settings = &first_with.settings;
        let is_one_script = |(source, with): &(&Source, &MadeWith)| {
            !source.is_file
                && source.script == first.script
                && source.line == first.line
                && (Arc::ptr_eq(&with.settings, settings) || with.settings == *settings)
                && with.values.len() == settings.len()
        };
        let is_alone = self.chosen.len() == 1;
        let model = (is_alone && first.line.is_none()).then(|| first.script.clone());
        let is_plain = first.is_file || settings.is_empty();
        let is_of_one = first.is_file || made.iter().all(is_one_script);
        if (is_plain && model.is_none()) || !is_of_one {
            return None;
        }
        let values = (0..settings.len()).map(|at| {
            let mut each = made.iter().map(|(_, with)| &with.values[at]);
            let one = each.next()?;
            let mut value = PlacedValue {
                low: one.value.clone(),
                high: one.value.clone(),
                is_alike: true,
                is_read: one.is_read,
                from: Some(one.from),
            };
            for other in each {
                value.is_alike &= other.value == one.value;
                value.is_read |= other.is_read;
                if value.from != Some(other.from) {
                    value.from = None;
                }
                if let (Given::Number(low), Given::Number(high), Given::Number(it)) =
                    (&value.low, &value.high, &other.value)
                {
                    let (low, high) = (low.min(*it), high.max(*it));
                    value.low = Given::Number(low);
                    value.high = Given::Number(high);
                }
            }
            Some(value)
        });
        let values = values.collect::<Option<Vec<_>>>()?;
        // The line that placed it is in the script of the occurrence around, or in that of the model.
        let around = self.tree.around(self.chosen[0]);
        let by = around.and_then(|row| self.tree.source_of(row));
        let by = by.or(self.tree.sources.first())?;
        let piece = match self.chosen[..] {
            [one] => self.tree.piece_key(one).zip(self.tree.made_with(one)),
            _ => None,
        };
        Some(Arc::new(Placed {
            settings: settings.clone(),
            values,
            source: first.short.clone(),
            by: by.short.clone(),
            variant: first.variant.clone(),
            count: self.chosen.len(),
            piece: piece.map(|(key, with)| (key.to_owned().into(), with.clone())),
            model,
        }))
    }

    /// Chooses all the occurrences of the source of the one that is chosen.
    pub fn choose_source(&mut self) {
        let Some((on, source)) = self.on().zip(self.source()) else {
            return;
        };
        let others = source.rows.iter().copied().filter(|row| *row != on);
        let others = others.collect();
        self.choose_with(on, others);
    }

    fn take_material(&mut self, key: String) {
        let rows = self.tree.parts.iter().enumerate();
        let rows = rows.filter(|(_, part)| part.material() == Some(&key));
        let mut rows: Vec<usize> = rows.map(|(at, _)| at).collect();
        if rows.is_empty() {
            return;
        }
        // The keys of the list stay where they are.
        if let Some(at) = rows.iter().position(|row| Some(*row) == self.on()) {
            let on = rows.remove(at);
            rows.push(on);
        }
        self.chosen = rows;
        self.from = self.on();
        self.clicked = None;
        self.material = Some(key);
        self.reach = None;
    }

    /// Chooses what these pieces are, and unfolds what holds them: the row that is just them, else
    /// their material when they are all of it, else each of them.
    pub fn choose_pieces(&mut self, pieces: &[PieceKey]) {
        let wanted: HashSet<PieceKey> = pieces.iter().copied().collect();
        let is_it = |found: Vec<PieceKey>| {
            let found: HashSet<PieceKey> = found.into_iter().collect();
            found == wanted
        };
        let mut rows = 0..self.tree.parts.len();
        let row = rows.find(|part| is_it(self.tree.pieces(*part).collect()));
        if let Some(row) = row {
            self.choose(row, How::Alone);
        } else {
            let material = pieces.first().and_then(|piece| {
                let is_all = is_it(self.tree.of_material(piece.material).collect());
                let row = self.tree.get(self.tree.at(*piece)?)?;
                is_all.then(|| row.material().cloned())?
            });
            match material {
                Some(key) => self.take_material(key),
                None => {
                    let rows = pieces.iter().filter_map(|piece| self.tree.at(*piece));
                    self.chosen = rows.collect();
                    self.from = self.on();
                    self.clicked = None;
                    self.material = None;
                    self.reach = None;
                }
            }
        }
        self.unfold_chosen();
        self.reveal();
    }

    /// Chooses all of these rows, and the keys of the list are on the first of them.
    pub fn choose_all(&mut self, rows: &[usize]) {
        // They may have been found in the model before.
        let there = rows.iter().rev().copied();
        let there: Vec<usize> = there.filter(|row| self.tree.get(*row).is_some()).collect();
        if there.is_empty() {
            return;
        }
        self.chosen = there;
        self.from = self.on();
        self.clicked = None;
        self.material = None;
        self.reach = None;
        self.unfold_chosen();
        self.reveal();
    }

    /// The rows of all that is chosen are in the list.
    fn unfold_chosen(&mut self) {
        for part in &self.chosen {
            for up in self.tree.above(*part) {
                self.folded.remove(&up);
            }
        }
    }

    /// What a change of what is chosen is said of. What is inside another one is not there.
    pub fn targets(&self) -> Vec<Target> {
        if let Some(key) = &self.material {
            return vec![Target::Material(key.clone())];
        }
        let mut rows = self.chosen.clone();
        rows.sort_unstable();
        let mut end = 0;
        let mut targets = Vec::new();
        for (at, part) in rows
            .iter()
            .filter_map(|at| Some((*at, self.tree.get(*at)?)))
        {
            if at >= end {
                end = part.end;
                targets.push(part.target.clone());
            }
        }
        targets
    }

    pub fn clear(&mut self) {
        self.chosen.clear();
        self.from = None;
        self.clicked = None;
        self.material = None;
        self.reach = None;
    }

    /// The rows that the look is of: what is chosen, or the whole model when nothing is.
    fn looked_rows(&self) -> &[usize] {
        match self.chosen.is_empty() {
            true => &[0],
            false => &self.chosen,
        }
    }

    /// Whether the look is of the whole model.
    pub fn looks_whole(&self) -> bool {
        self.chosen.is_empty() || self.chosen.contains(&0)
    }

    /// The materials of what the look is of, in the order of their first piece.
    pub fn worn(&self) -> Vec<Material> {
        let mut seen = HashSet::new();
        let rows = self.looked_rows().iter();
        let pieces = rows.flat_map(|row| self.tree.pieces(*row));
        let mut worn: Vec<Material> = Vec::new();
        // A model has many pieces and few materials: each is found by its key.
        let mut at: HashMap<&str, usize> = HashMap::new();
        for piece in pieces.filter(|piece| seen.insert(*piece)) {
            let key = self.tree.key_of(piece.material);
            match at.get(key) {
                Some(it) => worn[*it].pieces.push(piece),
                None => {
                    at.insert(key, worn.len());
                    worn.push(Material {
                        key: key.to_owned(),
                        name: named(&self.tree.materials, piece.material),
                        pieces: vec![piece],
                    });
                }
            }
        }
        worn
    }

    /// The key of the material that the look is narrowed to, while what it is of has it.
    pub fn reach(&self) -> Option<&str> {
        let key = self.reach.as_deref()?;
        let rows = self.looked_rows().iter();
        let mut pieces = rows.flat_map(|row| self.tree.pieces(*row));
        pieces
            .any(|piece| self.tree.key_of(piece.material) == key)
            .then_some(key)
    }

    /// Narrows the look to a material, or gives it all of them again. Nothing else is chosen.
    pub fn narrow(&mut self, key: Option<String>) {
        self.reach = key;
    }

    /// The pieces that the look changes: those of what is chosen, or of the whole model, that have
    /// the material it is narrowed to.
    pub fn looked(&self) -> Vec<PieceKey> {
        let reach = self.reach();
        let mut seen = HashSet::new();
        let rows = self.looked_rows().iter();
        let pieces = rows.flat_map(|row| self.tree.pieces(*row));
        let pieces = pieces.filter(|piece| seen.insert(*piece));
        let is_reached =
            |piece: &PieceKey| reach.is_none_or(|key| self.tree.key_of(piece.material) == key);
        pieces.filter(is_reached).collect()
    }

    /// What a change of the look is said of. Narrowed on the whole model, it is the material wherever
    /// it is; on some parts, that material on each of them.
    pub fn look_targets(&self) -> Vec<Target> {
        let Some(key) = self.reach() else {
            return match self.chosen.is_empty() {
                true => vec![Target::Model],
                false => self.targets(),
            };
        };
        if self.looks_whole() {
            return vec![Target::Material(key.to_owned())];
        }
        // The row of each piece, among those of what is chosen.
        let mut rows: HashMap<PieceKey, usize> = HashMap::new();
        for row in &self.chosen {
            let end = self.tree.parts.get(*row).map_or(*row, |it| it.end);
            let held = self.tree.parts.iter().enumerate().take(end).skip(*row);
            for (at, part) in held {
                for piece in part.own() {
                    rows.entry(piece).or_insert(at);
                }
            }
        }
        let mut targets = Vec::new();
        for piece in self.looked() {
            let target = rows.get(&piece).map(|row| &self.tree.parts[*row].target);
            if let Some(target) = target.filter(|it| !targets.contains(*it)) {
                targets.push(target.clone());
            }
        }
        targets
    }

    /// The row of the last one chosen is in the list.
    pub fn reveal(&mut self) {
        let Some(on) = self.on() else { return };
        if self.found.as_ref().is_some_and(|it| !it.contains(&on)) {
            self.search("");
        }
        for up in self.tree.above(on) {
            self.folded.remove(&up);
        }
    }

    /// What is said of the whole model while nothing is chosen: the panel is of it.
    pub fn whole(&self) -> Said {
        let name = self.tree.get(0).map(|it| it.name.clone());
        Said {
            name: WHOLE.into(),
            of: Some(name.unwrap_or_default()),
            what: self.tree.counted(&[0]).into(),
            ..Said::default()
        }
    }

    /// None when nothing is chosen.
    pub fn said(&self) -> Option<Said> {
        let on = self.on()?;
        let part = self.tree.get(on)?;
        let objects = |count: usize| match count {
            1 => "1 object".to_owned(),
            many => format!("{} objects", grouped(many as u64)),
        };
        let name_of = |material| named(&self.tree.materials, material);
        let everywhere = self.everywhere();
        if self.material.is_some() {
            return Some(Said {
                name: name_of(part.piece?.material),
                what: objects(self.chosen.len()).into(),
                around: self.said_around(),
                ..Said::default()
            });
        }
        if self.chosen.len() > 1 {
            return Some(Said {
                name: format!("{} chosen", grouped(self.chosen.len() as u64)).into(),
                what: self.tree.counted(&self.chosen).into(),
                everywhere,
                around: self.said_around(),
                placed: self.placed(),
                ..Said::default()
            });
        }
        let above = self.tree.above(on).filter(|up| *up > 0).take(HOLDERS);
        let mut above: Vec<&str> = above
            .filter_map(|up| self.tree.get(up))
            .map(|up| up.name.as_ref())
            .collect();
        above.reverse();
        let key = part.label.is_some().then(|| part.name.clone());
        if key.is_some() {
            above.push(&part.name);
        }
        let what = match part.piece {
            Some(PieceKey { material, .. }) if part.is_zone() => name_of(material).to_string(),
            Some(PieceKey { material, .. }) => {
                match everywhere {
                    // Said apart.
                    Some(_) => name_of(material).to_string(),
                    None => format!("{} · 1 object", name_of(material)),
                }
            }
            None => self.tree.counted(&[on]),
        };
        let holder = self.holder().and_then(|up| match up {
            0 => Some(WHOLE.into()),
            up => self.tree.get(up).map(Part::read_shortly),
        });
        let has_settings = self.made_with().is_some_and(|it| !it.settings.is_empty());
        let (name, of) = match on {
            0 => (WHOLE.into(), Some(part.name.clone())),
            _ => (part.label.as_ref().unwrap_or(&part.name).clone(), None),
        };
        Some(Said {
            name,
            key,
            of,
            place: (!above.is_empty()).then(|| above.join(" / ").into()),
            what: what.into(),
            holder,
            everywhere,
            same: self.twins(),
            occurrence: self.source().map(|source| Occurrence {
                name: source.name.clone(),
                count: source.rows.len(),
                is_line: source.line.is_some(),
                can_be_placed: source.line.is_none()
                    && !source.is_file
                    && (has_settings || source.variant.is_some()),
            }),
            around: self.said_around(),
            placed: self.placed(),
        })
    }
}

#[cfg(test)]
mod tests;
