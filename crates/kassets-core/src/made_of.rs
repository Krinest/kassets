//! What the parts of a script came from, as it is noted while they are made. What is said of it is in
//! [`Facts`](crate::facts::Facts), and `docs/assemblies.md` says it for whoever reads it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::DMat3;
use serde::Serialize;

use crate::Model;
use crate::changes::Given;
use crate::declared::{Setting, SettingKind};
use crate::matters::{Breakable, Matter, NotBroken};
use crate::model::key;
use crate::solids::{Detail, Place, Rope, grouped};

/// A model of a script, with the settings that it was given.
#[derive(Clone, Debug)]
pub struct Source {
    /// The real path of its script.
    pub script: Arc<Path>,
    /// Where it is made in that script. None for the model that the script gives back.
    pub line: Option<u32>,
    /// Those that were given, in the order of the script.
    pub settings: Vec<(String, Given)>,
    /// The variant it was given, by the name of its file without `.toml`. Its settings are not among
    /// those above.
    pub variant: Option<String>,
    /// The real path of the file it is, for one that `ka.file` gives. `script` and `line`
    /// are then where it is asked for.
    pub file: Option<Arc<Path>>,
    /// The identity that its script wrote with `id`, when it wrote one. For a model that stays in its
    /// script and wrote none, that of the model that the script gives back.
    pub id: Option<Arc<str>>,
    /// The name of the part that it gives, for a model that stays in its script and wrote no `id`: nothing
    /// else tells it from the others there, but a line, which any edit moves.
    pub part: Option<Arc<str>>,
    /// The one it was made with, whether it was given or is that of what places it. A file has none:
    /// `Fine`.
    pub detail: Detail,
    /// How many movements its model declares: a model that places it does not write them.
    pub motions: usize,
    /// Every setting of its script, with the value it was made with. Empty for a file. The parts
    /// are cloned with their source: it is shared.
    pub made_with: Arc<MadeWith>,
}

/// What a key writes in another way in a path: `~` and `#` come after it.
const IN_A_PATH: &[char] = &['%', '#', '~'];

/// The same in a word, between `,` and `=`.
const IN_A_WORD: &[char] = &['%', '#', '~', ',', '='];

impl Source {
    /// What tells the model with its settings from any other in the project, and stays from a run or a
    /// machine to another: `parts/slab~red#long=6,wide=4`. It says what is not as its script writes it, so
    /// that it stays when the script says another value. Two models that stay in one script, whose parts
    /// have one name, may have the same: they are still two. `root` is that of the project.
    pub fn key(&self, root: &Path) -> String {
        let mut key = encoded(&self.identity(root), IN_A_PATH);
        if let Some(part) = &self.part {
            key.push_str(&format!(":{}", encoded(part, IN_A_WORD)));
        }
        if let Some(variant) = &self.variant {
            key.push_str(&format!("~{}", encoded(variant, IN_A_WORD)));
        }
        let differing = self.made_with.differing().map(|(setting, value)| {
            let value = encoded(&setting.kind.on_grid(value), IN_A_WORD);
            (setting.name.as_str(), value)
        });
        // No setting has its name.
        let light = (self.detail == Detail::Light).then(|| ("detail", "light".to_owned()));
        let mut differing: Vec<(&str, String)> = differing.chain(light).collect();
        differing.sort();
        for (at, (name, value)) in differing.into_iter().enumerate() {
            let before = if at == 0 { '#' } else { ',' };
            key.push_str(&format!("{before}{name}={value}"));
        }
        key
    }

    /// The same for whoever reads, with units: `slab 6.00 x 4.00 m, seed 3`. It identifies nothing.
    pub fn label(&self, root: &Path) -> String {
        let identity = self.identity(root);
        let last = identity.rsplit('/').next().unwrap_or_default();
        let mut label = self.part.as_deref().unwrap_or(last).to_owned();
        let (mut lengths, mut others) = (Vec::new(), Vec::new());
        for (setting, value) in self.made_with.differing() {
            let (name, text) = (&setting.name, setting.kind.on_grid(value));
            match (&setting.kind, value) {
                (SettingKind::Length { .. }, _) => lengths.push(with_two_decimals(text)),
                (SettingKind::Angle { .. }, _) => others.push(format!("{name} {text}°")),
                (_, Given::Switch(true)) => others.push(format!("with {name}")),
                (_, Given::Switch(false)) => others.push(format!("without {name}")),
                _ => others.push(format!("{name} {text}")),
            }
        }
        if !lengths.is_empty() {
            label.push_str(&format!(" {} m", lengths.join(" x ")));
        }
        others.extend(self.variant.clone());
        if self.detail == Detail::Light {
            others.push("light".to_owned());
        }
        for other in others {
            label.push_str(&format!(", {other}"));
        }
        label
    }

