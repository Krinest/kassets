//! The way of what a piece is in the way of, laid over the picture while the line speaks of it: the ground that
//! the part that moves covers from its start to its end.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

use gpui_design_system::fade;
use gpui_design_system::motion::HOVER;
use gpui_kit::{
    Bounds, ContentMask, Context, FillOptions, FillRule, PathBuilder, PathStyle, Pixels, Window,
    black, point, px,
};
use kassets_core::by_hand::standing::Puts;
use kassets_core::glam::{DVec2, Vec2, Vec3};
use kassets_core::meets::{Meeting, Moved};
use kassets_core::{Finding, Model};

use super::super::ModelView;
use super::super::changing::colour_of;
use super::said::MEETS;
use crate::window::sizes::{Framing, Seen};

/// How many moments after the first the way is made of.
const STEPS: usize = 24;

/// The step of the grid that the corners are on, in metres: two that only a rounding tells apart are one.
const GRID: f64 = 1e-6;
/// How far beside a line it is asked whether something else covers the ground, in metres. More than the grid.
const ASIDE: f64 = 1e-5;
/// A line that is shorter is nothing, in metres.
const SHORT: f64 = 1e-3;

/// How much of the colour is over the ground.
const OVER: f32 = 0.2;
// In pixels of the interface.
const WIDTH: f32 = 1.0;
const HALO: f32 = 3.0;

/// The ground that something covers on its way.
#[derive(Default)]
pub struct Ground {
    /// What it covers from each moment to the next: they are one over the other, and all turn the same way.
    shapes: Vec<Vec<Vec3>>,
    /// Around them all.
    outline: Vec<[Vec3; 2]>,
}

/// The part that declares a movement, its name, and the path of the part that it moves.
type OfWay = (usize, String, String);

/// The ways of what the pieces are in the way of.
pub type Ways = HashMap<OfWay, Arc<Ground>>;

/// The way of the last image, still seen while it goes away.
#[derive(Default)]
pub struct Swept {
    ground: Arc<Ground>,
    shown: f32,
}

/// Placed in the window, ready to be painted.
pub struct Sweep {
    shapes: Vec<Vec<Vec2>>,
    lines: Vec<[Vec2; 2]>,
    shown: f32,
}

impl Sweep {
    pub fn paint(self, picture: Bounds<Pixels>, window: &mut Window) {
        let in_window = |at: Vec2| picture.origin + point(px(at.x), px(at.y));
        window.with_content_mask(Some(ContentMask { bounds: picture }), |window| {
            // As one shape: where two of them are, the colour is not there twice.
            let fill = PathStyle::Fill(FillOptions {
                fill_rule: FillRule::NonZero,
            });
            let mut fill = PathBuilder::fill().with_style(fill);
            for shape in &self.shapes {
                let corners: Vec<_> = shape.iter().map(|at| in_window(*at)).collect();
                fill.add_polygon(&corners, true);
            }
            if let Some(path) = fill.build().ok().filter(|_| !self.shapes.is_empty()) {
                window.paint_path(path, colour_of(MEETS).opacity(OVER * self.shown));
            }
            // Not colours of the theme: the background of the picture never changes.
            let strokes = [
                (HALO, black().opacity(0.35 * self.shown)),
                (WIDTH, colour_of(MEETS).opacity(self.shown)),
            ];
            for (width, colour) in strokes {
                let mut path = PathBuilder::stroke(px(width));
                for [from, to] in &self.lines {
                    path.move_to(in_window(*from));
                    path.line_to(in_window(*to));
                }
                // A line without a length is not one.
                if let Some(path) = path.build().ok().filter(|_| !self.lines.is_empty()) {
                    window.paint_path(path, colour);
                }
            }
        });
    }
}

impl Ground {
    /// Under a box at each moment, on the height of the lowest of its corners.
    fn under(boxes: &[[Vec3; 8]]) -> Self {
        let heights = boxes.iter().flatten().map(|corner| corner.y);
        let low = heights.fold(f32::INFINITY, f32::min);
        // Without the sign of a zero.
        let on_grid = |it: f32| (f64::from(it) / GRID).round() * GRID + 0.0;
        let flat = |corners: &[Vec3; 8]| {
            corners.map(|corner| DVec2::new(on_grid(corner.x), on_grid(corner.z)))
        };
        let shapes = boxes.windows(2);
        let shapes = shapes.map(|two| around(two.iter().flat_map(flat).collect()));
        // One that has no width covers nothing.
        let shapes: Vec<Vec<DVec2>> = shapes.filter(|shape| shape.len() > 2).collect();
        let there = |at: DVec2| Vec3::new(at.x as f32, low, at.y as f32);
        Self {
            outline: outline(&shapes)
                .into_iter()
                .map(|ends| ends.map(there))
                .collect(),
            shapes: shapes
                .into_iter()
                .map(|shape| shape.into_iter().map(there).collect())
                .collect(),
        }
    }

