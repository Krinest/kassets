//! What a hand does in the mode `Place`: it drags a piece, turns it by its ring, pushes it with the keys,
//! takes it away or gives it back to its script. What stands on a piece that is moved goes with it, and so do
//! the others that are chosen with it. One that is dragged lines up with what is near. What the hand says is
//! written once it lets go.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_design_system::{Toast, toast};
use gpui_kit::{
    Context, KeyDownEvent, Keystroke, MouseButton, MouseMoveEvent, Pixels, Point, SharedString,
    Window,
};
use kassets_core::by_hand::carrying::{Load, Taken, around, over_nothing};
use kassets_core::by_hand::lining::{Line, Near};
use kassets_core::by_hand::sliding::{Slide, Trees, Under, Worlds};
use kassets_core::by_hand::standing::{Placer, Puts};
use kassets_core::by_hand::writing::{Gesture, to_millimetre, written_all};
use kassets_core::by_hand::{ByHand, Does, MOST_BYTES, Piece, Wrong, read};
use kassets_core::changes::{Given, PieceTried};
use kassets_core::glam::Vec3;
use kassets_core::solids::grouped;
use kassets_core::typed::shown as as_shown;
use kassets_script::Fixed;

use super::super::{ModelView, moment};
use super::beside::{Along, bounds_of};
use super::{Asked, Stood, does, name_of, stood, turn_said, with_piece};
use crate::window::choice::How;
use crate::window::controls::STILL;
use crate::window::parts::last_step;
use crate::window::said::sentence;

/// How far an arrow pushes a piece, in metres, and with Alt.
const PUSH: f32 = 0.1;
const NUDGE: f32 = 0.01;
/// The degrees that the ring goes by, and those of its key.
const RING: f64 = 5.0;
const TURN: f64 = 15.0;

/// How far from the others a piece that comes is first taken, in metres.
const AWAY: f32 = 1.0;

/// What the text of the places keeps for a piece of the script.
pub(in crate::window::view) struct KeptOn {
    /// What its model takes of it.
    pub with: PieceTried,
    /// The settings that its model does not have any more, as the text says them, in its order.
    pub lost: Vec<(String, Given)>,
    /// The name of the text.
    pub places: String,
}

/// A text of places that places nothing, as `ka place` leaves it.
const SAYS_NOTHING: &str = "version = 1\n";

/// While the shapes of the model are looked at, or the places are read.
pub(super) const COMING: &str = "The pieces are being made ready.";

/// What is said when what goes with a piece, or with several, was not all looked at. For one, in the words of
/// `ka place`.
fn too_much(load: Option<&Load>, is_many: bool) -> Option<String> {
    let what = match is_many {
        true => "them: only what is chosen is moved",
        false => "it: nothing else is moved",
    };
    let is_cut = load.is_some_and(Load::is_cut);
    is_cut.then(|| format!("there is too much to look at to know what stands on {what}"))
}

/// A piece under the hand.
pub struct Held {
    key: String,
    /// Where it was taken, in the window. It is only chosen until the pointer is far enough.
    from: Point<Pixels>,
    /// Where the pointer was last, and the line of sight that it was brought by: under a camera that moves,
    /// the same pointer is on another one.
    at: Point<Pixels>,
    line: Option<(Vec3, Vec3)>,
    pub(super) is_far: bool,
    /// It is one more, which follows the pointer without a button until a click puts it down.
    pub(super) is_new: bool,
    /// The number of the reading that it was taken in.
    pub(super) read: u64,
    /// It lines up with nothing.
    is_free: bool,
    by: By,
    /// What goes with it. None when nothing does.
    load: Option<Load>,
    /// What stays. None when all goes.
    left: Option<Left>,
    /// It was taken with Ctrl: let go where it was taken, it is chosen with the others.
    is_alone: bool,
    /// It is one of several that are chosen.
    is_of_several: bool,
    /// How many of them move, with it.
    count: usize,
    /// What it is lined up with, as long as it is dragged.
    pub(super) lines: [Option<Line>; 2],
    /// All the pieces before it was taken, and with it where it is now.
    before: Arc<[Piece]>,
    pub(super) pieces: Arc<[Piece]>,
    start: Stood,
    pub(super) now: Stood,
    /// The text of the places when it was taken. None for one more, and when it was not read.
    text: Option<Arc<str>>,
}

/// What it is held by.
enum By {
    Itself(Box<Sliding>),
    /// Its ring, whose middle is there. In a mirror, it turns the other way.
    Ring {
        middle: Vec3,
        is_mirrored: bool,
    },
}

struct Sliding {
    slide: Slide,
    /// What is around it, which does not move meanwhile.
    near: Option<Near>,
}

impl Held {
    /// The pointer is on this line of sight. The piece lines up with what is not farther than `within`, in
    /// metres, and with nothing when that is None.
    fn follow(&mut self, line: (Vec3, Vec3), within: Option<f64>) {
        match &mut self.by {
            By::Itself(sliding) => {
                let at = sliding.slide.follow(line);
                let near = sliding.near.as_ref().zip(within);
                let lined = near.map(|(near, within)| (near, near.line_up(at, within)));
                // A piece against a side is not pulled into it by a line.
                let lined = lined.filter(|(_, it)| {
                    it.lines.iter().any(Option::is_some) && !sliding.slide.goes_into(it.at)
                });
                (self.now.0, self.lines) = match lined {
                    // What is under it there may be higher, or lower.
                    Some((near, lined)) => {
                        let rest = sliding.slide.settle(lined.at);
                        let lined = near.rested(lined, rest);
                        (lined.at, lined.lines)
                    }
                    None => (at, [None, None]),
                };
            }
            By::Ring {
                middle,
                is_mirrored,
            } => {
                let Some(turn) = turn_at(line, *middle) else {
                    return;
                };
                let turn = (turn / RING).round() * RING;
                self.now.1 = around(if *is_mirrored { -turn } else { turn });
                if let Some(load) = &self.load {
                    self.now.0 = load.turned(self.now.1);
                }
            }
        }
        self.show();
    }

    /// Puts it there, on what is under it, whatever it was lined up with.
    pub(super) fn put(&mut self, at: [f64; 3]) {
        if let By::Itself(sliding) = &self.by {
            (self.now.0, self.lines) = (sliding.slide.settle(at), [None, None]);
            self.show();
        }
    }

    /// All the pieces follow where it is now.
    fn show(&mut self) {
        let pieces = with_piece(self.before.to_vec(), &self.key, self.now);
        self.pieces = match &self.load {
            Some(load) => load.pieces(self.now.0, self.now.1, &pieces).into(),
            None => pieces.into(),
        };
    }
}

/// Where a gesture that is written at once starts: what a key does as long as it is held, or a number that is
/// stepped through, is counted from there. So is each turn of a row of them: each place is rounded.
pub struct Going {
    /// The number of the reading that it started in.
    read: u64,
    is_turn: bool,
    key: String,
    /// The others that are chosen, and whether what stands on them all stays.
    others: Vec<String>,
    is_alone: bool,
    start: Stood,
    pieces: Arc<[Piece]>,
    /// None for a piece that goes alone.
    load: Option<Load>,
    /// What stays. None when all goes.
    left: Option<Left>,
    /// The text of the places then, and the one that the gesture led to.
    from: Arc<str>,
    to: Arc<str>,
}

