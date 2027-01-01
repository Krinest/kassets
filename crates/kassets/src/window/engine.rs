//! What the project gives an engine, for the page that shows it. The plan is made, and the build is
//! written, by what `ka export --all` calls, in a thread of its own. Then what is said of a plan, as
//! lines and sentences. Plain values, which know nothing of a window.

use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;

use gpui_kit::SharedString;
use kassets_core::engine::parts::PartsOf;
use kassets_core::engine::plan::{self, Needer, Plan, Planned, State, Stopped, Wanted, Why};
use kassets_core::scripts::is_script;
use kassets_core::solids::grouped;
use kassets_core::{Folder, project, refusal};
use kassets_render::{Scripts, Untrusted};
use kassets_script::Stop as Stopping;

use super::said::sentence;
use crate::engine::{self, Memory};
use crate::output::shown;
use crate::planned::{LOST, fates};

/// The one of a main thread, where the command runs the same scripts.
const STACK: usize = 8 << 20;

/// More than this are only counted, in a message and in what it lists.
const MOST: usize = 10;

/// What is said of the parts of an output, in lines: more than this are folded under the first.
const MOST_UNFOLDED: usize = 2;

pub const NOBODY: &str = "No model is asked for";

type Wake = Arc<dyn Fn() + Send + Sync>;

/// The three words, by their ranks.
pub const WORDS: [(&str, &str); 3] = [
    ("always", "Always"),
    ("on-demand", "On demand"),
    ("never", "Never"),
];
pub const ALWAYS: usize = 0;
pub const ON_DEMAND: usize = 1;
pub const NEVER: usize = 2;

fn rank(wanted: Wanted) -> usize {
    match wanted {
        Wanted::Always => ALWAYS,
        Wanted::OnDemand => ON_DEMAND,
        Wanted::Never => NEVER,
    }
}

/// What a work gives.
pub enum Told {
    /// The plan, and the root of the project that its paths go from.
    Planned(Plan, PathBuf),
    /// The build was written as this plan says.
    Built(Plan),
    /// Nobody said that the scripts of the project may run.
    Locked(Untrusted),
    Failed {
        /// The file, and its line when it is a script. Empty when it is of the whole project.
        place: String,
        why: String,
    },
}

impl Told {
    fn failed(why: &str) -> Self {
        Self::Failed {
            place: String::new(),
            why: sentence(why),
        }
    }
}

/// A plan that is being made, or a build that is being written. What it gives is lost once it is dropped,
/// and a plan is stopped then: another one takes its place.
pub struct Work {
    told: Receiver<Told>,
    pub is_build: bool,
    stop: Stopping,
}

impl Drop for Work {
    fn drop(&mut self) {
        // A build that is being written goes on to its end.
        if !self.is_build {
            self.stop.stop();
        }
    }
}

impl Work {
    /// `folder` is the opened one. `wake` is called in the thread of the work once it is over. What
    /// did not change since the plan before is taken from `memory`.
    pub fn new(
        folder: Folder,
        (scripts, memory): (Scripts, Arc<Mutex<Memory>>),
        is_build: bool,
        wake: Option<Wake>,
    ) -> Self {
        let (say, told) = mpsc::channel();
        let not_begun = say.clone();
        let stop = Stopping::default();
        let stopped = stop.clone();
        let run = move || {
            let done = || work(&folder, (&scripts, &memory), is_build, stopped);
            let done = catch_unwind(AssertUnwindSafe(done));
            // Nobody listens any more when another one took its place.
            let _ = say.send(done.unwrap_or_else(|_| Told::failed("a mistake of Kassets")));
            if let Some(wake) = &wake {
                wake();
            }
        };
        let thread = thread::Builder::new()
            .name("plan for an engine".into())
            .stack_size(STACK);
        if let Err(error) = thread.spawn(run) {
            let _ = not_begun.send(Told::failed(&error.to_string()));
        }
        Self {
            told,
            is_build,
            stop,
        }
    }

    /// One that is over already.
    #[cfg(test)]
    pub fn over(told: Told, is_build: bool) -> Self {
        let (say, gives) = mpsc::channel();
        say.send(told).unwrap();
        Self {
            told: gives,
            is_build,
            stop: Stopping::default(),
        }
    }

    /// What it gives, once. Never waits.
    pub fn take(&self) -> Option<Told> {
        match self.told.try_recv() {
            Ok(told) => Some(told),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Told::failed("it ended before its end")),
        }
    }
}

