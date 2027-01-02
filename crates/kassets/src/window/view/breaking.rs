//! What the parts of a script break into, in a project that turns `destruction` on: the pieces told apart
//! in the picture, and drawn away from each other by hand. It is a way of looking, as what is seen alone:
//! nothing of it is kept, and nothing falls. See `docs/broken.md`.
//!
//! The model that is shown does not change. Its pieces are another scene of it, made by the loader once
//! they are asked for, and drawn in its place as long as something is seen of them.

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::Hash;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui_design_system::motion::{HOVER, Motion, PANEL};
use gpui_design_system::{
    Button, CutText, Icon, NumberChange, Presence, ProgressRing, Segmented, Slider, Toast, Tooltip,
    Type, fade, hoverable, icon, palette, presence, toast,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, AppContext, Bounds, ClipboardItem, ContentMask, Context, Div, EventEmitter,
    FontWeight, Hsla, InteractiveElement, IntoElement, KeyDownEvent, Keystroke, Modifiers,
    ParentElement, PathBuilder, Pixels, Role, SharedString, StatefulInteractiveElement, Styled,
    Task, TestSupportExt, Transformation, Window, div, point, px, radians, rgb, white,
};
use kassets_core::changes::{Changes, Looks};
use kassets_core::engine::breaks::{hardly_breaks, in_several};
use kassets_core::glam::{Mat4, Vec2, Vec3};
use kassets_core::made_of::MadeOf;
use kassets_core::matters::NotBroken;
use kassets_core::model::{Bounds as Around, Surface};
use kassets_core::project;
use kassets_core::solids::{self, Unrested, grouped, too_many_at_one_place};
use kassets_render::{
    Breaking as Asked, Error, Growth, InPieces, Loaded, PieceKey, Prepared, Refused, Shards, Told,
};

use super::changing::control_line;
use super::fixings::MANY;
use super::sections::{self, Drawn, Section};
use super::{Coming, LATE, Model, ModelView, moment};
use crate::output::shown;
use crate::resting;
use crate::unbroken::which;
use crate::window::bar::{Droppable, Offered, Room};
use crate::window::card::As;
use crate::window::choice::How;
use crate::window::said::sentence;
use crate::window::sizes::Seen;
use crate::window::zoned::{Way, Wish};

/// At both ends of a line, as for the settings.
pub(super) const SIDE: f32 = 14.0;
/// The height of a line of the list.
const LINE: f32 = 26.0;
/// The width of a name, beside what is said of it.
pub(super) const LABEL: f32 = 76.0;
/// The lines of a list at most: the others are in the list of the parts.
const MOST_LINES: usize = 40;
/// Under this, the pieces are side by side for whoever looks.
const TOGETHER: f32 = 0.001;

/// What a project writes to see them.
const TO_WRITE: &str = "[modules]\ndestruction = true\n";
/// With Shift: alone, it shows the model as it was opened.
const KEY: &str = "b";
/// What `Apart` does.
const APART: &str = "Moves the pieces that are there away from each other";
/// The lines of the piece that is chosen, of those that touch it, and of its envelope, in pixels of the
/// interface, with how much of each is there.
const LINES: [(f32, f32); 3] = [(3.0, 1.0), (1.2, 0.75), (1.2, 1.0)];
/// That of an envelope. Not a colour of the theme: the background of the picture never changes.
const ENVELOPE: u32 = 0x0026_5c96;
/// The lines of those that touch a piece, at most: a shape that is finely round has many.
const MOST_TOUCHING: usize = 20_000;
/// The triangles of a piece and of all that touch it, past which it is outlined alone. Each edge of them is
/// looked at on the thread of the window, again for each step of a key that is held: so many are to take some
/// hundredths of a second. A wall has some thousands.
const MOST_OUTLINED: usize = 50_000;
/// Two shapes whose boxes are this near, in metres, are beside each other.
const BESIDE: f32 = 0.001;
const WAYS: [(&str, &str); 2] = [("materials", "Materials"), ("colours", "Colours")];
/// Nearer to level than this, the way from a piece to another goes neither up nor down: along a beam, say.
const LEVEL: f64 = 1e-3;

/// The pieces of a model are to be made, with what is changed on it.
pub struct BreakUp {
    pub read: Loaded,
    pub changes: Changes,
}

impl EventEmitter<BreakUp> for ModelView {}

/// The pieces that are asked for. Dropped, they are given up.
struct Work(Shards);

impl Drop for Work {
    fn drop(&mut self) {
        self.0.stop();
    }
}

/// What the pieces are made from. The same ones are not asked for again.
#[derive(Clone, Debug, PartialEq)]
struct Wanted {
    model: u64,
    /// The parts to break, each with whether it is hidden, and whether what is changed on it keeps it
    /// from being broken.
    parts: Vec<(usize, bool, bool)>,
}

/// What the pieces of two parts rest on, as `ka inspect --pieces` says it, in the model as it stands: Y is up.
struct Rests {
    /// How many two pieces, and of how many two parts.
    counts: (usize, usize),
    /// How many two parts go too deep into each other to rest, the two that go the deepest, by their places in the
    /// model, and how deep, in metres.
    sunk: Option<(usize, [usize; 2], f64)>,
    /// The same of those that nearly touch, with the nearest two and their gap.
    near: Option<(usize, [usize; 2], f64)>,
    /// For each part, the others that its pieces rest on, or that rest on them, with how many of its own pieces do, in
    /// the order of the parts.
    of_part: HashMap<usize, Vec<(usize, Lying, usize)>>,
}

/// Where another part is, for the pieces of one that it touches.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Lying {
    On,
    Under,
    Beside,
}

impl Lying {
    fn words(self) -> &'static str {
        match self {
            Self::On => "on it",
            Self::Under => "under it",
            Self::Beside => "beside it",
        }
    }
}

/// Why it is not known: the two parts whose pieces are the most often near each other, by their places in the model,
/// when some are.
type TooLong = Option<[usize; 2]>;

/// What a break gives.
#[derive(Clone)]
struct Counted {
    pieces: usize,
    /// Their mean size.
    mean: f64,
    /// That they are in several that touch nowhere, in a sentence.
    several: Option<SharedString>,
    /// That one of them is most of the part, in a sentence.
    hardly: Option<SharedString>,
}

/// The same, or why it gives nothing.
type Count = Result<Counted, SharedString>;

/// What is known of the pieces so far.
#[derive(Default)]
struct Known {
    /// What they were made from.
    from: Option<Wanted>,
    parts: Arc<[Option<Result<usize, String>>]>,
    /// See [`Told::past`].
    past: Option<usize>,
    /// Of each break.
    counts: Vec<Option<Count>>,
    /// The refusals of the breaks that name some shapes of their parts, by the places of the breaks.
    named: HashMap<usize, Refused>,
    end: Option<Result<Arc<Prepared>, SharedString>>,
}

impl Known {
    fn of(told: Told, from: Option<Wanted>) -> Self {
        let count = |made: Option<Result<Arc<InPieces>, Refused>>| -> Option<Count> {
            let count = made?.map(|it| Counted {
                pieces: it.broken.pieces.len(),
                mean: it.broken.mean_size(),
                several: in_several(&it.broken).map(|it| sentence(&format!("it is {it}")).into()),
                hardly: hardly_breaks(&it.broken).map(|it| sentence(&format!("it {it}")).into()),
            });
            Some(count.map_err(|why| SharedString::from(why.what)))
        };
        let named = told.breaks.iter().enumerate().filter_map(|(at, made)| {
            let why = made.as_ref()?.as_ref().err()?;
            why.of.is_some().then(|| (at, why.clone()))
        });
        let named = named.collect();
        Self {
            from,
            parts: told.parts,
            past: told.past,
            counts: told.breaks.into_iter().map(count).collect(),
            named,
            end: told.end.map(|end| end.map_err(SharedString::from)),
        }
    }

    fn made(&self) -> usize {
        self.counts.iter().flatten().count()
    }

    /// How many pieces the parts are in, each as many times as it is there.
    fn all(&self) -> usize {
        let own = self.parts.iter().flatten().flatten();
        let counts = own.filter_map(|at| self.counts.get(*at)?.as_ref()?.as_ref().ok());
        counts.map(|count| count.pieces).sum()
    }
}

/// What the changes say of the parts to break.
struct Changed {
    model: u64,
    looks: Arc<Looks>,
    /// See [`Wanted::parts`].
    parts: Vec<(usize, bool, bool)>,
    /// How many of them are seen.
    seen: usize,
    /// Those that have layers or zones, which are not drawn on their pieces.
    bare: Vec<usize>,
}

/// A line of the list: parts that are said to be the same.
#[derive(Clone)]
struct Line {
    /// The first of them, in the list of the parts.
    row: Option<usize>,
    name: SharedString,
    times: usize,
    said: Said,
}

#[derive(Clone)]
enum Said {
    /// None until it is known.
    Count(Option<Counted>),
    /// In a few words, then whole.
    Why(SharedString, SharedString),
    Only(SharedString),
}

#[derive(Default)]
struct Lines {
    /// What is broken, then what cannot be.
    broken: Vec<Line>,
    /// What nothing asks to break.
    whole: Rc<Vec<Line>>,
}

/// Lines, each found by what the parts that are in it share: there may be a hundred thousand parts.
#[derive(Default)]
struct Gathered<K> {
    lines: Vec<Line>,
    places: HashMap<K, usize>,
}

/// A name, and all that is said of it.
type Words = (SharedString, SharedString);

impl<K: Eq + Hash> Gathered<K> {
    /// Adds a part to the line that has this key, or gives it its own.
    fn add(&mut self, key: K, line: Line) {
        match self.places.entry(key) {
            Entry::Occupied(place) => self.lines[*place.get()].times += 1,
            Entry::Vacant(place) => {
                place.insert(self.lines.len());
                self.lines.push(line);
            }
        }
    }
}

/// What is said of the parts of a model whatever is known of its pieces: found once for it.
struct AtRest {
    model: u64,
    /// The parts that something asks to break, and that can be, each with a line.
    to_break: Vec<(usize, Line)>,
    /// What cannot be.
    cannot: Vec<Line>,
    whole: Rc<Vec<Line>>,
}

/// A piece that is chosen, and what is drawn and said of it. It is a place in what a part breaks into, and
/// no identity: it goes with the pieces it is one of.
struct OnePiece {
    /// The model in its pieces, by its number.
    of: u64,
    part: usize,
    number: u32,
    /// In metres, along the axes of its part.
    size: Vec3,
    /// In cubic metres.
    volume: f64,
    own: Drawing,
    envelope: Vec<[Vec3; 2]>,
    /// How many pieces it touches.
    neighbours: usize,
    /// Those of them that are outlined: see [`MOST_OUTLINED`].
    touching: Vec<Drawing>,
}

/// The shapes of a part that a refusal names, once a hand followed it, with those beside them. They go with the
/// refusal: a script that ran again may have other shapes at those places.
struct ShapesShown {
    /// The model, by its number.
    of: u64,
    part: usize,
    /// By their ranks.
    #[cfg(test)]
    shapes: Vec<u32>,
    own: Vec<Drawing>,
    /// Those whose boxes meet theirs: nothing says what touches in a part that is not broken.
    beside: Vec<Drawing>,
}

/// The lines of a piece, in the space of its part. They are still seen while they go away, when nothing is
/// held of the model in its pieces.
pub(super) struct Drawing {
    lines: Vec<[Vec3; 2]>,
    /// From that space to where the piece is in the model.
    rest: Mat4,
    /// How far from there it is when the pieces are the farthest from each other.
    way: Vec3,
}

/// All that the places of the lines of a piece in the picture hang on.
#[derive(PartialEq)]
struct Laying {
    /// See [`OnePiece::of`], its part and its number.
    piece: (u64, usize, u32),
    has_envelope: bool,
    apart: f32,
    growth: Growth,
    seen: Seen,
}