/// What the text is to say once a piece goes from `start` to `now`: of itself, then of what goes with it.
/// `pieces` are those of the start, and `by_script` where the script itself puts a piece, by its key: the
/// `was` of each one, as `ka place` writes it.
fn gestures(
    placer: &Placer,
    (part, key): (usize, &str),
    (start, now): (Stood, Stood),
    pieces: &[Piece],
    load: Option<&Load>,
    by_script: &dyn Fn(&str) -> Option<[f64; 3]>,
) -> Vec<(String, Gesture)> {
    let given = placer.before(part).filter(|before| !before.is_added);
    let given = given.map(|before| to_millimetre(before.place.at()));
    let there = to_millimetre(now.0);
    let at = (there != to_millimetre(start.0)).then_some(there);
    let turn = (now.1 != start.1).then_some(now.1);
    if at.is_none() && turn.is_none() {
        return Vec::new();
    }
    // Back where its script puts it, and as turned, nothing is said of the place of a piece any more.
    let own = match given == Some(there) && now.1 == 0.0 {
        true => Gesture::Returns {
            was: by_script(key),
        },
        false => Gesture::Moves {
            at,
            turn,
            was: by_script(key),
        },
    };
    let others = load.map(|load| load.follow(now.0, now.1));
    let others = others.into_iter().flatten().map(|(key, gesture)| {
        let before = turn_said(does(pieces, &key));
        let gesture = match gesture {
            Gesture::Moves { at, turn, was }
                if at.is_some() && at == was && turn.unwrap_or(before) == 0.0 =>
            {
                Gesture::Returns {
                    was: by_script(&key),
                }
            }
            Gesture::Moves { at, turn, was } => Gesture::Moves {
                at,
                turn,
                was: was.and(by_script(&key)),
            },
            other => other,
        };
        (key, gesture)
    });
    [(key.to_owned(), own)].into_iter().chain(others).collect()
}

/// Why a table that these gestures wrote is left out as it is read, in the words of the reader. None when all are
/// taken. `from` is the text of before.
fn not_taken(said: &ByHand, gestures: &[(String, Gesture)], from: &str) -> Option<String> {
    let there: HashSet<&str> = said.pieces.iter().map(|it| &*it.key).collect();
    // One that says nothing any more may have no table.
    let has_table = |it: &Gesture| {
        matches!(
            it,
            Gesture::Moves { .. }
                | Gesture::Adds { .. }
                | Gesture::TakesAway { .. }
                | Gesture::Keeps { .. }
        )
    };
    let mut gestures = gestures.iter();
    let (key, _) = gestures.find(|(key, it)| has_table(it) && !there.contains(&**key))?;
    let before = read(&as_shown(from)).unwrap_or_default().wrong;
    let is_new = |it: &&Wrong| it.is_left_out && before.iter().all(|other| other.what != it.what);
    let why = said.wrong.iter().find(is_new).map(|it| it.what.clone());
    let or_else = || {
        format!(
            "the table of {} is not taken: ka validate says why",
            last_step(key)
        )
    };
    Some(why.unwrap_or_else(or_else))
}

/// What stands on a piece that goes without it, or on several.
struct Left {
    keys: Vec<String>,
    /// Whether there was too much to look at to know it.
    is_cut: bool,
    is_many: bool,
}

impl Left {
    fn of(load: &Load, is_many: bool) -> Self {
        Self {
            keys: load.keys().map(str::to_owned).collect(),
            is_cut: load.is_cut(),
            is_many,
        }
    }
}

/// What stood on a piece that went without it, or on several, and hangs now, in the words of `ka place`. None when
/// there was too much to look at.
fn left_over(hanging: Option<&[String]>, is_many: bool) -> Option<String> {
    let it = if is_many { "them" } else { "it" };
    let Some(hanging) = hanging else {
        return Some(format!(
            "there is too much to look at to know what stood on {it}, and may now hang over nothing"
        ));
    };
    let names: Vec<SharedString> = hanging.iter().map(|key| last_step(key)).collect();
    Some(match &names[..] {
        [] => return None,
        [one] => format!("{one} stood on {it}, and now hangs over nothing"),
        [one, other] => format!("{one} and {other} stood on {it}, and now hang over nothing"),
        [one, others @ ..] => format!(
            "{one} and {} others stood on {it}, and now hang over nothing",
            grouped(others.len() as u64)
        ),
    })
}

/// The turn around the vertical, in degrees, that has its handle where a line meets the ring.
fn turn_at((eye, way): (Vec3, Vec3), middle: Vec3) -> Option<f64> {
    let far = (middle.y - eye.y) / way.y;
    if !(far.is_finite() && far > 0.0) {
        return None;
    }
    let away = eye + way * far - middle;
    Some(f64::from(away.x.atan2(away.z)).to_degrees())
}

impl ModelView {
    /// A press of the left button in the mode. Whether it is for a piece: beside them, it is for the camera.
    /// One of several that are chosen takes them all, and any other one is chosen alone. With Ctrl, a drag leaves
    /// what stands on them, and a click chooses the piece with the others. With Alt, one that is put down there
    /// lines up with nothing.
    pub(in crate::window::view) fn press_piece(
        &mut self,
        at: Point<Pixels>,
        (is_alone, is_free): (bool, bool),
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.is_placing() {
            return false;
        }
        // The button of the one that is still held went up unheard.
        self.let_piece_go(cx);
        if self.by_hand.new.is_some() {
            return !is_alone && self.press_new(Some((at, is_free)), cx);
        }
        self.by_hand.told.hush();
        let (Some(line), Some(placer)) = (self.line_under(at), self.placer()) else {
            return false;
        };
        let is_ring = self.by_hand.grip.is_at(at);
        let Some(trees) = self.trees() else {
            // Nobody knows yet whether it is on a piece: with Ctrl, it is for the light meanwhile.
            if !is_alone {
                self.say_by_hand(COMING, Some(at), cx);
            }
            return !is_alone;
        };
        let piece = if is_ring {
            self.chosen_piece()
        } else {
            let Some(part) = self.part_under(&trees, line) else {
                return false;
            };
            let piece = self.piece_around(&placer, part);
            if piece.is_none() && !is_alone {
                // A yard may fill the picture: the camera turns all the same.
                let why = self.why_fixed(&placer, part);
                self.say_by_hand(why, Some(at), cx);
            }
            piece
        };
        let Some((part, key)) = piece else {
            return false;
        };
        if self.is_stale() {
            if is_alone {
                return false;
            }
            let why = self.why_stale();
            self.say_by_hand(why, Some(at), cx);
            return true;
        }
        let now = moment(cx).now;
        self.pose.stop(now);
        self.stop_playing(cx);
        self.stop_motion(cx);
        let chosen = self.chosen_to_place().filter(|chosen| chosen.has(&key));
        let chosen = chosen.filter(|_| self.parts.chosen().len() > 1);
        let is_of_several = chosen.is_some();
        // The panel would slide the picture from under the pointer as it comes: it waits for the hand.
        if self.has_panel() && !is_alone && !is_of_several {
            self.choose_piece(&key, cx);
        }
        let others = chosen.map(|chosen| chosen.beside(&key)).unwrap_or_default();
        let (on, how) = ((at, line), (is_ring, is_alone));
        let Some(mut held) = self.taken_piece((&trees, &placer), (part, key), &others, on, how)
        else {
            // Its places wait for the script.
            let why = self.why_waits();
            self.say_by_hand(why, Some(at), cx);
            return true;
        };
        held.is_of_several = is_of_several;
        let too_much = too_much(held.load.as_ref(), held.count > 1);
        let stays = if is_of_several {
            self.why_stays()
        } else {
            None
        };
        self.say_these([too_much, stays], Some(at), cx);
        self.by_hand.glide = None;
        self.by_hand.held = Some(held);
        true
    }

