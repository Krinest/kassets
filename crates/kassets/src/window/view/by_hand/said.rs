//! What the pieces that a hand placed meet, said over the picture once the hand let go: one line, the worst
//! first, and a colour on each piece. It is what `ka validate` says, by the same function of the core, with
//! the pieces where the hand has them. It is looked for away from the window, and a hand that takes a piece
//! again stops it.
//!
//! The movements of the models that are placed are noted from their scripts alone, once for a reading. Until
//! they are known, what is known already is said.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use gpui_design_system::motion::HOVER;
use gpui_design_system::{Button, Icon, fade, icon, palette, space};
use gpui_kit::{
    AnyElement, AppContext, Context, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Role, SharedString, StatefulInteractiveElement, Styled, Task, TestSupportExt, Window, div, px,
};
use kassets_core::by_hand::standing::{Placer, Puts};
use kassets_core::by_hand::writing::Gesture;
use kassets_core::by_hand::{Does, Piece};
use kassets_core::changes::{Looks, Tint};
use kassets_core::engine::{Moves, Moving};
use kassets_core::facts::Facts;
use kassets_core::meets::{Looked, Moved, OnTheWay, Put};
use kassets_core::motions::Noted;
use kassets_core::{Finding, FindingKind};
use kassets_render::{Loaded, Noting, Scripts};
use kassets_script::Stop;

use super::super::{ModelView, moment};
use super::{does, name_of};
use crate::script::Script;
use crate::tries::{LONGEST, OfPlacedModels};
use crate::window::said::floating;

/// How long nothing changes before the pieces are looked at: a key that is held down goes on.
const REST: Duration = Duration::from_millis(100);

/// The most that the line takes of the width.
const WIDTH: f32 = 560.0;
/// How far down the line goes for another one that is there already.
const UNDER: f32 = 44.0;

/// Of a piece that goes through another one, and of one that meets something else. Not colours of the theme:
/// the background of the picture never changes.
const THROUGH: Tint = Tint([217, 51, 38]);
const MEETS: Tint = Tint([242, 158, 26]);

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
    found: Option<Found>,
    /// The movements of the models that are placed, by the number of the reading.
    placed: Option<(u64, PlacedMoves)>,
    seen: Option<Seen>,
    worn: Option<Worn>,
    /// What the line says, still read while it goes away.
    line: Option<Line>,
}

