//! `ka variants give`: what the window does in one click. The variants of a model that is not there any
//! more go to another one with what is tried on it, or what was set on a part that is gone goes to one that
//! is there.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::slice;

use clap::Args;
use kassets_core::changes::{Changes, Giving, Known, Places, Target};
use kassets_core::exports::Numbers;
use kassets_core::scripts::is_script;
use kassets_core::solids::grouped;
use kassets_core::trials::Trials;
use kassets_core::variants::{GiveError, Given, Holder, Summary, VARIANTS, VariantError};
use kassets_core::{Limits, Model, is_model};
use kassets_script::{Instead, Made, Setting, Sleeping, Unmet, Untried, nearest};
use serde::Serialize;

use crate::asked::{Asked, Making};
use crate::ending;
use crate::inspect;
use crate::named::{ENDING, typed_path};
use crate::output::{self, Code, Failure, shown};
use crate::script::Script;
use crate::size::gone;
use crate::tried::{About, changed_in_words};
use crate::variants::{Listing, Part, Project, Unread, failed, lost_of, trials, warn};

#[derive(Args)]
pub struct Give {
    /// The model that is not there any more. With a part, the one that lost it
    model: PathBuf,
    /// The model that takes its variants, and what is tried on it [default: the one of the project that is the same, when it is
    /// the only one]
    #[arg(value_name = "OTHER MODEL", conflicts_with_all = ["object", "material"])]
    to: Option<PathBuf>,
    /// An object that the model does not have any more, and the one that takes what was set on it, as
    /// `inspect` names them
    #[arg(long, num_args = 2, value_names = ["GONE", "NEW"])]
    object: Option<Vec<String>>,
    /// The same for a material. With `--object`, the one of that object alone
    #[arg(long, num_args = 2, value_names = ["GONE", "NEW"])]
    material: Option<Vec<String>>,
}

#[derive(Serialize)]
struct Done {
    /// `written` or `unchanged`.
    action: &'static str,
    /// The model whose variants say it now, said as `folder` is.
    model: String,
    /// The files of the variants that were written, said as `folder` is.
    files: Vec<String>,
    /// How many trials were.
    trials: usize,
    /// Whether a trial stays with the model that is gone: the other has its own.
    has_stayed: bool,
    /// Each thing that was tried on the model that is gone and that went to the other one.
    tried: Vec<Became>,
    /// The files that are not understood, and were left.
    left: Vec<Unread>,
    #[serde(flatten)]
    listing: Listing,
}

/// One thing that was tried on a model that is gone, and that went to the other one.
#[derive(Serialize)]
struct Became {
    /// The file of the variant that it was tried on, without `.toml`. None for the model as opened.
    variant: Option<String>,
    what: String,
    /// Why the other one does not take it as it is now. None when it does, and when it could not be told.
    waits: Option<String>,
}

pub fn run(asked: &Give, project: &Project, json: bool) -> Result<Code, Failure> {
    let trials = trials();
    let trials = trials.ok_or_else(|| Failure::usage("neither XDG_STATE_HOME nor HOME"))?;
    let (given, model, tried) = match (&asked.object, &asked.material) {
        (None, None) => asked.give_model(project, &trials)?,
        (object, material) => {
            let targets = targets(object.as_deref(), material.as_deref())?;
            (
                asked.give_part(project, &trials, &targets)?,
                real_of(&asked.model)?,
                Vec::new(),
            )
        }
    };
    let listing = project.list()?;
    warn(&listing);
    let kept = given.holders.iter().filter_map(|holder| match holder {
        Holder::Variant(file) => Some(project.said(file)),
        Holder::Trial(_) => None,
    });
    let files: Vec<String> = kept.collect();
    let how = match given.stayed.is_empty() {
        true => Vec::new(),
        false => how_to_end(project, &model, &given.stayed),
    };
    let done = Done {
        action: match given.holders.is_empty() {
            true => "unchanged",
            false => "written",
        },
        model: project.by_folder(model),
        trials: given.holders.len() - files.len(),
        files,
        has_stayed: !given.stayed.is_empty(),
        tried,
        left: project.unread(given.unread),
        listing,
    };
    if done.has_stayed {
        let what = format!(
            "what was tried on {} stays with the one that is gone: this one has its own",
            on(&given.stayed)
        );
        // The commands each on a line, where they are pasted from.
        for line in [what].into_iter().chain(how) {
            output::message_line("warning", Some(&done.model), Some("trial"), &line);
        }
    }
    if json {
        return Ok(output::print_document(&done, Code::Done));
    }
    Ok(output::print(&text(&done), Code::Done))
}

