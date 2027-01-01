//! Where a shape or a part is.

use glam::{DMat3, DQuat, DVec3, Mat4, Quat};

use super::{Refusal, number};

/// What a few turns that follow each other may leave of a number.
const NOISE: f64 = 1e-12;
/// A turn that a file says in 32 bits is nearer than this to one that keeps the lengths.
const TURNED: f64 = 1e-5;
/// Under this, two ways are along each other.
const ALONG: f64 = 1e-6;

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

    /// The same thing where a hand puts it: its own origin is at `at`, and it is turned there around the
    /// vertical of what holds it, over the turn, the size and the mirror that it has.
    pub fn put(&self, at: [f64; 3], degrees: f64) -> Result<Self, Refusal> {
        // Not by the way there from where it was: a sum of two numbers may not be the one that was given.
        let Self { at, .. } = Self::HERE.moved(at)?;
        Ok(Self {
            at,
            ..self.turned(Axis::Y, degrees)?
        })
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

    /// The place of a point: where it is, its +Z and its +Y, without the size of what holds it. The
    /// third axis follows from these two, so that a point is never a mirror. None when they are flat,
    /// or along each other.
    pub fn as_point(&self) -> Option<Self> {
        let z = self.turn.z_axis.try_normalize()?;
        let y = self.turn.y_axis.try_normalize()?;
        let up = y - z * z.dot(y);
        if up.length() < ALONG {
            return None;
        }
        let y = up.normalize();
        let turn = DMat3::from_cols(y.cross(z), y, z);
        Some(Self { turn, ..*self }.without_noise())
    }

    /// The place of what is placed so, once a point of it that is at `own` is brought to `other`: it is
    /// moved and turned, and stays as large and as mirrored as it was. Both are places of points.
    pub fn onto(&self, own: &Self, other: &Self) -> Result<Self, Refusal> {
        // A point only turns: it is undone by its transpose.
        let turn = other.turn * own.turn.transpose();
        let at = other.at + turn * (self.at - own.at);
        for v in at.to_array() {
            number(format_args!("the place it is brought to"), v)?;
        }
        let turn = turn * self.turn;
        Ok(Self { turn, at }.without_noise())
    }

    /// The place, in what is placed as `holder`, of what is placed so beside it. `holder` may have a size. None when
    /// it is flat.
    pub fn within(&self, holder: &Self) -> Option<Self> {
        let back = match holder.size() {
            None => holder.turn.transpose(),
            Some(size) if size.determinant() != 0.0 => size.inverse(),
            Some(_) => return None,
        };
        let place = Self {
            turn: back * self.turn,
            at: back * (self.at - holder.at),
        };
        place.numbers().all(f64::is_finite).then_some(place)
    }

    /// What it makes of a length of what is placed so, with its turn. None when it keeps the lengths.
    pub fn size(&self) -> Option<DMat3> {
        let kept = self.turn.transpose() * self.turn;
        let keeps = kept.abs_diff_eq(DMat3::IDENTITY, TURNED);
        (!keeps).then_some(self.turn)
    }

    /// The turn of the place of a point, whose axes are of length 1.
    pub fn turn(&self) -> Quat {
        DQuat::from_mat3(&self.turn).as_quat()
    }

    /// The place of what takes the place of a thing that is here. The thing was made at `from`: what
    /// was done with it since is done to the other, which is made at `by`. None when the first was made
    /// flat, as nothing then tells what was done with it.
    pub fn instead(&self, from: &Self, by: &Self) -> Option<Self> {
        // To the last bit: nearly every model leaves its root where it is.
        if from == by {
            return Some(*self);
        }
        if from.turn.determinant() == 0.0 {
            return None;
        }
        let turn = self.turn * from.turn.inverse();
        let since = Self {
            turn,
            at: self.at - turn * from.at,
        };
        let place = by.inside(&since).without_noise();
        (place.turn.is_finite() && place.at.is_finite()).then_some(place)
    }

    /// How far a thing that was made at `from` was turned around the vertical since, in degrees, by what
    /// put it here. None when it was laid down, mirrored or made of another size too.
    pub(crate) fn turned_since(&self, from: &Self) -> Option<f64> {
        let turn = self.turn * from.turn_back()?;
        let (x, z) = (turn.x_axis, turn.z_axis);
        let around = (z.x - x.z).atan2(x.x + z.z);
        let is_all = turn.abs_diff_eq(DMat3::from_rotation_y(around), ALONG);
        is_all.then_some(around.to_degrees())
    }

    /// From the space of what holds what is placed so to its own, for a way from one point to another.
    /// None when it is flat: nothing then tells where such a way was.
    pub(crate) fn turn_back(&self) -> Option<DMat3> {
        let back = self.turn.inverse();
        (self.turn.determinant() != 0.0 && back.is_finite()).then_some(back)
    }

    pub fn at(&self) -> [f64; 3] {
        self.at.to_array()
    }

    /// A turn and the one that undoes it leave exactly none: what is next to 0, 1 or -1 is it.
    fn without_noise(&self) -> Self {
        let exact = |v: f64| {
            let whole = v.round();
            let is_noise = whole.abs() <= 1.0 && (v - whole).abs() < NOISE;
            // Without the sign of a zero.
            if is_noise { whole + 0.0 } else { v }
        };
        Self {
            turn: DMat3::from_cols_array(&self.turn.to_cols_array().map(exact)),
            at: DVec3::from_array(self.at.to_array().map(exact)),
        }
    }

    /// Its numbers, all of them, to tell it from another one to the last bit.
    pub(super) fn numbers(&self) -> impl Iterator<Item = f64> + use<> {
        let turn = self.turn.to_cols_array().into_iter();
        turn.chain(self.at.to_array())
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

    /// All its numbers, to the last bit.
    pub(super) fn bits(&self) -> [u64; 12] {
        let mut bits = [0; 12];
        let numbers = self.turn.to_cols_array().into_iter();
        for (bits, number) in bits.iter_mut().zip(numbers.chain(self.at.to_array())) {
            *bits = number.to_bits();
        }
        bits
    }

    pub(crate) fn point(&self, point: DVec3) -> DVec3 {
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

    #[test]
    fn what_a_hand_puts_turns_over_what_it_was() {
        let place = Place::HERE.mirrored(Axis::X).moved([4.0, 0.0, 1.0]);
        let place = place.unwrap().put([0.1, 0.2, 0.3], 90.0).unwrap();
        assert_eq!(place.at(), [0.1, 0.2, 0.3]);
        assert!(place.is_mirrored());
        // What went to its +X goes to -X by the mirror, then to +Z by the turn.
        let matrix = place.matrix();
        assert_eq!(matrix.x_axis, Vec4::new(0.0, 0.0, 1.0, 0.0));
        assert_eq!(matrix.z_axis, Vec4::new(1.0, 0.0, 0.0, 0.0));
        assert!(place.put([0.0, 1e7, 0.0], 0.0).is_err());
    }

    #[test]
    fn what_takes_a_place_is_moved_and_mirrored_as_the_first_was() {
        let raised = |y: f64| Place::HERE.moved([0.0, y, 0.0]).unwrap();
        let done = |from: Place| {
            let turned = from.turned(Axis::Y, 37.0).unwrap().mirrored(Axis::X);
            turned.moved([4.1, 0.3, -2.7]).unwrap()
        };
        let (from, by) = (raised(0.1), raised(0.35));
        // At the same place, nothing is counted again: no bit changes.
        assert_eq!(done(from).instead(&from, &from), Some(done(from)));

        let place = done(from).instead(&from, &by).unwrap();
        assert!(place.is_mirrored());
        let far = place.matrix().to_cols_array().into_iter();
        let far = far.zip(done(by).matrix().to_cols_array());
        assert!(far.clone().all(|(a, b)| (a - b).abs() < 1e-6), "{place:?}");

        let flat = Place::of_matrix(Mat4::from_scale(Vec3::new(1.0, 0.0, 1.0))).unwrap();
        assert_eq!(flat.instead(&flat, &by), None);
    }
}