fn work(
    folder: &Folder,
    (scripts, memory): (&Scripts, &Mutex<Memory>),
    is_build: bool,
    stop: Stopping,
) -> Told {
    let project = match project::open(folder) {
        Ok(project) => project,
        Err(error) => return Told::failed(&refusal(&error)),
    };
    if project.has_script()
        && let Err(locked) = scripts.ask(folder)
    {
        return Told::Locked(locked);
    }
    // The list was asked just above: it is the one that this window was given.
    let done = match is_build {
        true => engine::build(&project, Some(memory)).map(|(plan, _)| Told::Built(plan)),
        false => engine::plan_kept(&project, memory, stop)
            .map(|plan| Told::Planned(plan, project.root().to_owned())),
    };
    done.unwrap_or_else(|failure| {
        let mut error = failure.into_error();
        error.name_from(project.root());
        let place = match error.script_line() {
            Some(_) => error.place(),
            None => {
                let place = Some(error.place()).filter(|place| !place.is_empty());
                let place = error.file().map(str::to_owned).into_iter().chain(place);
                place.collect::<Vec<_>>().join(", ")
            }
        };
        Told::Failed {
            place: shown(&place),
            why: sentence(error.message()),
        }
    })
}

/// Writes one of the three words where the project says it: for the background.
pub fn want(folder: &Folder, on: &On, to: usize) -> Result<(), String> {
    let to = match to {
        ALWAYS => Wanted::Always,
        NEVER => Wanted::Never,
        _ => Wanted::OnDemand,
    };
    let done = plan::want(folder, &on.source, on.variant.as_deref(), to);
    done.map(drop).map_err(|error| error.to_string())
}

/// What a word is said of: a model, or one of its variants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct On {
    /// From the root of the project.
    pub source: String,
    pub variant: Option<String>,
}

impl On {
    fn of(source: &str, variant: Option<&String>) -> Self {
        Self {
            source: source.to_owned(),
            variant: variant.cloned(),
        }
    }
}