impl Give {
    fn give_model(
        &self,
        project: &Project,
        trials: &Trials,
    ) -> Result<(Given, PathBuf, Vec<Became>), Failure> {
        let from = real_of(&self.model)?;
        let unreadable = |why: VariantError| failed(&self.model, &why, "unreadable");
        let listed = project.variants.list().map_err(unreadable)?;
        let one = listed.variants.iter().find(|it| it.model == from);
        let all = project.variants.all_changes(trials, &from);
        let all = all.map_err(unreadable)?;
        let tried = all.holders.into_iter().zip(all.changes);
        let tried = tried.filter_map(|(holder, changes)| match holder {
            Holder::Trial(variant) => Some((variant, changes)),
            Holder::Variant(_) => None,
        });
        let mut tried: Vec<Tried> = tried.collect();
        let kept = project.variants.root().join(VARIANTS);
        let is_trial = |file: &Path| !file.starts_with(&kept);
        if one.is_none() && tried.is_empty() {
            let mut unread = all.unread.iter();
            if let Some((file, why)) = unread.find(|(file, _)| is_trial(file)) {
                return Err(failed(file, why, "unreadable"));
            }
            let what = "the project keeps no variant of it, and nothing is tried on it";
            let lost = lost(project, trials, &listed.variants, &from);
            let lines: Vec<String> = [what.to_owned()].into_iter().chain(lost).collect();
            let failure = Failure::usage_of(&self.model, lines.join(". "));
            // A line for each model that is gone, on the error output.
            return Err(match lines.len() {
                1 => failure,
                _ => failure.said_by(lines),
            });
        }
        let is_there = match one {
            Some(one) => one.is_there,
            // One of before that became a helper finds nothing of it any more.
            None => from.is_file() && (is_model(&from) || is_script(&from)),
        };
        if is_there {
            let what = "it is there: only the variants of a model that is gone are given, and what is \
                        tried on it";
            return Err(Failure::usage_of(&self.model, what));
        }
        let to = match &self.to {
            Some(to) => {
                fs::canonicalize(to).map_err(|error| Failure::unreadable(to, error.to_string()))?
            }
            None if one.is_none() => {
                let what = "give the model that takes what is tried on it";
                return Err(Failure::usage_of(&self.model, what));
            }
            None => {
                let mut found: Vec<PathBuf> = Vec::new();
                let is_cut = project
                    .variants
                    .find_moved(&listed, &mut Numbers::default(), |it| {
                        found.extend(it.filter(|it| it.gone == from).map(|it| it.model));
                        ControlFlow::Continue(())
                    });
                found.sort();
                found.dedup();
                self.only(project, found, is_cut)?
            }
        };

        let given = project.variants.give_model(trials, &from, &to);
        let given = given.map_err(refused)?;
        if given.holders.is_empty() && !given.stayed.is_empty() {
            let what = format!(
                "something is tried on {} already: keep it or give it up, then give again",
                on(&given.stayed)
            );
            let how = how_to_end(project, &to, &given.stayed);
            let to = project.by_folder(to);
            let lines: Vec<String> = [what].into_iter().chain(how).collect();
            // The commands each on a line of the error output, where they are pasted from.
            let failure = Failure::usage_of(Path::new(&to), lines.join(". "));
            return Err(failure.said_by(lines));
        }
        for (file, why) in given.unread.iter().filter(|(file, _)| is_trial(file)) {
            let file = file.to_string_lossy();
            output::message_line("warning", Some(&file), Some("trial"), &why.to_string());
        }
        for (file, wrong) in &given.wrong {
            let file = file.to_string_lossy();
            for wrong in wrong {
                output::message_line("warning", Some(&file), Some("trial"), &wrong.to_string());
            }
        }
        tried.retain(|(variant, _)| given.holders.contains(&Holder::Trial(variant.clone())));
        let became = self.became(project, &to, &tried);
        Ok((given, to, became))
    }

