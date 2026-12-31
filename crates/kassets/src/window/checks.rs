//! The check of a whole folder, as `ka validate` does it, in a thread of its own: one model at a time,
//! of which only what was found is kept, with what it was made of. Then what is said of it, as lines.
//! Plain values, which know nothing of a window.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::SystemTime;
use std::{fs, io, mem, thread};

use gpui_kit::SharedString;
use kassets_core::facts::{self, Facts};
use kassets_core::limits::ModelLimits;
use kassets_core::project::{self, LeftOut, Modules, ProjectError};
use kassets_core::scripts::is_script;
use kassets_core::search::{Index, Query};
use kassets_core::sizes::{Correction, Sizes};
use kassets_core::variants::Summary;
use kassets_core::{FindingKind, Folder, Sources};
use kassets_render::thumbnails::{Stamp, Version};
use kassets_render::{Scripts, Untrusted, panicked, sources_of};
use kassets_script::Stop;

use super::known::Known;
use super::parts::{Tree, WHOLE};
use super::said::{headed, sentence};
use crate::output::{self, Failure, shown};
use crate::script::Script;
use crate::tries;
use crate::validate::{self, Checked, Counts, Found, Judges, Misnamed, NotRun, Validation};
use crate::variants::{OfFolder, Unread, WithoutModel};

/// The one of a main thread, where the command reads the same models.
const STACK: usize = 8 << 20;

type Wake = Arc<dyn Fn() + Send + Sync>;

/// How bad the worst thing of a model is, the worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Worst {
    /// It cannot be read, or its script fails.
    Unread,
    /// Its script fails with other settings.
    Broken,
    /// It is not the asset, or the assembly, that its script says.
    WrongKind,
    OverLimit,
    Warned,
}

impl Worst {
    fn name(self) -> &'static str {
        match self {
            Self::Unread => "Cannot be read",
            Self::Broken => "Fail with some settings",
            Self::WrongKind => "Not what they say",
            Self::OverLimit => "Over a limit",
            Self::Warned => "To look at",
        }
    }
}

/// One thing that is said of a model, or of the project.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    /// What finds it among [what there is to know](Known) of the model, once that is shown.
    pub key: SharedString,
    pub title: SharedString,
    pub more: SharedString,
    pub is_error: bool,
    /// The script that is wrong, by its real path, and its line.
    pub line: Option<(PathBuf, u32)>,
}

/// A model that was checked.
pub struct Record {
    /// As the list of the folder gives it.
    pub path: PathBuf,
    checked: Checked,
    /// None when there is nothing to say of it, or when it is only an animation.
    pub worst: Option<Worst>,
    pub said: Vec<Said>,
    /// How many things there are: some lines are about several.
    count: usize,
    /// The files of its variants that are not understood.
    unread: Vec<Unread>,
    judged: Judged,
    files: Version,
}

/// What a model is judged with, beside its files.
#[derive(PartialEq)]
struct Judged {
    variants: Vec<(Summary, Stamp)>,
    limits: ModelLimits,
    size: Option<Correction>,
    left_out: Arc<LeftOut>,
    /// For a script alone.
    modules: Option<Modules>,
}

/// What there is to say of the project itself.
#[derive(Clone, Default)]
pub struct Whole {
    not_corrected: Option<String>,
    not_judged: Option<String>,
    not_left_out: Option<String>,
    modules_not_known: Option<String>,
    unseen: Vec<String>,
    unread: Vec<Unread>,
    without_model: Vec<WithoutModel>,
    /// The helpers, which are not checked: a helper gives no model. Nothing is wrong with them.
    helpers: Vec<String>,
    /// The files that are meant to be models, and are not named so.
    misnamed: Vec<Misnamed>,
}

/// The scripts that are not run, as nobody said that their project is trusted.
#[derive(Clone)]
pub struct Locked {
    /// From the opened folder, by path.
    pub scripts: Vec<String>,
    pub project: Untrusted,
}

/// What a check says as it goes.
pub enum Told {
    Begun {
        whole: Whole,
        locked: Option<Locked>,
        /// How many models there are to check.
        total: usize,
    },
    /// A model, and whether it was read: nothing changed of the others.
    Model(Arc<Record>, bool),
    /// This script may not run any more.
    Locked(PathBuf, String, Untrusted),
    /// Every model was checked.
    Over,
    /// Nothing can be checked, and why.
    Failed(String),
}

/// A check that goes on. Dropping it ends it, the script that runs included.
pub struct Checker {
    told: Receiver<Told>,
    stop: Stop,
}