/// A line of the page.
#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    Heading {
        name: &'static str,
        count: usize,
        /// Whether what is under it is there, when that can be changed.
        is_open: Option<bool>,
    },
    Output {
        id: SharedString,
        name: SharedString,
        why: SharedString,
        /// Empty for what is not made.
        state: &'static str,
    },
    /// What became of some parts of the output over it since the last build.
    Parts {
        output: SharedString,
        /// Its place among those of its output.
        at: usize,
        said: SharedString,
        /// Whether something that was noted is lost with them.
        is_lost: bool,
        /// On the first one, when the others can be folded.
        fold: Option<Fold>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fold {
    pub is_open: bool,
    /// How many lines it hides.
    pub more: usize,
}

impl Line {
    pub fn is(&self, id: &str) -> bool {
        matches!(self, Self::Output { id: its, .. } if **its == *id)
    }
}

/// A message over the lines.
#[derive(Debug, PartialEq, Eq)]
pub struct Note {
    pub title: SharedString,
    pub text: Option<SharedString>,
    /// Who goes where.
    pub rows: Vec<(SharedString, SharedString)>,
    /// None when nothing is stopped by it.
    pub stop: Option<Stop>,
}

/// A model that is never made and that is needed: the two ways out.
#[derive(Debug, PartialEq, Eq)]
pub struct Stop {
    pub name: SharedString,
    pub on: On,
    /// The first of those that place it: its name, and its model from the root of the project.
    pub needer: Option<(SharedString, String)>,
}

/// What is said beside the lines of the one that is chosen.
#[derive(Debug, PartialEq, Eq)]
pub struct About {
    pub id: SharedString,
    pub name: SharedString,
    /// None for an output of before whose model is not known any more.
    pub said: Option<Said>,
    pub links: Vec<Link>,
    /// What becomes of it in the engine, when it is not made.
    pub in_the_engine: Option<&'static str>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Said {
    pub on: On,
    /// The rank of the word.
    pub word: usize,
    /// The name of its model, for one that is made with settings: the word is of that model.
    pub whole: Option<SharedString>,
    /// Why no word can be said of it, or not all of them.
    pub limit: Option<Limit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// It stays in the script of another one, which has no line of its own.
    NoWord,
    /// It is a file, which is never made by itself.
    NotAlways,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Link {
    Heading(&'static str),
    To {
        name: SharedString,
        id: SharedString,
    },
}

fn text(what: &str) -> SharedString {
    shown(what).into()
}

/// `a`, `a and b`, `a, b and c`, or the first two and how many more.
fn list(names: &[String]) -> String {
    let named = |names: &[String]| {
        let names: Vec<String> = names.iter().map(|name| shown(name)).collect();
        names.join(", ")
    };
    match names {
        [] => String::new(),
        [one] => shown(one),
        [first @ .., last] if names.len() < 4 => format!("{} and {}", named(first), shown(last)),
        _ => format!(
            "{} and {} more",
            named(&names[..2]),
            grouped(names.len() as u64 - 2)
        ),
    }
}

/// The names to read of the outputs, by their identities.
fn names_of(plan: &Plan) -> HashMap<&str, &str> {
    let outputs = plan.outputs.iter();
    outputs
        .map(|it| (it.id.as_str(), it.name.as_str()))
        .collect()
}

fn names_to_read(needers: &[Needer]) -> Vec<String> {
    needers.iter().map(|it| it.name.clone()).collect()
}

fn why(output: &Planned, names: &HashMap<&str, &str>) -> SharedString {
    match &output.why {
        Why::PlacedBy(names) => format!("Placed by {}", list(names)).into(),
        Why::Always if output.needed_by.is_empty() => "Always".into(),
        Why::Always => {
            let placing = output.needed_by.iter().map(|id| {
                let name = names.get(id.as_str());
                name.map_or_else(|| id.clone(), |name| (*name).to_owned())
            });
            let placing: Vec<String> = placing.collect();
            format!("Always, and placed by {}", list(&placing)).into()
        }
    }
}

/// The identity of an output without its settings: that of its model, or of its variant.
fn whole_of(id: &str) -> &str {
    let whole = id.split('#').next().unwrap_or(id);
    whole.strip_suffix("~mirrored").unwrap_or(whole)
}

/// The last step of an identity, for one that has no name any more. A value may hold a `/`.
fn last_step(id: &str) -> &str {
    let end = id.find('#').unwrap_or(id.len());
    let start = id[..end].rfind('/').map_or(0, |at| at + 1);
    &id[start..]
}

fn is_same(output: &Planned) -> bool {
    matches!(output.state, State::Same)
}

/// How many outputs a build would write.
pub fn to_write(plan: &Plan) -> usize {
    plan.outputs.iter().filter(|it| !is_same(it)).count()
}

/// What is beside the name of the page in the column.
pub fn count(plan: &Plan) -> SharedString {
    match (plan.stopped.is_empty(), to_write(plan)) {
        (false, _) => "!".into(),
        (_, 0) => SharedString::default(),
        (_, many) => grouped(many as u64).into(),
    }
}

fn many(count: usize) -> String {
    grouped(count as u64)
}

/// `1 output`, `8 outputs`.
pub fn outputs(count: usize) -> String {
    match count {
        1 => "1 output".to_owned(),
        count => format!("{} outputs", many(count)),
    }
}

/// The plan in a sentence.
pub fn summary(plan: &Plan) -> String {
    if !plan.stopped.is_empty() {
        return "Stopped: nothing will be written".to_owned();
    }
    if plan.is_unasked() {
        return format!("{NOBODY}: nothing will be written");
    }
    let is_new = |it: &&Planned| matches!(it.state, State::New);
    let new = plan.outputs.iter().filter(is_new).count();
    let changed = to_write(plan) - new;
    let same = plan.outputs.len() - new - changed;
    if plan.is_same() {
        return match same {
            1 => "1 output, as it was written".to_owned(),
            same => format!("{}, all as they were written", outputs(same)),
        };
    }
    let counted = |count: usize, what: &str| (count > 0).then(|| format!("{} {what}", many(count)));
    let said = [
        counted(new, "new"),
        counted(changed, "changed"),
        Some(format!("{} the same", many(same))),
        counted(plan.gone.len(), "no longer asked for"),
        // The outputs that wear them may be the same.
        match plan.worn.len() {
            0 => None,
            1 => Some("1 material or picture changed".to_owned()),
            worn => Some(format!("{} materials or pictures changed", many(worn))),
        },
        match plan.damaged.len() {
            0 => None,
            1 => Some("1 file of the build missing or damaged".to_owned()),
            damaged => Some(format!(
                "{} files of the build missing or damaged",
                many(damaged)
            )),
        },
        plan.is_index_alone()
            .then(|| "what is said of them changed".to_owned()),
    ];
    said.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

/// The lines, by group: what is to write comes first. `is_open` is for those that are the same, which
/// are there anyway when there is nothing else to see. `unfolded` are the outputs whose parts are all said.
pub fn lines(plan: &Plan, is_open: bool, unfolded: &HashSet<String>) -> Vec<Line> {
    let names = names_of(plan);
    let parts = plan.parts.iter().map(|it| (it.output.as_str(), it));
    let parts: HashMap<&str, &PartsOf> = parts.collect();
    let line = |output: &Planned| Line::Output {
        id: output.id.clone().into(),
        name: text(&output.name),
        why: why(output, &names),
        state: match output.state {
            State::New => "New",
            State::Changed => "Changed",
            State::Same => "The same",
        },
    };
    let with_parts = |output: &Planned| {
        let mut all = vec![line(output)];
        if let Some(of) = parts.get(output.id.as_str()) {
            all.extend(parts_lines(of, unfolded.contains(output.id.as_str())));
        }
        all
    };
    let (same, mut write): (Vec<&Planned>, Vec<&Planned>) =
        plan.outputs.iter().partition(|output| is_same(output));
    write.sort_by_key(|output| matches!(output.state, State::Changed));
    let is_bare = write.is_empty() && plan.stopped.is_empty();
    let gone: HashSet<&String> = plan.gone.iter().collect();
    let left: Vec<Line> = (plan.left.iter())
        .filter(|left| !gone.contains(&left.id))
        .map(|left| Line::Output {
            id: left.id.clone().into(),
            name: text(&left.name),
            why: match left.wanted {
                Wanted::Never => "Never made".into(),
                Wanted::Always | Wanted::OnDemand if left.needed_by.is_empty() => {
                    "On demand, and nothing places it".into()
                }
                Wanted::Always | Wanted::OnDemand => {
                    let names = list(&names_to_read(&left.needed_by));
                    format!("On demand, and only what is stopped places it: {names}").into()
                }
            },
            state: "",
        })
        .collect();
    let gone = plan.gone.iter().map(|id| Line::Output {
        id: id.clone().into(),
        name: name_of(plan, id),
        why: "Leaves the build. Its files in the engine stay".into(),
        state: "Not asked for",
    });
    let mut lines = Vec::new();
    let mut group = |name, is_open: Option<bool>, all: Vec<Line>| {
        if all.is_empty() {
            return;
        }
        lines.push(Line::Heading {
            name,
            count: all
                .iter()
                .filter(|it| matches!(it, Line::Output { .. }))
                .count(),
            is_open,
        });
        if is_open != Some(false) {
            lines.extend(all);
        }
    };
    group(
        "To write",
        None,
        write.into_iter().flat_map(&with_parts).collect(),
    );
    group("No longer asked for", None, gone.collect());
    let is_open = (!is_bare).then_some(is_open);
    group(
        "The same",
        is_open,
        same.into_iter().flat_map(&with_parts).collect(),
    );
    group("Not made", None, left);
    lines
}

/// What became of the parts of an output, as the command says it. What is lost comes first: folded, it is what is
/// seen.
fn parts_lines(of: &PartsOf, is_open: bool) -> Vec<Line> {
    let [gone, came, other_pieces, no_pieces] = fates(of);
    let lost = [gone, other_pieces, no_pieces].into_iter().flatten();
    let why = of.is_lost().then(|| format!("{LOST}."));
    let lost = lost.chain(why).map(|said| (said, true));
    let all = lost.chain(came.map(|said| (said, false)));
    let mut lines: Vec<Line> = all
        .enumerate()
        .map(|(at, (said, is_lost))| Line::Parts {
            output: of.output.clone().into(),
            at,
            said: text(&said),
            is_lost,
            fold: None,
        })
        .collect();
    let count = lines.len();
    if count > MOST_UNFOLDED {
        if let Some(Line::Parts { fold, .. }) = lines.first_mut() {
            let more = count - 1;
            *fold = Some(Fold { is_open, more });
        }
        if !is_open {
            lines.truncate(1);
        }
    }
    lines
}

/// The name to read of an output, or else the end of its identity.
fn name_of(plan: &Plan, id: &str) -> SharedString {
    let outputs = plan.outputs.iter().map(|it| (&it.id, &it.name));
    let left = plan.left.iter().map(|it| (&it.id, &it.name));
    let stopped = plan.stopped.iter().map(|it| (&it.id, &it.name));
    let mut all = outputs.chain(left).chain(stopped);
    let known = all.find(|(its, _)| *its == id).map(|(_, name)| name);
    text(known.map_or(last_step(id), String::as_str))
}

/// What stops the build, then the outputs that part or become one, and what the build does not say.
pub fn notes(plan: &Plan) -> Vec<Note> {
    // The word is for the whole model: its configurations are one note.
    let mut models: Vec<(On, Vec<&Stopped>)> = Vec::new();
    for it in &plan.stopped {
        let on = On::of(&it.source, it.variant.as_ref());
        match models.iter_mut().find(|(its, _)| *its == on) {
            Some((_, all)) => all.push(it),
            None => models.push((on, vec![it])),
        }
    }
    let stops = models.into_iter().map(|(on, all)| {
        let names: Vec<String> = all.iter().map(|it| it.name.clone()).collect();
        let mut needed_by: Vec<&Needer> = Vec::new();
        for needer in all.iter().flat_map(|it| &it.needed_by) {
            if !needed_by.iter().any(|it| it.id == needer.id) {
                needed_by.push(needer);
            }
        }
        let needers: Vec<String> = needed_by.iter().map(|it| it.name.clone()).collect();
        let needers = list(&needers);
        let need = if needed_by.len() == 1 { "needs" } else { "need" };
        let (is, it_or_them) = match all.len() {
            1 => ("is", "it"),
            _ => ("are", "them"),
        };
        let name = match all.as_slice() {
            [one] => text(&one.name),
            // The name of the model, without its settings.
            _ => text(last_step(whole_of(&all[0].id))),
        };
        Note {
            title: format!("{} {is} never made, and {needers} {need} {it_or_them}", list(&names))
                .into(),
            text: Some(
                format!(
                    "Nothing is written until one of the two changes: let {name} be made when it is \
                     needed, or take it out of {needers}."
                )
                .into(),
            ),
            rows: Vec::new(),
            stop: Some(Stop {
                name,
                on,
                needer: (needed_by.first()).map(|it| (text(&it.name), it.source.clone())),
            }),
        }
    });
    let shared = plan.shared.iter().map(|it| {
        let names = |ids: &[String]| {
            let names: Vec<String> = ids.iter().map(|id| name_of(plan, id).to_string()).collect();
            list(&names)
        };
        let lost: Vec<String> = (it.before.iter())
            .filter(|id| !it.now.contains(id))
            .cloned()
            .collect();
        let before = names(&it.before);
        let is_one = it.before.len() == 1;
        let title = match (is_one, it.now.len()) {
            (true, 2) => format!("{before} was one, and is now two"),
            (true, now) => format!("{before} was one, and is now {now}"),
            (false, 1) => format!("{before} are now one"),
            (false, now) => format!("{before} are now {now}"),
        };
        let mut rows: Vec<(SharedString, SharedString)> = (it.who.iter().take(MOST))
            .map(|(who, id)| {
                let to = shown(id);
                let goes = match (is_one, it.before.contains(id)) {
                    (true, true) => format!("stays on {to}"),
                    (true, false) => format!(
                        "goes to {to}: what was added to {before} in the engine does not follow"
                    ),
                    // Which one it was on is not said.
                    (false, _) => format!("is on {to} now"),
                };
                (name_of(plan, who), goes.into())
            })
            .collect();
        if let Some(more) = it.who.len().checked_sub(MOST).filter(|more| *more > 0) {
            rows.push((format!("{} more", many(more)).into(), "".into()));
        }
        let text = (!is_one && !lost.is_empty()).then(|| {
            let lost = list(&lost);
            format!("What was added to {lost} in the engine does not follow.").into()
        });
        Note {
            title: title.into(),
            text,
            rows,
            stop: None,
        }
    });
    let pieces = (!plan.pieces_gone.is_empty()).then(|| {
        let mut said: Vec<String> = (plan.pieces_gone.iter())
            .take(MOST)
            .map(|it| shown(it))
            .collect();
        let more = plan.pieces_gone.len().checked_sub(MOST);
        if let Some(more) = more.filter(|more| *more > 0) {
            said.push(format!("And {} more.", many(more)));
        }
        Note {
            title: "Pieces leave the build".into(),
            text: Some(said.join("\n").into()),
            rows: Vec::new(),
            stop: None,
        }
    });
    let lost = (!plan.lost.is_empty()).then(|| {
        let mut said: Vec<String> = plan
            .lost
            .iter()
            .take(MOST)
            .map(|it| format!("{}.", shown(it)))
            .collect();
        if let Some(more) = plan.lost.len().checked_sub(MOST).filter(|more| *more > 0) {
            said.push(format!("And {} more.", many(more)));
        }
        Note {
            title: "The build does not have all that the models have".into(),
            text: Some(said.join("\n").into()),
            rows: Vec::new(),
            stop: None,
        }
    });
    let losses = pieces.into_iter().chain(lost);
    stops.chain(shared).chain(losses).collect()
}

/// Whether something is said of this identity.
fn is_known(plan: &Plan, id: &str) -> bool {
    plan.outputs.iter().any(|it| it.id == id)
        || plan.stopped.iter().any(|it| it.id == id)
        || plan.left.iter().any(|it| it.id == id)
        || plan.gone.iter().any(|it| it == id)
}

/// What is said of an output, of a model that is not made, or of what nobody asks for any more.
pub fn about(plan: &Plan, id: &str) -> Option<About> {
    let output = plan.outputs.iter().find(|it| it.id == id);
    let stopped = plan.stopped.iter().find(|it| it.id == id);
    let left = plan.left.iter().find(|it| it.id == id);
    let is_gone = plan.gone.iter().any(|it| it == id);
    if !is_known(plan, id) {
        return None;
    }
    let said = of_model(plan, id);
    let mut links = Vec::new();
    let mut group = |name, all: Vec<Link>| {
        if !all.is_empty() {
            links.push(Link::Heading(name));
            links.extend(all);
        }
    };
    if let Some(output) = output {
        let names = names_of(plan);
        let to = |id: &String| Link::To {
            name: text(names.get(id.as_str()).copied().unwrap_or(id)),
            id: id.clone().into(),
        };
        group("Placed by", output.needed_by.iter().map(to).collect());
        let placed = plan
            .outputs
            .iter()
            .filter(|it| it.needed_by.contains(&output.id));
        group("Places", placed.map(|it| to(&it.id)).collect());
    } else {
        let stopped = stopped.map(|it| &it.needed_by);
        let needers = stopped.or(left.map(|it| &it.needed_by));
        let needers = needers.into_iter().flatten().filter_map(|it| {
            // One that is not made is there without its settings.
            let mut ids = [it.id.as_str(), whole_of(&it.id)].into_iter();
            let id = ids.find(|id| is_known(plan, id))?;
            Some(Link::To {
                name: text(&it.name),
                id: id.to_owned().into(),
            })
        });
        group("Placed by", needers.collect());
    }
    Some(About {
        id: text(id),
        name: name_of(plan, id),
        said,
        links,
        in_the_engine: match (output.is_some() || stopped.is_some(), is_gone) {
            (true, _) => None,
            (_, true) => Some(
                "It was made before, and leaves the build. Its files in the engine stay: the package \
                 there says so, and never takes them away.",
            ),
            (_, false) => Some("Nothing is made of it."),
        },
    })
}

/// The word that is said of an output, and of what. One that is gone has that of its model, when the
/// project still has it.
fn of_model(plan: &Plan, id: &str) -> Option<Said> {
    let outputs = plan.outputs.iter().map(|it| {
        let on = On::of(&it.source, it.variant.as_ref());
        (&it.id, on, it.wanted, it.has_choice)
    });
    let stopped = plan.stopped.iter().map(|it| {
        let on = On::of(&it.source, it.variant.as_ref());
        (&it.id, on, Wanted::Never, true)
    });
    let left = plan.left.iter().map(|it| {
        let on = On::of(&it.source, it.variant.as_ref());
        (&it.id, on, it.wanted, true)
    });
    let mut same = None;
    for (its, on, wanted, has_choice) in outputs.chain(stopped).chain(left) {
        if its == id {
            same = Some((on, wanted, has_choice));
            break;
        }
        if whole_of(its) == whole_of(id) {
            same.get_or_insert((on, wanted, has_choice));
        }
    }
    let (on, wanted, has_choice) = same?;
    let limit = match has_choice {
        false => Some(Limit::NoWord),
        true => (!is_script(Path::new(&on.source))).then_some(Limit::NotAlways),
    };
    Some(Said {
        on,
        word: rank(wanted),
        whole: id.contains('#').then(|| text(last_step(whole_of(id)))),
        limit,
    })
}

/// The plan once it is written: nothing of it waits any more. What became of the parts is said until the next one.
pub fn written(mut plan: Plan) -> Plan {
    for output in &mut plan.outputs {
        output.state = State::Same;
    }
    plan.shared.clear();
    plan.gone.clear();
    plan.worn.clear();
    plan.damaged.clear();
    plan.pieces_gone.clear();
    plan.is_index_same = true;
    plan
}

#[cfg(test)]
pub mod tests;