    /// What is said of each thing that was tried, once it is given. What cannot be told is a warning, as
    /// nothing depends on it.
    fn became(&self, project: &Project, to: &Path, tried: &[Tried]) -> Vec<Became> {
        if tried.is_empty() {
            return Vec::new();
        }
        let said = project.by_folder(to.to_owned());
        let warn = |what: &str| output::message_line("warning", Some(&said), Some("trial"), what);

        let pictures = tried.iter().flat_map(|(_, changes)| changes.pictures());
        for picture in pictures.collect::<BTreeSet<_>>() {
            if picture.locate(&project.folder).is_err() {
                let file = project.by_folder(project.folder.root().join(picture.path()));
                warn(&format!("a picture that is tried is not there: {file}"));
            }
        }

        let taker = match &self.to {
            // Only a script that is named may run.
            None if is_script(to) => {
                warn(&format!(
                    "a script that is not named is not run, so what waits is not told: \
                     `ka inspect {said} --trial` tells it, with `--variant` for a variant"
                ));
                None
            }
            named => match Taker::open(named.as_deref().unwrap_or(to)) {
                Ok(taker) => Some(taker),
                Err(why) => {
                    warn(&format!("what waits cannot be told: {}", in_a_line(why)));
                    None
                }
            },
        };
        if taker.is_some() && tried.len() > MOST_JUDGED {
            warn(&format!(
                "{MOST_JUDGED} of the {} trials were looked at: what waits in the others is not told",
                grouped(tried.len() as u64)
            ));
        }
        let mut became = Vec::new();
        for (rank, (variant, changes)) in tried.iter().enumerate() {
            let waits = match &taker {
                Some(taker) if rank < MOST_JUDGED => taker.judge(changes),
                _ => Ok(Waits::default()),
            };
            let waits = waits.unwrap_or_else(|why| {
                let on = on(slice::from_ref(variant));
                let why = in_a_line(why);
                warn(&format!(
                    "what waits of what is tried on {on} cannot be told: {why}"
                ));
                Waits::default()
            });
            let told = in_words(changes, &waits).into_iter();
            became.extend(told.map(|(what, waits)| Became {
                variant: variant.clone(),
                what,
                waits,
            }));
        }
        became
    }

    /// The one model that is the same. It is never chosen among several.
    fn only(
        &self,
        project: &Project,
        mut found: Vec<PathBuf>,
        is_cut: bool,
    ) -> Result<PathBuf, Failure> {
        let what = match found.len() {
            1 => return Ok(found.remove(0)),
            0 if is_cut => {
                "no model that was looked at is the same, and some were not: give the one that takes \
                 its variants"
                    .to_owned()
            }
            0 => {
                "no model of the project is the same: give the one that takes its variants".to_owned()
            }
            many => {
                let some = found.into_iter().take(MOST_TOLD);
                let some: Vec<String> = some.map(|path| project.by_folder(path)).collect();
                let some = some.join(" or ");
                format!("{} models are the same: give the one that takes its variants, {some}", grouped(many as u64))
            }
        };
        Err(Failure::usage_of(&self.model, what))
    }

    fn give_part(
        &self,
        project: &Project,
        trials: &Trials,
        (from, to): &(Target, Target),
    ) -> Result<Given, Failure> {
        let model = self.model.as_path();
        let asked = Asked {
            model,
            folder: None,
            making: &Making::default(),
            variant: None,
            trial: false,
        };
        // Naming a script is asking for it to run.
        let script = is_script(model).then(|| Script::named(model, None));
        let script = script.transpose()?;
        let opened = match &script {
            Some(script) => asked.open_script(script)?,
            None => asked.open(&Limits::default())?,
        };
        let places = Places::of(&opened.reading.model);
        let said = |target: &Target| Part::from(target).words();
        let Some(giving) = Giving::new(&places, from, to) else {
            let what = match places.has(from) {
                true => format!("it has {}: nothing is given of what is there", said(from)),
                false => format!("it does not have {}", said(to)),
            };
            return Err(Failure::usage_of(model, what));
        };
        if let Some(script) = &script {
            let all = project.variants.all_changes(trials, &opened.real);
            let all = all.map_err(|why| failed(model, &why, "unreadable"))?;
            let mut sleeping = Sleeping::default();
            let mut known = all
                .changes
                .iter()
                .map(|changes| script.known(&mut sleeping, &places, changes));
            if known.any(|known| known.has(from)) {
                let what = format!(
                    "other settings may bring {} back: it is not gone",
                    said(from)
                );
                return Err(Failure::usage_of(model, what));
            }
        }
        let given = project.variants.give_part(trials, &opened.real, &giving);
        given.map_err(refused)
    }
}