    /// That of its model, or of its script when it stays there without one.
    fn identity(&self, root: &Path) -> String {
        match (&self.file, &self.id) {
            // Two files of one name are told by their extensions.
            (Some(file), _) => path_from(root, file),
            (None, Some(id)) => id.to_string(),
            (None, None) => own_identity(root, &self.script),
        }
    }
}

/// A text whose letters that `meant` has a use for, and those that no line shows, are written as `%2C`.
fn encoded(text: &str, meant: &[char]) -> String {
    let mut written = String::with_capacity(text.len());
    for letter in text.chars() {
        if letter.is_control() || meant.contains(&letter) {
            for byte in letter.encode_utf8(&mut [0; 4]).bytes() {
                written.push_str(&format!("%{byte:02X}"));
            }
        } else {
            written.push(letter);
        }
    }
    written
}

/// The path of a file as a key writes it.
pub(crate) fn encoded_path(path: &str) -> String {
    encoded(path, IN_A_PATH)
}

/// A length as it is read: more decimals only when two do not say it.
fn with_two_decimals(length: String) -> String {
    match length.split_once('.').map_or(0, |(_, after)| after.len()) {
        0 => format!("{length}.00"),
        1 => format!("{length}0"),
        _ => length,
    }
}

/// The settings that a script declares, with the values one model of it was made with: those of its
/// first occurrence, whose source says the same.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MadeWith {
    /// In the order and the groups of the script. The models of one script share them.
    pub settings: Arc<[Setting]>,
    /// Those of each setting, in the same order.
    pub values: Vec<MadeValue>,
}

/// The value of a setting for one model.
#[derive(Clone, Debug, PartialEq)]
pub struct MadeValue {
    pub value: Given,
    /// Whether its script asked for it: one that was not read changed nothing.
    pub is_read: bool,
    pub from: ValueFrom,
    /// What its variant says of it, when another value was given over that.
    pub over: Option<Given>,
}

impl MadeWith {
    /// The settings that make a model another one than its script, or than its variant alone, with their
    /// values, in the order of the script: those that were read, and that are not on the same step of the
    /// grid. Whether they were given does not matter.
    pub fn differing(&self) -> impl Iterator<Item = (&Setting, &Given)> {
        let all = self.settings.iter().zip(&self.values);
        let differing = all.filter(|(setting, made)| {
            let alone = match made.from {
                ValueFrom::Given => made.over.as_ref().unwrap_or(&setting.written),
                ValueFrom::Variant | ValueFrom::Script => return false,
            };
            made.is_read && setting.kind.on_grid(&made.value) != setting.kind.on_grid(alone)
        });
        differing.map(|(setting, made)| (setting, &made.value))
    }
}

/// Where the value of a setting comes from. That it was computed from a setting of the model that placed
/// it is not known: the line that placed it says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueFrom {
    /// Written between the braces of `:make`, or given to the script that was run. It comes over the
    /// variant.
    Given,
    /// From the variant that was given.
    Variant,
    /// As its script writes it.
    Script,
}