    fn taken_piece(
        &self,
        (trees, placer): (&Arc<Trees>, &Placer),
        (part, key): (usize, String),
        others: &[String],
        (from, line): (Point<Pixels>, (Vec3, Vec3)),
        (is_ring, is_alone): (bool, bool),
    ) -> Option<Held> {
        let before = self.by_hand.there.clone()?;
        let start = stood(placer, &before, &key)?;
        let worlds = self.worlds_with(trees, placer, &before)?;
        let said = (&before[..], &worlds);
        let taken = Taken { key: &key, others };
        let mut left = None;
        let mut goes = |load: Load| {
            if !is_alone {
                return Some(load);
            }
            left = Some(Left::of(&load, !others.is_empty()));
            load.alone()
        };
        let (by, load) = if is_ring {
            let back = placer.way_back(part)?;
            let ring = By::Ring {
                middle: self.by_hand.grip.middle()?,
                is_mirrored: back.determinant() < 0.0,
            };
            (ring, goes(Load::new(trees, placer, said, taken)?))
        } else {
            let (load, near) = Near::with_load(trees, placer, said, taken)?;
            let load = goes(load);
            let slide = Slide::new(trees.clone(), placer, said, &key, line, load.as_ref())?;
            let near = near.map(|near| near.sunk(slide.depth()));
            (By::Itself(Box::new(Sliding { slide, near })), load)
        };
        Some(Held {
            key,
            from,
            at: from,
            line: None,
            is_far: false,
            is_new: false,
            read: self.shown.as_ref()?.read_id(),
            is_free: false,
            by,
            load,
            left,
            is_alone,
            is_of_several: false,
            count: others.len() + 1,
            lines: [None, None],
            pieces: before.clone(),
            before,
            start,
            now: start,
            text: self
                .places_file()
                .and_then(|file| self.text_of(&file).cloned()),
        })
    }

    /// One more piece, as its script just made it, among `before`: it is taken by the middle of its foot, for
    /// that to be under the pointer. None when it is not there, or shows nothing.
    pub(super) fn taken_new(
        &self,
        (trees, placer): (&Arc<Trees>, &Placer),
        key: &str,
        before: Arc<[Piece]>,
    ) -> Option<Held> {
        let (part, at) = placer.at(key, &before)?;
        let shown = self.shown.as_ref()?;
        let own = bounds_of(&shown.read.as_ref()?.model, &Puts::default(), &[part])?;
        let all = (*shown.ready).as_ref().bounds?;
        // It is taken on the ground, away from all the others, where nothing is under it nor on it.
        let away = Vec3::new(all.max.x - own.min.x + AWAY, all.min.y - own.min.y, 0.0);
        let way = placer.way_back(part)? * away.as_dvec3();
        let far = [at[0] + way.x, at[1] + way.y, at[2] + way.z];
        let aside = with_piece(before.to_vec(), key, (far, 0.0));
        let worlds = self.worlds_with(trees, placer, &aside)?;
        let said = (&aside[..], &worlds);
        let foot = ((own.min + own.max) / 2.0).with_y(own.min.y) + away;
        let mut slide = Slide::new(trees.clone(), placer, said, key, (foot, Vec3::NEG_Y), None)?;
        let (_, near) = Near::with_load(trees, placer, said, key)?;
        // Then it comes back among them: a pointer that is low only pushes it aside from there.
        let over = ((all.min + all.max) / 2.0).with_y(all.max.y + AWAY);
        let start = (slide.follow((over, Vec3::NEG_Y)), 0.0);
        Some(Held {
            key: key.to_owned(),
            from: Point::default(),
            at: Point::default(),
            line: None,
            is_far: true,
            is_new: true,
            read: shown.read_id(),
            is_free: false,
            by: By::Itself(Box::new(Sliding { slide, near })),
            load: None,
            left: None,
            is_alone: false,
            is_of_several: false,
            count: 1,
            lines: [None, None],
            pieces: with_piece(before.to_vec(), key, start).into(),
            before,
            start,
            now: start,
            text: None,
        })
    }

    /// The pointer moved with a piece under the hand. Whether there is one.
    pub(in crate::window::view) fn follow_piece(
        &mut self,
        event: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_in_picture = self.hand.picture.contains(&event.position);
        if let Some(held) = self.by_hand.held.as_mut().filter(|held| held.is_new) {
            if is_in_picture && event.pressed_button.is_some() {
                // A button that is held is for the camera: the piece comes once it is released.
                held.at = event.position;
                return false;
            }
            return is_in_picture && self.lead_piece(event.position, event.modifiers.alt);
        }
        if event.pressed_button != Some(MouseButton::Left) {
            let held = self.by_hand.held.as_ref();
            if held.is_some_and(|held| held.at == event.position) {
                // Under Wayland, a keyboard that comes has the pointer said again where it is, without the
                // button that is still down.
                return true;
            }
            // It was released where the window could not know.
            return self.let_piece_go(cx);
        }
        self.lead_piece(event.position, event.modifiers.alt)
    }

    /// Brings the piece that is held where the pointer is. It lines up with nothing when it `is_free`. Whether
    /// there is one.
    pub(super) fn lead_piece(&mut self, at: Point<Pixels>, is_free: bool) -> bool {
        let line = self.line_under(at);
        // Its script may have run since it was taken: it has another number then.
        let held = self.by_hand.held.as_ref().filter(|_| !is_free);
        let held = held.map(|held| (held.key.clone(), held.before.clone()));
        let within = held.and_then(|(key, before)| Some(self.placer()?.at(&key, &before)?.0));
        let within = within.and_then(|part| self.near_enough(part));
        let Some(held) = &mut self.by_hand.held else {
            return false;
        };
        (held.is_free, held.at) = (is_free, at);
        let moved = at - held.from;
        held.is_far |= f32::from(moved.x).hypot(f32::from(moved.y)) >= STILL;
        if let Some(line) = line.filter(|_| held.is_far) {
            held.line = Some(line);
            held.follow(line, within);
        }
        true
    }

    /// The camera of this image is found: when it moved, the piece that is held goes where the pointer is
    /// now, though that did not move. Whether it did.
    pub(in crate::window::view) fn follow_camera(&mut self) -> bool {
        let Some(held) = self.by_hand.held.as_ref().filter(|held| held.is_far) else {
            return false;
        };
        // The hand has the camera, and the piece comes after. One that no pointer leads stays where it is.
        if held.is_new && (self.hand.is_holding() || self.by_hand.pointer.is_none()) {
            return false;
        }
        let (at, is_free, before) = (held.at, held.is_free, held.line);
        let line = self.line_under(at);
        line.is_some() && line != before && self.lead_piece(at, is_free)
    }

    pub(super) fn is_new_held(&self) -> bool {
        self.by_hand.held.as_ref().is_some_and(|held| held.is_new)
    }

    /// Alt is held, or no longer: the piece that is dragged is lined up, or not, without a move of the
    /// pointer. Any other key that is held with it changes nothing.
    pub(in crate::window::view) fn turn_free(
        &mut self,
        at: Point<Pixels>,
        is_free: bool,
        cx: &mut Context<Self>,
    ) {
        // One that no button holds stays where it is beside the picture, while the camera moves, and once the
        // keys moved it.
        let is_beside = self.hand.is_holding() || !self.hand.picture.contains(&at);
        let is_beside = is_beside || self.by_hand.pointer.is_none();
        let is_left = self.is_new_held() && is_beside;
        let held = self.by_hand.held.as_ref();
        let is_other = held.is_some_and(|held| held.is_free != is_free);
        if is_other && !is_left && self.lead_piece(at, is_free) {
            cx.notify();
        }
    }

