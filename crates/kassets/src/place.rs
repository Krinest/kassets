//! `ka place`: moves, turns, adds, repeats and takes away one piece of an assembly, and keeps its settings, in
//! the text of the places given by hand. What stands on a piece goes with it. The script is run before, to
//! know its pieces, then with the new texts in memory, to know that they are right: only then are they
//! written.

use std::collections::{BTreeMap, HashMap};
use std::iter;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use clap::Args;
use kassets_core::by_hand::carrying::{Load, Taken, around, over_nothing};
use kassets_core::by_hand::repeating;
use kassets_core::by_hand::sliding::Trees;
use kassets_core::by_hand::standing::{Placer, Puts};
use kassets_core::by_hand::writing::{
    Change, Gesture, free_key, from_folder, holds_itself, not_words, save, to_millimetre, to_tenth,
    written_all,
};
use kassets_core::by_hand::{self, AIR, Does, Piece};
use kassets_core::changes::{Choices, PieceTried, TriedVariant};
use kassets_core::facts::relative;
use kassets_core::fixings;
use kassets_core::folder::FolderError;
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::made_of::Source;
use kassets_core::model::Bounds;
use kassets_core::project;
use kassets_core::scripts::asking::{asking, its_model};
use kassets_core::scripts::{self, is_script};
use kassets_core::solids::grouped;
use kassets_core::typed::{self, NotSaved, Typed};
use kassets_core::zones::Shape;
use kassets_core::{Finding, FindingKind, Folder, Limits, Model};
use kassets_script::{Fixed, Instead, Made, PutByHand, ScriptErrorKind, or_which, plain};
use serde::Serialize;

use crate::asked::{Asked, Making, setting};
use crate::inspect::not_misnamed;
use crate::named::giving_back;
use crate::output::{self, Code, Failure, shown};
use crate::script::Script;
use crate::tried::{KeptFacts, kept_in_words};
use crate::tries;

/// The pieces that a wrong key is compared with.
const MOST_COMPARED: usize = 1_000;

/// Two places nearer than this, in metres, are one. So are two turns, in degrees.
const SAME: f64 = 1e-6;

/// How far from its middle, in metres, a piece is looked at a second time: a line that falls on the edge of
/// two triangles may meet neither.
const ASIDE: f32 = 1e-4;

/// What is let through between two pieces that are against each other, in metres, as `ka validate` does.
const TOUCHES: f32 = 0.005;

#[derive(Args)]
pub struct Options {
    /// The script of the assembly
    script: PathBuf,
    /// The path of the piece, as `ka inspect` says it: yard/crate_7. Several go together, with what stands on
    /// them, and the last one named leads
    #[arg(required_unless_present = "model", value_name = "PIECE")]
    pieces: Vec<String>,
    /// Where its pivot goes, in metres, in what holds it: -1.9,0,1.2. Of several, the last one goes there, and
    /// the others keep their distances to it
    #[arg(long, value_name = "X,Y,Z", value_parser = place, allow_hyphen_values = true)]
    at: Option<[f64; 3]>,
    /// How far it goes from where it is, in metres: 0.4,0,0. Of several, each goes as far
    #[arg(long, value_name = "X,Y,Z", value_parser = place, allow_hyphen_values = true)]
    #[arg(conflicts_with_all = ["at", "model"])]
    by: Option<[f64; 3]>,
    /// Degrees around the vertical, over the turn that the script gives it. Of several, those of the last one:
    /// the others turn by as much as it does, all around the mean of their pivots. 400 is written 40
    #[arg(long, value_name = "DEGREES", value_parser = degrees, allow_hyphen_values = true)]
    turn: Option<f64>,
    /// Leave what stands on it where it is, which goes with it otherwise: --by 0,0,1 --alone
    #[arg(long, conflicts_with_all = ["away", "as_script", "model", "repeat"])]
    alone: bool,
    /// With --by, leave it there and put down as many more, each farther than the one before by that
    /// way, from pivot to pivot, and not from the end of one to the next: --by 0,0,1.2 --repeat 5
    #[arg(long, value_name = "HOW MANY", value_parser = how_many, requires = "by")]
    #[arg(conflicts_with_all = ["at", "turn", "on", "away", "as_script", "model"])]
    repeat: Option<usize>,
    /// Take it away
    #[arg(long, conflicts_with_all = ["at", "by", "turn", "as_script", "model"])]
    away: bool,
    /// Put it back as the script has it: where it puts it, with its settings and its variant
    #[arg(long, conflicts_with_all = ["at", "by", "turn", "model"])]
    as_script: bool,
    /// Put down one more piece, of this model: a script, a GLB, a glTF or an FBX of the project. It needs
    /// --at or --on
    #[arg(long, value_name = "MODEL", conflicts_with = "pieces")]
    model: Option<PathBuf>,
    /// With --model, on this piece, over its middle
    #[arg(long, value_name = "PIECE", requires = "model", conflicts_with = "at")]
    on: Option<String>,
    /// A setting of its model, kept beside its place, over what the script gives it: high=4. Again for more.
    /// Without a value, high=, the table does not keep it any more, whether the model has it or not
    #[arg(long = "setting", value_name = "NAME=VALUE", value_parser = kept_setting)]
    #[arg(conflicts_with_all = ["away", "as_script", "model", "repeat"])]
    settings: Vec<(String, String)>,
    /// The variant of its model, by its name or by its file, in place of the one that the script gives it:
    /// worn-2k4p, or none
    #[arg(long, value_name = "NAME, FILE OR NONE")]
    #[arg(conflicts_with_all = ["away", "as_script", "model", "repeat"])]
    variant: Option<String>,
    /// It is right that it meets this, as `ka validate` says it: yard/slab, or air for one that touches
    /// nothing. So is the name of a movement that it does not follow any more. Again for more
    #[arg(long, value_name = "PATH", conflicts_with_all = ["away", "as_script", "model", "repeat"])]
    meant: Vec<String>,
    /// It is not right any more that it meets this: it is warned again
    #[arg(long, value_name = "PATH", conflicts_with_all = ["away", "as_script", "model", "repeat"])]
    not_meant: Vec<String>,
    /// Write nothing, and say what would be done. A new piece has another name once it is written
    #[arg(long = "try")]
    is_try: bool,
    /// The folder files may be read from [default: the project of the script]
    #[arg(long)]
    folder: Option<PathBuf>,
}

/// A setting as `--set` reads it, or one without a value: no word of a choice is empty.
fn kept_setting(text: &str) -> Result<(String, String), String> {
    match text.split_once('=') {
        Some((name, "")) if !name.is_empty() => Ok((name.to_owned(), String::new())),
        _ => setting(text),
    }
}

fn place(text: &str) -> Result<[f64; 3], &'static str> {
    let numbers: Option<Vec<f64>> = text.split(',').map(finite).collect();
    let place = numbers.and_then(|it| <[f64; 3]>::try_from(it).ok());
    place.ok_or("a place is three numbers, in metres: -1.9,0,1.2")
}

fn degrees(text: &str) -> Result<f64, &'static str> {
    // The shorter way around, as the window writes it.
    let turn = finite(text).map(around);
    turn.ok_or("a turn is a number of degrees: 15")
}

fn how_many(text: &str) -> Result<usize, &'static str> {
    let count: Option<usize> = text.trim().parse().ok();
    let count = count.filter(|count| *count > 0);
    count.ok_or("how many more is a whole number, from 1: 5")
}

fn finite(text: &str) -> Option<f64> {
    let number: f64 = text.trim().parse().ok()?;
    number.is_finite().then_some(number)
}

/// Described in `docs/cli.md`.
#[derive(Serialize)]
struct Report {
    /// `written`, `unchanged` or `tried`.
    action: &'static str,
    /// `moved`, `put_down`, `taken_away`, `as_script`, `repeated`, `kept` or `meant`.
    gesture: &'static str,
    /// The text of the places.
    file: String,
    part: String,
    at: Option<[f64; 3]>,
    turn: f64,
    given: Option<[f64; 3]>,
    model: Option<String>,
    /// What was added to the script. None when it asks for its places already.
    script_line: Option<String>,
    /// How many pieces the text has now.
    pieces: usize,
    /// How many others the text had, that are put on now that the script asks for it.
    others: usize,
    /// What stood on the piece and went with it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    carried: Vec<AlsoPlaced>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    repeated: Vec<AlsoPlaced>,
    /// The paths of what stood on a piece that went without it, and that nothing holds up any more.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    over_nothing: Vec<String>,
    /// Whether there was too much to look at to know what stands on the piece.
    #[serde(skip_serializing_if = "is_false")]
    is_load_unknown: bool,
    /// What the text makes the piece with, then.
    #[serde(flatten)]
    kept: KeptFacts,
    /// Whether the script may move along a movement what the gesture puts at a place: `ka validate` says it.
    #[serde(skip_serializing_if = "is_false")]
    may_leave_a_motion: bool,
    /// What it is right that the piece meets, then.
    meant: Vec<String>,
    /// What is meant and not known to be met: some of what moves was not looked at.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    not_known: Vec<String>,
    /// What `meant` had that is no path, as it was written: it is taken out.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    not_paths: Vec<String>,
    /// The fixings that held, and are now too far from a part that moved, or have lost the one that was taken away.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    undone: Vec<Undone>,
    /// Why some of the fixings of what moves were not looked at: nobody knows then whether they are undone.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    fixings_not_read: Vec<String>,
}

/// A fixing that a gesture undoes.
#[derive(Serialize)]
struct Undone {
    /// The path of its point.
    fixing: String,
    what: String,
}

/// What `--json` says of a gesture of several pieces. Described in `docs/cli.md`.
#[derive(Serialize)]
struct Together {
    action: &'static str,
    /// `moved`, `taken_away` or `as_script`.
    gesture: &'static str,
    file: String,
    script_line: Option<String>,
    pieces: usize,
    others: usize,
    /// Each piece that the gesture places: those that are named, in their order, then what stands on them.
    parts: Vec<OneOfThem>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    over_nothing: Vec<String>,
    #[serde(skip_serializing_if = "is_false")]
    is_load_unknown: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    undone: Vec<Undone>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    fixings_not_read: Vec<String>,
    /// Whether the script may move along a movement what the gesture puts at a place: `ka validate` says it.
    #[serde(skip_serializing_if = "is_false")]
    may_leave_a_motion: bool,
}