/// The sources of the parts of a model. Nothing for a file.
#[derive(Clone, Debug, Default)]
pub struct MadeOf {
    /// Each once.
    pub sources: Vec<Source>,
    /// For each part of the model, the ranks of those that gave it: the last one first, then those
    /// whose part it gave back as it was. None for a part that is no occurrence.
    pub parts: Vec<Option<Arc<[usize]>>>,
    /// For each part of the model, the text to read beside its name.
    pub labels: Vec<Option<Arc<str>>>,
    /// For each part of the model, whether its shapes are those of a mirror: no part is mirrored
    /// itself, the mirror goes down into the shapes.
    pub mirrored: Vec<bool>,
    /// For each part of the model, how far a piece that it draws, or that what it holds draws, may be
    /// from the nearest one, in metres, when its script says so. The model of a file has none.
    pub apart: Vec<Option<f64>>,
    /// For each part of the model, the identity that its script wrote with `id`, when it wrote one: see
    /// [`MadeOf::identities`].
    pub ids: Vec<Option<Arc<str>>>,
    /// The parts that a hand took away and that wrote an identity: the part that held each, its name, and
    /// its rank there. Those of one holder are in the order of their ranks.
    pub gone: Vec<(usize, Arc<str>, usize)>,
    /// For each part of the model, whether `ka.point` made it: an empty group is no point.
    pub points: Vec<bool>,
    /// For each part of the model, the word that its script says a point or a volume is for.
    pub roles: Vec<Option<Arc<str>>>,
    /// Those that the parts are made of, each once for each way that it is broken: two may have one identity.
    pub matters: Vec<Matter>,
    /// For each of them, the real path of the script and the line that said it first.
    pub matter_lines: Vec<Option<(Arc<Path>, u32)>>,
    /// For each part of the model, the place of its own among them: what its script says, or else what the
    /// nearest part around it in the same model says.
    pub matter_of: Vec<Option<usize>>,
    /// For each part of the model, why it is not broken as a matter asks. None for one that is, and for one
    /// of which it is not asked.
    pub not_broken: Vec<Option<NotBroken>>,
    /// For each part of the model, its shapes when it is one that is broken. All None unless it was asked,
    /// by a build for an engine or by what counts the pieces: [`Breaks`](crate::engine::breaks::Breaks).
    pub breakable: Vec<Option<Arc<Breakable>>>,
    /// For each part that `:make` gave, the name that its model gave it: `:named` may have given it
    /// another one since, where it is placed.
    pub made_as: Vec<Option<Arc<str>>>,
    /// For each part that `:make` gave, whether its model gave it in a mirror. What it holds is as its
    /// script makes it when `mirrored` says the same, and in one more mirror otherwise.
    pub made_mirrored: Vec<bool>,
    /// For each material of the model, the identity that its script wrote with `id`, when it wrote one.
    /// Without one, it is its key.
    pub materials: Vec<Option<Arc<str>>>,
    /// For each of them, the real path of the script and the line that said it first. None for one that
    /// no `ka.material` said.
    pub material_lines: Vec<Option<(Arc<Path>, u32)>>,
    /// For each of them, the real path of the file that it is from, and the key that it has in that file.
    /// None for one of a script.
    pub material_files: Vec<Option<(Arc<Path>, String)>>,
    /// What its points hold, in the order of those points: `docs/fixings.md` says it.
    pub fixings: Vec<Fixing>,
    /// The points that held something, and nothing any more: a hand took all of it away. Nothing is said of them.
    pub emptied: Vec<usize>,
    /// For each part of the model, the line of the rope that it draws, in its space: `docs/ropes.md`.
    pub ropes: Vec<Option<Arc<Rope>>>,
}

/// That a point holds two parts together, or one to something that is not in the model.
#[derive(Clone, Debug)]
pub struct Fixing {
    /// The point, by its place among the parts of the model: its identity is that of the fixing.
    pub point: usize,
    pub ends: Ends,
    /// The real path of the script and the line that said it.
    pub line: Option<(Arc<Path>, u32)>,
    /// What a hand changed of it. None when it moved nothing of it.
    pub by_hand: Option<Box<MovedByHand>>,
}

/// What a hand changed of a fixing by moving pieces.
#[derive(Clone, Debug)]
pub struct MovedByHand {
    /// Those that it moved: they have an end, or the point.
    pub pieces: Vec<usize>,
    /// The ends as the script alone has them.
    pub ends: Ends,
}

#[derive(Clone, Debug)]
pub enum Ends {
    /// In the order of the script.
    Between([End; 2]),
    /// The other end is outside of the model.
    Anchored(End),
    /// A hand took the part at the other end away: it does not hold.
    Undone {
        /// The one that is still there.
        end: End,
        /// The path of the piece that it took, from the part that the point is in: the other part, or what held it.
        gone: Arc<str>,
        /// Whether the other part is a rope: nothing else says it once it is gone.
        was_rope: bool,
    },
}

/// One end of a fixing.
#[derive(Clone, Debug)]
pub struct End {
    /// By its place among the parts of the model. It draws something itself.
    pub part: usize,
    /// Where the point is in the space of that part, as those of its mesh, and its turn there.
    pub place: Place,
    /// What the part makes of the lengths of its mesh, when it has a size.
    pub size: Option<DMat3>,
}

impl End {
    /// From the places of the point and of the part in one that is around both. None when the part, or the point in
    /// it, is flat.
    pub fn of(part: usize, point: &Place, of_part: &Place) -> Option<Self> {
        Some(Self {
            part,
            place: point.within(of_part)?.as_point()?,
            size: of_part.size(),
        })
    }
}