/// The same for the pieces that carry a fixing, with their lines.
struct LaidCarriers {
    pieces: Vec<Arc<Drawing>>,
    apart: f32,
    growth: Growth,
    seen: Seen,
    lines: Rc<Laid>,
}

impl LaidCarriers {
    fn is_of(&self, pieces: &[Arc<Drawing>]) -> bool {
        let mut both = self.pieces.iter().zip(pieces);
        self.pieces.len() == pieces.len() && both.all(|(one, other)| Arc::ptr_eq(one, other))
    }
}

/// See [`PieceLines`].
type Laid = [Vec<[Vec2; 2]>; 3];

impl Drawing {
    /// `inside` is the mark of the faces inside of the pieces of this part.
    pub(super) fn of(
        prepared: &Prepared,
        part: usize,
        piece: &solids::PartPiece,
        inside: u32,
    ) -> Self {
        let [rest, far] = [0.0, 1.0].map(|apart| prepared.piece_apart(part, piece.centre, apart));
        Self {
            lines: piece.outline(inside),
            rest,
            way: (far.w_axis - rest.w_axis).truncate(),
        }
    }

    /// Some lines of its space in the picture, when the pieces are so far from each other.
    fn laid(
        &self,
        lines: &[[Vec3; 2]],
        (apart, growth): (f32, Growth),
        seen: &Seen,
    ) -> Vec<[Vec2; 2]> {
        let place = |end: Vec3| {
            let end = self.rest.transform_point3(end) + self.way * apart;
            growth.to + (end - growth.from) * growth.by
        };
        let lines = lines.iter();
        let lines = lines.filter_map(|[from, to]| seen.line(place(*from), place(*to)));
        lines.collect()
    }
}

impl OnePiece {
    fn new(prepared: &Prepared, part: usize, number: u32, made: &InPieces) -> Option<Self> {
        let pieces = &made.broken.pieces;
        let own = pieces.get(number as usize)?;
        let drawing = |piece: &solids::PartPiece| Drawing::of(prepared, part, piece, made.inside);
        // Two that meet in several places have a contact for each.
        let contacts = made.broken.contacts.iter();
        let others = contacts.filter_map(|contact| match contact.pieces {
            [one, other] if one == number => Some(other),
            [one, other] if other == number => Some(one),
            _ => None,
        });
        let others: BTreeSet<u32> = others.collect();
        let touching = others.iter().map(|other| &pieces[*other as usize]);
        let triangles = touching.clone().map(|piece| piece.triangle_count());
        let triangles = own.triangle_count() + triangles.sum::<usize>();
        let touching = touching.filter(|_| triangles <= MOST_OUTLINED);
        Some(Self {
            of: prepared.id,
            part,
            number,
            size: own.size(),
            volume: own.volume,
            own: drawing(own),
            envelope: own.envelope_outline(),
            neighbours: others.len(),
            touching: touching.map(drawing).collect(),
        })
    }

    /// Its lines in the picture.
    fn laid(&self, at: &Laying) -> Laid {
        let lines_of = |piece: &Drawing, lines: &[[Vec3; 2]]| {
            piece.laid(lines, (at.apart, at.growth), &at.seen)
        };
        let mut touching = Vec::new();
        for other in &self.touching {
            if touching.len() < MOST_TOUCHING {
                touching.extend(lines_of(other, &other.lines));
            }
        }
        let around = match at.has_envelope {
            true => lines_of(&self.own, &self.envelope),
            false => Vec::new(),
        };
        [lines_of(&self.own, &self.own.lines), touching, around]
    }
}

/// The lines of a piece where they are in the window, ready to be painted: its own, those of what touches
/// it, then those of its envelope.
pub struct PieceLines {
    lines: Rc<Laid>,
    /// How much of each is there.
    shown: [f32; 3],
    /// What may be painted of it.
    mask: Bounds<Pixels>,
}

/// The model, and how many times more was known of its pieces, for the lines that were found.
type LinesOf = (u64, usize);

pub struct Breaking {
    is_on: bool,
    in_colours: bool,
    /// How much of the look is there: the cracks, and a share of the next two.
    look: Motion,
    apart: Motion,
    colours: Motion,
    wanted: Option<Wanted>,
    work: Option<Work>,
    known: Known,
    /// How many times more was known.
    heard: usize,
    /// The pieces that are on the card.
    scene: Option<u64>,
    /// Those that were sent to it last, until they are there.
    sent: Option<u64>,
    /// Those that the card refused, and why.
    refused: Option<(u64, SharedString)>,
    /// Since when those of before a change of the model stay in the picture, until the new ones are there, and
    /// what wakes the window once they are said to be old.
    kept: Option<(Instant, Task<()>)>,
    changed: Option<Changed>,
    at_rest: Option<AtRest>,
    lines: Option<(LinesOf, Rc<Lines>)>,
    /// What nothing asks to break is listed.
    has_whole: bool,
    /// The piece that is chosen, or was: its lines go away after it.
    piece: Option<OnePiece>,
    has_piece: bool,
    /// How much of its lines is there, and of its envelope.
    piece_shown: [f32; 2],
    /// The shapes that a refusal named, or did: their lines go away after them.
    shapes: Option<ShapesShown>,
    has_shapes: bool,
    /// How much of their lines is there.
    shapes_shown: f32,
    /// The lines that were laid last: they are the same as long as nothing moves.
    laid: Option<(Laying, Rc<Laid>)>,
    laid_carriers: Option<LaidCarriers>,
    /// The part and the piece of the last click, or of the last choice by the keys.
    clicked: Option<(usize, u32)>,
    /// What the pieces of two parts rest on, by the number of the model in its pieces.
    rests: Option<(u64, Result<Rests, TooLong>)>,
    /// It is being found for those.
    resting: Option<(u64, Way)>,
    /// How many parts were looked at for the lines, those at rest and those that are heard of, and how many
    /// times the lines of a piece were laid.
    #[cfg(test)]
    pub counts: [usize; 3],
    /// How many times those of the pieces that carry a fixing were.
    #[cfg(test)]
    times_carriers: usize,
}

impl Default for Breaking {
    fn default() -> Self {
        Self {
            is_on: false,
            in_colours: false,
            look: Motion::settled(0.0),
            apart: Motion::settled(0.0),
            colours: Motion::settled(0.0),
            wanted: None,
            work: None,
            known: Known::default(),
            heard: 0,
            scene: None,
            sent: None,
            refused: None,
            kept: None,
            changed: None,
            at_rest: None,
            lines: None,
            has_whole: false,
            piece: None,
            has_piece: false,
            piece_shown: [0.0; 2],
            shapes: None,
            has_shapes: false,
            shapes_shown: 0.0,
            laid: None,
            laid_carriers: None,
            clicked: None,
            rests: None,
            resting: None,
            #[cfg(test)]
            counts: [0; 3],
            #[cfg(test)]
            times_carriers: 0,
        }
    }
}

impl Breaking {
    /// Nothing is looked at any more, nor made. What is seen of it goes away by itself.
    pub fn turn_off(&mut self) {
        self.is_on = false;
        if self.is_making() {
            self.give_up();
        }
    }

    /// Another model is looked at: nothing is held of the pieces but what is still in the picture.
    pub fn let_go(&mut self) {
        self.is_on = false;
        self.wanted = None;
        // Before the work, which frees what it holds away from the window.
        self.known.end = None;
        self.work = None;
    }

    /// They are asked for, and not there yet.
    fn is_making(&self) -> bool {
        let work = self.work.as_ref();
        work.is_some_and(|work| !work.0.is_stopped()) && self.known.end.is_none()
    }

    /// What is made of them is kept, for the next ones.
    pub(super) fn give_up(&mut self) {
        if let Some(work) = &self.work {
            work.0.stop();
        }
        self.wanted = None;
    }

    /// Whether the model is drawn in its pieces now, side by side or not.
    pub fn is_seen(&self, now: Instant) -> bool {
        self.scene.is_some() && (self.look.target() > 0.0 || self.look.value(now) > 0.0)
    }

    /// Whether the parts are not where the model has them.
    pub fn is_apart(&self, now: Instant) -> bool {
        self.is_seen(now) && self.asked(now).apart > TOGETHER
    }

    /// Whether one of the pieces is chosen.
    pub fn has_piece(&self) -> bool {
        self.has_piece
    }

    /// The one that is chosen.
    fn chosen(&self) -> Option<&OnePiece> {
        self.piece.as_ref().filter(|_| self.has_piece)
    }

    fn is_moving(&self, now: Instant) -> bool {
        let mut all = [&self.look, &self.apart, &self.colours].into_iter();
        all.any(|motion| motion.is_running(now))
    }

    /// What a picture asks of the pieces.
    fn asked(&self, now: Instant) -> Asked {
        let look = self.look.value(now);
        Asked {
            apart: self.apart.value(now) * look,
            colours: self.colours.value(now) * look,
            faint: 1.0 - look,
        }
    }
}

/// What the pieces of two parts rest on, once they are all made. None once it is not wanted.
fn rests_of(
    (model, made_of): (&kassets_core::Model, &MadeOf),
    told: &Told,
    is_wanted: &Wish,
) -> Option<Result<Rests, TooLong>> {
    let parts = told.parts.iter().enumerate();
    let broken = parts.filter_map(|(part, own)| {
        let at = *own.as_ref()?.as_ref().ok()?;
        let made = told.breaks.get(at)?.as_ref()?.as_ref().ok()?;
        let envelopes = made.broken.pieces.iter().map(|piece| &piece.envelope);
        Some((part, envelopes.collect()))
    });
    let broken: Vec<(usize, Vec<&Surface>)> = broken.collect();
    let part = |rank: u32| broken[rank as usize].0;
    let found = match resting::of((model, made_of), &broken, &|| is_wanted.is_there()) {
        Ok(found) => found,
        Err(Unrested::Stopped) => return None,
        Err(Unrested::TooLong(most)) => return Some(Err(most.map(|two| two.map(part)))),
    };
    // For each part and each other one, the pieces of the first that touch the second so.
    let mut lying: BTreeMap<(usize, usize, Lying), BTreeSet<u32>> = BTreeMap::new();
    for ([(one, piece), (other, its_piece)], touch) in &found.touches {
        let [one, other] = [part(*one), part(*other)];
        // The way goes from the first to the second.
        let up = touch.way[1];
        let (other_is, one_is) = if up > LEVEL {
            (Lying::On, Lying::Under)
        } else if up < -LEVEL {
            (Lying::Under, Lying::On)
        } else {
            (Lying::Beside, Lying::Beside)
        };
        lying
            .entry((one, other, other_is))
            .or_default()
            .insert(*piece);
        lying
            .entry((other, one, one_is))
            .or_default()
            .insert(*its_piece);
    }
    let mut of_part: HashMap<usize, Vec<(usize, Lying, usize)>> = HashMap::new();
    for ((own, other, how), pieces) in lying {
        of_part
            .entry(own)
            .or_default()
            .push((other, how, pieces.len()));
    }
    let sunk = found
        .deepest()
        .map(|(two, depth)| (found.sunk.len(), two.map(part), depth));
    let near = found
        .nearest()
        .map(|(two, gap)| (found.nearly.len(), two.map(part), gap));
    Some(Ok(Rests {
        counts: found.counts(),
        sunk,
        near,
        of_part,
    }))
}

/// Whether something asks to break a part, and it can be: it is known before any is.
fn is_to_break(made_of: &MadeOf, part: usize) -> bool {
    let asks = made_of
        .matter(part)
        .is_some_and(|matter| matter.pieces.is_some());
    asks && made_of.not_broken.get(part).copied().flatten().is_none()
}

fn in_words(why: NotBroken) -> SharedString {
    match why {
        NotBroken::Open | NotBroken::OneOpen(_) => "open".into(),
        NotBroken::File => "a file".into(),
        NotBroken::Placed => "no shape".into(),
        NotBroken::Rope => "a rope".into(),
        NotBroken::Whole(_)
        | NotBroken::Splinters(_)
        | NotBroken::Thin(_)
        | NotBroken::Joined(_)
        | NotBroken::Tied(_) => "one piece".into(),
    }
}

