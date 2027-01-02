//! The points of the model, and the pivot of the part that is chosen, over its picture: where each is,
//! which way its axes go, the name of a point and the outline of the volume it carries. As the sizes,
//! they are over the picture and not in it: no picture that is written has them.
//!
//! They are seen through the model, as most of them are inside of it.

use std::collections::HashMap;
use std::rc::Rc;

use gpui_design_system::motion::{HOVER, Motion, PANEL};
use gpui_design_system::theme::radius;
use gpui_design_system::{Button, Icon, Type, fade, palette};
use gpui_kit::{
    AnyElement, App, AvailableSpace, BorderStyle, Bounds, ContentMask, Context, CursorStyle, Div,
    Hitbox, HitboxBehavior, Hsla, IntoElement, Keystroke, Modifiers, ParentElement, PathBuilder,
    Pixels, Point, SharedString, Styled, Window, black, div, point, px, quad, rgb, size,
    transparent_black, white,
};
use kassets_core::glam::{Vec2, Vec3};
use kassets_core::model::Part;

use super::{ModelView, moment};
use crate::window::bar::{Droppable, NO_MODEL, Offered, Room};
use crate::window::sizes::{Framing, Seen};

/// The key that shows them, or no longer, with Shift.
const KEY: &str = "p";

/// All the names together cover this share of the picture at most: past it, they hide the model wherever
/// they are.
const NAMES_COVER: f32 = 1.0 / 20.0;

// The lengths below are in pixels of the interface, whatever the size of the model.
/// The length of an axis that is seen from its side.
const AXIS: f32 = 26.0;
const LINE: f32 = 2.0;
/// That of the outline of a volume, which is only there to be found again.
const OUTLINE: f32 = 1.0;
/// The edges of the outlines of the volumes in one picture: past them, a shape has the box around it.
const MOST_OUTLINED: usize = 20_000;
/// What is around a line, for it to be seen on something dark.
const HALO: f32 = 4.5;
/// The width of a point, and of the ring that is a pivot.
const DOT: f32 = 8.0;
const RING: f32 = 16.0;
/// The frame around a point that holds something, which leaves room for the dot of a point.
const FRAME: f32 = 14.0;
/// How far from a mark the pointer is on it.
const REACH: f32 = 10.0;
/// From a point down to its name, and from a name to the edges of the picture.
const NAME_UNDER: f32 = 12.0;
const EDGE: f32 = 8.0;
/// From a point to a name at its side.
const NAME_BESIDE: f32 = 14.0;
/// Between two names, and from a name to a mark that is not its own.
const APART: f32 = 6.0;
/// The width of a name, at most.
const LONGEST: f32 = 220.0;
/// Of the depth that the marks span, how much nearer one has to be to take the place of a name that is read:
/// after a small turn, the names that were read still are.
const READ_AHEAD: f32 = 0.2;
/// The side of the squares in which what is near a name is looked for: there may be hundreds of marks.
const CELL: f32 = 64.0;

/// How long the arrow of a point is on the screen when it lies across the picture. It goes past the Z axis
/// that it is along, and has a head: it is told from that axis, and from a line that only says a place.
pub const ARROW: f32 = 44.0;
const SHAFT: f32 = 3.0;
/// The head, how long and how wide.
const HEAD: f32 = 12.0;
const BARB: f32 = 5.5;
/// What is around the arrow and its sign, on each side, for them to be seen on whatever is behind.
const AROUND: f32 = 1.5;
/// The way is seen as a sign, a ring that has a dot or a cross, under this length of the arrow on the screen.
/// The arrow is whole from the second length, and the two share the space between: no image has a stain.
const SIGN_UNTIL: f32 = 10.0;
const ARROW_FROM: f32 = 20.0;
/// The ring of the sign, its line, and the cross in it.
const SIGN: f32 = 30.0;
const SIGN_LINE: f32 = 2.0;
const CROSS: [f32; 2] = [7.0, 11.0];
/// The dot of a way that comes at the eye.
const SIGN_DOT: f32 = 4.0;

/// X, Y and Z, in the colours that every tool gives them. Not colours of the theme: the background of the
/// picture never changes.
const COLOURS: [u32; 3] = [0x00d9_3636, 0x003a_9a2f, 0x002f_6fe0];

/// What the view knows of them between two images.
#[derive(Default)]
pub struct Marking {
    /// Of the window: it holds from a model to the next, and is in no file.
    is_on: bool,
    /// How much of them is there.
    shown: f32,
    /// How much of the frames of those that hold something is there: they come with their list.
    pub held: f32,
    /// The object whose pivot is seen, which goes away after the choice, and how much of it is there.
    pivot: (Option<usize>, f32),
    /// The row of the point that is under the pointer, or was, and how much of its name is there.
    over: (Option<usize>, f32),
    /// Where a click takes a point, in the window: what is over the others comes last.
    spots: Vec<(Bounds<Pixels>, usize)>,
    /// The names that are read, or fade, by the row of their point.
    names: HashMap<usize, Named>,
    /// What they were laid out from: while it stays, or while the camera moves, each keeps its side.
    laid_from: Option<LaidFrom>,
    /// How large each name is, which nothing of the picture changes.
    rooms: HashMap<SharedString, Vec2>,
    #[cfg(test)]
    drawn: Drawn,
}

impl Marking {
    /// The model is not there any more: its objects and its rows are nothing in the next one.
    pub fn leave(&mut self) {
        self.pivot.0 = None;
        self.over.0 = None;
        self.spots.clear();
        self.names.clear();
        self.laid_from = None;
        self.rooms.clear();
    }

    pub fn is_on(&self) -> bool {
        self.is_on
    }

    /// The row of the point whose mark or name is there.
    fn at(&self, at: Point<Pixels>) -> Option<usize> {
        let mut spots = self.spots.iter().rev();
        spots
            .find(|(bounds, _)| bounds.contains(&at))
            .map(|(_, row)| *row)
    }
}

/// A name that is read, or fades.
struct Named {
    side: Side,
    /// Whether the last layout gave it its place. One that only the light or the pointer brings goes with
    /// them.
    is_laid: bool,
    there: Motion,
    /// The side it goes to once it has left this one: a name that jumps is read on the wrong mark.
    coming: Option<Side>,
}

