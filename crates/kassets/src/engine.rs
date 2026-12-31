//! `ka export --engine`: what a project gives an engine, in one folder that an adapter reads. The build
//! is made by [`kassets_core::engine`], and its format is in `docs/engine.md`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::SystemTime;

use kassets_core::changes::{Known, Places};
use kassets_core::engine::parts::PartsOf;
use kassets_core::engine::plan::{Choices, Plan};
use kassets_core::engine::{
    Added, Build, Building, Common, EngineError, MadeFrom, Moves, Moving, Output, Place, Ran,
    Written,
};
use kassets_core::facts::{self, Facts};
use kassets_core::made_of::{MadeOf, Source};
use kassets_core::matters;
use kassets_core::project::Modules;
use kassets_core::scripts::is_script;
use kassets_core::trust::Trusted;
use kassets_core::variants::{Variant, Variants};
use kassets_core::{Finding, Folder, Limits, project, read_model, refusal};
use kassets_script::{Sleeping, Stop};
use serde::Serialize;

use crate::asked::{self, Asked};
use crate::clips::{Unwritten, noted_of};
use crate::export::{line_of, say};
use crate::inspect::not_misnamed;
use crate::named::ENDING;
use crate::output::{self, Code, Failure, shown};
use crate::picture;
use crate::planned::of_parts;
use crate::script::Script;
use crate::validate::listable;
use crate::{trust, variants, wanted};

#[derive(Serialize)]
struct Report<'a> {
    /// The folder of the build, from the root of the project.
    folder: &'a str,
    /// The root of the project, a whole path.
    project: String,
    /// All that the build has, each after those it places.
    outputs: Vec<OutputFacts<'a>>,
    /// The files that were written now, and those of before that were taken away, from the folder.
    written: &'a [String],
    removed: &'a [String],
    /// The parts that went, that came and that have other pieces since the build of before.
    parts: &'a [PartsOf],
    /// What the build does not say as the models do.
    lost: &'a [String],
}

#[derive(Serialize)]
struct OutputFacts<'a> {
    id: &'a str,
    name: &'a str,
    file: &'a str,
    model: Option<&'a str>,
    pieces: Option<&'a str>,
    asked: &'static str,
    needed_by: &'a [String],
}

impl<'a> OutputFacts<'a> {
    fn of(output: &'a Output) -> Self {
        Self {
            id: &output.id,
            name: &output.name,
            file: &output.file,
            model: output.model.as_deref(),
            pieces: output.pieces.as_deref(),
            asked: output.asked(),
            needed_by: &output.needed_by,
        }
    }
}

/// Builds these scripts as their files write them, with all that they place.
pub fn run(models: &[PathBuf], folder: Option<&Path>, json: bool) -> Result<Code, Failure> {
    // All that is wrong in the command is said before a script is run.
    let scripts = models.iter().map(|model| {
        not_misnamed(model)?;
        if !is_script(model) {
            let what = "only the models of scripts are built: this file is one already";
            return Err(Failure::usage_of(model, what));
        }
        Script::named(model, folder)
    });
    let scripts: Vec<Script> = scripts.collect::<Result<_, _>>()?;
    let Some(first) = scripts.first() else {
        return Err(Failure::usage("a build is of one script at least"));
    };
    let project = first.folder();
    if let Some(other) = scripts
        .iter()
        .find(|it| it.folder().root() != project.root())
    {
        let what = format!(
            "it is not in the project of {}: a build is of one project",
            first.given().display()
        );
        return Err(Failure::usage_of(other.given(), what));
    }
    let place = Place::of(project).map_err(|error| refused(None, &error))?;
    // A script may take long: a folder that the build cannot take is said first.
    place.may_take().map_err(|error| refused(None, &error))?;
    let mut making = Making::new(project, &place)?;
    for script in &scripts {
        making.add(script, None)?;
    }
    let (build, lost) = making.end()?;
    // Before the build of before is taken away.
    let parts = place.parts_of(&build);
    let written = place.write(&build);
    let written = written.map_err(|error| refused(None, &error))?;
    Ok(said(&place, (&build, &written), (&parts, &lost), json))
}