impl ModelView {
    /// The part that is chosen alone. None for a zone.
    pub(super) fn part_chosen(&self) -> Option<usize> {
        let [row] = self.parts.chosen() else {
            return None;
        };
        let tree = self.parts.tree();
        let part = tree.get(*row).filter(|part| !part.is_zone());
        part.and_then(|_| tree.object_of(*row))
    }

    /// A click on a part that is in its pieces: it chooses the part, and the piece in it.
    pub(super) fn click_piece(&mut self, piece: PieceKey, number: u32, cx: &mut Context<Self>) {
        let there = Some((piece.part, number));
        let row = self.parts.tree().at(piece);
        match row.filter(|_| self.breaking.clicked != there) {
            Some(row) => {
                self.parts.choose(row, How::Alone);
                self.parts.reveal();
            }
            // Again at the same place: what holds the part, as for one that is whole.
            None => self.parts.click(Some(piece), How::Alone),
        }
        self.breaking.has_piece = false;
        self.breaking.clicked = there;
        if self.part_chosen() == Some(piece.part) {
            self.choose_shard(piece.part, number, cx);
        }
    }

    /// Whether these are the pieces that are in the picture, and are looked at.
    pub(super) fn is_in_pieces(&self, id: u64) -> bool {
        self.pieces_framed()
            .is_some_and(|(prepared, _)| prepared.id == id)
    }

    fn choose_shard(&mut self, part: usize, number: u32, cx: &mut Context<Self>) {
        let made = self.pieces_framed().and_then(|(prepared, _)| {
            let told = self.breaking.work.as_ref()?.0.told();
            let at = *told.parts.get(part)?.as_ref()?.as_ref().ok()?;
            let made = told.breaks.get(at)?.as_ref()?.as_ref().ok()?;
            OnePiece::new(prepared, part, number, made)
        });
        if made.is_some() {
            self.breaking.piece = made;
            self.breaking.has_piece = true;
            self.breaking.has_shapes = false;
            self.breaking.clicked = Some((part, number));
            cx.notify();
        }
    }

    /// Whether there was one to let go of, in the picture.
    pub(super) fn let_go_of_piece(&mut self, cx: &mut Context<Self>) -> bool {
        let breaking = &mut self.breaking;
        if breaking.has_shapes {
            breaking.has_shapes = false;
            cx.notify();
            return true;
        }
        if !breaking.has_piece || breaking.look.target() == 0.0 {
            return false;
        }
        breaking.has_piece = false;
        breaking.clicked = None;
        cx.notify();
        true
    }

    /// The keys, on the line of the piece: the next one or the one before, among so many.
    fn step_piece(&mut self, is_next: bool, count: usize, cx: &mut Context<Self>) {
        let (Some(part), Some(last)) = (self.part_chosen(), count.checked_sub(1)) else {
            return;
        };
        let last = last as u32;
        let to = match (self.breaking.chosen().map(|piece| piece.number), is_next) {
            (Some(at), true) => (at + 1).min(last),
            (Some(at), false) => at.saturating_sub(1),
            (None, true) => 0,
            (None, false) => last,
        };
        self.choose_shard(part, to, cx);
    }

    /// Lets go of the piece once it is not one of those that are looked at, or its part is not chosen any
    /// more, and says how much of its lines is there.
    pub(super) fn settle_piece(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let of = self.prepared_pieces().filter(|_| self.breaking.is_on);
        let of = of.map(|prepared| prepared.id);
        let part = self.part_chosen();
        let piece = self.breaking.piece.as_ref();
        let is_of_these = of.is_some() && piece.map(|piece| piece.of) == of;
        let is_there = is_of_these && piece.map(|piece| piece.part) == part;
        self.breaking.has_piece &= is_there;
        if !is_of_these {
            self.breaking.clicked = None;
        }
        // Nothing is around what is compared.
        let is_seen = self.breaking.has_piece && !self.comparing.is_on();
        let has_envelope = is_seen && self.marking.is_on();
        self.breaking.piece_shown = [
            fade("piece-there", is_seen, HOVER, window, cx),
            fade("piece-envelope", has_envelope, HOVER, window, cx),
        ];
        let model = self.shown.as_ref().map(Model::id);
        let shapes = self.breaking.shapes.as_ref();
        let is_there = shapes.is_some_and(|it| Some(it.of) == model && Some(it.part) == part);
        self.breaking.has_shapes &= is_there;
        let is_seen = self.breaking.has_shapes && !self.comparing.is_on();
        self.breaking.shapes_shown = fade("shapes-there", is_seen, HOVER, window, cx);
    }

    /// A link of a refusal: goes near the shapes of the part that it names, and outlines them with those beside them.
    fn show_shapes(&mut self, part: usize, shapes: &[u32], cx: &mut Context<Self>) {
        let Some(shown) = self.shown.as_ref() else {
            return;
        };
        let known = &self.breaking.known;
        let at = known.parts.get(part).and_then(Option::as_ref);
        let refused = at.and_then(|at| known.named.get(at.as_ref().ok()?));
        let Some(of) = refused.and_then(|refused| refused.of.clone()) else {
            return;
        };
        let rest = (*shown.ready).as_ref().piece_apart(part, [0.0; 3], 0.0);
        let model = shown.id();
        let drawing = |shape: &solids::Solid| Drawing {
            lines: shape.outline(),
            rest,
            way: Vec3::ZERO,
        };
        let all = &of.shapes;
        let named = shapes.iter().filter_map(|rank| all.get(*rank as usize));
        let own: Vec<Drawing> = named.clone().map(|it| drawing(&it.shape)).collect();
        let ends = own.iter().flat_map(|it| it.lines.iter().flatten());
        let ends = ends.map(|end| rest.transform_point3(*end));
        let around = ends
            .map(|at| Around { min: at, max: at })
            .reduce(Around::and);
        let boxes: Vec<Option<[Vec3; 2]>> = all.iter().map(|it| it.shape.placed_box()).collect();
        let theirs: Vec<[Vec3; 2]> = shapes
            .iter()
            .filter_map(|rank| *boxes.get(*rank as usize)?)
            .collect();
        let meets = |[low, high]: [Vec3; 2]| {
            let touches = |[its_low, its_high]: &[Vec3; 2]| {
                (low - BESIDE).cmple(*its_high).all() && (*its_low - BESIDE).cmple(high).all()
            };
            theirs.iter().any(touches)
        };
        let beside = (0..all.len()).filter(|rank| !shapes.contains(&(*rank as u32)));
        let beside: Vec<usize> = beside
            .filter(|rank| boxes[*rank].is_some_and(&meets))
            .collect();
        let triangles = named.map(|it| it.shape.triangle_count());
        let around_them = beside.iter().map(|rank| all[*rank].shape.triangle_count());
        let triangles = triangles.chain(around_them).sum::<usize>();
        let beside = match triangles <= MOST_OUTLINED {
            true => beside
                .iter()
                .map(|rank| drawing(&all[*rank].shape))
                .collect(),
            false => Vec::new(),
        };
        if let Some(around) = around {
            self.come_near(&around, cx);
        }
        self.breaking.has_piece = false;
        self.breaking.shapes = Some(ShapesShown {
            of: model,
            part,
            #[cfg(test)]
            shapes: shapes.to_vec(),
            own,
            beside,
        });
        self.breaking.has_shapes = true;
        cx.notify();
    }

    /// Lays out the lines of the shapes that a refusal named over a picture that is there in the window, while the
    /// parts are where the model has them.
    pub(super) fn lay_shapes(&self, bounds: Bounds<Pixels>, window: &Window) -> Option<PieceLines> {
        let shapes = self.breaking.shapes.as_ref()?;
        let shown = self.breaking.shapes_shown;
        let is_there = self.shown.as_ref().is_some_and(|it| it.id() == shapes.of);
        if shown <= 0.0 || !is_there || self.breaking.is_apart(self.now) {
            return None;
        }
        let (seen, mask) = self.seen_over(bounds, window);
        let growth = self.growth(self.now);
        let lay = |all: &[Drawing], most: usize| {
            let mut lines = Vec::new();
            for it in all.iter() {
                if lines.len() < most {
                    lines.extend(it.laid(&it.lines, (0.0, growth), &seen));
                }
            }
            lines
        };
        let lines = [
            lay(&shapes.own, usize::MAX),
            lay(&shapes.beside, MOST_TOUCHING),
            Vec::new(),
        ];
        Some(PieceLines {
            lines: Rc::new(lines),
            shown: [shown, shown, 0.0],
            mask,
        })
    }

    /// Lays out the lines of the piece over a picture that is there in the window.
    pub(super) fn lay_piece(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &Window,
    ) -> Option<PieceLines> {
        let breaking = &self.breaking;
        let piece = breaking.piece.as_ref()?;
        let look = breaking.look.value(self.now);
        let [shown, envelope] = breaking.piece_shown.map(|shown| shown * look);
        if shown <= 0.0 || self.scene_drawn() != Some(piece.of) {
            return None;
        }
        let (seen, mask) = self.seen_over(bounds, window);
        let at = Laying {
            piece: (piece.of, piece.part, piece.number),
            has_envelope: envelope > 0.0,
            apart: breaking.asked(self.now).apart,
            growth: self.growth(self.now),
            seen,
        };
        let known = breaking.laid.as_ref().filter(|(known, _)| *known == at);
        let lines = match known.map(|(_, lines)| lines.clone()) {
            Some(lines) => lines,
            None => {
                let lines = Rc::new(piece.laid(&at));
                self.breaking.laid = Some((at, lines.clone()));
                #[cfg(test)]
                {
                    self.breaking.counts[2] += 1;
                }
                lines
            }
        };
        Some(PieceLines {
            lines,
            shown: [shown, shown, envelope],
            mask,
        })
    }

    /// The same for the pieces that carry the fixing that is lit.
    pub(super) fn lay_carriers(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &Window,
    ) -> Option<PieceLines> {
        let (of, carriers, shown) = self.fixings.carriers()?;
        let shown = shown * self.breaking.look.value(self.now);
        if shown <= 0.0 || self.scene_drawn() != Some(of) {
            return None;
        }
        let (seen, mask) = self.seen_over(bounds, window);
        let (apart, growth) = (self.breaking.asked(self.now).apart, self.growth(self.now));
        let known = self.breaking.laid_carriers.as_ref().filter(|known| {
            let is_there = known.apart == apart && known.growth == growth && known.seen == seen;
            is_there && known.is_of(carriers)
        });
        let lines = match known.map(|known| known.lines.clone()) {
            Some(lines) => lines,
            None => {
                let lines = carriers.iter();
                let lines =
                    lines.flat_map(|piece| piece.laid(&piece.lines, (apart, growth), &seen));
                let lines: Rc<Laid> = Rc::new([lines.collect(), Vec::new(), Vec::new()]);
                self.breaking.laid_carriers = Some(LaidCarriers {
                    pieces: carriers.to_vec(),
                    apart,
                    growth,
                    seen,
                    lines: lines.clone(),
                });
                #[cfg(test)]
                {
                    self.breaking.times_carriers += 1;
                }
                lines
            }
        };
        Some(PieceLines {
            lines,
            shown: [shown, 0.0, 0.0],
            mask,
        })
    }

    /// What its script says of the parts of the model that is shown, when it asks for pieces.
    fn made_to_break(&self) -> Option<&Loaded> {
        let read = self.shown.as_ref()?.read.as_ref()?;
        read.script.asks_for_destruction.then_some(read)
    }

    /// Whether the pieces of the model that is shown may be seen: its script asks for some, and its
    /// project turns `destruction` on.
    fn can_break(&self) -> bool {
        self.made_to_break().is_some_and(|read| {
            let modules = read.modules().as_ref();
            modules.is_ok_and(|modules| modules.destruction == Some(true))
        })
    }