/// One of the pieces that a gesture of several places.
#[derive(Serialize)]
struct OneOfThem {
    part: String,
    at: Option<[f64; 3]>,
    turn: f64,
    given: Option<[f64; 3]>,
    model: Option<String>,
    /// What holds it up and goes too. Empty for one that is named.
    carried_by: Vec<String>,
}

fn is_false(it: &bool) -> bool {
    !it
}

/// A piece that the gesture of another one places.
#[derive(Serialize)]
struct AlsoPlaced {
    part: String,
    at: Option<[f64; 3]>,
    turn: f64,
    given: Option<[f64; 3]>,
    model: Option<String>,
}

/// What is to be done, and how it is said.
struct Planned {
    /// None for one that is repeated, which stays as it is.
    gesture: Option<Gesture>,
    name: &'static str,
    key: String,
    /// After the key.
    words: String,
    /// Where it is then. None for one that is taken away.
    at: Option<[f64; 3]>,
    turn: f64,
    /// Where the script puts it. None for one that a hand put down.
    given: Option<[f64; 3]>,
    beside: Beside,
}

/// What a gesture does or says of others than its piece.
#[derive(Default)]
struct Beside {
    /// Those that it places too: what goes with the piece, or each one more.
    also: Vec<Planned>,
    /// The paths of what stood on one that goes without it.
    stood: Vec<String>,
    /// Those of them that hang then, once the script ran with the gesture.
    over_nothing: Vec<String>,
    /// Whether there was too much to look at to know what stands on it.
    is_load_unknown: bool,
    /// Of one that is repeated: whether two that follow each other overlap, by their boxes.
    is_overlapped: bool,
    /// Of several: what holds up each of those that stand on them, and goes too.
    under: HashMap<String, Vec<String>>,
}

/// An assembly, as its script makes it, and the text of its places.
struct Assembly<'a> {
    script: &'a Script,
    /// The same with the line that asks for the text, when it does not have it yet and runs with it.
    with_line: Option<Script>,
    /// With the places of the text, even when the script does not ask for them yet.
    made: Made,
    /// Whether the script asks for the text already.
    is_asked: bool,
    /// The real path of the text, whether it is there or not.
    path: PathBuf,
    text: Option<String>,
    /// What the text says.
    pieces: Vec<Piece>,
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    let file = &options.script;
    if !is_script(file) {
        not_misnamed(file)?;
        let what = "a file places nothing: a script is asked for, a .kasset";
        return Err(Failure::usage_of(file, what));
    }
    let moves = options.at.is_some() || options.by.is_some() || options.turn.is_some();
    if options.model.is_some() && options.at.is_none() && options.on.is_none() {
        let what = "--model needs --at or --on: where the piece goes";
        return Err(Failure::usage(what));
    }
    let means = !options.meant.is_empty() || !options.not_meant.is_empty();
    let given_back = options
        .settings
        .iter()
        .filter(|(_, value)| value.is_empty());
    let given_back: Vec<&String> = given_back.map(|(name, _)| name).collect();
    let is_given = |name: &&String| {
        let mut all = options.settings.iter();
        all.any(|(other, value)| other == *name && !value.is_empty())
    };
    if let Some(name) = given_back.iter().copied().find(is_given) {
        let what = format!("{name} is given a value and none: one of them");
        return Err(Failure::usage(what));
    }
    let keeps = options.settings.len() > given_back.len() || options.variant.is_some();
    let stays = means || keeps || !given_back.is_empty();
    if options.model.is_none() && !(moves || stays || options.away || options.as_script) {
        let what = "nothing to do: --at, --by, --turn, --setting, --variant, --meant, --not-meant, --away or \
                    --as-script is asked for, or --model for one more piece";
        return Err(Failure::usage(what));
    }
    if let Some(word) = options
        .meant
        .iter()
        .find(|it| options.not_meant.contains(it))
    {
        let what = format!("{word} is given to both --meant and --not-meant");
        return Err(Failure::usage(what));
    }

    let (keys, inside) = named(&options.pieces);
    let is_many = keys.len() > 1;
    if is_many && let Some(asked) = for_one(options) {
        let count = keys.len();
        let what = format!("{asked} is for one piece, and {count} are named: name one at a time");
        return Err(Failure::usage(what));
    }

    let script = Script::named(file, options.folder.as_deref())?;
    let assembly = Assembly::of(&script)?;
    // What is in a piece that is named goes with it, and a wrong path is said all the same.
    let lost = inside.iter().filter_map(|key| assembly.part(key).err());
    let lost: Vec<Failure> = lost.collect();
    let mut planned = match (&options.model, &keys[..]) {
        (Some(model), _) => assembly.one_more(model, options)?,
        (None, [key]) => {
            assembly.all_or_none(lost)?;
            match (options.repeat, options.by) {
                (Some(count), Some(way)) => assembly.repeated(key, count, way)?,
                _ if stays && !moves => {
                    let name = match (keeps, given_back.is_empty()) {
                        (true, _) => "kept",
                        (false, false) => "given_back",
                        (false, true) => "meant",
                    };
                    assembly.only_said(key, name)?
                }
                _ => assembly.with_its_load(assembly.piece(key, options)?, options),
            }
        }
        // The options were checked.
        (None, []) => return Err(Failure::usage("the path of a piece is asked for")),
        (None, keys) => assembly.several(keys, lost, options)?,
    };
    let kept = match keeps {
        true => {
            let (kept, tried) = assembly.kept(&planned.key, options)?;
            // What is said of its place is where it goes.
            if options.at.is_none() {
                assembly.hold(&mut planned, &tried)?;
            }
            Some(kept)
        }
        false => None,
    };
    // The place that is asked with settings is written as it is: they may move its root.
    planned.goes_home(!keeps || options.at.is_none(), |key| {
        assembly.by_script(key)
    });
    let before = assembly.text();
    let is_there = |word: &&String| {
        let back = (planned.key.clone(), Gesture::TakesBack((*word).clone()));
        written_all(before, &[back]).is_ok_and(|after| after != before)
    };
    let (back, absent): (Vec<&String>, Vec<&String>) = options.not_meant.iter().partition(is_there);
    let not_paths = match options.meant.is_empty() {
        true => Vec::new(),
        false => not_words(before, &planned.key),
    };
    let meant_words = said_of_meant(&options.meant, &back);
    let kept_words = kept.as_ref();
    let kept_words = kept_words.map(|kept| format!("made with {}", kept_in_words(kept)));
    let kept_words = kept_words.unwrap_or_default();
    let back_words = given_back
        .iter()
        .map(|name| format!("{name} is as the script says"));
    let back_words = back_words.collect::<Vec<_>>().join(", ");
    let words = [
        planned.words.as_str(),
        &kept_words,
        &back_words,
        &meant_words,
    ];
    let words = words.into_iter().filter(|it| !it.is_empty());
    planned.words = words.collect::<Vec<_>>().join(", ");
    let key = &planned.key;
    // What is kept comes first, as in the window.
    let keeping = kept.clone().map(|kept| {
        let was = assembly.by_script(key);
        (key.clone(), Gesture::Keeps { with: kept, was })
    });
    let mut gestures: Vec<(String, Gesture)> = keeping.into_iter().collect();
    let giving_back = given_back.iter().map(|name| Gesture::GivesBack {
        name: (*name).clone(),
        was: assembly.by_script(key),
    });
    gestures.extend(giving_back.map(|it| (key.clone(), it)));
    let placing = planned.all();
    gestures.extend(placing.filter_map(|it| Some((it.key.clone(), it.gesture.clone()?))));
    let meant = options.meant.iter().map(|it| Gesture::Means(it.clone()));
    let not_meant = options.not_meant.iter();
    let not_meant = not_meant.map(|it| Gesture::TakesBack(it.clone()));
    gestures.extend(meant.chain(not_meant).map(|it| (key.clone(), it)));
    let after = written_all(before, &gestures);
    let after = after.map_err(|why| not_understood(&assembly.name(), why))?;
    let (bytes, most) = (after.len(), by_hand::MOST_BYTES);
    if bytes as u64 > most {
        let what = format!(
            "the text of the places would have {} bytes: {} at most",
            grouped(bytes as u64),
            grouped(most)
        );
        return Err(assembly.refused(what));
    }
    // Several that go back where they are change nothing, and the script asks for nothing more. To take a word or
    // a setting back never needs the line, which would put the other places on too.
    let is_still = is_many && after == before;
    let takes_back = stays && !moves && !keeps && options.meant.is_empty();
    let line = match is_still || takes_back {
        true => None,
        false => assembly.line(&planned, keeps || !options.meant.is_empty())?,
    };
    let is_unchanged = after == before && line.is_none();
    let read = by_hand::read(&after).ok();
    let pieces = read.as_ref().map_or(0, |read| read.pieces.len());
    let mut of_piece = read.iter().flat_map(|read| &read.pieces);
    let of_piece = of_piece.find(|it| it.key == planned.key);
    let meant = of_piece.map(|it| it.meant.to_vec()).unwrap_or_default();
    let mut with = assembly.put(&planned.key).map(|it| it.with.clone());

    let mut others = 0;
    let mut not_known = Vec::new();
    let (mut undone, mut fixings_not_read) = (Vec::new(), Vec::new());
    let mut may_leave_a_motion = false;
    let mut movements: Vec<String> = Vec::new();
    if !is_unchanged {
        let changes = assembly.changes(&after, line.as_ref());
        let (now, script) = assembly.checked(&planned, &changes)?;
        with = now
            .placed
            .iter()
            .find(|it| it.key == planned.key)
            .map(|it| it.with.clone());
        if let Some(kept) = &kept {
            assembly.is_kept(&now, &planned.key, (kept, with.as_ref()))?;
        }
        not_known = assembly.met(&script, &now, &planned.key, &options.meant)?;
        (undone, fixings_not_read) = assembly.undone(&planned, &now, options.folder.as_deref());
        // What is kept may have moved its root.
        let there = now.placed.iter().find(|it| it.key == planned.key);
        if let Some(there) = there.filter(|_| keeps || !given_back.is_empty()) {
            (planned.at, planned.given) = (there.at, there.given);
        }
        let beside = &mut planned.beside;
        if !beside.stood.is_empty() {
            match hanging(&now, &beside.stood) {
                Some(keys) => beside.over_nothing = keys,
                None => beside.is_load_unknown = true,
            }
        }
        // To know it takes a run of the script at each moment. Copies are pieces of their own, that no movement
        // of the script moves.
        let is_repeated = planned.name == "repeated";
        let fixes = || planned.all().any(|it| assembly.fixes(it));
        may_leave_a_motion = !now.motions.is_empty() && (is_repeated || fixes());
        movements = now.motions.iter().map(|it| it.name.clone()).collect();
        if line.is_some() {
            // One that stays has its table written by the gesture too, unless it had a place.
            let is_new = |key: &str| assembly.says(key).is_none();
            let is_own = |it: &Planned| it.gesture.is_some() || (stays && is_new(&it.key));
            let is_other = |key: &str| {
                let mut all = planned.all();
                all.all(|it| !is_own(it) || it.key != key)
            };
            others = now.placed.iter().filter(|it| is_other(&it.key)).count();
        }
        if !options.is_try {
            assembly.write(&changes)?;
        }
    }
    let name = assembly.name().to_string_lossy().into_owned();
    let line = line.map(|(line, _)| line);
    let action = match (is_unchanged, options.is_try) {
        (true, _) => "unchanged",
        (false, true) => "tried",
        (false, false) => "written",
    };
    if json && is_many {
        let under = &planned.beside.under;
        let parts = planned.all().map(|it| OneOfThem {
            part: it.key.clone(),
            at: it.at,
            turn: it.turn,
            given: it.given,
            model: model_of(it.gesture.clone()),
            carried_by: under.get(&it.key).cloned().unwrap_or_default(),
        });
        let report = Together {
            action,
            gesture: planned.name,
            file: name,
            script_line: line,
            pieces,
            others,
            parts: parts.collect(),
            over_nothing: planned.beside.over_nothing,
            is_load_unknown: planned.beside.is_load_unknown,
            undone,
            fixings_not_read,
            may_leave_a_motion,
        };
        return Ok(output::print_document(&report, Code::Done));
    }
    if json {
        let also = planned.beside.also.into_iter().map(|it| AlsoPlaced {
            model: model_of(it.gesture),
            part: it.key,
            at: it.at,
            turn: it.turn,
            given: it.given,
        });
        let also: Vec<AlsoPlaced> = also.collect();
        let (carried, repeated) = match planned.gesture {
            Some(_) => (also, Vec::new()),
            None => (Vec::new(), also),
        };
        let report = Report {
            action,
            gesture: planned.name,
            file: name,
            part: planned.key,
            at: planned.at,
            turn: planned.turn,
            given: planned.given,
            model: model_of(planned.gesture),
            script_line: line,
            pieces,
            others,
            carried,
            repeated,
            over_nothing: planned.beside.over_nothing,
            is_load_unknown: planned.beside.is_load_unknown,
            kept: with.as_ref().map(KeptFacts::of).unwrap_or_default(),
            may_leave_a_motion,
            meant,
            not_known,
            not_paths,
            undone,
            fixings_not_read,
        };
        return Ok(output::print_document(&report, Code::Done));
    }
    let (name, of) = (shown(&name), shown(&file.to_string_lossy()));
    let absent = absent.iter().map(|word| {
        let (word, key) = (shown(&format!("{word:?}")), shown(&planned.key));
        format!("{name}: {word} is not in what {key} is meant to meet\n")
    });
    let absent: String = absent.collect();
    if is_unchanged {
        let said = match is_many {
            true => format!(
                "{name}: {} are so already, nothing to change\n{absent}",
                shown(&keys.join(", "))
            ),
            false => format!(
                "{name}: {} is so already, nothing to change\n{absent}",
                shown(&planned.key)
            ),
        };
        return Ok(output::print(&said, Code::Done));
    }
    let mut said = String::new();
    for it in planned.all() {
        let (key, words) = (shown(&it.key), shown(&it.words));
        said.push_str(&format!("{name}: {key} {words}\n"));
    }
    if planned.beside.is_overlapped {
        said.push_str(&format!(
            "{name}: two that follow each other overlap: --by goes from pivot to pivot, and not from the end \
             of one to the next\n"
        ));
    }
    said.push_str(&absent);
    if !not_paths.is_empty() {
        let what = shown(&not_paths.join(", "));
        said.push_str(&format!(
            "{name}: taken out of `meant`, as no path: {what}\n"
        ));
    }
    for word in &not_known {
        let (word, key) = (shown(&format!("{word:?}")), shown(&planned.key));
        said.push_str(&format!(
            "{name}: {word} is meant, and {key} is not known to meet it: some of what moves was not \
             looked at\n"
        ));
    }
    for it in &undone {
        said.push_str(&format!("{name}: {}\n", shown(&it.what)));
    }
    for what in &fixings_not_read {
        said.push_str(&format!("{name}: {}\n", shown(what)));
    }
    let it = if is_many { "them" } else { "it" };
    for key in &planned.beside.over_nothing {
        let key = shown(key);
        said.push_str(&format!(
            "{name}: {key} stood on {it}, and now hangs over nothing\n"
        ));
    }
    if planned.beside.is_load_unknown {
        let what = load_unknown(leaves_its_load(options), is_many);
        said.push_str(&format!("{name}: {what}\n"));
    }
    if may_leave_a_motion {
        let what = match planned.name {
            "repeated" => {
                let movements = movements.iter().map(|it| format!("{it:?}"));
                let movements = shown(&movements.collect::<Vec<_>>().join(" or "));
                format!("the copies may not go along {movements}")
            }
            _ => {
                let them = if is_many { "these pieces" } else { "it" };
                format!(
                    "{of} has movements, which may not move {them} any more: ka validate says it"
                )
            }
        };
        said.push_str(&format!("{name}: {what}\n"));
    }
    if let Some(line) = line {
        said.push_str(&format!(
            "{of}: {} is added to its ka.model\n",
            shown(&line)
        ));
    }
    if others > 0 {
        let what = match others {
            1 => "another place was in it already, and is put on too".to_owned(),
            _ => format!(
                "{} other places were in it already, and are put on too",
                grouped(others as u64)
            ),
        };
        said.push_str(&format!("{name}: {what}\n"));
    }
    if pieces == 0 && assembly.is_asked {
        said.push_str(&format!(
            "{name}: no piece is left in it, and {of} still asks for it\n"
        ));
    }
    if options.is_try {
        let is_new = |it: &Planned| matches!(it.gesture, Some(Gesture::Adds { .. }));
        said.push_str(match planned.all().any(is_new) {
            true => "nothing is written, and a new piece will have another name\n",
            false => "nothing is written\n",
        });
    }
    Ok(output::print(&said, Code::Done))
}