/// A build while its models are run.
struct Making<'a> {
    project: &'a Folder,
    building: Building<'a>,
    /// What the project says of the modules.
    modules: Modules,
    /// What it does not say of the scripts, a sentence each.
    lost: Vec<String>,
    /// The same, to say each once.
    said: BTreeSet<String>,
    /// What each variant that was looked at says of parts that are not there: it may be placed by many.
    gone: Mutex<BTreeMap<String, Vec<String>>>,
}

impl<'a> Making<'a> {
    fn new(project: &'a Folder, place: &Place) -> Result<Self, Failure> {
        let modules = project::modules(project).map_err(|error| {
            let what = format!("{}: {error}", project::FILE);
            refused(None, &EngineError::Folder(what))
        })?;
        Ok(Self {
            modules,
            project,
            building: Building::new(place.root(), move |source| moves(project, source)),
            lost: Vec::new(),
            said: BTreeSet::new(),
            gone: Mutex::default(),
        })
    }

    /// Runs a script as its file writes it, or with one of its variants, and adds all that it places.
    fn add(&mut self, script: &Script, variant: Option<&str>) -> Result<(), Failure> {
        let done = self.made(script, variant, false)?;
        self.put(script.given(), done)?;
        Ok(())
    }

    /// What a script gives, as [`Self::add`] would add it, made away from the others: several are made at
    /// once. `is_kept` is for a window, which keeps it and says nothing of what is not right in it.
    fn made(&self, script: &Script, variant: Option<&str>, is_kept: bool) -> Result<Done, Failure> {
        let model = script.given();
        let destruction = self.modules.destruction == Some(true);
        let making = asked::Making::of_build(variant, destruction);
        let asked = Asked {
            model,
            folder: None,
            making: &making,
            variant: None,
            trial: false,
        };
        let began = SystemTime::now();
        let (opened, unmet) = asked.open_script_unsaid(script)?;
        // Off by choice, it is said of each output. With no line, nobody chose.
        if self.modules.destruction.is_none()
            && let Some(unsaid) = matters::not_said(&opened.made_of, project::root_of(self.project))
        {
            let kind = "module_not_said";
            let failure = Failure::of_kind(Code::ModelErrors, kind, Some(model), unsaid.what);
            return Err(failure);
        }
        let findings = match is_kept {
            true => Vec::new(),
            false => Facts::of(model, &opened.reading, &opened.folder)?.findings,
        };
        let ran = Ran {
            folder: &opened.folder,
            model: &opened.reading.model,
            made_of: &opened.made_of,
            destruction,
            signs: &opened.signs,
            line_of: &|part| line_of(&opened, part),
            go_on: &|| !script.is_stopped(),
        };
        let piece = self.building.piece(&ran).map(Arc::new);
        let mut lost = Vec::new();
        for (is_there, what) in [
            (
                opened.picture.is_some(),
                "it asks for one picture, and a build has those of its materials",
            ),
            (
                !opened.numbers.is_empty(),
                "its numbers for the engine are not in a build",
            ),
            (
                picture::has_sign_with_alpha(&opened.signs),
                picture::NO_ALPHA,
            ),
        ] {
            if is_there {
                lost.push(format!(
                    "{}: {what}",
                    facts::relative(self.project, script.path())
                ));
            }
        }
        // Without a piece, nothing is said.
        if piece.is_ok() {
            lost.extend(self.gone(script, &opened.made_of));
        }
        // What it read moves the movements of what it places too: they are run from those scripts.
        let files = opened.used.iter().chain(&opened.missing);
        let made_from = is_kept.then(|| MadeFrom::of(files, began)).flatten();
        Ok(Done {
            piece,
            findings,
            unmet,
            lost,
            made_from,
        })
    }

