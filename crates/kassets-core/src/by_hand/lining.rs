//! What a piece lines up with while a hand moves it: the nearest side or middle of what is near, along
//! each of the two axes of the ground.
//!
//! Two that are turned alike are lined up by their own axes, and any others by the boxes around them, along
//! those of the model. A side goes with a side and a middle with a middle. What is under the piece holds it:
//! it is not what it lines up with. Several that are chosen line up as one, by the box around them all, and
//! what is under the one that leads holds them.

use std::sync::Arc;

use glam::{DMat3, DVec3, Mat4};

use super::Piece;
use super::carrying::{LET, LOOKS, Load, Taken, Thing, things};
use super::sliding::{Trees, Worlds};
use super::standing::Placer;
use super::writing::to_millimetre;
use crate::Model;
use crate::apart::gap;

/// Nearer than this, in metres, something is near.
const NEAR: f64 = 3.0;

/// Two that are turned by less than this from each other, in degrees, are turned alike: a turn is written
/// to a tenth.
const ALIKE: f64 = 0.01;

/// The most that the axis of a thing goes up or down, for its length, when that thing stands upright.
const LEVEL: f64 = 1e-4;

/// Two ways that differ by less than this, in metres, are as long: the nearest thing is then taken.
const SAME: f64 = 1e-4;

/// How far a thing goes along each of the two axes of the ground: from where to where.
type Sides = [[f64; 2]; 2];

/// What is around a piece that a hand moves.
pub struct Near {
    model: Arc<Model>,
    /// Where the text says that the piece is, and from a way in the model to the same one there, then the
    /// other way.
    at: [f64; 3],
    back: DMat3,
    forth: DMat3,
    /// The box around the piece and the others that are chosen, its own axes on the ground, and how far they
    /// go along them. No axes when they are those of the model, or when it leans.
    bounds: [DVec3; 2],
    own: Option<([DVec3; 2], Sides)>,
    /// The middle of the foot of the piece alone: what is under that holds it.
    foot: DVec3,
    /// How deep the piece is in that.
    depth: f64,
    others: Vec<Other>,
}

struct Other {
    /// The part that names it.
    part: usize,
    bounds: [DVec3; 2],
    /// How far it goes along the own axes of the piece, when it is turned alike.
    alike: Option<Sides>,
}

/// Where a piece goes once it is lined up.
#[derive(Clone, Debug, PartialEq)]
pub struct LinedUp {
    /// As the text says it, to the millimetre.
    pub at: [f64; 3],
    /// What it is lined up with along each of the two axes, when there is something.
    pub lines: [Option<Line>; 2],
}

/// The line that is drawn between a piece and what it is lined up with, at the height of its foot, or where it
/// comes out of what it is sunk in.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The path of what it is lined up with.
    pub key: String,
    /// In the model, from the piece to the other one. When they are side by side, it goes along what they
    /// have in common.
    pub from: DVec3,
    pub to: DVec3,
    /// How far they are from each other along it, in metres: nothing when they are side by side.
    pub far: f64,
}

/// The shortest way that lines a piece up along one axis.
#[derive(Clone, Copy)]
struct Found {
    by: f64,
    /// Where the line is on that axis.
    to: f64,
    /// How far the other one is.
    far: f64,
    other: usize,
}

