//! The places that a hand gave to the pieces of a model, put on the part that `make` gives: before
//! anything is laid out, and each time the model is made, wherever it is placed. The script knows nothing
//! of it. See `docs/assemblies.md`.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::ffi::OsStr;
use std::iter;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use kassets_core::by_hand::standing::{Before, put_by_hand};
use kassets_core::by_hand::{Added, Does, ENDING, MOST_BYTES, MOST_SAID, Piece, is_by_hand, read};
use kassets_core::changes::{PieceTried, TriedVariant};
use kassets_core::folder::FolderError;
use kassets_core::is_model;
use kassets_core::model::{Ranks, key};
use kassets_core::report::{DeadSetting, Finding, FindingKind};
use kassets_core::scripts::{MOST_BYTES as SCRIPT_BYTES, asking, is_script};
use kassets_core::solids::Detail;
use mlua::Lua;

use crate::check::Bench;
use crate::error::{Said, ScriptErrorKind};
use crate::fixed::Fixed;
use crate::instead::{Instead, made as made_again};
use crate::library::{DEEPEST, Desk, ONE, filed, identified_at, one_identity_each, part_of_model};
use crate::library::{weighed, why_not};
use crate::lines::Calls;
use crate::settings::{Given, Setting, Unmet, met};
use crate::shelf::{Shelf, Told};
use crate::things::{Content, DETAIL, Held, Home, Making, Model, Occurrence, Part, held, word_of};
use crate::words::{nearest, quoted};

/// What a text takes once it is read, for each of its bytes, by excess.
const FOR_A_BYTE: usize = 16;

/// What the step of a part takes while the pieces are looked for, by excess, its name apart.
const FOR_A_STEP: usize = 128;

/// Nearer than this, in metres, the script put a piece where it was: a millimetre, but for what a
/// subtraction leaves.
const SAME_PLACE: f64 = 0.001 - 1e-9;

/// The places of one model, as its script asks for them.
pub struct ByHand {
    /// Where their text is, and who asks for it.
    text: PlacesText,
    /// Their text, as the errors say it.
    file: Arc<str>,
    /// The lines that asked for it: they led to what is put down.
    calls: Calls,
    pieces: Arc<[Piece]>,
    /// For each of them, the one that a hand put down and that its key goes through, by their ranks.
    through: Vec<Option<usize>>,
    /// Those that are put down, by their paths as they are written.
    models: HashMap<String, Rc<Making>>,
    shelf: Rc<Shelf>,
    told: Rc<RefCell<Told>>,
    /// What the text itself has over the most that is said, and that with what the last making has.
    over_read: usize,
    over: Cell<usize>,
    /// What was put on the part that was made last.
    put: RefCell<Vec<PutByHand>>,
}

/// The text of the places that a script asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacesText {
    /// Its real path.
    pub path: PathBuf,
    /// The real folder of the script that asks for it: the models that are put down are named from
    /// there. The script that is run may only give the model of that one.
    pub from: PathBuf,
    /// That script, as the errors say it.
    pub script: String,
}

/// A piece that a hand placed.
#[derive(Clone, Debug, PartialEq)]
pub struct PutByHand {
    /// The path of its part.
    pub key: String,
    /// The text, as the errors say it.
    pub file: Arc<str>,
    /// Its table in the text, by its line.
    pub line: usize,
    /// Where its pivot is, in what holds it, in metres. None for one that was taken away.
    pub at: Option<[f64; 3]>,
    /// Whether the text gives that place: one that is only turned goes where its script puts it.
    pub is_fixed: bool,
    /// In degrees, over the turn that the script gave it.
    pub turn: f64,
    /// Where the script puts it. None for one that a hand put down.
    pub given: Option<[f64; 3]>,
    /// Where the script itself puts it, which no setting that the text keeps moves: what `was` says of a table
    /// without a place. None for one that a hand put down.
    pub by_script: Option<[f64; 3]>,
    /// The model of one that a hand put down, by its path as it is written.
    pub model: Option<String>,
    /// What it is made with that this text says, as its model takes it: what it lost is not there.
    pub with: PieceTried,
    /// What it is right that it goes through: see [`Piece::meant`].
    pub meant: Arc<[String]>,
}