    #[cfg(test)]
    fn covers(&self, at: Vec2) -> bool {
        self.shapes.iter().any(|shape| {
            let flat = |corner: Vec3| Vec2::new(corner.x, corner.z);
            let mut sides = (0..shape.len()).map(|side| {
                let next = shape[(side + 1) % shape.len()];
                [flat(shape[side]), flat(next)]
            });
            sides.all(|[from, to]| (to - from).perp_dot(at - from) > 0.0)
        })
    }
}

/// The corners of the smallest shape without hollows around some points. They always turn the same way.
fn around(mut points: Vec<DVec2>) -> Vec<DVec2> {
    points.sort_unstable_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    let half = |points: &mut dyn Iterator<Item = DVec2>| {
        let mut side: Vec<DVec2> = Vec::new();
        for point in points {
            while let [.., before, last] = side[..]
                && (last - before).perp_dot(point - last) <= 0.0
            {
                side.pop();
            }
            side.push(point);
        }
        // It is the first one of the other half.
        side.pop();
        side
    };
    let mut all = half(&mut points.iter().copied());
    all.extend(half(&mut points.iter().rev().copied()));
    all
}

/// The shares of a line between which it is in a shape without hollows.
fn within(shape: &[DVec2], line: [DVec2; 2]) -> Option<[f64; 2]> {
    let (mut first, mut last) = (0.0_f64, 1.0_f64);
    for (at, &corner) in shape.iter().enumerate() {
        let side = shape[(at + 1) % shape.len()] - corner;
        let [start, end] = line.map(|it| side.perp_dot(it - corner));
        match (start > 0.0, end > 0.0) {
            (true, true) => {}
            (false, false) => return None,
            (false, true) => first = first.max(start / (start - end)),
            (true, false) => last = last.min(start / (start - end)),
        }
    }
    (first < last).then_some([first, last])
}

/// What is around some shapes, taken as one.
fn outline(shapes: &[Vec<DVec2>]) -> Vec<[DVec2; 2]> {
    let mut lines = Vec::new();
    for (own, shape) in shapes.iter().enumerate() {
        for (at, &from) in shape.iter().enumerate() {
            let to = shape[(at + 1) % shape.len()];
            let out = -(to - from).perp().normalize_or_zero() * ASIDE;
            // The shares of the side that nothing else covers.
            let mut left = vec![[0.0, 1.0]];
            for (rank, other) in shapes.iter().enumerate() {
                // A side that two of them share is inside when one is on each side of it. Else it is of the
                // first of them.
                let count = match rank.cmp(&own) {
                    Ordering::Less => 2,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                };
                for by in &[out, -out][..count] {
                    let Some([first, last]) = within(other, [from + *by, to + *by]) else {
                        continue;
                    };
                    let cut = left.into_iter().flat_map(|[start, end]: [f64; 2]| {
                        [[start, end.min(first)], [start.max(last), end]]
                    });
                    left = cut.filter(|[start, end]| start < end).collect();
                }
            }
            let left = left.into_iter();
            lines.extend(left.map(|ends| ends.map(|share| from.lerp(to, share))));
        }
    }
    lines.retain(|[from, to]| from.distance(*to) > SHORT);
    lines
}

/// What the way of a finding is known by. None when it is not of a movement.
fn way_of(finding: &Finding) -> Option<OfWay> {
    let Meeting { word, on_the_way } = &**finding.meeting.as_ref()?;
    let way = on_the_way.as_ref()?;
    Some((way.of, way.movement.clone(), word.clone()))
}

