//! What a hand does in the mode `Place`: it drags a piece, turns it by its ring, pushes it with the keys,
//! takes it away or gives it back to its script. What it says is written once it lets go.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use gpui_design_system::{Toast, toast};
use gpui_kit::{Context, KeyDownEvent, MouseButton, MouseMoveEvent, Pixels, Point, SharedString};
use kassets_core::by_hand::sliding::{Slide, Trees};
use kassets_core::by_hand::standing::Placer;
use kassets_core::by_hand::writing::{Gesture, to_millimetre, written};
use kassets_core::by_hand::{MOST_BYTES, Piece, read};
use kassets_core::glam::Vec3;
use kassets_core::typed::shown as as_shown;
use kassets_script::Fixed;

use super::super::{ModelView, moment};
use super::{Stood, name_of, stood, turned, with_piece};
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

/// While the shapes of the model are looked at, or the places are read.
const COMING: &str = "The pieces are being made ready.";

/// A piece under the hand.
pub struct Held {
    key: String,
    /// Where it was taken, in the window. It is only chosen until the pointer is far enough.
    from: Point<Pixels>,
    pub(super) is_far: bool,
    by: By,
    /// All the pieces before it was taken, and with it where it is now.
    before: Arc<[Piece]>,
    pub(super) pieces: Arc<[Piece]>,
    start: Stood,
    now: Stood,
}

/// What it is held by.
enum By {
    Itself(Box<Slide>),
    /// Its ring, whose middle is there. In a mirror, it turns the other way.
    Ring {
        middle: Vec3,
        is_mirrored: bool,
    },
}