/// What is tried on a variant, by the name of its file without `.toml`, or on the model as opened.
type Tried = (Option<String>, Changes);

/// How many trials are judged: a script is run for each.
const MOST_JUDGED: usize = 20;

/// Of a part that a script does not give: other settings may bring it back.
const NOT_THERE: &str = "it is not there with these settings";

/// The model that takes what was tried on another one.
enum Taker {
    File(Box<Model>),
    Script(Box<Script>),
}

/// Why a model does not take some of what is tried on it.
#[derive(Default)]
struct Waits {
    settings: BTreeMap<String, String>,
    /// All that is tried on a piece, by its key.
    pieces: BTreeMap<String, String>,
    /// One setting of a piece, or its variant for None.
    of_pieces: BTreeMap<(String, Option<String>), String>,
    places: BTreeMap<Target, String>,
}

impl Taker {
    /// `model` was named: when it is a script, it is asked to run.
    fn open(model: &Path) -> Result<Self, Failure> {
        if is_script(model) {
            return Ok(Self::Script(Box::new(Script::named(model, None)?)));
        }
        let (folder, real) = inspect::open(model, None)?;
        let (reading, _) = inspect::read(&folder, model, &real, &Limits::default())?;
        Ok(Self::File(Box::new(reading.model)))
    }

    /// A script is run once, with these changes.
    fn judge(&self, changes: &Changes) -> Result<Waits, Failure> {
        let mut waits = Waits::default();
        match self {
            Self::File(model) => {
                for (name, _) in changes.choices().iter() {
                    let why = "a file has no setting".to_owned();
                    waits.settings.insert(name.to_owned(), why);
                }
                waits.add_lost(model, changes, "the model does not have it");
                for key in changes.placed().keys() {
                    let why = "a file has no part that is made with other settings".to_owned();
                    waits.pieces.insert(key.clone(), why);
                }
            }
            Self::Script(script) => {
                let asked = kassets_script::Asked {
                    kept: changes.choices().clone(),
                    placed: Instead::of_trial(changes.placed()),
                    ..kassets_script::Asked::default()
                };
                let made = script.run(&asked);
                let (made, _) = made.map_err(|error| script.failure(error))?;
                waits.add_unmet(&made);
                waits.add_lost(&made.reading.model, changes, NOT_THERE);
            }
        }
        Ok(waits)
    }
}

impl Waits {
    /// What the scripts do not take of the settings, and of what is tried on the pieces.
    fn add_unmet(&mut self, made: &Made) {
        for unmet in &made.unmet {
            let settings = made.settings.iter().map(|it| &it.setting);
            let why = why_unmet(settings, unmet);
            self.settings.insert(unmet.name.clone(), why);
        }
        for (key, came) in &made.tried {
            let why = match came {
                Ok(again) => {
                    for unmet in &again.unmet {
                        let why = why_unmet(again.tried.settings.iter(), unmet);
                        let setting = (key.clone(), Some(unmet.name.clone()));
                        self.of_pieces.insert(setting, why);
                    }
                    if let Some(why) = &again.unworn {
                        self.of_pieces.insert((key.clone(), None), why.clone());
                    }
                    continue;
                }
                Err(Untried::Itself) => "it is the model itself",
                Err(Untried::NotGiven) => "it was not given by :make",
                Err(Untried::NotThere(_)) => NOT_THERE,
            };
            self.pieces.insert(key.clone(), why.to_owned());
        }
    }

    /// What is tried on parts that the model does not have.
    fn add_lost(&mut self, model: &Model, changes: &Changes, why: &str) {
        for lost in lost_of(model, &Places::of(model), &Known::default(), changes) {
            let mut why = why.to_owned();
            if let Some(likely) = lost.likely.first() {
                why.push_str(&format!("; it may be {}", Part::from(&likely.part).words()));
            }
            for set in lost.set.values() {
                let places = set.iter().map(|(target, _)| (target.clone(), why.clone()));
                self.places.extend(places);
                let pieces = set.placed().keys().map(|key| (key.clone(), why.clone()));
                self.pieces.extend(pieces);
            }
        }
    }
}

