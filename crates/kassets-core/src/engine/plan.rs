//! What a build will hold, and why, before anything is written: what each model and each variant asks for,
//! what that makes, and what it changes from the last build. `docs/engine.md` says it for whoever reads it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use super::disk::{Before, IGNORED, LooksOf, looks_of};
use super::parts::PartsOf;
use super::{Build, EngineError, Output, Place, pieces_file};
use crate::changes::text::TextError;
use crate::folder::FolderError;
use crate::made_of::key_of_file;
use crate::project::{self, Done, ProjectError};
use crate::scripts::is_script;
use crate::variants::{VARIANTS, VariantError, Variants};
use crate::{Folder, is_model, kept};

/// Whether an engine gets a model, or a variant of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Wanted {
    /// Made each time, whether something places it or not.
    Always,
    /// Made when something that is made places it: what nothing written means.
    #[default]
    OnDemand,
    /// Not made. What is made and places it is stopped.
    Never,
}

impl Wanted {
    /// The word that a file has for it. None for what has no line.
    pub fn written(self) -> Option<&'static str> {
        match self {
            Self::Always => Some("always"),
            Self::OnDemand => None,
            Self::Never => Some("never"),
        }
    }

    /// What a file says with that word.
    pub fn of_written(word: &str) -> Option<Self> {
        let all = [Self::Always, Self::Never];
        all.into_iter().find(|it| it.written() == Some(word))
    }
}

/// Why an output is there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// It is asked for by itself, whatever places it too.
    Always,
    /// The names to read of what places it, in the order of [`Planned::needed_by`].
    PlacedBy(Vec<String>),
}

/// What an output is against the last build.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    New,
    /// What it holds is another one, or a file of it is among the [damaged](Plan::damaged).
    Changed,
    Same,
}

/// An output that will be made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Planned {
    /// Its identity, as in the index of a build.
    pub id: String,
    /// To read.
    pub name: String,
    /// The model that it is made from, from the root of the project.
    pub source: String,
    /// By the name of its file without `.toml`.
    pub variant: Option<String>,
    /// What is said of its model, or of its variant.
    pub wanted: Wanted,
    /// Whether something can be said of it: a model that stays in the script of another one has no line.
    pub has_choice: bool,
    pub why: Why,
    /// The identities of what is made and places it, sorted.
    pub needed_by: Vec<String>,
    pub state: State,
    /// The file of its pieces, from the folder of the build. None when it has none.
    pub pieces: Option<String>,
    pub work: Work,
}

/// What was done for an output in this command, and what was taken from a command before in its place. Its
/// script runs whatever was taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Work {
    /// Its movements that were noted.
    pub noted: usize,
    /// Those that were taken.
    pub movements_kept: usize,
    /// Its parts that were broken.
    pub broken: usize,
    /// Those whose pieces were taken.
    pub pieces_kept: usize,
}

/// A model or a variant that is not made: on demand and nothing places it, or never.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Left {
    /// That of its path: its script may say another one.
    pub id: String,
    pub name: String,
    pub source: String,
    pub variant: Option<String>,
    pub wanted: Wanted,
    /// What is not made itself because of what is [stopped](Plan::stopped), and places it. Empty when
    /// nothing does.
    pub needed_by: Vec<Needer>,
}

/// One that is never made, and that something needs: what is made, or what would be once another one is
/// not stopped any more.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stopped {
    pub id: String,
    pub name: String,
    pub source: String,
    pub variant: Option<String>,
    pub needed_by: Vec<Needer>,
}

/// What places another one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Needer {
    pub id: String,
    pub name: String,
    pub source: String,
}

/// Outputs of the last build that are now several, or one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Shared {
    pub before: Vec<String>,
    pub now: Vec<String>,
    /// The identity of what places it, and the one that it now gets.
    pub who: Vec<(String, String)>,
}

