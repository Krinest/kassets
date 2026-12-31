//! The sizes of the model, drawn around it: three lines, on the sides that face the camera, and
//! what they measure. They are over the picture and not in it, so they are sharp at every scale of
//! the screen.
//!
//! No line passes over the model. The lines of the width and of the depth are on the ground, in
//! front of the side they measure: what is behind a point of the ground is under it. When the
//! camera is above the model, they go up to the height of its top, which hides the ground. The
//! line of the height is where the outline of the box ends on the right.

use gpui_design_system::theme::radius;
use gpui_design_system::{Type, palette};
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, Hsla, IntoElement, ParentElement,
    PathBuilder, Pixels, Size, Styled, Window, black, div, point, px, size, white,
};
use kassets_core::facts;
use kassets_core::glam::{Vec2, Vec3};
use kassets_core::model;
use kassets_render::{Beside, Camera};

use crate::output::length;

// The lengths below are for a model whose corners are at 1 from its middle.
/// How far from the model a line is, and half of the mark at each of its ends.
const APART: f32 = 0.09;
const END: f32 = 0.027;
/// The line of the height is a little farther: it never meets the ends of the others.
const HEIGHT_APART: f32 = 0.144;
/// How far the camera goes past the side of the model while the line of that side comes.
const COMES: f32 = 0.3;

/// A line that is shorter than this on the screen is not there, and is whole at the second.
const SHORT: [f32; 2] = [24.0, 48.0];
const WIDTH: f32 = 1.25;
/// What is around a line, for it to be seen on something dark.
const HALO: f32 = 3.25;
/// Between a line and its label, and between a label and the edges of the picture.
const LABEL_APART: f32 = 8.0;

/// What is measured, in the space of the model.
struct Line {
    ends: [Vec3; 2],
    /// Half of the mark at each end.
    end: Vec3,
    shown: f32,
    metres: f64,
}

/// What is drawn, in pixels of the interface from the corner of the picture.
struct Mark {
    /// The line, then its two ends. None of them for what is beside the model.
    lines: Vec<[Vec2; 2]>,
    /// What the label says.
    metres: f64,
    /// What it is about, and on which side of it to be.
    at: Vec2,
    out: Vec2,
    shown: f32,
}

/// What the picture was drawn with.
pub struct Framing {
    camera: Camera,
    /// In pixels of the interface: the size of the picture, how far to the right it is slid, and
    /// the width that nothing covers.
    picture: Vec2,
    across: f32,
    free: f32,
    /// The columns it has of a picture that two models share.
    part: Option<[f32; 2]>,
    /// How much of what is beside the model is there.
    reference: f32,
}

impl Framing {
    /// From how far to the right the picture is, in shares of its height, and the width of what
    /// covers its right.
    pub fn new((camera, across): (Camera, f32), picture: Size<Pixels>, taken: f32) -> Self {
        let picture = Vec2::new(picture.width.into(), picture.height.into());
        Self {
            camera,
            picture,
            across: across * picture.y,
            free: picture.x - taken,
            part: None,
            reference: 1.0,
        }
    }

    pub fn within(self, part: [f32; 2]) -> Self {
        Self {
            part: Some(part),
            ..self
        }
    }

    pub fn without_reference(self, left: f32) -> Self {
        Self {
            reference: left,
            ..self
        }
    }
}

