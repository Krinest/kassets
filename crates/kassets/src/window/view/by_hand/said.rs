//! What the pieces that a hand placed meet, said over the picture once the hand let go: one line, the worst
//! first, and a colour on each piece. It is what `ka validate` says, by the same function of the core, with
//! the pieces where the hand has them. It is looked for away from the window, and a hand that takes a piece
//! again stops it.
//!
//! The movements of the models that are placed are noted from their scripts alone, once for a reading. Until
//! they are known, what is known already is said, and when that is nothing, that they are awaited.

use std::collections::{HashMap, HashSet};
use std::iter;
use std::mem;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use gpui_design_system::motion::HOVER;
use gpui_design_system::{Button, Icon, fade, icon, palette, toast};
use gpui_kit::{
    AnyElement, AppContext, ClickEvent, Context, EventEmitter, InteractiveElement, IntoElement,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Task, TestSupportExt,
    Window, div, px,
};
use kassets_core::by_hand::ground::Ground;
use kassets_core::by_hand::standing::{Placer, Puts};
use kassets_core::by_hand::writing::Gesture;
use kassets_core::by_hand::{Does, Piece};
use kassets_core::changes::{Looks, Tint};
use kassets_core::engine::{Moves, Moving};
use kassets_core::fixings::{GoOn, OncePut, held_once_put, undone_once_put, without_held};
use kassets_core::meets::{Looked, Moved, OnTheWay, Put, once_put};
use kassets_core::motions::{Motion, Noted};
use kassets_core::solids::grouped;
use kassets_core::{Finding, FindingKind};
use kassets_render::{Loaded, Noting, Scripts};
use kassets_script::Stop;

use super::super::{ModelView, moment};
use super::name_of;
use super::swept::{Swept, Ways, ways_of};
use crate::script::Script;
use crate::tries::{LONGEST, OfPlacedModels};
use crate::window::parts::last_step;
use crate::window::said::{floating, headed};

/// How long nothing changes before the pieces are looked at: a key that is held down goes on.
const REST: Duration = Duration::from_millis(100);

/// How long nothing is said before the movements that are not known yet are.
const QUIET: Duration = Duration::from_secs(1);
const AWAITED: &str = "The movements around it are still being looked at.";

/// The most that the line takes of the width.
const WIDTH: f32 = 560.0;
/// The least that its buttons leave to its words: they go under them before that.
const LEAST: f32 = 150.0;

/// Of a piece that goes through another one, and of one that meets something else. Not colours of the theme:
/// the background of the picture never changes.
const THROUGH: Tint = Tint([217, 51, 38]);
pub(super) const MEETS: Tint = Tint([242, 158, 26]);

/// The movements of the models that the script places are to be noted.
pub struct FindMoves;

impl EventEmitter<FindMoves> for ModelView {}

/// Made by the first look, away from the window.
type Kept = Arc<Mutex<Option<Looked>>>;

/// What is known of what the pieces meet.
#[derive(Default)]
pub struct Met {
    /// The model that is looked at, by the number of its reading: it keeps what the next look needs.
    looked: Option<(u64, Kept)>,
    looking: Option<Looking>,
    /// The last pieces that could not be put on the model: they are not tried again.
    not_put: Option<Of>,
    found: Option<Found>,
    /// The movements of the models that are placed, by the number of the reading.
    placed: Option<(u64, PlacedMoves)>,
    seen: Option<Seen>,
    quiet: Option<Quiet>,
    /// The way of what the line speaks of.
    pub(super) swept: Swept,
    worn: Option<Worn>,
    /// What the line says, still read while it goes away.
    line: Option<Line>,
    /// How many times the pieces were put on the model to be looked at.
    #[cfg(test)]
    tries: usize,
}

impl Met {
    /// Nothing is judged any more.
    fn leave(&mut self) {
        *self = Self {
            line: self.line.take(),
            swept: mem::take(&mut self.swept),
            ..Self::default()
        };
    }
}

/// The looks of the model, with a colour on some pieces.
struct Worn {
    from: Arc<Looks>,
    colours: Vec<(String, Tint)>,
    made: Arc<Looks>,
}

/// What a look is about.
#[derive(Clone)]
struct Of {
    read: u64,
    pieces: Arc<[Piece]>,
    /// How many of the movements were noted, or refused. They only come.
    known: usize,
}

impl PartialEq for Of {
    fn eq(&self, other: &Self) -> bool {
        let is_same = (self.read, self.known) == (other.read, other.known);
        is_same && are_same(&self.pieces, &other.pieces)
    }
}

/// It is asked at each image, nearly always of one list: its pieces are then not gone through.
fn are_same(one: &Arc<[Piece]>, other: &Arc<[Piece]>) -> bool {
    Arc::ptr_eq(one, other) || one == other
}

/// A look on its way. Dropped, it stops.
struct Looking {
    of: Of,
    wanted: Arc<AtomicBool>,
    _task: Task<()>,
}

impl Drop for Looking {
    fn drop(&mut self) {
        self.wanted.store(false, Ordering::Relaxed);
    }
}

pub(super) struct Found {
    of: Of,
    findings: Vec<Finding>,
    pub(super) ways: Ways,
    moves: Arc<OfMoves>,
}

/// Nothing is said, and movements are not known yet.
struct Quiet {
    is_long: bool,
    _timer: Task<()>,
}

/// The movements of a model that were noted.
type AllNoted = Vec<(Motion, Arc<Noted>)>;