impl Near {
    /// What goes with what is taken, as [`Load::new`] finds it, and what else is around it: all that
    /// the model shows is gathered once for both. `placer` is of the model of the trees, and `worlds` are
    /// where all is with `pieces`. It is made again once the piece is turned. None for what is no piece that
    /// a hand can move. Nothing is around one that shows nothing.
    pub fn with_load<'a>(
        trees: &Trees,
        placer: &Placer,
        (pieces, worlds): (&[Piece], &Worlds),
        taken: impl Into<Taken<'a>>,
    ) -> Option<(Load, Option<Self>)> {
        let taken = taken.into();
        let all = things(trees, placer, worlds);
        let load = Load::among(&all, LOOKS, trees, placer, pieces, taken)?;
        let near = Self::among(&all.0, trees, placer, (pieces, taken.key), &load);
        Some((load, near))
    }

    fn among(
        things: &[Thing],
        trees: &Trees,
        placer: &Placer,
        (pieces, key): (&[Piece], &str),
        load: &Load,
    ) -> Option<Self> {
        let (piece, at) = placer.at(key, pieces)?;
        let back = placer.way_back(piece)?;
        let held = things.iter().find(|it| it.part == piece)?;
        let [min, max] = held.bounds;
        let turn = turn_of(held.world);
        let axes = turn.filter(|turn| *turn != 0.0).map(|turn| {
            let turn = DMat3::from_rotation_y(turn.to_radians());
            [turn.x_axis, turn.z_axis]
        });
        let sides = |things: &[&Thing], axes: [DVec3; 2]| {
            axes.map(|way| {
                let reach = |way: DVec3| {
                    let shown = things.iter().flat_map(|thing| thing.shown.iter());
                    let all = shown.map(|part| trees.reach(part, way));
                    all.fold(f64::NEG_INFINITY, f64::max)
                };
                [-reach(-way), reach(way)]
            })
        };
        let chosen = things.iter();
        let chosen = chosen.filter(|it| it.part == piece || load.is_chosen(it.part));
        let chosen: Vec<&Thing> = chosen.collect();
        let others = things.iter();
        let others = others.filter(|it| it.part != piece && !load.holds(it.part));
        let others = others.map(|it| {
            let both = turn.zip(turn_of(it.world));
            let is_alike = both.is_some_and(|(one, other)| (one - other).abs() < ALIKE);
            Other {
                part: it.part,
                bounds: it.bounds,
                alike: axes.filter(|_| is_alike).map(|axes| sides(&[it], axes)),
            }
        });
        Some(Self {
            model: trees.model().clone(),
            at,
            back,
            forth: back.inverse(),
            bounds: load.around()?,
            own: axes.map(|axes| (axes, sides(&chosen, axes))),
            foot: ((min + max) / 2.0).with_y(min.y),
            depth: 0.0,
            others: others.collect(),
        })
    }

    /// The same for a piece that is [so deep](super::sliding::Slide::depth) in what holds it, in metres: that is
    /// not what it lines up with, and the lines are over it.
    pub fn sunk(self, depth: f64) -> Self {
        Self { depth, ..self }
    }

    /// Where the piece goes from `at`, a place that [`Slide`](super::sliding::Slide) gives, when a side or
    /// the middle of something near is not farther than `within`, in metres. Its height does not change:
    /// [`settle`](super::sliding::Slide::settle) says where it rests there.
    pub fn line_up(&self, at: [f64; 3], within: f64) -> LinedUp {
        let by = self.forth * (DVec3::from_array(at) - DVec3::from_array(self.at));
        let bounds = self.bounds.map(|corner| corner + by);
        let foot = self.foot + by + DVec3::Y * self.depth;
        let whole = Frame {
            axes: [DVec3::X, DVec3::Z],
            is_own: false,
            sides: on_the_ground(bounds),
        };
        let own = self.own.map(|(axes, sides)| Frame {
            axes,
            is_own: true,
            sides: moved(sides, axes.map(|axis| axis.dot(by))),
        });
        let [mut around, mut along] = [[None; 2]; 2];
        for (rank, other) in self.others.iter().enumerate() {
            let [one, two] = [bounds, other.bounds].map(|it| it.map(|corner| corner.as_vec3()));
            let far = gap(one, two);
            if far >= NEAR || is_under(other.bounds, foot) {
                continue;
            }
            let (frame, sides, best) = match (&own, other.alike) {
                (Some(own), Some(sides)) => (own, sides, &mut along),
                _ => (&whole, on_the_ground(other.bounds), &mut around),
            };
            for (axis, best) in best.iter_mut().enumerate() {
                let nearest = nearest(frame.sides[axis], sides[axis], within);
                let found = nearest.map(|(by, to)| Found {
                    by,
                    to,
                    far,
                    other: rank,
                });
                *best = nearer(*best, found);
            }
        }
        // Two axes that are at a right angle: those of the shortest way.
        let least = |best: &[Option<Found>; 2]| {
            let ways = best.iter().flatten().map(|it| it.by.abs());
            ways.fold(f64::INFINITY, f64::min)
        };
        let (frame, best) = match own {
            Some(own) if least(&along) < least(&around) => (own, along),
            _ => (whole, around),
        };
        if best.iter().all(Option::is_none) {
            return LinedUp {
                at,
                lines: [None, None],
            };
        }
        let ways = best.map(|found| found.map_or(0.0, |it| it.by));
        let way = frame.axes[0] * ways[0] + frame.axes[1] * ways[1];
        let frame = Frame {
            sides: moved(frame.sides, ways),
            ..frame
        };
        let line =
            |axis: usize| Some(self.line(&frame, axis, best[axis]?, bounds[0].y + self.depth));
        LinedUp {
            at: to_millimetre((DVec3::from_array(at) + self.back * way).to_array()),
            lines: [line(0), line(1)],
        }
    }

    /// The same, once the piece rests at `at`, over or under where it was lined up: the lines stay at the
    /// height of its foot.
    pub fn rested(&self, lined: LinedUp, at: [f64; 3]) -> LinedUp {
        let by = self.forth * (DVec3::from_array(at) - DVec3::from_array(lined.at));
        let up = DVec3::Y * by.y;
        let rested = |line: Line| Line {
            from: line.from + up,
            to: line.to + up,
            ..line
        };
        LinedUp {
            at,
            lines: lined.lines.map(|line| line.map(rested)),
        }
    }

    /// The line that is drawn once the piece is at `frame`, at this height.
    fn line(&self, frame: &Frame, axis: usize, found: Found, height: f64) -> Line {
        let across = 1 - axis;
        let other = &self.others[found.other];
        let sides = other.alike.filter(|_| frame.is_own);
        let [low, high] = sides.unwrap_or(on_the_ground(other.bounds))[across];
        let [own_low, own_high] = frame.sides[across];
        let (from, to, far) = if own_high < low {
            (own_high, low, low - own_high)
        } else if high < own_low {
            (own_low, high, own_low - high)
        } else {
            (own_low.max(low), own_high.min(high), 0.0)
        };
        let place = |along: f64| {
            let place = frame.axes[axis] * found.to + frame.axes[across] * along;
            place.with_y(height)
        };
        Line {
            key: self.model.part_path(other.part),
            from: place(from),
            to: place(to),
            far,
        }
    }
}