/// How a factor is said: with two decimals, and more when it has no two figures with them.
pub fn times(factor: f64) -> String {
    let least = (1.0 - factor.log10().floor()).clamp(2.0, 8.0) as usize;
    let mut texts = (least..=8).map(|digits| {
        let text = format!("{factor:.digits$}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    });
    // One that is not 1 does not read as 1.
    let text = texts.find(|text| factor == 1.0 || text.as_str() != "1");
    format!("×{}", text.unwrap_or_else(|| factor.to_string()))
}

/// One of the three numbers of the model, as it has to be drawn.
pub struct Number {
    /// Its rank: the width, the depth, then the height.
    pub side: usize,
    pub text: String,
    /// The one that what is said of all three is beside.
    pub is_first: bool,
}

/// Draws one of them.
pub type Draw = dyn Fn(Number, &mut Window, &mut App) -> AnyElement;

/// The numbers of the model, for who lets them be typed.
pub struct Numbers {
    pub element: Box<Draw>,
    /// The one that is typed: it stays in the picture whatever becomes of its line.
    pub typed: Option<usize>,
    /// The two others are so many times what they measure: they follow what is typed.
    pub follow: f64,
}

/// Placed in the window, ready to be painted.
#[derive(Default)]
pub struct Overlay {
    lines: Vec<([Vec2; 2], f32)>,
    labels: Vec<AnyElement>,
    part: Option<[f32; 2]>,
    /// What the labels say.
    #[cfg(test)]
    pub said: Vec<String>,
}

impl Overlay {
    /// Lays out the sizes for this framing, over a picture that is there in the window. Without
    /// `numbers`, they are only read.
    pub fn new(
        framing: &Framing,
        (model, beside): (&model::Bounds, &Beside),
        numbers: Option<&Numbers>,
        picture: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let colors = palette(cx);
        let mut overlay = Self {
            part: framing.part,
            ..Self::default()
        };
        let [first, last] = framing.part.unwrap_or([0.0, framing.free]);
        let (start, free) = (
            Vec2::new(first, 0.0),
            Vec2::new(last.min(framing.free), framing.picture.y),
        );
        let mask = overlay.mask(picture);
        let typed = numbers.and_then(|numbers| numbers.typed);
        let marks = marks(framing, model, beside);
        let first = [2, 0, 1].into_iter().find(|side| marks[*side].shown > 0.0);
        for (index, mut mark) in marks.into_iter().enumerate() {
            let mut shown = mark.shown * beside.shown;
            if typed == Some(index) {
                if mark.shown <= 0.0 {
                    // Its line is seen from its end, or is not in the picture.
                    (mark.at, mark.out) = ((start + free) / 2.0, Vec2::ZERO);
                }
                shown = 1.0;
            }
            if shown <= 0.0 {
                continue;
            }
            let follow = numbers.filter(|_| index < 3 && typed != Some(index));
            let text = length(mark.metres * follow.map_or(1.0, |numbers| numbers.follow));
            overlay
                .lines
                .extend(mark.lines.into_iter().map(|line| (line, shown)));
            #[cfg(test)]
            overlay.said.push(text.clone());
            let label = match numbers.filter(|_| index < 3) {
                Some(numbers) => {
                    let number = Number {
                        side: index,
                        text,
                        is_first: first == Some(index),
                    };
                    (numbers.element)(number, window, cx)
                }
                None => {
                    // The last one is what is beside the model: it is less than its sizes.
                    let ink = if index == 3 { colors.mute } else { colors.text };
                    div()
                        .px(px(7.0))
                        .py(px(1.0))
                        .rounded(radius::PILL)
                        .bg(colors.card)
                        .border_1()
                        .border_color(colors.line2)
                        .mono(11.5)
                        .whitespace_nowrap()
                        .text_color(ink)
                        .child(text)
                        .into_any_element()
                }
            };
            let mut label = div().opacity(shown).child(label).into_any_element();
            let any = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
            let taken = label.layout_as_root(any, window, cx);
            let half = Vec2::new(taken.width.into(), taken.height.into()) / 2.0;
            let apart = half.dot(mark.out.abs()) + LABEL_APART;
            let edge = half + LABEL_APART;
            let middle = (mark.at + mark.out * apart)
                .min(free - edge)
                .max(start + edge);
            let corner = middle - half;
            let origin = picture.origin + point(px(corner.x), px(corner.y));
            window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
                label.prepaint_at(origin, window, cx);
            });
            overlay.labels.push(label);
        }
        overlay
    }

    /// What may be painted of it.
    fn mask(&self, picture: Bounds<Pixels>) -> Bounds<Pixels> {
        let Some([first, last]) = self.part else {
            return picture;
        };
        Bounds {
            origin: picture.origin + point(px(first), px(0.0)),
            size: size(px((last - first).max(0.0)), picture.size.height),
        }
    }

    pub fn paint(mut self, picture: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let mask = self.mask(picture);
        window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
            let mut stroke = |line: &[Vec2; 2], width, color: Hsla| {
                let [from, to] = line.map(|at| picture.origin + point(px(at.x), px(at.y)));
                let mut path = PathBuilder::stroke(px(width));
                path.move_to(from);
                path.line_to(to);
                // A line without a length is not one.
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            };
            // Not colours of the theme: the background of the picture never changes.
            for (line, shown) in &self.lines {
                stroke(line, HALO, white().opacity(0.3 * shown));
            }
            for (line, shown) in &self.lines {
                stroke(line, WIDTH, black().opacity(0.9 * shown));
            }
            for label in &mut self.labels {
                label.paint(window, cx);
            }
        });
    }
}