    /// The hand lets a piece go: what it did is written, and is one step. Whether there was one.
    pub fn let_piece_go(&mut self, cx: &mut Context<Self>) -> bool {
        // One that no button holds stays under the pointer.
        let Some(held) = self.by_hand.held.take_if(|held| !held.is_new) else {
            return false;
        };
        cx.notify();
        // On the ring, it is a turn that was given up.
        let is_ring = matches!(held.by, By::Ring { .. });
        if held.is_alone && !held.is_far && !is_ring {
            self.choose_piece_also(&held.key, cx);
            return true;
        }
        self.by_hand.there = Some(held.pieces);
        // Its script may have run meanwhile: what the piece is in is another model, of other numbers.
        let placer = self.placer();
        let part = placer
            .as_ref()
            .and_then(|placer| placer.at(&held.key, &held.before));
        match placer.zip(part) {
            Some((placer, (part, _))) => {
                let ways = (held.start, held.now);
                let piece = (part, &*held.key);
                let by_script = |key: &str| self.by_script_at(&placer, key);
                let load = held.load.as_ref();
                let mut done = gestures(&placer, piece, ways, &held.before, load, &by_script);
                done.retain(|(key, _)| placer.at(key, &held.before).is_some());
                if !done.is_empty() {
                    // With nothing unsaved, another tool may have written since it was taken: the gesture is
                    // over what was there then.
                    let file = self.places_file();
                    let file = file.filter(|file| self.draft_of(file).is_none());
                    let over = file.zip(held.text);
                    let from = over.as_ref().map(|(_, text)| text);
                    if let Some(text) = self.write_gestures(&done, from, false, cx) {
                        if let Some((file, base)) = &over {
                            self.stands_over(file, base);
                        }
                        self.say_hanging(held.left.as_ref(), &text, cx);
                    }
                }
            }
            None if held.now != held.start => {
                let (name, script) = (last_step(&held.key), self.script_name());
                let what = match held.count {
                    1 => "it was not moved".to_owned(),
                    many => format!("none of the {} was moved", grouped(many as u64)),
                };
                let why = format!("{name} is not placed by {script} any more: {what}");
                self.say_by_hand(why, None, cx);
            }
            None => {}
        }
        // Several stay chosen once they moved. A press alone is for the one that is under it.
        if !held.is_of_several {
            self.choose_piece(&held.key, cx);
        } else if !held.is_far && !is_ring {
            self.by_hand.told.hush();
            self.choose_piece(&held.key, cx);
        }
        true
    }

    /// The piece that is held is where it was. Whether there was one.
    pub(in crate::window::view) fn give_piece_back(&mut self, cx: &mut Context<Self>) -> bool {
        if self.give_up_new(cx) {
            return true;
        }
        let Some(held) = self.by_hand.held.take() else {
            return false;
        };
        // From where it is, it goes back.
        self.by_hand.there = Some(held.pieces);
        cx.notify();
        true
    }

    /// The pointer moved over the picture. An image is only drawn when it comes on a piece, or leaves it.
    pub(in crate::window::view) fn hover_piece(
        &mut self,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.by_hand.pointer = Some(at);
        let is_over = self.is_placing() && !self.is_piece_held() && self.is_on_piece(at);
        if is_over != self.by_hand.is_over {
            self.by_hand.is_over = is_over;
            cx.notify();
        }
    }

    pub(in crate::window::view) fn is_over_piece(&self) -> bool {
        self.by_hand.is_over && self.is_placing()
    }

    fn is_on_piece(&mut self, at: Point<Pixels>) -> bool {
        if self.by_hand.grip.is_at(at) {
            return true;
        }
        let (Some(line), Some(trees)) = (self.line_under(at), self.trees()) else {
            return false;
        };
        let (Some(part), Some(placer)) = (self.part_under(&trees, line), self.placer()) else {
            return false;
        };
        self.piece_around(&placer, part).is_some()
    }

    /// The part that is seen under a line.
    fn part_under(&mut self, trees: &Arc<Trees>, line: (Vec3, Vec3)) -> Option<usize> {
        self.under_now(trees).first(line, self.is_part_seen())
    }

    /// What a line meets, where the picture shows the pieces.
    pub(in crate::window::view) fn under_now(&mut self, trees: &Arc<Trees>) -> Arc<Under> {
        // While a movement plays, the pieces are seen where the last run had them.
        let is_moving = self.moment_now().is_some();
        // The gate that `See it` opens is taken where it is seen.
        let seen = self.seen_met();
        let puts = self.by_hand.put.as_ref().map(|put| put.puts.clone());
        let puts = seen.or(puts).filter(|_| !is_moving).unwrap_or_default();
        let known = self
            .by_hand
            .under
            .take()
            .filter(|it| it.is_of(trees, &puts));
        let under = known.unwrap_or_else(|| Arc::new(Under::new(trees.clone(), puts)));
        self.by_hand.under = Some(under.clone());
        under
    }

