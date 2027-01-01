//! `ka variants keep` and `ka variants reset`: what is tried on a model ends as `Keep` ends it in the window, or as
//! `All as opened` and `All as kept` do.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use clap::Args;
use kassets_core::changes::Changes;
use kassets_core::scripts::is_script;
use kassets_core::trials::{Opened, TrialError, Trials};
use kassets_core::variants::{VARIANTS, Variant, VariantError, folded, name_of};
use serde::Serialize;

use crate::asked::{self, Asked, Making};
use crate::giving::real_of;
use crate::named::{ENDING, typed_path, word};
use crate::output::{self, Code, Failure, shown};
use crate::script::Script;
use crate::tried::{About, changed_in_words};
use crate::variants::{self, Listing, Project, failed, trials, warn};

#[derive(Args)]
pub struct Keep {
    /// The model, a file or a script
    model: PathBuf,
    /// The name of the variant that keeps it. Without it, with `--variant`, that variant is written over
    name: Option<String>,
    /// What is tried on this variant of the model, by its name or its file [default: on the model as opened]
    #[arg(long, value_name = "NAME OR FILE")]
    variant: Option<String>,
    /// Write over the variant of the model that has this name already
    #[arg(long, requires = "name")]
    replace: bool,
    /// With a script, the value of one of its settings, over what is tried, as `ka render --set` takes
    /// it. With any model, a zone: `zone.Seat={ object = "chair", steps = [{ region = [0, 0.45, 0.1] }],
    /// tint = "#3f6a8c" }`. It may be given several times
    #[arg(long = "set", value_name = "NAME=VALUE", value_parser = asked::setting)]
    settings: Vec<(String, String)>,
}

#[derive(Args)]
pub struct Reset {
    /// The model, a file or a script
    model: PathBuf,
    /// What is tried on this variant of the model, by its name or its file [default: on the model as opened]
    #[arg(long, value_name = "NAME OR FILE")]
    variant: Option<String>,
    /// Say what would be given up, and give up nothing
    #[arg(long)]
    check: bool,
}

/// Described in `docs/cli.md`.
#[derive(Serialize)]
struct GivenUp {
    /// `given_up`, `unchanged` or `checked`.
    action: &'static str,
    /// Said as `folder` is.
    model: String,
    /// The file of the variant, as `--variant` takes it. None for the model as opened.
    variant: Option<String>,
    /// Each thing that was tried, in words.
    tried: Vec<String>,
    #[serde(flatten)]
    listing: Listing,
}

/// What is tried and is not told otherwise, such as the order of zones.
const NOT_SAID: &str = "something that is not said in words: the window shows it";

/// What `keep` did besides writing the variant. Described in `docs/cli.md`.
#[derive(Serialize)]
pub struct Besides {
    /// The folders of the textures from outside the project that were copied in it, said as `folder` is.
    copied: Vec<String>,
    /// What stays tried on single pieces, in words.
    still_tried: Vec<String>,
    /// What the trial held and was not understood, as its warnings say it: the variant does not keep it.
    left_out: Vec<String>,
    /// What the variant that was written over said before, in words. Empty without `--replace`.
    replaced: Vec<String>,
    /// The settings that the variant keeps and its script does not have any more, in words.
    not_in_script: Vec<String>,
}

impl Besides {
    /// The lines of the text, after the variant.
    pub fn lines(&self) -> String {
        let copied = self
            .copied
            .iter()
            .map(|it| format!("copied: {}/\n", shown(it)));
        let tried = self.still_tried.iter();
        let tried = tried.map(|it| format!("still tried: {}\n", shown(it)));
        let replaced = self.replaced.iter();
        let replaced = replaced.map(|it| format!("it said: {}\n", shown(it)));
        let gone = self.not_in_script.iter();
        let gone = gone.map(|it| format!("not a setting of the script: {}\n", shown(it)));
        replaced.chain(gone).chain(copied).chain(tried).collect()
    }
}

/// What is tried on a model, or on one of its variants.
struct Trial {
    trials: Trials,
    /// The real path of the model, there or not.
    real: PathBuf,
    variant: Option<Variant>,
    opened: Opened,
}