/// Without the value that is used in its place, which is of no use here.
fn why_unmet<'a>(mut settings: impl Iterator<Item = &'a Setting>, unmet: &Unmet) -> String {
    let setting = settings.find(|it| it.name == unmet.name);
    let why = setting.and_then(|it| it.refuses(&unmet.value));
    why.unwrap_or_else(|| unmet.what.clone())
}

/// Each thing that is tried, as `inspect` and `place` tell them, and why it waits when it does.
fn in_words(changes: &Changes, waits: &Waits) -> Vec<(String, Option<String>)> {
    let all = changed_in_words(&Changes::default(), changes).into_iter();
    let all = all.map(|(about, what)| {
        let why = match about {
            About::Setting(name) => waits.settings.get(&name),
            About::Piece(key, setting) => {
                let why = waits.of_pieces.get(&(key.clone(), setting));
                why.or_else(|| waits.pieces.get(&key))
            }
            About::Place(target) => waits.places.get(&target),
        };
        (what, why.cloned())
    });
    all.collect()
}

/// The commands that end what is tried on `to` already, a line each. One of a variant that it does not have
/// is ended in the window: `--variant` would not find it.
fn how_to_end(project: &Project, to: &Path, stayed: &[Option<String>]) -> Vec<String> {
    let listed = project.variants.of_model(to).map(|it| it.variants);
    let variants = listed.unwrap_or_default();
    let has = |trial: &Option<String>| {
        let mut files = variants.iter().map(|it| &it.file);
        trial.as_ref().is_none_or(|file| files.any(|it| it == file))
    };
    let (ended, left): (Vec<_>, Vec<_>) = stayed.iter().cloned().partition(has);
    let said = project.by_folder(to.to_owned());
    let mut lines = ending::commands(project, Path::new(&said), &ended);
    if !left.is_empty() {
        lines.push(format!(
            "what is tried on {} is ended in the window: this one does not have that variant",
            on(&left)
        ));
    }
    lines
}

/// What some trials are on, in words.
fn on(trials: &[Option<String>]) -> String {
    let all = trials.iter().map(|variant| match variant {
        None => "it".to_owned(),
        Some(file) => format!("its variant {file}{ENDING}"),
    });
    all.collect::<Vec<_>>().join(" and on ")
}

/// Why something could not be done, with where it is, for the line of a warning.
fn in_a_line(why: Failure) -> String {
    let why = why.into_error();
    match why.place().as_str() {
        "" => why.message().to_owned(),
        place => format!("{place}: {}", why.message()),
    }
}

/// How many models a message says.
const MOST_TOLD: usize = 4;

/// The models that are not there any more that are said, at most.
const MOST_LOST: usize = 5;