/// Where a name is, around its point.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    Under,
    Over,
    Right,
    Left,
}

/// In the order they are tried: under first, as the eye looks for it.
const SIDES: [Side; 4] = [Side::Under, Side::Over, Side::Right, Side::Left];

/// Each mark with its name, where it is to the pixel, and the room of the picture.
#[derive(PartialEq)]
struct LaidFrom {
    marks: Vec<(usize, SharedString, [i32; 2])>,
    room: [i32; 2],
}

/// A mark that may have its name.
struct Nameable {
    row: usize,
    at: Vec2,
    /// Its dot, where it is beside its line on a rope.
    dot: Vec2,
    depth: f32,
    /// Whether it is lit or chosen.
    is_first: bool,
    room: Vec2,
    /// The side of its name, when it is read.
    was: Option<Side>,
}

/// What is already over the picture, in squares of it: a name is only tried against what is near it.
struct Taken {
    columns: usize,
    rows: usize,
    cells: Vec<Vec<Thing>>,
}

#[derive(Clone, Copy)]
enum Thing {
    Mark(usize, Vec2),
    /// Its two corners.
    Name(Vec2, Vec2),
}

impl Taken {
    fn new(room: Vec2) -> Self {
        let count = |length: f32| ((length / CELL).ceil() as usize).max(1);
        let (columns, rows) = (count(room.x), count(room.y));
        Self {
            columns,
            rows,
            cells: (0..columns * rows).map(|_| Vec::new()).collect(),
        }
    }

    /// The squares that a rectangle is over. What is out of the picture is in those of its edges.
    fn squares(&self, min: Vec2, max: Vec2) -> impl Iterator<Item = usize> + use<> {
        let cell = |at: f32, count: usize| ((at / CELL).floor().max(0.0) as usize).min(count - 1);
        let (columns, rows) = (self.columns, self.rows);
        let across = cell(min.x, columns)..=cell(max.x, columns);
        let down = cell(min.y, rows)..=cell(max.y, rows);
        down.flat_map(move |row| across.clone().map(move |column| row * columns + column))
    }

    fn add(&mut self, thing: Thing) {
        let (min, max) = match thing {
            Thing::Mark(_, at) => (at, at),
            Thing::Name(min, max) => (min, max),
        };
        for at in self.squares(min, max) {
            self.cells[at].push(thing);
        }
    }

    /// Whether a name of that row may be there: it covers no other name and no other mark.
    fn is_free(&self, row: usize, min: Vec2, max: Vec2) -> bool {
        let (min, max) = (min - APART, max + APART);
        let is_over = |thing: &Thing| match thing {
            Thing::Mark(of, at) => *of != row && at.cmpgt(min).all() && at.cmplt(max).all(),
            Thing::Name(low, high) => low.cmplt(max).all() && min.cmplt(*high).all(),
        };
        let mut near = self.squares(min, max).flat_map(|at| &self.cells[at]);
        !near.any(is_over)
    }
}

/// The middle of a name on that side of its point, in the room of the picture.
fn name_middle(at: Vec2, side: Side, half: Vec2, room: Vec2) -> Vec2 {
    let middle = at
        + match side {
            Side::Under => Vec2::Y * (NAME_UNDER + half.y),
            Side::Over => -Vec2::Y * (NAME_UNDER + half.y),
            Side::Right => Vec2::X * (NAME_BESIDE + half.x),
            Side::Left => -Vec2::X * (NAME_BESIDE + half.x),
        };
    let edge = half + EDGE;
    middle.min(room - edge).max(edge)
}

/// The first side of a mark where its name is free.
fn free_side(mark: &Nameable, taken: &Taken, room: Vec2) -> Option<Side> {
    let half = mark.room / 2.0;
    // A name that is read keeps its side while it is free.
    mark.was.into_iter().chain(SIDES).find(|side| {
        let middle = name_middle(mark.at, *side, half, room);
        taken.is_free(mark.row, middle - half, middle + half)
    })
}

/// The marks, then the names that are there already.
fn taken_by(marks: &[Nameable], names: impl Iterator<Item = (Vec2, Vec2)>, room: Vec2) -> Taken {
    let mut taken = Taken::new(room);
    for mark in marks {
        taken.add(Thing::Mark(mark.row, mark.at));
        if mark.dot != mark.at {
            taken.add(Thing::Mark(mark.row, mark.dot));
        }
    }
    for (min, max) in names {
        taken.add(Thing::Name(min, max));
    }
    taken
}

/// Where each name goes, one after the other: those that are lit, the one under the pointer, then the
/// nearest, one that is read being nearer by a share of what they span. One that has no room is not read,
/// but for the first two: they are under their points.
fn lay_out(marks: &[Nameable], pointed: Option<usize>, room: Vec2) -> HashMap<usize, Side> {
    let mut taken = taken_by(marks, std::iter::empty(), room);
    let rank = |mark: &Nameable| match (mark.is_first, pointed == Some(mark.row)) {
        (true, _) => 0,
        (false, true) => 1,
        (false, false) => 2,
    };
    let span =
        |(near, far): (f32, f32), mark: &Nameable| (near.min(mark.depth), far.max(mark.depth));
    let (near, far) = marks.iter().fold((f32::INFINITY, f32::NEG_INFINITY), span);
    let ahead = (far - near).max(0.0) * READ_AHEAD;
    let depth = |mark: &Nameable| match mark.was {
        Some(_) => mark.depth - ahead,
        None => mark.depth,
    };
    let mut order: Vec<&Nameable> = marks.iter().collect();
    order.sort_by(|one, other| {
        let by_rank = rank(one).cmp(&rank(other));
        by_rank.then(depth(one).total_cmp(&depth(other)))
    });
    let most = room.x * room.y * NAMES_COVER;
    let mut used = 0.0;
    let mut laid = HashMap::new();
    for mark in order {
        let area = mark.room.x * mark.room.y;
        let side = (used + area <= most).then(|| free_side(mark, &taken, room));
        let is_forced = rank(mark) < 2;
        let Some(side) = side.flatten().or(is_forced.then_some(Side::Under)) else {
            continue;
        };
        let half = mark.room / 2.0;
        let middle = name_middle(mark.at, side, half, room);
        taken.add(Thing::Name(middle - half, middle + half));
        used += area;
        laid.insert(mark.row, side);
    }
    laid
}

