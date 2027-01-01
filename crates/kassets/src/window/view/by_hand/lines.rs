//! What a piece that is dragged is lined up with: a line from one to the other, over the picture, with the name
//! of the other and how far it is.

use gpui_design_system::motion::HOVER;
use gpui_design_system::theme::radius;
use gpui_design_system::{Type, fade, palette};
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, Context, IntoElement, ParentElement,
    PathBuilder, Pixels, Styled, Window, black, div, point, px, size, white,
};
use kassets_core::by_hand::lining::Line;
use kassets_core::glam::{Mat4, Vec2, Vec3};

use super::super::ModelView;
use crate::window::parts::last_step;
use crate::window::sizes::{Framing, Seen};

/// How far from each other, in pixels of the interface, two sides are lined up.
const WITHIN: f32 = 8.0;

// In pixels of the interface: the line, what is around it, its dashes and what is between them.
const WIDTH: f32 = 1.0;
const HALO: f32 = 3.0;
const DASH: f32 = 4.0;
const GAP: f32 = 3.0;
/// From the middle of the line to what is said of it.
const BESIDE: Vec2 = Vec2::new(6.0, -20.0);

/// The lines of the last image, still seen while they go away.
#[derive(Default)]
pub struct Lined {
    lines: Vec<Line>,
    shown: f32,
}

/// Placed in the window, ready to be painted.
pub struct Guides {
    dashes: Vec<[Vec2; 2]>,
    labels: Vec<AnyElement>,
    shown: f32,
}

/// The other piece, and how far it is when they do not touch.
fn said(line: &Line) -> String {
    let name = last_step(&line.key);
    let millimetres = (line.far * 1e3).round();
    match line.far {
        _ if millimetres <= 0.0 => name.to_string(),
        far if far < 1.0 => format!("{name}, {millimetres} mm"),
        far => format!("{name}, {far:.2} m"),
    }
}

fn dashes([from, to]: [Vec2; 2]) -> impl Iterator<Item = [Vec2; 2]> {
    let long = from.distance(to);
    let way = (to - from).normalize_or_zero();
    let count = (long / (DASH + GAP)).ceil() as usize;
    (0..count).map(move |rank| {
        let start = rank as f32 * (DASH + GAP);
        [start, (start + DASH).min(long)].map(|along| from + way * along)
    })
}

impl Guides {
    pub fn paint(mut self, picture: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        window.with_content_mask(Some(ContentMask { bounds: picture }), |window| {
            // Not colours of the theme: the background of the picture never changes.
            let strokes = [
                (HALO, black().opacity(0.35 * self.shown)),
                (WIDTH, white().opacity(self.shown)),
            ];
            for (width, colour) in strokes {
                let mut path = PathBuilder::stroke(px(width));
                for ends in &self.dashes {
                    let [from, to] = ends.map(|at| picture.origin + point(px(at.x), px(at.y)));
                    path.move_to(from);
                    path.line_to(to);
                }
                // A line without a length is not one.
                if let Some(path) = path.build().ok().filter(|_| !self.dashes.is_empty()) {
                    window.paint_path(path, colour);
                }
            }
            for label in &mut self.labels {
                label.paint(window, cx);
            }
        });
    }
}

impl ModelView {
    /// How far from a piece, in metres, something is to be lined up with it: so many pixels of the window,
    /// whatever the zoom.
    pub(super) fn near_enough(&self, part: usize) -> Option<f64> {
        let picture = self.hand.picture.size;
        let framing = Framing::new(self.pose.seen(self.now), picture, 0.0);
        let growth = self.growth(self.now);
        let place = self.world_of(part)?.w_axis.truncate();
        let place = growth.to + (place - growth.from) * growth.by;
        let metres = Seen::new(&framing).metres(place, WITHIN) / growth.by;
        (metres > 0.0).then_some(f64::from(metres))
    }