impl Ends {
    /// Those that are in the model.
    pub fn all(&self) -> &[End] {
        match self {
            Self::Between(ends) => ends,
            Self::Anchored(end) | Self::Undone { end, .. } => std::slice::from_ref(end),
        }
    }

    /// Whether a hand took a part of it away.
    pub(crate) fn is_undone(&self) -> bool {
        matches!(self, Self::Undone { .. })
    }

    /// With each part as `now` says it. None when one is not there.
    fn moved(&self, now: impl Fn(usize) -> Option<usize>) -> Option<Self> {
        self.put(|end| {
            Some(End {
                part: now(end.part)?,
                ..end.clone()
            })
        })
    }

    /// With each end as `now` says it. None when it says none for one.
    pub fn put(&self, now: impl Fn(&End) -> Option<End>) -> Option<Self> {
        Some(match self {
            Self::Between([one, other]) => Self::Between([now(one)?, now(other)?]),
            Self::Anchored(end) => Self::Anchored(now(end)?),
            Self::Undone {
                end,
                gone,
                was_rope,
            } => Self::Undone {
                end: now(end)?,
                gone: Arc::clone(gone),
                was_rope: *was_rope,
            },
        })
    }
}

impl Fixing {
    /// What it is called.
    pub fn what(&self) -> &'static str {
        match self.ends {
            Ends::Between(_) | Ends::Undone { .. } => "fixing",
            Ends::Anchored(_) => "anchor",
        }
    }

    /// With the point and each part as `now` says them. None when one of them is not there.
    pub(crate) fn moved(&self, now: impl Fn(usize) -> Option<usize>) -> Option<Self> {
        let by_hand = self.by_hand.as_deref().and_then(|by_hand| {
            let pieces = by_hand.pieces.iter().map(|&piece| now(piece));
            Some(Box::new(MovedByHand {
                pieces: pieces.collect::<Option<_>>()?,
                ends: by_hand.ends.moved(&now)?,
            }))
        });
        Some(Self {
            point: now(self.point)?,
            ends: self.ends.moved(&now)?,
            line: self.line.clone(),
            by_hand,
        })
    }
}

/// What a part is, for an engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    Part,
    /// A place to attach something to, which holds nothing.
    Point,
    /// It carries a shape that is not drawn.
    Volume,
    /// `:make` gave it: what it holds is of the model that it places.
    Occurrence,
}

/// A model that another one places itself, as the list of the window says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    /// Its script, or the file it is, from the root of the project. None for a model that stays in the
    /// script that places it, and for a script outside of the root.
    pub path: Option<PathBuf>,
    /// Its file without its folders and its extension, or `street:5` for a model that stays at line 5 of
    /// `street.kasset`.
    pub name: String,
    /// How many times the model places it itself.
    pub times: u32,
}

/// What is known of a script without running it again, from its thumbnail: what it places itself, and
/// what it says it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placing {
    pub placed: Arc<[Placed]>,
    pub kind: Option<ModelKind>,
    /// Whether its script says that it is of use alone, though others place it.
    pub standalone: bool,
}

impl Placing {
    /// That of a model that places nothing and says nothing, as a file.
    pub fn nothing() -> Self {
        Self {
            placed: Arc::from([]),
            kind: None,
            standalone: false,
        }
    }
}

/// What the script of a model says it is. One that says nothing may be either, or both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelKind {
    /// It draws, and places no other model.
    Asset,
    /// It places other models, and draws nothing itself.
    Assembly,
}

impl ModelKind {
    pub const ALL: [Self; 2] = [Self::Asset, Self::Assembly];

    /// As a script writes it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Asset => "asset",
            Self::Assembly => "assembly",
        }
    }

    pub fn of_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.word() == word)
    }
}

impl MadeOf {
    /// What the model places itself, in the order of its parts, each once whatever the settings and the
    /// variant it was given. What those hold is not there, nor the model itself: it is no tree.
    pub fn placed(&self, model: &Model, root: &Path) -> Vec<Placed> {
        let Some((itself, placing)) = self.placing(model) else {
            return Vec::new();
        };
        let script = self.sources.get(itself).map(|it| it.script.clone());
        let mut placed: Vec<Placed> = Vec::new();
        // A street may place a thousand lamps.
        let mut known: HashMap<(Option<PathBuf>, String), usize> = HashMap::new();
        for (_, source) in placing {
            let Some(source) = self.sources.get(source) else {
                continue;
            };
            // A model that makes itself is not said to place itself.
            if source.file.is_none()
                && source.line.is_none()
                && script.as_ref() == Some(&source.script)
            {
                continue;
            }
            let (path, name) = named(source, root);
            let next = placed.len();
            let at = *known.entry((path.clone(), name.clone())).or_insert(next);
            match placed.get_mut(at) {
                Some(there) => there.times = there.times.saturating_add(1),
                None => placed.push(Placed {
                    path,
                    name,
                    times: 1,
                }),
            }
        }
        placed
    }