/// What was in the last image.
#[cfg(test)]
#[derive(Clone, Debug, Default)]
pub struct Drawn {
    pub points: Vec<DrawnPoint>,
    pub pivot: Option<Point<Pixels>>,
    /// The row of each volume that is outlined, with its edges that are in the picture, in the window.
    pub outlines: Vec<(usize, Vec<[Point<Pixels>; 2]>)>,
    /// Whether each frame is that of what is lit, in the order they are painted.
    pub frames: Vec<bool>,
}

#[cfg(test)]
#[derive(Clone, Debug)]
pub struct DrawnPoint {
    pub row: usize,
    /// None when it is not read.
    pub name: Option<String>,
    /// In the window, with the end of each of its axes. That of what holds a rope is on its line.
    pub at: Point<Pixels>,
    /// Where its dot is, which may be beside its line.
    pub dot: Point<Pixels>,
    pub axes: [Option<Point<Pixels>>; 3],
    /// None for a volume.
    pub face: Option<Face>,
    /// Whether it has the frame of what holds something.
    pub is_held: bool,
    /// Whether that frame is the one that is lit.
    pub is_lit: bool,
    /// Where its name is, when it is read.
    pub name_at: Option<Bounds<Pixels>>,
    /// How much of its name there is, while it comes or goes.
    pub name_shown: f32,
}

/// What shows the way a point faces.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Face {
    /// Where its end is in the window.
    Arrow(Point<Pixels>),
    /// A sign, for a way that is straight at the eye, or straight away from it.
    Toward,
    Away,
}

/// A place of the model, in pixels of the interface from the corner of the picture.
struct Mark {
    at: Vec2,
    /// The ends of its axes. None for one that goes behind the eye.
    axes: [Option<Vec2>; 3],
    /// How far from the eye it is.
    depth: f32,
    /// Which way it faces. None for a volume, and for a pivot.
    face: Option<Facing>,
}

/// A mark of this image, with what its name needs.
struct Marked {
    mark: Mark,
    row: usize,
    /// How much of it is there.
    there: f32,
    /// Where its frame is, which may be beside its dot on a rope.
    at: Vec2,
    /// Whether it is lit or chosen: its name comes first.
    is_first: bool,
    name: Option<SharedString>,
}

/// The +Z of a point, as the camera sees it.
#[derive(Clone, Copy, Debug)]
struct Facing {
    /// From the point to the end of its arrow, in pixels of the interface: ARROW of them at most, and fewer
    /// when it leans to the eye or away from it.
    across: Vec2,
    /// Whether it comes nearer to the eye.
    toward: bool,
}

impl Facing {
    /// What is drawn of it, with the point at `from` in the window.
    #[cfg(test)]
    fn drawn(self, from: Point<Pixels>) -> Face {
        match (self.arrow() >= 0.5, self.toward) {
            (true, _) => Face::Arrow(from + point(px(self.across.x), px(self.across.y))),
            (false, true) => Face::Toward,
            (false, false) => Face::Away,
        }
    }

    /// How much of it is an arrow, from 0 for a sign to 1.
    fn arrow(self) -> f32 {
        ((self.across.length() - SIGN_UNTIL) / (ARROW_FROM - SIGN_UNTIL)).clamp(0.0, 1.0)
    }
}

/// Where the +Z of a point goes, from its place and the way its matrix puts it: whatever the turn, the
/// mirror and the size of the matrix, it is ARROW pixels long.
fn facing(seen: &Seen, place: Vec3, z: Vec3) -> Option<Facing> {
    let along = z.try_normalize()?;
    let at = seen.at(place)?;
    let end = place + along * seen.metres(place, ARROW);
    // An end that is behind the eye is nowhere: the way comes straight at it.
    let across = seen.at(end).map_or(Vec2::ZERO, |end| end - at);
    Some(Facing {
        across,
        toward: seen.depth(end) < seen.depth(place),
    })
}

/// Placed in the window, ready to be painted.
pub struct Marks {
    points: Vec<Mark>,
    /// The points that hold something, each with whether it is lit, and how much of them is there.
    held: (Vec<(Vec2, bool)>, f32),
    /// The edges of the volumes that are in the picture, whether their points are or not.
    outlines: Vec<[Vec2; 2]>,
    pivot: Option<(Mark, f32)>,
    names: Vec<AnyElement>,
    hitboxes: Vec<Hitbox>,
    shown: f32,
    /// What may be painted of it.
    mask: Bounds<Pixels>,
}

impl ModelView {
    fn turn_marks(&mut self, cx: &mut Context<Self>) {
        self.marking.is_on = !self.marking.is_on;
        cx.notify();
    }

    /// Whether it was the key that shows them.
    pub(super) fn marks_key(&mut self, pressed: &Keystroke, cx: &mut Context<Self>) -> bool {
        let is_it = pressed.key == KEY && pressed.modifiers == Modifiers::shift();
        if is_it {
            self.turn_marks(cx);
        }
        is_it
    }

    /// In the bar.
    pub(super) fn marks_button(&self, cx: &mut Context<Self>) -> Droppable {
        let has_model = self.shown.is_some();
        let button = Button::choice("points", "Points", self.marking.is_on && has_model)
            .icon_only(true)
            .leading(Icon::Lucide("axis-3d"))
            .tooltip("Points and pivots (Shift P)")
            .disabled(!has_model)
            .on_click(cx.listener(|view, _, _, cx| view.turn_marks(cx)));
        let view = cx.weak_entity();
        let offered = Offered {
            id: "points",
            word: "Points",
            key: "Shift P".into(),
            is_on: Some(self.marking.is_on && has_model),
            why_not: (!has_model).then_some(NO_MODEL.into()),
            act: Rc::new(move |_: &mut Window, cx: &mut App| {
                // The view may be closed.
                let _ = view.update(cx, |view, cx| view.turn_marks(cx));
            }),
        };
        Droppable {
            offered,
            button: div().flex_none().child(button).into_any_element(),
            room: Room::Points,
        }
    }