/// All that moves in a model, as far as it is known.
struct OfMoves {
    own: Option<Moves>,
    has_unknown: bool,
    placed: Arc<OfPlacedModels>,
    /// Those that are not looked at, and why: a sentence for each.
    left_out: Vec<String>,
}

impl OfMoves {
    /// Without what is `gone`: the parts that a hand took away, in their order.
    fn all(&self, gone: &[usize]) -> Vec<Moved<'_>> {
        self.placed.moved(self.own.as_ref(), self.has_unknown, gone)
    }

    /// Adds those of the model itself, as they are with these pieces. It copies the parts of the model: it is
    /// for the background.
    fn add_own(
        &mut self,
        noted: AllNoted,
        (placer, read): (&Placer, &Loaded),
        (pieces, puts): (&[Piece], &Puts),
    ) {
        if noted.is_empty() {
            return;
        }
        let movements = noted.into_iter().map(|(motion, noted)| Moving {
            name: motion.name,
            seconds: motion.seconds,
            noted: Noted::clone(&noted),
            is_kept: false,
        });
        let mut own = Moves {
            rest: read.model.parts.clone(),
            movements: movements.collect(),
        };
        let has_at = |piece: &&Piece| match &piece.does {
            Does::Moves(moved) => moved.at.is_some(),
            Does::Adds(added) => added.at.is_some(),
            Does::TakesAway { .. } => false,
        };
        let fixed = pieces.iter().filter(has_at);
        let fixed = fixed.filter_map(|piece| Some(placer.at(&piece.key, &[])?.0));
        let fixed: HashSet<usize> = fixed.collect();
        once_put(&mut own, puts, &fixed);
        self.own = Some(own);
    }
}

enum PlacedMoves {
    Asked,
    Coming {
        _run: Coming,
    },
    /// Or why the scripts could not be asked.
    Known(Result<Arc<OfPlacedModels>, String>),
}

/// Scripts that run for their movements. Dropped, they stop.
struct Coming {
    stop: Stop,
    _task: Task<()>,
}

impl Drop for Coming {
    fn drop(&mut self) {
        self.stop.stop();
    }
}

/// A movement that is played up to the moment when a piece is in its way, and that stays there.
struct Seen {
    /// The number of the reading that it is of, and the pieces that were there.
    read: u64,
    pieces: Arc<[Piece]>,
    way: OnTheWay,
    moves: Arc<OfMoves>,
    since: Instant,
    is_calm: bool,
    /// The last moment that was shown, over which places, and what it gave.
    last: Option<(f32, Puts, Arc<Puts>)>,
}

impl Seen {
    fn is_running(&self, now: Instant) -> bool {
        let gone = now.saturating_duration_since(self.since);
        !self.is_calm && gone.as_secs_f64() < self.way.from
    }

    fn seconds(&self, now: Instant) -> f32 {
        match self.is_running(now) {
            true => now.saturating_duration_since(self.since).as_secs_f32(),
            false => self.way.from as f32,
        }
    }
}

#[derive(Clone)]
struct Line {
    what: SharedString,
    how: SharedString,
    /// What makes it right: a piece, and the word of its table.
    right: Option<(String, String)>,
    /// The words of its button.
    is_right: SharedString,
    /// It is of a movement, that can be seen.
    has_way: bool,
    /// Nothing is to be mended.
    is_quiet: bool,
}

/// What the line is about.
pub(super) struct Worst {
    pub(super) finding: Finding,
    /// Whether several pieces are chosen, and how many of them touch nothing, of how many: when that is more
    /// than what the finding says.
    is_of_several: bool,
    hanging: Option<(usize, usize)>,
    /// How many more there are, that none of this says.
    others: usize,
}

fn on_the_way(finding: &Finding) -> Option<&OnTheWay> {
    finding.meeting.as_ref()?.on_the_way.as_ref()
}

/// The worst first.
fn rank(kind: FindingKind) -> u8 {
    match kind {
        FindingKind::GoesThrough => 0,
        FindingKind::InTheWay => 1,
        FindingKind::TouchesNothing => 2,
        FindingKind::HoldsNothing => 3,
        FindingKind::FixingLeftOut => 4,
        FindingKind::OutOfMotion => 5,
        _ => 6,
    }
}

pub(in crate::window::view) fn by_key(pieces: &[Piece]) -> HashMap<&str, &Piece> {
    pieces.iter().map(|it| (&*it.key, it)).collect()
}

/// Whether a hand changed what is at this path from `then` to `now`: itself, or what holds it.
fn is_another(path: &str, then: &HashMap<&str, &Piece>, now: &HashMap<&str, &Piece>) -> bool {
    let mut holders = iter::successors(Some(path), |path| Some(path.rsplit_once('/')?.0));
    holders.any(|key| then.get(key).map(|it| &it.does) != now.get(key).map(|it| &it.does))
}

/// What is still true of what was found with the pieces of `then`: nothing is said of a piece that is another
/// one `now`, nor of what it met.
fn still_true<'a>(findings: &'a [Finding], then: &[Piece], now: &[Piece]) -> Vec<&'a Finding> {
    if findings.is_empty() {
        return Vec::new();
    }
    let (then, now) = (by_key(then), by_key(now));
    let has_moved = |path: &str| is_another(path, &then, &now);
    let is_true = |finding: &&Finding| {
        let key = finding.object.as_deref().unwrap_or_default();
        let word = finding.meeting.as_ref().map(|it| &it.word);
        let is_right = word.is_some_and(|word| {
            let piece = now.get(key);
            piece.is_some_and(|it| it.meant.contains(word))
        });
        !is_right && !has_moved(key) && word.is_none_or(|word| !has_moved(word))
    };
    findings.iter().filter(is_true).collect()
}