    /// Whether it was the key that shows them.
    pub(super) fn pieces_key(&mut self, pressed: &Keystroke, cx: &mut Context<Self>) -> bool {
        let is_it = pressed.key == KEY && pressed.modifiers == Modifiers::shift();
        if is_it {
            self.turn_pieces(cx);
        }
        is_it
    }

    /// The key, and the button of the bar.
    fn turn_pieces(&mut self, cx: &mut Context<Self>) {
        let is_on = !self.breaking.is_on;
        self.see_pieces(is_on, cx);
    }

    fn see_pieces(&mut self, is_on: bool, cx: &mut Context<Self>) {
        if !self.can_break() {
            return;
        }
        if is_on {
            // The two write where the parts are.
            self.leave_place(cx);
        }
        if is_on == self.breaking.is_on {
            return;
        }
        match is_on {
            true => {
                // The two write where the parts are.
                self.stop_motion(cx);
                self.stop_playing(cx);
                self.breaking.is_on = true;
                // Its lines come in the section, which may be held at the foot of the panel.
                let is_whole = self.panel.said().of.is_some();
                self.sections.bring_up(Section::Pieces, is_whole);
            }
            false => self.breaking.turn_off(),
        }
        self.frame_pieces(cx);
        cx.notify();
    }

    /// The slider: a hand is followed at once, and what is typed is gone to.
    fn draw_apart(&mut self, change: NumberChange, cx: &mut Context<Self>) {
        let to = (change.value() / 100.0).clamp(0.0, 1.0) as f32;
        let at = moment(cx);
        match change {
            NumberChange::Changing(_) => self.breaking.apart = Motion::settled(to),
            NumberChange::Done(_) => {
                self.breaking.apart.animate(to, PANEL, at.now, at.is_calm);
                self.frame_pieces(cx);
            }
        }
        cx.notify();
    }

    fn colour_pieces(&mut self, in_colours: bool, cx: &mut Context<Self>) {
        self.breaking.in_colours = in_colours;
        let at = moment(cx);
        let to = f32::from(u8::from(in_colours));
        self.breaking.colours.animate(to, PANEL, at.now, at.is_calm);
        cx.notify();
    }

    /// The pieces that the camera has to hold, and how far they go.
    pub(super) fn pieces_framed(&self) -> Option<(&Arc<Prepared>, f32)> {
        let prepared = self.prepared_pieces()?;
        let is_there = self.breaking.is_on && self.breaking.scene == Some(prepared.id);
        is_there.then(|| (prepared, self.breaking.apart.target()))
    }

    /// The model is whole, for what writes where its parts are: the camera goes back with the pieces.
    pub(super) fn let_go_of_pieces(&mut self, cx: &mut Context<Self>) {
        if self.breaking.is_on {
            self.breaking.turn_off();
            self.frame_pieces(cx);
        }
    }

    /// The camera holds the pieces where they go, and not where they are on their way.
    pub(super) fn frame_pieces(&mut self, cx: &mut Context<Self>) {
        let framed = self.pieces_framed();
        let whole = framed.and_then(|(prepared, apart)| prepared.bounds_apart(apart));
        let alone = self.alone_bounds().filter(|_| self.lonely.is_on());
        self.pose.spread(whole, alone, moment(cx));
    }

    /// The pieces of the very model that is shown, once they are made.
    fn prepared_pieces(&self) -> Option<&Arc<Prepared>> {
        let id = self.shown.as_ref()?.id();
        let wanted = self.breaking.wanted.as_ref();
        wanted.filter(|wanted| wanted.model == id)?;
        self.breaking.known.end.as_ref()?.as_ref().ok()
    }

    /// The triangles of the model in its pieces and how many pieces there are, while they are in the picture.
    pub(super) fn pieces_counted(&self) -> Option<(usize, usize)> {
        let prepared = self.pieces_framed()?.0;
        let is_seen = self.breaking.is_seen(self.now);
        is_seen.then(|| (prepared.triangles_drawn(), self.breaking.known.all()))
    }

    /// The scene that is drawn: the model in its pieces as long as something is seen of them.
    pub(super) fn scene_drawn(&self) -> Option<u64> {
        let model = self.shown.as_ref()?.id();
        let pieces = self
            .breaking
            .scene
            .filter(|_| self.breaking.is_seen(self.now));
        let is_there = |id: &u64| self.card.as_ref().is_some_and(|card| card.has(*id));
        Some(pieces.filter(is_there).unwrap_or(model))
    }

    /// Whether this is the model that is shown, whole or in its pieces.
    pub(super) fn is_shown_as(&self, id: u64) -> bool {
        self.shown.as_ref().map(Model::id) == Some(id) || self.breaking.scene == Some(id)
    }

    /// The pieces that the card has to have.
    pub(super) fn pieces_wanted(&self) -> Option<u64> {
        let prepared = self.prepared_pieces().filter(|_| self.breaking.is_on)?;
        let refused = self.breaking.refused.as_ref();
        let is_refused = refused.is_some_and(|(id, _)| *id == prepared.id);
        (!is_refused).then_some(prepared.id)
    }

    /// Sends them beside the model. Whether there was something to send.
    pub(super) fn send_pieces(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.pieces_wanted() else {
            return false;
        };
        let light = self.pose.light(moment(cx).now);
        let (Some(prepared), Some(card)) = (self.prepared_pieces().cloned(), &mut self.card) else {
            return false;
        };
        if card.has(id) {
            return false;
        }
        card.send((prepared, As::Shown), light, None, Vec::new(), cx);
        self.breaking.sent = Some(id);
        true
    }

    /// They are there. When nobody looks at them any more, the card does not keep them.
    pub(super) fn forget_late_pieces(&mut self, id: u64, cx: &mut Context<Self>) {
        let is_wanted = self.pieces_wanted() == Some(id) || self.breaking.scene == Some(id);
        let Some(card) = self.card.as_mut().filter(|card| card.has(id)) else {
            return;
        };
        if self.breaking.sent.take_if(|sent| *sent == id).is_some() && !is_wanted {
            card.forget(id, cx);
        }
    }

    /// The card does not take them: what was seen before goes first, and they are tried again. Whether it
    /// was about them.
    pub(super) fn pieces_not_sent(
        &mut self,
        id: u64,
        error: &Error,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(prepared) = self.prepared_pieces().filter(|it| it.id == id).cloned() else {
            return false;
        };
        let light = self.pose.light(moment(cx).now);
        if let Some(card) = &mut self.card
            && matches!(error, Error::Memory(_))
        {
            let before = card.make_room_beside(self.shown.as_ref().map(Model::id));
            if !before.is_empty() {
                card.send((prepared, As::Shown), light, None, before, cx);
                return true;
            }
        }
        self.breaking.refused = Some((id, error.to_string().into()));
        true
    }

    /// Another model takes the place of the one that is shown, or the same one with other settings: its
    /// pieces go with it, and what is looked at stays for the same one.
    pub(super) fn pieces_leave(&mut self, is_same: bool, cx: &mut Context<Self>) {
        // The same one changed while they are in the picture: they stay there until the new ones are, as a model
        // stays until the next one is ready.
        let is_seen = self.breaking.scene.is_some() && self.breaking.look.target() > 0.0;
        if is_same && self.breaking.is_on && is_seen {
            if self.breaking.kept.is_none() {
                let timer = cx.spawn(async move |view, cx| {
                    cx.background_executor().timer(LATE).await;
                    // The view may be closed.
                    let _ = view.update(cx, |_, cx| cx.notify());
                });
                self.breaking.kept = Some((moment(cx).now, timer));
            }
            self.breaking.give_up();
            return;
        }
        self.breaking.kept = None;
        if let (Some(scene), Some(card)) = (self.breaking.scene.take(), &mut self.card) {
            card.forget(scene, cx);
        }
        self.pose.gather(is_same);
        if !is_same || !self.breaking.is_on {
            self.breaking.let_go();
            // One that is on its way is not kept once it is there.
            self.breaking = Breaking {
                sent: self.breaking.sent,
                ..Breaking::default()
            };
            return;
        }
        self.breaking.look = Motion::settled(0.0);
        self.breaking.give_up();
    }

    /// The pieces that were asked for are on their way.
    pub fn breaks_into(&mut self, shards: Shards, cx: &mut Context<Self>) {
        self.breaking.work = Some(Work(shards));
        // What is said of them stays until there is something newer to say.
        self.breaking.known.end = None;
        cx.notify();
    }

    /// Those that are there or on their way: what they have is not made again.
    pub fn shards(&self) -> Option<Shards> {
        let work = self.breaking.work.as_ref();
        work.map(|work| work.0.clone())
    }

    /// Whether there is more to say of the pieces than at the last look.
    pub(super) fn has_broken(&self) -> bool {
        self.breaking.is_making()
    }

    /// At each image: what is asked for, what is there, and how much of it is seen.
    pub(super) fn settle_pieces(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = moment(cx);
        if self.breaking.is_on && !self.can_break() {
            self.let_go_of_pieces(cx);
        }
        let is_at_rest = self.breaking.is_on && self.is_at_rest();
        if is_at_rest {
            self.ask_for_pieces(cx);
        } else if self.breaking.is_making() {
            self.breaking.give_up();
        }
        self.look_at_parts();
        self.forget_changed();
        self.hear_pieces();
        self.find_rests(cx);

        let there = self.pieces_wanted().filter(|id| {
            let card = self.card.as_ref();
            card.is_some_and(|card| card.has(*id))
        });
        if there.is_some() && self.breaking.scene != there {
            let before = self.breaking.scene.take();
            if let (Some(before), Some(card)) = (before, &mut self.card) {
                card.forget(before, cx);
            }
            self.breaking.scene = there;
            // In the place of those of before a change, they move no camera: nothing was asked of it.
            if self.breaking.kept.take().is_none() {
                self.frame_pieces(cx);
            }
        }
        // A model that is left for another goes as it is seen, once the other is there.
        let is_still = self.breaking.is_on && self.is_still();
        let is_kept = there.is_none() && self.keeps_pieces(is_still);
        let is_there = (there.is_some() || is_kept) && is_still;
        let look = f32::from(u8::from(is_there));
        if self.breaking.look.target() != look {
            let look_there = &mut self.breaking.look;
            look_there.animate(look, PANEL, at.now, at.is_calm);
        }
        if self.breaking.is_moving(at.now) {
            window.request_animation_frame();
        } else if self.breaking.work.is_none() && self.breaking.scene.is_some() {
            // They were let go of, and are not in the picture any more.
            self.pieces_leave(false, cx);
        }
    }

    /// Whether those of before a change stay in the picture: the new ones are on their way. A hand, or new ones
    /// that cannot come, let them go as any others.
    fn keeps_pieces(&mut self, is_still: bool) -> bool {
        if self.breaking.kept.is_none() {
            return false;
        }
        let is_coming = match self.prepared_pieces() {
            // The card may refuse them.
            Some(_) => self.pieces_wanted().is_some(),
            None => !matches!(self.breaking.known.end, Some(Err(_))),
        };
        let is_kept = is_still && is_coming && self.breaking.is_on;
        if !is_kept {
            self.breaking.kept = None;
        }
        is_kept
    }

    /// Whether those of before a change have been in the picture long enough to be dimmed, as a model is while the
    /// next one is made.
    pub fn are_pieces_old(&self, now: Instant) -> bool {
        let kept = self.breaking.kept.as_ref();
        kept.is_some_and(|(since, _)| now.saturating_duration_since(*since) >= LATE)
    }

    /// Whether the pieces are to be in the picture: they are those of what the last run made.
    pub(super) fn are_pieces_looked_at(&self) -> bool {
        self.breaking.is_on && !self.is_placing()
    }

    /// Whether the model that is shown is the one that is wanted. A hand that gives it other shapes, or that
    /// places what it holds, a movement and a zone that is chosen are seen on the whole model.
    fn is_at_rest(&self) -> bool {
        self.is_still() && !self.is_left()
    }