    /// What makes the model other than its script says it is, in a sentence, with the path of the part
    /// it is about. An assembly that places nothing, or an asset that draws nothing, is right.
    pub fn unlike(&self, kind: ModelKind, model: &Model, root: &Path) -> Option<(String, String)> {
        let (itself, placing) = self.placing(model)?;
        match kind {
            ModelKind::Assembly => {
                let around = self.around(model);
                // A point, a volume, or a part that only holds others has no mesh: it is not drawn.
                let shows = |part: &crate::model::Part| {
                    let mesh = part.mesh.and_then(|mesh| model.meshes.get(mesh));
                    mesh.is_some_and(|mesh| mesh.triangle_count() > 0)
                };
                let mut drawn = model.parts.iter().enumerate().filter(|(at, part)| {
                    around.get(*at).copied().flatten() == Some(itself) && shows(part)
                });
                let (first, _) = drawn.next()?;
                let count = 1 + drawn.count();
                let path = model.part_path(first);
                let parts = match count {
                    1 => format!("1 part itself, {path:?}"),
                    count => format!("{} parts itself, {path:?} first", grouped(count as u64)),
                };
                let what = format!(
                    "the model is said to be an assembly, and draws {parts}: an assembly places models and draws nothing"
                );
                Some((what, path))
            }
            ModelKind::Asset => {
                let (first, source) = *placing.first()?;
                let (_, name) = named(self.sources.get(source)?, root);
                let models = match placing.len() {
                    1 => format!("1 model, {name}"),
                    count => format!("{} models, {name} first", grouped(count as u64)),
                };
                let what = format!(
                    "the model is said to be an asset, and places {models}: an asset draws, and places no other model"
                );
                Some((what, model.part_path(first)))
            }
        }
    }

    /// The source of the model itself, and the parts that are its occurrences of others, with their
    /// sources: those that it places itself, and not what they hold. None for a model of no script.
    fn placing(&self, model: &Model) -> Option<(usize, Vec<(usize, usize)>)> {
        let own = |part: usize| self.parts.get(part)?.as_ref()?.first().copied();
        let root_part = model.parts.iter().position(|part| part.parent.is_none());
        let itself = root_part.and_then(own)?;
        let around = self.around(model);
        let mut placing = Vec::new();
        for (at, part) in model.parts.iter().enumerate() {
            let Some(source) = own(at).filter(|source| *source != itself) else {
                continue;
            };
            let parent = part
                .parent
                .and_then(|parent| around.get(parent).copied().flatten());
            if parent == Some(itself) {
                placing.push((at, source));
            }
        }
        Some((itself, placing))
    }

    /// The real path of the script of the nearest source around a part, as [`Self::around`] finds it for all.
    pub fn script_around(&self, model: &Model, part: usize) -> Option<&Path> {
        let mut at = Some(part);
        while let Some(now) = at {
            let last = self
                .parts
                .get(now)
                .and_then(|it| it.as_ref()?.last().copied());
            if let Some(last) = last {
                return self.sources.get(last).map(|it| &*it.script);
            }
            at = model.parts.get(now)?.parent;
        }
        None
    }

    /// The nearest source around each part: the last one of its list, which gave it back.
    fn around(&self, model: &Model) -> Vec<Option<usize>> {
        let mut around: Vec<Option<usize>> = Vec::with_capacity(model.parts.len());
        for (at, part) in model.parts.iter().enumerate() {
            let parent = part
                .parent
                .and_then(|parent| around.get(parent).copied().flatten());
            let last = self
                .parts
                .get(at)
                .and_then(|it| it.as_ref()?.last().copied());
            around.push(last.or(parent));
        }
        around
    }