/// What `ka validate` says of these pieces, in the text of this name, once they are put on the model. None
/// once it is not wanted any more.
fn judged(
    looked: &mut Looked,
    (placer, read): (&Placer, &Loaded),
    (pieces, puts, file): (&[Piece], &Puts, &str),
    moves: &OfMoves,
    wanted: &Arc<AtomicBool>,
) -> Option<Vec<Finding>> {
    let there = pieces.iter().filter(|piece| is_there(placer, piece));
    let put = there.map(|piece| Put {
        key: &piece.key,
        place: format!("{file}:{}", piece.line),
        meant: &piece.meant,
        is_added: matches!(piece.does, Does::Adds(_)),
    });
    let put: Vec<Put> = put.collect();
    if put.is_empty() {
        return Some(Vec::new());
    }
    let mut found = moves.placed.found(&read.model, &puts.gone);
    let left_out = moves.left_out.iter();
    found.extend(left_out.map(|what| Finding::new(FindingKind::NotTried, "", what.as_str())));
    let (of_text, moves) = ((&*read.facts, &put[..]), moves.all(&puts.gone));
    let by_script = placer.by_script(pieces);
    let ground = Ground::of(&read.model, placer, (pieces, puts));
    let puts = (puts, by_script.as_ref(), ground);
    found.extend(looked.look(puts, of_text, &moves, wanted)?);
    Some(found)
}

/// Whether a piece of a text is in the model, as the text says that it came there.
fn is_there(placer: &Placer, piece: &Piece) -> bool {
    let part = placer.at(&piece.key, &[]).map(|it| it.0);
    let before = part.and_then(|part| placer.before(part));
    match &piece.does {
        Does::TakesAway { .. } => false,
        Does::Moves(_) => before.is_some_and(|it| !it.is_added),
        Does::Adds(_) => before.is_some_and(|it| it.is_added),
    }
}

/// What `ka validate` says of the fixings that a hand undid with these pieces, and what becomes of each of them. None
/// once it is not wanted any more.
fn of_fixings(
    (placer, read): (&Placer, &Loaded),
    (pieces, puts): (&[Piece], &Puts),
    wanted: &Arc<AtomicBool>,
) -> Option<(Vec<Finding>, HashMap<usize, OncePut>)> {
    let wanted = wanted.clone();
    let go_on: GoOn = Rc::new(move || wanted.load(Ordering::Relaxed));
    let of = (&*read.model, &*read.script.made_of);
    let part_of = |piece: &Piece| Some(placer.at(&piece.key, &[])?.0);
    let there = pieces.iter().filter(|piece| is_there(placer, piece));
    let parts: Vec<usize> = there.filter_map(part_of).collect();
    let modules = read.modules().as_ref();
    let is_on = modules.is_ok_and(|it| it.destruction == Some(true));
    let mut undone = undone_once_put(of, puts, &parts, is_on, &go_on)?;
    // Not what the text of a model that is placed took away.
    let own: HashSet<&str> = pieces.iter().map(|it| &*it.key).collect();
    undone.retain(|finding| {
        let key = finding.object.as_deref();
        finding.kind != FindingKind::FixingLeftOut || key.is_some_and(|key| own.contains(key))
    });
    // Those that the last run placed too: a hand may have put one back since.
    let ran = read.script.stands.pieces.iter();
    let parts: Vec<usize> = pieces.iter().chain(ran).filter_map(part_of).collect();
    let held = held_once_put(of.0, of.1, puts, &parts, &go_on)?;
    Some((undone, held))
}

impl ModelView {
    /// Before each image: the pieces are looked at when they are not those of the last look. Never while a
    /// hand holds one, nor out of the mode. A hand on a setting makes many models: only the last one is
    /// looked at.
    pub(super) fn settle_met(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.by_hand.is_on {
            self.by_hand.met.leave();
            return;
        }
        if self.is_piece_held() || self.is_setting_moved() {
            let read = self.shown.as_ref().map(|shown| shown.read_id());
            let met = &mut self.by_hand.met;
            met.looking = None;
            met.seen = None;
            met.quiet = None;
            // The scripts that run for a model that is gone do not wait for the hand to stop.
            if met.placed.as_ref().is_some_and(|(of, _)| Some(*of) != read) {
                met.placed = None;
            }
            return;
        }
        self.ask_for_moves(cx);
        let Some(of) = self.to_look_at() else { return };
        self.settle_seen(&of);
        let met = &mut self.by_hand.met;
        if met.found.as_ref().is_some_and(|found| found.of == of) {
            met.looking = None;
        } else if met.looking.as_ref().is_none_or(|looking| looking.of != of)
            && met.not_put.as_ref() != Some(&of)
        {
            self.look_at_pieces(of, cx);
        }
        self.settle_quiet(cx);
        if self.is_met_played(moment(cx).now) {
            // The last image has the exact light.
            window.request_animation_frame();
        }
    }

    /// The movement that is seen goes back to rest once a piece is elsewhere, or once the line is about something
    /// else: nothing would say any more how to close it. It stays while a run is awaited, or failed.
    fn settle_seen(&mut self, of: &Of) {
        let Some(seen) = self.by_hand.met.seen.take() else {
            return;
        };
        let worst = self.worst_met();
        let way = worst.as_ref().and_then(|worst| on_the_way(&worst.finding));
        let is_there = seen.read == of.read && are_same(&seen.pieces, &of.pieces);
        if is_there && way == Some(&seen.way) {
            self.by_hand.met.seen = Some(seen);
        }
    }

