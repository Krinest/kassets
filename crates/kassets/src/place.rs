//! `ka place`: moves, turns, adds and takes away one piece of an assembly, in the text of the places
//! given by hand. The script is run before, to know its pieces, then with the new texts in memory, to know
//! that they are right: only then are they written.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use clap::Args;
use kassets_core::by_hand::writing::{Change, Gesture, free_key, save, to_millimetre, written};
use kassets_core::by_hand::{self, Does, Piece};
use kassets_core::facts::relative;
use kassets_core::folder::FolderError;
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::made_of::Source;
use kassets_core::model::Bounds;
use kassets_core::scripts::asking::asking;
use kassets_core::scripts::{self, is_script};
use kassets_core::typed::{self, Typed};
use kassets_core::zones::Shape;
use kassets_core::{FindingKind, Folder, Limits, Model};
use kassets_script::{Fixed, Made, PutByHand, or_which, plain};
use serde::Serialize;

use crate::asked::{Asked, Making};
use crate::inspect::not_misnamed;
use crate::output::{self, Code, Failure, shown};
use crate::script::Script;

/// The pieces that a wrong key is compared with.
const MOST_COMPARED: usize = 1_000;

/// Two places nearer than this, in metres, are one. So are two turns, in degrees.
const SAME: f64 = 1e-6;

/// How far from its middle, in metres, a piece is looked at a second time: a line that falls on the edge of
/// two triangles may meet neither.
const ASIDE: f32 = 1e-4;

#[derive(Args)]
pub struct Options {
    /// The script of the assembly
    script: PathBuf,
    /// The path of the piece, as `ka inspect` says it: yard/crate_7
    #[arg(required_unless_present = "model")]
    piece: Option<String>,
    /// Where its pivot goes, in metres, in what holds it: -1.9,0,1.2
    #[arg(long, value_name = "X,Y,Z", value_parser = place, allow_hyphen_values = true)]
    at: Option<[f64; 3]>,
    /// How far it goes from where it is, in metres: 0.4,0,0
    #[arg(long, value_name = "X,Y,Z", value_parser = place, allow_hyphen_values = true)]
    #[arg(conflicts_with_all = ["at", "model"])]
    by: Option<[f64; 3]>,
    /// Degrees around the vertical, over the turn that the script gives it
    #[arg(long, value_name = "DEGREES", value_parser = degrees, allow_hyphen_values = true)]
    turn: Option<f64>,
    /// Take it away
    #[arg(long, conflicts_with_all = ["at", "by", "turn", "as_script", "model"])]
    away: bool,
    /// Put it back where the script puts it, as large and as turned
    #[arg(long, conflicts_with_all = ["at", "by", "turn", "model"])]
    as_script: bool,
    /// Put down one more piece, of this model: a script, a GLB, a glTF or an FBX of the project. It needs
    /// --at or --on
    #[arg(long, value_name = "MODEL", conflicts_with = "piece")]
    model: Option<PathBuf>,
    /// With --model, on this piece, over its middle
    #[arg(long, value_name = "PIECE", requires = "model", conflicts_with = "at")]
    on: Option<String>,
    /// Write nothing, and say what would be done
    #[arg(long = "try")]
    is_try: bool,
    /// The folder files may be read from [default: the project of the script]
    #[arg(long)]
    folder: Option<PathBuf>,
}

fn place(text: &str) -> Result<[f64; 3], &'static str> {
    let numbers: Option<Vec<f64>> = text.split(',').map(finite).collect();
    let place = numbers.and_then(|it| <[f64; 3]>::try_from(it).ok());
    place.ok_or("a place is three numbers, in metres: -1.9,0,1.2")
}

fn degrees(text: &str) -> Result<f64, &'static str> {
    finite(text).ok_or("a turn is a number of degrees: 15")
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
    /// `moved`, `put_down`, `taken_away` or `as_script`.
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
}

/// What is to be done, and how it is said.
struct Planned {
    gesture: Gesture,
    name: &'static str,
    key: String,
    /// After the key.
    words: String,
    /// Where it is then. None for one that is taken away.
    at: Option<[f64; 3]>,
    turn: f64,
    /// Where the script puts it. None for one that a hand put down.
    given: Option<[f64; 3]>,
}

