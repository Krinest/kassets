//! What there is to know about a model, as it is said to a person: a line for each thing, with its
//! words, the parts it is about and what can be done of it. The words are those of `ka validate`. Plain
//! values, which know nothing of a window: whoever lists findings takes them from here.

use std::collections::{HashMap, HashSet};

use gpui_kit::SharedString;
use kassets_core::changes::Target;
use kassets_core::facts::{Facts, MaterialFacts};
use kassets_core::limits::{Kind, Over};
use kassets_core::report::in_two;
use kassets_core::{Finding, FindingKind};
use kassets_render::PieceKey;

use super::parts::{Tree, WHOLE};
use super::said::{headed, sentence};
use crate::inspect::counted;
use crate::output::shown;

/// All that was found in one model. It is made once for each reading, away from the window.
#[derive(Default)]
pub struct Known {
    things: Vec<Thing>,
    /// Those that a texture given to a part may put right.
    mendable: Vec<Spot>,
}

/// The place of a finding: that of its thing, then its own among those.
pub type Spot = (usize, usize);

/// One thing, true of one part or of several.
struct Thing {
    key: SharedString,
    kind: FindingKind,
    /// The one that each of them goes over.
    limit: Option<LimitOf>,
    ones: Vec<One>,
}

/// One finding.
struct One {
    /// What tells it from the others, whatever is found beside it.
    key: SharedString,
    /// Its part, its material or its texture, under the line of them all.
    name: SharedString,
    words: Words,
    /// The rows of the parts it is about.
    rows: Vec<usize>,
    lacks: Lacks,
}

/// Whether a texture is missing, and what puts it right.
enum Lacks {
    Nothing,
    /// A texture that is given to all of these.
    TextureOf(Vec<PieceKey>),
    /// It is also read for what no texture replaces.
    More,
}

/// What a line says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Words {
    pub title: SharedString,
    /// Why, what can be done, or where.
    pub more: SharedString,
    /// All of it, for who chose it.
    pub whole: SharedString,
    /// It is an error, not a warning.
    pub is_error: bool,
    /// Another texture may be chosen for its parts.
    pub wants_texture: bool,
    /// The limit that the model goes over.
    pub limit: Option<LimitOf>,
}

/// A limit, and the category it is for. None for the whole project.
#[derive(Clone, Debug, PartialEq)]
pub struct LimitOf {
    pub kind: Kind,
    pub category: Option<SharedString>,
}

impl LimitOf {
    fn of(over: &Over) -> Option<Self> {
        let category = over.category.clone();
        Some(Self {
            kind: Kind::named(over.name)?,
            category: category.map(SharedString::from),
        })
    }

    fn whose(&self) -> String {
        match &self.category {
            Some(category) => format!("Limit of {}.", shown(category)),
            None => "Limit of the project.".to_owned(),
        }
    }
}

/// A line of the list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Line {
    One(Spot),
    /// So many findings of one thing. It opens on them.
    Several(usize, usize),
    /// One of them, under it.
    Each(Spot),
}

/// What the findings of a model are about, by the names they give.
struct Places<'a> {
    facts: &'a Facts,
    tree: &'a Tree,
    targets: &'a HashMap<Target, usize>,
    materials: HashMap<&'a str, usize>,
    by_material: HashMap<usize, Vec<usize>>,
    by_texture: HashMap<usize, Vec<usize>>,
}

impl<'a> Places<'a> {
    fn new(facts: &'a Facts, tree: &'a Tree) -> Self {
        let keys = facts.materials.iter().enumerate();
        let mut by_texture: HashMap<usize, Vec<usize>> = HashMap::new();
        for (at, material) in facts.materials.iter().enumerate() {
            let (replaced, kept) = textures(material);
            for texture in replaced.into_iter().chain(kept).flatten() {
                let materials = by_texture.entry(texture).or_default();
                if materials.last() != Some(&at) {
                    materials.push(at);
                }
            }
        }
        Self {
            facts,
            tree,
            targets: tree.places(),
            materials: keys.map(|(at, it)| (it.key.as_str(), at)).collect(),
            by_material: tree.by_material(),
            by_texture,
        }
    }