    /// Whether a mark has its place over the picture.
    pub(super) fn can_be_marked(&self, cx: &App) -> bool {
        // They are where the model has its parts, which its pieces leave. By the time of this image: no other
        // one may come after it.
        let is_apart = self.breaking.is_apart(moment(cx).now);
        // Nothing is around what is compared, and a zone is chosen on the shape alone.
        self.shown.is_some() && !is_apart && !self.comparing.is_on() && !self.choosing.is_open()
    }

    /// Says, before each image, how much of them is there.
    pub(super) fn settle_marks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_apart = self.breaking.is_apart(moment(cx).now);
        let is_there = self.marking.is_on && self.can_be_marked(cx);
        let on = self.parts.on().filter(|_| !is_apart);
        let object = on.and_then(|row| self.parts.tree().object_of(row));
        let over = self.marking.at(window.mouse_position());
        let marking = &mut self.marking;
        marking.pivot.0 = object.or(marking.pivot.0);
        marking.over.0 = over.or(marking.over.0);
        marking.shown = fade("marks-there", is_there, HOVER, window, cx);
        marking.pivot.1 = fade("pivot-there", object.is_some(), HOVER, window, cx);
        marking.over.1 = fade("mark-over", over.is_some(), HOVER, window, cx);
    }

    /// The pointer moved over the picture. An image is only drawn when it comes on a point, or leaves it.
    pub(super) fn hover_mark(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let was_over = self.marking.over.0.filter(|_| self.marking.over.1 > 0.0);
        if self.marking.at(at) != was_over {
            cx.notify();
        }
    }

    /// The row of the point that a click there is for.
    pub(super) fn mark_at(&self, at: Point<Pixels>) -> Option<usize> {
        self.marking.at(at)
    }

    /// The picture as what is over it falls in it, and what may be painted of it.
    pub(super) fn seen_over(
        &self,
        bounds: Bounds<Pixels>,
        window: &Window,
    ) -> (Seen, Bounds<Pixels>) {
        let (camera, across) = self.pose.seen(self.now);
        let cut = self.cut();
        let across = across + cut.map_or(0.0, |cut| cut.host);
        let taken = self.taken(window);
        let seen = Seen::new(&Framing::new((camera, across), bounds.size, taken));
        // The model only has the columns that it does not leave to another one.
        let last = cut.map_or(1.0, |cut| cut.line);
        let mask = Bounds {
            origin: bounds.origin,
            size: size(bounds.size.width * last, bounds.size.height),
        };
        (seen, mask)
    }

    /// Lays them out over a picture that is there in the window.
    pub(super) fn lay_marks(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Marks> {
        self.marking.spots.clear();
        #[cfg(test)]
        {
            self.marking.drawn = Drawn::default();
        }
        // They are where the moment of this image puts the parts, not the one of the image before.
        self.pose_card();
        let (shown, held) = (self.marking.shown, self.marking.held);
        let model = self.shown.as_ref().filter(|_| shown.max(held) > 0.0)?;
        self.card.as_ref().filter(|card| card.has(model.id()))?;
        let read = model.read.as_ref()?.model.clone();

        let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let (seen, mask) = self.seen_over(bounds, window);
        let last = f32::from(mask.size.width);
        // What the panel covers is not under the pointer.
        let free = last.min(width - self.taken(window));
        let growth = self.growth(self.now);
        let grown = |place: Vec3| growth.to + (place - growth.from) * growth.by;
        // A part that a movement moved is where the picture shows it.
        let (card, id) = (self.card.as_ref(), model.id());
        let world_of = |object: usize, part: &Part| {
            let moved = card.and_then(|card| card.moved(id, object));
            moved.unwrap_or(part.world)
        };
        let mark = |object: usize| {
            let part = read.parts.get(object)?;
            let world = world_of(object, part);
            let place = grown(world.w_axis.truncate());
            let at = seen.at(place)?;
            let is_in = at.cmpge(Vec2::ZERO).all() && at.x <= last && at.y <= height;
            let long = seen.metres(place, AXIS);
            let axes = [world.x_axis, world.y_axis, world.z_axis].map(|axis| {
                let along = axis.truncate().try_normalize()?;
                seen.at(place + along * long)
            });
            let depth = seen.depth(place);
            is_in.then_some(Mark {
                at,
                axes,
                depth,
                face: None,
            })
        };
        let outline = |object: usize, part: &Part, left: &mut usize| {
            let world = world_of(object, part);
            let mut edges = Vec::new();
            if let Some(volume) = &part.volume {
                // Those of a shape are found once, when it is made: their number is bounded, and so is
                // that of all the shapes of a picture.
                let own = volume.outline();
                let own = match left.checked_sub(own.len()) {
                    Some(now) => {
                        *left = now;
                        own
                    }
                    None => volume.box_outline(),
                };
                let at = |end: Vec3| grown(world.transform_point3(end));
                for [from, to] in own.iter() {
                    edges.extend(seen.line(at(*from), at(*to)));
                }
            }
            edges
        };
        let mut left = MOST_OUTLINED;

        let tree = self.parts.tree().clone();
        let looks = self.trials.looks();
        let (pivot, over) = (self.marking.pivot, self.marking.over);
        let lit = self.lit_point();
        let chosen = self.parts.on().and_then(|row| tree.object_of(row));
        let in_window = |at: Vec2| bounds.origin + point(px(at.x), px(at.y));
        // Of all the points, and not of those in the picture: a name does not change as others leave it.
        let mut counted: HashMap<SharedString, usize> = HashMap::new();
        for row in tree.points() {
            if let Some(part) = tree.get(*row) {
                *counted.entry(part.read_shortly()).or_default() += 1;
            }
        }
        let name_of_row = |row: usize| {
            let name = tree.get(row)?.read_shortly();
            let is_twice = counted.get(&name).is_some_and(|count| *count > 1);
            let whose = tree.whose(row).filter(|_| is_twice);
            Some(match whose {
                Some(whose) => SharedString::from(format!("{name} · {}", whose.name)),
                None => name,
            })
        };
        let mut points: Vec<Marked> = Vec::new();
        let mut frames: Vec<(Vec2, bool)> = Vec::new();
        let mut outlines = Vec::new();
        for row in tree.points() {
            let Some(object) = tree.object_of(*row) else {
                continue;
            };
            let Some(part) = read.parts.get(object) else {
                continue;
            };
            // What a file has of an object may not be read: it is no point.
            let is_point = part.mesh.is_none();
            let is_hidden = looks.is_some_and(|looks| looks.hides(object))
                || !self.lonely.sees(*row, |row, of| tree.is_in(row, of));
            let fixing = self.fixing_marked(object).filter(|_| held > 0.0);
            let is_held = fixing.is_some();
            if !is_point || is_hidden || (shown <= 0.0 && !is_held) {
                continue;
            }
            // Its edges are drawn on their own: a large volume may cross the picture far from its
            // point. They take no room of the names, and no click.
            let edges = match shown > 0.0 {
                true => outline(object, part, &mut left),
                false => Vec::new(),
            };
            #[cfg(test)]
            {
                let drawn: Vec<_> = edges.iter().map(|edge| edge.map(in_window)).collect();
                if !drawn.is_empty() {
                    self.marking.drawn.outlines.push((*row, drawn));
                }
            }
            outlines.extend(edges);
            let Some(mut mark) = mark(object) else {
                continue;
            };
            // A volume is a place and a size: no way is its own.
            if part.volume.is_none() {
                let world = world_of(object, part);
                let place = grown(world.w_axis.truncate());
                mark.face = facing(&seen, place, world.z_axis.truncate());
            }
            // What holds a rope is at its place on the line of it: the point may be beside.
            let on_rope = fixing.and_then(|at| self.place_on_rope(at));
            let on_rope = on_rope.and_then(|(rope, place)| {
                let world = world_of(rope, read.parts.get(rope)?);
                seen.at(grown(world.transform_point3(place)))
            });
            let at = on_rope.unwrap_or(mark.at);
            let is_lit = is_held && lit == Some(object);
            if is_held {
                frames.push((at, is_lit));
            }
            points.push(Marked {
                mark,
                row: *row,
                there: if is_held { shown.max(held) } else { shown },
                at,
                is_first: lit == Some(object) || chosen == Some(object),
                name: name_of_row(*row),
            });
        }
        // The one that is lit is over the others.
        frames.sort_by_key(|(_, is_lit)| *is_lit);
        #[cfg(test)]
        {
            self.marking.drawn.frames = frames.iter().map(|(_, is_lit)| *is_lit).collect();
        }
        // The nearest one is over the others.
        points.sort_by(|one, other| other.mark.depth.total_cmp(&one.mark.depth));
        let is_seen = shown > 0.0 && pivot.1 > 0.0;
        let pivot = pivot.0.filter(|_| is_seen).and_then(mark);
        let pivot = pivot.map(|mark| (mark, self.marking.pivot.1));

        let room = Vec2::new(free, height);
        let pointed = over.0.filter(|_| over.1 > 0.0);
        // While a hand or a glide moves the camera, or a hand or a setting that plays moves the parts, a name
        // that jumps from a side to another at each image would be worse than one that is not read.
        let is_played = self.is_setting_moved() || self.is_motion_played();
        let is_held = self.hand.is_holding() || self.is_piece_held() || is_played;
        let is_still = !is_held && !self.pose.is_moving(self.now);
        let now = moment(cx);
        self.settle_names(&points, (pointed, is_still), room, window, cx);

        // A part takes what another one had: the points are not for that.
        let is_taken = !self.giving.is_taking();
        let (mut names, mut of_names, mut of_marks) = (Vec::new(), Vec::new(), Vec::new());
        let any = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        for one in &points {
            // With the points, the dot of what holds a rope takes a click too, where it is beside the line.
            let dot = Some(one.mark.at).filter(|dot| shown > 0.0 && *dot != one.at);
            let spots = [Some(one.at), dot].into_iter().flatten();
            for spot in spots.filter(|spot| spot.x <= free && is_taken) {
                let around = size(px(REACH * 2.0), px(REACH * 2.0));
                of_marks.push((Bounds::centered_at(in_window(spot), around), one.row));
            }
            let named = self.marking.names.get(&one.row);
            let named = named.map(|named| (named.side, named.there.value(now.now) * one.there));
            let named = one.name.clone().zip(named.filter(|(_, by)| *by > 0.0));
            let mut name_at = None;
            if let Some((name, (side, by))) = &named {
                let mut name = name_of(name.clone(), cx).opacity(*by).into_any_element();
                let bounds = name.layout_as_root(any, window, cx);
                let half = Vec2::new(bounds.width.into(), bounds.height.into()) / 2.0;
                let middle = name_middle(one.at, *side, half, room);
                let origin = in_window(middle - half);
                window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
                    name.prepaint_at(origin, window, cx);
                });
                let bounds = Bounds::new(origin, bounds);
                name_at = Some(bounds);
                // Those that the light or the pointer brings are over the others.
                let is_front = one.is_first || pointed == Some(one.row);
                names.push((is_front, name, (bounds, one.row)));
            }
            #[cfg(test)]
            self.marking.drawn.points.push(DrawnPoint {
                row: one.row,
                name_shown: named.as_ref().map_or(0.0, |(_, (_, by))| *by),
                name: named.map(|(name, _)| name.to_string()),
                name_at,
                at: in_window(one.at),
                dot: in_window(one.mark.at),
                axes: one.mark.axes.map(|end| end.map(in_window)),
                face: one.mark.face.map(|face| face.drawn(in_window(one.mark.at))),
                is_held: frames.iter().any(|(place, _)| *place == one.at),
                is_lit: frames
                    .iter()
                    .any(|(place, is_lit)| *place == one.at && *is_lit),
            });
            #[cfg(not(test))]
            let _ = name_at;
        }
        names.sort_by_key(|(is_front, ..)| *is_front);
        if is_taken {
            of_names.extend(names.iter().map(|(_, _, spot)| *spot));
        }
        let names: Vec<AnyElement> = names.into_iter().map(|(_, name, _)| name).collect();
        #[cfg(test)]
        {
            self.marking.drawn.pivot = pivot.as_ref().map(|(mark, _)| in_window(mark.at));
        }
        of_names.extend(of_marks);
        self.marking.spots = of_names;
        let hitboxes = window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
            let spots = self.marking.spots.iter();
            // What is done on the picture is done there too.
            spots
                .map(|(spot, _)| window.insert_hitbox(*spot, HitboxBehavior::Normal))
                .collect()
        });
        // Those that only hold something have their frame, and nothing else.
        points.retain(|_| shown > 0.0);
        Some(Marks {
            points: points.into_iter().map(|one| one.mark).collect(),
            held: (frames, held),
            outlines,
            pivot,
            names,
            hitboxes,
            shown,
            mask,
        })
    }

    /// Which names are read, and on which side of their points: laid out anew once the camera rests and
    /// the marks are not where they were, kept while it moves. What the light or the pointer brings and
    /// is not read comes at once, over the others.
    fn settle_names(
        &mut self,
        points: &[Marked],
        (pointed, is_still): (Option<usize>, bool),
        room: Vec2,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = moment(cx);
        let marking = &mut self.marking;
        // A name whose mark left the picture goes with it.
        let rows: HashMap<usize, &Marked> = points.iter().map(|one| (one.row, one)).collect();
        marking.names.retain(|row, _| rows.contains_key(row));
        let to_pixels = |at: Vec2| [at.x.round() as i32, at.y.round() as i32];
        let marks = points.iter().filter_map(|one| {
            let name = one.name.clone()?;
            Some((one.row, name, to_pixels(one.at)))
        });
        let from = LaidFrom {
            marks: marks.collect(),
            room: to_pixels(room),
        };
        let mut nameable = |rooms: &mut HashMap<SharedString, Vec2>, window: &mut Window| {
            let named = points
                .iter()
                .filter_map(|one| Some((one, one.name.as_ref()?)));
            let named = named.map(|(one, name)| Nameable {
                row: one.row,
                at: one.at,
                dot: one.mark.at,
                depth: one.mark.depth,
                is_first: one.is_first,
                room: room_of(rooms, name, window, cx),
                was: None,
            });
            named.collect::<Vec<_>>()
        };
        let show = |named: &mut Named, on: bool, over| {
            let to = if on { 1.0 } else { 0.0 };
            if named.there.target() != to {
                named.there.animate(to, over, at.now, at.is_calm);
            }
        };
        if is_still && marking.laid_from.as_ref() != Some(&from) {
            let mut marks = nameable(&mut marking.rooms, window);
            for mark in &mut marks {
                let named = marking.names.get(&mark.row);
                let named = named.filter(|named| named.is_laid && named.there.value(at.now) > 0.0);
                mark.was = named.map(|named| named.coming.unwrap_or(named.side));
            }
            let laid = lay_out(&marks, pointed, room);
            for (row, named) in &mut marking.names {
                let is_laid = laid.contains_key(row);
                named.is_laid = is_laid;
                named.coming = None;
                show(named, is_laid, PANEL);
            }
            for (row, side) in laid {
                let named = marking.names.entry(row).or_insert_with(|| Named {
                    side,
                    is_laid: true,
                    there: Motion::settled(0.0),
                    coming: None,
                });
                match named.side != side && named.there.value(at.now) > 0.0 {
                    // It leaves, then comes.
                    true => {
                        named.coming = Some(side);
                        show(named, false, HOVER);
                    }
                    false => {
                        named.side = side;
                        show(named, true, PANEL);
                    }
                }
            }
            marking.laid_from = Some(from);
        }
        for named in marking.names.values_mut() {
            if named.coming.is_some() && named.there.value(at.now) <= 0.0 {
                named.side = named.coming.take().unwrap_or(named.side);
                show(named, true, HOVER);
            }
        }

        let is_brought = |one: &&Marked| one.is_first || pointed == Some(one.row);
        let brought: Vec<usize> = points
            .iter()
            .filter(is_brought)
            .map(|one| one.row)
            .collect();
        let is_read = |named: &Named| named.there.target() > 0.0;
        let coming = brought.iter().copied().filter(|row| {
            let is_named = rows[row].name.is_some();
            is_named && !marking.names.get(row).is_some_and(is_read)
        });
        let coming: Vec<usize> = coming.collect();
        if !coming.is_empty() {
            let marks = nameable(&mut marking.rooms, window);
            let by_row: HashMap<usize, &Nameable> =
                marks.iter().map(|mark| (mark.row, mark)).collect();
            let corners = |mark: &Nameable, side: Side| {
                let half = mark.room / 2.0;
                let middle = name_middle(mark.at, side, half, room);
                (middle - half, middle + half)
            };
            let read = marking.names.iter().filter(|(_, named)| is_read(named));
            let read = read.filter_map(|(row, named)| Some(corners(*by_row.get(row)?, named.side)));
            let mut taken = taken_by(&marks, read, room);
            for row in coming {
                let Some(&mark) = by_row.get(&row) else {
                    continue;
                };
                let side = free_side(mark, &taken, room).unwrap_or(Side::Under);
                let (min, max) = corners(mark, side);
                taken.add(Thing::Name(min, max));
                let named = marking.names.entry(row).or_insert_with(|| Named {
                    side,
                    is_laid: false,
                    there: Motion::settled(0.0),
                    coming: None,
                });
                (named.side, named.coming) = (side, None);
                show(named, true, HOVER);
            }
        }
        // What only the light or the pointer brought goes with them.
        for (row, named) in &mut marking.names {
            if !named.is_laid && !brought.contains(row) {
                show(named, false, HOVER);
            }
        }
        marking
            .names
            .retain(|_, named| is_read(&*named) || named.there.value(at.now) > 0.0);
        if marking
            .names
            .values()
            .any(|named| named.there.is_running(at.now))
        {
            window.request_animation_frame();
        }
    }

    #[cfg(test)]
    pub fn marks(&self) -> &Drawn {
        &self.marking.drawn
    }
}