    /// What the variants that a script is made of say of parts that their models do not have, a sentence
    /// each.
    fn gone(&self, script: &Script, made_of: &MadeOf) -> Vec<String> {
        let sources = made_of.sources.iter();
        let files: BTreeSet<&str> = sources.filter_map(|it| it.variant.as_deref()).collect();
        if files.is_empty() {
            return Vec::new();
        }
        // The build has read them: what cannot be read any more is for the next one to say.
        let Ok(kept) = Variants::of(self.project) else {
            return Vec::new();
        };
        let mut said = Vec::new();
        for file in files {
            if script.is_stopped() {
                break;
            }
            let gone = || self.gone.lock().unwrap_or_else(PoisonError::into_inner);
            let known = gone().get(file).cloned();
            let lines = known.unwrap_or_else(|| {
                let lines = self.gone_of(&kept, file);
                gone().insert(file.to_owned(), lines.clone());
                lines
            });
            said.extend(lines);
        }
        said
    }

    fn gone_of(&self, kept: &Variants, file: &str) -> Vec<String> {
        let Ok(variant) = kept.open(file) else {
            return Vec::new();
        };
        let of = facts::relative(self.project, &variant.model);
        let gone = self.gone_from(&variant).unwrap_or_default();
        let lines = gone.iter().map(|gone| {
            let what = variants::line(gone);
            format!("the variant {file}{ENDING} of {of}: {what}")
        });
        lines.collect()
    }

    /// The same for one variant, in its model as `ka export --variant` makes it: with its settings alone, as
    /// those that another script gives may take a part away. None when that gives no model.
    fn gone_from(&self, variant: &Variant) -> Option<Vec<variants::Gone>> {
        let real = self.project.locate(&variant.model).ok()?;
        let changes = &variant.changes;
        if !is_script(&real) {
            let model = read_model(self.project, &real, &Limits::default())
                .ok()?
                .model;
            let places = Places::of(&model);
            return Some(variants::gone(&model, &places, &Known::default(), changes));
        }
        // It ran already, as in `moves`.
        let script = Trusted::for_this_run(self.project).ok()?.script(&real);
        let script = Script::of(script.ok()?, &real);
        let asked = kassets_script::Asked {
            kept: changes.choices().clone(),
            ..kassets_script::Asked::default()
        };
        let (made, _) = script.run(&asked).ok()?;
        let model = &made.reading.model;
        let places = Places::of(model);
        let known = script.known(&mut Sleeping::default(), &places, changes);
        Some(variants::gone(model, &places, &known, changes))
    }

    /// Adds what a script gave, and says what is to be said of it. Gives it back, to be kept.
    fn put(&mut self, model: &Path, done: Done) -> Result<Kept, Failure> {
        let making = asked::Making::default();
        let asked = Asked {
            model,
            folder: None,
            making: &making,
            variant: None,
            trial: false,
        };
        for unmet in &done.unmet {
            asked.warn(unmet);
        }
        let mut findings = done.findings;
        // A variant is seldom without what is not right in its model.
        let about = |it: &Finding| format!("{}\n{}\n{}", model.display(), it.place, it.what);
        findings.retain(|it| self.said.insert(about(it)));
        say(model, &findings, &[]);
        let piece = done.piece.map_err(|error| refused(Some(model), &error))?;
        let added = self.building.put(&piece);
        added.map_err(|error| refused(Some(model), &error))?;
        for what in &done.lost {
            // A script is run once more for each of its variants.
            if self.said.insert(what.clone()) {
                self.lost.push(what.clone());
            }
        }
        Ok(Kept {
            piece,
            unmet: done.unmet,
            lost: done.lost,
            made_from: done.made_from,
        })
    }

    /// The build, and all that it does not say as the models do.
    fn end(self) -> Result<(Build, Vec<String>), Failure> {
        let build = self.building.end(env!("CARGO_PKG_VERSION"));
        let build = build.map_err(|error| refused(None, &error))?;
        let mut lost = self.lost;
        lost.extend(build.lost.iter().cloned());
        Ok((build, lost))
    }
}