/// What a hand did to a part, or to what is in it.
#[derive(Default)]
struct Edits {
    /// By their places among the things of the part.
    under: BTreeMap<usize, Edits>,
    itself: Option<Edit>,
    /// After all the others.
    added: Vec<Part>,
}

enum Edit {
    /// The whole part, which may be made again.
    Put(Box<Part>),
    Gone,
}

impl Edits {
    fn of(&mut self, way: &[usize]) -> &mut Self {
        way.iter()
            .fold(self, |edits, at| edits.under.entry(*at).or_default())
    }
}

/// What a key names.
enum Named<'a> {
    /// A part of the model, by the places that lead to it. None of them for the model itself.
    Part(Vec<usize>, &'a Part),
    /// Something in another model, which goes by this name here.
    Inside(&'a str, &'a Home),
    Nothing,
}

/// The parts that a model holds, by their steps in a path: each part is looked into once.
#[derive(Default)]
struct Steps(HashMap<*const Content, HashMap<String, usize>>);

impl Steps {
    fn at(&mut self, content: &Content, step: &str, bench: &Bench) -> Result<Option<usize>, Said> {
        let known = std::ptr::from_ref(content);
        if let Some(steps) = self.0.get(&known) {
            return Ok(steps.get(step).copied());
        }
        let mut ranks = Ranks::default();
        let mut steps = HashMap::new();
        for (at, thing) in content.things.iter().enumerate() {
            let Held::Part(part) = thing else {
                continue;
            };
            bench.go_on()?;
            bench.keep(FOR_A_STEP + part.name.len().saturating_mul(2))?;
            // As in the paths of the model.
            let rank = match part.content.rank {
                Some(rank) => rank,
                None => ranks.next(None, &part.name),
            };
            steps.insert(key(&part.name, rank), at);
        }
        let found = steps.get(step).copied();
        self.0.insert(known, steps);
        Ok(found)
    }

    fn named<'a>(
        &mut self,
        root: &'a Part,
        path: &'a str,
        bench: &Bench,
    ) -> Result<Named<'a>, Said> {
        let mut steps = path.split('/');
        let mut before = steps.next().unwrap_or_default();
        if before != key(&root.name, 1) {
            return Ok(Named::Nothing);
        }
        let (mut way, mut part) = (Vec::new(), root);
        for step in steps {
            if let Some(given_by) = given_by(part) {
                return Ok(Named::Inside(before, &given_by.home));
            }
            let at = self.at(&part.content, step, bench)?;
            let found = at.and_then(|at| Some((at, part.content.things.get(at)?)));
            let Some((at, Held::Part(inside))) = found else {
                return Ok(Named::Nothing);
            };
            way.push(at);
            (part, before) = (inside, step);
        }
        Ok(Named::Part(way, part))
    }
}

/// The call to `:make` that gave a part. None for one that the script draws.
fn given_by(part: &Part) -> Option<&Occurrence> {
    part.given_by.as_ref()?.first().map(Rc::as_ref)
}

/// The last step of a key: how a piece is said.
fn last(key: &str) -> &str {
    key.rsplit_once('/').map_or(key, |(_, last)| last)
}

/// Why nothing is added in what this name is.
fn holds_its_own(name: &str) -> String {
    format!(
        "{} is a model that is placed: a piece is added beside it, or in its own places",
        quoted(name)
    )
}

/// For each piece, the first one that a hand put down among those that its key goes through.
fn through(pieces: &[Piece]) -> Vec<Option<usize>> {
    let all = pieces.iter().enumerate();
    let added = all.filter(|(_, piece)| matches!(piece.does, Does::Adds(_)));
    let added: HashMap<&str, usize> = added.map(|(at, piece)| (&*piece.key, at)).collect();
    let of = |piece: &Piece| {
        // Nothing is deeper in a model.
        let mut steps = piece.key.match_indices('/').take(DEEPEST);
        steps.find_map(|(end, _)| added.get(&piece.key[..end]).copied())
    };
    pieces.iter().map(of).collect()
}