/// What is said of what is meant and taken back.
fn said_of_meant(meant: &[String], back: &[&String]) -> String {
    // A path begins with the root of the model: what has none is a movement, which is not met.
    let meant = meant.iter().map(|word| match word.as_str() {
        AIR => "may touch nothing".to_owned(),
        word if !word.contains('/') => format!("may not go along the movement {word:?}"),
        word => format!("may meet {word:?}"),
    });
    let back = back.iter().map(|word| match word.as_str() {
        AIR => "is warned again when it touches nothing".to_owned(),
        word if !word.contains('/') => {
            format!("is warned again when it does not go along the movement {word:?}")
        }
        word => format!("is warned again when it meets {word:?}"),
    });
    meant.chain(back).collect::<Vec<_>>().join(", ")
}

/// The pieces that are named, each once, where it is named last, or a part of it. Then these parts, which go with
/// their piece, as in the window.
fn named(pieces: &[String]) -> (Vec<String>, Vec<String>) {
    let is_in = |key: &str, other: &str| {
        let rest = key.strip_prefix(other);
        rest.is_some_and(|rest| rest.starts_with('/'))
    };
    let mut keys: Vec<String> = Vec::new();
    let mut inside: Vec<String> = Vec::new();
    for key in pieces.iter().rev() {
        // The outermost: one that holds it may be in another one too.
        let around = pieces.iter().filter(|other| is_in(key, other));
        let around = around.min_by_key(|other| other.len());
        let piece = around.unwrap_or(key);
        if !keys.contains(piece) {
            keys.push(piece.clone());
        }
        if around.is_some() && !inside.contains(key) {
            inside.push(key.clone());
        }
    }
    keys.reverse();
    inside.reverse();
    (keys, inside)
}

/// What is asked that only one piece can be given: the first of them.
fn for_one(options: &Options) -> Option<&'static str> {
    let asked = [
        (!options.meant.is_empty(), "--meant"),
        (!options.not_meant.is_empty(), "--not-meant"),
        (options.repeat.is_some(), "--repeat"),
        (!options.settings.is_empty(), "--setting"),
        (options.variant.is_some(), "--variant"),
    ];
    asked.into_iter().find_map(|(is, word)| is.then_some(word))
}

/// What is said of a piece of several that is moved: how far it went from `from`, and how it is turned now.
fn moved_words(from: Option<[f64; 3]>, at: Option<[f64; 3]>, turn: Option<f64>) -> String {
    let mut words = Vec::new();
    if let Some((at, from)) = at.zip(from) {
        let far = at.iter().zip(from).map(|(at, from)| (at - from).powi(2));
        let far = (far.sum::<f64>().sqrt() * 1e3).round();
        words.push(format!("moved {} mm", plain(far)));
    }
    if let Some(turn) = turn {
        words.push(format!("turned {} degrees", plain(turn)));
    }
    words.join(", ")
}

/// Whether what stands on the pieces stays where it is.
fn leaves_its_load(options: &Options) -> bool {
    options.alone || options.away || options.as_script
}

/// Those of these pieces that hang in a model that its script made. None when there is too much to look at.
fn hanging(made: &Made, keys: &[String]) -> Option<Vec<String>> {
    let model = &made.reading.model;
    let trees = Trees::new(Arc::new(model.clone()));
    let placer = Placer::new(model, Arc::clone(&made.stands));
    let worlds = trees.worlds(&Puts::default())?;
    over_nothing(&trees, &placer, (&made.stands.pieces[..], &worlds), keys)
}

/// What is said when there was too much to look at to know what stands on a piece, or on several.
fn load_unknown(stays: bool, is_many: bool) -> &'static str {
    match (stays, is_many) {
        (true, false) => {
            "there is too much to look at to know what stood on it, and may now hang over nothing"
        }
        (false, false) => {
            "there is too much to look at to know what stands on it: nothing else is moved"
        }
        (true, true) => {
            "there is too much to look at to know what stood on them, and may now hang over nothing"
        }
        (false, true) => {
            "there is too much to look at to know what stands on them: only what is named is moved"
        }
    }
}