impl Drop for Checker {
    fn drop(&mut self) {
        self.stop.stop();
    }
}

impl Checker {
    /// `known` are the models that were checked already. `wake` is called in the thread of the check each
    /// time it has something to say.
    pub fn new(
        root: PathBuf,
        scripts: Scripts,
        known: HashMap<PathBuf, Arc<Record>>,
        wake: Option<Wake>,
    ) -> Self {
        let (say, told) = mpsc::channel();
        let stop = Stop::default();
        let (theirs, not_begun) = (stop.clone(), say.clone());
        let work = move || {
            let say = |what: Told| {
                // Nobody listens any more once it is dropped, which stops it too.
                let _ = say.send(what);
                if let Some(wake) = &wake {
                    wake();
                }
            };
            check(&root, scripts, &known, &theirs, &say);
        };
        let thread = thread::Builder::new()
            .name("check models".into())
            .stack_size(STACK);
        if let Err(error) = thread.spawn(work) {
            let _ = not_begun.send(Told::Failed(error.to_string()));
        }
        Self { told, stop }
    }

    /// What it said since the last time. Never waits.
    pub fn take(&self) -> Vec<Told> {
        let mut all = Vec::new();
        loop {
            match self.told.try_recv() {
                Ok(told) => all.push(told),
                Err(TryRecvError::Empty) => return all,
                Err(TryRecvError::Disconnected) => {
                    // It ended, by a mistake of Kassets if this is not the last thing it said.
                    if !matches!(all.last(), Some(Told::Over | Told::Failed(_))) {
                        all.push(Told::Failed("the check ended before its end".to_owned()));
                    }
                    return all;
                }
            }
        }
    }
}

fn check(
    root: &Path,
    scripts: Scripts,
    known: &HashMap<PathBuf, Arc<Record>>,
    stop: &Stop,
    say: &dyn Fn(Told),
) {
    let (mut round, whole, locked) = match Round::read(root, scripts) {
        Ok(read) => read,
        Err(error) => return say(Told::Failed(error.to_string())),
    };
    let all = mem::take(&mut round.to_check);
    say(Told::Begun {
        whole,
        locked,
        total: all.len(),
    });
    for at in all {
        match round.one(at, known, stop) {
            Some(told) => say(told),
            // It was stopped.
            None => return,
        }
    }
    say(Told::Over);
}

/// How many models a check would read again, or not find any more. No model is read to know it.
pub fn count_changed(
    root: &Path,
    scripts: Scripts,
    known: &HashMap<PathBuf, Arc<Record>>,
) -> io::Result<usize> {
    let (round, _, _) = Round::read(root, scripts)?;
    let there: HashSet<&PathBuf> = round.to_check.iter().map(|at| &round.files[*at]).collect();
    let gone = known.keys().filter(|path| !there.contains(path)).count();
    let changed = round.to_check.iter().filter(|at| {
        let judged = round.judged(**at);
        round.current(**at, known, &judged).is_none()
    });
    Ok(changed.count() + gone)
}

/// What all the models of a folder are checked with, read once for them, as the command does.
struct Round {
    folder: Folder,
    files: Vec<PathBuf>,
    /// The ranks of those that are checked: a script that may not run is not.
    to_check: Vec<usize>,
    sizes: Option<Sizes>,
    limits: Judges,
    left_out: Arc<LeftOut>,
    /// None when they are not understood.
    modules: Option<Modules>,
    variants: OfFolder,
    scripts: Scripts,
}

impl Round {
    fn read(root: &Path, scripts: Scripts) -> io::Result<(Self, Whole, Option<Locked>)> {
        fn apart<T>(read: Result<T, ProjectError>) -> (Option<T>, Option<String>) {
            match read {
                Ok(read) => (Some(read), None),
                Err(error) => (None, Some(error.to_string())),
            }
        }
        let folder = Folder::open(root)?;
        let found = folder.models_and_scripts();
        let (sizes, not_corrected) = apart(project::sizes(&folder));
        let (limits, not_judged) = apart(Judges::read(&folder, &found.files));
        let (left_out, not_left_out) = apart(project::left_out(&folder));
        let (modules, modules_not_known) = apart(project::modules(&folder));
        let mut variants = OfFolder::list(&folder);
        let mut without_model = mem::take(&mut variants.without_model);
        without_model.extend(crate::variants::others_without_model(&folder));
        let misnamed = validate::misnamed(&folder);
        let whole = Whole {
            not_corrected,
            not_judged,
            not_left_out,
            modules_not_known,
            unseen: validate::unseen(&folder, &found),
            helpers: validate::helpers(&folder, &misnamed),
            misnamed,
            unread: variants.unread(),
            without_model,
        };
        let files = found.files;
        let of_scripts = files.iter().filter(|file| is_script(file));
        let of_scripts: Vec<String> = of_scripts
            .map(|file| facts::relative(&folder, file))
            .collect();
        let locked = match of_scripts.is_empty() {
            true => None,
            false => scripts.ask(&folder).err().map(|project| Locked {
                scripts: of_scripts,
                project,
            }),
        };
        let may_run = |at: &usize| locked.is_none() || !is_script(&files[*at]);
        let round = Self {
            to_check: (0..files.len()).filter(may_run).collect(),
            folder,
            files,
            sizes,
            limits: limits.unwrap_or_default(),
            left_out: Arc::new(left_out.unwrap_or_default()),
            modules,
            variants,
            scripts,
        };
        Ok((round, whole, locked))
    }