/// Why a text of places that a script asks for is not read. Of one that is not there, the text of another model
/// is never proposed: one that another script beside it asks for, or that has the name of one.
fn why_not_read(
    desk: &Desk,
    (written, script): (&str, Option<&str>),
    refused: &FolderError,
) -> String {
    let whole = desk.folder.whole(&desk.from, written);
    let Some(whole) = whole.filter(|_| matches!(refused, FolderError::NotFound)) else {
        return why_not(&desk.folder, &desk.used, &desk.from, written, refused);
    };
    // The script is right once it comes.
    desk.used.missing(&whole);
    let names = desk.folder.names_beside(&whole);
    let own = script.and_then(|script| Path::new(script).file_name());
    let is_other = |name: &&String| is_script(Path::new(name)) && Some(OsStr::new(name)) != own;
    let texts = names.iter().filter(is_other).filter_map(|name| {
        let path = whole.with_file_name(name);
        let text = desk.scripts.source(&path, SCRIPT_BYTES);
        String::from_utf8(text.ok()?).ok()
    });
    let texts: Vec<String> = texts.collect();
    let is_of_another = |name: &str| {
        let stem = name.strip_suffix(ENDING).unwrap_or(name);
        let mut scripts = names.iter().filter(is_other);
        let is_named = scripts.any(|it| Path::new(it).file_stem() == Some(OsStr::new(stem)));
        is_named || texts.iter().any(|text| asking::names(text, name))
    };
    let places = names.iter().map(String::as_str);
    let places = places.filter(|name| is_by_hand(Path::new(name)) && !is_of_another(name));
    let name = whole.file_name().and_then(|name| name.to_str());
    match name.and_then(|name| nearest(name, places)) {
        Some(near) => format!("{refused}: {near:?}?"),
        None => format!(
            "{refused}. Take the line placed out of the script when no piece is placed any more, or bring \
             the file back"
        ),
    }
}

impl ByHand {
    /// Reads the text that a script asks for, and asks for each model that it puts down as `require` and
    /// `ka.file` do. What is wrong there is an error, as it is with them.
    pub fn read(lua: &Lua, desk: &Desk, written: &str) -> Result<Self, Said> {
        // Before it is looked for: a script is not to read any other file by its errors.
        if !is_by_hand(Path::new(written)) {
            return Err(Said::failed(format!(
                "\"placed\" of ka.model is {}: a file whose name ends with {ENDING:?} is asked for",
                quoted(written)
            )));
        }
        let unreadable = |why: String| Said {
            kind: ScriptErrorKind::Unreadable,
            ..Said::failed(format!("{}: {why}", quoted(written)))
        };
        let found = desk.folder.find(&desk.from, written).or_else(|refused| {
            // A text that is typed may not be on the disk yet: it has no link to follow then.
            let whole = desk.folder.whole(&desk.from, written);
            let typed = whole.filter(|it| desk.scripts.is_typed(it));
            typed.ok_or(refused)
        });
        let path = match found {
            Ok(path) => path,
            Err(refused) => {
                let calls = desk.bench.calls(lua)?;
                let script = calls.first().map(|line| line.script as usize);
                let script = script.map(|script| desk.shelf.script_named(script));
                let why = why_not_read(desk, (written, script.as_deref()), &refused);
                return Err(unreadable(why));
            }
        };
        // A link has a name of its own: what it leads to is not to be read by its errors either.
        if !is_by_hand(&path) {
            return Err(unreadable(format!(
                "it is a link to a file whose name does not end with {ENDING:?}"
            )));
        }
        if let Some(whole) = desk.folder.whole(&desk.from, written) {
            desk.used.way(&desk.folder, &whole);
        }
        desk.used.placed(&path);
        let bytes = desk.scripts.source(&path, MOST_BYTES);
        let bytes = bytes.map_err(|error| unreadable(error.to_string()))?;
        desk.bench.keep(bytes.len().saturating_mul(FOR_A_BYTE))?;
        let text = str::from_utf8(&bytes);
        let text = text.map_err(|_| unreadable("it is not UTF-8".to_owned()))?;
        let read = read(text).map_err(unreadable)?;

        let calls = desk.bench.calls(lua)?;
        let script = calls.first().map(|line| line.script as usize);
        let script = script.map(|script| desk.shelf.script_named(script));
        let file: Arc<str> = desk.shelf.name_of(&path).into();
        let mut by_hand = Self {
            told: desk.shelf.told(&file),
            file,
            text: PlacesText {
                path,
                from: desk.from.to_path_buf(),
                script: script.unwrap_or_else(|| "its script".to_owned()),
            },
            calls,
            through: through(&read.pieces),
            pieces: read.pieces.into(),
            models: HashMap::new(),
            shelf: Rc::clone(&desk.shelf),
            over_read: 0,
            over: Cell::default(),
            put: RefCell::default(),
        };
        for wrong in read.wrong {
            let kind = match wrong.is_left_out {
                true => FindingKind::NotPlaced,
                false => FindingKind::NotRead,
            };
            by_hand.say(kind, wrong.line, wrong.what, &desk.bench)?;
        }
        by_hand.count(read.more);
        by_hand.over_read = by_hand.over.get();
        for piece in by_hand.pieces.iter() {
            desk.bench.go_on()?;
            let Does::Adds(added) = &piece.does else {
                continue;
            };
            if !by_hand.models.contains_key(&added.model) {
                let gone = by_hand.not_there(desk, &added.model);
                let making = gone.map_or_else(|| asked(lua, desk, &added.model), Err);
                let making = making.map_err(|said| by_hand.about(piece.line, said))?;
                by_hand.models.insert(added.model.clone(), making);
            }
        }
        Ok(by_hand)
    }