    /// That of the model once changes are put on it, from what each part became.
    pub fn left(self, became: &[Option<usize>]) -> Self {
        Self {
            sources: self.sources,
            parts: left_of(self.parts, became),
            labels: left_of(self.labels, became),
            mirrored: left_of(self.mirrored, became),
            apart: left_of(self.apart, became),
            ids: left_of(self.ids, became),
            gone: self
                .gone
                .into_iter()
                .filter_map(|(holder, name, rank)| {
                    let holder = became.get(holder).copied().flatten()?;
                    Some((holder, name, rank))
                })
                .collect(),
            points: left_of(self.points, became),
            roles: left_of(self.roles, became),
            matters: self.matters,
            matter_lines: self.matter_lines,
            matter_of: left_of(self.matter_of, became),
            not_broken: left_of(self.not_broken, became),
            breakable: left_of(self.breakable, became),
            made_as: left_of(self.made_as, became),
            made_mirrored: left_of(self.made_mirrored, became),
            materials: self.materials,
            material_lines: self.material_lines,
            material_files: self.material_files,
            fixings: {
                let now = |part: usize| became.get(part).copied().flatten();
                let all = self.fixings.iter();
                all.filter_map(|fixing| fixing.moved(now)).collect()
            },
            emptied: {
                let all = self.emptied.iter();
                all.filter_map(|&point| became.get(point).copied().flatten())
                    .collect()
            },
            ropes: left_of(self.ropes, became),
        }
    }

    /// What a part is made of. None when nothing says it.
    pub fn matter(&self, part: usize) -> Option<&Matter> {
        self.matters.get((*self.matter_of.get(part)?)?)
    }

    /// Whether a part is to be broken into pieces, which the module `destruction` does.
    pub fn asks_for_destruction(&self) -> bool {
        self.first_to_break().is_some()
    }

    /// Whether a part draws a rope.
    pub(crate) fn is_rope(&self, part: usize) -> bool {
        self.ropes.get(part).is_some_and(Option::is_some)
    }

    /// Whether a fixing has an end on a rope, or had one before a hand took it away: what a rope is tied to does not wait
    /// for the module `destruction`.
    pub fn is_on_rope(&self, fixing: &Fixing) -> bool {
        matches!(fixing.ends, Ends::Undone { was_rope: true, .. })
            || fixing.ends.all().iter().any(|end| self.is_rope(end.part))
    }

    /// Whether a part is a point that holds two parts, or one to the outside, and nothing else: it may go while a
    /// movement plays, as nothing is noted along it. What a rope is tied to is told with the metres of the rope at rest,
    /// and has to be there all along.
    pub fn only_holds(&self, model: &Model, part: usize) -> bool {
        let holds = match self.fixing_of(part) {
            Some(fixing) => !self.is_on_rope(fixing),
            None => self.emptied.contains(&part),
        };
        let is_bare = |it: &crate::model::Part| it.mesh.is_none() && it.volume.is_none();
        holds
            && model.parts.get(part).is_some_and(is_bare)
            && model.parts.iter().all(|it| it.parent != Some(part))
    }

    /// What a point holds.
    pub(crate) fn fixing_of(&self, point: usize) -> Option<&Fixing> {
        let at = self.fixings.binary_search_by_key(&point, |it| it.point);
        self.fixings.get(at.ok()?)
    }

    /// The matter of the first part that is to be, by its place among the matters.
    pub(crate) fn first_to_break(&self) -> Option<usize> {
        let mut had = self.matter_of.iter().flatten().copied();
        had.find(|at| self.matters.get(*at).is_some_and(|it| it.pieces.is_some()))
    }

    /// Whether a part that `:make` gave is in another mirror than its model alone.
    pub fn is_in_a_mirror(&self, part: usize) -> bool {
        self.mirrored.get(part) != self.made_mirrored.get(part)
    }

    /// What a part is. One that `:make` gave is an occurrence where it is placed, and not in the
    /// model that it is the root of.
    pub fn kind_of(&self, model: &Model, part: usize) -> PartKind {
        let Some(of_model) = model.parts.get(part) else {
            return PartKind::Part;
        };
        let is_given = self.parts.get(part).is_some_and(Option::is_some);
        if is_given && of_model.parent.is_some() {
            PartKind::Occurrence
        } else if of_model.volume.is_some() {
            PartKind::Volume
        } else if self.points.get(part) == Some(&true) {
            PartKind::Point
        } else {
            PartKind::Part
        }
    }