/// How large a name is: the same text always is.
fn room_of(
    rooms: &mut HashMap<SharedString, Vec2>,
    name: &SharedString,
    window: &mut Window,
    cx: &mut App,
) -> Vec2 {
    if let Some(room) = rooms.get(name) {
        return *room;
    }
    let mut element = name_of(name.clone(), cx).into_any_element();
    let any = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
    let room = element.layout_as_root(any, window, cx);
    let room = Vec2::new(room.width.into(), room.height.into());
    rooms.insert(name.clone(), room);
    room
}

fn name_of(name: SharedString, cx: &App) -> Div {
    let colors = palette(cx);
    div()
        .max_w(px(LONGEST))
        .px(px(7.0))
        .py(px(1.0))
        .rounded(radius::PILL)
        .bg(colors.card)
        .border_1()
        .border_color(colors.line2)
        .ui_text()
        .text_size(px(11.5))
        .text_color(colors.text)
        .child(div().truncate().child(name))
}

impl Marks {
    pub fn paint(mut self, picture: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let mask = ContentMask { bounds: self.mask };
        window.with_content_mask(Some(mask), |window| {
            // Under the points: one that is chosen keeps its dot, in its ring.
            if let Some((mark, shown)) = self.pivot.take() {
                let shown = shown * self.shown;
                let at = picture.origin + point(px(mark.at.x), px(mark.at.y));
                axes(&[mark], shown, picture.origin, window);
                ring(at, RING + 3.0, 4.5, white().opacity(0.9 * shown), window);
                ring(at, RING, 1.5, black().opacity(shown), window);
            }
            outlines(&self.outlines, self.shown, picture.origin, window, cx);
            // The axes are over the arrow that goes along one of them.
            faces(&self.points, self.shown, picture.origin, window, cx);
            axes(&self.points, self.shown, picture.origin, window);
            let (frames, held) = &self.held;
            for (at, is_lit) in frames {
                let at = picture.origin + point(px(at.x), px(at.y));
                frame(at, *is_lit, *held, window, cx);
            }
            for mark in &self.points {
                let at = picture.origin + point(px(mark.at.x), px(mark.at.y));
                disc(at, DOT + 3.0, white().opacity(0.9 * self.shown), window);
                disc(at, DOT, black().opacity(self.shown), window);
                // A way that comes at the eye has the dot of its sign in the one of the point.
                if let Some(face) = mark.face.filter(|face| face.toward) {
                    let by = (1.0 - face.arrow()) * self.shown;
                    disc(at, SIGN_DOT, palette(cx).acc.opacity(by), window);
                }
            }
            for name in &mut self.names {
                name.paint(window, cx);
            }
            for hitbox in &self.hitboxes {
                window.set_cursor_style(CursorStyle::PointingHand, hitbox);
            }
        });
    }
}