impl Held {
    fn follow(&mut self, line: (Vec3, Vec3)) {
        match &mut self.by {
            By::Itself(slide) => self.now.0 = slide.follow(line),
            By::Ring {
                middle,
                is_mirrored,
            } => {
                let Some(turn) = turn_at(line, *middle) else {
                    return;
                };
                let turn = (turn / RING).round() * RING;
                self.now.1 = turned(if *is_mirrored { -turn } else { turn });
            }
        }
        self.pieces = with_piece(self.before.to_vec(), &self.key, self.now).into();
    }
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
    pub(in crate::window::view) fn press_piece(
        &mut self,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.is_placing() {
            return false;
        }
        self.by_hand.told.hush();
        let (Some(line), Some(placer)) = (self.line_under(at), self.placer()) else {
            return false;
        };
        let is_ring = self.by_hand.grip.is_at(at);
        let piece = if is_ring {
            self.chosen_piece()
        } else {
            let Some(trees) = self.trees() else {
                self.say_by_hand(COMING, Some(at), cx);
                return true;
            };
            let Some(part) = self.part_under(&trees, line) else {
                return false;
            };
            let piece = self.piece_around(&placer, part);
            if piece.is_none() {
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
            let why = self.why_stale();
            self.say_by_hand(why, Some(at), cx);
            return true;
        }
        let now = moment(cx).now;
        self.pose.stop(now);
        self.stop_playing(cx);
        self.stop_motion(cx);
        // The panel would slide the picture from under the pointer as it comes: it waits for the hand.
        if self.has_panel() {
            self.choose_piece(&key, cx);
        }
        let Some(held) = self.taken_piece(&placer, (part, key), (at, line), is_ring) else {
            return true;
        };
        self.by_hand.glide = None;
        self.by_hand.held = Some(held);
        true
    }

    fn taken_piece(
        &mut self,
        placer: &Placer,
        (part, key): (usize, String),
        (from, line): (Point<Pixels>, (Vec3, Vec3)),
        is_ring: bool,
    ) -> Option<Held> {
        let before = self.by_hand.there.clone()?;
        let start = stood(placer, &before, &key)?;
        let by = if is_ring {
            let back = placer.way_back(part)?;
            By::Ring {
                middle: self.by_hand.grip.middle()?,
                is_mirrored: back.determinant() < 0.0,
            }
        } else {
            let puts = placer.put(&before).ok()?;
            let said = (&before[..], &puts);
            let slide = Slide::new(self.trees()?, placer, said, &key, line, None)?;
            By::Itself(Box::new(slide))
        };
        Some(Held {
            key,
            from,
            is_far: false,
            by,
            pieces: before.clone(),
            before,
            start,
            now: start,
        })
    }

    /// The pointer moved with a piece under the hand. Whether there is one.
    pub(in crate::window::view) fn follow_piece(
        &mut self,
        event: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        if event.pressed_button != Some(MouseButton::Left) {
            // It was released where the window could not know.
            return self.let_piece_go(cx);
        }
        let line = self.line_under(event.position);
        let Some(held) = &mut self.by_hand.held else {
            return false;
        };
        let moved = event.position - held.from;
        held.is_far |= f32::from(moved.x).hypot(f32::from(moved.y)) >= STILL;
        if let Some(line) = line.filter(|_| held.is_far) {
            held.follow(line);
        }
        true
    }

    /// The hand lets a piece go: what it did is written, and is one step. Whether there was one.
    pub fn let_piece_go(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(held) = self.by_hand.held.take() else {
            return false;
        };
        self.by_hand.there = Some(held.pieces);
        if held.now != held.start {
            let to = match held.by {
                By::Itself(_) => (Some(held.now.0), None),
                By::Ring { .. } => (None, Some(held.now.1)),
            };
            // Its script may have run meanwhile: what the piece is in is another model, of other numbers.
            let placer = self.placer();
            match placer.and_then(|placer| placer.at(&held.key, &held.before)) {
                Some((part, _)) => self.place_piece((part, &held.key), to, false, cx),
                None => {
                    let (name, script) = (last_step(&held.key), self.script_name());
                    let why =
                        format!("{name} is not placed by {script} any more: it was not moved");
                    self.say_by_hand(why, None, cx);
                }
            }
        }
        self.choose_piece(&held.key, cx);
        cx.notify();
        true
    }

    /// The piece that is held is where it was. Whether there was one.
    pub(in crate::window::view) fn give_piece_back(&mut self, cx: &mut Context<Self>) -> bool {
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
    fn part_under(&mut self, trees: &Trees, line: (Vec3, Vec3)) -> Option<usize> {
        // While a movement plays, the pieces are seen where the last run had them.
        let is_moving = self.moment_now().is_some();
        let puts = self.by_hand.put.as_ref().filter(|_| !is_moving);
        let puts = puts.map(|put| put.puts.clone());
        let looks = self.trials.looks();
        let alone = self.lonely.is_on().then(|| {
            let pieces = self.alone_pieces().into_iter();
            pieces.map(|piece| piece.part).collect::<HashSet<_>>()
        });
        trees.under(&puts.unwrap_or_default(), line, |part| {
            let is_hidden = looks.is_some_and(|looks| looks.hides(part));
            !is_hidden && alone.as_ref().is_none_or(|alone| alone.contains(&part))
        })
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

    /// The part that is chosen, alone.
    pub(super) fn chosen_part_alone(&self) -> Option<usize> {
        let [row] = self.parts.chosen() else {
            return None;
        };
        self.parts.tree().object_of(*row)
    }

    /// The piece that is chosen, alone, with its key.
    pub(super) fn chosen_piece(&mut self) -> Option<(usize, String)> {
        let part = self.chosen_part_alone()?;
        let placer = self.placer()?;
        placer.before(part)?;
        self.piece_around(&placer, part)
    }

    fn choose_piece(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(row) = self.parts.tree().piece(key) else {
            return;
        };
        if *self.parts.chosen() != [row] {
            self.parts.choose(row, How::Alone);
            self.parts.reveal();
            self.chose_by_hand(cx);
        }
    }

    /// The name of the script of the model that is shown.
    pub(super) fn script_name(&self) -> String {
        let file = self.shown.as_ref().map(|shown| shown.file.clone());
        name_of(Path::new(file.as_deref().unwrap_or_default()))
    }

    fn why_stale(&self) -> String {
        let script = self.script_name();
        format!("{script} does not run: its pieces can be moved once it does")
    }

    /// Why a hand does not place a part: the words are those of the command and of the warnings.
    fn why_fixed(&self, placer: &Placer, part: usize) -> String {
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

    /// The piece that a key is for, where it is. None with nothing to move, which is said.
    fn piece_to_move(&mut self, cx: &mut Context<Self>) -> Option<(usize, String, Stood)> {
        let placer = self.placer()?;
        let part = self.chosen_part_alone()?;
        if self.is_stale() {
            let why = self.why_stale();
            self.say_by_hand(why, None, cx);
            return None;
        }
        let Some((part, key)) = self.chosen_piece() else {
            let why = self.why_fixed(&placer, part);
            self.say_by_hand(why, None, cx);
            return None;
        };
        let there = self.by_hand.there.clone()?;
        let stood = stood(&placer, &there, &key)?;
        Some((part, key, stood))
    }

    /// Whether the key was one of the mode.
    pub(in crate::window::view) fn place_key(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let pressed = &event.keystroke;
        let held = pressed.modifiers;
        if held.control || held.shift || held.platform || held.function {
            return false;
        }
        let key = pressed.key.as_str();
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
            if !self.give_piece_back(cx) {
                self.turn_place(cx);
            }
            return true;
        }
        let is_known = matches!(
            key,
            "left" | "right" | "up" | "down" | "pageup" | "pagedown" | "r" | "delete"
        );
        // With nothing chosen, the arrows are for the camera.
        if !is_known || self.chosen_part_alone().is_none() {
            return false;
        }
        self.by_hand.told.hush();
        if self.is_piece_held() {
            return true;
        }
        let Some((part, piece, (at, turn))) = self.piece_to_move(cx) else {
            return true;
        };
        self.stop_playing(cx);
        self.stop_motion(cx);
        match key {
            "delete" => self.take_piece_away((part, &piece), cx),
            "r" => {
                let by = if held.alt { -TURN } else { TURN };
                let to = (None, Some(turned(turn + by)));
                self.place_piece((part, &piece), to, event.is_held, cx);
            }
            _ => {
                let by = if held.alt { NUDGE } else { PUSH };
                let Some(at) = self.pushed(part, at, self.way_of(key) * by) else {
                    return true;
                };
                self.place_piece((part, &piece), (Some(at), None), event.is_held, cx);
            }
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

    /// Writes where a piece is, or how it is turned: what is None stays. Back where its script puts it, and as
    /// turned, nothing is said of it any more.
    pub(super) fn place_piece(
        &mut self,
        (part, key): (usize, &str),
        (at, turn): (Option<[f64; 3]>, Option<f64>),
        goes_on: bool,
        cx: &mut Context<Self>,
    ) {
        let (Some(placer), Some(there)) = (self.placer(), self.by_hand.there.clone()) else {
            return;
        };
        let (Some(before), Some(now)) = (placer.before(part), stood(&placer, &there, key)) else {
            return;
        };
        let given = (!before.is_added).then(|| to_millimetre(before.place.at()));
        let is_there = Some(to_millimetre(at.unwrap_or(now.0))) == given;
        let gesture = match is_there && turn.unwrap_or(now.1) == 0.0 {
            true => Gesture::Leaves,
            false => Gesture::Moves {
                at,
                turn,
                was: at.and(given),
            },
        };
        self.gesture(key, &gesture, goes_on, cx);
    }

    /// Takes a piece away: one of the script is said to be gone, and one that a hand put down is not said any
    /// more.
    pub(super) fn take_piece_away(&mut self, (part, key): (usize, &str), cx: &mut Context<Self>) {
        let before = self.placer().and_then(|placer| placer.before(part));
        let gesture = match before.is_some_and(|before| before.is_added) {
            true => Gesture::Leaves,
            false => Gesture::TakesAway,
        };
        self.gesture(key, &gesture, false, cx);
    }

    /// `As the script says`, for one piece.
    pub(super) fn leave_piece(&mut self, key: &str, cx: &mut Context<Self>) {
        self.gesture(key, &Gesture::Leaves, false, cx);
    }

    /// Writes what a hand did in the text of the places, as `ka place` does. It is one step of the history,
    /// or more of the last one when it `goes_on`.
    fn gesture(&mut self, key: &str, gesture: &Gesture, goes_on: bool, cx: &mut Context<Self>) {
        let file = self.places_file();
        let was = file.as_ref().and_then(|file| self.text_of(file).cloned());
        let (Some(file), Some(was)) = (file.clone(), was) else {
            let why = self.why_unread(file.as_deref());
            return self.say_by_hand(why, None, cx);
        };
        let text = match written(&was, key, gesture) {
            Ok(text) => text,
            Err(why) => {
                let name = name_of(&file);
                return self.say_by_hand(format!("{name}: {why}"), None, cx);
            }
        };
        // One that its script would refuse is not to be saved.
        let said = match text.len() as u64 > MOST_BYTES {
            true => Err(format!(
                "the text would be larger than the {MOST_BYTES} bytes allowed"
            )),
            false => read(&as_shown(&text)),
        };
        let said = match said {
            Ok(said) => said,
            Err(why) => {
                let name = name_of(&file);
                return self.say_by_hand(format!("{name}: {why}"), None, cx);
            }
        };
        // A file that would say nothing is not to be made.
        let is_none_there = self.text_on_disk(&file).is_some_and(|disk| disk.is_empty());
        let text: Arc<str> = match is_none_there && said.pieces.is_empty() {
            true => Arc::default(),
            false => text.into(),
        };
        if text == was {
            return;
        }
        if self.places_text().is_none() {
            self.say_others(&was, &name_of(&file), cx);
        }
        self.trials.place(&was, &text, goes_on);
        self.write_places(&text, cx);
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
            many => format!("{many} other places were in {name} already"),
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
        if let Some(file) = self.places_file() {
            self.hand_writes(&file, text, cx);
            self.by_hand.followed = Some((self.trials.worn(), text.clone()));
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