/// What a build will hold.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// The folder of the build, to read.
    pub folder: String,
    /// Each after those it places.
    pub outputs: Vec<Planned>,
    pub left: Vec<Left>,
    /// Not empty: nothing is written.
    pub stopped: Vec<Stopped>,
    pub shared: Vec<Shared>,
    /// The outputs of the last build that nobody asks for any more. Empty when no model is asked for:
    /// nothing is written then, and that build stays.
    pub gone: Vec<String>,
    /// The materials and the pictures of the last build that are not the same any more. An output that
    /// wears one may be the same.
    pub worn: Vec<String>,
    /// The files that the last build wrote, that would be the same, and that are not there any more or have
    /// another size, from its folder. One that was changed and kept its size is not known: none is read.
    pub damaged: Vec<String>,
    /// The files of pieces that the last build has, of outputs that stay and have none any more.
    pub pieces_gone: Vec<String>,
    /// The parts that went, that came and that have other pieces, of the outputs that [changed](State::Changed).
    pub parts: Vec<PartsOf>,
    /// Those of the outputs that changed by what rests in them alone.
    pub rests_alone: Vec<String>,
    /// What the build does not say as the models do, one sentence each.
    pub lost: Vec<String>,
    /// Whether the index of the last build is the one that this build would write, to the byte.
    pub is_index_same: bool,
}

impl Plan {
    /// Whether the last build is already what is asked for.
    pub fn is_same(&self) -> bool {
        self.stopped.is_empty() && self.is_index_same && self.damaged.is_empty()
    }

    /// Whether no model is asked for. The build of before stays then.
    pub fn is_unasked(&self) -> bool {
        self.outputs.is_empty() && self.stopped.is_empty()
    }

    /// Whether a build would write something.
    pub fn is_to_write(&self) -> bool {
        self.stopped.is_empty() && !self.is_unasked() && !self.is_same()
    }

    /// Whether only the index is to be written: what it says of the outputs changed, and none of them did.
    pub fn is_index_alone(&self) -> bool {
        let is_same = |it: &Planned| it.state == State::Same;
        self.is_to_write()
            && self.gone.is_empty()
            && self.worn.is_empty()
            && self.damaged.is_empty()
            && self.outputs.iter().all(is_same)
    }
}

/// Why it is not known what an engine gets, or not written.
#[derive(Debug)]
pub enum ChoiceError {
    Project(ProjectError),
    /// With the path of the file of the variant.
    Variant(String, VariantError),
    /// What is asked of a model, or of a variant of it, cannot be: a sentence.
    Model {
        model: String,
        variant: Option<String>,
        what: &'static str,
    },
}

impl fmt::Display for ChoiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Project(error) => write!(f, "{}: {error}", project::FILE),
            Self::Variant(file, error) => write!(f, "{file}: {error}"),
            Self::Model { model, what, .. } => write!(f, "{model}: {what}"),
        }
    }
}

impl std::error::Error for ChoiceError {}

impl ChoiceError {
    fn model(model: &str, variant: Option<&str>, what: &'static str) -> Self {
        Self::Model {
            model: model.to_owned(),
            variant: variant.map(str::to_owned),
            what,
        }
    }
}

impl From<ProjectError> for ChoiceError {
    fn from(error: ProjectError) -> Self {
        Self::Project(error)
    }
}

const GONE: &str = "an engine always gets it, and it is not there";
const NOT_A_SCRIPT: &str =
    "it is a file: an engine gets it with what places it, and not always by itself";
const NOT_A_MODEL: &str = "it is not a model of the project";

/// Says what an engine gets of a model, by its path from the root of the project, or of a variant, by the
/// name of its file without `.toml`. It is written in `kassets.toml` for a model and in its file for a
/// variant: the rest of the file stays as it is written. [`Wanted::OnDemand`] takes the line away, and may
/// be said of a model that is gone. The folder is the one that somebody is in: a `kassets.toml` that alone
/// says where its project is stays, empty.
pub fn want(
    opened: &Folder,
    model: &str,
    variant: Option<&str>,
    wanted: Wanted,
) -> Result<Done, ChoiceError> {
    let refused = |what| ChoiceError::model(model, variant, what);
    if wanted != Wanted::OnDemand {
        let path = Path::new(model);
        if !is_script(path) && !is_model(path) {
            return Err(refused(NOT_A_MODEL));
        }
        if wanted == Wanted::Always && !is_script(path) {
            return Err(refused(NOT_A_SCRIPT));
        }
        let root = project::root_of(opened);
        let is_there = kept::inside(model).is_some_and(|it| root.join(it).is_file());
        if !is_there {
            return Err(refused(NOT_A_MODEL));
        }
    }
    let Some(file) = variant else {
        return Ok(project::want_model(opened, model, wanted)?);
    };
    let refused = |error| ChoiceError::Variant(file_of(file), error);
    let variants = Variants::of(opened).map_err(refused)?;
    let read = variants.open(file).map_err(refused)?;
    if kept::path_in(variants.root(), &read.model).as_deref() != Some(model) {
        let what = "the variant is one of another model";
        return Err(ChoiceError::model(model, variant, what));
    }
    if read.engine.as_deref() == wanted.written() {
        return Ok(Done::Unchanged);
    }
    variants.want(&read, wanted.written()).map_err(refused)?;
    Ok(Done::Written)
}