/// What a script gives a build, made away from the others.
struct Done {
    piece: Result<Arc<Added>, EngineError>,
    /// What is not right in its model, and what a variant says that its script does not take: said as
    /// it is added.
    findings: Vec<Finding>,
    unmet: Vec<String>,
    /// What the build does not say of the script, a sentence each.
    lost: Vec<String>,
    /// None when it is not kept: for a command, or when a file that it read changed meanwhile.
    made_from: Option<MadeFrom>,
}

/// What a window keeps of a script that was added.
#[derive(Clone)]
struct Kept {
    piece: Arc<Added>,
    unmet: Vec<String>,
    lost: Vec<String>,
    made_from: Option<MadeFrom>,
}

impl Kept {
    fn done(&self) -> Done {
        Done {
            piece: Ok(Arc::clone(&self.piece)),
            findings: Vec::new(),
            unmet: self.unmet.clone(),
            lost: self.lost.clone(),
            made_from: self.made_from.clone(),
        }
    }
}

/// A model that is asked for: its path from the root of the project, and its variant.
type Asking = (String, Option<String>);

/// What a window keeps of the plans that it made, for the next one: what each model that is asked for
/// gave, while nothing that it was made from changed. It is let go with the page.
#[derive(Default)]
pub struct Memory {
    kept: HashMap<Asking, Kept>,
    /// What the project says, but what an engine gets of each model: when it changes, nothing that was
    /// kept is taken.
    rules: String,
    /// The scripts that the last plan ran: the others were kept.
    #[cfg_attr(not(test), allow(dead_code))]
    ran: usize,
}

/// What is kept at most, in bytes: what a large project gives an engine. Past it, a window keeps only
/// what the last plan asked for, or nothing.
const MOST_KEPT: u64 = 1 << 30;

impl Memory {
    /// The scripts that the last plan ran.
    #[cfg(test)]
    pub fn ran(&self) -> usize {
        self.ran
    }

    /// What may be taken, with these rules.
    fn taken(&self, rules: &str) -> HashMap<Asking, Kept> {
        match self.rules == rules {
            true => self.kept.clone(),
            false => HashMap::new(),
        }
    }

    /// Keeps what a plan made, beside what was kept and is not of it.
    fn keep(&mut self, rules: String, now: Vec<(Asking, Kept)>, ran: usize) {
        if self.rules != rules {
            self.kept.clear();
        }
        let (rules, mut before) = (rules, std::mem::take(&mut self.kept));
        let now: Vec<_> = now
            .into_iter()
            .filter(|(_, it)| it.made_from.is_some())
            .collect();
        for (asking, _) in &now {
            before.remove(asking);
        }
        // What was made now is made one with what was kept, which others may hold.
        let mut common = Common::default();
        let (mut made, mut taken): (Vec<_>, Vec<_>) = now
            .into_iter()
            .partition(|(_, it)| Arc::strong_count(&it.piece) == 1);
        for (_, it) in &taken {
            common.hold(&it.piece);
        }
        for (_, it) in &mut made {
            if let Some(piece) = Arc::get_mut(&mut it.piece) {
                common.take(piece);
            }
        }
        taken.append(&mut made);
        let mut kept: HashMap<Asking, Kept> = match common.bytes() <= MOST_KEPT {
            true => taken.into_iter().collect(),
            false => HashMap::new(),
        };
        for it in before.values() {
            common.hold(&it.piece);
        }
        if !kept.is_empty() && common.bytes() <= MOST_KEPT {
            kept.extend(before);
        }
        *self = Self { kept, rules, ran };
    }
}

/// How the scripts of a plan run.
#[derive(Default)]
struct How<'m> {
    /// Whether they run whether the project is trusted or not.
    for_this_run: bool,
    /// What a window kept: none for a command, which says what is not right in the models.
    memory: Option<&'m Mutex<Memory>>,
    stop: Stop,
}

/// The scripts that run at once for a command. Each holds its model while it is cut, as much as a build
/// of it alone: a yard of ninety pieces takes about 180 MB, and twelve at once took 2 GB.
const MOST_AT_ONCE: usize = 4;