/// The model of one more piece, as it is written.
fn model_of(gesture: Option<Gesture>) -> Option<String> {
    match gesture {
        Some(Gesture::Adds { model, .. }) => Some(model),
        _ => None,
    }
}

fn not_understood(file: &Path, why: String) -> Failure {
    Failure::of_kind(Code::Unreadable, "not_understood", Some(file), why)
}

/// The last step of a key: how a piece is said.
fn last(key: &str) -> &str {
    key.rsplit_once('/').map_or(key, |(_, last)| last)
}

fn said([x, y, z]: [f64; 3]) -> String {
    format!("{}, {}, {}", plain(x), plain(y), plain(z))
}

fn is_near(one: [f64; 3], other: [f64; 3]) -> bool {
    let mut both = one.iter().zip(other);
    both.all(|(one, other)| (one - other).abs() < SAME)
}

/// A text of the project. None when it is not there.
fn text_of(
    folder: &Folder,
    path: &Path,
    name: &Path,
    most: u64,
) -> Result<Option<String>, Failure> {
    let bytes = match folder.read(path, most) {
        Ok(bytes) => bytes,
        Err(FolderError::NotFound) => return Ok(None),
        Err(error) => return Err(Failure::unreadable(name, error.to_string())),
    };
    let text = String::from_utf8(bytes);
    let text = text.map_err(|_| not_understood(name, "it is not UTF-8".to_owned()))?;
    Ok(Some(text))
}

impl<'a> Assembly<'a> {
    fn of(script: &'a Script) -> Result<Self, Failure> {
        Self::of_while(script, || {})
    }

    /// `meanwhile` is what happens between the run and the reading of the text: nothing, but for a test.
    fn of_while(script: &'a Script, meanwhile: impl FnOnce()) -> Result<Self, Failure> {
        let made = script.run(&kassets_script::Asked::default());
        let (made, _) = made.map_err(|error| script.failure(error))?;
        meanwhile();
        let path = match &made.by_hand {
            Some(asked) => asked.path.clone(),
            None => own_text(script)?,
        };
        let mut assembly = Self {
            script,
            with_line: None,
            is_asked: made.by_hand.is_some(),
            made,
            path,
            text: None,
            pieces: Vec::new(),
        };
        let name = assembly.name();
        assembly.text = text_of(script.folder(), &assembly.path, &name, by_hand::MOST_BYTES)?;
        if let Some(text) = &assembly.text {
            let read = by_hand::read(text).map_err(|why| not_understood(&name, why))?;
            assembly.pieces = read.pieces;
        }
        assembly.is_made_as_read()?;
        // The text is put on with the gesture: what stands where is counted from the model that has it. One
        // that does not run with it is said once the gesture is in it, which may mend it.
        if !assembly.is_asked
            && !assembly.pieces.is_empty()
            && let Ok((_, change)) = assembly.asking()
        {
            let asks = (change.path, Arc::<str>::from(change.after));
            let script = script.with([asks].into_iter().collect::<Typed>());
            if let Ok((made, _)) = script.run(&kassets_script::Asked::default()) {
                assembly.made = made;
                assembly.is_made_as_read()?;
                assembly.with_line = Some(script);
            }
        }
        Ok(assembly)
    }

    /// Refuses a text that something else changed since the script read it: where the pieces are is counted from
    /// the one, and would be written over the other.
    fn is_made_as_read(&self) -> Result<(), Failure> {
        let asked = self.made.by_hand.as_ref();
        let is_it = asked.is_some_and(|asked| asked.path == self.path);
        if !is_it || self.made.stands.pieces[..] == self.pieces[..] {
            return Ok(());
        }
        let why = NotSaved::Changed.to_string();
        let failure = Failure::of_kind(Code::Unreadable, "unwritable", Some(&self.name()), why);
        Err(failure)
    }

    fn model(&self) -> &Model {
        &self.made.reading.model
    }

    fn text(&self) -> &str {
        self.text.as_deref().unwrap_or_default()
    }

    fn placer(&self) -> Placer {
        Placer::new(self.model(), Arc::clone(&self.made.stands))
    }

    /// The real folder of the script that asks for the places, which may not be the one that was named.
    fn asked_from(&self) -> &Path {
        match &self.made.by_hand {
            Some(asked) => &asked.from,
            None => {
                let beside = self.script.path().parent();
                beside.unwrap_or(self.script.folder().root())
            }
        }
    }

    /// The text of the places, as it is found from the current folder when it is beside the script.
    fn name(&self) -> PathBuf {
        let is_beside = self.path.parent() == self.script.path().parent();
        match self.path.file_name().filter(|_| is_beside) {
            Some(name) => self.script.given().with_file_name(name),
            None => relative(self.script.folder(), &self.path).into(),
        }
    }

    /// The script that places the pieces, as the warnings say it.
    fn script_name(&self) -> String {
        let asked = self.made.by_hand.as_ref();
        asked.map_or_else(
            || relative(self.script.folder(), self.script.path()),
            |asked| asked.script.clone(),
        )
    }

    fn refused(&self, what: impl Into<String>) -> Failure {
        Failure::usage_of(self.script.given(), what)
    }

    /// What a hand did already to a piece that is there.
    fn put(&self, key: &str) -> Option<&PutByHand> {
        self.made.placed.iter().find(|it| it.key == key)
    }

    /// The source of a part that `:make` gave in this model, by its rank.
    fn source_of(&self, part: usize) -> Option<usize> {
        let ranks = self.made.made_of.parts.get(part)?.as_ref()?;
        // The model itself is given too, before the model whose part it gives back as its own.
        let own = usize::from(self.model().parts[part].parent.is_none());
        ranks.get(own).copied()
    }

    fn is_occurrence(&self, part: usize) -> bool {
        self.source_of(part).is_some()
    }

    /// The piece that a part is in, when it is in the model of one: the outermost, as one may hold others.
    fn piece_around(&self, part: usize) -> Option<usize> {
        let parts = &self.model().parts;
        let (mut around, mut above) = (None, parts[part].parent);
        while let Some(at) = above {
            if self.is_occurrence(at) {
                around = Some(at);
            }
            above = parts[at].parent;
        }
        around
    }

    /// The part of a key, or which are near.
    fn part(&self, key: &str) -> Result<usize, Failure> {
        self.model().part_at(key).ok_or_else(|| self.not_there(key))
    }

    fn not_there(&self, key: &str) -> Failure {
        let model = self.model();
        // The first part is the model itself.
        let pieces = (1..model.parts.len())
            .filter(|at| self.is_occurrence(*at) && self.piece_around(*at).is_none());
        let pieces = pieces.take(MOST_COMPARED).map(|at| model.part_path(at));
        let pieces: Vec<String> = pieces.collect();
        let which = or_which(key, pieces.iter().map(String::as_str));
        self.refused(format!("there is no piece {key:?}{which}"))
    }

    /// Where the script puts a piece, or why no hand places it.
    fn given(&self, key: &str) -> Result<[f64; 3], Failure> {
        // One that was taken away is not in the model.
        if let Some(given) = self.put(key).and_then(|it| it.given) {
            return Ok(given);
        }
        let at = self.part(key)?;
        if let Some(around) = self.piece_around(at) {
            return Err(self.refused(self.is_inside(last(key), around)));
        }
        let script = self.script_name();
        let fixed = match self.model().parts[at].parent {
            None => Some(Fixed::Itself),
            Some(_) if !self.is_occurrence(at) => Some(Fixed::Drawn(&script)),
            Some(_) => None,
        };
        if let Some(fixed) = fixed {
            return Err(self.refused(fixed.said(last(key))));
        }
        // The model itself only holds it in 32 bits.
        let stand = self.made.stands.parts.get(at);
        let given = stand.and_then(|it| it.given.as_deref());
        let given = given.ok_or_else(|| self.not_there(key))?;
        Ok(to_millimetre(given.before.place.at()))
    }

    fn is_mirrored(&self, part: usize) -> bool {
        let mirrored = &self.made.made_of.mirrored;
        mirrored.get(part).copied().unwrap_or_default()
    }

    /// Says that a piece is in the model of another one.
    fn is_inside(&self, piece: &str, around: usize) -> String {
        let sources = &self.made.made_of.sources;
        let source = self.source_of(around).and_then(|rank| sources.get(rank));
        let holder = self.model().part_path(around);
        let name = |path: &Path| relative(self.script.folder(), path);
        let script = self.script_name();
        match source {
            Some(Source {
                file: Some(file), ..
            }) => Fixed::InFile(&name(file)).said(piece),
            Some(Source {
                line: None, script, ..
            }) => Fixed::InScript(&name(script)).said(piece),
            _ => {
                let (holder, script) = (last(&holder), &*script);
                Fixed::Stays { holder, script }.said(piece)
            }
        }
    }

    /// What the text says of a piece.
    fn says(&self, key: &str) -> Option<&Does> {
        let mut pieces = self.pieces.iter();
        pieces.find(|it| it.key == key).map(|it| &it.does)
    }

    /// Whether a gesture gives a place to a piece of the script that had none: where the script moves it does
    /// not count any more.
    fn fixes(&self, planned: &Planned) -> bool {
        let is_put = matches!(planned.gesture, Some(Gesture::Moves { at: Some(_), .. }));
        let was_put = match self.says(&planned.key) {
            Some(Does::Moves(moved)) => moved.at.is_some(),
            Some(Does::Adds(_)) => true,
            Some(Does::TakesAway { .. }) | None => false,
        };
        is_put && !was_put
    }

    /// Where the script puts a piece. None for one that a hand put down.
    fn given_to(&self, key: &str) -> Result<Option<[f64; 3]>, Failure> {
        match self.says(key) {
            Some(Does::Adds(_)) => Ok(None),
            _ => self.given(key).map(Some),
        }
    }

    /// Where the script itself puts a piece, whatever the text keeps of its settings: what `was` says of a table
    /// without a place. None for one that a hand put down.
    fn by_script(&self, key: &str) -> Option<[f64; 3]> {
        let at = match self.put(key) {
            Some(put) => put.by_script,
            None => self.given(key).ok(),
        };
        at.map(to_millimetre)
    }