    /// Where their text is, and who asks for it.
    pub fn text(&self) -> &PlacesText {
        &self.text
    }

    /// What their text says.
    pub fn pieces(&self) -> Arc<[Piece]> {
        Arc::clone(&self.pieces)
    }

    /// What was put on the part that was made last, which is not kept.
    pub fn put(&self) -> Vec<PutByHand> {
        self.put.take()
    }

    /// The part that `make` gave, with what a hand did to its pieces. `is_as_written` says whether every
    /// setting is as the script writes it: only then is a piece that is not there missing, and is one
    /// that is elsewhere moved by its script.
    pub fn put_on(&self, part: Part, is_as_written: bool, bench: &Bench) -> Result<Part, Said> {
        let mut edits = Edits::default();
        let mut steps = Steps::default();
        // Two that are the same are one that is there twice, as when a script keeps one in a name.
        let mut made: HashMap<String, Part> = HashMap::new();
        let mut put = Vec::new();
        self.over.set(self.over_read);
        for (piece, through) in self.pieces.iter().zip(&self.through) {
            bench.go_on()?;
            // What a hand put down is not in the part that `make` gave.
            let through = through.and_then(|at| self.put_down(at));
            let named = match through {
                Some((name, home)) => Named::Inside(name, home),
                None => steps.named(&part, &piece.key, bench)?,
            };
            let holder = piece.key.rsplit_once('/').map(|(holder, _)| holder);
            // One more goes in what holds it, and the others are looked for themselves.
            let named = match (&piece.does, named, holder) {
                // A setting gives the key to a part of the script: the model is not to fail for a value
                // that whoever put the piece down may never have seen.
                (Does::Adds(_), Named::Part(..), _) if !is_as_written => {
                    let what = format!(
                        "with these settings, a part of {} has the key {}: this piece is left out, and needs another key",
                        self.text.script,
                        quoted(&piece.key)
                    );
                    self.say(FindingKind::NotPlaced, piece.line, what, bench)?;
                    continue;
                }
                (Does::Adds(_), Named::Part(_, there), _) => {
                    let what = format!(
                        "{} is given at {} too: one of them needs another key",
                        quoted(&piece.key),
                        identified_at(there)
                    );
                    return Err(self.about(piece.line, Said::failed(what)));
                }
                (Does::Adds(_), Named::Nothing | Named::Inside(..), Some(holder))
                    if through.is_none() =>
                {
                    steps.named(&part, holder, bench)?
                }
                (_, named, _) => named,
            };
            let (way, there) = match named {
                Named::Part(way, there) => (way, there),
                Named::Inside(holder, home) => {
                    let what = match piece.does {
                        Does::Adds(_) => holds_its_own(holder),
                        _ => self.is_inside(last(&piece.key), holder, home),
                    };
                    self.say(FindingKind::NotPlaced, piece.line, what, bench)?;
                    continue;
                }
                Named::Nothing => {
                    // A setting takes it away: it sleeps, and comes back with it.
                    if is_as_written {
                        let missing = match piece.does {
                            Does::Adds(_) => format!("what holds {}", quoted(&piece.key)),
                            _ => quoted(&piece.key),
                        };
                        let what = format!(
                            "{missing} is not there with the settings that {} writes: this place waits for it",
                            self.text.script
                        );
                        self.say(FindingKind::NotPlaced, piece.line, what, bench)?;
                    }
                    continue;
                }
            };
            if let Does::Adds(added) = &piece.does {
                // What it holds is the same wherever its model is placed.
                if given_by(there).is_some() {
                    let what = holds_its_own(&there.name);
                    self.say(FindingKind::NotPlaced, piece.line, what, bench)?;
                    continue;
                }
                if there.content.is_point || there.content.volume.is_some() {
                    let name = quoted(&there.name);
                    let what = format!("{name} is a point or a volume: it holds nothing");
                    self.say(FindingKind::NotPlaced, piece.line, what, bench)?;
                    continue;
                }
                let (new, with) = self.added((piece, added), &mut made, bench)?;
                put.push(PutByHand {
                    with,
                    at: Some(new.place.at()),
                    turn: added.turn,
                    given: None,
                    model: Some(added.model.clone()),
                    ..PutByHand::of(piece, &self.file)
                });
                edits.of(&way).added.push(new);
                continue;
            }
            if way.is_empty() || given_by(there).is_none() {
                let name = last(&piece.key);
                let fixed = match way.is_empty() {
                    true => Fixed::Itself,
                    false => Fixed::Drawn(&self.text.script),
                };
                self.say(FindingKind::NotPlaced, piece.line, fixed.said(name), bench)?;
                continue;
            }
            let made = match &piece.does {
                Does::Moves(moved) => Some(self.made_with(piece, there, &moved.with, bench)?),
                Does::TakesAway { .. } | Does::Adds(_) => None,
            };
            // Its settings may have raised it, before or after a hand took it: that is not its script.
            let raised = made.as_ref().map(|(new, _)| new.place.at());
            let mut given = iter::once(there.place.at()).chain(raised);
            // A key may be that of another piece since, as in a loop that starts sooner.
            let (was, since) = match &piece.does {
                Does::Moves(moved) if moved.at.is_some() => {
                    (moved.was, "since: it stays where it was put by hand")
                }
                Does::Moves(moved) if moved.turn == 0.0 && !moved.with.is_empty() => (
                    moved.was,
                    "since it was changed by hand: it may be another piece",
                ),
                Does::Moves(moved) => (
                    moved.was,
                    "since it was turned by hand: it may be another piece",
                ),
                Does::TakesAway { was } => {
                    (*was, "since it was taken away: it may be another piece")
                }
                Does::Adds(_) => (None, ""),
            };
            if is_as_written && was.is_some_and(|was| given.all(|it| is_elsewhere(was, it))) {
                let (script, name) = (&self.text.script, last(&piece.key));
                let what = format!("{script} moved {name} {since}");
                self.say(FindingKind::MovedSince, piece.line, what, bench)?;
            }
            let edit = match (&piece.does, made) {
                (Does::Moves(moved), Some((new, with))) => {
                    let given = new.place.at();
                    let place = put_by_hand(&new.place, moved.at, moved.turn);
                    let place = place.map_err(|refusal| self.about(piece.line, refusal.into()))?;
                    put.push(PutByHand {
                        at: Some(place.at()),
                        is_fixed: moved.at.is_some(),
                        turn: moved.turn,
                        given: Some(given),
                        by_script: Some(there.place.at()),
                        with,
                        ..PutByHand::of(piece, &self.file)
                    });
                    Edit::Put(Box::new(Part {
                        place,
                        before: Some(Rc::new(Before {
                            place: new.place,
                            is_added: false,
                        })),
                        ..new
                    }))
                }
                _ => {
                    put.push(PutByHand {
                        given: Some(there.place.at()),
                        by_script: Some(there.place.at()),
                        ..PutByHand::of(piece, &self.file)
                    });
                    Edit::Gone
                }
            };
            edits.of(&way).itself = Some(edit);
        }
        bench.keep(put.len().saturating_mul(ONE))?;
        *self.put.borrow_mut() = put;
        if edits.under.is_empty() && edits.added.is_empty() {
            return Ok(part);
        }
        // What is wrong there is of no line of the text: of two identities, one may be of the script.
        edited(&part, edits, bench).map_err(|said| Said {
            what: format!("{}: {}", self.file, said.what),
            ..said
        })
    }