    /// What an engine holds each part by, in the order of the parts, with `/` between them: the
    /// identities from the root of the model, which is the empty text. That of a part is the one its
    /// script wrote, or else its name, with the rank that its path gives it among those that wrote
    /// none. What an occurrence holds is of the model that it places: the identities start again from
    /// it. None when they take more than `left` bytes, of which they take theirs.
    pub fn identities(&self, model: &Model, left: &mut usize) -> Option<Vec<String>> {
        let roots = model.parts.iter().filter(|it| it.parent.is_none()).count();
        // Under each holder, those of a name that wrote another identity: they leave their rank.
        let mut renamed: HashMap<(Option<usize>, &str), usize> = HashMap::new();
        // They left theirs too, for those that came after them alone.
        let mut gone: HashMap<(Option<usize>, &str), Vec<usize>> = HashMap::new();
        for (holder, name, rank) in &self.gone {
            let named = (Some(*holder), &**name);
            gone.entry(named).or_default().push(*rank);
        }
        let mut identities: Vec<String> = Vec::with_capacity(model.parts.len());
        for (at, part) in model.parts.iter().enumerate() {
            let named = (part.parent, part.name.as_str());
            let step = match self.ids.get(at).and_then(Option::as_deref) {
                Some(written) => {
                    *renamed.entry(named).or_default() += 1;
                    written.to_owned()
                }
                None => {
                    let away = gone.get(&named);
                    let away = away.map_or(0, |all| all.partition_point(|rank| *rank < part.rank));
                    let before = renamed.get(&named).copied().unwrap_or(0) + away;
                    key(&part.name, part.rank.saturating_sub(before).max(1))
                }
            };
            let identity = match part.parent {
                None if roots == 1 => String::new(),
                None => step,
                Some(parent) => {
                    let starts = self.parts.get(parent).is_some_and(Option::is_some);
                    let above = identities.get(parent).map_or("", String::as_str);
                    if starts || above.is_empty() {
                        step
                    } else {
                        format!("{above}/{step}")
                    }
                }
            };
            *left = left.checked_sub(identity.len())?;
            identities.push(identity);
        }
        Some(identities)
    }

    /// The identity of a material of the model: the one its script wrote, or else its key. That of a file
    /// says the path of the file from `root`, that of the project, and its key there, as
    /// `parts/bench.glb~~wood`: in the model, its rank goes by what else is placed. No key has two `~` in
    /// a row.
    pub fn material_identity(&self, model: &Model, material: usize, root: &Path) -> String {
        if let Some((file, key)) = self.material_files.get(material).and_then(Option::as_ref) {
            return format!("{}~~{key}", encoded_path(&path_from(root, file)));
        }
        match self.materials.get(material).and_then(Option::as_deref) {
            Some(written) => written.to_owned(),
            None => model.material_key(material),
        }
    }
}

/// What an engine holds a model by when its script says nothing else: the path of its file from the root
/// of the project, without its extension.
pub fn own_identity(root: &Path, file: &Path) -> String {
    path_from(root, &file.with_extension(""))
}

/// The key and the name to read of a model that was not run, with a variant or without: those that it has
/// as its file writes it, when it says no `id`.
pub(crate) fn key_of_file(root: &Path, file: &Path, variant: Option<&str>) -> (String, String) {
    let identity = match crate::scripts::is_script(file) {
        true => own_identity(root, file),
        false => path_from(root, file),
    };
    let mut key = encoded_path(&identity);
    let mut name = identity.rsplit('/').next().unwrap_or_default().to_owned();
    if let Some(variant) = variant {
        key.push_str(&format!("~{}", encoded(variant, IN_A_WORD)));
        name.push_str(&format!(", {variant}"));
    }
    (key, name)
}

/// The path of a file from a folder that it is in, with `/`. What is not UTF-8 is replaced.
pub(crate) fn path_from(root: &Path, file: &Path) -> String {
    let inside = file.strip_prefix(root).unwrap_or(file);
    let steps: Vec<_> = inside.iter().map(|step| step.to_string_lossy()).collect();
    steps.join("/")
}

/// The path of a source from the root, when it has one, and its name in the list of the window.
fn named(source: &Source, root: &Path) -> (Option<PathBuf>, String) {
    let stem = |path: &Path| {
        let stem = path.file_stem().unwrap_or_default();
        stem.to_string_lossy().into_owned()
    };
    let inside = |path: &Path| path.strip_prefix(root).ok().map(Path::to_owned);
    match (&source.file, source.line) {
        (Some(file), _) => (inside(file), stem(file)),
        (None, Some(line)) => (None, format!("{}:{line}", stem(&source.script))),
        (None, None) => (inside(&source.script), stem(&source.script)),
    }
}