fn file_of(variant: &str) -> String {
    format!("{VARIANTS}/{variant}.toml")
}

/// What a variant says, from the word of its file.
fn of_variant(file: &str, word: Option<&str>) -> Result<Wanted, ChoiceError> {
    let Some(word) = word else {
        return Ok(Wanted::OnDemand);
    };
    Wanted::of_written(word).ok_or_else(|| {
        let what = r#"`engine` is neither "always" nor "never""#.to_owned();
        ChoiceError::Variant(
            file_of(file),
            VariantError::Text(TextError::NotUnderstood(what)),
        )
    })
}

/// By model and by variant, for those that only what is stopped keeps from being made: what places them.
type Held<'a> = HashMap<(&'a str, Option<&'a str>), BTreeMap<&'a str, Needer>>;

/// What a project says of its models and of their variants.
#[derive(Debug)]
pub struct Choices {
    /// Those that have a line, by their paths from the root.
    models: BTreeMap<String, Wanted>,
    /// By the path of their model, and the name of their file.
    variants: BTreeMap<(String, String), Wanted>,
    /// The models that a script gives, by their paths.
    scripts: BTreeSet<String>,
}

impl Choices {
    /// Those of the project of the opened folder. One that is always made and that is not there, or a
    /// variant that is not understood, is an error: it would leave the engine without a word.
    pub fn of(opened: &Folder) -> Result<Self, ChoiceError> {
        let unreadable = |error: std::io::Error| {
            ChoiceError::Project(ProjectError::Unreadable(FolderError::from(error)))
        };
        let project = project::open(opened).map_err(unreadable)?;
        let models = project::engine_models(&project)?;
        let files = project.models_and_scripts().files;
        let scripts = files.iter().filter(|it| is_script(it));
        let scripts = scripts.filter_map(|it| kept::path_in(project.root(), it));

        let refused = |error| ChoiceError::Variant(VARIANTS.to_owned(), error);
        let listed = Variants::of(&project).and_then(|it| it.list());
        let listed = listed.map_err(refused)?;
        if let Some((path, error)) = listed.unread.into_iter().next() {
            let file = kept::path_in(project.root(), &path);
            let file = file.unwrap_or_else(|| path.to_string_lossy().into_owned());
            return Err(ChoiceError::Variant(file, error));
        }
        let mut variants = BTreeMap::new();
        for variant in listed.variants {
            let wanted = of_variant(&variant.file, variant.engine.as_deref())?;
            let Some(model) = kept::path_in(project.root(), &variant.model) else {
                continue;
            };
            if variant.is_there {
                variants.insert((model, variant.file), wanted);
            } else if wanted == Wanted::Always {
                return Err(ChoiceError::model(&model, Some(&variant.file), GONE));
            }
        }

        let choices = Self {
            models,
            variants,
            scripts: scripts.collect(),
        };
        for (model, variant) in choices.asked() {
            let path = Path::new(model);
            if !is_script(path) {
                return Err(ChoiceError::model(model, variant, NOT_A_SCRIPT));
            }
            if project.locate(&project.root().join(path)).is_err() {
                return Err(ChoiceError::model(model, variant, GONE));
            }
        }
        Ok(choices)
    }

