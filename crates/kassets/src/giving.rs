//! `ka variants give`: what the window does in one click. The variants of a model that is not there any
//! more go to another one with what is tried on it, or what was set on a part that is gone goes to one that
//! is there.

use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use clap::Args;
use kassets_core::changes::{
    Changes, Choices, Giving, Known, PieceTried, Places, Target, TriedVariant,
};
use kassets_core::exports::Numbers;
use kassets_core::scripts::is_script;
use kassets_core::solids::grouped;
use kassets_core::trials::Trials;
use kassets_core::variants::{GiveError, Given, Holder, Staying, VARIANTS, VariantError};
use kassets_core::{Limits, Model, is_model};
use kassets_script::{Instead, Setting, Sleeping, Unmet, Untried};
use serde::Serialize;

use crate::asked::{Asked, Making};
use crate::inspect;
use crate::named::ENDING;
use crate::output::{self, Code, Failure, shown};
use crate::script::{Script, typed};
use crate::size::gone;
use crate::tried::{kept_in_words, set_in_words};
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
    /// Whether what was tried on the model as opened stays with the one that is gone: the other has its
    /// own.
    has_stayed: bool,
    /// What became of each thing that was tried on the model that is gone.
    tried: Vec<Became>,
    /// The files that are not understood, and were left.
    left: Vec<Unread>,
    #[serde(flatten)]
    listing: Listing,
}

/// One thing that was tried on a model that is gone.
#[derive(Serialize)]
struct Became {
    /// The file of the variant that it was tried on, without `.toml`. None for the model as opened.
    variant: Option<String>,
    what: String,
    /// Why it stays with the model that is gone. None for what went to the other one.
    stays: Option<String>,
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
        let what = "what was tried on the model as opened stays with the one that is gone: this one has \
                    its own";
        output::message_line("warning", Some(&done.model), Some("trial"), what);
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
        let tried: Vec<(Option<String>, Changes)> = tried.collect();
        let kept = project.variants.root().join(VARIANTS);
        let is_trial = |file: &Path| !file.starts_with(&kept);
        if one.is_none() && tried.is_empty() {
            let mut unread = all.unread.iter();
            if let Some((file, why)) = unread.find(|(file, _)| is_trial(file)) {
                return Err(failed(file, why, "unreadable"));
            }
            let what = "the project keeps no variant of it, and nothing is tried on it";
            return Err(Failure::usage_of(&self.model, what));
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

        // Before it runs: a link may lead anywhere.
        if !to.starts_with(project.variants.root()) {
            let what = "the model that takes them is not in the project";
            return Err(Failure::usage_of(&to, what));
        }
        let (mut became, mut staying) = (Vec::new(), Staying::new());
        if !tried.is_empty() {
            // Only a script that is named may run.
            if self.to.is_none() && is_script(&to) {
                let to = project.by_folder(to);
                let what = format!(
                    "something is tried on it, and {to} has to run to say what goes with it: name it too"
                );
                return Err(Failure::usage_of(&self.model, what));
            }
            let taker = Taker::open(self.to.as_deref().unwrap_or(&to))?;
            for (variant, changes) in tried {
                let (left, told) = taker.judge(&changes)?;
                became.extend(told.into_iter().map(|(what, stays)| Became {
                    variant: variant.clone(),
                    what,
                    stays,
                }));
                if !left.is_empty() {
                    staying.insert(variant, left);
                }
            }
        }
        let given = project.variants.give_model(trials, &from, &to, &staying);
        let given = given.map_err(refused)?;
        if given.holders.is_empty() && !given.stayed.is_empty() {
            let on = given.stayed.iter().map(|variant| match variant {
                None => "it".to_owned(),
                Some(file) => format!("its variant {file}{ENDING}"),
            });
            let what = format!(
                "something is tried on {} already: end it in the window, with `Keep` or by undoing it, \
                 then give again",
                on.collect::<Vec<_>>().join(" and on ")
            );
            let to = project.by_folder(to);
            return Err(Failure::usage_of(Path::new(&to), what));
        }
        for (file, why) in given.unread.iter().filter(|(file, _)| is_trial(file)) {
            let file = file.to_string_lossy();
            output::message_line("warning", Some(&file), Some("trial"), &why.to_string());
        }
        for wrong in given.wrong.iter().flat_map(|(_, wrong)| wrong) {
            let file = self.model.to_string_lossy();
            output::message_line("warning", Some(&file), Some("trial"), &wrong.to_string());
        }
        became.retain(|it| match it.stays {
            None => given.holders.contains(&Holder::Trial(it.variant.clone())),
            Some(_) => !given.stayed.contains(&it.variant),
        });
        Ok((given, to, became))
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

/// The model that takes what was tried on another one.
enum Taker {
    File(Box<Model>),
    Script(Box<Script>),
}

/// Some of what is tried, and why a model does not take it. Only the names count.
type Refused = (Changes, String);

/// A thing that is tried, in words, and why it stays when it does.
type Told = (String, Option<String>);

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

    /// What it does not take of what is tried, and what is said of each thing.
    fn judge(&self, changes: &Changes) -> Result<(Changes, Vec<Told>), Failure> {
        let mut goes = changes.clone();
        let mut stays: Vec<Told> = Vec::new();
        // Without a setting that stays, a script makes another model, which may miss other parts.
        loop {
            let refused = match self {
                Self::File(model) => refused_by_file(model, &goes),
                Self::Script(script) => refused_by_script(script, &goes)?,
            };
            if refused.is_empty() {
                break;
            }
            for (names, why) in refused {
                let out = goes.take_out(&names);
                let out = in_words(&out).into_iter();
                stays.extend(out.map(|what| (what, Some(why.clone()))));
            }
        }
        let mut left = changes.clone();
        left.take_out(&goes);
        let goes = in_words(&goes).into_iter().map(|what| (what, None));
        Ok((left, goes.chain(stays).collect()))
    }
}

/// A file has no setting, and no piece that `:make` gave.
fn refused_by_file(model: &Model, changes: &Changes) -> Vec<Refused> {
    let mut refused = Vec::new();
    if !changes.choices().is_empty() {
        let mut names = Changes::default();
        names.put_choices(changes.choices().clone());
        refused.push((names, "a file has no setting".to_owned()));
    }
    if !changes.placed().is_empty() {
        let names = Changes::default().with_placed(changes.placed());
        let why = "a file has no part that is made with other settings";
        refused.push((names, why.to_owned()));
    }
    let places = Places::of(model);
    refused.extend(refused_parts(model, &places, &Known::default(), changes));
    refused
}

fn refused_by_script(script: &Script, changes: &Changes) -> Result<Vec<Refused>, Failure> {
    let asked = kassets_script::Asked {
        kept: changes.choices().clone(),
        placed: Instead::of_trial(changes.placed()),
        ..kassets_script::Asked::default()
    };
    let made = script.run(&asked);
    let (made, _) = made.map_err(|error| script.failure(error))?;
    let mut refused = Vec::new();
    for unmet in &made.unmet {
        let mut names = Changes::default();
        names.put_choices(choice_of(unmet));
        let settings = made.settings.iter().map(|it| &it.setting);
        refused.push((names, why_unmet(settings, unmet)));
    }
    for (key, came) in &made.tried {
        let mut stays = |tried: PieceTried, why: String| {
            let mut names = Changes::default();
            names.put_placed(key, tried);
            refused.push((names, why));
        };
        let all = || changes.placed().get(key).cloned().unwrap_or_default();
        match came {
            Ok(again) => {
                for unmet in &again.unmet {
                    let why = why_unmet(again.tried.settings.iter(), unmet);
                    stays(choice_of(unmet).into(), why);
                }
                if let Some(why) = &again.unworn {
                    // Whichever it is: only that there is one counts.
                    stays(TriedVariant::Without.into(), why.clone());
                }
            }
            Err(Untried::Itself) => stays(all(), "it is the model itself".to_owned()),
            Err(Untried::NotGiven) => stays(all(), "it was not given by :make".to_owned()),
            // It is told with the parts, unless other settings bring it back.
            Err(Untried::NotThere(_)) => {}
        }
    }
    let model = &made.reading.model;
    let places = Places::of(model);
    let known = script.known(&mut Sleeping::default(), &places, changes);
    refused.extend(refused_parts(model, &places, &known, changes));
    Ok(refused)
}

/// What is set on parts that the model does not have.
fn refused_parts(model: &Model, places: &Places, known: &Known, changes: &Changes) -> Vec<Refused> {
    let lost = lost_of(model, places, known, changes).into_iter();
    let refused = lost.map(|mut lost| {
        let mut why = "the model does not have it".to_owned();
        if let Some(likely) = lost.likely.first() {
            why.push_str(&format!("; it may be {}", Part::from(&likely.part).words()));
        }
        (lost.set.remove(&0).unwrap_or_default(), why)
    });
    refused.collect()
}

fn choice_of(unmet: &Unmet) -> Choices {
    let mut choices = Choices::default();
    choices.put(&unmet.name, Some(unmet.value.clone()), &[]);
    choices
}

/// Without the value that is used in its place, which is of no use here.
fn why_unmet<'a>(mut settings: impl Iterator<Item = &'a Setting>, unmet: &Unmet) -> String {
    let setting = settings.find(|it| it.name == unmet.name);
    let why = setting.and_then(|it| it.refuses(&unmet.value));
    why.unwrap_or_else(|| unmet.what.clone())
}