impl Trial {
    /// A damaged trial is set aside, as the window does. With `is_check`, that is an error.
    fn open(
        project: &Project,
        model: &Path,
        variant: Option<&str>,
        is_check: bool,
    ) -> Result<Self, Failure> {
        let trials: Trials =
            trials().ok_or_else(|| Failure::usage("neither XDG_STATE_HOME nor HOME"))?;
        let real = real_of(model)?;
        let folder = &project.folder;
        let variant =
            variant.map(|given| variants::named(folder, model, &real, given, "--variant"));
        let variant = variant.transpose()?;
        let said = model.to_string_lossy();
        let warn = |what: &str| output::message_line("warning", Some(&said), Some("trial"), what);
        let opened = match &variant {
            Some(variant) => trials.open_on(folder, variant),
            None => variants::trial_of_model(&trials, folder, (model, &real), warn),
        };
        let opened = opened.map_err(|why| Failure::unreadable(model, why.to_string()))?;
        if let Some(aside) = &opened.set_aside {
            let what = format!("{}. It is set aside: {}", aside.why, aside.file.display());
            // What `--check` was to look at cannot be read: it is not said to be nothing.
            if is_check {
                return Err(Failure::unreadable(model, what));
            }
            warn(&what);
        }
        for wrong in &opened.wrong {
            warn(&wrong.to_string());
        }
        Ok(Self {
            trials,
            real,
            variant,
            opened,
        })
    }

    /// What is seen without it: the model as opened, or the variant.
    fn start(&self) -> Changes {
        let variant = self.variant.as_ref();
        variant.map(|it| it.changes.clone()).unwrap_or_default()
    }

    fn on(&self) -> String {
        match &self.variant {
            None => "it".to_owned(),
            Some(variant) => format!("its variant `{}`", shown(&variant.name)),
        }
    }

    /// Its variant was written by something else since the trial began.
    fn moved(&self, model: &Path) -> Failure {
        let what = format!(
            "{} was changed by something else since what is tried on it began: keep it under another \
             name, or look at it first",
            self.on()
        );
        Failure::usage_of(model, what)
    }

    /// Nothing is tried on a variant that is written over from another trial: it would stay, on what the
    /// variant said before.
    fn is_not_tried_on(
        &self,
        project: &Project,
        model: &Path,
        variant: &Variant,
    ) -> Result<(), Failure> {
        let opened = self.trials.open_on(&project.folder, variant);
        let opened = opened.map_err(|why| Failure::unreadable(model, why.to_string()))?;
        if opened.changes == variant.changes {
            return Ok(());
        }
        let what = format!(
            "something is tried on its variant `{}` too: keep it or give it up first",
            shown(&variant.name)
        );
        let how = commands(project, model, &[Some(variant.file.clone())]);
        let lines: Vec<String> = [what].into_iter().chain(how).collect();
        Err(Failure::usage_of(model, lines.join(". ")).said_by(lines))
    }

    /// Each thing that is tried, place by place and setting by setting. On a variant, what the variant says
    /// too is not, and what it says and is not seen any more is. Never nothing, as something is tried.
    fn in_words(&self) -> Vec<String> {
        let all = changed_in_words(&self.start(), &self.opened.changes).into_iter();
        let all: Vec<String> = all.map(|(_, what)| what).collect();
        match all.is_empty() {
            true => vec![NOT_SAID.to_owned()],
            false => all,
        }
    }

    /// What is tried is these changes from now on, on the disk. A window that holds another trial of the
    /// model is told so at its next write, as by another window.
    fn end(&self, changes: Changes) -> Result<(), TrialError> {
        self.opened.file.give(changes);
        self.opened.file.write()
    }
}

fn unwritten(model: &Path, why: &TrialError) -> Failure {
    Failure::of_kind(Code::Unreadable, "unwritable", Some(model), why.to_string())
}

/// The settings that the script of a model does not have any more, by their names. None are known of a file,
/// nor of a script that does not run: `ka validate` says them then.
fn not_in_script(model: &Path, folder: Option<&Path>, changes: &Changes) -> BTreeSet<String> {
    if changes.choices().is_empty() || !is_script(model) {
        return BTreeSet::new();
    }
    let Ok(script) = Script::named(model, folder) else {
        return BTreeSet::new();
    };
    let asked = kassets_script::Asked {
        kept: changes.choices().clone(),
        ..kassets_script::Asked::default()
    };
    let Ok((made, _)) = script.run(&asked) else {
        return BTreeSet::new();
    };
    let gone = made.unmet.into_iter().filter(|it| it.used.is_none());
    gone.map(|it| it.name).collect()
}