/// The width, the depth and the height, then what is beside the model.
fn marks(framing: &Framing, model: &model::Bounds, beside: &Beside) -> Vec<Mark> {
    let seen = Seen::new(framing);
    let middle = seen.at(model.min + model.size() / 2.0);
    let of_line = |line: Line| {
        let [from, to] = line.ends;
        let mut mark = Mark {
            lines: Vec::new(),
            metres: line.metres,
            at: Vec2::ZERO,
            out: Vec2::ZERO,
            shown: 0.0,
        };
        let Some(whole) = seen.line(from, to).filter(|_| line.shown > 0.0) else {
            return mark;
        };
        let along = whole[1] - whole[0];
        mark.shown = line.shown * between(SHORT, along.length());
        if mark.shown <= 0.0 {
            return mark;
        }
        mark.at = whole[0] + along / 2.0;
        // Away from the model.
        let out = along.perp().normalize();
        let is_away = middle.is_none_or(|middle| (mark.at - middle).dot(out) >= 0.0);
        mark.out = if is_away { out } else { -out };
        let ends = line
            .ends
            .map(|end| seen.line(end - line.end, end + line.end));
        mark.lines = [Some(whole)].into_iter().chain(ends).flatten().collect();
        mark
    };
    let mut marks: Vec<Mark> = lines(&framing.camera, model)
        .into_iter()
        .map(of_line)
        .collect();
    let height = beside.reference.height();
    let top = seen.at(beside.place + Vec3::Y * height);
    let is_seen = |at: &Vec2| at.cmpge(Vec2::ZERO).all() && at.cmple(framing.picture).all();
    let top = top.filter(is_seen);
    marks.push(Mark {
        lines: Vec::new(),
        metres: f64::from(height),
        at: top.unwrap_or_default(),
        out: Vec2::NEG_Y,
        shown: if top.is_some() {
            framing.reference
        } else {
            0.0
        },
    });
    marks
}