impl Met {
    /// Nothing is judged any more.
    fn leave(&mut self) {
        *self = Self {
            line: self.line.take(),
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
#[derive(Clone, PartialEq)]
struct Of {
    read: u64,
    pieces: Arc<[Piece]>,
    /// How many of the movements were known. They only come.
    known: usize,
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

struct Found {
    of: Of,
    findings: Vec<Finding>,
    moves: Arc<OfMoves>,
}

/// All that moves in a model, as far as it is known.
struct OfMoves {
    own: Option<Moves>,
    has_unknown: bool,
    placed: Arc<OfPlacedModels>,
}

impl OfMoves {
    fn all(&self) -> Vec<Moved<'_>> {
        self.placed.moved(self.own.as_ref(), self.has_unknown)
    }
}

enum PlacedMoves {
    Asked,
    Coming(Coming),
    /// None when the scripts could not be asked.
    Known(Option<Arc<OfPlacedModels>>),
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
    /// It is of a movement, that can be seen.
    has_way: bool,
}

/// The worst first.
fn rank(kind: FindingKind) -> u8 {
    match kind {
        FindingKind::GoesThrough => 0,
        FindingKind::InTheWay => 1,
        FindingKind::TouchesNothing => 2,
        _ => 3,
    }
}

/// Whether a path is that of a piece, or of something in it.
fn is_in(path: &str, key: &str) -> bool {
    let rest = path.strip_prefix(key);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn meant<'a>(pieces: &'a [Piece], key: &str) -> &'a [String] {
    let piece = pieces.iter().find(|it| it.key == key);
    piece.map_or(&[], |it| &*it.meant)
}

/// What `ka validate` says of these pieces, in the text of this name. None once it is not wanted any more.
fn judged(
    looked: &mut Looked,
    (placer, facts): (&Placer, &Facts),
    (pieces, file): (&[Piece], &str),
    moves: &OfMoves,
    wanted: &Arc<AtomicBool>,
) -> Option<Vec<Finding>> {
    // The script is to run again for them: what it gives is looked at then.
    let Ok(puts) = placer.put(pieces) else {
        return Some(Vec::new());
    };
    let is_there = |piece: &&Piece| {
        let part = placer.at(&piece.key, pieces).map(|it| it.0);
        let before = part.and_then(|part| placer.before(part));
        match &piece.does {
            Does::TakesAway => false,
            Does::Moves(_) => before.is_some_and(|it| !it.is_added),
            Does::Adds(_) => before.is_some_and(|it| it.is_added),
        }
    };
    let put = pieces.iter().filter(is_there).map(|piece| Put {
        key: &piece.key,
        place: format!("{file}:{}", piece.line),
        meant: &piece.meant,
    });
    let put: Vec<Put> = put.collect();
    if put.is_empty() {
        return Some(Vec::new());
    }
    let mut found = moves.placed.found.clone();
    found.extend(looked.look(&puts, (facts, &put[..]), &moves.all(), wanted)?);
    Some(found)
}

impl ModelView {
    /// Before each image: the pieces are looked at when they are not those of the last look. Never while a
    /// hand holds one, nor out of the mode.
    pub(super) fn settle_met(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.by_hand.is_on {
            self.by_hand.met.leave();
            return;
        }
        if self.is_piece_held() {
            self.by_hand.met.looking = None;
            self.by_hand.met.seen = None;
            return;
        }
        self.ask_for_moves(cx);
        let Some(of) = self.to_look_at() else { return };
        let is_moved = self.moved_by().is_some() || self.is_setting_moved();
        let met = &mut self.by_hand.met;
        let is_known = met.found.as_ref().is_some_and(|found| found.of == of);
        if !is_known || is_moved {
            met.seen = None;
        }
        if is_known {
            met.looking = None;
        } else if met.looking.as_ref().is_none_or(|looking| looking.of != of) {
            self.look_at_pieces(of, cx);
        }
        if self.is_met_played(moment(cx).now) {
            // The last image has the exact light.
            window.request_animation_frame();
        }
    }

    /// What there is to look at now. None while the places are not known.
    fn to_look_at(&self) -> Option<Of> {
        let shown = self.shown.as_ref()?;
        let (id, read) = (shown.read_id(), shown.read.as_ref()?);
        let own = read.script.motions.iter();
        let own = own.filter(|it| matches!(read.noting(&it.name), Some(Noting::Noted(_))));
        let placed = self.placed_moves(id).is_some();
        Some(Of {
            read: id,
            pieces: self.by_hand.there.clone()?,
            known: own.count() + usize::from(placed),
        })
    }

    /// The movements of the models that are placed, once they are known.
    fn placed_moves(&self, read: u64) -> Option<&Arc<OfPlacedModels>> {
        match self.by_hand.met.placed.as_ref()? {
            (of, PlacedMoves::Known(known)) if *of == read => known.as_ref(),
            _ => None,
        }
    }

    fn look_at_pieces(&mut self, of: Of, cx: &mut Context<Self>) {
        // The one before stops first.
        self.by_hand.met.looking = None;
        let Some(placer) = self.placer() else { return };
        let read = self.shown.as_ref().and_then(|shown| shown.read.clone());
        let Some(read) = read else { return };
        let moves = Arc::new(self.moves_of(of.read, &read));
        let file = self.places_file().map(|file| name_of(&file));
        let known = self.by_hand.met.looked.as_ref();
        let known = known.filter(|(id, _)| *id == of.read);
        let looked = known.map_or_else(Kept::default, |(_, looked)| looked.clone());
        self.by_hand.met.looked = Some((of.read, looked.clone()));

        let wanted = Arc::new(AtomicBool::new(true));
        let (still_wanted, executor) = (wanted.clone(), cx.background_executor().clone());
        let (pieces, moving) = (of.pieces.clone(), moves.clone());
        let look = cx.background_spawn(async move {
            executor.timer(REST).await;
            // One that was stopped may still be on its way out.
            let mut looked = looked.lock().unwrap_or_else(PoisonError::into_inner);
            let looked = looked.get_or_insert_with(|| Looked::new(&read.model));
            let file = file.unwrap_or_default();
            let of_text = (&*pieces, &*file);
            judged(
                looked,
                (&*placer, &*read.facts),
                of_text,
                &moving,
                &still_wanted,
            )
        });
        let task = cx.spawn(async move |view, cx| {
            // None once it is not wanted any more.
            let Some(findings) = look.await else { return };
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                let met = &mut view.by_hand.met;
                if let Some(looking) = met.looking.take() {
                    met.found = Some(Found {
                        of: looking.of.clone(),
                        findings,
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

    /// Those of the model that is shown, which its last run noted, and those of what it places.
    fn moves_of(&self, id: u64, read: &Loaded) -> OfMoves {
        let motions = &read.script.motions;
        let noted = motions.iter().filter_map(|motion| {
            let Some(Noting::Noted(noted)) = read.noting(&motion.name) else {
                return None;
            };
            Some(Moving {
                name: motion.name.clone(),
                seconds: motion.seconds,
                noted: Noted::clone(&noted),
            })
        });
        let movements: Vec<Moving> = noted.collect();
        let placed = self.placed_moves(id).cloned();
        OfMoves {
            has_unknown: movements.len() < motions.len() || placed.is_none(),
            own: (!movements.is_empty()).then(|| Moves {
                rest: read.model.parts.clone(),
                movements,
            }),
            placed: placed.unwrap_or_default(),
        }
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
            false => PlacedMoves::Known(Some(Arc::default())),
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
            let trusted = scripts.ask(&folder).ok()?;
            let script = trusted.script(&path).ok()?;
            let script = script.with(read.script.with.typed.clone());
            let script = Script::of(script, &path).beside(scripts, asked);
            let of = (&*read.model, &*read.script.made_of);
            Some(Arc::new(OfPlacedModels::of(&script, of, LONGEST)))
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
        self.by_hand.met.placed = Some((id, PlacedMoves::Coming(coming)));
    }

    /// What is still true of what was found: nothing is said of a piece that changed since, nor of what it
    /// met, until it is looked at again.
    fn met_now(&self) -> Vec<&Finding> {
        let Some(found) = self
            .by_hand
            .met
            .found
            .as_ref()
            .filter(|_| self.is_placing())
        else {
            return Vec::new();
        };
        let held = self.by_hand.held.as_ref().filter(|held| held.is_far);
        let Some(now) = held
            .map(|held| &held.pieces)
            .or(self.by_hand.there.as_ref())
        else {
            return Vec::new();
        };
        let then = &found.of.pieces;
        let is_same = Arc::ptr_eq(now, then);
        let keys = now.iter().chain(then.iter()).map(|piece| &*piece.key);
        let changed = keys.filter(|key| !is_same && does(now, key) != does(then, key));
        let changed: Vec<&str> = changed.collect();
        let is_true = |finding: &&Finding| {
            let key = finding.object.as_deref().unwrap_or_default();
            let is_right = match &finding.meeting {
                Some(meeting) => meant(now, key).contains(&meeting.word),
                None => meant(now, key) != meant(then, key),
            };
            let has_moved = changed.iter().any(|changed| {
                let mut words = finding.meeting.iter().map(|it| it.word.as_str());
                is_in(key, changed) || words.any(|word| is_in(word, changed))
            });
            !is_right && !has_moved
        };
        found.findings.iter().filter(is_true).collect()
    }

    /// The finding that the line is about: the worst one, and of two as bad that of the piece that is chosen.
    /// With how many there are.
    fn worst_met(&mut self) -> Option<(Finding, usize)> {
        self.by_hand.met.found.as_ref()?;
        let chosen = self.chosen_piece().map(|(_, key)| key);
        let all = self.met_now();
        let order = |it: &&&Finding| (rank(it.kind), it.object.is_none() || it.object != chosen);
        let worst = all.iter().min_by_key(order)?;
        Some(((*worst).clone(), all.len()))
    }

    fn line_of_met(&mut self) -> Option<Line> {
        let (finding, count) = self.worst_met()?;
        let way = finding
            .meeting
            .as_ref()
            .and_then(|it| it.on_the_way.as_ref());
        let mut how = match (finding.kind, way) {
            (FindingKind::GoesThrough, _) => "It stays where it was put.".to_owned(),
            (FindingKind::TouchesNothing, _) => {
                "Drag it, and it rests on what is under it.".to_owned()
            }
            (_, Some(way)) => {
                let script = self.script_of(way.of);
                format!("The movement is one that {script} declares.")
            }
            _ => String::new(),
        };
        if count > 1 {
            let space = if how.is_empty() { "" } else { " " };
            how.push_str(&format!("{space}{} more to know.", count - 1));
        }
        let has_way = way.is_some();
        let word = finding.meeting.map(|meeting| meeting.word);
        Some(Line {
            what: finding.what.into(),
            how: how.into(),
            right: finding.object.zip(word),
            has_way,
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
        let finding = self.worst_met().map(|(finding, _)| finding);
        let meeting = finding.and_then(|it| it.meeting);
        let way = meeting.and_then(|it| it.on_the_way);
        let moves = self.by_hand.met.found.as_ref().map(|it| it.moves.clone());
        let (Some(way), Some(moves)) = (way, moves) else {
            return;
        };
        self.stop_playing(cx);
        self.stop_motion(cx);
        let at = moment(cx);
        self.by_hand.met.seen = Some(Seen {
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
        self.by_hand.met.seen.as_ref()?;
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
        let (way, all) = (&seen.way, seen.moves.all());
        let mut of_part = all.iter().filter(|moved| moved.part == way.of);
        let puts = of_part.find_map(|it| it.puts(model, &by_hand, &way.movement, seconds))?;
        let puts = Arc::new(puts);
        seen.last = Some((seconds, Puts::clone(&by_hand), puts.clone()));
        Some(puts)
    }

    /// `It is right so`: the word goes in the table of the piece, in one step of the history.
    fn mean_met(&mut self, cx: &mut Context<Self>) {
        if let Some((key, word)) = self.line_of_met().and_then(|line| line.right) {
            self.write_gestures(&[(key, Gesture::Means(word))], None, false, cx);
        }
    }

    /// The line over the picture.
    pub(in crate::window::view) fn met_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let line = self.line_of_met();
        let is_there = line.is_some();
        if is_there {
            self.by_hand.met.line = line;
        }
        let there = fade("met-there", is_there, HOVER, window, cx);
        let line = self.by_hand.met.line.clone().filter(|_| there > 0.0)?;
        let is_seen = self.by_hand.met.seen.is_some();
        let see = line.has_way.then(|| {
            let what = match is_seen {
                true => "Back at rest (Escape)",
                false => "Play the movement up to there",
            };
            Button::secondary("met-see", "See it")
                .tooltip(what)
                .disabled(!is_there)
                .on_click(cx.listener(|view, _, _, cx| view.see_met(cx)))
        });
        let right = line.right.is_some().then(|| {
            Button::secondary("met-right", "It is right so")
                .tooltip("It is not said again. Ctrl Z takes it back")
                .disabled(!is_there)
                .on_click(cx.listener(|view, _, window, cx| {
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
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(line.what.clone())
            .children(how);
        let mark = icon(Icon::Warning).flex_none().size(px(13.0));
        let card = floating(cx)
            .id("met")
            .role(Role::Status)
            .aria_label(label)
            .items_center()
            .w(px(WIDTH))
            .max_w_full()
            .py(px(8.0))
            .pl(px(13.0))
            .pr(px(9.0))
            // What is done on it is not done on the picture.
            .occlude()
            .child(mark.text_color(colors.wait))
            .child(words)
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

    /// Where the line is when no other message is there: in the middle of the top, under what is said there
    /// already.
    pub(in crate::window::view) fn over_middle(
        &self,
        card: AnyElement,
    ) -> impl IntoElement + use<> {
        let is_under = self.lonely.is_on() || self.by_hand.told.is_over();
        let down = if is_under { UNDER } else { 0.0 };
        div()
            .absolute()
            .top(space::MD + px(down))
            .left(space::MD)
            .right(space::MD)
            .flex()
            .justify_center()
            .child(card)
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
}