/// Two axes of the ground, and how far the piece goes along them.
struct Frame {
    axes: [DVec3; 2],
    /// Those of the piece, and not those of the model.
    is_own: bool,
    sides: Sides,
}

fn on_the_ground([min, max]: [DVec3; 2]) -> Sides {
    [[min.x, max.x], [min.z, max.z]]
}

fn moved(sides: Sides, by: [f64; 2]) -> Sides {
    [0, 1].map(|axis| sides[axis].map(|side| side + by[axis]))
}

/// Whether a thing is under the foot of a piece, or around it: a slab, or a shed that it is in.
fn is_under([min, max]: [DVec3; 2], foot: DVec3) -> bool {
    let is_in = |axis: usize| (min[axis]..=max[axis]).contains(&foot[axis]);
    // What stands on the same floor is as low, but for what is rounded.
    min.y < foot.y + LET && is_in(0) && is_in(2)
}

/// The shortest way that brings a side of a piece on a side of another one, or its middle on the other
/// middle, and where that is.
fn nearest(own: [f64; 2], other: [f64; 2], within: f64) -> Option<(f64, f64)> {
    let middle = |[low, high]: [f64; 2]| (low + high) / 2.0;
    let sides = other
        .into_iter()
        .flat_map(|to| own.map(|from| (to - from, to)));
    let middles = (middle(other) - middle(own), middle(other));
    let ways = sides.chain([middles]).filter(|way| way.0.abs() <= within);
    ways.min_by(|one, two| one.0.abs().total_cmp(&two.0.abs()))
}

/// The shorter of two ways, or that of the nearest thing when they are as long.
fn nearer(best: Option<Found>, new: Option<Found>) -> Option<Found> {
    let (Some(one), Some(two)) = (best, new) else {
        return best.or(new);
    };
    let longer = two.by.abs() - one.by.abs();
    let is_nearer = longer < -SAME || (longer <= SAME && two.far < one.far);
    Some(if is_nearer { two } else { one })
}

/// How a thing is turned on the ground, in degrees, from 0 to a quarter of a turn: a box that is turned by
/// one more is the same one. None when it leans.
fn turn_of(world: Mat4) -> Option<f64> {
    let world = world.as_dmat4();
    let axes = [world.x_axis, world.y_axis, world.z_axis];
    let axes = axes.map(|axis| axis.truncate().normalize_or_zero());
    let level = axes.iter().filter(|axis| axis.y.abs() < LEVEL);
    // Two of them on the ground: the third one is upright.
    let [one, _] = level.collect::<Vec<_>>()[..] else {
        return None;
    };
    let turn = (-one.z).atan2(one.x).to_degrees().rem_euclid(90.0);
    // Just under a quarter is just under 0.
    let turn = if turn > 90.0 - ALIKE {
        turn - 90.0
    } else {
        turn
    };
    Some(if turn.abs() < ALIKE { 0.0 } else { turn })
}

#[cfg(test)]
mod tests;