/// The threads that make the pieces of a build at once. A window keeps the others for what is seen, and
/// keeps what was made besides.
fn threads(is_window: bool) -> usize {
    let all = thread::available_parallelism().map_or(1, usize::from);
    let most = match is_window {
        true => MOST_AT_ONCE / 2,
        false => MOST_AT_ONCE,
    };
    all.min(most)
}

/// The stack of each, as that of a main thread, where a command runs the same scripts.
const STACK: usize = 8 << 20;

/// Does each job on `most` threads at once, and gives what each gave, in their order.
fn on_threads<J: Send, T: Send>(jobs: Vec<J>, most: usize, work: impl Fn(J) -> T + Sync) -> Vec<T> {
    let count = jobs.len();
    let jobs = Mutex::new(jobs.into_iter().enumerate());
    let done: Mutex<Vec<Option<T>>> = Mutex::new((0..count).map(|_| None).collect());
    let next = || jobs.lock().unwrap_or_else(PoisonError::into_inner).next();
    let run = || {
        while let Some((at, job)) = next() {
            let one = work(job);
            done.lock().unwrap_or_else(PoisonError::into_inner)[at] = Some(one);
        }
    };
    thread::scope(|scope| {
        for _ in 1..most.min(count) {
            let builder = thread::Builder::new()
                .name("model for an engine".into())
                .stack_size(STACK);
            // Those that do not begin leave their jobs to the others.
            let _ = builder.spawn_scoped(scope, run);
        }
        run();
    });
    let done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.into_iter().flatten().collect()
}

/// Says what a build wrote.
fn said(
    place: &Place,
    (build, written): (&Build, &Written),
    (parts, lost): (&[PartsOf], &[String]),
    json: bool,
) -> Code {
    let Written { written, removed } = written;
    let (losing, gaining): (Vec<&PartsOf>, Vec<&PartsOf>) =
        parts.iter().partition(|it| it.is_lost());
    for of in losing {
        output::message_line("warning", None, None, &of_parts(of));
    }
    for what in lost {
        output::message_line("warning", None, None, what);
    }
    if json {
        let report = Report {
            folder: place.said(),
            project: place.root().display().to_string(),
            outputs: build.outputs.iter().map(OutputFacts::of).collect(),
            written,
            removed,
            parts,
            lost,
        };
        return output::print_document(&report, Code::Done);
    }
    let gaining = gaining.into_iter();
    let mut line: String = gaining
        .map(|of| format!("{}\n", shown(&of_parts(of))))
        .collect();
    line.push_str(&format!(
        "{}: {}, ",
        shown(place.said()),
        count(build.outputs.len(), "output")
    ));
    if written.is_empty() {
        line.push_str("up to date already");
    } else {
        line.push_str(&format!("{} written", count(written.len(), "file")));
    }
    if !removed.is_empty() {
        line.push_str(&format!(", {} removed", removed.len()));
    }
    line.push('\n');
    output::print(&line, Code::Done)
}

fn count(count: usize, what: &str) -> String {
    match count {
        1 => format!("1 {what}"),
        count => format!("{count} {what}s"),
    }
}

/// All that a project asks for, made and not written.
struct Made {
    place: Place,
    build: Build,
    plan: Plan,
}