    fn judged(&self, at: usize) -> Judged {
        let file = &self.files[at];
        // A script is written in metres.
        let sizes = self.sizes.as_ref().filter(|_| !is_script(file));
        Judged {
            variants: self.variants.stamps(file),
            limits: self.limits.of(at),
            size: sizes.and_then(|sizes| sizes.of(&self.folder.locate(file).ok()?)),
            left_out: self.left_out.clone(),
            modules: self.modules.filter(|_| is_script(file)),
        }
    }

    /// What is known of a model, when nothing changed of it.
    fn current<'a>(
        &self,
        at: usize,
        known: &'a HashMap<PathBuf, Arc<Record>>,
        judged: &Judged,
    ) -> Option<&'a Arc<Record>> {
        let file = &self.files[at];
        let record = known.get(file)?;
        let is_current = record.judged == *judged && record.files.is_current(&self.folder, file);
        is_current.then_some(record)
    }

    /// Checks one model, unless nothing changed of it. None once it is stopped.
    fn one(
        &mut self,
        at: usize,
        known: &HashMap<PathBuf, Arc<Record>>,
        stop: &Stop,
    ) -> Option<Told> {
        if stop.is_asked() {
            return None;
        }
        let file = self.files[at].clone();
        let name = facts::relative(&self.folder, &file);
        // Asked for each: the project may be taken from the list meanwhile.
        let trusted = match is_script(&file).then(|| self.scripts.ask(&self.folder)) {
            Some(Err(project)) => return Some(Told::Locked(file, name, project)),
            Some(Ok(trusted)) => Some(trusted),
            None => None,
        };
        let judged = self.judged(at);
        if let Some(record) = self.current(at, known, &judged) {
            return Some(Told::Model(record.clone(), false));
        }

        let (model, began) = (Stamp::of(&file), SystemTime::now());
        let mut sources = Sources::default();
        let find = || match trusted {
            None => {
                let said = (self.sizes.as_ref(), &judged.limits);
                let found =
                    validate::check(&self.folder, &file, said, &mut self.variants, &mut sources);
                found.map_err(|failure| failure.of(&file))
            }
            Some(trusted) => {
                let script = trusted.script(&file);
                let script = script.map_err(|error| Failure::unreadable(&file, error.to_string()));
                script.and_then(|script| {
                    let script = Script::of(script, &file);
                    let script = script.beside(self.scripts.clone(), stop.clone());
                    let limits = &judged.limits;
                    let tried = tries::check(
                        &script,
                        limits,
                        self.modules,
                        &mut self.variants,
                        tries::LONGEST,
                    );
                    sources = sources_of(script.used(), script.path());
                    tried.map(Found::from)
                })
            }
        };
        let found = catch_unwind(AssertUnwindSafe(find))
            .unwrap_or_else(|cause| Err(panicked(&file, &*cause).into()));
        let unread = self.variants.unread();
        // What was found then is of a script that was cut short.
        if stop.is_asked() {
            return None;
        }
        let files = Version::new(&self.folder, &file, model, sources, began);
        let words = Words::of(name, found, self.folder.root());
        let record = Record {
            path: file,
            checked: words.checked,
            worst: words.worst,
            said: words.said,
            count: words.count,
            unread,
            judged,
            files,
        };
        Some(Told::Model(Arc::new(record), true))
    }
}

/// What is said of a model, before what it was made of is known.
struct Words {
    checked: Checked,
    worst: Option<Worst>,
    said: Vec<Said>,
    count: usize,
}