    /// The same, but for another model that is on its way to take its place.
    fn is_still(&self) -> bool {
        let is_held = self.is_setting_moved()
            || self.moved_by().is_some()
            || self.choosing.is_open()
            || self.is_placing()
            || self.is_with_zones_soon();
        let with = self.shown.as_ref().map(|shown| &shown.settings.with);
        !is_held && with == Some(&self.with())
    }

    /// Whether another model is on its way to take the place of the one that is shown.
    fn is_left(&self) -> bool {
        // The same model run again as it was, its file saved, keeps its pieces until it has the next ones.
        let is_again = |coming: &Coming| {
            let shown = self.shown.as_ref();
            let is_same = |shown: &Model| shown.file == coming.model.file;
            shown.is_some_and(|shown| {
                is_same(shown) && shown.settings.with == coming.model.settings.with
            })
        };
        let is_other = self.coming.as_ref().is_some_and(|coming| !is_again(coming));
        self.waiting.is_some() || is_other || self.next.is_some()
    }

    fn ask_for_pieces(&mut self, cx: &mut Context<Self>) {
        self.look_at_parts();
        let (Some(read), Some(changed)) = (self.made_to_break(), &self.breaking.changed) else {
            return;
        };
        let wanted = Wanted {
            model: changed.model,
            parts: changed.parts.clone(),
        };
        if self.breaking.wanted.as_ref() == Some(&wanted) {
            return;
        }
        let asked = BreakUp {
            read: read.clone(),
            changes: self.trials.seen().cloned().unwrap_or_default(),
        };
        // Those of before are not these.
        self.breaking.give_up();
        self.breaking.known.end = None;
        self.breaking.wanted = Some(wanted);
        cx.emit(asked);
    }

    /// What the changes say of the parts to break, once for the same changes.
    fn look_at_parts(&mut self) {
        if !self.can_break() {
            return;
        }
        let (Some(shown), Some(read)) = (&self.shown, self.made_to_break()) else {
            return;
        };
        let Some(looks) = self.trials.looks() else {
            return;
        };
        let changed = self.breaking.changed.as_ref();
        if changed.is_some_and(|it| it.model == shown.id() && Arc::ptr_eq(&it.looks, looks)) {
            return;
        }
        let made_of = &read.script.made_of;
        let tree = self.parts.tree();
        // For each, whether all of its materials are hidden, whether what is changed keeps it whole, and
        // whether it has layers.
        let mut said: HashMap<usize, (bool, bool, bool)> = HashMap::new();
        for piece in tree.pieces(0) {
            if is_to_break(made_of, piece.part) {
                let look = looks.of(piece);
                let first = (true, false, false);
                let (is_gone, is_changed, has_more) = said.entry(piece.part).or_insert(first);
                *is_gone &= look.hidden;
                *is_changed |= look.hidden || look.texture.is_some();
                *has_more |= !look.layers.is_empty();
            }
        }
        let rows = (0..).map_while(|row| Some((row, tree.get(row)?)));
        for (row, zone) in rows.filter(|(_, part)| part.is_zone()) {
            let is_seen = zone.piece.is_none_or(|piece| !looks.hides(piece.part));
            let on = tree.object_of(row).filter(|_| is_seen);
            if let Some((.., has_more)) = on.and_then(|on| said.get_mut(&on)) {
                *has_more = true;
            }
        }
        let mut parts: Vec<(usize, (bool, bool, bool))> = said.into_iter().collect();
        parts.sort_unstable();
        let bare = parts.iter().filter(|(_, (.., has_more))| *has_more);
        let bare = bare.map(|(part, _)| *part).collect();
        let parts = parts.into_iter();
        let parts = parts.map(|(part, (is_gone, is_changed, _))| {
            // One that shows nothing is not there, as in a build.
            let is_hidden = is_gone || looks.hides(part);
            (part, is_hidden, is_changed)
        });
        let parts: Vec<(usize, bool, bool)> = parts.collect();
        self.breaking.changed = Some(Changed {
            model: shown.id(),
            looks: looks.clone(),
            seen: parts.iter().filter(|(_, is_hidden, _)| !is_hidden).count(),
            parts,
            bare,
        });
    }

    /// What was said of the pieces is not so any more of parts that were changed since, when nobody looks at
    /// them: they are not asked for again.
    fn forget_changed(&mut self) {
        let breaking = &mut self.breaking;
        let (Some(from), Some(changed)) = (&breaking.known.from, &breaking.changed) else {
            return;
        };
        let is_so = from.model == changed.model && from.parts == changed.parts;
        if !breaking.is_on && !is_so {
            breaking.give_up();
            breaking.known = Known::default();
            breaking.heard += 1;
        }
    }

    /// Takes what is known of the pieces by now.
    fn hear_pieces(&mut self) {
        let breaking = &mut self.breaking;
        let Some(work) = breaking.work.as_ref().filter(|_| breaking.wanted.is_some()) else {
            return;
        };
        if breaking.known.end.is_some() || work.0.is_stopped() {
            return;
        }
        let told = work.0.told();
        // The script did not run yet: what was said before is still there.
        if told.parts.is_empty() && told.end.is_none() {
            return;
        }
        let made = told.breaks.iter().flatten().count();
        let is_same =
            made == breaking.known.made() && Arc::ptr_eq(&told.parts, &breaking.known.parts);
        if !is_same || told.end.is_some() {
            breaking.known = Known::of(told, breaking.wanted.clone());
            breaking.heard += 1;
        }
    }