/// The variant that was written, and what was done besides.
pub fn keep(asked: &Keep, project: &Project) -> Result<(Variant, Besides), Failure> {
    let model = asked.model.as_path();
    let trial = Trial::open(project, model, asked.variant.as_deref(), false)?;
    if !trial.real.is_file() {
        let what = "it is not there: `ka variants give` gives what is tried on it to another model";
        return Err(Failure::usage_of(model, what));
    }
    let changes = trial.opened.changes.without_placed();
    let is_tried = trial.opened.changes != trial.start();
    let changes = match asked.settings.is_empty() {
        true => changes,
        false => {
            let making = Making::of_settings(asked.settings.clone());
            let over = Asked {
                model,
                folder: project.given,
                making: &making,
                variant: None,
                trial: true,
            };
            over.over(trial.variant.clone(), changes)?
        }
    };
    let placed = trial.opened.changes.placed().clone();
    if changes == trial.start() {
        let what = match (placed.is_empty(), asked.settings.is_empty()) {
            (_, false) => format!("nothing differs from {} with what is given", trial.on()),
            (true, true) => format!("nothing is tried on {}", trial.on()),
            (false, true) => format!(
                "only single pieces are tried on {}, and no variant keeps them: `ka place` keeps them \
                 beside their places",
                trial.on()
            ),
        };
        return Err(Failure::usage_of(model, what));
    }

    let all = &project.variants;
    let (kept, before) = match (&asked.name, &trial.variant) {
        (None, None) => {
            let what = "give the name of the variant that keeps what is tried on it";
            return Err(Failure::usage_of(model, what));
        }
        // As the window, nothing is kept over what was not seen.
        (None, Some(_)) if trial.opened.has_moved => return Err(trial.moved(model)),
        (None, Some(variant)) => (all.keep_over(variant, &changes), Some(variant.clone())),
        (Some(name), on) => {
            let name =
                name_of(name).ok_or_else(|| Failure::usage(VariantError::NotAName.to_string()))?;
            let listed = all.of_model(&trial.real);
            let listed = listed.map_err(|why| failed(Path::new(VARIANTS), &why, "unreadable"))?;
            let mut of_model = listed.variants.iter();
            match (of_model.find(|it| folded(&it.name) == folded(&name)), on) {
                (Some(taken), _) if !asked.replace => {
                    let is_own = trial
                        .variant
                        .as_ref()
                        .is_some_and(|on| on.file == taken.file);
                    let what = match is_own {
                        true => format!(
                            "what is tried on {} is kept over it without a name: give `--variant` alone",
                            trial.on()
                        ),
                        false => format!(
                            "a variant of this model is called `{}` already: `--replace` writes over it",
                            shown(&taken.name)
                        ),
                    };
                    return Err(Failure::usage_of(model, what));
                }
                (Some(taken), _) => {
                    let opened = all.open(&taken.file);
                    let file = project.said(&taken.file);
                    let taken =
                        opened.map_err(|why| failed(Path::new(&file), &why, "unreadable"))?;
                    // Its own variant, read again, would hide what something else wrote in it.
                    let is_own = trial
                        .variant
                        .as_ref()
                        .is_some_and(|on| on.file == taken.file);
                    if is_own && trial.opened.has_moved {
                        return Err(trial.moved(model));
                    }
                    if !is_own {
                        trial.is_not_tried_on(project, model, &taken)?;
                    }
                    (all.keep_over(&taken, &changes), Some(taken))
                }
                (None, Some(on)) => (all.keep_as_new(on, &name, &changes), None),
                (None, None) => (all.keep(&trial.real, &name, &changes), None),
            }
        }
    };
    let kept = kept.map_err(|why| match why {
        // Where it is refused, as the model is named.
        VariantError::Io(_) => {
            let folder = project.by_folder(all.root().join(VARIANTS));
            let what = format!("{folder}: {why}");
            Failure::of_kind(Code::Unreadable, "unwritable", Some(model), what)
        }
        why => failed(model, &why, "unwritable"),
    })?;

    // What is tried on single pieces stays where it was tried: no variant keeps it.
    let is_over_its_own = before.as_ref().zip(trial.variant.as_ref());
    let rest = match is_over_its_own.is_some_and(|(over, on)| over.file == on.file) {
        true => {
            trial.opened.file.stands_on(&kept);
            kept.changes.clone()
        }
        false => trial.start(),
    };
    // Nothing was tried: there is no trial to end.
    let ended = match is_tried {
        true => trial.end(rest.with_placed(&placed)),
        false => Ok(()),
    };
    if let Err(why) = ended {
        let mut failure = unwritten(model, &why);
        // The trial still wears what was copied for the variant.
        let worn = [trial.opened.changes.clone()];
        if let Err(left) = all.take_back_kept(&kept, before.as_ref(), &worn) {
            let file = project.said(&kept.file);
            let what = format!("{why}. What was kept stays, {file}: {left}");
            failure = Failure::of_kind(Code::Unreadable, "unwritable", Some(model), what);
        }
        return Err(failure);
    }
    let copied = kept.copied.iter().map(|it| {
        let folder = project.variants.root().join(it.folder());
        project.by_folder(folder)
    });
    let pieces = Changes::default().with_placed(&placed);
    let still_tried = changed_in_words(&Changes::default(), &pieces).into_iter();
    let replaced = match (asked.replace, &before) {
        (true, Some(before)) => changed_in_words(&Changes::default(), &before.changes),
        _ => Vec::new(),
    };
    let gone = not_in_script(model, project.given, &changes);
    let kept_words = changed_in_words(&Changes::default(), &changes).into_iter();
    let not_in_script = kept_words.filter_map(|(about, what)| match about {
        About::Setting(name) if gone.contains(&name) => Some(what),
        _ => None,
    });
    let besides = Besides {
        copied: copied.collect(),
        still_tried: still_tried.map(|(_, what)| what).collect(),
        left_out: trial.opened.wrong.iter().map(ToString::to_string).collect(),
        replaced: replaced.into_iter().map(|(_, what)| what).collect(),
        not_in_script: not_in_script.collect(),
    };
    Ok((kept, besides))
}