    fn of_material(&self, material: usize) -> &[usize] {
        self.by_material.get(&material).map_or(&[], Vec::as_slice)
    }

    fn rows(&self, finding: &Finding) -> Vec<usize> {
        if let Some(texture) = finding.texture {
            let materials = self.by_texture.get(&texture).into_iter().flatten();
            return materials
                .flat_map(|it| self.of_material(*it))
                .copied()
                .collect();
        }
        let target = match (&finding.object, &finding.material) {
            (Some(object), Some(material)) => Target::MaterialOf {
                object: object.clone(),
                material: material.clone(),
            },
            (Some(object), None) => Target::Object(object.clone()),
            (None, Some(material)) => {
                let material = self.materials.get(material.as_str());
                return material.map_or(Vec::new(), |it| self.of_material(*it).to_vec());
            }
            (None, None) => return Vec::new(),
        };
        self.targets.get(&target).copied().into_iter().collect()
    }

    fn lacks(&self, finding: &Finding, rows: &[usize]) -> Lacks {
        let Some(texture) = finding.texture else {
            return Lacks::Nothing;
        };
        let materials = self.by_texture.get(&texture).into_iter().flatten();
        let mut kept = materials.flat_map(|it| textures(&self.facts.materials[*it]).1);
        if rows.is_empty() || kept.any(|it| it == Some(texture)) {
            return Lacks::More;
        }
        let pieces = rows.iter().filter_map(|row| self.tree.get(*row)?.piece);
        Lacks::TextureOf(pieces.collect())
    }

    /// How it is called under the line of several.
    fn name(&self, finding: &Finding, rows: &[usize]) -> Option<SharedString> {
        if let Some(texture) = finding.texture.and_then(|at| self.facts.textures.get(at)) {
            let named = texture.named.as_ref().unwrap_or(&texture.name);
            return (!named.is_empty()).then(|| shown(named).into());
        }
        if finding.object.is_some() {
            return rows.first().and_then(|row| self.tree.title(*row));
        }
        let key = finding.material.as_deref()?;
        let name = &self.facts.materials[*self.materials.get(key)?].name;
        let name = if name.is_empty() { key } else { name };
        Some(shown(name).into())
    }
}

/// The textures of a material: those that one given to a part replaces, then those that stay.
fn textures(material: &MaterialFacts) -> ([Option<usize>; 5], [Option<usize>; 2]) {
    let its = &material.textures;
    let replaced = [
        its.base_color,
        its.metallic,
        its.roughness,
        its.normal,
        its.occlusion,
    ];
    (replaced, [its.opacity, its.emissive])
}