/// The way that each point faces: an arrow, or, while it comes at the eye or goes straight away from it, a
/// ring with a cross in it for the one and with the dot of the point for the other.
fn faces(marks: &[Mark], shown: f32, from: Point<Pixels>, window: &mut Window, cx: &App) {
    let colors = palette(cx);
    // Those that are whole are one set of lines for the window: there may be hundreds of points.
    let mut whole = Arrows::default();
    for mark in marks {
        let Some(face) = mark.face else { continue };
        let at = from + point(px(mark.at.x), px(mark.at.y));
        let arrow = face.arrow();
        if arrow >= 1.0 {
            whole.add(at, face.across);
        } else if arrow > 0.0 {
            let mut one = Arrows::default();
            one.add(at, face.across);
            one.paint(shown * arrow, window, cx);
        }
        let sign = (1.0 - arrow) * shown;
        if sign > 0.0 {
            ring(
                at,
                SIGN + 2.0 * AROUND,
                SIGN_LINE + 2.0 * AROUND,
                colors.bg.opacity(0.8 * sign),
                window,
            );
            ring(at, SIGN, SIGN_LINE, colors.acc.opacity(sign), window);
            if !face.toward {
                cross(at, sign, window, cx);
            }
        }
    }
    whole.paint(shown, window, cx);
}