/// Each thing that is tried, as `inspect` and `place` tell them.
fn in_words(changes: &Changes) -> Vec<String> {
    let settings = changes.choices().iter();
    let settings = settings.map(|(name, value)| format!("{name} = {}", typed(value)));
    let pieces = changes.placed().iter();
    let pieces = pieces.map(|(key, tried)| format!("{key}: {}", kept_in_words(tried)));
    let places = changes.iter().map(|(target, set)| {
        let place = Part::from(target).words();
        match set_in_words(set, &changes.layers(target)).as_str() {
            "" => place,
            set => format!("{place}: {set}"),
        }
    });
    settings.chain(pieces).chain(places).collect()
}

/// How many models a message says.
const MOST_TOLD: usize = 4;

/// The real path of a model, there or not.
fn real_of(model: &Path) -> Result<PathBuf, Failure> {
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
    if done.action == "unchanged" && done.tried.is_empty() {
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
    let counts = match counts.is_empty() {
        true => "nothing goes to it".to_owned(),
        false => counts.join(", "),
    };
    let mut text = format!("{}: {counts}\n", shown(&done.model));
    for file in &done.files {
        text.push_str(&format!("{}: {}\n", done.action, shown(file)));
    }
    for it in &done.tried {
        let word = if it.stays.is_some() { "stays" } else { "given" };
        let on = it.variant.iter().map(|file| format!("{file}{ENDING}"));
        let said = on.chain([it.what.clone()]).chain(it.stays.clone());
        let said = said.collect::<Vec<_>>().join(": ");
        text.push_str(&format!("{word}: {}\n", shown(&said)));
    }
    text
}