    /// Notes since when nothing is said though movements are awaited, for the line to say it once it lasts.
    fn settle_quiet(&mut self, cx: &mut Context<Self>) {
        if !(self.is_awaiting_moves() && self.met_now().is_empty()) {
            self.by_hand.met.quiet = None;
        } else if self.by_hand.met.quiet.is_none() {
            let timer = cx.spawn(async move |view, cx| {
                cx.background_executor().timer(QUIET).await;
                // The view may be closed.
                let _ = view.update(cx, |view, cx| {
                    if let Some(quiet) = &mut view.by_hand.met.quiet {
                        quiet.is_long = true;
                    }
                    cx.notify();
                });
            });
            self.by_hand.met.quiet = Some(Quiet {
                is_long: false,
                _timer: timer,
            });
        }
    }

    /// Whether a movement of the model, or of one that it places, is still to be noted, for a piece that a hand
    /// placed. Never while a movement is played.
    fn is_awaiting_moves(&self) -> bool {
        let there = self.by_hand.there.as_ref();
        let is_there = |piece: &Piece| !matches!(piece.does, Does::TakesAway { .. });
        let has_pieces = there.is_some_and(|there| there.iter().any(is_there));
        let shown = self.shown.as_ref().filter(|_| has_pieces);
        let shown = shown.and_then(|shown| Some((shown.read_id(), shown.read.as_ref()?)));
        let Some((id, read)) = shown.filter(|_| self.is_placing() && self.moved_by().is_none())
        else {
            return false;
        };
        let is_awaited = |motion: &Motion| {
            let noting = read.noting(&motion.name);
            matches!(noting, Some(Noting::Waits | Noting::Coming))
        };
        let placed = self.by_hand.met.placed.as_ref();
        let of_placed =
            placed.is_some_and(|(of, moves)| *of == id && !matches!(moves, PlacedMoves::Known(_)));
        of_placed || read.script.motions.iter().any(is_awaited)
    }

    /// What there is to look at now. None while the places are not known.
    fn to_look_at(&self) -> Option<Of> {
        let shown = self.shown.as_ref()?;
        let (id, read) = (shown.read_id(), shown.read.as_ref()?);
        let own = read.script.motions.iter();
        let own = own.filter(|it| {
            let noting = read.noting(&it.name);
            matches!(noting, Some(Noting::Noted(_) | Noting::Refused(_)))
        });
        let placed = self.placed_moves(id).is_some();
        Some(Of {
            read: id,
            pieces: self.by_hand.there.clone()?,
            known: own.count() + usize::from(placed),
        })
    }

    /// The movements of the models that are placed, once they are known.
    fn placed_moves(&self, read: u64) -> Option<&Result<Arc<OfPlacedModels>, String>> {
        match self.by_hand.met.placed.as_ref()? {
            (of, PlacedMoves::Known(known)) if *of == read => Some(known),
            _ => None,
        }
    }