/// An assembly, as its script makes it, and the text of its places.
struct Assembly<'a> {
    script: &'a Script,
    made: Made,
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
    if options.model.is_none() && !(moves || options.away || options.as_script) {
        let what = "nothing to do: --at, --by, --turn, --away or --as-script is asked for";
        return Err(Failure::usage(what));
    }

    let script = Script::named(file, options.folder.as_deref())?;
    let assembly = Assembly::of(&script)?;
    let planned = match (&options.model, &options.piece) {
        (Some(model), _) => assembly.one_more(model, options)?,
        (None, Some(key)) => assembly.piece(key, options)?,
        // The options were checked.
        (None, None) => return Err(Failure::usage("the path of a piece is asked for")),
    };
    let before = assembly.text.as_deref().unwrap_or_default();
    let after = written(before, &planned.key, &planned.gesture)
        .map_err(|why| not_understood(&assembly.name(), why))?;
    let line = assembly.line(&planned)?;
    let is_unchanged = after == before && line.is_none();
    let pieces = by_hand::read(&after).map_or(0, |read| read.pieces.len());

    let mut others = 0;
    if !is_unchanged {
        let changes = assembly.changes(&after, line.as_ref());
        let now = assembly.checked(&planned, &changes)?;
        if line.is_some() {
            others = now.placed.iter().filter(|it| it.key != planned.key).count();
        }
        if !options.is_try {
            assembly.write(&changes)?;
        }
    }
    let name = assembly.name().to_string_lossy().into_owned();
    let line = line.map(|(line, _)| line);
    if json {
        let report = Report {
            action: match (is_unchanged, options.is_try) {
                (true, _) => "unchanged",
                (false, true) => "tried",
                (false, false) => "written",
            },
            gesture: planned.name,
            file: name,
            part: planned.key,
            at: planned.at,
            turn: planned.turn,
            given: planned.given,
            model: match planned.gesture {
                Gesture::Adds { model, .. } => Some(model),
                _ => None,
            },
            script_line: line,
            pieces,
            others,
        };
        return Ok(output::print_document(&report, Code::Done));
    }
    let (name, of) = (shown(&name), shown(&file.to_string_lossy()));
    if is_unchanged {
        let key = shown(&planned.key);
        let said = format!("{name}: {key} is so already, nothing to change\n");
        return Ok(output::print(&said, Code::Done));
    }
    let (key, words) = (shown(&planned.key), shown(&planned.words));
    let mut said = format!("{name}: {key} {words}\n");
    if let Some(line) = line {
        said.push_str(&format!(
            "{of}: {} is added to its ka.model\n",
            shown(&line)
        ));
    }
    if others > 0 {
        let what = match others {
            1 => "another place was in it already, and is put on too".to_owned(),
            _ => format!("{others} other places were in it already, and are put on too"),
        };
        said.push_str(&format!("{name}: {what}\n"));
    }
    if pieces == 0 && assembly.made.by_hand.is_some() {
        said.push_str(&format!(
            "{name}: no piece is left in it, and {of} still asks for it\n"
        ));
    }
    if options.is_try {
        said.push_str("nothing is written\n");
    }
    Ok(output::print(&said, Code::Done))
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