impl Words {
    fn of(name: String, found: Result<Found, Failure>, root: &Path) -> Self {
        let (mut checked, facts) = Checked::of(name, found);
        let mut said = Vec::new();
        if let Some(error) = &mut checked.error {
            error.name_from(root);
            said.push(of_error("error", error.message(), error, root));
        }
        for broken in &mut checked.broken {
            broken.error.name_from(root);
            let what = broken.message();
            said.push(of_error(&what, &what, &broken.error, root));
        }
        let findings = &checked.findings;
        let has = |kind| findings.iter().any(|finding| finding.kind == kind);
        let worst = if checked.error.is_some() {
            Some(Worst::Unread)
        } else if !checked.broken.is_empty() {
            Some(Worst::Broken)
        } else if has(FindingKind::WrongKind) {
            Some(Worst::WrongKind)
        } else if has(FindingKind::OverLimit) {
            Some(Worst::OverLimit)
        } else {
            // One that is only an animation is no model, and has its own place in the column.
            let is_said = !findings.is_empty() && !validate::only_an_animation(findings);
            is_said.then_some(Worst::Warned)
        };
        let mut count = said.len();
        if worst.is_some() && !findings.is_empty() {
            let tree = Tree::of(&SharedString::from(checked.model.clone()), &facts);
            let facts = Facts {
                findings: findings.clone(),
                ..facts
            };
            let known = Known::of(&facts, &[], &tree);
            let none = HashSet::new();
            count += known.count(&none);
            let lines = known.lines(&none, &HashSet::new());
            said.extend(lines.into_iter().map(|line| {
                let words = known.words(line);
                Said {
                    key: known.key(line).clone(),
                    title: words.title,
                    more: words.more,
                    is_error: words.is_error,
                    line: None,
                }
            }));
        }
        Self {
            checked,
            worst,
            said,
            count,
        }
    }
}

/// Why there is no model, with its line when a script says it.
fn of_error(key: &str, what: &str, error: &output::Error, root: &Path) -> Said {
    let place = error.place();
    let line = error.script_line();
    Said {
        key: key.to_owned().into(),
        title: headed(what).into(),
        more: match place.is_empty() {
            true => WHOLE.into(),
            false => shown(&place).into(),
        },
        is_error: true,
        // The way there may go up and down again.
        line: line.and_then(|(file, line)| Some((fs::canonicalize(root.join(file)).ok()?, line))),
    }
}

/// A line of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// Of all that is as bad, by its place among them.
    Heading(usize),
    /// About the project.
    Note(usize),
    Model(usize),
    /// One thing, under its model.
    Said(usize, usize),
}

/// What was found, as it is listed: by model, the worst first, then those with the most.
#[derive(Default)]
pub struct Lines {
    lines: Vec<Line>,
    /// Their names, and how many there are of each.
    headings: Vec<(SharedString, usize)>,
    notes: Vec<Said>,
    models: Vec<Arc<Record>>,
}

impl Lines {
    /// With a query, those whose name or whose sentences have every word.
    pub fn of<'a>(
        records: impl Iterator<Item = &'a Arc<Record>> + Clone,
        whole: &Whole,
        query: Option<&Query>,
    ) -> Self {
        let mut all = Self::default();
        if query.is_none() {
            all.notes = whole.notes(records.clone());
        }
        if !all.notes.is_empty() {
            all.lines.push(Line::Heading(0));
            all.headings.push(("The project".into(), all.notes.len()));
            all.lines.extend((0..all.notes.len()).map(Line::Note));
        }
        let mut models: Vec<Arc<Record>> = records
            .filter(|record| record.worst.is_some())
            .cloned()
            .collect();
        if let Some(query) = query {
            let found = Index::new(models.iter().map(|record| record.searched())).numbers(query);
            models = found.into_iter().map(|at| models[at].clone()).collect();
        }
        models.sort_by_key(|record| (record.worst, Reverse(record.count)));
        let mut last = None;
        for (at, record) in models.iter().enumerate() {
            if record.worst != last {
                last = record.worst;
                all.lines.push(Line::Heading(all.headings.len()));
                let name = last.map(Worst::name).unwrap_or_default();
                all.headings.push((name.into(), 0));
            }
            if let Some((_, count)) = all.headings.last_mut() {
                *count += 1;
            }
            all.lines.push(Line::Model(at));
            all.lines
                .extend((0..record.said.len()).map(|one| Line::Said(at, one)));
        }
        all.models = models;
        all
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn get(&self, at: usize) -> Option<Line> {
        self.lines.get(at).copied()
    }

    pub fn heading(&self, at: usize) -> &(SharedString, usize) {
        &self.headings[at]
    }

    pub fn note(&self, at: usize) -> &Said {
        &self.notes[at]
    }

    pub fn model(&self, at: usize) -> &Arc<Record> {
        &self.models[at]
    }

    /// What tells a line from the others, whatever is found beside it.
    pub fn key(&self, line: Line) -> SharedString {
        match line {
            Line::Heading(at) => format!("check-heading-{}", self.headings[at].0).into(),
            Line::Note(at) => format!("check-note-{at}").into(),
            Line::Model(at) => format!("check-{}", self.models[at].checked.model).into(),
            Line::Said(at, one) => {
                let record = &self.models[at];
                format!("check-{}/{}", record.checked.model, record.said[one].key).into()
            }
        }
    }

    pub fn position(&self, key: &SharedString) -> Option<usize> {
        self.lines.iter().position(|line| self.key(*line) == *key)
    }
}