/// They keep their order, and the zones come after all of them.
fn left_of<T>(parts: Vec<T>, became: &[Option<usize>]) -> Vec<T> {
    let parts = parts.into_iter().zip(became);
    let left = parts.filter(|(_, became)| became.is_some());
    left.map(|(part, _)| part).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setting(name: &str, kind: SettingKind, written: Given) -> Setting {
        Setting {
            name: name.to_owned(),
            kind,
            written,
            group: None,
            note: None,
            colours: Default::default(),
        }
    }

    fn length(name: &str) -> Setting {
        let kind = SettingKind::Length { min: 0.0, max: 9.0 };
        setting(name, kind, Given::Number(1.0))
    }

    /// The slab of `parts/slab.kasset`, given a value for each of these settings.
    fn slab(given: Vec<(Setting, Given)>) -> Source {
        let (settings, values): (Vec<_>, Vec<_>) = given.into_iter().unzip();
        let values = values.into_iter().map(|value| MadeValue {
            value,
            is_read: true,
            from: ValueFrom::Given,
            over: None,
        });
        Source {
            script: Path::new("/project/parts/slab.kasset").into(),
            line: None,
            settings: Vec::new(),
            variant: None,
            file: None,
            id: None,
            part: None,
            detail: Detail::Fine,
            motions: 0,
            made_with: Arc::new(MadeWith {
                settings: settings.into(),
                values: values.collect(),
            }),
        }
    }

    fn said(source: &Source) -> (String, String) {
        let root = Path::new("/project");
        (source.key(root), source.label(root))
    }

    fn pair(key: &str, label: &str) -> (String, String) {
        (key.to_owned(), label.to_owned())
    }

    #[test]
    fn a_key_is_sorted_and_a_label_has_the_order_of_the_script() {
        let whole = SettingKind::Whole {
            min: None,
            max: None,
        };
        let angle = SettingKind::Angle {
            min: 0.0,
            max: 90.0,
        };
        let wood = SettingKind::Choice(vec!["oak".to_owned(), "a=b,c".to_owned()]);
        let zero = Given::Number(0.0);
        let mut slab = slab(vec![
            (length("wide"), Given::Number(6.0)),
            (setting("seed", whole, zero.clone()), Given::Number(3.0)),
            (length("long"), Given::Number(4.125)),
            (length("same"), Given::Number(1.000_001)),
            (setting("turn", angle, zero), Given::Number(45.0)),
            (
                setting("arms", SettingKind::Switch, Given::Switch(true)),
                Given::Switch(false),
            ),
            (
                setting("wood", wood, Given::Word("oak".to_owned())),
                Given::Word("a=b,c".to_owned()),
            ),
        ]);
        slab.detail = Detail::Light;
        slab.variant = Some("red#1".to_owned());
        let key = "parts/slab~red%231#arms=false,detail=light,long=4.125,seed=3,turn=45,wide=6,wood=a%3Db%2Cc";
        let label = "slab 6.00 x 4.125 m, seed 3, turn 45°, without arms, wood a=b,c, red#1, light";
        assert_eq!(said(&slab), pair(key, label));
    }

    #[test]
    fn a_value_over_a_variant_counts_against_that_of_the_variant() {
        let mut slab = slab(vec![(length("long"), Given::Number(1.0))]);
        assert_eq!(said(&slab), pair("parts/slab", "slab"));
        slab.variant = Some("long".to_owned());
        let mut with = MadeWith::clone(&slab.made_with);
        with.values[0].over = Some(Given::Number(2.0));
        slab.made_with = Arc::new(with);
        let expected = pair("parts/slab~long#long=1", "slab 1.00 m, long");
        assert_eq!(said(&slab), expected);
    }

    #[test]
    fn a_key_begins_with_what_the_model_is() {
        let mut slab = slab(Vec::new());
        slab.script = Path::new("/project/parts/50%~new#1.kasset").into();
        assert_eq!(said(&slab), pair("parts/50%25%7Enew%231", "50%~new#1"));
        slab.part = Some("foot, left".into());
        slab.id = Some("parts/slab".into());
        assert_eq!(said(&slab), pair("parts/slab:foot%2C left", "foot, left"));
        slab.part = None;
        assert_eq!(said(&slab), pair("parts/slab", "slab"));
        slab.id = None;
        slab.file = Some(Path::new("/project/bench.glb").into());
        assert_eq!(said(&slab), pair("bench.glb", "bench.glb"));
    }
}