    fn look_at_pieces(&mut self, of: Of, cx: &mut Context<Self>) {
        // The one before stops first.
        self.by_hand.met.looking = None;
        let Some(placer) = self.placer() else { return };
        let read = self.shown.as_ref().and_then(|shown| shown.read.clone());
        let Some(read) = read else { return };
        #[cfg(test)]
        {
            self.by_hand.met.tries += 1;
        }
        // The script is to run again for them, or a place is refused: what was found before stays.
        let Ok(puts) = placer.put(&of.pieces) else {
            self.by_hand.met.not_put = Some(of);
            return;
        };
        let (noted, mut moves) = self.known_moves(of.read, &read);
        let file = self.places_file().map(|file| name_of(&file));
        let known = self.by_hand.met.looked.as_ref();
        let known = known.filter(|(id, _)| *id == of.read);
        let looked = known.map_or_else(Kept::default, |(_, looked)| looked.clone());
        self.by_hand.met.looked = Some((of.read, looked.clone()));

        let wanted = Arc::new(AtomicBool::new(true));
        let (still_wanted, executor) = (wanted.clone(), cx.background_executor().clone());
        let pieces = of.pieces.clone();
        let look = cx.background_spawn(async move {
            executor.timer(REST).await;
            let file = file.unwrap_or_default();
            let mut found = {
                // One that was stopped may still be on its way out.
                let mut looked = looked.lock().unwrap_or_else(PoisonError::into_inner);
                let looked = looked.get_or_insert_with(|| Looked::new(&read.model));
                moves.add_own(noted, (&*placer, &read), (&*pieces, &puts));
                let of_text = (&*pieces, &puts, &*file);
                judged(looked, (&*placer, &read), of_text, &moves, &still_wanted)?
            };
            // Nothing of it is kept for the next look, which does not wait for it.
            let (undone, fixings) =
                of_fixings((&*placer, &read), (&*pieces, &puts), &still_wanted)?;
            // What a fixing says of a piece that a hand moved off it ends with where it is.
            found.extend(undone);
            without_held(&mut found, (&*read.model, &*read.script.made_of), &fixings);
            let ways = ways_of(&found, (&*read.model, &puts), &moves.all(&[]));
            Some((found, ways, Arc::new(moves), fixings))
        });
        let task = cx.spawn(async move |view, cx| {
            // None once it is not wanted any more.
            let Some((findings, ways, moves, fixings)) = look.await else {
                return;
            };
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                let met = &mut view.by_hand.met;
                if let Some(looking) = met.looking.take() {
                    let of = (looking.of.read, looking.of.pieces.clone());
                    view.fixings.hear_hand(of, fixings);
                    met.found = Some(Found {
                        of: looking.of.clone(),
                        findings,
                        ways,
                        moves,
                    });
                    cx.notify();
                }
            });
        });
        self.by_hand.met.looking = Some(Looking {
            of,
            wanted,
            _task: task,
        });
    }

    /// The movements of the model that is shown, which its last run noted, then what is known beside them.
    fn known_moves(&self, id: u64, read: &Loaded) -> (AllNoted, OfMoves) {
        let motions = &read.script.motions;
        let (mut noted, mut left_out) = (Vec::new(), Vec::new());
        for motion in motions {
            match read.noting(&motion.name) {
                Some(Noting::Noted(it)) => noted.push((motion.clone(), it)),
                Some(Noting::Refused(why)) => {
                    let name = &motion.name;
                    left_out.push(format!("the movement {name} is not looked at: {why}"));
                }
                Some(Noting::Waits | Noting::Coming) | None => {}
            }
        }
        let placed = match self.placed_moves(id) {
            Some(Ok(placed)) => Some(placed.clone()),
            Some(Err(why)) => {
                left_out.push(format!(
                    "the movements of the models that are placed are not looked at: {why}"
                ));
                None
            }
            None => None,
        };
        let moves = OfMoves {
            own: None,
            has_unknown: noted.len() < motions.len() || placed.is_none(),
            placed: placed.unwrap_or_default(),
            left_out,
        };
        (noted, moves)
    }

    /// Asks once for the movements of the models that are placed, from the first piece that a hand placed.
    fn ask_for_moves(&mut self, cx: &mut Context<Self>) {
        let has_pieces = self.by_hand.there.as_ref().is_some_and(|it| !it.is_empty());
        let Some(shown) = self.shown.as_ref().filter(|_| has_pieces) else {
            return;
        };
        let (id, Some(read)) = (shown.read_id(), &shown.read) else {
            return;
        };
        let met = &mut self.by_hand.met;
        if met.placed.as_ref().is_some_and(|(of, _)| *of == id) {
            return;
        }
        // The first part is the model itself, whose movements the loader notes.
        let placed = read.script.made_of.parts.iter().skip(1).flatten();
        let mut sources = placed.flat_map(|ranks| ranks.iter());
        let has_some = sources.any(|&rank| {
            let source = read.script.made_of.sources.get(rank);
            source.is_some_and(|source| source.motions > 0)
        });
        let now = match has_some {
            true => PlacedMoves::Asked,
            false => PlacedMoves::Known(Ok(Arc::default())),
        };
        met.placed = Some((id, now));
        if has_some {
            cx.emit(FindMoves);
        }
    }

    /// Runs the scripts of the models that are placed, each alone, for their movements: away from the window,
    /// and after the scripts that it waits for.
    pub fn find_moves(&mut self, scripts: Scripts, cx: &mut Context<Self>) {
        let (Some(shown), Some(folder)) = (&self.shown, self.folder.clone()) else {
            return;
        };
        let (id, Some(read)) = (shown.read_id(), shown.read.clone()) else {
            return;
        };
        // The mode may be left since.
        if !matches!(&self.by_hand.met.placed, Some((of, PlacedMoves::Asked)) if *of == id) {
            return;
        }
        let path = folder.root().join(&*shown.file);
        let stop = Stop::default();
        let asked = stop.clone();
        let finding = cx.background_spawn(async move {
            // It ran already, but its project may be taken from the list meanwhile.
            let trusted = scripts.ask(&folder).map_err(|project| {
                let why = project.why;
                why.unwrap_or_else(|| "the scripts of this project may not run".to_owned())
            })?;
            let script = trusted.script(&path).map_err(|why| why.to_string())?;
            let script = script.with(read.script.with.typed.clone());
            let script = Script::of(script, &path).beside(scripts, asked);
            let of = (&*read.model, &*read.script.made_of);
            Ok::<_, String>(Arc::new(OfPlacedModels::of(&script, of, LONGEST)))
        });
        let task = cx.spawn(async move |view, cx| {
            let found = finding.await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.by_hand.met.placed = Some((id, PlacedMoves::Known(found)));
                cx.notify();
            });
        });
        let coming = Coming { stop, _task: task };
        self.by_hand.met.placed = Some((id, PlacedMoves::Coming { _run: coming }));
    }

    /// What was found in the model that is shown. What was found in another one is not said of it.
    pub(super) fn found_there(&self) -> Option<&Found> {
        let id = self.shown.as_ref()?.read_id();
        let found = self.by_hand.met.found.as_ref();
        found.filter(|found| found.of.read == id)
    }

    /// The pieces that what is said is to be true of: those under the hand once it went far, or as they are to be.
    pub(super) fn pieces_now(&self) -> Option<&Arc<[Piece]>> {
        let held = self.by_hand.held.as_ref().filter(|held| held.is_far);
        let held = held.map(|held| &held.pieces);
        held.or(self.by_hand.there.as_ref())
    }

    /// What is still true of what was found, until the pieces are looked at again. Nothing while a movement is
    /// played: the pieces are then seen where the last run had them.
    fn met_now(&self) -> Vec<&Finding> {
        if !self.is_placing() || self.moved_by().is_some() {
            return Vec::new();
        }
        let (Some(found), Some(now)) = (self.found_there(), self.pieces_now()) else {
            return Vec::new();
        };
        match Arc::ptr_eq(now, &found.of.pieces) {
            true => found.findings.iter().collect(),
            false => still_true(&found.findings, &found.of.pieces, now),
        }
    }

    /// What the line is about: the worst finding of the pieces that are chosen, or of all when nothing is said
    /// of those.
    pub(super) fn worst_met(&mut self) -> Option<Worst> {
        self.by_hand.met.found.as_ref()?;
        let chosen = self.chosen_to_place();
        let chosen = chosen.iter().flat_map(|chosen| &chosen.pieces);
        let chosen: HashSet<&str> = chosen.map(|(_, key)| key.as_str()).collect();
        let is_chosen = |it: &Finding| {
            let key = it.object.as_deref();
            key.is_some_and(|key| chosen.contains(key))
        };
        let hangs = |it: &Finding| it.kind == FindingKind::TouchesNothing && is_chosen(it);
        // What a hand left out is of the gesture that did it: once others are chosen, it is about something else.
        let is_of_before = |it: &Finding| {
            it.kind == FindingKind::FixingLeftOut && !chosen.is_empty() && !is_chosen(it)
        };
        let mut all = self.met_now();
        all.retain(|it| !is_of_before(it));
        let worst = *all
            .iter()
            .min_by_key(|it| (!is_chosen(it), rank(it.kind)))?;
        let hanging = all.iter().filter(|it| hangs(it)).count();
        // Of one alone, the finding says it.
        let of_hanging = usize::from(hangs(worst));
        let is_of_several = chosen.len() > 1;
        let is_told = is_of_several && hanging > of_hanging;
        let said = if is_told { 1 + hanging - of_hanging } else { 1 };
        Some(Worst {
            finding: worst.clone(),
            is_of_several,
            hanging: is_told.then_some((hanging, chosen.len())),
            others: all.len() - said,
        })
    }

    fn line_of_met(&mut self) -> Option<Line> {
        let worst = self.worst_met()?;
        let finding = worst.finding;
        let way = on_the_way(&finding);
        let mut how = Vec::new();
        match (finding.kind, way) {
            (FindingKind::GoesThrough, _) => how.push("It stays where it was put.".to_owned()),
            (FindingKind::TouchesNothing, _) => {
                how.push("Drag it, and it rests on what is under it.".to_owned());
            }
            (_, Some(way)) => {
                let script = self.script_of(way.of);
                how.push(format!("The movement is one that {script} declares."));
            }
            _ => {}
        }
        how.extend(worst.hanging.map(|(hanging, all)| match hanging {
            1 => format!(
                "1 of the {} that are chosen hangs over nothing.",
                grouped(all as u64)
            ),
            many if many == all => format!(
                "The {} that are chosen hang over nothing.",
                grouped(all as u64)
            ),
            many => format!(
                "{} of the {} that are chosen hang over nothing.",
                grouped(many as u64),
                grouped(all as u64)
            ),
        }));
        if worst.others > 0 {
            how.push(format!("{} more to know.", grouped(worst.others as u64)));
        }
        let has_way = way.is_some();
        // Of several that are chosen, it is for one alone.
        let one = finding.object.as_deref().filter(|_| worst.is_of_several);
        let is_right = one.map(|key| format!("{} is right so", last_step(key)));
        let word = finding.meeting.map(|meeting| meeting.word);
        // It begins with what is left out, and not with a piece.
        let what = match finding.kind {
            FindingKind::FixingLeftOut => headed(&finding.what),
            _ => finding.what,
        };
        Some(Line {
            what: what.into(),
            how: how.join(" ").into(),
            right: finding.object.zip(word),
            is_right: is_right.map_or("It is right so".into(), SharedString::from),
            has_way,
            is_quiet: false,
        })
    }

    /// What is said when nothing else is, once that lasted.
    fn line_of_wait(&self) -> Option<Line> {
        let quiet = self.by_hand.met.quiet.as_ref();
        quiet.filter(|quiet| quiet.is_long).map(|_| Line {
            what: AWAITED.into(),
            how: "".into(),
            right: None,
            is_right: "".into(),
            has_way: false,
            is_quiet: true,
        })
    }

    /// The name of the script that a part of the model that is shown came from.
    fn script_of(&self, part: usize) -> String {
        let read = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        let path = read
            .filter(|_| part > 0)
            .map(|read| read.model.part_path(part));
        let tree = self.parts.tree();
        let row = path.and_then(|path| tree.piece(&path));
        match row.and_then(|row| tree.source_of(row)) {
            Some(source) => source.short.to_string(),
            None => self.script_name(),
        }
    }

    /// The looks of the model, with a colour on the pieces that meet something. The same ones while nothing
    /// changes, for the card to dress the model once.
    pub(in crate::window::view) fn met_looks(&mut self, looks: Arc<Looks>) -> Arc<Looks> {
        let mut colours: Vec<(String, Tint)> = Vec::new();
        for finding in self.met_now() {
            let Some(key) = finding
                .object
                .as_ref()
                .filter(|_| finding.meeting.is_some())
            else {
                continue;
            };
            let colour = match finding.kind {
                FindingKind::GoesThrough => THROUGH,
                _ => MEETS,
            };
            match colours.iter_mut().find(|(piece, _)| piece == key) {
                Some((_, own)) if colour == THROUGH => *own = colour,
                Some(_) => {}
                None => colours.push((key.clone(), colour)),
            }
        }
        if colours.is_empty() {
            self.by_hand.met.worn = None;
            return looks;
        }
        if let Some(worn) = &self.by_hand.met.worn
            && Arc::ptr_eq(&worn.from, &looks)
            && worn.colours == colours
        {
            return worn.made.clone();
        }
        let tree = self.parts.tree();
        let mut tinted = Vec::new();
        for (key, tint) in &colours {
            if let Some(row) = tree.piece(key) {
                tinted.extend(tree.pieces(row).map(|piece| (piece, *tint)));
            }
        }
        let made = Arc::new(looks.tinted(tinted));
        self.by_hand.met.worn = Some(Worn {
            from: looks,
            colours,
            made: made.clone(),
        });
        made
    }

    /// `See it`: the movement is played up to the moment that is said, and stays there. Once more, it is back
    /// at rest.
    fn see_met(&mut self, cx: &mut Context<Self>) {
        if self.leave_met(cx) {
            return;
        }
        let meeting = self.worst_met().and_then(|worst| worst.finding.meeting);
        let way = meeting.and_then(|it| it.on_the_way);
        let pieces = self.by_hand.there.clone();
        let found = self.found_there();
        let found = found.map(|found| (found.of.read, found.moves.clone()));
        let (Some(way), Some((read, moves)), Some(pieces)) = (way, found, pieces) else {
            return;
        };
        self.stop_playing(cx);
        self.stop_motion(cx);
        let at = moment(cx);
        self.by_hand.met.seen = Some(Seen {
            read,
            pieces,
            way,
            moves,
            since: at.now,
            is_calm: at.is_calm,
            last: None,
        });
        cx.notify();
    }

    /// The movement that was seen is back at rest. Whether there was one.
    pub(super) fn leave_met(&mut self, cx: &mut Context<Self>) -> bool {
        let was_seen = self.by_hand.met.seen.take().is_some();
        if was_seen {
            cx.notify();
        }
        was_seen
    }

    pub(super) fn is_met_played(&self, now: Instant) -> bool {
        let seen = self.by_hand.met.seen.as_ref();
        seen.is_some_and(|seen| seen.is_running(now))
    }

    /// Where the parts are at the moment that `See it` shows for this image, over the places of the hand. None
    /// when nothing is seen.
    pub(in crate::window::view) fn seen_met(&mut self) -> Option<Arc<Puts>> {
        let id = self.shown.as_ref()?.read_id();
        self.by_hand.met.seen.as_ref().filter(|it| it.read == id)?;
        let now = self.now;
        let by_hand = self.placed_now().unwrap_or_default();
        let seen = self.by_hand.met.seen.as_mut()?;
        let seconds = seen.seconds(now);
        if let Some((at, over, puts)) = &seen.last
            && *at == seconds
            && *over == *by_hand
        {
            return Some(puts.clone());
        }
        let model = &self.shown.as_ref()?.read.as_ref()?.model;
        let (way, all) = (&seen.way, seen.moves.all(&[]));
        let mut of_part = all.iter().filter(|moved| moved.part == way.of);
        let puts = of_part.find_map(|it| it.puts(model, &by_hand, &way.movement, seconds))?;
        let puts = Arc::new(puts);
        seen.last = Some((seconds, Puts::clone(&by_hand), puts.clone()));
        Some(puts)
    }

    /// `It is right so`: the word goes in the table of the piece, in one step of the history.
    fn mean_met(&mut self, cx: &mut Context<Self>) {
        // As the line that was read has it: a look may have ended since.
        let line = self.by_hand.met.line.as_ref();
        if let Some((key, word)) = line.and_then(|line| line.right.clone()) {
            self.write_gestures(&[(key, Gesture::Means(word))], None, false, cx);
        }
    }

    /// The line over the picture.
    pub(in crate::window::view) fn met_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.settle_swept(window, cx);
        let line = self.line_of_met().or_else(|| self.line_of_wait());
        let is_there = line.is_some();
        if is_there {
            self.by_hand.met.line = line;
        }
        let there = fade("met-there", is_there, HOVER, window, cx);
        let line = self.by_hand.met.line.clone().filter(|_| there > 0.0)?;
        let is_seen = self.by_hand.met.seen.is_some();
        let see = line.has_way.then(|| {
            let (name, what) = match is_seen {
                true => ("Back at rest", "Escape does it too"),
                false => ("See it", "Play the movement up to there"),
            };
            Button::secondary("met-see", name)
                .track_focus(&self.by_hand.stops[0])
                .tooltip(what)
                .disabled(!is_there)
                .on_click(cx.listener(|view, event: &ClickEvent, _, cx| {
                    // The second one of two that are fast would close it at once.
                    if event.click_count() < 2 {
                        view.see_met(cx);
                    }
                }))
        });
        let right = line.right.is_some().then(|| {
            Button::secondary("met-right", line.is_right.clone())
                .track_focus(&self.by_hand.stops[1])
                .tooltip("It is not said again. Ctrl Z takes it back")
                .disabled(!is_there)
                .on_click(cx.listener(|view, event: &ClickEvent, window, cx| {
                    // The second one of two that are fast would be for the next line, which nobody read.
                    if event.click_count() > 1 {
                        return;
                    }
                    view.mean_met(cx);
                    // The button goes away: the keys are for the picture again.
                    window.focus(&view.focus, cx);
                }))
        });
        let label = match line.how.is_empty() {
            true => line.what.clone(),
            false => SharedString::from(format!("{}. {}", line.what, line.how)),
        };
        let colors = palette(cx);
        let how = (!line.how.is_empty()).then(|| {
            div()
                .text_size(px(12.0))
                .text_color(colors.mute)
                .child(line.how.clone())
        });
        let words = div()
            .id("met-words")
            .flex_1()
            .min_w(px(LEAST))
            .flex()
            .flex_col()
            .child(line.what.clone())
            .children(how);
        let words = match line.is_quiet {
            true => words.text_color(colors.mute),
            false => words,
        };
        let mark = (!line.is_quiet).then(|| {
            let mark = icon(Icon::Warning).flex_none().size(px(13.0));
            mark.text_color(colors.wait)
        });
        let card = floating(cx)
            .id("met")
            .role(Role::Status)
            .aria_label(label)
            .items_center()
            .flex_wrap()
            .w(px(WIDTH))
            .max_w_full()
            .py(px(8.0))
            .pl(px(13.0))
            .pr(px(9.0))
            // What is done on it is not done on the picture.
            .occlude()
            // A message, as after a save, goes under what is asked here.
            .child(toast::uncovered("met-uncovered"))
            .children(mark)
            .child(words.test_support())
            .children(see)
            .children(right)
            .test_support();
        Some(
            div()
                .max_w_full()
                .opacity(there)
                .child(card)
                .into_any_element(),
        )
    }

    /// What is said of the pieces, in the order in which it was found.
    #[cfg(test)]
    pub fn met_by_hand(&self) -> Vec<String> {
        let all = self.met_now().into_iter();
        all.map(|finding| finding.what.clone()).collect()
    }

    /// Whether the pieces are being looked at.
    #[cfg(test)]
    pub fn is_looking_at_pieces(&self) -> bool {
        self.by_hand.met.looking.is_some()
    }

    /// Whether all that there is to look at was looked at, with all the movements.
    #[cfg(test)]
    pub fn is_met_known(&self) -> bool {
        let Some(of) = self.to_look_at() else {
            return false;
        };
        let is_empty = of.pieces.is_empty();
        let has_moves = is_empty || self.placed_moves(of.read).is_some();
        let is_known = has_moves && !self.is_awaiting_moves();
        is_known && self.found_there().is_some_and(|found| found.of == of)
    }

    /// How many times the pieces were put on the model to be looked at.
    #[cfg(test)]
    pub fn tries_to_look(&self) -> usize {
        self.by_hand.met.tries
    }

    /// Whether the movements of a model that is not shown any more are still kept, or awaited.
    #[cfg(test)]
    pub fn has_moves_of_before(&self) -> bool {
        let id = self.shown.as_ref().map(|shown| shown.read_id());
        let placed = self.by_hand.met.placed.as_ref();
        placed.is_some_and(|(of, _)| Some(*of) != id)
    }

    /// Whether the movements of what the model that is shown places were asked for.
    #[cfg(test)]
    pub fn has_asked_for_moves(&self) -> bool {
        let id = self.shown.as_ref().map(|shown| shown.read_id());
        let placed = self.by_hand.met.placed.as_ref();
        placed.is_some_and(|(of, _)| Some(*of) == id)
    }
}