impl One {
    fn of(finding: &Finding, places: &Places) -> Self {
        let rows = places.rows(finding);
        let lacks = places.lacks(finding, &rows);
        let name = places.name(finding, &rows);
        // A sentence that quotes a name says what it is about already.
        let is_named = finding.what.contains('"');
        let limit = finding.limit.as_deref().and_then(LimitOf::of);
        let place = (!finding.place.is_empty()).then(|| shown(&finding.place).into());
        let place = name.clone().or(place);
        let place = place.filter(|_| !is_named && limit.is_none());
        let (title, more) = in_two(&finding.what);
        let title = headed(title);
        let more = match &limit {
            Some(limit) => Some(limit.whose()),
            None => more.map(sentence),
        };
        let whole = sentence(&counted(finding));
        let whole = match &place {
            Some(place) => format!("{place}: {whole}"),
            None => whole,
        };
        // One sentence for several parts, or one of a part whose words change with it.
        let about = match finding.kind {
            FindingKind::InsideOut | FindingKind::SameName => finding.object.as_ref(),
            FindingKind::NoUvs => finding.material.as_ref(),
            _ => None,
        };
        let about = about.unwrap_or(&finding.what);
        let key = match &finding.limit {
            // The same one while the numbers change. That of the pictures is for each part and material,
            // and that of the names for the file and for its parts.
            Some(over) if limit.as_ref().is_some_and(|it| it.kind.is_of_pictures()) => {
                let of = [&finding.object, &finding.material].map(|it| it.as_deref());
                let [part, material] = of.map(Option::unwrap_or_default);
                format!("{}/{part}/{material}", over.name)
            }
            // Several pieces of one part may touch nothing, each as far as it is, whatever the limit.
            Some(over) if over.name == Kind::Apart.name() => {
                let part = finding.object.as_deref().unwrap_or_default();
                format!("{}/{part}/{}", over.name, over.has)
            }
            Some(over) if finding.object.is_some() => format!("{}/parts", over.name),
            Some(over) => over.name.to_owned(),
            None => about.clone(),
        };
        Self {
            key: format!("{:?}/{key}", finding.kind).into(),
            name: name.unwrap_or_else(|| title.clone().into()),
            words: Words {
                title: title.into(),
                more: match (place, more) {
                    (Some(place), Some(more)) => format!("{place} · {more}").into(),
                    (Some(place), None) => place,
                    (None, Some(more)) => more.into(),
                    (None, None) => WHOLE.into(),
                },
                whole: whole.into(),
                is_error: finding.kind.is_error(),
                wants_texture: matches!(lacks, Lacks::TextureOf(_)),
                limit,
            },
            rows,
            lacks,
        }
    }
}

impl Known {
    /// `drawn` is what could not be shown as the model says, then the limits that it goes over.
    pub fn of(facts: &Facts, drawn: &[Finding], tree: &Tree) -> Self {
        let places = Places::new(facts, tree);
        let mut things: Vec<Thing> = Vec::new();
        let mut shared: HashMap<SharedString, usize> = HashMap::new();
        let mut seen = HashSet::new();
        for finding in facts.findings.iter().chain(drawn) {
            let kind = finding.kind;
            let one = One::of(finding, &places);
            // Said by the reader, then by who draws.
            if !seen.insert(one.key.clone()) {
                continue;
            }
            let limit = one.words.limit.clone();
            let of_limit = limit.as_ref().filter(|it| it.kind.of_several(2).is_some());
            let key: SharedString = match of_limit {
                Some(limit) => format!("{kind:?}/{}", limit.kind.name()).into(),
                None if kind.of_several(2).is_some() => format!("{kind:?}").into(),
                None => {
                    let (key, ones) = (one.key.clone(), vec![one]);
                    things.push(Thing {
                        key,
                        kind,
                        limit,
                        ones,
                    });
                    continue;
                }
            };
            if let Some(at) = shared.get(&key) {
                things[*at].ones.push(one);
                continue;
            }
            shared.insert(key.clone(), things.len());
            let ones = vec![one];
            things.push(Thing {
                key,
                kind,
                limit,
                ones,
            });
        }
        things.sort_by_key(|thing| !thing.kind.is_error());
        let all = things.iter().enumerate();
        let all = all.flat_map(|(at, thing)| {
            let ones = thing.ones.iter().enumerate();
            let ones = ones.filter(|(_, one)| matches!(one.lacks, Lacks::TextureOf(_)));
            ones.map(move |(one, _)| (at, one))
        });
        let mendable = all.collect();
        Self { things, mendable }
    }

    /// Those that are put right by the textures given to the pieces.
    pub fn mended(&self, is_given: impl Fn(PieceKey) -> bool) -> HashSet<Spot> {
        let mended = self.mendable.iter().filter(|(thing, one)| {
            match &self.things[*thing].ones[*one].lacks {
                Lacks::TextureOf(pieces) => pieces.iter().all(|piece| is_given(*piece)),
                Lacks::Nothing | Lacks::More => false,
            }
        });
        mended.copied().collect()
    }