/// What the project keeps for models that are not there any more, a line for each: whoever renamed a model may ask
/// for the new one alone. The one whose name is near that of `to` comes first, with the command that gives it to `to`;
/// one line says how to give the others. Nothing else is guessed.
fn lost(project: &Project, trials: &Trials, variants: &[Summary], to: &Path) -> Vec<String> {
    let tried = trials.list(&project.folder).map(|it| it.models);
    let tried = tried.unwrap_or_default();
    // By model: the names of its variants, and how many trials.
    let mut lost: BTreeMap<&Path, (Vec<&str>, usize)> = BTreeMap::new();
    for variant in variants.iter().filter(|it| !it.is_there) {
        let (names, _) = lost.entry(&variant.model).or_default();
        names.push(&variant.name);
    }
    for trial in tried.iter().filter(|it| !it.is_there) {
        lost.entry(&trial.path).or_default().1 += 1;
    }
    let mut lost: Vec<_> = lost.into_iter().collect();
    let stem = |path: &Path| {
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    let stems: Vec<String> = lost.iter().map(|(model, _)| stem(model)).collect();
    let near = nearest(&stem(to), stems.iter().map(String::as_str));
    let near = near.and_then(|near| stems.iter().position(|it| it == near));
    if let Some(at) = near {
        let first = lost.remove(at);
        lost.insert(0, first);
    }
    let to = match to.is_file() {
        true => typed_path(Path::new(&project.by_folder(to.to_owned()))),
        false => "<other model>".to_owned(),
    };
    // Without it, the command reads the variants of the project of the current folder.
    let folder = project
        .given
        .map(|it| format!(" --folder {}", typed_path(it)));
    let folder = folder.unwrap_or_default();
    let (all, more) = (lost.len(), lost.len().saturating_sub(MOST_LOST));
    let lost = lost.into_iter().take(MOST_LOST).enumerate();
    let lines = lost.map(|(rank, (model, (names, count)))| {
        let mut kept: Vec<String> = names.into_iter().map(str::to_owned).collect();
        match count {
            0 => {}
            1 => kept.push("a trial".to_owned()),
            many => kept.push(format!("{} trials", grouped(many as u64))),
        }
        let is = match kept.len() == 1 && count < 2 {
            true => "is",
            false => "are",
        };
        let kept = match kept.split_last() {
            Some((last, [])) => last.clone(),
            Some((last, first)) => format!("{} and {last}", first.join(", ")),
            None => String::new(),
        };
        let model = project.by_folder(model.to_owned());
        let line = format!("{kept} {is} for {model}, which is not there");
        match rank == 0 && near.is_some() {
            true => {
                let old = typed_path(Path::new(&model));
                format!("{line}: ka variants give {old} {to}{folder}")
            }
            false => line,
        }
    });
    let mut lines: Vec<String> = lines.collect();
    if more > 0 {
        lines.push(format!("and {} more", grouped(more as u64)));
    }
    if all > usize::from(near.is_some()) {
        let how = format!(
            "to give what is kept for one of them: ka variants give <the old name> {to}{folder}"
        );
        lines.push(how);
    }
    lines
}

/// The real path of a model, there or not.
pub(crate) fn real_of(model: &Path) -> Result<PathBuf, Failure> {
    let real = fs::canonicalize(model);
    real.or_else(|error| gone(model).ok_or(error))
        .map_err(|error| Failure::unreadable(model, error.to_string()))
}

/// The part that is gone, and the one that takes what was set on it.
fn targets(
    object: Option<&[String]>,
    material: Option<&[String]>,
) -> Result<(Target, Target), Failure> {
    let both = |names: Option<&[String]>| match names {
        None => Ok([None, None]),
        Some([from, to]) => Ok([Some(from.clone()), Some(to.clone())]),
        Some(_) => Err(Failure::usage("one part is given at a time")),
    };
    let ([object, new_object], [material, new_material]) = (both(object)?, both(material)?);
    let target = |object: Option<String>, material: Option<String>| match (object, material) {
        (Some(object), Some(material)) => Target::MaterialOf { object, material },
        (Some(object), None) => Target::Object(object),
        (None, material) => Target::Material(material.unwrap_or_default()),
    };
    Ok((target(object, material), target(new_object, new_material)))
}

fn refused(why: GiveError) -> Failure {
    match why {
        GiveError::Model(why) => Failure::usage(format!("the model that takes them: {why}")),
        GiveError::Files(why) => failed(Path::new("kassets/variants"), &why, "unreadable"),
        GiveError::File(file, why) => failed(&file, &why, "unwritable"),
        GiveError::Half { ref file, .. } => {
            let file = file.clone();
            Failure::of_kind(Code::Unreadable, "unwritable", Some(&file), why.to_string())
        }
    }
}

fn text(done: &Done) -> String {
    if done.action == "unchanged" {
        return "nothing to change\n".to_owned();
    }
    let count = |count: usize, what: &str| match count {
        0 => None,
        1 => Some(format!("1 {what}")),
        many => Some(format!("{} {what}s", grouped(many as u64))),
    };
    let counts = [
        count(done.files.len(), "variant"),
        count(done.trials, "trial"),
    ];
    let counts: Vec<String> = counts.into_iter().flatten().collect();
    let mut text = format!("{}: {}\n", shown(&done.model), counts.join(", "));
    for file in &done.files {
        text.push_str(&format!("{}: {}\n", done.action, shown(file)));
    }
    for it in &done.tried {
        let word = if it.waits.is_some() { "waits" } else { "given" };
        let on = it.variant.iter().map(|file| format!("{file}{ENDING}"));
        let said = on.chain([it.what.clone()]).chain(it.waits.clone());
        let said = said.collect::<Vec<_>>().join(": ");
        text.push_str(&format!("{word}: {}\n", shown(&said)));
    }
    text
}