    /// Where a piece is now. One that was taken away is where the script puts it.
    fn now(&self, key: &str, given: Option<[f64; 3]>) -> Result<[f64; 3], Failure> {
        // One more piece may wait for what holds it.
        let now = self.put(key).and_then(|it| it.at).or(given);
        now.ok_or_else(|| self.not_there(key))
    }

    /// What is asked of a piece that is there, or that was.
    fn piece(&self, key: &str, options: &Options) -> Result<Planned, Failure> {
        let says = self.says(key);
        let is_added = matches!(says, Some(Does::Adds(_)));
        let has_kept = matches!(says, Some(Does::Moves(moved)) if !moved.with.is_empty());
        let put = self.put(key);
        let planned = |name, gesture, words, at, given| Planned {
            gesture: Some(gesture),
            name,
            key: key.to_owned(),
            words,
            at,
            turn: 0.0,
            given,
            beside: Beside::default(),
        };
        if options.as_script {
            if is_added {
                let what = format!(
                    "{} is no piece of {}, a hand put it down: --away takes it away",
                    last(key),
                    self.script_name()
                );
                return Err(self.refused(what));
            }
            // One that waits in the text for its piece is taken out as well.
            let given = match (says, put) {
                (Some(_), put) => put.and_then(|it| it.given),
                (None, _) => Some(self.given(key)?),
            };
            let mut words = format!("is where {} puts it", self.script_name());
            if has_kept {
                words.push_str(", made as the script says");
            }
            return Ok(planned("as_script", Gesture::Leaves, words, given, given));
        }
        if options.away {
            let words = match has_kept {
                true => "taken away, with what was kept of its settings",
                false => "taken away",
            };
            let words = words.to_owned();
            return Ok(match is_added {
                true => planned("taken_away", Gesture::Leaves, words, None, None),
                false => {
                    let given = Some(self.given(key)?);
                    let was = given.map(to_millimetre);
                    planned("taken_away", Gesture::TakesAway { was }, words, None, given)
                }
            });
        }

        let given = self.given_to(key)?;
        let now = self.now(key, given)?;
        let by = |by: [f64; 3]| [now[0] + by[0], now[1] + by[1], now[2] + by[2]];
        let at = options.at.or(options.by.map(by)).map(to_millimetre);
        let turn = options.turn.map(to_tenth);
        let mut words = Vec::new();
        if put.is_some_and(|it| it.at.is_none()) {
            words.push("is there again".to_owned());
        }
        if let Some(at) = at {
            let far = at.iter().zip(now).map(|(at, now)| (at - now).powi(2));
            let far = (far.sum::<f64>().sqrt() * 1e3).round();
            words.push(format!("moved {} mm", plain(far)));
        }
        if let Some(turn) = turn {
            words.push(format!("turned {} degrees", plain(turn)));
        }
        let gesture = Gesture::Moves {
            at,
            turn,
            was: given.map(to_millimetre),
        };
        let before = put.map_or(0.0, |it| it.turn);
        Ok(Planned {
            turn: turn.unwrap_or(before),
            ..planned("moved", gesture, words.join(", "), at.or(Some(now)), given)
        })
    }

    /// The same, with what stands on the piece: it goes with one that is moved, and stays under `--alone`, or when
    /// that one is taken away or goes back to its script.
    fn with_its_load(&self, planned: Planned, options: &Options) -> Planned {
        let trees = Trees::new(Arc::new(self.model().clone()));
        let placer = self.placer();
        // The model has these places on already.
        let pieces = &*self.made.stands.pieces;
        let load = trees.worlds(&Puts::default()).and_then(|worlds| {
            let said = (pieces, &worlds);
            Load::new(&trees, &placer, said, planned.key.as_str())
        });
        // One that was taken away is not in the model: nothing stands on it.
        let Some(load) = load else {
            return planned;
        };
        let is_load_unknown = load.is_cut();
        if leaves_its_load(options) {
            let beside = Beside {
                stood: load.keys().map(str::to_owned).collect(),
                is_load_unknown,
                ..Beside::default()
            };
            return Planned { beside, ..planned };
        }
        // To the last bit where it was, when it only turns.
        let at = match planned.gesture {
            Some(Gesture::Moves { at: Some(at), .. }) => Some(at),
            _ => placer.at(&planned.key, pieces).map(|(_, at)| at),
        };
        let follow = at.map(|at| load.follow(at, planned.turn));
        let also = follow.into_iter().flatten().filter_map(|(key, gesture)| {
            // Nothing else follows.
            let Gesture::Moves { at, turn, was } = gesture else {
                return None;
            };
            let mut words = format!("goes with it, to {}", said(at?));
            if let Some(turn) = turn {
                words.push_str(&format!(", turned {} degrees", plain(turn)));
            }
            let before = self.put(&key).map_or(0.0, |it| it.turn);
            Some(Planned {
                gesture: Some(gesture),
                name: planned.name,
                key,
                words,
                at,
                turn: turn.unwrap_or(before),
                given: was,
                beside: Beside::default(),
            })
        });
        let beside = Beside {
            also: also.collect(),
            is_load_unknown,
            ..Beside::default()
        };
        Planned { beside, ..planned }
    }

    /// Several pieces that go together, which the last one named leads. The first one is given, with the others
    /// after it in their order, then what stands on them. Each one that cannot be moved is said, and none is:
    /// `lost` are the refusals of what is in one of them and is not there.
    fn several(
        &self,
        keys: &[String],
        lost: Vec<Failure>,
        options: &Options,
    ) -> Result<Planned, Failure> {
        // It goes through all the parts: once for them all.
        let placer = self.placer();
        let mut planned = Vec::new();
        let mut wrong = Vec::new();
        for key in keys {
            match self.one_of_several(key, options, &placer) {
                Ok(it) => planned.push(it),
                Err(failure) => wrong.push(failure),
            }
        }
        wrong.extend(lost);
        self.all_or_none(wrong)?;
        let mut beside = Beside::default();
        let riders = match options.away || options.as_script {
            true => {
                beside = self.left_over(keys, &placer);
                Vec::new()
            }
            false => self.carried(&mut planned, options, &mut beside, &placer)?,
        };
        let mut all = planned.into_iter().chain(riders);
        // There are two at least.
        let first = all
            .next()
            .ok_or_else(|| Failure::usage("no piece is named"))?;
        beside.also = all.collect();
        Ok(Planned { beside, ..first })
    }

    /// Refuses all that is asked when some of it is refused, each on its line.
    fn all_or_none(&self, mut wrong: Vec<Failure>) -> Result<(), Failure> {
        if wrong.len() > 1 {
            let lines = wrong
                .into_iter()
                .map(|it| it.into_error().message().to_owned());
            let lines: Vec<String> = lines.collect();
            let failure = Failure::of_lines(Code::Usage, "usage", &lines);
            return Err(failure.of(self.script.given()));
        }
        wrong.pop().map_or(Ok(()), Err)
    }

    /// One piece of several, as it is asked, but for where it goes when it is moved: that is found with the others.
    fn one_of_several(
        &self,
        key: &str,
        options: &Options,
        placer: &Placer,
    ) -> Result<Planned, Failure> {
        let planned = self.piece(key, options)?;
        if options.away || options.as_script {
            return Ok(planned);
        }
        let name = last(key);
        if self.put(key).is_some_and(|it| it.at.is_none()) {
            let what =
                format!("{name} is taken away: alone, a gesture brings it back, or --as-script");
            return Err(self.refused(what));
        }
        let pieces = &*self.made.stands.pieces;
        let part = placer.at(key, pieces).map(|(part, _)| part);
        if part.and_then(|part| placer.way_back(part)).is_none() {
            return Err(self.refused(format!("{name} cannot go with others: move it alone")));
        }
        Ok(planned)
    }

    /// Where the pieces that are named go, as one, and what stands on them: the window moves them so. `planned`
    /// are those that are named, as each is alone, the last one leads. What stands on them is given back.
    fn carried(
        &self,
        planned: &mut [Planned],
        options: &Options,
        beside: &mut Beside,
        placer: &Placer,
    ) -> Result<Vec<Planned>, Failure> {
        let keys: Vec<String> = planned.iter().map(|it| it.key.clone()).collect();
        let Some((leader, others)) = keys.split_last() else {
            return Ok(Vec::new());
        };
        let trees = Trees::new(Arc::new(self.model().clone()));
        // The model has these places on already.
        let pieces = &*self.made.stands.pieces;
        let taken = Taken {
            key: leader,
            others,
        };
        let load = trees.worlds(&Puts::default()).and_then(|worlds| {
            let load = Load::new(&trees, placer, (pieces, &worlds), taken)?;
            beside.is_load_unknown = load.is_cut();
            if options.alone {
                beside.stood = load.keys().map(str::to_owned).collect();
                load.alone()
            } else {
                Some(load)
            }
        });
        let load = load
            .ok_or_else(|| self.refused("these pieces cannot go together: move each one alone"))?;

        // Where each one is now, and how it is turned.
        let now = |key: &str| {
            self.given_to(key)
                .and_then(|given| self.now(key, given))
                .ok()
        };
        let turned = |key: &str| self.put(key).map_or(0.0, |it| it.turn);
        let turn = options.turn.map(to_tenth);
        let to = turn.unwrap_or(turned(leader.as_str()));
        let at = match options.at {
            Some(at) => to_millimetre(at),
            // Around the mean of their pivots first.
            None => {
                let [x, y, z] = load.turned(to);
                let [a, b, c] = options.by.unwrap_or_default();
                to_millimetre([x + a, y + b, z + c])
            }
        };
        let follow = load.follow(at, to);
        let mut gestures: HashMap<String, Gesture> = follow.iter().cloned().collect();
        let is_moved = now(leader.as_str()).is_none_or(|now| to_millimetre(now) != at);
        let given = planned.last().and_then(|it| it.given);
        let lead = Gesture::Moves {
            at: is_moved.then_some(at),
            turn,
            was: given.map(to_millimetre),
        };
        // Back where they were, nothing follows, and nothing changes.
        let is_still = follow.is_empty();
        gestures.insert(leader.clone(), lead);

        for it in planned.iter_mut() {
            let from = now(it.key.as_str());
            let gesture = gestures.remove(&it.key).filter(|_| !is_still);
            let Some(Gesture::Moves { at, turn, was }) = gesture else {
                it.gesture = None;
                it.words = String::new();
                it.at = from;
                it.turn = turned(it.key.as_str());
                continue;
            };
            it.words = moved_words(from, at, turn);
            it.at = at.or(from);
            it.turn = turn.unwrap_or(turned(it.key.as_str()));
            it.given = was.or(it.given);
            it.gesture = Some(Gesture::Moves { at, turn, was });
        }
        // What stands on them, in the order of the model.
        let riders = follow.into_iter().filter(|(key, _)| !keys.contains(key));
        let riders = riders.filter_map(|(key, gesture)| {
            let Gesture::Moves { at, turn, was } = gesture else {
                return None;
            };
            let mut words = format!("goes with them, to {}", said(at?));
            if let Some(turn) = turn {
                words.push_str(&format!(", turned {} degrees", plain(turn)));
            }
            beside.under.insert(key.clone(), load.under(&key).to_vec());
            Some(Planned {
                gesture: Some(Gesture::Moves { at, turn, was }),
                name: "moved",
                words,
                at,
                turn: turn.unwrap_or(turned(key.as_str())),
                key,
                given: was,
                beside: Beside::default(),
            })
        });
        Ok(riders.collect())
    }

