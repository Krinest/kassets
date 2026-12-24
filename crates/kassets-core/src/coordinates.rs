//! What the texture coordinates of a part are worth to lay another texture with: the renderer draws
//! by it, and an export writes by it. `docs/changes.md` says the rule.

use glam::{Mat3, Vec2, Vec3};

use crate::changes::Length;

/// What the texture coordinates of a surface are worth, on the part that shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Coordinates {
    /// There are none, or they are all at one point.
    None,
    /// One of them is not as long everywhere: a length measured on them would be wrong.
    Uneven,
    /// How long one of them is, in metres.
    Even(f32),
}

/// How a texture is laid on a surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Laid {
    /// With the coordinates of the model, so many times as large.
    With(f32),
    /// Without them, along the three axes of the part: how long its pattern is, in metres.
    Along(f32),
}

/// The length of a pattern nobody said, on a surface without coordinates.
const USUAL_PATTERN: f32 = 1.0;

impl Coordinates {
    /// How far from the mean a length may be, in one direction or another, and on how much of the
    /// surface. The bars of the demo chair pass, a picture stretched twice in one direction does not.
    const NEAR: f32 = 1.25;
    const MOST: f32 = 0.5;
    /// The triangles that are measured: a large shape is known from some of them.
    const MEASURED: usize = 10_000;

    /// `corners` gives those of each triangle: their places in the model, in metres, and where the
    /// picture is read there.
    pub fn of(triangles: usize, corners: impl Fn(usize) -> [(Vec3, Vec2); 3]) -> Self {
        let step = (triangles / Self::MEASURED).max(1);
        let (mut area, mut uv_area) = (0.0_f32, 0.0_f32);
        // Of each triangle: its area, and the squares of the longest and of the shortest length of a
        // coordinate on it.
        let mut lengths = Vec::new();
        for triangle in (0..triangles).step_by(step) {
            let [(a, at), (b, bt), (c, ct)] = corners(triangle);
            let (e, f) = (b - a, c - a);
            let (p, q) = (bt - at, ct - at);
            let twice = p.perp_dot(q);
            let own = e.cross(f).length() / 2.0;
            area += own;
            uv_area += twice.abs() / 2.0;
            let (u, v) = ((e * q.y - f * p.y) / twice, (f * p.x - e * q.x) / twice);
            // The squares of the singular values of the matrix whose columns are these two.
            let (mean, apart) = (
                (u.length_squared() + v.length_squared()) / 2.0,
                (u.length_squared() - v.length_squared()) / 2.0,
            );
            let half = apart.hypot(u.dot(v));
            lengths.push((own, mean + half, mean - half));
        }
        let length = (area / uv_area).sqrt();
        if !(length.is_finite() && length > 0.0) {
            return Self::None;
        }
        let [least, most] = [length / Self::NEAR, length * Self::NEAR].map(|side| side * side);
        // What is not a number, on a triangle without coordinates, is not even.
        let even = lengths
            .iter()
            .filter(|(_, long, short)| *long <= most && *short >= least);
        let even: f32 = even.map(|(own, ..)| own).sum();
        if even >= area * Self::MOST {
            Self::Even(length)
        } else {
            Self::Uneven
        }
    }

    /// How a texture is laid on such a surface when its pattern is said to be this long.
    pub fn laid(self, pattern: Option<Length>) -> Laid {
        let pattern = pattern.map(Length::get);
        match (self, pattern) {
            (Self::Even(length), Some(pattern)) => Laid::With(length / pattern),
            (Self::Even(_) | Self::Uneven, None) => Laid::With(1.0),
            (Self::Uneven | Self::None, _) => Laid::Along(pattern.unwrap_or(USUAL_PATTERN)),
        }
    }
}

/// The axes of a part, turned so that a picture is upright on it whatever tool made the model: the
/// right, the top, and the one towards who looks. The same as `axes_of` in `model.wgsl`.
pub(crate) fn axes_of(world: Mat3) -> Mat3 {
    let axes = [world.x_axis, world.y_axis, world.z_axis].map(|axis| axis.normalize_or_zero());
    // The one nearest to the height, then the one nearest to the width of the two others.
    let mut high = 1;
    for other in [0, 2] {
        if axes[other].y.abs() > axes[high].y.abs() {
            high = other;
        }
    }
    let (mut wide, other) = ((high + 1) % 3, (high + 2) % 3);
    if axes[other].x.abs() > axes[wide].x.abs() {
        wide = other;
    }
    let towards = |axis: Vec3, along: f32| if along >= 0.0 { axis } else { -axis };
    let up = towards(axes[high], axes[high].y).normalize_or(Vec3::Y);
    let across = towards(axes[wide], axes[wide].x);
    // A flat part, or one that leans, has no such three axes.
    let upright = up.cross(Vec3::Z).normalize_or(Vec3::X);
    let right = (across - up * across.dot(up)).normalize_or(upright);
    Mat3::from_cols(right, up, right.cross(up))
}