    /// Whether the picture shows a part: it is not hidden, nor left out by what is seen alone.
    pub(in crate::window::view) fn is_part_seen(&self) -> impl Fn(usize) -> bool + '_ {
        let looks = self.trials.looks();
        let alone = self.lonely.is_on().then(|| {
            let pieces = self.alone_pieces().into_iter();
            pieces.map(|piece| piece.part).collect::<HashSet<_>>()
        });
        move |part| {
            let is_hidden = looks.is_some_and(|looks| looks.hides(part));
            !is_hidden && alone.as_ref().is_none_or(|alone| alone.contains(&part))
        }
    }

    /// The piece that a part is, or is in, with its key. None for one that the script draws.
    pub(super) fn piece_around(&self, placer: &Placer, part: usize) -> Option<(usize, String)> {
        let model = &self.shown.as_ref()?.read.as_ref()?.model;
        let mut at = Some(part);
        while let Some(part) = at {
            if placer.before(part).is_some() {
                return Some((part, model.part_path(part)));
            }
            at = model.parts.get(part)?.parent;
        }
        None
    }

    pub(super) fn choose_piece(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(row) = self.parts.tree().piece(key) else {
            return;
        };
        if *self.parts.chosen() != [row] {
            self.parts.choose(row, How::Alone);
            self.parts.reveal();
            // It is under the pointer, and the picture does not slide from there.
            self.chose_in_sight(cx);
        }
    }

    /// The name of the script of the model that is shown.
    pub(super) fn script_name(&self) -> String {
        let file = self.shown.as_ref().map(|shown| shown.file.clone());
        name_of(Path::new(file.as_deref().unwrap_or_default()))
    }

    pub(super) fn why_stale(&self) -> String {
        let script = self.script_name();
        format!("{script} does not run: its pieces can be moved once it does")
    }

    /// Why a hand does not place a part: the words are those of the command and of the warnings.
    pub(super) fn why_fixed(&self, placer: &Placer, part: usize) -> String {
        let script = self.script_name();
        let model = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        let Some(model) = model.map(|read| &read.model) else {
            return self.why_stale();
        };
        let name = last_step(&model.part_path(part));
        let tree = self.parts.tree();
        if let Some((_, holder)) = self.piece_around(placer, part) {
            let source = tree.piece(&holder).and_then(|row| tree.source_of(row));
            let holder = last_step(&holder);
            return match source {
                Some(source) if source.is_file => Fixed::InFile(&source.short),
                Some(source) if source.line.is_none() => Fixed::InScript(&source.short),
                _ => Fixed::Stays {
                    holder: &holder,
                    script: &script,
                },
            }
            .said(&name);
        }
        let is_whole = model.parts.get(part).is_some_and(|it| it.parent.is_none());
        match is_whole {
            true => Fixed::Itself.said(&name),
            false => {
                let what = Fixed::Drawn(&script).said(&name);
                format!("{what}: its lines say where")
            }
        }
    }

    /// The piece that a key is for, where it is: the one that leads. None with nothing to move, which is said.
    fn piece_to_move(&mut self, cx: &mut Context<Self>) -> Option<(usize, String, Stood)> {
        let placer = self.placer()?;
        if self.is_stale() {
            let why = self.why_stale();
            self.say_by_hand(why, None, cx);
            return None;
        }
        let chosen = self.chosen_to_place()?;
        let Some((part, key)) = chosen.pieces.first().cloned() else {
            let stays = self.why_stays();
            self.say_these([None, stays], None, cx);
            return None;
        };
        let stood = stood(&placer, &chosen.there, &key)?;
        Some((part, key, stood))
    }

    /// Whether the key was one of the mode.
    pub(in crate::window::view) fn place_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let pressed = &event.keystroke;
        let held = pressed.modifiers;
        let is_control = held.control && !(held.alt || held.shift || held.platform);
        if is_control && pressed.key == "d" {
            return self.repeat_once(event.is_held, cx);
        }
        let key = pressed.key.as_str();
        // As a drag with Ctrl. With Page Up and Page Down, it is for the tabs.
        let is_alone = held.control && matches!(key, "left" | "right" | "up" | "down");
        if (held.control && !is_alone) || held.shift || held.platform || held.function {
            return false;
        }
        if key == "g" && !held.alt && (self.by_hand.is_on || self.can_place()) {
            if !event.is_held {
                self.turn_place(cx);
            }
            return true;
        }
        if !self.is_placing() || self.texturing.is_open() {
            return false;
        }
        if key == "escape" {
            // One that goes on after it gave a piece back does not leave the mode too.
            let is_done = self.give_piece_back(cx) || self.leave_met(cx);
            if !is_done && !event.is_held && !self.leaves_panel(window, cx) {
                self.turn_place(cx);
            }
            return true;
        }
        if key == "enter" && !held.alt && self.by_hand.new.is_some() {
            // The press that chose it in the list may not have ended.
            if !event.is_held {
                self.press_new(None, cx);
            }
            return true;
        }
        let is_known = matches!(
            key,
            "left" | "right" | "up" | "down" | "pageup" | "pagedown" | "r" | "delete"
        );
        // With nothing chosen, the arrows are for the camera, but for one more piece that is not put down yet.
        let is_new = self.by_hand.new.is_some();
        if !is_known || !(is_new || self.has_part_chosen()) {
            return false;
        }
        if is_new {
            if !self.waits_for_new(Asked::Key(pressed.clone()), event.is_held, None, cx) {
                self.move_new(pressed, cx);
            }
            return true;
        }
        let by = if held.alt { NUDGE } else { PUSH };
        // A key that is held goes on: what was said at first is still so.
        if !event.is_held {
            self.by_hand.told.hush();
        }
        if self.is_piece_held() {
            return true;
        }
        if self.waits_for_pieces(pressed, event.is_held, cx) {
            return true;
        }
        let Some((part, piece, (at, turn))) = self.piece_to_move(cx) else {
            return true;
        };
        self.stop_playing(cx);
        self.stop_motion(cx);
        match key {
            "delete" => self.take_chosen_away(cx),
            "r" => {
                let by = if held.alt { -TURN } else { TURN };
                let by = if self.turns_back(part) { -by } else { by };
                let to = (None, Some(around(turn + by)));
                self.place_piece((part, &piece), to, (event.is_held, false), cx);
            }
            _ => {
                let Some(at) = self.pushed(part, at, self.way_of(key) * by) else {
                    return true;
                };
                let how = (event.is_held, is_alone);
                self.place_piece((part, &piece), (Some(at), None), how, cx);
            }
        }
        true
    }

    /// While the pieces are made ready, a key is kept for the pieces that are chosen, and said. One that is held
    /// goes on: it is not kept again. Whether it waits.
    fn waits_for_pieces(
        &mut self,
        pressed: &Keystroke,
        is_held: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let chosen = self
            .chosen_to_place()
            .filter(|chosen| !chosen.pieces.is_empty());
        let Some(chosen) = chosen.filter(|_| self.are_pieces_coming()) else {
            return false;
        };
        if !is_held {
            let keys = chosen.pieces.iter().map(|(_, key)| key.clone()).collect();
            let asked = Asked::Key(pressed.clone());
            self.by_hand.waiting.push((Some(keys), asked));
            self.say_by_hand(COMING, None, cx);
        }
        true
    }

    /// Once the pieces are there, a key that waited is done for the pieces that were chosen at the press, one at
    /// each image: each starts where the one before left them. It is dropped when they are not all there any more.
    /// What was asked of one more that was being made is done once it follows the pointer.
    pub(super) fn settle_waiting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((keys, _)) = self.by_hand.waiting.first() else {
            return;
        };
        let is_new = keys.is_none();
        if !self.is_placing() {
            return self.by_hand.waiting.clear();
        }
        let is_ready = match is_new {
            true => self.is_new_held(),
            false => !(self.are_pieces_coming() || self.is_piece_held()),
        };
        if !is_ready {
            return;
        }
        let (keys, asked) = self.by_hand.waiting.remove(0);
        let Some(keys) = keys else {
            self.do_for_new(asked, cx);
            return cx.notify();
        };
        let Asked::Key(keystroke) = asked else {
            return cx.notify();
        };
        let chosen = self.chosen_to_place();
        let is_chosen =
            chosen.is_some_and(|chosen| chosen.pieces.iter().map(|(_, key)| key).eq(&keys));
        if is_chosen || self.choose_these(&keys, cx) {
            let event = KeyDownEvent {
                keystroke,
                is_held: false,
                prefer_character_input: false,
            };
            self.place_key(&event, window, cx);
        }
        cx.notify();
    }

    /// The key of an arrow, for one more piece that follows the pointer.
    pub(super) fn move_new(&mut self, pressed: &Keystroke, cx: &mut Context<Self>) {
        let key = pressed.key.as_str();
        if matches!(key, "left" | "right" | "up" | "down") {
            let by = if pressed.modifiers.alt { NUDGE } else { PUSH };
            self.push_new(self.way_of(key) * by, cx);
        }
    }

    /// An arrow moves one more piece before it is put down: it rests on what is under it, as under a pointer.
    /// It is then where the keys left it, until the pointer moves.
    fn push_new(&mut self, way: Vec3, cx: &mut Context<Self>) {
        let held = self.by_hand.held.as_ref();
        let held = held.map(|held| (held.key.clone(), held.before.clone(), held.now.0));
        let to = held.and_then(|(key, before, at)| {
            let part = self.placer()?.at(&key, &before)?.0;
            self.pushed(part, at, way)
        });
        let Some((held, to)) = self.by_hand.held.as_mut().zip(to) else {
            return;
        };
        held.put(to);
        let there = held.now.0;
        self.by_hand.pointer = None;
        if let Some(new) = &mut self.by_hand.new {
            new.leave_at(there);
        }
        cx.notify();
    }

    /// Ctrl D: one more beside what is chosen, against it. Whether the key was one of the mode.
    fn repeat_once(&mut self, is_held: bool, cx: &mut Context<Self>) -> bool {
        if !self.is_placing() {
            return false;
        }
        // A click chooses nothing while the pieces are made ready: the key is not lost without a word.
        let is_coming = self.trees().is_none();
        if !self.has_part_chosen() {
            if is_coming && !is_held {
                self.say_by_hand(COMING, None, cx);
            }
            return is_coming;
        }
        let is_busy = is_held || self.is_piece_held() || self.by_hand.new.is_some();
        if is_busy {
            return true;
        }
        // The copy before is still being made: this one goes on from it, once it is chosen.
        if self.by_hand.chooses.is_some() && !self.is_made_as_placed() {
            self.by_hand.copies += 1;
            return true;
        }
        if self.piece_to_move(cx).is_some() {
            self.repeat((1, 0.0), Along::X, cx);
        } else if is_coming && self.chosen_to_place().is_none() {
            self.say_by_hand(COMING, None, cx);
        }
        true
    }

    /// The way of a key in the model: that of its axes that is the nearest to what is seen.
    fn way_of(&self, key: &str) -> Vec3 {
        let [right, ..] = self.pose.seen(self.now).0.axes();
        let right = match right.x.abs() > right.z.abs() {
            true => Vec3::X * right.x.signum(),
            false => Vec3::Z * right.z.signum(),
        };
        match key {
            "right" => right,
            "left" => -right,
            "up" => Vec3::Y.cross(right),
            "down" => -Vec3::Y.cross(right),
            "pageup" => Vec3::Y,
            _ => Vec3::NEG_Y,
        }
    }

    /// Where a piece is once it is pushed along a way of the model.
    fn pushed(&mut self, part: usize, at: [f64; 3], way: Vec3) -> Option<[f64; 3]> {
        let by = self.placer()?.way_back(part)? * way.as_dvec3();
        let [x, y, z] = at;
        Some(to_millimetre([x + by.x, y + by.y, z + by.z]))
    }

    /// Whether the text of a piece turns it the other way than the model does, for several: they turn the same
    /// way whoever leads. One alone turns as its text says.
    fn turns_back(&mut self, part: usize) -> bool {
        let chosen = self.chosen_to_place();
        let is_many = chosen.is_some_and(|chosen| chosen.pieces.len() > 1);
        let back = self.placer().and_then(|placer| placer.way_back(part));
        is_many && back.is_some_and(|back| back.determinant() < 0.0)
    }

    /// Where a gesture that is written at once starts. One that `goes_on` keeps the start it had, and so does a
    /// turn after another one, unless something else was done meanwhile. The others that are chosen go with the
    /// piece. None while it cannot be moved, which is said.
    fn starts(
        &mut self,
        key: &str,
        from: Arc<str>,
        (goes_on, is_alone, is_turn): (bool, bool, bool),
        cx: &mut Context<Self>,
    ) -> Option<Going> {
        let read = self.shown.as_ref()?.read_id();
        let going = self.by_hand.going.take();
        let going = going.filter(|it| it.read == read && it.key == key && it.to == from);
        let going = going.filter(|it| it.is_turn == is_turn && (goes_on || is_turn));
        let chosen = self.chosen_to_place();
        let others = chosen.map(|chosen| chosen.beside(key)).unwrap_or_default();
        let going = going.filter(|it| it.is_alone == is_alone && it.others == others);
        if let Some(going) = going {
            // A press hushed what was said at the one before.
            if !goes_on {
                self.say_left(going.load.as_ref(), !going.others.is_empty(), cx);
            }
            return Some(going);
        }
        let goes_alone = is_alone && others.is_empty();
        let load = self.load_of(Taken {
            key,
            others: &others,
        });
        let left = load.as_ref().filter(|_| is_alone);
        let left = left.map(|load| Left::of(load, !others.is_empty()));
        let load = load.and_then(|load| if is_alone { load.alone() } else { Some(load) });
        let start = self.by_hand.there.clone().and_then(|pieces| {
            let placer = self.placer()?;
            // While the script runs for its places, nothing would be seen to move.
            placer.put(&pieces).ok()?;
            let start = stood(&placer, &pieces, key)?;
            Some((pieces, start))
        });
        let start = start.filter(|_| goes_alone || load.is_some());
        let Some((pieces, start)) = start else {
            let why = self.why_waits();
            self.say_by_hand(why, None, cx);
            return None;
        };
        self.say_left(load.as_ref(), !others.is_empty(), cx);
        Some(Going {
            read,
            is_turn,
            key: key.to_owned(),
            others,
            is_alone,
            start,
            pieces,
            load,
            left,
            to: from.clone(),
            from,
        })
    }

    /// Says what a key or a number leaves where it is.
    fn say_left(&mut self, load: Option<&Load>, is_many: bool, cx: &mut Context<Self>) {
        let stays = self.why_stays();
        self.say_these([too_much(load, is_many), stays], None, cx);
    }

    /// Says which of what stayed hangs, once the pieces went where this text of the places has them.
    fn say_hanging(&mut self, left: Option<&Left>, text: &Arc<str>, cx: &mut Context<Self>) {
        let left = left.filter(|left| left.is_cut || !left.keys.is_empty());
        let Some((left, pieces)) = left.zip(self.pieces_said(text, 0)) else {
            return;
        };
        let hanging = self.said_hanging(left, &pieces);
        let stays = self.why_stays();
        // A key that is held may bring the piece back under them.
        self.by_hand.told.hush();
        self.say_these([hanging, stays], None, cx);
    }

    /// What is said of those that stayed, where these pieces are. None when none of them hangs, and while nobody
    /// can know it.
    fn said_hanging(&mut self, left: &Left, pieces: &[Piece]) -> Option<String> {
        if left.is_cut {
            return left_over(None, left.is_many);
        }
        if left.keys.is_empty() {
            return None;
        }
        let (trees, placer) = (self.trees()?, self.placer()?);
        let worlds = self.worlds_with(&trees, &placer, pieces)?;
        let hanging = over_nothing(&trees, &placer, (pieces, &worlds), &left.keys);
        left_over(hanging.as_deref(), left.is_many)
    }

    /// What goes with what is taken now. None while the trees are made, or while the script runs for its places.
    fn load_of(&mut self, taken: Taken<'_>) -> Option<Load> {
        #[cfg(test)]
        {
            self.by_hand.loads += 1;
        }
        let (trees, placer) = (self.trees()?, self.placer()?);
        let there = self.by_hand.there.clone()?;
        let worlds = self.worlds_with(&trees, &placer, &there)?;
        Load::new(&trees, &placer, (&there[..], &worlds), taken)
    }

    /// Where all is with these pieces. It goes through every part: a gesture starts with it once, for what
    /// goes with the piece, what it lines up with and what it rests on. None while the script runs for them.
    fn worlds_with(&self, trees: &Trees, placer: &Placer, pieces: &[Piece]) -> Option<Worlds> {
        #[cfg(test)]
        self.by_hand.walks.set(self.by_hand.walks.get() + 1);
        trees.worlds(&placer.put(pieces).ok()?)
    }

    /// Writes where the piece that leads is, or how it is turned, with the others that are chosen, and what stands
    /// on them unless they go alone: what is None stays. It may go on from the last time.
    pub(super) fn place_piece(
        &mut self,
        (part, key): (usize, &str),
        (at, turn): (Option<[f64; 3]>, Option<f64>),
        (goes_on, is_alone): (bool, bool),
        cx: &mut Context<Self>,
    ) {
        let Some((_, from)) = self.text_to_write(cx) else {
            return;
        };
        let how = (goes_on, is_alone, turn.is_some());
        let Some(mut going) = self.starts(key, from, how, cx) else {
            return;
        };
        let Some(placer) = self.placer() else { return };
        let load = going.load.as_ref();
        let turn = turn.unwrap_or(going.start.1);
        // With others, it goes around the mean of their pivots as it turns.
        let at = at.unwrap_or_else(|| load.map_or(going.start.0, |load| load.turned(turn)));
        let ways = (going.start, (at, turn));
        let by_script = |key: &str| self.by_script_at(&placer, key);
        let done = gestures(&placer, (part, key), ways, &going.pieces, load, &by_script);
        if let Some(to) = self.write_gestures(&done, Some(&going.from), goes_on, cx) {
            self.say_hanging(going.left.as_ref(), &to, cx);
            going.to = to;
            self.by_hand.going = Some(going);
        }
    }

    /// Takes the pieces that are chosen away, alone: one of the script is said to be gone, and one that a hand
    /// put down is not said any more.
    pub(super) fn take_chosen_away(&mut self, cx: &mut Context<Self>) {
        let (Some(chosen), Some(placer)) = (self.chosen_to_place(), self.placer()) else {
            return;
        };
        let gestures = chosen.pieces.iter().map(|(part, key)| {
            let before = placer.before(*part);
            let gesture = match before.filter(|before| before.is_added) {
                Some(_) => Gesture::Leaves,
                None => Gesture::TakesAway {
                    was: before.map(|before| to_millimetre(before.place.at())),
                },
            };
            (key.clone(), gesture)
        });
        let gestures: Vec<_> = gestures.collect();
        let stays = self.why_stays();
        self.gestures_alone(&gestures, stays, cx);
    }

    /// `As the script says`, for these pieces.
    pub(super) fn leave_pieces(&mut self, keys: &[String], cx: &mut Context<Self>) {
        let gestures = keys.iter().map(|key| (key.clone(), Gesture::Leaves));
        self.gestures_alone(&gestures.collect::<Vec<_>>(), None, cx);
    }

    /// What is done with pieces that leaves what stands on them where it is: the picture then says it, and what
    /// `stays`.
    fn gestures_alone(
        &mut self,
        gestures: &[(String, Gesture)],
        stays: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let left = self.left_by(gestures);
        self.write_gestures(gestures, None, false, cx);
        self.say_these([left, stays], None, cx);
    }

    /// What hangs once these pieces are taken away, or given back to their script.
    fn left_by(&mut self, gestures: &[(String, Gesture)]) -> Option<String> {
        let (placer, there) = (self.placer()?, self.by_hand.there.clone()?);
        // Nothing stands on one that is not in the model, and it only comes back with a run.
        let gone = gestures.iter();
        let gone = gone.filter(|(key, _)| placer.at(key, &there).is_some());
        let gone: Vec<&(String, Gesture)> = gone.collect();
        let keys: Vec<String> = gone.iter().map(|(key, _)| key.clone()).collect();
        let (key, others) = keys.split_first()?;
        let load = self.load_of(Taken { key, others })?;
        let mut after: Vec<Piece> = there.to_vec();
        after.retain(|it| !keys.contains(&it.key));
        for (key, gesture) in gone {
            if let Gesture::TakesAway { was } = gesture {
                after.push(Piece {
                    line: 0,
                    key: key.clone(),
                    does: Does::TakesAway { was: *was },
                    meant: Arc::default(),
                });
            }
        }
        self.said_hanging(&Left::of(&load, !others.is_empty()), &after)
    }

    /// The file of the places, and the text that stands for it. None while it is not read, which is said.
    fn text_to_write(&mut self, cx: &mut Context<Self>) -> Option<(PathBuf, Arc<str>)> {
        let file = self.places_file();
        let text = file.as_ref().and_then(|file| self.text_of(file).cloned());
        if text.is_none() {
            let why = self.why_unread(file.as_deref());
            self.say_by_hand(why, None, cx);
        }
        file.zip(text)
    }

    /// Writes what a hand did in the text of the places, as `ka place` does: in the one that is there, or in
    /// that `from` which the gesture started. All of it is one step of the history, or more of the last one
    /// when it `goes_on`. The text that is then there, or None when nothing could be written, which is said.
    pub(super) fn write_gestures(
        &mut self,
        gestures: &[(String, Gesture)],
        from: Option<&Arc<str>>,
        goes_on: bool,
        cx: &mut Context<Self>,
    ) -> Option<Arc<str>> {
        let (was, text) = self.text_once_done(gestures, from, cx)?;
        if text != was {
            self.trials.place(&was, &text, goes_on);
            self.write_places(&text, cx);
            self.by_hand.is_repeated = goes_on;
        }
        Some(text)
    }

    /// What is tried on a piece goes in the text of the places, beside where it is, and is not tried any more:
    /// both are one step. The text is saved when it is asked, as after a move.
    pub(in crate::window::view) fn keep_on_piece(&mut self, key: &str, cx: &mut Context<Self>) {
        self.stop_playing(cx);
        self.stop_motion(cx);
        self.trials.finish();
        let tried = self.trials.placed_on(key);
        if tried.is_empty() {
            return;
        }
        let there = self.by_hand.there.clone();
        let placer = self.placer();
        let by_script = placer
            .as_ref()
            .and_then(|placer| self.by_script_at(placer, key));
        let stays = there.and_then(|there| placer.as_ref()?.stays(key, &there));
        // What is kept may raise it: its `was` is still where the script itself puts it.
        let stays = stays.map(|stays| match stays {
            Gesture::Moves { at, turn, was } => Gesture::Moves {
                at,
                turn,
                was: was.and(by_script),
            },
            other => other,
        });
        let keeps = Gesture::Keeps {
            with: tried,
            was: by_script,
        };
        let gestures = [Some(keeps), stays].into_iter().flatten();
        let gestures: Vec<_> = gestures.map(|it| (key.to_owned(), it)).collect();
        let Some((was, text)) = self.text_once_done(&gestures, None, cx) else {
            return;
        };
        self.trials.keep_placed(key, &was, &text);
        if text != was {
            self.write_places(&text, cx);
            // The script runs once, with both.
            self.by_hand.asks = Some(text);
        }
        cx.notify();
    }

    /// Where the script itself puts a piece, whatever the text keeps of its settings: what `was` says of a table
    /// without a place, as `ka place` writes it. None for one that a hand put down.
    fn by_script_at(&self, placer: &Placer, key: &str) -> Option<[f64; 3]> {
        let script = &self.shown.as_ref()?.read.as_ref()?.script;
        let at = match script.placed.iter().find(|it| it.key == key) {
            Some(put) => put.by_script?,
            None => placer.at(key, &[])?.1,
        };
        Some(to_millimetre(at))
    }

    /// Whether what is tried on a piece can go in the text of the places: a hand can move it.
    pub(in crate::window::view) fn can_keep_on(&self, key: &str) -> bool {
        let read = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        let is_piece = read.is_some_and(|read| {
            let part = read.model.part_at(key);
            let stand = part.and_then(|part| read.script.stands.parts.get(part));
            stand.is_some_and(|stand| stand.given.is_some())
        });
        is_piece && self.can_place()
    }

    /// What the text of the places says that a piece of the script is made with, in the model that is shown. None when
    /// all is as the script says.
    pub(in crate::window::view) fn kept_on(&self, key: &str) -> Option<KeptOn> {
        let script = &self.shown.as_ref()?.read.as_ref()?.script;
        let mut placed = script.placed.iter().filter(|it| it.model.is_none());
        let with = &placed.find(|it| it.key == key)?.with;
        // What its model does not take is still in the text, and only a hand takes it out.
        let piece = script.stands.pieces.iter().find(|it| it.key == key);
        let said = match piece.map(|it| &it.does) {
            Some(Does::Moves(moved)) => moved.with.settings.iter().collect(),
            _ => Vec::new(),
        };
        let lost = said
            .into_iter()
            .filter(|(name, _)| with.settings.get(name).is_none());
        let lost: Vec<(String, Given)> = lost
            .map(|(name, value)| (name.to_owned(), value.clone()))
            .collect();
        if with.is_empty() && lost.is_empty() {
            return None;
        }
        Some(KeptOn {
            with: with.clone(),
            lost,
            places: name_of(&self.places_file()?),
        })
    }

    /// `As the script says`, for one setting that the text of the places keeps for a piece, whether its model has it
    /// or not: it leaves the text as `ka place --setting high=` takes it out, in one step, and the piece is made again.
    pub(in crate::window::view) fn give_back_kept(
        &mut self,
        key: &str,
        name: &str,
        cx: &mut Context<Self>,
    ) {
        self.stop_playing(cx);
        self.stop_motion(cx);
        self.trials.finish();
        let placer = self.placer();
        let was = placer
            .as_ref()
            .and_then(|placer| self.by_script_at(placer, key));
        let gesture = Gesture::GivesBack {
            name: name.to_owned(),
            was,
        };
        let done = self.write_gestures(&[(key.to_owned(), gesture)], None, false, cx);
        if let Some(text) = done {
            // What it is made with is known from a run only.
            self.by_hand.asks = Some(text);
        }
        cx.notify();
    }

    /// The text of the places, and the same once this is done in it, or in that `from` which the gesture
    /// started. None when nothing can be written, which is said.
    fn text_once_done(
        &mut self,
        gestures: &[(String, Gesture)],
        from: Option<&Arc<str>>,
        cx: &mut Context<Self>,
    ) -> Option<(Arc<str>, Arc<str>)> {
        let (file, was) = self.text_to_write(cx)?;
        let from = from.unwrap_or(&was);
        let text = match written_all(from, gestures) {
            Ok(text) => text,
            Err(why) => {
                let name = name_of(&file);
                self.say_by_hand(format!("{name}: {why}"), None, cx);
                return None;
            }
        };
        // One that its script would refuse is not to be saved.
        let said = match text.len() as u64 > MOST_BYTES {
            true => Err(format!(
                "the text would be larger than the {} bytes allowed",
                grouped(MOST_BYTES)
            )),
            false => read(&as_shown(&text)),
        };
        // Nor is one that leaves out what was done: the piece would jump back to its script without a word.
        let said = said.and_then(|said| match not_taken(&said, gestures, from) {
            Some(why) => Err(why),
            None => Ok(said),
        });
        let said = match said {
            Ok(said) => said,
            Err(why) => {
                let name = name_of(&file);
                self.say_by_hand(format!("{name}: {why}"), None, cx);
                return None;
            }
        };
        // A file that would say nothing is not to be made.
        let is_none_there = self.text_on_disk(&file).is_some_and(|disk| disk.is_empty());
        let text: Arc<str> = match is_none_there && said.pieces.is_empty() {
            true => Arc::default(),
            false => text.into(),
        };
        if text != was && self.places_text().is_none() {
            self.say_others(&was, &name_of(&file), cx);
        }
        Some((was, text))
    }

    /// Says the places that were there already, for a gesture that the script ran for before it was written.
    pub(super) fn say_others_there(&mut self, cx: &mut Context<Self>) {
        if let Some((file, text)) = self.text_to_write(cx) {
            self.say_others(&text, &name_of(&file), cx);
        }
    }

    /// Why the text of the places is not there: it is still to be read, or it cannot be.
    fn why_unread(&self, file: Option<&Path>) -> SharedString {
        let Some(file) = file else {
            return self.by_hand.refused.clone().unwrap_or(COMING.into());
        };
        match self.why_not_on_disk(file) {
            Some(why) => {
                let name = name_of(file);
                format!("{name} cannot be read. {}", sentence(why)).into()
            }
            None => COMING.into(),
        }
    }

    /// The script did not ask for its places, and the file had some: they are put on with the first gesture.
    fn say_others(&mut self, text: &Arc<str>, name: &str, cx: &mut Context<Self>) {
        let count = self.pieces_said(text, 1).map_or(0, |pieces| pieces.len());
        let title = match count {
            0 => return,
            1 => format!("Another place was in {name} already"),
            many => format!(
                "{} other places were in {name} already",
                grouped(many as u64)
            ),
        };
        toast(
            Toast::notice(title).detail("They are followed from now on."),
            cx,
        );
    }

    /// The places are those of this text, which is a step of the history already.
    pub(in crate::window::view) fn write_places(
        &mut self,
        text: &Arc<str>,
        cx: &mut Context<Self>,
    ) {
        self.by_hand.is_repeated = false;
        if let Some(file) = self.places_file() {
            // An empty text stands for a file that is not there: a step taken back past a save gives it where the
            // disk has one, which then says what `ka place` leaves in it.
            let is_there = self
                .text_on_disk(&file)
                .is_some_and(|disk| !disk.is_empty());
            let text = match text.is_empty() && is_there {
                true => {
                    let says_nothing = Arc::from(SAYS_NOTHING);
                    // The history goes on from what is written: the same places.
                    self.trials.written_as(&says_nothing);
                    says_nothing
                }
                false => text.clone(),
            };
            self.hand_writes(&file, &text, cx);
            // The history keeps its own text for it: it is not forgotten for this one.
            self.by_hand.followed = Some((self.trials.worn(), text));
        }
    }

    /// `Give up`, and `Take it`: the places of a file are those of the disk, in one step. Whether they are: when
    /// the disk cannot be read, nothing is given up, and it is said.
    pub(in crate::window::view) fn give_up_places(
        &mut self,
        file: &Path,
        cx: &mut Context<Self>,
    ) -> bool {
        self.give_piece_back(cx);
        // What another tool wrote meanwhile stays when this is taken back.
        self.join_mine(file, cx);
        let texts = (self.text_of(file), self.text_on_disk(file));
        let (Some(was), Some(disk)) = texts else {
            let failure = Toast::failure("The places are not given up");
            toast(failure.detail(self.why_unread(Some(file))), cx);
            return false;
        };
        let (was, disk) = (was.clone(), disk.clone());
        if self.places_file().is_some_and(|own| own == file) {
            self.trials.place(&was, &disk, false);
            self.write_places(&disk, cx);
        } else {
            // The script does not ask for that one any more: no step of its history is of it.
            self.hand_writes(file, &disk, cx);
            let title = format!("The places of {} are those that were saved", name_of(file));
            toast(Toast::notice(title), cx);
        }
        true
    }
}