pub fn reset(asked: &Reset, project: &Project, json: bool) -> Result<Code, Failure> {
    let model = asked.model.as_path();
    let trial = Trial::open(project, model, asked.variant.as_deref(), asked.check)?;
    let start = trial.start();
    let is_tried = trial.opened.changes != start;
    let tried = match is_tried {
        true => trial.in_words(),
        false => Vec::new(),
    };
    let action = match (is_tried, asked.check) {
        (false, _) => "unchanged",
        (true, true) => "checked",
        (true, false) => {
            trial.end(start).map_err(|why| unwritten(model, &why))?;
            "given_up"
        }
    };
    let listing = project.list()?;
    warn(&listing);
    let done = GivenUp {
        action,
        model: project.by_folder(trial.real.clone()),
        variant: trial
            .variant
            .as_ref()
            .map(|it| format!("{}{ENDING}", it.file)),
        tried,
        listing,
    };
    if json {
        return Ok(output::print_document(&done, Code::Done));
    }
    let text = match done.action {
        "unchanged" => format!("nothing is tried on {}\n", trial.on()),
        action => {
            let word = match action {
                "checked" => "to give up",
                _ => "given up",
            };
            let lines = done
                .tried
                .iter()
                .map(|it| format!("{word}: {}\n", shown(it)));
            lines.collect()
        }
    };
    Ok(output::print(&text, Code::Done))
}

/// The commands that end these trials of a model, a line each, as they are typed from the current folder: each
/// is kept, or given up. `model` is said as the folder is.
pub fn commands(project: &Project, model: &Path, trials: &[Option<String>]) -> Vec<String> {
    let model = typed_path(model);
    let folder = project
        .given
        .map(|it| format!(" --folder {}", typed_path(it)));
    let folder = folder.unwrap_or_default();
    let mut lines = Vec::new();
    for variant in trials {
        match variant {
            None => {
                lines.push(format!(
                    "to keep what is tried on it under a name: ka variants keep {model} <name>{folder}"
                ));
                lines.push(format!("to give it up: ka variants reset {model}{folder}"));
            }
            Some(file) => {
                let on = format!("--variant {}", word(file));
                lines.push(format!(
                    "to keep what is tried on its variant {file}{ENDING}: ka variants keep {model} {on}{folder}"
                ));
                lines.push(format!(
                    "to give it up: ka variants reset {model} {on}{folder}"
                ));
            }
        }
    }
    lines
}