    /// Finds what the pieces of two parts rest on, away from the window, once all of them are made. It is given up
    /// with them.
    fn find_rests(&mut self, cx: &mut Context<Self>) {
        let made = match &self.breaking.known.end {
            Some(Ok(made)) => Some(made.id),
            _ => None,
        };
        let breaking = &mut self.breaking;
        breaking.resting.take_if(|(of, _)| Some(*of) != made);
        let Some(made) = made else {
            breaking.rests = None;
            return;
        };
        let is_known = breaking.rests.as_ref().is_some_and(|(of, _)| *of == made);
        if is_known || breaking.resting.is_some() {
            return;
        }
        breaking.rests = None;
        let read = self.made_to_break().cloned();
        let (Some(read), Some(told)) = (read, self.shards().map(|shards| shards.told())) else {
            return;
        };
        let is_wanted = Wish::default();
        let still = is_wanted.clone();
        let found = cx.background_spawn(async move {
            rests_of((&*read.model, &*read.script.made_of), &told, &still)
        });
        let task = cx.spawn(async move |view, cx| {
            let Some(found) = found.await else {
                return;
            };
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.breaking.resting = None;
                view.breaking.rests = Some((made, found));
                cx.notify();
            });
        });
        self.breaking.resting = Some((made, Way::new(is_wanted, task)));
    }

    /// What is known of what the pieces of two parts rest on, for those that are made.
    fn rests(&self) -> Option<&Result<Rests, TooLong>> {
        let made = match &self.breaking.known.end {
            Some(Ok(made)) => made.id,
            _ => return None,
        };
        let (of, rests) = self.breaking.rests.as_ref()?;
        (*of == made).then_some(rests)
    }

    /// What a picture of the scene that is drawn asks of its pieces, and whether they move.
    pub(super) fn pieces_asked(&self) -> (Asked, bool) {
        let breaking = &self.breaking;
        (breaking.asked(self.now), breaking.is_moving(self.now))
    }

    /// Why the button of the section does nothing now.
    fn pieces_why_not(&self) -> Option<&'static str> {
        // Once they are asked for, the model is always seen again.
        let changed = self.breaking.changed.as_ref();
        let is_none = changed.is_some_and(|changed| changed.seen == 0);
        (is_none && !self.breaking.is_on).then_some("None of the parts that are seen can be broken")
    }

    /// `Pieces`, in the bar, for a model that may be broken.
    pub(super) fn pieces_button(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Droppable> {
        let is_there = self.can_break();
        let there = fade("pieces-there", is_there, HOVER, window, cx);
        if there <= 0.0 {
            return None;
        }
        let button = Button::choice("see-pieces", "Pieces", self.breaking.is_on)
            .icon_only(true)
            .leading(Icon::Lucide("puzzle"))
            .tooltip("What it breaks into (Shift B)")
            .disabled(!is_there)
            .on_click(cx.listener(|view, _, _, cx| view.turn_pieces(cx)));
        let view = cx.weak_entity();
        let offered = Offered {
            id: "see-pieces",
            word: "Pieces",
            key: "Shift B".into(),
            is_on: Some(self.breaking.is_on),
            // It is going away.
            why_not: (!is_there).then_some("Nothing of it can be broken".into()),
            act: Rc::new(move |_: &mut Window, cx: &mut App| {
                // The view may be closed.
                let _ = view.update(cx, |view, cx| view.turn_pieces(cx));
            }),
        };
        Some(Droppable {
            offered,
            button: div()
                .flex_none()
                .opacity(there)
                .child(button)
                .into_any_element(),
            room: Room::Points,
        })
    }

    /// What shows the pieces, or the model again, first in the section: whatever the width of the picture,
    /// as the bar may have no room for its button.
    fn pieces_turn(&self, cx: &mut Context<Self>) -> Div {
        let word = match self.breaking.is_on {
            true => "Show the model",
            false => "Show the pieces",
        };
        let why_not = self.pieces_why_not();
        let tip = match why_not {
            Some(why) => why.to_owned(),
            None => format!("{word} (Shift B)"),
        };
        let button = Button::secondary("pieces-turn", word)
            .full_width()
            .tooltip(tip)
            .disabled(why_not.is_some())
            .on_click(cx.listener(|view, _, _, cx| view.turn_pieces(cx)));
        div().px(px(SIDE)).pt(px(4.0)).pb(px(6.0)).child(button)
    }

    /// `Pieces`, for the whole model or for the part that is chosen. None where nothing asks for it.
    pub(super) fn pieces_section(
        &mut self,
        is_whole: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Drawn> {
        let read = self.made_to_break()?.clone();
        let (note, body) = match read.modules() {
            Ok(modules) => match modules.destruction {
                Some(true) => {
                    let (note, body) = match is_whole {
                        true => self.all_pieces(window, cx),
                        false => self.pieces_of_part(&read, window, cx)?,
                    };
                    let turn = self.pieces_turn(cx);
                    (note, div().flex().flex_col().child(turn).child(body))
                }
                None if is_whole => (None, to_write(cx)),
                Some(false) | None => return None,
            },
            Err(why) if is_whole => {
                let why = format!("{}: {why}. No module is on", project::FILE);
                (None, wrong("pieces-module", &why, cx))
            }
            Err(_) => return None,
        };
        let is_making = self.breaking.is_making();
        let making = fade("pieces-making-there", is_making, HOVER, window, cx);
        let ring = (making > 0.0).then(|| {
            let ring = ProgressRing::unknown("pieces-making")
                .size(px(14.0))
                .label("The pieces are being made");
            div().flex_none().opacity(making).child(ring)
        });
        Some(Drawn {
            section: Section::Pieces,
            label: note.clone().map(|note| format!("Pieces, {note}").into()),
            note: note.map(|note| (note, 1.0)),
            dot: 0.0,
            beside: ring.map(IntoElement::into_any_element),
            focus: self.sections.title(Section::Pieces, cx),
            body: body.pb(px(8.0)).into_any_element(),
        })
    }

    /// How far they are, and what tells them apart, while they are looked at.
    fn pieces_controls(&self, cx: &mut Context<Self>) -> Presence {
        let (view, told) = (cx.weak_entity(), cx.weak_entity());
        let breaking = &self.breaking;
        let apart = f64::from(breaking.apart.target() * 100.0).round();
        let slider = Slider::new("pieces-apart", "Apart", apart, 0.0..=100.0)
            .step(1.0)
            .written(
                |value| format!("{value:.0} %"),
                |text| text.trim().trim_end_matches('%').trim().parse().ok(),
            )
            .on_change(move |change: NumberChange, _, cx| {
                // The view may be closed.
                let _ = view.update(cx, |view, cx| view.draw_apart(change, cx));
            });
        let shows = Segmented::new(
            "pieces-show",
            "Show",
            WAYS,
            usize::from(breaking.in_colours),
        )
        .on_choose(move |at, _, cx| {
            let _ = told.update(cx, |view, cx| view.colour_pieces(at == 1, cx));
        });
        // Its word could be read as making the pieces.
        let apart = control_line("Apart", breaking.is_on, slider, cx)
            .id("pieces-apart-line")
            .tooltip(|_, cx| Tooltip::view(APART.into(), cx));
        let lines = div().flex().flex_col().child(apart).child(control_line(
            "Show",
            breaking.is_on,
            shows,
            cx,
        ));
        presence("pieces-controls-there", breaking.is_on, lines)
    }

    fn all_pieces(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Option<SharedString>, Div) {
        let lines = self.piece_lines();
        let breaking = &self.breaking;
        let to_break = breaking.changed.as_ref().map_or(0, |it| it.seen);
        let known = &breaking.known;
        // Let go of before all of them were made, they were not counted.
        let is_cut = !breaking.is_making() && known.made() < known.counts.len();
        let note = match (known.parts.is_empty() || is_cut, breaking.is_making()) {
            (true, _) => match to_break {
                0 => None,
                1 => Some("1 part to break".to_owned()),
                count => Some(format!("{} parts to break", grouped(count as u64))),
            },
            (false, true) => {
                let [made, all] = [known.made(), known.counts.len()].map(|it| grouped(it as u64));
                Some(format!("{made} of {all}"))
            }
            (false, false) => Some(format!("{} in all", grouped(known.all() as u64))),
        };
        let wrong_ones = self.wrong_lines(cx);
        let rests = self.rests_said(cx);
        let has_whole = self.breaking.has_whole;
        let broken = self.lines_of("pieces", &lines.broken, window, cx);
        let whole = self.lines_of("pieces-whole", &lines.whole, window, cx);
        let fold = (!lines.whole.is_empty()).then(|| {
            let count: usize = lines.whole.iter().map(|line| line.times).sum();
            let turned = fade("pieces-whole-turned", has_whole, PANEL, window, cx);
            let colors = palette(cx);
            let chevron = icon(Icon::Lucide("chevron-right"))
                .flex_none()
                .size(px(12.0))
                .text_color(colors.faint)
                .with_transformation(Transformation::rotate(radians(
                    std::f32::consts::FRAC_PI_2 * turned,
                )));
            let fold = div()
                .id("pieces-whole-fold")
                .role(Role::Button)
                .aria_label(format!("Not to be broken, {}", grouped(count as u64)))
                .aria_expanded(has_whole)
                .flex()
                .items_center()
                .gap(px(5.0))
                .h(px(LINE))
                .px(px(SIDE))
                .text_size(px(12.5))
                .text_color(colors.mute)
                .cursor_pointer()
                .on_click(cx.listener(|view, _, _, cx| {
                    view.breaking.has_whole = !view.breaking.has_whole;
                    cx.notify();
                }))
                .child(chevron)
                .child(div().flex_1().min_w_0().child("Not to be broken"))
                .child(
                    div()
                        .flex_none()
                        .text_size(px(11.5))
                        .child(grouped(count as u64)),
                );
            let fold = sections::keyed(fold, "pieces-whole-fold", window, cx);
            hoverable(fold, move |line, hover| {
                line.bg(colors.hover.opacity(hover))
            })
        });
        let body = div()
            .flex()
            .flex_col()
            .child(self.pieces_controls(cx))
            .children(wrong_ones)
            .children(rests)
            .child(broken)
            .children(fold)
            .child(presence("pieces-whole-there", has_whole, whole));
        (note.map(SharedString::from), body)
    }

    /// Why nothing is seen of the pieces, and what they do not show.
    fn wrong_lines(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let breaking = &self.breaking;
        let mut said = Vec::new();
        if let Some(Err(why)) = &breaking.known.end {
            said.push(wrong("pieces-wrong", why, cx));
        } else if let Some((_, why)) = breaking.refused.as_ref().filter(|_| breaking.is_on) {
            said.push(wrong("pieces-wrong", why, cx));
        }
        let changed = breaking.changed.as_ref();
        let changed = changed.filter(|it| !it.bare.is_empty() && breaking.is_on);
        if let (Some(changed), Some(model)) = (changed, &self.shown) {
            let paths = changed.bare.iter();
            let paths = paths.filter_map(|part| model.facts.parts.get(*part));
            let paths: Vec<String> = paths.map(|part| part.path.clone()).collect();
            let what = format!(
                "the layers and the zones of a part are not drawn on its pieces: {}",
                which(&paths, changed.parts.len())
            );
            said.push(says("pieces-bare", &what, cx));
        }
        said
    }

    /// What the pieces of two parts rest on in the whole model, once it is known, in the words of `ka inspect --pieces`.
    fn rests_said(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let (Some(rests), Some(model)) = (self.rests(), &self.shown) else {
            return Vec::new();
        };
        let path = |part: usize| {
            model
                .facts
                .parts
                .get(part)
                .map_or("", |it| it.path.as_str())
        };
        let rests = match rests {
            Ok(rests) => rests,
            Err(most) => {
                let what = too_many_at_one_place(most.map(|two| two.map(path)));
                return vec![says("pieces-rests-unread", &what, cx)];
            }
        };
        let mut said = Vec::new();
        if let (rows @ 1.., twos) = rests.counts {
            let rests = resting::rests_said(rows, twos);
            said.push(pair("pieces-rests", "Rests", rests, cx));
        }
        if let Some((count, two, depth)) = rests.sunk {
            let sunk = resting::sunk_said(count, two.map(path), depth);
            said.push(says("pieces-sunk", &sunk, cx));
        }
        if let Some((count, two, gap)) = rests.near {
            let near = resting::near_said(count, two.map(path), gap);
            said.push(says("pieces-near", &near, cx));
        }
        said
    }

    /// What is said of the parts, found again when there is more to say.
    fn piece_lines(&mut self) -> Rc<Lines> {
        let (Some(model), Some(read)) = (&self.shown, self.made_to_break()) else {
            return Rc::default();
        };
        let of = (model.id(), self.breaking.heard);
        if let Some((_, lines)) = self.breaking.lines.as_ref().filter(|(it, _)| *it == of) {
            return lines.clone();
        }
        let is_same = |at_rest: &AtRest| at_rest.model == of.0;
        if !self.breaking.at_rest.as_ref().is_some_and(is_same) {
            let at_rest = self.lines_at_rest(model, read);
            #[cfg(test)]
            {
                self.breaking.counts[0] += model.facts.parts.len();
            }
            self.breaking.at_rest = Some(at_rest);
        }
        let (Some(at_rest), Some(model)) = (&self.breaking.at_rest, &self.shown) else {
            return Rc::default();
        };
        let known = &self.breaking.known;
        // Those of a model before may be other parts.
        let is_of_these = known.parts.len() == model.facts.parts.len();
        let mut broken: Gathered<usize> = Gathered::default();
        let mut cannot: Gathered<Words> = Gathered::default();
        for (part, line) in &at_rest.to_break {
            let own = known.parts.get(*part).filter(|_| is_of_these);
            let (short, why) = match own.and_then(Option::as_ref) {
                None => continue,
                // Its pieces would show more than the card is given.
                Some(Err(why)) if known.past.is_some_and(|past| *part >= past) => {
                    ("refused", sentence(why))
                }
                Some(Err(why)) => ("changed", sentence(why)),
                Some(Ok(at)) => match known.counts.get(*at).and_then(Option::as_ref) {
                    Some(Err(why)) => ("refused", sentence(why)),
                    count => {
                        let count = count.and_then(|count| count.as_ref().ok()).cloned();
                        let line = Line {
                            said: Said::Count(count),
                            ..line.clone()
                        };
                        broken.add(*at, line);
                        continue;
                    }
                },
            };
            let why = SharedString::from(why);
            let line = Line {
                said: Said::Why(short.into(), why.clone()),
                ..line.clone()
            };
            cannot.add((line.name.clone(), why), line);
        }
        let mut all = broken.lines;
        all.extend(at_rest.cannot.iter().cloned());
        all.extend(cannot.lines);
        let lines = Rc::new(Lines {
            broken: all,
            whole: at_rest.whole.clone(),
        });
        #[cfg(test)]
        {
            self.breaking.counts[1] += at_rest.to_break.len();
        }
        self.breaking.lines = Some((of, lines.clone()));
        lines
    }

    fn lines_at_rest(&self, model: &Model, read: &Loaded) -> AtRest {
        let made_of = &read.script.made_of;
        let tree = self.parts.tree();
        let mut rows: HashMap<usize, usize> = HashMap::new();
        for row in (0..).take_while(|row| tree.get(*row).is_some()) {
            if let Some(part) = tree.object_of(row) {
                rows.entry(part).or_insert(row);
            }
        }
        let mut to_break = Vec::new();
        let mut cannot: Gathered<Words> = Gathered::default();
        let mut whole: Gathered<Words> = Gathered::default();
        for (part, facts) in model.facts.parts.iter().enumerate() {
            let name = SharedString::from(shown(&facts.name));
            let line = |said: Said| Line {
                row: rows.get(&part).copied(),
                name: name.clone(),
                times: 1,
                said,
            };
            if let Some(why) = made_of.not_broken.get(part).copied().flatten() {
                let said = SharedString::from(sentence(&why.to_string()));
                let line = line(Said::Why(in_words(why), said.clone()));
                cannot.add((name.clone(), said), line);
                continue;
            }
            if facts.triangles == 0 {
                continue;
            }
            let said = match made_of.matter(part) {
                Some(matter) if matter.pieces.is_some() => {
                    to_break.push((part, line(Said::Count(None))));
                    continue;
                }
                Some(matter) => format!("{}, a name", shown(&matter.name)),
                None => "no matter".to_owned(),
            };
            let said = SharedString::from(said);
            whole.add((name.clone(), said.clone()), line(Said::Only(said)));
        }
        AtRest {
            model: model.id(),
            to_break,
            cannot: cannot.lines,
            whole: Rc::new(whole.lines),
        }
    }

    fn lines_of(
        &self,
        key: &'static str,
        lines: &[Line],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let rest = lines.len().saturating_sub(MOST_LINES);
        let rest = (rest > 0).then(|| {
            let rest = format!("And {} more", grouped(rest as u64));
            div()
                .px(px(SIDE))
                .text_size(px(11.5))
                .text_color(palette(cx).faint)
                .child(rest)
        });
        let there = lines.iter().take(MOST_LINES).enumerate();
        let there: Vec<AnyElement> = there
            .map(|(at, line)| self.answer_line(key, at, line, window, cx))
            .collect();
        div().flex().flex_col().children(there).children(rest)
    }

    fn answer_line(
        &self,
        key: &'static str,
        at: usize,
        line: &Line,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = palette(cx);
        let number = |text: String| {
            let text = div().flex_none().mono(11.5).child(text);
            text.text_color(colors.mute).into_any_element()
        };
        let words = |text: SharedString, ink: Hsla| {
            let text = div().flex_none().text_size(px(11.5)).child(text);
            text.text_color(ink).into_any_element()
        };
        let (label, whole, said) = match &line.said {
            Said::Count(None) => (String::new(), None, Vec::new()),
            Said::Count(Some(Counted {
                pieces,
                mean,
                several,
                hardly,
            })) => {
                let (count, mean) = (grouped(*pieces as u64), format!("{mean:.2} m"));
                let mut label = format!("{count} pieces, {mean} on average");
                let mut said = vec![number(count), number(mean)];
                let mut whole: Vec<&str> = Vec::new();
                for (short, it) in [("in several", several), ("hardly breaks", hardly)] {
                    if let Some(it) = it {
                        label = format!("{label}, {it}");
                        said.insert(whole.len(), words(short.into(), colors.wait));
                        whole.push(it);
                    }
                }
                let whole: Option<SharedString> =
                    (!whole.is_empty()).then(|| whole.join(" ").into());
                (label, whole, said)
            }
            Said::Why(short, whole) => {
                let said = vec![words(short.clone(), colors.wait)];
                (whole.to_string(), Some(whole.clone()), said)
            }
            Said::Only(text) => (
                text.to_string(),
                None,
                vec![words(text.clone(), colors.faint)],
            ),
        };
        let times = (line.times > 1).then(|| format!("×{}", grouped(line.times as u64)));
        let name = line.name.clone();
        let all = [Some(name.to_string()), times.clone(), Some(label)];
        let all: Vec<String> = all
            .into_iter()
            .flatten()
            .filter(|it| !it.is_empty())
            .collect();
        let row = line.row;
        let id = SharedString::from(format!("{key}-{at}"));
        let own = div()
            .id(id.clone())
            .role(Role::Button)
            .aria_label(all.join(", "))
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(LINE))
            .px(px(SIDE))
            .text_size(px(12.5))
            .text_color(colors.text)
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| {
                if let Some(row) = row {
                    view.choose_part(row, How::Alone, cx);
                }
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(CutText::new(SharedString::from(format!("{id}-name")), name)),
            )
            .children(times.map(|times| words(times.into(), colors.faint)))
            .children(said);
        let own = match whole {
            Some(whole) => own.tooltip(move |_, cx| Tooltip::view(whole.clone(), cx)),
            None => own,
        };
        let own = sections::keyed(own, &id, window, cx);
        let own = hoverable(own, move |line, hover| line.bg(colors.hover.opacity(hover)));
        own.into_any_element()
    }

    /// Why a part cannot be broken, when it names some of its shapes: each number is a link that goes near those it
    /// stands for, and `<>` to the line that made the first one.
    fn refused_said(
        &self,
        part: usize,
        why: &str,
        named: &Refused,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let said = sentence(why);
        let Some(words) = linked(&said, &named.shapes) else {
            return says("pieces-why", why, cx);
        };
        let colors = palette(cx);
        let word = |text: &str| div().child(text.to_owned()).into_any_element();
        let mut all: Vec<AnyElement> = Vec::new();
        // A link, with what follows it before a space: a line does not begin with its comma.
        let mut held: Option<AnyElement> = None;
        let mut links = 0;
        for (text, shapes) in words {
            if shapes.is_empty() {
                let mut text = text.as_str();
                if let Some(link) = held.take() {
                    let (stuck, rest) =
                        text.split_at(text.find(' ').map_or(text.len(), |at| at + 1));
                    all.push(
                        div()
                            .flex()
                            .child(link)
                            .child(word(stuck))
                            .into_any_element(),
                    );
                    text = rest;
                }
                all.extend(text.split_inclusive(' ').map(word));
                continue;
            }
            all.extend(held.take());
            let id = format!("pieces-why-shape-{links}");
            links += 1;
            let label = match shapes[..] {
                [one] => format!("Shape {}: go near it, and outline it", one + 1),
                _ => format!(
                    "All {} shapes: go near them, and outline them",
                    shapes.len()
                ),
            };
            let link = div()
                .id(SharedString::from(id.clone()))
                .role(Role::Button)
                .aria_label(SharedString::from(label))
                .rounded(px(4.0))
                .cursor_pointer()
                .underline()
                .text_color(colors.text)
                .on_click(cx.listener(move |view, _, _, cx| view.show_shapes(part, &shapes, cx)))
                .child(text);
            let link = sections::keyed(link, &id, window, cx);
            let link = hoverable(link, move |link, hover| {
                link.bg(colors.hover.opacity(hover))
            });
            held = Some(link.into_any_element());
        }
        all.extend(held);
        let first = named.shapes.first().copied();
        let line = self.shown.as_ref().filter(|_| self.scripting.has_script());
        let line = line.and_then(|shown| shown.lines.of_shape(part, first?)?.first().copied());
        let code = line.map(|line| {
            let shapes = named.shapes.clone();
            let what = "Its line in the script";
            Button::icon("pieces-why-lines", Icon::Lucide("code"), what).on_click(cx.listener(
                move |view, _, window, cx| {
                    view.show_shapes(part, &shapes, cx);
                    view.turn_side(true, false, window, cx);
                    view.goes_to_shape(line);
                },
            ))
        });
        let text = div()
            .id("pieces-why")
            .role(Role::Label)
            .aria_label(SharedString::from(said))
            .flex_1()
            .min_w_0()
            .flex()
            .flex_wrap()
            .children(all)
            .test_support();
        div()
            .flex()
            .items_start()
            .gap(px(4.0))
            .px(px(SIDE))
            .py(px(4.0))
            .text_size(px(12.0))
            .line_height(px(17.0))
            .text_color(colors.mute)
            .child(text)
            .children(code)
    }

    /// Those of the part that is chosen. None for several, for a zone, and for one that only holds others.
    fn pieces_of_part(
        &self,
        read: &Loaded,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(Option<SharedString>, Div)> {
        let part = self.part_chosen()?;
        let made_of = &read.script.made_of;
        let known = &self.breaking.known;
        let facts = &self.shown.as_ref()?.facts.parts;
        let is_of_these = known.parts.len() == facts.len();
        let own = known.parts.get(part).filter(|_| is_of_these);
        let own = own.and_then(Option::as_ref);
        let count = match own {
            Some(Ok(at)) => known.counts.get(*at).and_then(Option::as_ref),
            _ => None,
        };
        let before = made_of.not_broken.get(part).copied().flatten();
        let (why, named) = match (before, own, count) {
            (Some(why), ..) => (Some(why.to_string()), None),
            (None, Some(Err(why)), _) => (Some(why.clone()), None),
            (None, Some(Ok(at)), Some(Err(why))) => (Some(why.to_string()), known.named.get(at)),
            (None, _, Some(Err(why))) => (Some(why.to_string()), None),
            _ => (None, None),
        };
        if let Some(why) = why {
            let said = match named {
                Some(named) => self.refused_said(part, &why, named, window, cx),
                None => says("pieces-why", &why, cx),
            };
            return Some((Some("Cannot be broken".into()), div().child(said)));
        }
        if facts.get(part)?.triangles == 0 {
            return None;
        }
        let Some(matter) = made_of.matter(part) else {
            return Some((Some("No matter".into()), div()));
        };
        let name = shown(&matter.name);
        let Some(size) = matter.pieces else {
            let said = pair("pieces-matter", "Matter", name, cx);
            return Some((Some("Not to be broken".into()), div().child(said)));
        };
        let count = count.and_then(|count| count.as_ref().ok());
        let one = presence(
            "piece-line-there",
            count.is_some() && self.breaking.is_on,
            self.one_piece(count.map_or(0, |count| count.pieces), window, cx),
        );
        let note = count.map(|Counted { pieces, mean, .. }| {
            let count = grouped(*pieces as u64);
            SharedString::from(format!("{count}, {mean:.2} m on average"))
        });
        let several = count.and_then(|count| count.several.as_ref());
        let several = several.map(|several| says("pieces-several", several, cx));
        let hardly = count.and_then(|count| count.hardly.as_ref());
        let hardly = hardly.map(|hardly| says("pieces-hardly", hardly, cx));
        let inside = match &matter.inside {
            Some(inside) => shown(inside),
            None => "As outside".to_owned(),
        };
        let asked = format!("{name}, pieces = {size}");
        let body = div()
            .flex()
            .flex_col()
            .child(self.pieces_controls(cx))
            .children(self.wrong_lines(cx))
            .children(several)
            .children(hardly)
            .children(self.rests_of_part(part, window, cx))
            .child(one)
            .child(pair("pieces-matter", "Matter", asked, cx))
            .child(pair("pieces-inside", "Inside", inside, cx));
        Some((note, body))
    }

    /// The parts that the pieces of this one rest on, or that rest on them, once it is known: a click chooses one.
    fn rests_of_part(
        &self,
        part: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let Some(Ok(rests)) = self.rests() else {
            return None;
        };
        let (lines, model) = (rests.of_part.get(&part)?, self.shown.as_ref()?);
        let colors = palette(cx);
        let there = lines.iter().take(MANY).enumerate();
        let there = there.map(|(at, &(other, lying, pieces))| {
            let name = model
                .facts
                .parts
                .get(other)
                .map_or("", |it| it.path.as_str());
            let name = SharedString::from(shown(name));
            let pieces = match pieces {
                1 => "1 piece".to_owned(),
                count => format!("{} pieces", grouped(count as u64)),
            };
            let id = SharedString::from(format!("pieces-rest-{at}"));
            let line = div()
                .id(id.clone())
                .role(Role::Button)
                .aria_label(format!("{name}, {}, {pieces}", lying.words()))
                .flex()
                .items_center()
                .gap(px(8.0))
                .h(px(LINE))
                .px(px(SIDE))
                .text_size(px(12.5))
                .text_color(colors.text)
                .cursor_pointer()
                .on_click(cx.listener(move |view, _, _, cx| {
                    let tree = view.parts.tree();
                    let mut rows = (0..).take_while(|row| tree.get(*row).is_some());
                    let row = rows.find(|row| tree.object_of(*row) == Some(other));
                    if let Some(row) = row {
                        view.choose_part(row, How::Alone, cx);
                    }
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(CutText::new(SharedString::from(format!("{id}-name")), name)),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(11.5))
                        .text_color(colors.mute)
                        .child(lying.words()),
                )
                .child(
                    div()
                        .flex_none()
                        .mono(11.5)
                        .text_color(colors.mute)
                        .child(pieces),
                );
            let line = sections::keyed(line, &id, window, cx);
            hoverable(line, move |line, hover| {
                line.bg(colors.hover.opacity(hover))
            })
        });
        let there: Vec<AnyElement> = there.map(IntoElement::into_any_element).collect();
        let rest = lines.len().saturating_sub(MANY);
        let rest = (rest > 0).then(|| {
            div()
                .px(px(SIDE))
                .text_size(px(11.5))
                .text_color(colors.faint)
                .child(format!("And {} more", grouped(rest as u64)))
        });
        Some(div().flex().flex_col().children(there).children(rest))
    }

    /// The piece that is chosen among so many, and what is known of it. The keyboard goes from one to the
    /// next on its line, as in the list of the parts.
    fn one_piece(&self, count: usize, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colors = palette(cx);
        let has_piece = self.breaking.has_piece;
        let name = match self.breaking.chosen() {
            Some(piece) => SharedString::from(format!("Piece {}", piece.number)),
            None => "No piece chosen".into(),
        };
        let drop = has_piece.then(|| {
            Button::icon("piece-drop", Icon::Lucide("x"), "Let go of it (Escape)").on_click(
                cx.listener(|view, _, _, cx| {
                    view.let_go_of_piece(cx);
                }),
            )
        });
        let line = div()
            .id("piece")
            .role(Role::Group)
            .aria_label(name.clone())
            .flex()
            .items_center()
            .h(px(LINE))
            .px(px(SIDE))
            .text_size(px(12.5))
            .text_color(if has_piece { colors.text } else { colors.faint })
            .on_key_down(cx.listener(move |view, event: &KeyDownEvent, _, cx| {
                let pressed = &event.keystroke;
                let is_next = match pressed.key.as_str() {
                    "down" => true,
                    "up" => false,
                    _ => return,
                };
                if !pressed.modifiers.modified() {
                    view.step_piece(is_next, count, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(has_piece, |name| name.font_weight(FontWeight::SEMIBOLD))
                    .child(name),
            )
            .children(drop);
        let line = sections::keyed(line, "piece", window, cx).test_support();
        // It is still read while its lines go away.
        let said = self.breaking.piece.as_ref().map(|piece| {
            let [width, height, depth] = piece.size.to_array();
            let size = format!("{width:.2} × {height:.2} × {depth:.2} m");
            let touching = grouped(piece.neighbours as u64);
            div()
                .child(pair("piece-size", "Size", size, cx))
                .child(pair("piece-volume", "Volume", cubic(piece.volume), cx))
                .child(pair("piece-touching", "Neighbours", touching, cx))
        });
        div()
            .child(line)
            .child(presence("piece-said", has_piece, div().children(said)))
    }

    /// The part and the number of the piece that is chosen, and how many it touches.
    #[cfg(test)]
    pub fn piece_chosen(&self) -> Option<(usize, u32, usize)> {
        let piece = self.breaking.chosen()?;
        Some((piece.part, piece.number, piece.neighbours))
    }

    /// How many lines of it are over the picture, of what touches it, and of its envelope.
    #[cfg(test)]
    pub fn piece_lines_drawn(&mut self, window: &Window) -> [usize; 3] {
        let laid = self.lay_piece(self.picture(), window);
        laid.map_or([0; 3], |laid| laid.lines.each_ref().map(Vec::len))
    }

    /// The shapes of the part that are outlined, by their ranks.
    #[cfg(test)]
    pub fn shapes_outlined(&self) -> Vec<u32> {
        let shapes = self
            .breaking
            .shapes
            .as_ref()
            .filter(|_| self.breaking.has_shapes);
        shapes.map(|it| it.shapes.clone()).unwrap_or_default()
    }

    /// How many lines of them are over the picture, and of the shapes beside them.
    #[cfg(test)]
    pub fn shape_lines_drawn(&mut self, window: &Window) -> [usize; 2] {
        let laid = self.lay_shapes(self.picture(), window);
        laid.map_or([0; 2], |laid| [laid.lines[0].len(), laid.lines[1].len()])
    }

    /// How many lines are over the picture of the pieces that carry the fixing that is lit, and how many times they
    /// were laid.
    #[cfg(test)]
    pub fn carrier_lines_drawn(&mut self, window: &Window) -> (usize, usize) {
        let laid = self.lay_carriers(self.picture(), window);
        let count = laid.map_or(0, |laid| laid.lines[0].len());
        (count, self.breaking.times_carriers)
    }

    /// Whether what the pieces of two parts rest on is known, for those that are made.
    #[cfg(test)]
    pub fn are_rests_known(&self) -> bool {
        self.rests().is_some()
    }

    /// See [`Breaking::counts`].
    #[cfg(test)]
    pub fn counts_of_pieces(&self) -> [usize; 3] {
        self.breaking.counts
    }

    /// How the pieces were in the last picture. None for a model that was whole in it.
    #[cfg(test)]
    pub fn pieces_drawn(&self) -> Option<Asked> {
        let is_whole = self.scene_drawn() == self.shown.as_ref().map(Model::id);
        (!is_whole).then(|| self.breaking.asked(self.now))
    }
}

impl PieceLines {
    pub fn paint(&self, picture: Bounds<Pixels>, window: &mut Window) {
        let colours = [white(), white(), Hsla::from(rgb(ENVELOPE))];
        let mask = ContentMask { bounds: self.mask };
        window.with_content_mask(Some(mask), |window| {
            // Its own are over those of what touches it.
            for at in [1, 0, 2] {
                let (width, most) = LINES[at];
                let mut path = PathBuilder::stroke(px(width));
                for [from, to] in &self.lines[at] {
                    path.move_to(picture.origin + point(px(from.x), px(from.y)));
                    path.line_to(picture.origin + point(px(to.x), px(to.y)));
                }
                // A line without a length is not one.
                if let Some(path) = path.build().ok().filter(|_| !self.lines[at].is_empty()) {
                    window.paint_path(path, colours[at].opacity(most * self.shown[at]));
                }
            }
        });
    }
}

/// So many cubic metres, with three figures: a piece may be a crumb or a block.
fn cubic(volume: f64) -> String {
    let digits = (2.0 - volume.log10().floor()).clamp(0.0, 9.0) as usize;
    format!("{volume:.digits$} m³")
}

/// The words of the sentence of a refusal that names some shapes of its part, in turn, each with those it stands
/// for: none for plain words. None when the sentence does not begin with them, as one that says more before.
fn linked(said: &str, shapes: &[u32]) -> Option<Vec<(String, Vec<u32>)>> {
    let naming = solids::naming(shapes);
    let head: String = naming.iter().map(|(words, _)| words.as_str()).collect();
    let rest = said.strip_prefix(&format!("In {head}, "))?;
    let mut all: Vec<(String, Vec<u32>)> = vec![("In ".to_owned(), Vec::new())];
    for (words, of) in naming {
        match all.last_mut() {
            // Plain words that follow each other are one.
            Some((before, none)) if of.is_empty() && none.is_empty() => before.push_str(&words),
            _ => all.push((words, of.to_vec())),
        }
    }
    all.push((format!(", {rest}"), Vec::new()));
    Some(all)
}

/// A sentence of the section.
pub(super) fn says(id: impl Into<SharedString>, what: &str, cx: &mut Context<ModelView>) -> Div {
    let said = SharedString::from(sentence(what));
    let said = div()
        .id(id.into())
        .role(Role::Label)
        .aria_label(said.clone())
        .px(px(SIDE))
        .py(px(4.0))
        .text_size(px(12.0))
        .line_height(px(17.0))
        .text_color(palette(cx).mute)
        .child(said)
        .test_support();
    div().child(said)
}

/// The same, for what is wrong.
pub(super) fn wrong(id: &'static str, what: &str, cx: &mut Context<ModelView>) -> Div {
    let said = SharedString::from(sentence(what));
    let said = div()
        .id(id)
        .role(Role::Status)
        .aria_label(said.clone())
        .px(px(SIDE))
        .py(px(4.0))
        .text_size(px(12.0))
        .line_height(px(17.0))
        .text_color(palette(cx).wait)
        .child(said)
        .test_support();
    div().child(said)
}

/// A name, and what it is.
pub(super) fn pair(
    id: impl Into<SharedString>,
    name: &'static str,
    said: String,
    cx: &mut Context<ModelView>,
) -> Div {
    let colors = palette(cx);
    let id: SharedString = id.into();
    let line = div()
        .id(id.clone())
        .role(Role::Label)
        .aria_label(format!("{name}: {said}"))
        .flex()
        .items_center()
        .h(px(22.0))
        .px(px(SIDE))
        .text_size(px(12.0))
        .child(
            div()
                .flex_none()
                .w(px(LABEL))
                .text_color(colors.mute)
                .child(name),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(colors.text)
                .child(CutText::new(SharedString::from(format!("{id}-said")), said)),
        )
        .test_support();
    div().child(line)
}

/// For a project that does not say whether its models break: the lines that turn it on.
pub(super) fn to_write(cx: &mut Context<ModelView>) -> Div {
    let colors = palette(cx);
    let copy = Button::icon("pieces-copy", Icon::Lucide("clipboard"), "Copy the lines").on_click(
        cx.listener(|_, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(TO_WRITE.to_owned()));
            toast(Toast::success("Lines copied").keyed("copied"), cx);
        }),
    );
    let lines = TO_WRITE.lines().map(|line| div().child(line));
    let lines = div()
        .flex()
        .items_center()
        .mx(px(SIDE))
        .my(px(4.0))
        .pl(px(9.0))
        .pr(px(3.0))
        .py(px(3.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(colors.line)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .mono(11.5)
                .line_height(px(LINE - 6.0))
                .text_color(colors.text)
                .children(lines),
        )
        .child(copy);
    let what = "This project does not say whether its models break";
    div()
        .child(says("pieces-unsaid", what, cx))
        .child(lines)
        .child(says("pieces-where", &format!("In {}", project::FILE), cx))
}

#[cfg(test)]
mod tests {
    use std::hash::Hasher;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use kassets_core::model::{Part, Surface};
    use kassets_core::solids::{Bit, BrokenPart, Budget, Contact, Detail, cuboid};
    use kassets_core::{Folder, Limits, Model as Geometry};

    use super::*;

    /// How many times a [`Name`] was compared with another one.
    static COMPARED: AtomicUsize = AtomicUsize::new(0);

    struct Name(usize);

    impl PartialEq for Name {
        fn eq(&self, other: &Self) -> bool {
            COMPARED.fetch_add(1, Ordering::Relaxed);
            self.0 == other.0
        }
    }

    impl Eq for Name {}

    impl Hash for Name {
        fn hash<H: Hasher>(&self, state: &mut H) {
            self.0.hash(state);
        }
    }

    #[test]
    fn the_lines_of_many_parts_are_found_without_comparing_them_all() {
        const NAMES: usize = 20_000;
        let mut all = Gathered {
            lines: Vec::new(),
            places: HashMap::new(),
        };
        for part in 0..2 * NAMES {
            let line = Line {
                row: Some(part),
                name: "post".into(),
                times: 1,
                said: Said::Only("no matter".into()),
            };
            all.add(Name(part % NAMES), line);
        }
        assert_eq!(all.lines.len(), NAMES);
        assert!(all.lines.iter().all(|line| line.times == 2));
        // Once for each that was there already, and now and then by chance.
        let compared = COMPARED.load(Ordering::Relaxed);
        assert!(compared < 2 * NAMES, "{compared}");
    }

    /// Crates around another one, all of them in its reach.
    fn crates(around: u32) -> InPieces {
        let shape = cuboid([0.1; 3], 0.0, Detail::Fine, &mut Budget::default()).unwrap();
        let piece = solids::PartPiece {
            bits: vec![Bit {
                of: 0,
                shape,
                volume: 0.001,
                inside: Vec::new(),
            }],
            envelope: Surface::default(),
            volume: 0.001,
            centre: [0.0; 3],
        };
        let contact = |other| Contact {
            pieces: [0, other],
            area: 0.01,
            centre: [0.0; 3],
            way: [1.0, 0.0, 0.0],
            cracks: Vec::new(),
        };
        InPieces {
            broken: Arc::new(BrokenPart {
                pieces: vec![piece; around as usize + 1],
                contacts: (1..=around).map(contact).collect(),
            }),
            inside: 1,
            faces: Vec::new(),
            is_inside_said: false,
        }
    }

    #[test]
    fn neighbours_that_are_too_heavy_are_counted_and_not_outlined() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::open(home.path()).unwrap();
        let model = Geometry {
            parts: vec![Part {
                name: "crate".to_owned(),
                rank: 1,
                parent: None,
                local: Mat4::IDENTITY,
                world: Mat4::IDENTITY,
                mesh: None,
                volume: None,
            }],
            ..Geometry::default()
        };
        let prepared = Prepared::new(&folder, &model, &Limits::default());
        // Twelve triangles each.
        for (around, outlined) in [(10, 10), (5_000, 0)] {
            let one = OnePiece::new(&prepared, 0, 0, &crates(around)).expect("it is there");
            assert_eq!(one.neighbours, around as usize);
            assert_eq!(one.touching.len(), outlined);
            assert_eq!(one.own.lines.len(), 12);
        }
    }

    #[test]
    fn more_refused_shapes_are_one_link_to_all() {
        let said = "In its shapes 2, 3 and 3 more, it is refused.";
        let plain = |text: &str| (text.to_owned(), Vec::new());
        let words = [
            plain("In its shapes "),
            ("2".to_owned(), vec![1]),
            plain(", "),
            ("3".to_owned(), vec![2]),
            plain(" and "),
            ("3 more".to_owned(), vec![1, 2, 3, 4, 5]),
            plain(", it is refused."),
        ];
        assert_eq!(linked(said, &[1, 2, 3, 4, 5]), Some(words.to_vec()));
        // What says more before them leads nowhere.
        assert_eq!(
            linked("Too much: in its shape 3, it is refused.", &[2]),
            None
        );
    }
}