    /// The models that are always made, each with its variant, or as its script writes it.
    pub fn asked(&self) -> impl Iterator<Item = (&str, Option<&str>)> {
        let models = self.models.iter();
        let models = models.map(|(model, wanted)| ((model.as_str(), None), *wanted));
        let variants = self.variants.iter();
        let variants = variants
            .map(|((model, file), wanted)| ((model.as_str(), Some(file.as_str())), *wanted));
        let all = models.chain(variants);
        all.filter_map(|(it, wanted)| (wanted == Wanted::Always).then_some(it))
    }

    fn said(&self, source: &str, variant: Option<&str>) -> Wanted {
        let said = match variant {
            None => self.models.get(source),
            Some(file) => self.variants.get(&(source.to_owned(), file.to_owned())),
        };
        said.copied().unwrap_or_default()
    }

    fn of_output(&self, output: &Output) -> Wanted {
        match output.is_whole {
            true => self.said(&output.source, output.variant.as_deref()),
            false => Wanted::OnDemand,
        }
    }

    /// The models and the variants that are not among those that were met.
    fn left(&self, root: &Path, met: &HashSet<(&str, Option<&str>)>, held: &Held) -> Vec<Left> {
        let scripts = self.scripts.iter().map(|it| (it.as_str(), None));
        // A file is made with what places it alone: only what is said of it is worth a line.
        let never = |wanted: &Wanted| *wanted == Wanted::Never;
        let files = self.models.iter().filter(|(model, wanted)| {
            never(wanted) && !self.scripts.contains(*model) && root.join(model).is_file()
        });
        let files = files.map(|(model, _)| (model.as_str(), None));
        let variants = self.variants.iter();
        let variants =
            variants.filter(|((model, _), wanted)| never(wanted) || is_script(Path::new(model)));
        let variants = variants.map(|((model, file), _)| (model.as_str(), Some(file.as_str())));
        let mut all: Vec<_> = scripts.chain(files).chain(variants).collect();
        all.sort_unstable();
        all.retain(|it| !met.contains(it));
        let left = all.into_iter().map(|(source, variant)| {
            let (id, name) = key_of_file(root, &root.join(source), variant);
            Left {
                id,
                name,
                source: source.to_owned(),
                variant: variant.map(str::to_owned),
                wanted: self.said(source, variant),
                needed_by: held
                    .get(&(source, variant))
                    .into_iter()
                    .flat_map(BTreeMap::values)
                    .cloned()
                    .collect(),
            }
        });
        left.collect()
    }
}