/// To a tenth of a degree, as it is written.
fn to_tenth(degrees: f64) -> f64 {
    // Without the sign of a zero.
    (degrees * 10.0).round() / 10.0 + 0.0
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
        let made = script.run(&kassets_script::Asked::default());
        let (made, _) = made.map_err(|error| script.failure(error))?;
        let path = match &made.by_hand {
            Some(asked) => asked.path.clone(),
            None => own_text(script)?,
        };
        let mut assembly = Self {
            script,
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
        Ok(assembly)
    }

    fn model(&self) -> &Model {
        &self.made.reading.model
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
        let part = &self.model().parts[at];
        let [mut x, y, z] = part.local.w_axis.truncate().as_dvec3().to_array();
        // In a mirror, the model holds what the script gives the other way round.
        if part.parent.is_some_and(|holder| self.is_mirrored(holder)) {
            x = -x;
        }
        Ok(to_millimetre([x, y, z]))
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

    /// What is asked of a piece that is there, or that was.
    fn piece(&self, key: &str, options: &Options) -> Result<Planned, Failure> {
        let mut pieces = self.pieces.iter();
        let says = pieces.find(|it| it.key == key).map(|it| &it.does);
        let is_added = matches!(says, Some(Does::Adds(_)));
        let put = self.put(key);
        let planned = |name, gesture, words, at, given| Planned {
            gesture,
            name,
            key: key.to_owned(),
            words,
            at,
            turn: 0.0,
            given,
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
            let words = format!("is where {} puts it", self.script_name());
            return Ok(planned("as_script", Gesture::Leaves, words, given, given));
        }
        if options.away {
            let words = "taken away".to_owned();
            return Ok(match is_added {
                true => planned("taken_away", Gesture::Leaves, words, None, None),
                false => {
                    let given = Some(self.given(key)?);
                    planned("taken_away", Gesture::TakesAway, words, None, given)
                }
            });
        }

        let given = match is_added {
            true => None,
            false => Some(self.given(key)?),
        };
        // One more piece may wait for what holds it.
        let now = put.and_then(|it| it.at).or(given);
        let now = now.ok_or_else(|| self.not_there(key))?;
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
            was: at.and(given).map(to_millimetre),
        };
        let before = put.map_or(0.0, |it| it.turn);
        Ok(Planned {
            turn: turn.unwrap_or(before),
            ..planned("moved", gesture, words.join(", "), at.or(Some(now)), given)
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
        let itself = self.script.path();
        if new.used.iter().any(|it| it == itself) {
            let what = format!(
                "{} is in {} already: it would hold itself",
                self.script_name(),
                relative(folder, &real)
            );
            return Err(self.refused(what));
        }

        let turn = options.turn.map(to_tenth);
        let (holder, at) = match (&options.on, options.at) {
            (Some(on), _) => {
                let bounds = around_pivot(&new.reading.model, turn.unwrap_or_default());
                self.on(on, bounds)?
            }
            (None, at) => (0, at.unwrap_or_default()),
        };
        let at = to_millimetre(at);
        let text = self.text.as_deref().unwrap_or_default();
        // One that was taken away is in the text, and so is one that waits.
        let is_taken = |key: &str| self.model().part_at(key).is_some() || text.contains(last(key));
        let holder = self.model().part_path(holder);
        let key = free_key(&holder, &real, is_taken);
        let key = key.ok_or_else(|| self.refused("no name is free for one more piece"))?;
        let on = options.on.iter().map(|on| format!(", on {on}"));
        let words = format!("put down at {}{}", said(at), on.collect::<String>());
        // The script that asks for the places may not be the one that was named.
        let from = match &self.made.by_hand {
            Some(asked) => asked.from.as_path(),
            None => self.script.path().parent().unwrap_or(folder.root()),
        };
        Ok(Planned {
            gesture: Gesture::Adds {
                model: from_folder(from, &real),
                at,
                turn,
            },
            name: "put_down",
            key,
            words,
            at: Some(at),
            turn: turn.unwrap_or_default(),
            given: None,
        })
    }

    /// Where a model with these bounds around its pivot goes to lie on a piece, over its middle, and the
    /// part that holds it there.
    fn on(&self, key: &str, bounds: Option<Bounds>) -> Result<(usize, [f64; 3]), Failure> {
        let part = self.part(key)?;
        let model = self.model();
        // A model that is placed holds nothing else: the new piece is beside it.
        let beside = self.piece_around(part).unwrap_or(part);
        let holder = model.parts[beside].parent.unwrap_or(beside);
        let mut to_holder = model.parts[holder].world.inverse();
        if self.is_mirrored(holder) {
            to_holder = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)) * to_holder;
        }
        // Each part comes after the one that holds it.
        let mut is_in = vec![false; model.parts.len()];
        for (at, it) in model.parts.iter().enumerate() {
            is_in[at] = at == part || it.parent.is_some_and(|holder| is_in[holder]);
        }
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
        Ok((holder, (place - foot).as_dvec3().to_array()))
    }

    /// The line that the script needs to ask for its places, and its whole text with it. None when it does
    /// already, or when there is nothing to ask for.
    fn line(&self, planned: &Planned) -> Result<Option<(String, Change)>, Failure> {
        if self.made.by_hand.is_some() || planned.gesture == Gesture::Leaves {
            return Ok(None);
        }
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
            let text = match self.text {
                Some(_) => String::new(),
                None => format!(", and `version = 1` in {name} beside it"),
            };
            let what = format!(
                "it is not sure where to ask for its places: write {line} in its ka.model{text}, then \
                 ask again. Nothing is written"
            );
            Failure::of_kind(Code::ModelErrors, "not_asked", Some(given), what)
        })?;
        let change = Change {
            path: path.to_owned(),
            after: typed::written(&text, &after),
            before: Some(text),
        };
        Ok(Some((line, change)))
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

    /// The model with these changes, which are not on the disk yet, once its piece is as it was asked.
    fn checked(&self, planned: &Planned, changes: &[Change]) -> Result<Made, Failure> {
        let not_placed = |what: String| {
            let what = format!("{what}. Nothing is written");
            let name = self.name();
            Failure::of_kind(Code::ModelErrors, "not_placed", Some(&name), what)
        };
        let texts = changes.iter();
        let texts = texts.map(|it| (it.path.clone(), Arc::<str>::from(it.after.as_str())));
        let script = self.script.with(texts.collect::<Typed>());
        let now = script.run(&kassets_script::Asked::default());
        let (now, _) = now.map_err(|error| {
            let error = script.failure(error).into_error();
            let what = format!("{}: {}", error.place(), error.message());
            not_placed(format!("with it the script does not run: {what}"))
        })?;
        if planned.is_in(&now) {
            return Ok(now);
        }
        let is_new = |what: &str| {
            let mut before = self.made.reading.findings.iter();
            !before.any(|it| it.what == what)
        };
        let mut findings = now.reading.findings.iter();
        let why = findings.find(|it| it.kind == FindingKind::NotPlaced && is_new(&it.what));
        let why = why.map(|it| it.what.clone());
        Err(not_placed(why.unwrap_or_else(|| {
            let key = &planned.key;
            format!("{key} is not where it was asked once the script has run")
        })))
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
        match &self.gesture {
            Gesture::Leaves => put.is_none(),
            Gesture::TakesAway => put.is_some_and(|it| it.at.is_none()),
            Gesture::Moves { at, turn, .. } => is_at(*at, *turn),
            Gesture::Adds { model, at, turn } => {
                let is_it = put.is_some_and(|it| it.model.as_ref() == Some(model));
                is_it && is_at(Some(*at), *turn)
            }
        }
    }
}

