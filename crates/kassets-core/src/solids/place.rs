//! Where a shape or a part is.

use glam::{DMat3, DVec3, Mat4};

use super::{Refusal, number};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

/// Moved, turned and mirrored, in the order it was asked for, always around the origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    turn: DMat3,
    at: DVec3,
}

impl Place {
    pub const HERE: Self = Self {
        turn: DMat3::IDENTITY,
        at: DVec3::ZERO,
    };

    pub fn moved(&self, [x, y, z]: [f64; 3]) -> Result<Self, Refusal> {
        let by = DVec3::new(
            number(format_args!("the first number"), x)?,
            number(format_args!("the second number"), y)?,
            number(format_args!("the third number"), z)?,
        );
        let at = self.at + by;
        // Each move is near enough, and a thousand of them may not be.
        for v in at.to_array() {
            number(format_args!("the place it is moved to"), v)?;
        }
        Ok(Self { at, ..*self })
    }

    pub fn turned(&self, axis: Axis, degrees: f64) -> Result<Self, Refusal> {
        let (s, c) = sin_cos(number(format_args!("the angle"), degrees)?);
        let turn = match axis {
            Axis::X => [[1.0, 0.0, 0.0], [0.0, c, s], [0.0, -s, c]],
            Axis::Y => [[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]],
            Axis::Z => [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]],
        };
        Ok(self.then(DMat3::from_cols_array_2d(&turn)))
    }

    pub fn mirrored(&self, axis: Axis) -> Self {
        let mut flip = DVec3::ONE;
        flip[axis as usize] = -1.0;
        self.then(DMat3::from_diagonal(flip))
    }

    /// The place of what is placed so inside something that is itself placed.
    pub fn inside(&self, holder: &Place) -> Self {
        Self {
            turn: holder.turn * self.turn,
            at: holder.point(self.at),
        }
    }

    pub fn is_mirrored(&self) -> bool {
        self.turn.determinant() < 0.0
    }

    /// The place that a matrix of a file says: what it turns may also stretch. None for one that is no
    /// place, or out of reach. The last row may be as far from that of a place as a reader lets it be:
    /// it is then left out, and the place is exact.
    pub fn of_matrix(matrix: Mat4) -> Option<Self> {
        let matrix = matrix.as_dmat4();
        let is_affine = matrix.row(3).abs_diff_eq(glam::DVec4::W, 1e-5);
        let place = Self {
            turn: DMat3::from_mat4(matrix),
            at: matrix.w_axis.truncate(),
        };
        let mut numbers = place
            .turn
            .to_cols_array()
            .into_iter()
            .chain(place.at.to_array());
        let is_near = numbers.all(|v| v.is_finite() && v.abs() <= super::FARTHEST);
        (is_affine && is_near).then_some(place)
    }

    /// As [`Part::local`](crate::model::Part::local) holds it.
    pub fn matrix(&self) -> Mat4 {
        glam::DMat4::from_mat3_translation(self.turn, self.at).as_mat4()
    }

    pub(super) fn point(&self, point: DVec3) -> DVec3 {
        self.turn * point + self.at
    }

    pub(super) fn direction(&self, direction: DVec3) -> DVec3 {
        self.turn * direction
    }

    /// Where a point that is here was before it was placed so. A turn only turns and mirrors: it is
    /// undone by its transpose.
    pub(super) fn point_back(&self, point: DVec3) -> DVec3 {
        self.turn.transpose() * (point - self.at)
    }

    pub(super) fn direction_back(&self, direction: DVec3) -> DVec3 {
        self.turn.transpose() * direction
    }

    fn then(&self, turn: DMat3) -> Self {
        Self {
            turn: turn * self.turn,
            at: turn * self.at,
        }
    }
}

/// The sine and the cosine of an angle in degrees, exact for a quarter of a turn.
pub(super) fn sin_cos(degrees: f64) -> (f64, f64) {
    let degrees = degrees % 360.0;
    let quarters = (degrees / 90.0).round();
    let rest = (degrees - quarters * 90.0).to_radians();
    let (s, c) = (libm::sin(rest), libm::cos(rest));
    match (quarters as i32).rem_euclid(4) {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

#[cfg(test)]
mod tests {
    use glam::{Vec3, Vec4};

    use super::*;

    #[test]
    fn a_matrix_that_a_file_opens_with_is_a_place() {
        let mut matrix = Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0));
        // As far as the reader of glTF lets it be.
        matrix.x_axis.w = 5e-6;
        let place = Place::of_matrix(matrix).expect("a place");
        assert_eq!(place.matrix().row(3), Vec4::W);
        assert_eq!(place.matrix().w_axis, Vec4::new(1.0, 2.0, 3.0, 1.0));
        matrix.x_axis.w = 1e-3;
        assert!(Place::of_matrix(matrix).is_none());
    }
}