impl Plan {
    /// That of a build of all that is [asked for](Choices::asked), against the one that is in its place. It
    /// is refused where the build would be, by the same error.
    pub fn of(place: &Place, build: &Build, choices: &Choices) -> Result<Self, EngineError> {
        place.check(build)?;
        let outputs = &build.outputs;
        let before = place.before();
        let ranks = outputs.iter().enumerate();
        let ranks: HashMap<&str, usize> = ranks.map(|(at, it)| (it.id.as_str(), at)).collect();
        let wanted: Vec<Wanted> = outputs.iter().map(|it| choices.of_output(it)).collect();

        // Each comes after those it places: from the last one, all that places one is known before it.
        // What is not made asks for nothing, and what it places is held with it.
        let mut is_needed: Vec<bool> = outputs.iter().map(|it| it.is_asked).collect();
        let mut needed_by: Vec<Vec<usize>> = vec![Vec::new(); outputs.len()];
        let mut held_by: Vec<Vec<usize>> = vec![Vec::new(); outputs.len()];
        for at in (0..outputs.len()).rev() {
            let is_made = is_needed[at] && wanted[at] != Wanted::Never;
            for (_, placed) in &outputs[at].places {
                let Some(&placed) = ranks.get(placed.as_str()) else {
                    continue;
                };
                is_needed[placed] |= is_made;
                let by = match is_made {
                    true => &mut needed_by[placed],
                    false => &mut held_by[placed],
                };
                if by.last() != Some(&at) {
                    by.push(at);
                }
            }
        }

        let mut plan = Self {
            folder: place.said().to_owned(),
            lost: build.lost.clone(),
            is_index_same: place.has_index_of(build)?,
            ..Self::default()
        };
        let mut met: HashSet<(&str, Option<&str>)> = HashSet::new();
        let mut held = Held::new();
        for (at, output) in outputs.iter().enumerate() {
            let is_never = wanted[at] == Wanted::Never;
            let by = &mut needed_by[at];
            if is_never {
                // One that is held is needed as soon as what holds it is made: it is said at once.
                by.append(&mut held_by[at]);
            }
            by.sort_by(|a, b| outputs[*a].id.cmp(&outputs[*b].id));
            let by = by.iter().map(|at| &outputs[*at]);
            let model = (output.source.as_str(), output.variant.as_deref());
            if !is_needed[at] && !is_never {
                if output.is_whole {
                    let holding = held_by[at].iter().map(|at| &outputs[*at]);
                    let holding = holding.map(|it| (it.id.as_str(), Needer::of(it)));
                    held.entry(model).or_default().extend(holding);
                }
                continue;
            }
            if output.is_whole {
                met.insert(model);
            }
            if is_never {
                plan.stopped.push(Stopped {
                    id: output.id.clone(),
                    name: output.name.clone(),
                    source: output.source.clone(),
                    variant: output.variant.clone(),
                    needed_by: by.map(Needer::of).collect(),
                });
                continue;
            }
            let why = match output.is_asked {
                true => Why::Always,
                false => Why::PlacedBy(by.clone().map(|it| it.name.clone()).collect()),
            };
            let state = match before.outputs.get(&output.id) {
                None => State::New,
                Some(was) if before.is_whole && was.content == output.content => {
                    let files = [
                        Some(&output.file),
                        output.model.as_ref(),
                        output.pieces.as_ref(),
                    ];
                    let files = files.into_iter().flatten();
                    let damaged = files.filter(|it| !place.has_size_of(build, it));
                    let known = plan.damaged.len();
                    plan.damaged.extend(damaged.cloned());
                    match plan.damaged.len() == known {
                        true => State::Same,
                        false => State::Changed,
                    }
                }
                Some(_) => State::Changed,
            };
            // After a build that was stopped too: what is there is taken away.
            if output.pieces.is_none() && before.outputs.contains_key(&output.id) {
                let file = pieces_file(&output.id);
                plan.pieces_gone.extend(place.has(&file).then_some(file));
            }
            plan.outputs.push(Planned {
                id: output.id.clone(),
                name: output.name.clone(),
                source: output.source.clone(),
                variant: output.variant.clone(),
                wanted: wanted[at],
                has_choice: output.is_whole,
                why,
                needed_by: by.map(|it| it.id.clone()).collect(),
                state,
                pieces: output.pieces.clone(),
                work: output.work,
            });
        }
        plan.left = choices.left(place.root(), &met, &held);
        if outputs.is_empty() {
            // No model is asked for: the build is refused, and the one of before loses nothing.
            return Ok(plan);
        }
        // With what is stopped among them: whichever way it is settled, the others are as said.
        let gone = before
            .ids
            .iter()
            .filter(|id| !ranks.contains_key(id.as_str()));
        plan.gone = gone.cloned().collect();
        // After one that was stopped, nobody can tell.
        if before.is_whole {
            let looks = looks_in(build);
            plan.worn = worn(&before, &looks);
            let pictures = looks.iter().filter(|(look, said)| {
                look.0 == "pictures" && before.looks.get(*look) == Some(*said)
            });
            let pictures = pictures.filter_map(|(_, said)| said["file"].as_str());
            let damaged = pictures.filter(|it| !place.has_size_of(build, it));
            plan.damaged.extend(damaged.map(str::to_owned));
            if !place.has_ignored() {
                plan.damaged.push(IGNORED.to_owned());
            }
            plan.damaged.sort();
        }
        plan.shared = shared(place, &before, outputs);
        plan.parts = place.parts_since(&before, build);
        let made: HashSet<&str> = plan.outputs.iter().map(|it| it.id.as_str()).collect();
        plan.parts.retain(|it| made.contains(it.output.as_str()));
        plan.rests_alone = place.rests_alone(&before, build);
        plan.rests_alone.retain(|it| made.contains(it.as_str()));
        Ok(plan)
    }
}