/// The path of a file from a folder of the same project, as a script writes it.
fn from_folder(folder: &Path, file: &Path) -> String {
    let both = folder.components().zip(file.components());
    let common = both.take_while(|(one, other)| one == other).count();
    let up = folder.components().count() - common;
    let start = match up {
        0 => "./".to_owned(),
        up => "../".repeat(up),
    };
    let down = file.components().skip(common);
    let down = down.map(|step| step.as_os_str().to_string_lossy().into_owned());
    start + &down.collect::<Vec<_>>().join("/")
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
    use super::*;

    #[test]
    fn a_model_is_named_from_the_folder_of_the_script() {
        for (folder, file, expected) in [
            ("/p", "/p/crate.kasset", "./crate.kasset"),
            ("/p", "/p/parts/crate.kasset", "./parts/crate.kasset"),
            ("/p/yards", "/p/parts/crate.kasset", "../parts/crate.kasset"),
            ("/p/a/b", "/p/crate.glb", "../../crate.glb"),
        ] {
            let found = from_folder(Path::new(folder), Path::new(file));
            assert_eq!(found, expected);
        }
    }

    #[test]
    fn a_place_is_three_numbers() {
        assert_eq!(place("-1.9,0, 1.2"), Ok([-1.9, 0.0, 1.2]));
        for wrong in ["", "1", "1,2", "1,2,3,4", "1,a,3", "1,inf,3", "1;2;3"] {
            assert!(place(wrong).is_err(), "{wrong}");
        }
    }
}
