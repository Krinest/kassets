//! `ka export --all --plan`: what an engine would get, in words and in JSON. Nothing is written.

use std::path::Path;

use kassets_core::engine::parts::PartsOf;
use kassets_core::engine::plan::{Needer, Plan, Shared, State, Wanted, Why, Work};
use kassets_core::project;
use kassets_core::solids::grouped;
use serde::Serialize;

use crate::engine;
use crate::inspect::table;
use crate::named::ENDING;
use crate::output::{self, Code, Failure, shown};
use crate::validate::listable;
use crate::wanted::{self, in_words, listed};

/// How many of what places an output its row says. The JSON says them all.
const MOST_NAMED: usize = 3;
/// The same of the parts of an output that went, that came or that have other pieces.
const MOST_PARTS: usize = 8;

#[derive(Serialize)]
struct Report<'a> {
    /// The folder of the build, from the root of the project.
    folder: &'a str,
    /// The root of the project, a whole path.
    project: String,
    /// Whether the last build is already what is asked for.
    is_same: bool,
    /// Whether a build would write something: not when something stops it, nor when no model is asked for.
    is_to_write: bool,
    counts: Counts,
    /// All that the build would have, each after those it places.
    outputs: Vec<Output<'a>>,
    /// Those that are never made and are needed: nothing would be written.
    stopped: Vec<Stopped<'a>>,
    shared: &'a [Shared],
    /// The identities of the outputs of the last build that nobody asks for any more.
    gone: &'a [String],
    /// Those of the materials and the pictures that changed.
    worn: &'a [String],
    /// The files of the last build that are missing or have another size, from its folder.
    damaged: &'a [String],
    /// Its files of pieces that go, though their outputs stay.
    pieces_gone: &'a [String],
    /// Of each output that changed, the parts that went, that came and that have other pieces.
    parts: &'a [PartsOf],
    /// The identities of the outputs that changed by what rests in them alone.
    rests_alone: &'a [String],
    /// The models and the variants that are not made.
    left: Vec<Left<'a>>,
    lost: &'a [String],
    /// When no model is asked for, the command that asks for a first one.
    settle: Option<String>,
}

#[derive(Serialize)]
struct Counts {
    new: usize,
    changed: usize,
    same: usize,
    gone: usize,
}

#[derive(Serialize)]
struct Output<'a> {
    id: &'a str,
    name: &'a str,
    source: &'a str,
    variant: Option<String>,
    wanted: Wanted,
    has_choice: bool,
    /// `always`, or `needed` when it is there because others place it.
    asked: &'static str,
    /// Their names, when it is `needed`.
    placed_by: &'a [String],
    /// The identities of all that places it.
    needed_by: &'a [String],
    state: State,
    /// The file of its pieces, from the folder of the build.
    pieces: Option<&'a str>,
    /// What was noted and broken for it now, and what was taken from a command before.
    ran: Work,
}

#[derive(Serialize)]
struct Stopped<'a> {
    id: &'a str,
    name: &'a str,
    source: &'a str,
    variant: Option<String>,
    needed_by: &'a [Needer],
    /// The command that lets it be made.
    settle: String,
}

#[derive(Serialize)]
struct Left<'a> {
    id: &'a str,
    name: &'a str,
    source: &'a str,
    variant: Option<String>,
    wanted: Wanted,
    /// What places it and is not made either, because of what is stopped.
    needed_by: &'a [Needer],
}

pub fn run(folder: Option<&Path>, trust: bool, json: bool) -> Result<Code, Failure> {
    let folder = listable(folder)?;
    let plan = match trust {
        true => engine::plan_this_time(&folder)?,
        false => engine::plan(&folder)?,
    };
    let root = project::root_of(&folder);
    let code = match plan.stopped.is_empty() {
        true => Code::Done,
        false => Code::ModelErrors,
    };
    for what in &plan.lost {
        output::message_line("warning", None, None, what);
    }
    Ok(match json {
        true => output::print_document(&Report::of(root, &plan), code),
        false => output::print(&text(root, &plan), code),
    })
}

fn file_of(variant: Option<&String>) -> Option<String> {
    variant.map(|file| format!("{file}{ENDING}"))
}

impl Counts {
    fn of(plan: &Plan) -> Self {
        let of = |state: State| plan.outputs.iter().filter(|it| it.state == state).count();
        Self {
            new: of(State::New),
            changed: of(State::Changed),
            same: of(State::Same),
            gone: plan.gone.len(),
        }
    }
}