impl Made {
    /// Runs the scripts of what is always made, when the project is trusted or `for_this_run` is given.
    fn of(project: &Folder, how: &How) -> Result<Self, Failure> {
        let project = project::open(project)
            .map_err(|error| Failure::unreadable(project.root(), error.to_string()))?;
        let project = &project;
        let choices = Choices::of(project);
        let choices = choices.map_err(|error| wanted::not_planned(project.root(), &error))?;
        let place = Place::of(project).map_err(|error| refused(None, &error))?;
        place.may_take().map_err(|error| refused(None, &error))?;
        let mut making = Making::new(project, &place)?;
        let asked: Vec<_> = choices.asked().collect();
        if !asked.is_empty() {
            let trusted = trust::of_folder(project, how.for_this_run).map_err(|why| {
                let scripts: BTreeSet<&str> = asked.iter().map(|(model, _)| *model).collect();
                let words = format!("not run: {}", why.words(scripts.len()));
                Failure::of_kind(Code::ModelErrors, "not_trusted", None, words)
            })?;
            // A file that the rules cannot be read from keeps nothing.
            let rules = how
                .memory
                .and_then(|_| project::rules_of_build(project).ok())
                // Those that the models are made with, even when the file changes in between.
                .map(|rules| format!("{:?}\n{rules}", making.modules));
            let memory = how.memory.zip(rules.as_ref());
            let taken = memory.map(|(memory, rules)| {
                let memory = memory.lock().unwrap_or_else(PoisonError::into_inner);
                memory.taken(rules)
            });
            let mut taken = taken.unwrap_or_default();
            let mut known = HashMap::new();
            taken.retain(|(model, variant), it| {
                let is_asked = asked.contains(&(model.as_str(), variant.as_deref()));
                let from = it.made_from.as_ref();
                is_asked && from.is_some_and(|from| from.is_current(&mut known))
            });
            let jobs = asked.iter().map(|&(model, variant)| {
                let whole = place.root().join(model);
                let given = wanted::from_here(&whole);
                let script = trusted.script(&whole).map(|script| {
                    let script = Script::of(script, &given);
                    script.stopped_by(how.stop.clone())
                });
                let script = script.map_err(|error| Failure::unreadable(&given, error.to_string()));
                (script, (model.to_owned(), variant.map(str::to_owned)))
            });
            let jobs: Vec<_> = jobs.collect();
            let done = on_threads(jobs, threads(memory.is_some()), |(script, asking)| {
                if how.stop.is_asked() {
                    let what = "it was stopped";
                    return Err(Failure::of_kind(Code::ModelErrors, "not_run", None, what));
                }
                if let Some(kept) = taken.get(&asking) {
                    return Ok((kept.done(), false));
                }
                let made = making.made(&script?, asking.1.as_deref(), memory.is_some())?;
                Ok((made, true))
            });
            drop(taken);
            let mut now = Vec::with_capacity(done.len());
            let mut ran = 0;
            for ((model, variant), done) in asked.iter().zip(done) {
                let (done, is_run) = done?;
                ran += usize::from(is_run);
                let given = wanted::from_here(&place.root().join(model));
                let kept = making.put(&given, done)?;
                // A command keeps nothing: what was added is let go at once.
                if memory.is_some() {
                    now.push(((model.to_string(), variant.map(str::to_owned)), kept));
                }
            }
            if let Some((memory, rules)) = memory.filter(|_| !how.stop.is_asked()) {
                let mut memory = memory.lock().unwrap_or_else(PoisonError::into_inner);
                memory.keep(rules.clone(), now, ran);
            }
        }
        let (build, lost) = making.end()?;
        let plan = Plan::of(&place, &build, &choices);
        let plan = Plan {
            lost,
            ..plan.map_err(|error| refused(None, &error))?
        };
        Ok(Self { place, build, plan })
    }

    /// Puts it in its folder. Nothing is written when something is never made and is needed, nor when
    /// nothing is asked for: the build of before would be lost for a line that is not written yet.
    fn write(&self) -> Result<Written, Failure> {
        let root = self.place.root();
        if !self.plan.stopped.is_empty() {
            let why = self.plan.stopped.iter().map(|it| wanted::stopped(root, it));
            let why: Vec<String> = why.collect();
            return Err(Failure::of_lines(Code::ModelErrors, "never_made", &why));
        }
        if self.plan.is_unasked() {
            return Err(Failure::usage(wanted::nothing_asked(root, &self.plan)));
        }
        let written = self.place.write(&self.build);
        written.map_err(|error| refused(None, &error))
    }
}

/// What a build of the project would hold: its scripts are run, and nothing is written.
pub fn plan(project: &Folder) -> Result<Plan, Failure> {
    Ok(Made::of(project, &How::default())?.plan)
}