    /// The name and the model of a piece that a hand put down, by its rank.
    fn put_down(&self, at: usize) -> Option<(&str, &Home)> {
        let piece = self.pieces.get(at)?;
        let Does::Adds(added) = &piece.does else {
            return None;
        };
        let making = self.models.get(&added.model)?;
        let home: &Home = &making.home;
        Some((last(&piece.key), home))
    }

    /// A piece of the script with the settings and the variant that the text says, made again as a trial makes
    /// it. What does not go is said, and is not in what is given back.
    fn made_with(
        &self,
        piece: &Piece,
        part: &Part,
        with: &PieceTried,
        bench: &Bench,
    ) -> Result<(Part, PieceTried), Said> {
        let was = given_by(part).filter(|_| !with.is_empty());
        let Some(was) = was else {
            return Ok((part.clone(), PieceTried::default()));
        };
        let instead = Instead::from(with);
        let remade = made_again(part, (was, &instead), &self.shelf, bench);
        let (remade, left) = remade.map_err(|said| match said.kind {
            // Its model says one of its own lines, and is right for the others: the value is of the text.
            ScriptErrorKind::Failed if said.at.is_some() => Said {
                what: format!(
                    "{} (with the settings of {}:{})",
                    said.what, self.file, piece.line
                ),
                ..said
            },
            _ => self.about(piece.line, said),
        })?;
        let name = last(&piece.key);
        let mut with = with.clone();
        for unmet in left.unmet {
            let what = format!("{name}: {unmet}");
            let dead = self.dead(piece, &unmet);
            self.say_of(FindingKind::SettingUnmet, (piece.line, what), dead, bench)?;
            with.settings.put(&unmet.name, unmet.used, &[]);
        }
        if let Some(why) = left.unworn {
            let what = format!("{name}: {why}");
            self.say(FindingKind::SettingUnmet, piece.line, what, bench)?;
            with.variant = TriedVariant::AsPlaced;
        }
        // No line calls the new one: those of the script led to the first.
        let mut lines = part.named.as_deref().unwrap_or_default().to_vec();
        for line in part.content.calls.iter() {
            if !lines.contains(line) {
                lines.push(*line);
            }
        }
        let part = Part {
            named: Some(lines.into()),
            ..remade.part
        };
        Ok((part, with))
    }