/// The two strokes of the cross of a way that goes straight away.
fn cross(at: Point<Pixels>, shown: f32, window: &mut Window, cx: &App) {
    let colors = palette(cx);
    let [near, far] = CROSS.map(|length| length * std::f32::consts::FRAC_1_SQRT_2);
    let mut stroke = |width: f32, color: Hsla| {
        let mut path = PathBuilder::stroke(px(width));
        for side in [Vec2::new(1.0, 1.0), Vec2::new(1.0, -1.0)] {
            for sign in [1.0, -1.0] {
                let (start, end) = (side * near * sign, side * far * sign);
                path.move_to(at + point(px(start.x), px(start.y)));
                path.line_to(at + point(px(end.x), px(end.y)));
            }
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    };
    stroke(SIGN_LINE + 2.0 * AROUND, colors.bg.opacity(0.8 * shown));
    stroke(SIGN_LINE, colors.acc.opacity(shown));
}

/// The arrows of several points: their shafts and their heads, each with what is around it.
#[derive(Default)]
struct Arrows {
    /// The shafts, then the sides of the heads.
    lines: Vec<[Point<Pixels>; 2]>,
    heads: Vec<[Point<Pixels>; 3]>,
}

impl Arrows {
    /// An arrow from a point, to the end that `across` says.
    fn add(&mut self, at: Point<Pixels>, across: Vec2) {
        let length = across.length();
        let way = across / length;
        let side = way.perp();
        let head = HEAD.min(length * 0.6);
        let to = |by: Vec2| at + point(px(by.x), px(by.y));
        let base = across - way * head;
        // The shaft goes a little into the head, which is a point of its own at the end.
        self.lines.push([at, to(base + way)]);
        let wide = side * BARB * head / HEAD;
        self.heads
            .push([to(across), to(base + wide), to(base - wide)]);
    }

    fn paint(&self, shown: f32, window: &mut Window, cx: &App) {
        let colors = palette(cx);
        // What is around the whole of them, then each of them.
        let mut stroke = |width: f32, color: Hsla| {
            let mut path = PathBuilder::stroke(px(width));
            for [start, end] in &self.lines {
                path.move_to(*start);
                path.line_to(*end);
            }
            for [tip, one, other] in &self.heads {
                path.move_to(*tip);
                path.line_to(*one);
                path.line_to(*other);
                path.close();
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        };
        if self.lines.is_empty() {
            return;
        }
        stroke(SHAFT + 2.0 * AROUND, colors.bg.opacity(0.8 * shown));
        let mut fill = PathBuilder::fill();
        for [tip, one, other] in &self.heads {
            fill.move_to(*tip);
            fill.line_to(*one);
            fill.line_to(*other);
            fill.close();
        }
        let mut shaft = PathBuilder::stroke(px(SHAFT));
        for [start, end] in &self.lines {
            shaft.move_to(*start);
            shaft.line_to(*end);
        }
        for (path, color) in [(shaft, colors.acc), (fill, colors.acc)] {
            if let Ok(path) = path.build() {
                window.paint_path(path, color.opacity(shown));
            }
        }
    }
}

/// One quiet line for all of them, under the axes.
fn outlines(edges: &[[Vec2; 2]], shown: f32, from: Point<Pixels>, window: &mut Window, cx: &App) {
    let mut path = PathBuilder::stroke(px(OUTLINE));
    for [start, end] in edges {
        path.move_to(from + point(px(start.x), px(start.y)));
        path.line_to(from + point(px(end.x), px(end.y)));
    }
    if let Some(path) = path.build().ok().filter(|_| !edges.is_empty()) {
        window.paint_path(path, palette(cx).mute.opacity(shown));
    }
}

/// All those of one colour are one line for the window: there may be hundreds of points.
fn axes(marks: &[Mark], shown: f32, from: Point<Pixels>, window: &mut Window) {
    let mut stroke = |only: Option<usize>, width: f32, color: Hsla| {
        let mut path = PathBuilder::stroke(px(width));
        let mut is_empty = true;
        for mark in marks {
            for (axis, end) in mark.axes.iter().enumerate() {
                let Some(end) = end.filter(|_| only.is_none_or(|only| only == axis)) else {
                    continue;
                };
                path.move_to(from + point(px(mark.at.x), px(mark.at.y)));
                path.line_to(from + point(px(end.x), px(end.y)));
                is_empty = false;
            }
        }
        // A line without a length is not one.
        if let Some(path) = path.build().ok().filter(|_| !is_empty) {
            window.paint_path(path, color);
        }
    };
    stroke(None, HALO, white().opacity(0.6 * shown));
    for (axis, color) in COLOURS.into_iter().enumerate() {
        stroke(Some(axis), LINE, Hsla::from(rgb(color)).opacity(shown));
    }
}

/// What fills the frame of a point that holds something, and its line. The dot of the point hides most of the fill:
/// the line has the colour of what is lit too.
fn colours_of_frame(is_lit: bool, lit: Hsla) -> [Hsla; 2] {
    match is_lit {
        true => [lit, lit],
        false => [transparent_black(), black()],
    }
}

/// Around a point that holds something: square, where all that is around the others is round. It is filled for
/// the one that is lit.
fn frame(at: Point<Pixels>, is_lit: bool, shown: f32, window: &mut Window, cx: &App) {
    let mut square = |wide: f32, thick: f32, fill: Hsla, color: Hsla| {
        window.paint_quad(quad(
            Bounds::centered_at(at, size(px(wide), px(wide))),
            px(2.0),
            fill,
            px(thick),
            color,
            BorderStyle::default(),
        ));
    };
    let colours = colours_of_frame(is_lit, palette(cx).acc);
    let [fill, line] = colours.map(|colour| colour.opacity(shown));
    square(FRAME + 3.0, 5.0, fill, white().opacity(0.9 * shown));
    square(FRAME, 2.0, fill, line);
}

fn disc(at: Point<Pixels>, wide: f32, color: Hsla, window: &mut Window) {
    ring(at, wide, wide / 2.0, color, window);
}

fn ring(at: Point<Pixels>, wide: f32, thick: f32, color: Hsla, window: &mut Window) {
    window.paint_quad(quad(
        Bounds::centered_at(at, size(px(wide), px(wide))),
        px(wide / 2.0),
        transparent_black(),
        px(thick),
        color,
        BorderStyle::default(),
    ));
}

#[cfg(test)]
mod tests {
    use kassets_core::glam::{Mat4, Quat};
    use kassets_core::model;
    use kassets_render::{Camera, View};

    use super::*;

    /// From the right of a model, where the Z of the model goes across the picture.
    fn from_the_right() -> Seen {
        let bounds = model::Bounds {
            min: Vec3::splat(-0.5),
            max: Vec3::splat(0.5),
        };
        let camera = Camera::named(View::Right, &bounds, 1.5);
        let picture = size(px(900.0), px(600.0));
        Seen::new(&Framing::new((camera, 0.0), picture, 0.0))
    }

    #[test]
    fn the_frame_that_is_lit_is_told_by_its_line() {
        let lit = Hsla::from(rgb(0x0026_5c96));
        assert_eq!(colours_of_frame(true, lit), [lit, lit]);
        let [fill, line] = colours_of_frame(false, lit);
        assert!(fill.a == 0.0 && line != lit);
    }

    #[test]
    fn the_arrow_of_a_point_keeps_its_size_whatever_its_matrix() {
        let seen = from_the_right();
        let place = Vec3::new(0.1, 0.2, -0.1);
        let size_of = |matrix: Mat4| {
            let face = facing(&seen, place, matrix.z_axis.truncate()).expect("a way");
            (face.across, face.toward)
        };
        let (plain, _) = size_of(Mat4::IDENTITY);
        assert!((plain.length() - ARROW).abs() < 0.01, "{plain}");
        // As large as a room, or as small as a screw.
        for scale in [0.001, 3.0, 400.0] {
            let (across, _) = size_of(Mat4::from_scale(Vec3::splat(scale)));
            assert!((across - plain).length() < 0.01, "{scale}: {across}");
        }
        // Mirrored along X, its +Z stays. Along Z, it is where the matrix puts it.
        let (across, _) = size_of(Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)));
        assert!((across - plain).length() < 0.01, "{across}");
        let (across, _) = size_of(Mat4::from_scale(Vec3::new(2.0, 2.0, -2.0)));
        assert!((across + plain).length() < 0.01, "{across}");
        // Turned, and not across the picture any more: it comes at the eye, and is a sign.
        let turned = Mat4::from_quat(Quat::from_rotation_y(90.0_f32.to_radians()));
        let (across, toward) = size_of(turned);
        assert!(across.length() < SIGN_UNTIL && toward, "{across}");
        let (across, toward) = size_of(turned * Mat4::from_scale(Vec3::new(1.0, 1.0, -1.0)));
        assert!(across.length() < SIGN_UNTIL && !toward, "{across}");
        // Without a size, it has no way.
        assert!(facing(&seen, place, Vec3::ZERO).is_none());
    }
}