impl Record {
    /// Its path, and each sentence as a step of it: a search goes through all of them.
    fn searched(&self) -> PathBuf {
        let step = |words: &SharedString| words.replace('/', " ");
        let mut path = PathBuf::from(&self.checked.model);
        for said in &self.said {
            path.push(step(&said.title));
            path.push(step(&said.more));
        }
        path
    }
}

impl Whole {
    fn notes<'a>(&self, records: impl Iterator<Item = &'a Arc<Record>>) -> Vec<Said> {
        let mut notes = Vec::new();
        let mut say = |title: String, more: String, is_error| {
            notes.push(Said {
                key: SharedString::default(),
                title: title.into(),
                more: more.into(),
                is_error,
                line: None,
            });
        };
        if let Some(why) = &self.not_judged {
            let title = "The limits are not understood: none is judged";
            say(title.to_owned(), sentence(why), true);
        }
        if let Some(why) = &self.not_corrected {
            let title = "The sizes are not understood: none is corrected";
            say(title.to_owned(), sentence(why), false);
        }
        if let Some(why) = &self.not_left_out {
            let title = "The materials left out are not understood: none is";
            say(title.to_owned(), sentence(why), false);
        }
        if let Some(why) = &self.modules_not_known {
            let title = "The modules are not understood: none is on";
            say(title.to_owned(), sentence(why), true);
        }
        for what in &self.unseen {
            say(headed(what), String::new(), false);
        }
        for Unread { file, message } in self.unread_with(records) {
            say(
                format!("{} is not understood", shown(&file)),
                sentence(&message),
                false,
            );
        }
        for gone in &self.without_model {
            say(headed(&gone.what()), String::new(), false);
        }
        if !self.misnamed.is_empty() {
            say(
                headed(&validate::said_of_misnamed(&self.misnamed)),
                String::new(),
                false,
            );
        }
        notes
    }

    /// The files of variants that are not understood, each once.
    fn unread_with<'a>(&self, records: impl Iterator<Item = &'a Arc<Record>>) -> Vec<Unread> {
        let all = records.flat_map(|record| &record.unread);
        let all = self.unread.iter().chain(all);
        let all: BTreeMap<&String, &Unread> = all.map(|unread| (&unread.file, unread)).collect();
        all.into_values().cloned().collect()
    }
}

/// What `ka validate --json` writes of the folder at `root`, with no path from out of it. `is_over`
/// when every model was checked.
pub fn document(
    records: &[Arc<Record>],
    whole: &Whole,
    locked: Option<&Locked>,
    root: &Path,
    is_over: bool,
) -> serde_json::Result<String> {
    let mut counts = Counts::default();
    for record in records {
        counts.add(&record.checked);
    }
    output::document(&Validation {
        models: records.iter().map(|record| &record.checked).collect(),
        counts,
        complete: is_over && whole.unseen.is_empty(),
        not_corrected: whole.not_corrected.clone(),
        not_judged: whole.not_judged.clone(),
        not_left_out: whole.not_left_out.clone(),
        modules_not_known: whole.modules_not_known.clone(),
        unread_variants: whole.unread_with(records.iter()),
        without_model: whole.without_model.clone(),
        scripts_not_run: locked.map(|locked| NotRun {
            scripts: locked.scripts.clone(),
            project: up_to(&locked.project.root, root),
            why: locked.project.why.clone(),
        }),
        helpers: whole.helpers.clone(),
        misnamed: whole.misnamed.clone(),
    })
}

/// The way from a folder up to the root of its project, which holds it.
fn up_to(project: &Path, folder: &Path) -> String {
    let steps = folder
        .strip_prefix(project)
        .map_or(0, |below| below.iter().count());
    match steps {
        0 => ".".to_owned(),
        steps => vec![".."; steps].join("/"),
    }
}