    /// One more piece, under the name that the last step of its key says, and what it is made with.
    fn added(
        &self,
        (piece, added): (&Piece, &Added),
        made: &mut HashMap<String, Part>,
        bench: &Bench,
    ) -> Result<(Part, PieceTried), Said> {
        let Some(making) = self.models.get(&added.model) else {
            // What cannot be: each was asked for with the text.
            return Err(Said::failed("Kassets does not find what a hand put down"));
        };
        let mut choices = added.settings.clone();
        // A file has none, as it has no settings: it is said as one that is not there.
        let is_file = making.home.file.is_some();
        let detail = match choices.get(DETAIL).filter(|_| !is_file) {
            None => None,
            Some(Given::Word(word)) if word == "fine" => Some(Detail::Fine),
            Some(Given::Word(word)) if word == "light" => Some(Detail::Light),
            Some(_) => {
                let what = format!("{DETAIL:?} is \"fine\" or \"light\": it is left out");
                self.say(FindingKind::SettingUnmet, piece.line, what, bench)?;
                None
            }
        };
        if !is_file {
            choices.put(DETAIL, None, &[]);
        }
        let settings: Vec<&Setting> = making.settings.iter().map(|it| &**it).collect();
        let (given, unmet) = met(&settings, &choices);
        let mut with = PieceTried::from(choices);
        for unmet in unmet {
            let what = format!("{}: {unmet}", last(&piece.key));
            let dead = self.dead(piece, &unmet);
            self.say_of(FindingKind::SettingUnmet, (piece.line, what), dead, bench)?;
            with.settings.put(&unmet.name, unmet.used, &[]);
        }
        if let Some(detail) = detail {
            let word = Given::Word(word_of(detail).to_owned());
            with.settings.put(DETAIL, Some(word), &[]);
        }
        if let Some(file) = &added.variant {
            with.variant = TriedVariant::Named(file.clone());
        }
        let same = format!("{:?} {given:?} {detail:?} {:?}", added.model, added.variant);
        let one = match made.get(&same) {
            Some(one) => one.clone(),
            None => {
                let variant = added.variant.as_deref();
                let variant = variant.map(|file| self.shelf.variant(bench, making, file));
                let variant = variant.transpose();
                let variant = variant.map_err(|said| self.about(piece.line, said))?;
                // No line calls it: what is tried on it is not to be written there.
                let one = part_of_model(bench, making, given, detail, variant, None);
                let (one, _) = one.map_err(|said| self.about(piece.line, said))?;
                made.insert(same, one.clone());
                one
            }
        };
        let place = put_by_hand(&one.place, added.at, added.turn);
        let place = place.map_err(|refusal| self.about(piece.line, refusal.into()))?;
        bench.keep(ONE)?;
        let part = Part {
            name: last(&piece.key).into(),
            place,
            before: Some(Rc::new(Before {
                place: one.place,
                is_added: true,
            })),
            named: Some(Arc::clone(&self.calls)),
            label: added.label.as_deref().map(Arc::from),
            id: added.id.as_deref().map(Arc::from),
            ..one
        };
        Ok((part, with))
    }