impl Needer {
    fn of(output: &Output) -> Self {
        Self {
            id: output.id.clone(),
            name: output.name.clone(),
            source: output.source.clone(),
        }
    }
}

/// The materials and the pictures of a build.
fn looks_in(build: &Build) -> LooksOf {
    match serde_json::from_slice(&build.index) {
        Ok(Value::Object(index)) => looks_of(&index),
        _ => LooksOf::new(),
    }
}

/// The materials and the pictures that were in the last build, and that are others now.
fn worn(before: &Before, now: &LooksOf) -> Vec<String> {
    let changed = now.iter().filter(|(look, said)| {
        let was = before.looks.get(*look);
        was.is_some_and(|was| was != *said)
    });
    let changed: BTreeSet<String> = changed.map(|((_, id), _)| id.clone()).collect();
    changed.into_iter().collect()
}

/// For each output, those of what places it that are met there.
type Goes<'a> = BTreeMap<&'a str, BTreeMap<&'a str, BTreeSet<&'a str>>>;

/// The outputs of the last build that are now several, or that are now one. What places them is followed by
/// its nodes, which keep their identities. After a build that was stopped, its descriptions may be of two
/// builds: nothing is said.
fn shared(place: &Place, before: &Before, outputs: &[Output]) -> Vec<Shared> {
    if !before.is_whole {
        return Vec::new();
    }
    // From an output of before to those of now, and back.
    let (mut parted, mut joined): (Goes, Goes) = (Goes::new(), Goes::new());
    for output in outputs {
        let id = output.id.as_str();
        let Some(was) = before.outputs.get(id) else {
            continue;
        };
        if output.is_asked {
            // Nothing places it there, and it stays.
            parted.entry(id).or_default().entry(id).or_default();
            joined.entry(id).or_default().entry(id).or_default();
        }
        let described = match was.content == output.content {
            true => None,
            false => match place.description(&was.file) {
                Some(described) => Some(described),
                None => continue,
            },
        };
        let nodes = described.as_ref().and_then(|it| it["nodes"].as_array());
        let nodes = nodes.into_iter().flatten();
        let nodes: HashMap<&str, &str> = nodes
            .filter_map(|it| Some((it["id"].as_str()?, it["output"].as_str()?)))
            .collect();
        for (node, now) in &output.places {
            let old = match &described {
                None => Some(now.as_str()),
                Some(_) => nodes.get(node.as_str()).copied(),
            };
            let old = old.and_then(|old| before.outputs.get_key_value(old));
            let Some((old, _)) = old else {
                continue;
            };
            // Another model in the place of the first is no part of it.
            if model_of(old) == model_of(now) {
                let (old, now) = (old.as_str(), now.as_str());
                parted
                    .entry(old)
                    .or_default()
                    .entry(now)
                    .or_default()
                    .insert(id);
                joined
                    .entry(now)
                    .or_default()
                    .entry(old)
                    .or_default()
                    .insert(id);
            }
        }
    }

    let several = |goes: Goes, is_parted: bool| {
        let several = goes.into_iter().filter(|(_, others)| others.len() > 1);
        let several = several.map(move |(one, others)| {
            let who = others.iter().flat_map(|(other, all)| {
                let now = if is_parted { *other } else { one };
                all.iter().map(move |by| ((*by).to_owned(), now.to_owned()))
            });
            let who: BTreeSet<(String, String)> = who.collect();
            let others: Vec<String> = others.keys().map(|it| (*it).to_owned()).collect();
            let one = vec![one.to_owned()];
            let (before, now) = if is_parted {
                (one, others)
            } else {
                (others, one)
            };
            Shared {
                before,
                now,
                who: who.into_iter().collect(),
            }
        });
        several.collect::<Vec<_>>()
    };
    let mut shared = several(parted, true);
    shared.extend(several(joined, false));
    shared
}

/// The identity of the model of an output, without its variant, its settings nor its mirror: two outputs are
/// parts of one model when it is the same, and two models that one script holds have two. See `Source::key`.
fn model_of(id: &str) -> &str {
    id.split(['~', '#']).next().unwrap_or(id)
}