    /// Where a part is in the model, as the last image had it.
    pub(super) fn world_of(&self, part: usize) -> Option<Mat4> {
        let puts = self.by_hand.put.as_ref().map(|put| &put.puts.moved);
        let moved = puts.and_then(|moved| moved.iter().find(|put| put.part == part));
        let model = &self.shown.as_ref()?.read.as_ref()?.model;
        Some(moved.map_or(model.parts.get(part)?.world, |put| put.world))
    }

    /// Takes the lines of the piece that is dragged, before each image.
    pub(super) fn settle_guides(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let held = self.by_hand.held.as_ref();
        let lines = held
            .into_iter()
            .flat_map(|held| held.lines.iter().flatten());
        let lines: Vec<Line> = lines.cloned().collect();
        let is_there = !lines.is_empty();
        let shown = fade("place-guides", is_there, HOVER, window, cx);
        let lined = &mut self.by_hand.lined;
        lined.shown = shown;
        if is_there || shown <= 0.0 {
            lined.lines = lines;
        }
    }

    /// Lays the lines over a picture that is there in the window.
    pub(in crate::window::view) fn lay_guides(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Guides> {
        let Lined { lines, shown } = &self.by_hand.lined;
        let shown = *shown;
        if lines.is_empty() || shown <= 0.0 {
            return None;
        }
        let colors = palette(cx);
        let framing = Framing::new(self.pose.seen(self.now), bounds.size, self.taken(window));
        let seen = Seen::new(&framing);
        let growth = self.growth(self.now);
        let grown = |place: Vec3| growth.to + (place - growth.from) * growth.by;
        let mut guides = Guides {
            dashes: Vec::new(),
            labels: Vec::new(),
            shown,
        };
        for line in lines {
            let ends = [line.from, line.to].map(|end| grown(end.as_vec3()));
            let Some(ends) = seen.line(ends[0], ends[1]) else {
                continue;
            };
            guides.dashes.extend(dashes(ends));
            let label = div()
                .px(px(7.0))
                .py(px(1.0))
                .rounded(radius::PILL)
                .bg(colors.card)
                .border_1()
                .border_color(colors.line2)
                .mono(11.5)
                .whitespace_nowrap()
                .text_color(colors.text)
                .child(said(line));
            let mut label = div().opacity(shown).child(label).into_any_element();
            let any = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
            label.layout_as_root(any, window, cx);
            let at = (ends[0] + ends[1]) / 2.0 + BESIDE;
            let at = bounds.origin + point(px(at.x), px(at.y));
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                label.prepaint_at(at, window, cx);
            });
            guides.labels.push(label);
        }
        Some(guides)
    }

    /// What the piece that is dragged is lined up with, as it is said.
    #[cfg(test)]
    pub fn lined_up(&self) -> Vec<String> {
        let held = self.by_hand.held.as_ref();
        let lines = held
            .into_iter()
            .flat_map(|held| held.lines.iter().flatten());
        lines.map(said).collect()
    }
}

#[cfg(test)]
mod tests {
    use kassets_core::glam::DVec3;

    use super::*;

    #[test]
    fn a_line_says_how_far_the_other_is() {
        let of = |far: f64| {
            said(&Line {
                key: "yard/crate_8".to_owned(),
                from: DVec3::ZERO,
                to: DVec3::ZERO,
                far,
            })
        };
        assert_eq!(
            [0.0, 0.0004, 0.7, 1.6].map(of),
            ["crate_8", "crate_8", "crate_8, 700 mm", "crate_8, 1.60 m"]
        );
    }

    #[test]
    fn the_dashes_end_where_the_line_does() {
        let line = [Vec2::ZERO, Vec2::X * 10.0];
        let all: Vec<_> = dashes(line).collect();
        assert_eq!(
            all,
            [[Vec2::ZERO, Vec2::X * 4.0], [Vec2::X * 7.0, Vec2::X * 10.0]]
        );
        assert_eq!(dashes([Vec2::ONE; 2]).count(), 0);
    }
}
