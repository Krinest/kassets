//! The way of what a piece is in the way of, laid over the picture while the line speaks of it: the box of the
//! part that moves at a few moments, from its start to its end, and the ways that its corners go.

use std::sync::Arc;

use gpui_design_system::fade;
use gpui_design_system::motion::HOVER;
use gpui_kit::{Bounds, ContentMask, Context, PathBuilder, Pixels, Window, black, point, px};
use kassets_core::by_hand::Piece;
use kassets_core::glam::{Vec2, Vec3};
use kassets_core::meets::{Meeting, OnTheWay};

use super::super::ModelView;
use super::super::changing::colour_of;
use super::said::MEETS;
use crate::window::sizes::{Framing, Seen};

/// How many moments after the first the ways are made of, and how many go by from a box to the next.
const STEPS: usize = 24;
const BOXED: usize = 8;

// In pixels of the interface.
const WIDTH: f32 = 1.0;
const HALO: f32 = 3.0;

/// The way of the last image, still seen while it goes away.
#[derive(Default)]
pub struct Swept {
    of: Option<Of>,
    /// The corners of the box at each moment.
    boxes: Vec<[Vec3; 8]>,
    shown: f32,
}

/// What it was found of.
#[derive(PartialEq)]
struct Of {
    read: u64,
    pieces: Arc<[Piece]>,
    way: OnTheWay,
    /// The path of the part that moves.
    part: String,
}

/// Placed in the window, ready to be painted.
pub struct Sweep {
    lines: Vec<[Vec2; 2]>,
    shown: f32,
}

impl Sweep {
    pub fn paint(self, picture: Bounds<Pixels>, window: &mut Window) {
        window.with_content_mask(Some(ContentMask { bounds: picture }), |window| {
            // Not colours of the theme: the background of the picture never changes.
            let strokes = [
                (HALO, black().opacity(0.35 * self.shown)),
                (WIDTH, colour_of(MEETS).opacity(self.shown)),
            ];
            for (width, colour) in strokes {
                let mut path = PathBuilder::stroke(px(width));
                for ends in &self.lines {
                    let [from, to] = ends.map(|at| picture.origin + point(px(at.x), px(at.y)));
                    path.move_to(from);
                    path.line_to(to);
                }
                // A line without a length is not one.
                if let Some(path) = path.build().ok().filter(|_| !self.lines.is_empty()) {
                    window.paint_path(path, colour);
                }
            }
        });
    }
}

/// The edges of the box at some of its moments, the first and the last among them, then the ways of its corners.
fn lines_of(boxes: &[[Vec3; 8]]) -> Vec<[Vec3; 2]> {
    let mut lines = Vec::new();
    for corners in boxes.iter().step_by(BOXED) {
        for at in 0..8_usize {
            // Each edge once, from its lower end.
            let ends = [1_usize, 2, 4].into_iter().filter(|side| at & side == 0);
            lines.extend(ends.map(|side| [corners[at], corners[at | side]]));
        }
    }
    for two in boxes.windows(2) {
        lines.extend((0..8_usize).map(|at| [two[0][at], two[1][at]]));
    }
    // A corner on the hinge goes nowhere.
    lines.retain(|[from, to]| from != to);
    lines
}

impl ModelView {
    /// Finds, before each image, the way of what the line speaks of: once for what it says.
    pub(super) fn settle_swept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let meeting = self.worst_met().and_then(|(finding, _)| finding.meeting);
        let way = meeting.and_then(|meeting| {
            let Meeting { word, on_the_way } = *meeting;
            Some((on_the_way?, word))
        });
        let shown = fade("met-swept", way.is_some(), HOVER, window, cx);
        self.by_hand.met.swept.shown = shown;
        let read = self.shown.as_ref().map(|shown| shown.read_id());
        let (Some((way, part)), Some(read), Some(found)) = (way, read, self.found_there()) else {
            return;
        };
        let moves = found.moves.clone();
        let of = Of {
            read,
            pieces: found.pieces().clone(),
            way,
            part,
        };
        if self.by_hand.met.swept.of.as_ref() == Some(&of) {
            return;
        }
        let boxes = self.placer().and_then(|placer| {
            let puts = placer.put(&of.pieces).ok()?;
            let model = &self.shown.as_ref()?.read.as_ref()?.model;
            let what = (of.way.movement.as_str(), model.part_at(&of.part)?);
            let moves = moves.all(&[]);
            let mut declared = moves.iter().filter(|moved| moved.part == of.way.of);
            declared.find_map(|moved| moved.sweeps(model, &puts, what, STEPS))
        });
        self.by_hand.met.swept = Swept {
            of: Some(of),
            boxes: boxes.unwrap_or_default(),
            shown,
        };
    }

    /// Lays the way over a picture that is there in the window.
    pub(in crate::window::view) fn lay_swept(
        &self,
        bounds: Bounds<Pixels>,
        window: &Window,
    ) -> Option<Sweep> {
        let Swept { boxes, shown, .. } = &self.by_hand.met.swept;
        if boxes.is_empty() || *shown <= 0.0 {
            return None;
        }
        let framing = Framing::new(self.pose.seen(self.now), bounds.size, self.taken(window));
        let seen = Seen::new(&framing);
        let growth = self.growth(self.now);
        let grown = |place: Vec3| growth.to + (place - growth.from) * growth.by;
        let lines = lines_of(boxes).into_iter();
        let lines = lines.filter_map(|[from, to]| seen.line(grown(from), grown(to)));
        Some(Sweep {
            lines: lines.collect(),
            shown: *shown,
        })
    }

    /// Where the box of what sweeps is, at each moment, while its way is drawn.
    #[cfg(test)]
    pub fn swept_by_hand(&self) -> &[[Vec3; 8]] {
        let Swept { boxes, shown, .. } = &self.by_hand.met.swept;
        if *shown > 0.0 { boxes } else { &[] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_is_boxes_and_the_ways_of_their_corners() {
        let at = |step: usize| {
            [0, 1, 2, 3, 4, 5, 6, 7].map(|corner: usize| {
                let side = |axis: usize| ((corner >> axis) & 1) as f32;
                Vec3::new(side(0) + step as f32, side(1), side(2))
            })
        };
        let boxes: Vec<_> = (0..=STEPS).map(at).collect();
        // The start, the end and two between them, of twelve edges each.
        assert_eq!(lines_of(&boxes).len(), 4 * 12 + 8 * STEPS);
        // What stays where it is has no way, and its edges are there.
        let still = vec![at(0); STEPS + 1];
        assert_eq!(lines_of(&still).len(), 4 * 12);
    }
}