    /// What stood on the pieces that leave their place, and stays.
    fn left_over(&self, keys: &[String], placer: &Placer) -> Beside {
        let pieces = &*self.made.stands.pieces;
        // One that was taken away is not in the model: nothing stands on it.
        let there = keys.iter().filter(|key| placer.at(key, pieces).is_some());
        let there: Vec<String> = there.cloned().collect();
        let Some((leader, others)) = there.split_last() else {
            return Beside::default();
        };
        let trees = Trees::new(Arc::new(self.model().clone()));
        let taken = Taken {
            key: leader,
            others,
        };
        let load = trees
            .worlds(&Puts::default())
            .and_then(|worlds| Load::new(&trees, placer, (pieces, &worlds), taken));
        let Some(load) = load else {
            return Beside::default();
        };
        Beside {
            stood: load.keys().map(str::to_owned).collect(),
            is_load_unknown: load.is_cut(),
            ..Beside::default()
        }
    }

    /// A piece that stays where it is: it is only said to be right there, or to be made otherwise.
    fn only_said(&self, key: &str, name: &'static str) -> Result<Planned, Failure> {
        let given = self.given_to(key)?;
        let now = self.now(key, given)?;
        let put = self.put(key);
        // One that is taken away is nowhere.
        let is_there = put.is_none_or(|it| it.at.is_some());
        Ok(Planned {
            gesture: None,
            name,
            key: key.to_owned(),
            words: String::new(),
            at: is_there.then_some(now),
            turn: put.map_or(0.0, |it| it.turn),
            given,
            beside: Beside::default(),
        })
    }

    /// The settings and the variant that are to be kept of a piece, and the model with them tried on it: each
    /// value is read as `--set` reads it, and the variant is found as `--set-variant` finds it.
    fn kept(&self, key: &str, options: &Options) -> Result<(PieceTried, Made), Failure> {
        let name = last(key);
        if self.put(key).is_some_and(|it| it.at.is_none()) {
            let what =
                format!("{name} is taken away: --as-script puts it back, then it has settings");
            return Err(self.refused(what));
        }
        let source = self.source_of(self.part(key)?);
        let source = source.and_then(|rank| self.made.made_of.sources.get(rank));
        let all = source.map(|source| &*source.made_with.settings);
        let all = all.unwrap_or_default();
        let names = all.iter().map(|it| it.name.as_str());
        let order: Vec<&str> = names.clone().collect();
        let mut kept = PieceTried::default();
        // What is given back is not looked for: the model may not have it any more.
        let asked = options
            .settings
            .iter()
            .filter(|(_, value)| !value.is_empty());
        for (setting, value) in asked {
            let found = all.iter().find(|it| it.name == *setting);
            let found = found.ok_or_else(|| {
                let which = or_which(setting, names.clone());
                self.refused(format!("{name}: there is no setting {setting:?}{which}"))
            })?;
            let value = found.typed(value);
            let value = value.map_err(|why| self.refused(format!("{name}: {why}")))?;
            kept.settings.put(setting, Some(value), &order);
        }
        kept.variant = match options.variant.as_deref() {
            None => TriedVariant::AsPlaced,
            Some("none") => TriedVariant::Without,
            Some(given) => TriedVariant::Named(given.to_owned()),
        };
        let instead = Instead {
            kept: kept.settings.clone(),
            typed_variant: kept.variant.clone(),
            ..Instead::default()
        };
        let asked = kassets_script::Asked {
            placed: BTreeMap::from([(key.to_owned(), instead)]),
            ..kassets_script::Asked::default()
        };
        let tried = self.ran(self.with_line.as_ref().unwrap_or(self.script), &asked)?;
        if let TriedVariant::Named(file) = &mut kept.variant
            && let Some(Ok(again)) = tried.tried.get(key)
            && let Some(worn) = &again.variant
        {
            file.clone_from(worn);
        }
        Ok((kept, tried))
    }

    /// Has the gesture say where its piece is seen with what is `tried` on it: it does not move as that is kept.
    fn hold(&self, planned: &mut Planned, tried: &Made) -> Result<(), Failure> {
        let own = planned.gesture.clone();
        let own = own.map(|gesture| (planned.key.clone(), gesture));
        let text = written_all(self.text(), own.as_slice());
        let read = text.and_then(|text| by_hand::read(&text));
        let read = read.map_err(|why| not_understood(&self.name(), why))?;
        let placer = Placer::new(&tried.reading.model, Arc::clone(&tried.stands));
        let stays = placer.stays(&planned.key, &read.pieces);
        let Some(Gesture::Moves { at, was, .. }) = stays else {
            return Ok(());
        };
        let (own_at, turn, own) = match planned.gesture {
            Some(Gesture::Moves { at, turn, was }) => (at, turn, was),
            _ => (None, None, None),
        };
        let (at, was) = (at.or(own_at), was.or(own));
        planned.gesture = Some(Gesture::Moves { at, turn, was });
        // Where the script puts it once that is kept, which a `was` where the script itself puts it does not say.
        let given = placer.given_with(&planned.key).or(was);
        // Without a place in the text, it is there.
        planned.at = at.or(given).or(planned.at);
        // It may be back there.
        planned.given = planned.given.and(given);
        Ok(())
    }

    /// Refuses what the model of the piece does not take once the script has run: the settings were judged as
    /// they were read, and a variant may not be there. `with` is what the piece is then made with.
    fn is_kept(
        &self,
        now: &Made,
        key: &str,
        (kept, with): (&PieceTried, Option<&PieceTried>),
    ) -> Result<(), Failure> {
        let is_worn = |with: &PieceTried| match &kept.variant {
            TriedVariant::AsPlaced => true,
            TriedVariant::Without => !matches!(with.variant, TriedVariant::Named(_)),
            named => with.variant == *named,
        };
        if with.is_some_and(is_worn) {
            return Ok(());
        }
        let start = format!("{}: ", last(key));
        let mut findings = now.reading.findings.iter();
        let why = findings
            .rfind(|it| it.kind == FindingKind::SettingUnmet && it.what.starts_with(&start));
        let what = match why {
            Some(why) => why.what.clone(),
            None => format!(
                "the table of {} in {} is not taken: ka validate says why",
                last(key),
                self.name().display()
            ),
        };
        Err(self.refused(format!("{what}. Nothing is written")))
    }

    /// The words of `meant` that the piece is not known to meet, as some of what moves was not looked at. One
    /// that it does not meet is refused, with what it meets. It is looked for where it is once `now` is made.
    fn met(
        &self,
        script: &Script,
        now: &Made,
        key: &str,
        meant: &[String],
    ) -> Result<Vec<String>, Failure> {
        if meant.is_empty() {
            return Ok(Vec::new());
        }
        let name = last(key);
        let put = now.placed.iter().find(|it| it.key == key);
        if put.is_none_or(|it| it.at.is_none()) {
            let what = match put {
                Some(_) => format!("{name} is taken away: it meets nothing. Nothing is written"),
                None => format!(
                    "the table of {name} in {} is not taken: ka validate says why. Nothing is written",
                    self.name().display()
                ),
            };
            return Err(self.refused(what));
        }
        let met = tries::met_by(script, now, key, meant, tries::LONGEST)?;
        let Some(first) = &met.refused else {
            return Ok(met.not_known);
        };
        let not = match first.as_str() {
            // Nor is it said of one that is alone, or that draws nothing.
            AIR => format!("ka validate does not say that {name} touches nothing"),
            word => format!("{name} neither goes through nor is in the way of {word:?}"),
        };
        let words = met.words.iter().map(|it| format!("{it:?}"));
        let words = match words.collect::<Vec<_>>().join(" or ") {
            none if none.is_empty() => "nothing".to_owned(),
            words => words,
        };
        let what = format!("{not}: --meant takes {words} for it. Nothing is written");
        Err(self.refused(what))
    }

    /// The fixings that the gesture undoes, which held before it: those of the pieces that it moves, too far from a part
    /// `now`, and those that it takes a part from. Then why some of them were not looked at.
    fn undone(
        &self,
        planned: &Planned,
        now: &Made,
        folder: Option<&Path>,
    ) -> (Vec<Undone>, Vec<String>) {
        // One that is only meant, or repeated, stays as it is. Another setting may take a part from its fixing.
        let moved = planned.all();
        let moved = moved.filter(|it| it.gesture.is_some() || it.name == "kept");
        let moved: Vec<&str> = moved.map(|it| it.key.as_str()).collect();
        // As `ka validate` goes by it, which says when it is not understood.
        let modules = project::modules(self.script.folder());
        let is_on = modules.is_ok_and(|it| it.destruction == Some(true));
        let was = (self.model(), &self.made.made_of);
        let now = (&now.reading.model, &now.made_of);
        let found = fixings::undone(was, now, &moved, is_on).into_iter();
        let (not_read, undone): (Vec<Finding>, Vec<Finding>) =
            found.partition(|finding| finding.kind == FindingKind::NotRead);
        let undone = undone.into_iter().map(|finding| {
            let mut what = finding.what;
            if !finding.gives_back.is_empty() {
                let command = giving_back(self.script.given(), folder, &finding.gives_back);
                what.push_str(&format!(": {command}"));
            }
            Undone {
                fixing: finding.object.unwrap_or_default(),
                what,
            }
        });
        let not_read = not_read.into_iter().map(|finding| finding.what);
        (undone.collect(), not_read.collect())
    }