impl<'a> Report<'a> {
    fn of(root: &Path, plan: &'a Plan) -> Self {
        let outputs = plan.outputs.iter().map(|it| {
            let (asked, placed_by) = match &it.why {
                Why::Always => ("always", &[] as &[String]),
                Why::PlacedBy(names) => ("needed", names.as_slice()),
            };
            Output {
                id: &it.id,
                name: &it.name,
                source: &it.source,
                variant: file_of(it.variant.as_ref()),
                wanted: it.wanted,
                has_choice: it.has_choice,
                asked,
                placed_by,
                needed_by: &it.needed_by,
                state: it.state,
                pieces: it.pieces.as_deref(),
                ran: it.work,
            }
        });
        let stopped = plan.stopped.iter().map(|it| Stopped {
            id: &it.id,
            name: &it.name,
            source: &it.source,
            variant: file_of(it.variant.as_ref()),
            needed_by: &it.needed_by,
            settle: wanted::settling(root, it),
        });
        let left = plan.left.iter().map(|it| Left {
            id: &it.id,
            name: &it.name,
            source: &it.source,
            variant: file_of(it.variant.as_ref()),
            wanted: it.wanted,
            needed_by: &it.needed_by,
        });
        Self {
            folder: &plan.folder,
            project: root.display().to_string(),
            is_same: plan.is_same(),
            is_to_write: plan.is_to_write(),
            counts: Counts::of(plan),
            outputs: outputs.collect(),
            stopped: stopped.collect(),
            shared: &plan.shared,
            gone: &plan.gone,
            worn: &plan.worn,
            damaged: &plan.damaged,
            pieces_gone: &plan.pieces_gone,
            parts: &plan.parts,
            rests_alone: &plan.rests_alone,
            left: left.collect(),
            lost: &plan.lost,
            settle: match plan.is_unasked() {
                true => wanted::asking(root, plan),
                false => None,
            },
        }
    }
}

/// Whether an output had work of one kind.
type HasWork = fn(&Work) -> bool;