    /// The setting that the table of a piece keeps for nothing, when its model does not have it.
    fn dead(&self, piece: &Piece, unmet: &Unmet) -> Option<DeadSetting> {
        unmet.used.is_none().then(|| DeadSetting {
            script: self.text.script.clone(),
            key: piece.key.clone(),
            name: unmet.name.clone(),
        })
    }

    /// Says that a piece is in another model, which has places of its own.
    fn is_inside(&self, piece: &str, holder: &str, home: &Home) -> String {
        if let Some(file) = &home.file {
            let file = self.shelf.name_of(&file.path);
            return Fixed::InFile(&file).said(piece);
        }
        match home.given_back.get() {
            Some(script) => {
                let script = self.shelf.script_named(script);
                Fixed::InScript(&script).said(piece)
            }
            None => {
                let script = &self.text.script;
                Fixed::Stays { holder, script }.said(piece)
            }
        }
    }

    fn say(&self, kind: FindingKind, line: usize, what: String, bench: &Bench) -> Result<(), Said> {
        self.say_of(kind, (line, what), None, bench)
    }

    /// The same, of a setting that the text keeps for nothing when there is one.
    fn say_of(
        &self,
        kind: FindingKind,
        said: (usize, String),
        dead: Option<DeadSetting>,
        bench: &Bench,
    ) -> Result<(), Said> {
        let count = {
            let told = self.told.borrow();
            if told.said.contains(&said) {
                return Ok(());
            }
            told.said.len()
        };
        if count >= MOST_SAID {
            self.count(1);
            return Ok(());
        }
        let (line, what) = &said;
        bench.keep(ONE + what.len().saturating_mul(2))?;
        let place = format!("{}:{line}", self.file);
        self.shelf.say(Finding {
            dead: dead.map(Box::new),
            ..Finding::new(kind, place, what.as_str())
        });
        self.told.borrow_mut().said.insert(said);
        Ok(())
    }

    /// Counts what is over the most that is said.
    fn count(&self, more: usize) {
        self.over.set(self.over.get() + more);
        let mut told = self.told.borrow_mut();
        told.more = told.more.max(self.over.get());
    }

    /// What is said of a model that is not there: no command writes its new name, and it is seldom near the one before.
    /// None for one that is there, or that is wrong otherwise.
    fn not_there(&self, desk: &Desk, written: &str) -> Option<Said> {
        let path = Path::new(written);
        let refused = desk.folder.find(&desk.from, written).err();
        let is_gone = matches!(refused, Some(FolderError::NotFound));
        if !is_gone || !(is_script(path) || is_model(path)) {
            return None;
        }
        // The text is right once it comes.
        let whole = desk.folder.whole(&desk.from, written);
        if let Some(whole) = &whole {
            desk.used.missing(whole);
        }
        let script = self.calls.first().map(|line| line.script as usize);
        let required = script.map(|script| desk.scripts.required_by(script));
        let required = required.unwrap_or_default();
        let named = &self.text.script;
        // A slip in the name: what the folder has beside it.
        let beside = || {
            let whole = whole.as_ref()?;
            let names = desk.folder.names_beside(whole);
            let near = nearest(
                whole.file_name()?.to_str()?,
                names.iter().map(String::as_str),
            )?;
            Some(format!(": {}?", quoted(near)))
        };
        // The only one that is required may be another model: it is asked, not told.
        let only = required
            .first()
            .filter(|_| required.len() == 1 && is_script(path));
        let now = match (renamed(written, &required), only) {
            (Some(near), _) => Some(format!(": {named} requires {}", quoted(&near))),
            (None, Some(only)) => Some(format!(
                ". {named} requires only {}: is it that one?",
                quoted(only)
            )),
            (None, None) => beside(),
        };
        let what = format!(
            "{}: the file is not found. If it was renamed, change the line model = {} in {}{}",
            quoted(written),
            quoted(written),
            self.file,
            now.unwrap_or_default()
        );
        Some(Said {
            kind: ScriptErrorKind::Unreadable,
            ..Said::failed(what)
        })
    }