    /// As many more of a piece, each farther than the one before.
    fn repeated(&self, key: &str, count: usize, way: [f64; 3]) -> Result<Planned, Failure> {
        let given = self.given_to(key)?;
        let now = self.now(key, given)?;
        let placer = self.placer();
        let assembly = repeating::Assembly {
            model: self.model(),
            made_of: &self.made.made_of,
            placer: &placer,
            text: self.text(),
            from: self.asked_from(),
        };
        let more = repeating::repeated(&assembly, key, count, way);
        let more = more.map_err(|what| self.refused(what))?;
        let part = self.model().part_at(key);
        let is_overlapped = part.is_some_and(|part| self.is_overlapped(part, way));
        let also = more.into_iter().filter_map(|(key, gesture)| {
            // Nothing else repeats one.
            let Gesture::Adds { at, turn, .. } = gesture else {
                return None;
            };
            Some(Planned {
                gesture: Some(gesture),
                name: "put_down",
                key,
                words: format!("put down at {}", said(at)),
                at: Some(at),
                turn: turn.unwrap_or_default(),
                given: None,
                beside: Beside::default(),
            })
        });
        Ok(Planned {
            gesture: None,
            name: "repeated",
            key: key.to_owned(),
            words: match count {
                1 => "repeated once".to_owned(),
                _ => format!("repeated {} times", grouped(count as u64)),
            },
            at: Some(now),
            turn: self.put(key).map_or(0.0, |it| it.turn),
            given,
            beside: Beside {
                also: also.collect(),
                is_overlapped,
                ..Beside::default()
            },
        })
    }

    /// Whether the box of a piece, turned with it, meets the same one farther by this way, as `at` says it.
    fn is_overlapped(&self, part: usize, way: [f64; 3]) -> bool {
        let model = self.model();
        let Some(holder) = model.parts[part].parent else {
            return false;
        };
        let mut way = Vec3::from(way.map(|side| side as f32));
        if self.is_mirrored(holder) {
            way.x = -way.x;
        }
        let to_own = model.parts[part].world.inverse();
        let way = to_own.transform_vector3(model.parts[holder].world.transform_vector3(way));
        let is_in = held_in(model, part);
        let bounds = bounds_of(model, to_own, |at| is_in[at]);
        bounds.is_some_and(|it| {
            let size = it.max - it.min - Vec3::splat(TOUCHES);
            way.abs().cmplt(size).all()
        })
    }

    /// One more piece, of a model of the project.
    fn one_more(&self, model: &Path, options: &Options) -> Result<Planned, Failure> {
        let folder = self.script.folder();
        let real = folder.locate(model).map_err(|error| match error {
            FolderError::Outside => {
                let root = folder.root().display();
                Failure::usage_of(
                    model,
                    format!("it is not in the project of the script, {root}"),
                )
            }
            error => Failure::unreadable(model, error.to_string()),
        })?;
        let making = Making::default();
        let asked = Asked {
            model,
            folder: Some(folder.root()),
            making: &making,
            variant: None,
            trial: false,
        };
        let new = asked.open(&Limits::default())?;
        if let Some(what) = holds_itself(folder, (&real, &new.used), self.script.path()) {
            return Err(self.refused(what));
        }

        let turn = options.turn.map(to_tenth);
        let (holder, at, high) = match (&options.on, options.at) {
            (Some(on), _) => {
                let bounds = around_pivot(&new.reading.model, turn.unwrap_or_default());
                let (holder, at, high) = self.on(on, bounds)?;
                (
                    holder,
                    at,
                    format!(", on {on}, at a height of {} m", plain(high)),
                )
            }
            (None, at) => (0, at.unwrap_or_default(), String::new()),
        };
        let at = to_millimetre(at);
        let text = self.text();
        // One that was taken away is in the text, and so is one that waits.
        let is_taken = |key: &str| self.model().part_at(key).is_some() || text.contains(last(key));
        let holder = self.model().part_path(holder);
        let key = free_key(&holder, &real, is_taken);
        let key = key.ok_or_else(|| self.refused("no name is free for one more piece"))?;
        let words = format!("put down at {}{high}", said(at));
        Ok(Planned {
            gesture: Some(Gesture::Adds {
                model: from_folder(self.asked_from(), &real),
                at,
                turn,
                settings: Choices::default(),
                variant: None,
            }),
            name: "put_down",
            key,
            words,
            at: Some(at),
            turn: turn.unwrap_or_default(),
            given: None,
            beside: Beside::default(),
        })
    }

    /// Where a model with these bounds around its pivot goes to lie on a piece, over its middle, and the
    /// part that holds it there. Then how high that is in the model, in metres: its foot, and not its pivot.
    fn on(&self, key: &str, bounds: Option<Bounds>) -> Result<(usize, [f64; 3], f64), Failure> {
        let part = self.part(key)?;
        let model = self.model();
        // A model that is placed holds nothing else: the new piece is beside it.
        let beside = self.piece_around(part).unwrap_or(part);
        let holder = model.parts[beside].parent.unwrap_or(beside);
        let mut to_holder = model.parts[holder].world.inverse();
        if self.is_mirrored(holder) {
            to_holder = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)) * to_holder;
        }
        let is_in = held_in(model, part);
        let under = bounds_of(model, to_holder, |at| is_in[at]);
        let place = under.and_then(|under| {
            let middle = (under.min + under.max) / 2.0;
            let from = middle.with_y(under.max.y + 1.0);
            let top = top_under(model, to_holder, |at| is_in[at], from)?;
            Some(middle.with_y(top))
        });
        let place = place.ok_or_else(|| {
            let what = format!(
                "nothing of {} looks up under its middle: give --at",
                last(key)
            );
            self.refused(what)
        })?;
        let foot = bounds.map_or(Vec3::ZERO, |it| ((it.min + it.max) / 2.0).with_y(it.min.y));
        let there = to_holder.inverse().transform_point3(place).as_dvec3();
        let [_, high, _] = to_millimetre(there.to_array());
        Ok((holder, (place - foot).as_dvec3().to_array(), high))
    }

    /// The line that the script needs to ask for its places, and its whole text with it. None when it does
    /// already, or when there is nothing to ask for: a piece that is where the script puts it needs no line,
    /// unless its table `says_more`.
    fn line(
        &self,
        planned: &Planned,
        says_more: bool,
    ) -> Result<Option<(String, Change)>, Failure> {
        let is_home =
            |it: &Planned| matches!(it.gesture, Some(Gesture::Leaves | Gesture::Returns { .. }));
        if self.is_asked || (!says_more && planned.all().all(is_home)) {
            return Ok(None);
        }
        self.asking().map(Some)
    }

    /// That line, and the text of the script once it has it.
    fn asking(&self) -> Result<(String, Change), Failure> {
        // Its own name, and not that of what a link leads to.
        let own = own_path(self.script);
        let name = own.file_name().unwrap_or_default().to_string_lossy();
        let places = format!("./{name}");
        let line = format!("placed = {places:?}");
        let (given, path) = (self.script.given(), self.script.path());
        let text = text_of(self.script.folder(), path, given, scripts::MOST_BYTES)?;
        let text = text.unwrap_or_default();
        let after = asking(&typed::shown(&text), &places).ok_or_else(|| {
            // One that is there is kept as it is.
            let model = its_model(&text);
            let and_text = match self.text {
                Some(_) => String::new(),
                None => format!(", and `version = 1` in {name} beside it"),
            };
            let what = format!(
                "it is not sure where to ask for its places: write {line} in {model}{and_text}, then ask \
                 again. Nothing is written"
            );
            Failure::of_kind(Code::ModelErrors, "not_asked", Some(given), what)
        })?;
        let change = Change {
            path: path.to_owned(),
            after: typed::written(&text, &after),
            before: Some(text),
        };
        Ok((line, change))
    }

    /// What is to be written: the text of the places, and that of the script when it needs a line.
    fn changes(&self, after: &str, line: Option<&(String, Change)>) -> Vec<Change> {
        let places = Change {
            path: self.path.clone(),
            before: self.text.clone(),
            after: after.to_owned(),
        };
        // The text first: no script asks for one that is not there yet.
        let line = line.map(|(_, change)| change.clone());
        [places].into_iter().chain(line).collect()
    }

    /// The model with these changes, which are not on the disk yet, once its pieces are as they were asked.
    /// The script is the one that made it.
    fn checked(&self, planned: &Planned, changes: &[Change]) -> Result<(Made, Script), Failure> {
        let texts = changes.iter();
        let texts = texts.map(|it| (it.path.clone(), Arc::<str>::from(it.after.as_str())));
        let script = self.script.with(texts.collect::<Typed>());
        let now = self.ran(&script, &kassets_script::Asked::default())?;
        let mut all = planned.all();
        let Some(wrong) = all.find(|it| !it.is_in(&now)) else {
            return Ok((now, script));
        };
        let is_new = |what: &str| {
            let mut before = self.made.reading.findings.iter();
            !before.any(|it| it.what == what)
        };
        let mut findings = now.reading.findings.iter();
        let why = findings.find(|it| it.kind == FindingKind::NotPlaced && is_new(&it.what));
        let why = why.map(|it| it.what.clone());
        Err(self.not_placed(why.unwrap_or_else(|| {
            let key = &wrong.key;
            format!("{key} is not where it was asked once the script has run")
        })))
    }

    /// The model that a script makes with what is asked of a piece, or why nothing is written.
    fn ran(&self, script: &Script, asked: &kassets_script::Asked) -> Result<Made, Failure> {
        let made = script.run(asked).map(|(made, _)| made);
        made.map_err(|error| {
            let is_refused = error.kind == ScriptErrorKind::Refused;
            let failure = script.failure(error);
            if is_refused {
                return failure;
            }
            let error = failure.into_error();
            let what = format!("{}: {}", error.place(), error.message());
            self.not_placed(format!("with it the script does not run: {what}"))
        })
    }

    fn not_placed(&self, what: String) -> Failure {
        let what = format!("{what}. Nothing is written");
        Failure::of_kind(Code::ModelErrors, "not_placed", Some(&self.name()), what)
    }

    fn write(&self, changes: &[Change]) -> Result<(), Failure> {
        save(changes).map_err(|stopped| {
            let name = |path: &Path| match path == self.path {
                true => self.name(),
                false => self.script.given().to_owned(),
            };
            let why = stopped.said(|path| name(path).to_string_lossy().into_owned());
            let file = name(&stopped.path);
            Failure::of_kind(Code::Unreadable, "unwritable", Some(&file), why)
        })
    }
}