/// What is to be written first, then what is not.
fn text(root: &Path, plan: &Plan) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for (state, word) in [
        (State::New, "new"),
        (State::Changed, "changed"),
        (State::Same, "the same"),
    ] {
        for output in plan.outputs.iter().filter(|it| it.state == state) {
            let why = match &output.why {
                Why::Always => "always".to_owned(),
                Why::PlacedBy(names) => {
                    let names: Vec<&str> = names.iter().map(String::as_str).collect();
                    format!("placed by {}", listed(&names, MOST_NAMED))
                }
            };
            rows.push(vec![
                word.to_owned(),
                shown(&output.id),
                shown(&output.name),
                shown(&why),
            ]);
        }
    }
    for id in &plan.gone {
        rows.push(vec!["not asked for".to_owned(), shown(id)]);
    }
    for left in &plan.left {
        let why = match left.wanted {
            Wanted::Never => in_words(left.wanted).to_owned(),
            _ if left.needed_by.is_empty() => "on demand, and nothing places it".to_owned(),
            _ => {
                let names: Vec<&str> = left.needed_by.iter().map(|it| it.name.as_str()).collect();
                let names = listed(&names, MOST_NAMED);
                shown(&format!(
                    "on demand, and only what is stopped places it: {names}"
                ))
            }
        };
        rows.push(vec![
            "not made".to_owned(),
            shown(&left.id),
            shown(&left.name),
            why,
        ]);
    }
    let rows = table(rows);
    let mut text: String = rows
        .iter()
        .map(|row| format!("{}\n", row.trim_start()))
        .collect();

    let mut said = Vec::new();
    for shared in &plan.shared {
        said.push(of_shared(shared));
    }
    said.extend(plan.parts.iter().map(of_parts));
    if !plan.rests_alone.is_empty() {
        said.push(format!(
            "only what rests in them changed: {}",
            plan.rests_alone.join(", ")
        ));
    }
    if !plan.worn.is_empty() {
        said.push(format!(
            "changed in the materials and the pictures: {}",
            plan.worn.join(", ")
        ));
    }
    if !plan.damaged.is_empty() {
        said.push(format!(
            "missing from the build, or of another size: {}",
            plan.damaged.join(", ")
        ));
    }
    let broken = plan.outputs.iter().filter(|it| it.pieces.is_some());
    let broken: Vec<&str> = broken.map(|it| it.id.as_str()).collect();
    if !broken.is_empty() {
        said.push(format!("with their pieces: {}", broken.join(", ")));
    }
    if !plan.pieces_gone.is_empty() {
        said.push(format!(
            "pieces that leave the build: {}",
            plan.pieces_gone.join(", ")
        ));
    }
    // What was done for the outputs, and what was taken from a command before.
    let work: [(&str, HasWork); 4] = [
        ("movements noted", |it| it.noted > 0),
        ("movements kept", |it| it.movements_kept > 0),
        ("pieces broken", |it| it.broken > 0),
        ("pieces kept", |it| it.pieces_kept > 0),
    ];
    for (what, is_it) in work {
        let ids = plan.outputs.iter().filter(|it| is_it(&it.work));
        let ids: Vec<&str> = ids.map(|it| it.id.as_str()).collect();
        if !ids.is_empty() {
            said.push(format!("{what}: {}", ids.join(", ")));
        }
    }
    if !plan.gone.is_empty() {
        said.push(
            "what is not asked for leaves the build: its files in the engine stay".to_owned(),
        );
    }
    if plan.is_index_alone() {
        said.push("the outputs are the same: only what the index says of them changes".to_owned());
    }
    for stopped in &plan.stopped {
        said.push(format!("stopped: {}", wanted::stopped(root, stopped)));
    }
    if plan.is_unasked() {
        said.push(wanted::nothing_asked(root, plan));
    }
    if !text.is_empty() {
        text.push('\n');
    }
    for line in said {
        text.push_str(&format!("{}\n", shown(&line)));
    }
    let Counts {
        new,
        changed,
        same,
        gone,
    } = Counts::of(plan);
    let counts = [
        (new, "new"),
        (changed, "changed"),
        (same, "the same"),
        (gone, "not asked for any more"),
    ];
    let counts = counts.iter().filter(|(count, _)| *count > 0);
    let counts: Vec<String> = counts
        .map(|(count, of)| format!("{} {of}", grouped(*count as u64)))
        .collect();
    let counts = match plan.is_unasked() {
        true => "nothing is written".to_owned(),
        false => counts.join(", "),
    };
    text.push_str(&format!("{}: {counts}\n", shown(&plan.folder)));
    text
}

/// What is lost with a part that went or that has other pieces, and what keeps one.
pub const LOST: &str = "What was noted of a part that is gone, or of pieces that are not the same, is \
                        lost. A part that is renamed stays the same with `id`";

/// What became of the parts of an output, in words: those that went, that came, that have other pieces and that
/// have none any more. The JSON names them all.
pub fn fates(parts: &PartsOf) -> [Option<String>; 4] {
    let said = |ids: &[String], one: &str, several: &str| {
        let ids = ids.iter().map(|id| match id.as_str() {
            "" => "its root",
            id => id,
        });
        let ids: Vec<&str> = ids.collect();
        let does = if ids.len() == 1 { one } else { several };
        (!ids.is_empty()).then(|| format!("{} {does}", listed(&ids, MOST_PARTS)))
    };
    [
        said(&parts.gone, "is gone", "are gone"),
        said(&parts.came, "is new", "are new"),
        said(&parts.other_pieces, "has other pieces", "have other pieces"),
        said(
            &parts.no_pieces,
            "has no pieces any more",
            "have no pieces any more",
        ),
    ]
}

/// The same in a sentence, with what is lost.
pub fn of_parts(parts: &PartsOf) -> String {
    let all: Vec<String> = fates(parts).into_iter().flatten().collect();
    let mut text = format!("in {}, {}", parts.output, all.join("; "));
    if parts.is_lost() {
        text.push_str(&format!(". {LOST}"));
    }
    text
}

/// Who goes where, once an output of before is several, or several are one.
fn of_shared(shared: &Shared) -> String {
    let who = shared.who.iter();
    let who: Vec<String> = who.map(|(by, now)| format!("{by} gets {now}")).collect();
    let all = |ids: &[String]| ids.join(" and ");
    let is_parted = shared.before.len() == 1;
    format!(
        "{} {} now {}{}: {}. What was added in the engine to one that goes does not follow",
        all(&shared.before),
        if is_parted { "is" } else { "are" },
        if is_parted { "" } else { "one, " },
        all(&shared.now),
        who.join(", ")
    )
}