/// The ways of all that is in the way of something, once these places are put on the model: away from the
/// window, as the shapes of what moves are looked at.
pub(super) fn ways_of(
    findings: &[Finding],
    (model, puts): (&Model, &Puts),
    moves: &[Moved<'_>],
) -> Ways {
    let mut ways = Ways::new();
    for way in findings.iter().filter_map(way_of) {
        ways.entry(way).or_insert_with_key(|(of, movement, path)| {
            let boxes = model.part_at(path).and_then(|part| {
                let what = (movement.as_str(), part);
                let mut declared = moves.iter().filter(|moved| moved.part == *of);
                declared.find_map(|moved| moved.sweeps(model, puts, what, STEPS))
            });
            Arc::new(Ground::under(&boxes.unwrap_or_default()))
        });
    }
    ways
}

impl ModelView {
    /// Finds, before each image, the way of what the line speaks of.
    pub(super) fn settle_swept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let worst = self.worst_met();
        let way = worst.and_then(|worst| way_of(&worst.finding));
        let shown = fade("met-swept", way.is_some(), HOVER, window, cx);
        let ground = way.map(|way| {
            let found = self.found_there();
            found.and_then(|found| found.ways.get(&way).cloned())
        });
        let swept = &mut self.by_hand.met.swept;
        swept.shown = shown;
        if let Some(ground) = ground {
            swept.ground = ground.unwrap_or_default();
        }
    }

    /// Lays the way over a picture that is there in the window.
    pub(in crate::window::view) fn lay_swept(
        &self,
        bounds: Bounds<Pixels>,
        window: &Window,
    ) -> Option<Sweep> {
        let Swept { ground, shown } = &self.by_hand.met.swept;
        if ground.shapes.is_empty() || *shown <= 0.0 {
            return None;
        }
        let framing = Framing::new(self.pose.seen(self.now), bounds.size, self.taken(window));
        let seen = Seen::new(&framing);
        let growth = self.growth(self.now);
        let grown = |place: Vec3| growth.to + (place - growth.from) * growth.by;
        let shapes = ground.shapes.iter().map(|shape| {
            let corners: Vec<Vec3> = shape.iter().map(|corner| grown(*corner)).collect();
            seen.shape(&corners)
        });
        let lines = ground.outline.iter();
        let lines = lines.filter_map(|[from, to]| seen.line(grown(*from), grown(*to)));
        Some(Sweep {
            shapes: shapes.filter(|shape| shape.len() > 2).collect(),
            lines: lines.collect(),
            shown: *shown,
        })
    }

    /// Whether the way that is drawn covers a place, by its X and its Z. None while there is none.
    #[cfg(test)]
    pub fn sweeps_over(&self, at: Vec2) -> Option<bool> {
        let Swept { ground, shown } = &self.by_hand.met.swept;
        (*shown > 0.0).then(|| ground.covers(at))
    }
}

#[cfg(test)]
mod tests {
    use kassets_core::glam::Mat4;

    use super::*;

    /// The way of a box from the origin to `size`, which `at` moves at each share of the way.
    fn way(size: Vec3, at: impl Fn(f32) -> Mat4) -> Ground {
        let moment = |step: usize| {
            let there = at(step as f32 / STEPS as f32);
            [0, 1, 2, 3, 4, 5, 6, 7].map(|corner: usize| {
                let side = |axis: usize| ((corner >> axis) & 1) as f32;
                there.transform_point3(Vec3::new(side(0), side(1), side(2)) * size)
            })
        };
        let boxes: Vec<_> = (0..=STEPS).map(moment).collect();
        Ground::under(&boxes)
    }

    fn long(ground: &Ground) -> f32 {
        let lines = ground.outline.iter();
        lines.map(|[from, to]| from.distance(*to)).sum()
    }

    #[test]
    fn a_way_is_the_ground_that_it_covers_with_one_outline() {
        // A door without a thickness, which turns by a quarter: a quarter of a disc.
        let quarter = std::f32::consts::FRAC_PI_2;
        let door = way(Vec3::new(1.0, 2.0, 0.0), |share| {
            Mat4::from_translation(Vec3::Y) * Mat4::from_rotation_y(-share * quarter)
        });
        assert!(
            (long(&door) - (2.0 + quarter)).abs() < 0.01,
            "{}",
            long(&door)
        );
        assert!(door.outline.iter().flatten().all(|at| at.y == 1.0));
        for (x, z, is_covered) in [(0.6, 0.5, true), (0.8, 0.8, false), (0.5, -0.1, false)] {
            assert_eq!(door.covers(Vec2::new(x, z)), is_covered, "{x}, {z}");
        }
        // A gate that slides by three times its length.
        let gate = way(Vec3::ONE, |share| {
            Mat4::from_translation(Vec3::X * 3.0 * share)
        });
        assert!((long(&gate) - 10.0).abs() < 0.01, "{}", long(&gate));
        // What goes straight up covers the ground under it.
        let lift = way(Vec3::ONE, |share| Mat4::from_translation(Vec3::Y * share));
        assert!((long(&lift) - 4.0).abs() < 0.01, "{}", long(&lift));
        assert!(lift.covers(Vec2::splat(0.5)));
    }
}