/// Where the text of a script that asks for none goes: beside it, under its name.
fn own_path(script: &Script) -> PathBuf {
    script.path().with_extension(&by_hand::ENDING[1..])
}

/// The real path of that text, whether it is there or not.
fn own_text(script: &Script) -> Result<PathBuf, Failure> {
    let own = own_path(script);
    let why = match script.folder().locate(&own) {
        Ok(real) => return Ok(real),
        Err(FolderError::NotFound) if !own.is_symlink() => return Ok(own),
        Err(FolderError::NotFound) => "it is a link to a file that is not there".to_owned(),
        Err(error) => error.to_string(),
    };
    let name = own.file_name().unwrap_or_default();
    Err(Failure::unreadable(
        &script.given().with_file_name(name),
        why,
    ))
}

impl Planned {
    /// Itself, then the others that the same gesture places.
    fn all(&self) -> impl Iterator<Item = &Self> {
        iter::once(self).chain(&self.beside.also)
    }

    /// Nothing is said any more of the place of those that go back where the script puts them, as turned: the
    /// same as under a hand. Of the piece itself, only when where that is `is_known`. `by_script` is where the
    /// script itself puts a piece, by its key: the `was` of each one that moves says that too, as what its table
    /// keeps may have raised it, and the next run compares with both.
    fn goes_home(&mut self, is_known: bool, by_script: impl Fn(&str) -> Option<[f64; 3]>) {
        let is_home = |it: &Self| {
            let is_moved = matches!(it.gesture, Some(Gesture::Moves { .. }));
            let both = it.at.zip(it.given);
            is_moved
                && it.turn == 0.0
                && both.is_some_and(|(at, given)| to_millimetre(at) == to_millimetre(given))
        };
        let goes = |it: &mut Self, is_home: bool| {
            let own = by_script(&it.key);
            if is_home {
                it.gesture = Some(Gesture::Returns { was: own });
            } else if let Some(Gesture::Moves { was, .. }) = &mut it.gesture {
                // None leaves what the text says: the script may have moved it since.
                *was = was.and(own);
            }
        };
        let is_known = is_known && is_home(self);
        goes(self, is_known);
        for it in &mut self.beside.also {
            let is_home = is_home(it);
            goes(it, is_home);
        }
    }

    /// Whether a model has its piece as it was asked.
    fn is_in(&self, made: &Made) -> bool {
        let put = made.placed.iter().find(|it| it.key == self.key);
        let is_at = |at: Option<[f64; 3]>, turn: Option<f64>| {
            put.is_some_and(|it| {
                let is_there = it
                    .at
                    .is_some_and(|now| at.is_none_or(|at| is_near(now, at)));
                is_there && turn.is_none_or(|turn| (it.turn - turn).abs() < SAME)
            })
        };
        let Some(gesture) = &self.gesture else {
            return true;
        };
        match gesture {
            Gesture::Leaves => put.is_none(),
            // What else its table says may leave it one.
            Gesture::Returns { .. } => put.is_none_or(|it| {
                let both = it.at.zip(it.given);
                it.turn == 0.0 && both.is_some_and(|(at, given)| is_near(at, given))
            }),
            // What its model takes of it is judged apart: see [`Assembly::is_kept`].
            Gesture::Keeps { .. } => put.is_some(),
            Gesture::Means(word) => put.is_some_and(|it| it.meant.contains(word)),
            Gesture::TakesBack(word) => put.is_none_or(|it| !it.meant.contains(word)),
            // Its table may go with it, or stay for what else it says.
            Gesture::GivesBack { .. } => true,
            Gesture::TakesAway { .. } => put.is_some_and(|it| it.at.is_none()),
            Gesture::Moves { at, turn, .. } => is_at(*at, *turn),
            Gesture::Adds {
                model, at, turn, ..
            } => {
                let is_it = put.is_some_and(|it| it.model.as_ref() == Some(model));
                is_it && is_at(Some(*at), *turn)
            }
        }
    }
}

/// The box of what a model shows, around the pivot that places it, once it is turned.
fn around_pivot(model: &Model, degrees: f64) -> Option<Bounds> {
    let mut roots = model.parts.iter().filter(|it| it.parent.is_none());
    // A file of several is placed by a part that holds them, whose pivot is the origin of the file.
    let pivot = match (roots.next(), roots.next()) {
        (Some(root), None) => root.pivot(),
        _ => Vec3::ZERO,
    };
    let turn = Mat4::from_rotation_y(degrees.to_radians() as f32);
    bounds_of(model, turn * Mat4::from_translation(-pivot), |_| true)
}

/// Whether each part is this one, or in it.
fn held_in(model: &Model, part: usize) -> Vec<bool> {
    // Each part comes after the one that holds it.
    let mut is_in = vec![false; model.parts.len()];
    for (at, it) in model.parts.iter().enumerate() {
        is_in[at] = at == part || it.parent.is_some_and(|holder| is_in[holder]);
    }
    is_in
}

/// The box of what some parts show, brought to another space.
fn bounds_of(model: &Model, to: Mat4, is_in: impl Fn(usize) -> bool) -> Option<Bounds> {
    let mut all: Option<Bounds> = None;
    for (at, part) in model.parts.iter().enumerate() {
        let Some(mesh) = part.mesh.filter(|_| is_in(at)) else {
            continue;
        };
        let to = to * part.world;
        for point in model.meshes[mesh]
            .surfaces
            .iter()
            .flat_map(|it| &it.positions)
        {
            let point = to.transform_point3(*point);
            let one = Bounds {
                min: point,
                max: point,
            };
            all = Some(all.map_or(one, |all| all.and(one)));
        }
    }
    all
}

/// How high the first thing is that a line meets as it falls from a point.
fn top_under(model: &Model, to: Mat4, is_in: impl Fn(usize) -> bool, from: Vec3) -> Option<f32> {
    let parts = model.parts.iter().enumerate();
    let parts = parts.filter(|(at, _)| is_in(*at));
    let shapes = parts.filter_map(|(_, part)| {
        let mesh = &model.meshes[part.mesh?];
        Some(Shape::new(&mesh.surfaces, to * part.world))
    });
    let shapes: Vec<Shape> = shapes.collect();
    let falls = |from: Vec3| {
        let hits = shapes.iter().filter_map(|it| it.hit(from, Vec3::NEG_Y));
        hits.map(|spot| spot.point.y).reduce(f32::max)
    };
    let both = [from, from + Vec3::new(ASIDE, 0.0, 0.0)];
    both.into_iter().filter_map(falls).reduce(f32::max)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn how_many_more_is_a_whole_number_from_1() {
        assert_eq!(how_many("12"), Ok(12));
        for wrong in ["", "0", "-1", "1.5", "two"] {
            assert!(how_many(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_load_that_is_not_known_is_said_of_a_piece_taken_away_too() {
        let said = [true, false].map(|is_away| load_unknown(is_away, false));
        assert!(said[0].ends_with("stood on it, and may now hang over nothing"));
        assert!(said[1].ends_with("stands on it: nothing else is moved"));
    }

    #[test]
    fn a_piece_named_twice_is_once_where_it_is_named_last() {
        let keys = ["yard/b", "yard/a", "yard/b", "yard/b/lid", "yard/bb"];
        let keys = keys.map(str::to_owned);
        let (keys, inside) = named(&keys);
        assert_eq!(keys, ["yard/a", "yard/b", "yard/bb"]);
        assert_eq!(inside, ["yard/b/lid"]);
        // One whose part is named last is the last one.
        let keys = ["yard/a", "yard/b", "yard/a/lid/knob", "yard/a/lid"].map(str::to_owned);
        assert_eq!(named(&keys).0, ["yard/b", "yard/a"]);
    }

    #[test]
    fn a_text_that_changes_after_the_run_is_not_counted_from() {
        let home = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| fs::write(home.path().join(name), text).unwrap();
        let small = "return ka.model({ version = 1, make = function()
return ka.part('crate', { ka.box(1, 1, 1) })
end })";
        write("crate.kasset", small);
        let yard = "local crate = require('./crate.kasset')
return ka.model({ version = 1, make = function()
return ka.part('yard', { crate:make():named('crate_1') })
end })";
        let asking = yard.replace(
            "version = 1,",
            "version = 1, placed = './yard.placed.toml',",
        );
        let table = |z: u32| {
            format!("[[placed]]\nkey = 'yard/crate_1'\nat = [0, 0, {z}]\nwas = [0, 0, 0]\n")
        };
        let file = home.path().join("yard.kasset");
        write("yard.kasset", &asking);
        write("yard.placed.toml", &table(1));
        let script = Script::named(&file, None).unwrap();
        let changed = Assembly::of_while(&script, || write("yard.placed.toml", &table(2)));
        let why = changed.err().expect("the text is another one").into_error();
        assert_eq!(why.message(), "the file was changed by something else");
        // The same bytes written again are the same text.
        let same = Assembly::of_while(&script, || write("yard.placed.toml", &table(2)));
        assert!(same.is_ok());
        // So is the text that the script does not ask for yet: it is read before the run that has it.
        write("yard.kasset", yard);
        let script = Script::named(&file, None).unwrap();
        let other = Assembly::of_while(&script, || write("yard.placed.toml", &table(3)));
        assert_eq!(other.unwrap().pieces.len(), 1);
    }

    #[test]
    fn a_turn_is_the_shorter_way_around() {
        for (text, turn) in [
            ("400", 40.0),
            ("-15", -15.0),
            ("270", -90.0),
            ("180", 180.0),
        ] {
            assert_eq!(degrees(text), Ok(turn), "{text}");
        }
        assert!(degrees("a").is_err());
    }

    #[test]
    fn a_place_is_three_numbers() {
        assert_eq!(place("-1.9,0, 1.2"), Ok([-1.9, 0.0, 1.2]));
        for wrong in ["", "1", "1,2", "1,2,3,4", "1,a,3", "1,inf,3", "1;2;3"] {
            assert!(place(wrong).is_err(), "{wrong}");
        }
    }
}