#[cfg(test)]
mod tests {
    use kassets_core::by_hand;
    use kassets_core::meets::Meeting;

    use super::*;

    fn piece(key: String, at: f64) -> Piece {
        Piece {
            line: 0,
            key,
            does: Does::Moves(by_hand::Moved {
                at: Some([at, 0.0, 0.0]),
                ..by_hand::Moved::default()
            }),
            meant: Arc::default(),
        }
    }

    fn through(key: &str, word: &str) -> Finding {
        let finding = Finding::new(FindingKind::GoesThrough, "", key);
        Finding {
            meeting: Some(Box::new(Meeting {
                word: word.to_owned(),
                on_the_way: None,
            })),
            ..finding.about(Some(key.to_owned()), None)
        }
    }

    #[test]
    fn what_was_said_of_a_piece_goes_with_it_and_with_what_it_met() {
        let pieces = |gate: f64, lamp: f64| {
            let all = [
                ("yard/crate", 0.0),
                ("yard/gate", gate),
                ("yard/lamp", lamp),
            ];
            all.map(|(key, at)| piece(key.to_owned(), at))
        };
        let findings = [
            through("yard/crate", "yard/gate/leaf"),
            through("yard/crate", "yard/gate_2"),
            through("yard/lamp", "yard/slab"),
        ];
        let words = |now: &[Piece]| {
            let still = still_true(&findings, &pieces(0.0, 0.0), now).into_iter();
            let words = still.map(|it| it.meeting.as_ref().unwrap().word.clone());
            words.collect::<Vec<_>>()
        };
        assert_eq!(words(&pieces(0.0, 0.0)).len(), 3);
        assert_eq!(words(&pieces(1.0, 0.0)), ["yard/gate_2", "yard/slab"]);
        assert_eq!(words(&pieces(0.0, 1.0)), ["yard/gate/leaf", "yard/gate_2"]);
        // What is right now is not said either.
        let mut now = pieces(0.0, 0.0);
        now[0].meant = ["yard/gate_2".to_owned()].into();
        assert_eq!(words(&now), ["yard/gate/leaf", "yard/slab"]);
    }

    #[test]
    fn many_pieces_that_move_are_compared_in_time() {
        let all = |at: f64| {
            let pieces = (0..20_000).map(|rank| piece(format!("yard/crate_{rank}"), at));
            pieces.collect::<Vec<_>>()
        };
        let (then, now) = (all(0.0), all(1.0));
        let findings = then.iter().map(|it| through(&it.key, "yard/slab"));
        let findings: Vec<Finding> = findings.collect();
        let start = Instant::now();
        assert!(still_true(&findings, &then, &now).is_empty());
        assert_eq!(still_true(&findings, &then, &then).len(), findings.len());
        let took = start.elapsed();
        assert!(took < Duration::from_secs(2), "{took:?}");
    }
}