    /// An error with the line of the text that led to it, but for one that is of a line of a script.
    fn about(&self, line: usize, said: Said) -> Said {
        if said.at.is_some() {
            return said;
        }
        Said {
            what: format!("{}:{line}: {}", self.file, said.what),
            ..said
        }
    }
}

impl PutByHand {
    /// One that is not there, of this text.
    fn of(piece: &Piece, file: &Arc<str>) -> Self {
        Self {
            key: piece.key.clone(),
            file: Arc::clone(file),
            line: piece.line,
            at: None,
            is_fixed: false,
            turn: 0.0,
            given: None,
            by_script: None,
            model: None,
            with: PieceTried::default(),
            meant: Arc::clone(&piece.meant),
        }
    }
}

/// Whether the script puts a piece elsewhere than where it did when a hand took it.
fn is_elsewhere(was: [f64; 3], given: [f64; 3]) -> bool {
    let mut both = was.iter().zip(given);
    both.any(|(was, now)| (was - now).abs() >= SAME_PLACE)
}

/// Which of the models that a script requires may be the one of before, by its new name: one that has nearly its name.
fn renamed(written: &str, required: &[String]) -> Option<String> {
    let stem = |path: &str| Some(Path::new(path).file_stem()?.to_str()?.to_owned());
    let all: Vec<&String> = match is_script(Path::new(written)) {
        true => required.iter().collect(),
        false => Vec::new(),
    };
    let stems: Vec<String> = all.iter().filter_map(|it| stem(it)).collect();
    let near = nearest(&stem(written)?, stems.iter().map(String::as_str));
    let near = near.and_then(|near| all.iter().find(|it| stem(it).as_deref() == Some(near)));
    near.map(|it| (*it).clone())
}

/// The model of a script, or of a file, by the path that is written of it.
fn asked(lua: &Lua, desk: &Desk, written: &str) -> Result<Rc<Making>, Said> {
    let path = Path::new(written);
    if is_model(path) {
        return filed(lua, desk, written);
    }
    if !is_script(path) {
        return Err(Said::failed(format!(
            "`model` is {}: a .kasset, .glb, .gltf or .fbx file is asked for",
            quoted(written)
        )));
    }
    let value = desk.scripts.given_by(lua, &desk.from, written);
    let value = value.map_err(|error| Said::of(&error))?;
    let model = held::<Model>(&value).map(|Model(making)| making);
    // A script that gives none was refused as it was read.
    model.ok_or_else(|| Said::failed(format!("{} gives no model", quoted(written))))
}

/// The part once this is done to what it holds. What is not touched is shared with the one of before.
fn edited(part: &Part, edits: Edits, bench: &Bench) -> Result<Part, Said> {
    bench.go_on()?;
    let content = &part.content;
    let count = content.things.len() + edits.added.len();
    bench.keep(ONE + count.saturating_mul(size_of::<Held>()))?;
    let mut things = content.things.clone();
    for (at, inside) in edits.under {
        let Some(Held::Part(was)) = content.things.get(at) else {
            continue;
        };
        things[at] = match inside.itself {
            Some(Edit::Gone) => Held::Gone(was.clone()),
            Some(Edit::Put(part)) => Held::Part(*part),
            None => Held::Part(edited(was, inside, bench)?),
        };
    }
    things.extend(edits.added.into_iter().map(Held::Part));
    one_identity_each(&part.name, &things)?;
    let weight = weighed(&part.name, &things, bench)?;
    Ok(Part {
        content: Rc::new(content.with(things, weight)),
        ..part.clone()
    })
}