/// The same, whether the project is trusted or not: `--trust`.
pub fn plan_this_time(project: &Folder) -> Result<Plan, Failure> {
    let how = How {
        for_this_run: true,
        ..How::default()
    };
    Ok(Made::of(project, &how)?.plan)
}

/// The same, for a window: what did not change since the plan before is taken from `memory`, and what
/// was made is kept there. Nothing is kept once `stop` is asked, and it ends soon after.
pub fn plan_kept(project: &Folder, memory: &Mutex<Memory>, stop: Stop) -> Result<Plan, Failure> {
    let how = How {
        for_this_run: true,
        memory: Some(memory),
        stop,
    };
    Ok(Made::of(project, &how)?.plan)
}

/// Writes it, with what was planned just before. A window gives what it kept.
pub fn build(project: &Folder, memory: Option<&Mutex<Memory>>) -> Result<(Plan, Written), Failure> {
    let how = How {
        memory,
        ..How::default()
    };
    let made = Made::of(project, &how)?;
    let written = made.write()?;
    Ok((made.plan, written))
}

/// `ka export --all --engine`.
pub fn run_all(folder: Option<&Path>, trust: bool, json: bool) -> Result<Code, Failure> {
    let how = How {
        for_this_run: trust,
        ..How::default()
    };
    let made = Made::of(&listable(folder)?, &how)?;
    let written = made.write()?;
    Ok(said(
        &made.place,
        (&made.build, &written),
        (&made.plan.parts, &made.plan.lost),
        json,
    ))
}

/// The movements of a model, noted from its script alone, with the settings that it was made with. None
/// for a model that stays in a script, which gives back another one.
fn moves(project: &Folder, source: &Source) -> Result<Option<Moves>, String> {
    if source.file.is_some() || source.line.is_some() {
        return Ok(None);
    }
    let named = |what: String| format!("{}: {what}", facts::relative(project, &source.script));
    let trusted = Trusted::for_this_run(project).map_err(|error| named(refusal(&error)))?;
    // It ran already: what was asked for places it.
    let script = trusted.script(&source.script);
    let script = script.map_err(|error| named(error.to_string()))?;
    let script = Script::of(script, &source.script);
    let made_with = &source.made_with;
    let settings = made_with.settings.iter().zip(&made_with.values);
    let settings = settings.map(|(setting, made)| (setting.name.clone(), made.value.clone()));
    let asked = kassets_script::Asked {
        settings: settings.collect::<BTreeMap<_, _>>(),
        detail: source.detail,
        on_grid: true,
        ..kassets_script::Asked::default()
    };
    let run = |asked: &kassets_script::Asked| script.run(asked).map(|(made, _)| made);
    let rest = run(&asked).map_err(|error| error.to_string())?;
    let mut movements = Vec::with_capacity(rest.motions.len());
    for motion in &rest.motions {
        let noted = noted_of(motion, &rest, &asked, run).map_err(|why| match why {
            Unwritten::Refused(what) => named(what),
            Unwritten::Stopped => named("it was stopped".to_owned()),
        })?;
        movements.push(Moving {
            name: motion.name.clone(),
            seconds: motion.seconds,
            noted,
        });
    }
    Ok(Some(Moves {
        rest: rest.reading.model.parts,
        movements,
    }))
}

fn refused(model: Option<&Path>, error: &EngineError) -> Failure {
    let (code, kind) = match error {
        EngineError::Model(_) => (Code::ModelErrors, "not_written"),
        EngineError::Movement(_) => (Code::ModelErrors, "motion_refused"),
        EngineError::Folder(_) => (Code::Unreadable, "not_understood"),
        EngineError::Stopped => (Code::ModelErrors, "not_run"),
        // Another folder is to be named, or this one to be emptied.
        EngineError::Foreign(_) => (Code::Usage, "usage"),
        EngineError::Io(..) => (Code::Unreadable, "unwritable"),
    };
    Failure::of_kind(code, kind, model, error.to_string())
}

#[cfg(test)]
mod tests;