/// From 0 at the first to 1 at the second, without a sudden start or end.
fn between([low, high]: [f32; 2], value: f32) -> f32 {
    let share = ((value - low) / (high - low)).clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

/// The three lines of a model for a camera that is above its ground.
fn lines(camera: &Camera, model: &model::Bounds) -> [Line; 3] {
    let unit = (model.size().length() / 2.0).max(1e-6);
    let (half, middle) = (model.size() / 2.0, model.min + model.size() / 2.0);
    let size = facts::size(model.size());
    let eye = camera.eye() - middle;
    let [right, _, back] = camera.axes();
    // From the ground.
    let (tall, eye_height) = (model.size().y, camera.eye().y - model.min.y);
    let above = between([0.0, COMES * unit], eye_height - tall);

    // For a line along an axis, on the side of the other one that faces the camera: where it is on
    // that other axis, its height, and how much of it is there.
    let beside = |eye: f32, half: f32, faces: f32| {
        let plane = half + APART * unit;
        let side = if eye.abs() > plane { eye } else { faces };
        let side = if side >= 0.0 { 1.0 } else { -1.0 };
        // How far the camera is past the near end of the marks.
        let near = (APART - END) * unit;
        let past = eye * side - half - near;
        let shown = between([0.0, COMES * unit], past).max(above);
        let height = if past <= 0.0 {
            tall
        } else {
            // Higher than this, the line would pass over the model.
            let highest = eye_height * near / (past + near);
            let left = (1.0 - past / (2.0 * COMES * unit)).max(0.0);
            (tall * above * left * left).min(highest)
        };
        (side * plane, model.min.y + height, shown)
    };
    let (z, width_y, width_shown) = beside(eye.z, half.z, back.z);
    let (x, depth_y, depth_shown) = beside(eye.x, half.x, back.x);

    // The corner that ends the outline on the right, by the sides the camera is in front of.
    let corner = half + HEIGHT_APART * unit;
    let is_past = |eye: f32, corner: f32| [eye > corner, eye < -corner];
    let [on_right, on_left] = is_past(eye.x, corner.x);
    let [in_front, behind] = is_past(eye.z, corner.z);
    let is_right = in_front || (on_right && !behind);
    let is_front = on_left || (in_front && !on_right);
    let sign = |is_it: bool| if is_it { 1.0 } else { -1.0 };
    let foot = Vec3::new(
        middle.x + corner.x * sign(is_right),
        model.min.y,
        middle.z + corner.z * sign(is_front),
    );
    let away = (eye.x.abs() - corner.x).max(eye.z.abs() - corner.z);
    let end = END * unit;
    [
        Line {
            ends: [model.min.x, model.max.x].map(|x| Vec3::new(x, width_y, middle.z + z)),
            end: Vec3::Z * end,
            shown: width_shown,
            metres: size.width,
        },
        Line {
            ends: [model.min.z, model.max.z].map(|z| Vec3::new(middle.x + x, depth_y, z)),
            end: Vec3::X * end,
            shown: depth_shown,
            metres: size.depth,
        },
        Line {
            ends: [foot, foot + Vec3::Y * tall],
            end: right * end,
            shown: between([0.0, COMES * unit], away),
            metres: size.height,
        },
    ]
}

/// The picture, as something that points and lines fall in.
#[derive(PartialEq)]
pub struct Seen {
    eye: Vec3,
    axes: [Vec3; 3],
    /// The pixels of a metre that is one metre away.
    scale: f32,
    picture: Vec2,
    /// Where the camera looks at in it.
    middle: Vec2,
    /// What is closer than this is not drawn.
    near: f32,
}

impl Seen {
    pub fn new(framing: &Framing) -> Self {
        let Framing {
            camera, picture, ..
        } = framing;
        Self {
            eye: camera.eye(),
            axes: camera.axes(),
            scale: picture.y / 2.0 / (camera.field_of_view.to_radians() / 2.0).tan(),
            picture: *picture,
            middle: picture / 2.0 + Vec2::X * framing.across,
            near: camera.distance * 1e-3,
        }
    }

    pub fn depth(&self, point: Vec3) -> f32 {
        (self.eye - point).dot(self.axes[2])
    }

    /// The length that has so many pixels at the distance of a point.
    pub fn metres(&self, point: Vec3, pixels: f32) -> f32 {
        pixels * self.depth(point) / self.scale
    }

    pub fn at(&self, point: Vec3) -> Option<Vec2> {
        let depth = self.depth(point);
        (depth >= self.near).then(|| {
            let away = point - self.eye;
            let at = Vec2::new(away.dot(self.axes[0]), -away.dot(self.axes[1]));
            self.middle + at * self.scale / depth
        })
    }

    /// The part of a line that is in the picture.
    pub fn line(&self, from: Vec3, to: Vec3) -> Option<[Vec2; 2]> {
        // A little farther than what is refused, for a rounding.
        let near = self.near * 1.01;
        let depths = [from, to].map(|end| self.depth(end) - near);
        if depths[0] < 0.0 && depths[1] < 0.0 {
            return None;
        }
        let cut = from.lerp(to, depths[0] / (depths[0] - depths[1]));
        let from = self.at(if depths[0] < 0.0 { cut } else { from })?;
        let to = self.at(if depths[1] < 0.0 { cut } else { to })?;
        let along = to - from;
        // Of the line, the shares where it comes in and where it goes out.
        let (mut first, mut last) = (0.0_f32, 1.0_f32);
        for axis in 0..2 {
            let (start, step, end) = (from[axis], along[axis], self.picture[axis]);
            if step == 0.0 {
                if start < 0.0 || start > end {
                    return None;
                }
                continue;
            }
            let (one, other) = (-start / step, (end - start) / step);
            first = first.max(one.min(other));
            last = last.min(one.max(other));
        }
        (first < last).then(|| [from + along * first, from + along * last])
    }

    /// The part of a flat shape without hollows that is in the picture. Its corners stay in their order.
    pub fn shape(&self, corners: &[Vec3]) -> Vec<Vec2> {
        let near = self.near * 1.01;
        let mut left = cut(corners, |at| self.depth(at) - near);
        // Before they are in pixels: what is beside the eye is too far from the picture to be counted there.
        for (axis, way) in [self.axes[0], -self.axes[1]].into_iter().enumerate() {
            let aside = |at: Vec3| (at - self.eye).dot(way) * self.scale;
            let (one, other) = (self.middle[axis], self.picture[axis] - self.middle[axis]);
            left = cut(&left, |at| one * self.depth(at) + aside(at));
            left = cut(&left, |at| other * self.depth(at) - aside(at));
        }
        left.into_iter().filter_map(|at| self.at(at)).collect()
    }
}

/// What is left of a shape without hollows where `inside` is not under zero.
fn cut(corners: &[Vec3], inside: impl Fn(Vec3) -> f32) -> Vec<Vec3> {
    let mut left = Vec::with_capacity(corners.len() + 1);
    for (at, &corner) in corners.iter().enumerate() {
        let next = corners[(at + 1) % corners.len()];
        let (here, there) = (inside(corner), inside(next));
        if here >= 0.0 {
            left.push(corner);
        }
        if (here >= 0.0) != (there >= 0.0) {
            left.push(corner.lerp(next, here / (here - there)));
        }
    }
    left
}

#[cfg(test)]
mod tests {
    use kassets_render::View;

    use super::*;

    const PICTURE: Vec2 = Vec2::new(800.0, 600.0);

    /// Numbers that look like chance, the same at each run.
    struct Dice(u32);

    impl Dice {
        fn between(&mut self, low: f32, high: f32) -> f32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            low + (high - low) * (self.0 >> 8) as f32 / (1 << 24) as f32
        }
    }

    /// The whole picture, which nothing covers.
    fn framing(camera: Camera) -> Framing {
        let picture = Size::new(px(PICTURE.x), px(PICTURE.y));
        Framing::new((camera, 0.0), picture, 0.0)
    }

    fn on_the_ground(size: [f32; 3]) -> model::Bounds {
        let [width, height, depth] = size;
        model::Bounds {
            min: Vec3::new(-width / 2.0, 0.0, -depth / 2.0),
            max: Vec3::new(width / 2.0, height, depth / 2.0),
        }
    }

    /// Whether the box is between the eye and a point.
    fn hides(bounds: &model::Bounds, eye: Vec3, point: Vec3) -> bool {
        let along = point - eye;
        let (one, other) = ((bounds.min - eye) / along, (bounds.max - eye) / along);
        let first = one.min(other).max_element().max(0.0);
        let last = one.max(other).min_element().min(1.0);
        first < last
    }

    /// Whether a line goes through the other one, their very ends apart.
    fn cross(one: [Vec2; 2], other: [Vec2; 2]) -> bool {
        let [[a, b], [c, d]] = [one, other].map(|[from, to]| {
            let end = (to - from) * 0.01;
            [from + end, to - end]
        });
        let side = |from: Vec2, to: Vec2, point: Vec2| (to - from).perp_dot(point - from);
        side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
    }

    #[test]
    fn no_line_crosses_the_model_or_another_line() {
        let mut dice = Dice(20);
        for size in [
            [0.5, 0.9, 0.5],
            [0.004, 0.02, 0.004],
            [40.0, 12.0, 25.0],
            [2.0, 0.05, 3.0],
            [0.3, 2.0, 0.02],
        ] {
            let model = on_the_ground(size);
            let unit = model.size().length() / 2.0;
            let inside = model::Bounds {
                min: model.min + unit * 1e-3,
                max: model.max - unit * 1e-3,
            };
            let middle = model.min + model.size() / 2.0;
            let mut whole = 0;
            for _ in 0..4000 {
                let camera = Camera {
                    target: middle,
                    yaw: dice.between(-180.0, 180.0),
                    pitch: dice.between(0.0, 90.0),
                    distance: unit * dice.between(1.6, 8.0),
                    field_of_view: dice.between(25.0, 70.0),
                };
                let eye = camera.eye();
                let mut seen = 0;
                for line in lines(&camera, &model) {
                    if line.shown <= 0.0 {
                        continue;
                    }
                    seen += usize::from(line.shown > 0.5);
                    let [from, to] = line.ends;
                    let marks = line.ends.map(|at| [at - line.end, at + line.end]);
                    for [from, to] in [[from, to], marks[0], marks[1]] {
                        for step in 0..=8 {
                            let point = from.lerp(to, step as f32 / 8.0);
                            assert!(!hides(&inside, eye, point), "{size:?}: {camera:?}");
                        }
                    }
                }
                whole += usize::from(seen == 3);
                let marks = marks(&framing(camera), &model, &Beside::of(&model));
                let drawn: Vec<_> = marks.iter().filter(|mark| mark.shown > 0.0).collect();
                for (index, one) in drawn.iter().enumerate() {
                    for other in &drawn[..index] {
                        let pairs = (one.lines.iter())
                            .flat_map(|a| other.lines.iter().map(move |b| (*a, *b)));
                        for (a, b) in pairs {
                            assert!(!cross(a, b), "{size:?}: {camera:?}");
                        }
                    }
                }
            }
            assert!(whole > 2000, "{size:?}: three lines in {whole} of 4000");
        }
    }

    #[test]
    fn a_shape_is_cut_by_the_picture() {
        // Two metres over the ground, which goes on behind the eye.
        let camera = Camera {
            target: Vec3::Y,
            yaw: 0.0,
            pitch: 20.0,
            distance: 3.0,
            field_of_view: 40.0,
        };
        let seen = Seen::new(&framing(camera));
        let ground = |half: f32| {
            let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
            corners.map(|[x, z]| Vec3::new(x, 0.0, z) * half)
        };
        // One that is whole in the picture stays so.
        let small = ground(0.1);
        let whole: Vec<Vec2> = small.iter().filter_map(|at| seen.at(*at)).collect();
        assert_eq!(seen.shape(&small), whole);
        let wide = seen.shape(&ground(100.0));
        assert!(wide.len() > 2, "{wide:?}");
        for at in &wide {
            let is_in = at.cmpge(Vec2::splat(-0.1)).all() && at.cmple(PICTURE + 0.1).all();
            assert!(is_in, "{wide:?}");
        }
        // Its foot is all ground.
        assert!(wide.iter().any(|at| at.distance(PICTURE) < 0.1), "{wide:?}");
        let behind = ground(0.1).map(|at| at + camera.eye() * 3.0);
        assert!(seen.shape(&behind).is_empty());
    }

    #[test]
    fn a_factor_is_said_shortly() {
        for (factor, said) in [
            (0.885, "×0.89"),
            (100.0, "×100"),
            (2.54, "×2.54"),
            (1.42857, "×1.43"),
            (1.0, "×1"),
            (1.0004, "×1.0004"),
            (0.01, "×0.01"),
            (0.01234, "×0.012"),
            (0.000001, "×0.000001"),
            (1000000.0, "×1000000"),
        ] {
            assert_eq!(times(factor), said);
        }
    }

    #[test]
    fn each_line_says_what_it_measures() {
        let model = on_the_ground([0.42, 1.2, 0.05]);
        let camera = Camera::named(View::ThreeQuarters, &model, 4.0 / 3.0);
        let found = marks(&framing(camera), &model, &Beside::of(&model));
        let labels: Vec<String> = found.iter().map(|mark| length(mark.metres)).collect();
        assert_eq!(labels, ["42 cm", "5 cm", "1.2 m", "1.75 m"]);
        // The height is the one that goes up.
        let [foot, top] = found[2].lines[0];
        assert!(foot.y - top.y > 100.0, "{foot} {top}");

        let can = on_the_ground([0.1, 0.2, 0.1]);
        let found = marks(&framing(camera), &can, &Beside::of(&can));
        assert_eq!(length(found[3].metres), "11.5 cm");
    }

    #[test]
    fn a_line_is_cut_where_the_picture_ends() {
        let model = on_the_ground([4.0, 1.0, 1.0]);
        let camera = Camera {
            target: Vec3::ZERO,
            yaw: 0.0,
            pitch: 20.0,
            distance: 3.0,
            field_of_view: 40.0,
        };
        let found = marks(&framing(camera), &model, &Beside::of(&model));
        let ends = found[0].lines[0];
        let mut across = ends.map(|end| end.x);
        across.sort_by(f32::total_cmp);
        assert!(across[0].abs() < 0.1 && (across[1] - PICTURE.x).abs() < 0.1);
        // The person is not in the picture: it has no label.
        assert_eq!(found[3].shown, 0.0);
    }
}