    /// How many findings there are but for those.
    pub fn count(&self, mended: &HashSet<Spot>) -> usize {
        let all = self.things.iter().map(|thing| thing.ones.len());
        all.sum::<usize>() - mended.len()
    }

    /// The findings of a thing but for those.
    fn left<'a>(&'a self, thing: usize, mended: &'a HashSet<Spot>) -> impl Iterator<Item = Spot> {
        let ones = 0..self.things[thing].ones.len();
        ones.map(move |one| (thing, one))
            .filter(|spot| !mended.contains(spot))
    }

    /// The lines of the list, with those of the things that are open.
    pub fn lines(&self, mended: &HashSet<Spot>, open: &HashSet<SharedString>) -> Vec<Line> {
        let mut lines = Vec::new();
        for (at, thing) in self.things.iter().enumerate() {
            let left: Vec<Spot> = self.left(at, mended).collect();
            match left[..] {
                [] => {}
                [one] => lines.push(Line::One(one)),
                _ => {
                    lines.push(Line::Several(at, left.len()));
                    if open.contains(&thing.key) {
                        lines.extend(left.iter().copied().map(Line::Each));
                    }
                }
            }
        }
        lines
    }

    fn one(&self, (thing, one): Spot) -> &One {
        &self.things[thing].ones[one]
    }

    /// What tells a line from the others. That of a thing stays when only one is left of it.
    pub fn key(&self, line: Line) -> &SharedString {
        match line {
            Line::One((thing, _)) | Line::Several(thing, _) => &self.things[thing].key,
            Line::Each(spot) => &self.one(spot).key,
        }
    }

    pub fn words(&self, line: Line) -> Words {
        match line {
            Line::One(spot) => self.one(spot).words.clone(),
            Line::Each(spot) => {
                let one = self.one(spot);
                Words {
                    title: one.name.clone(),
                    more: one.words.title.clone(),
                    ..one.words.clone()
                }
            }
            Line::Several(at, count) => {
                let thing = &self.things[at];
                let limit = thing.limit.as_ref();
                let of_limit = limit.and_then(|limit| limit.kind.of_several(count));
                let what = of_limit.or_else(|| thing.kind.of_several(count));
                let what = what.unwrap_or_default();
                let (title, more) = in_two(&what);
                let more = match limit {
                    Some(limit) => limit.whose(),
                    None => more.map(sentence).unwrap_or_default(),
                };
                Words {
                    title: headed(title).into(),
                    more: more.into(),
                    whole: sentence(&what).into(),
                    is_error: thing.kind.is_error(),
                    wants_texture: thing.ones.iter().any(|one| one.words.wants_texture),
                    limit: limit.cloned(),
                }
            }
        }
    }

    /// The rows of the parts that a line is about, each once.
    pub fn rows(&self, line: Line, mended: &HashSet<Spot>) -> Vec<usize> {
        let (thing, spots) = match line {
            Line::One(spot) | Line::Each(spot) => return self.one(spot).rows.clone(),
            Line::Several(thing, _) => (thing, self.left(thing, mended)),
        };
        let mut seen = HashSet::new();
        let ones = &self.things[thing].ones;
        let rows = spots.flat_map(|(_, one)| ones[one].rows.iter().copied());
        rows.filter(|row| seen.insert(*row)).collect()
    }

    /// The rows of all that is left, and whether each has an error.
    pub fn signs(&self, mended: &HashSet<Spot>) -> HashMap<usize, bool> {
        let mut signs = HashMap::new();
        for (at, thing) in self.things.iter().enumerate() {
            let is_error = thing.kind.is_error();
            for row in self.left(at, mended).flat_map(|spot| &self.one(spot).rows) {
                *signs.entry(*row).or_insert(false) |= is_error;
            }
        }
        signs
    }
}

#[cfg(test)]
mod tests;
