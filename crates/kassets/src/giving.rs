//! `ka variants give`: what the window does in one click. The variants of a model that is not there any
//! more go to another one, or what was set on a part that is gone goes to one that is there.

use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use clap::Args;
use kassets_core::Limits;
use kassets_core::changes::{Giving, Places, Target};
use kassets_core::exports::Numbers;
use kassets_core::scripts::is_script;
use kassets_core::solids::grouped;
use kassets_core::trials::Trials;
use kassets_core::variants::{GiveError, Given, Holder};
use kassets_script::Sleeping;
use serde::Serialize;

use crate::asked::{Asked, Making};
use crate::output::{self, Code, Failure, shown};
use crate::script::Script;
use crate::size::gone;
use crate::variants::{Listing, Part, Project, Unread, failed, trials, warn};

#[derive(Args)]
pub struct Give {
    /// The model that is not there any more. With a part, the one that lost it
    model: PathBuf,
    /// The model that takes its variants [default: the one of the project that is the same, when it is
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
    /// The files that are not understood, and were left.
    left: Vec<Unread>,
    #[serde(flatten)]
    listing: Listing,
}

pub fn run(asked: &Give, project: &Project, json: bool) -> Result<Code, Failure> {
    let trials = trials();
    let trials = trials.ok_or_else(|| Failure::usage("neither XDG_STATE_HOME nor HOME"))?;
    let (given, model) = match (&asked.object, &asked.material) {
        (None, None) => asked.give_model(project, &trials)?,
        (object, material) => {
            let targets = targets(object.as_deref(), material.as_deref())?;
            (
                asked.give_part(project, &trials, &targets)?,
                real_of(&asked.model)?,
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
    fn give_model(&self, project: &Project, trials: &Trials) -> Result<(Given, PathBuf), Failure> {
        let from = real_of(&self.model)?;
        let listed = project.variants.list();
        let listed = listed.map_err(|why| failed(&self.model, &why, "unreadable"))?;
        let mut of_it = listed.variants.iter().filter(|it| it.model == from);
        let Some(one) = of_it.next() else {
            let what = "the project keeps no variant of it";
            return Err(Failure::usage_of(&self.model, what));
        };
        if one.is_there {
            let what = "it is there: only the variants of a model that is gone are given";
            return Err(Failure::usage_of(&self.model, what));
        }
        let to = match &self.to {
            Some(to) => {
                fs::canonicalize(to).map_err(|error| Failure::unreadable(to, error.to_string()))?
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
        Ok((given.map_err(refused)?, to))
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
    text
}
