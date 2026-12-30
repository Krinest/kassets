//! Where a part is, from the one that holds it: an FBX says a move, a turn around each axis and a
//! size, where the model has a matrix.

use glam::{DVec3, Vec4};

use super::records::{Record, record};
use super::{CENTIMETRES, WriteError, model};
use crate::model::Part;
use crate::report::quoted;

/// How far from a right angle two axes may be, as in a GLB: what is left of the shorter numbers of
/// a turn.
const ACROSS: f64 = 1e-4;

/// The three properties that say the place of a part.
pub(super) fn place(part: &Part) -> Result<[Record; 3], WriteError> {
    let [moved, turn, size] = values(part)?;
    Ok([
        property("Lcl Translation", moved),
        property("Lcl Rotation", turn),
        property("Lcl Scaling", size),
    ])
}

/// What they say: the move in centimetres, the turn around X, then Y, then Z in degrees, and the
/// size.
///
/// One that is sheared is refused, as in a GLB: written on its points, the parts it holds and those
/// that use the same mesh would have to change too.
pub(super) fn values(part: &Part) -> Result<[DVec3; 3], WriteError> {
    let wrong = |what: &str| {
        let name = quoted(&part.name);
        model(format!("the place of the part {name} {what}"))
    };
    let local = part.local;
    if !local.is_finite() {
        return Err(wrong("is not a number"));
    }
    if !local.row(3).abs_diff_eq(Vec4::W, 1e-5) {
        return Err(wrong("is not one of a place, a turn and a size"));
    }
    let axes = [local.x_axis, local.y_axis, local.z_axis].map(|axis| axis.truncate().as_dvec3());
    let [x, y, z] = axes;
    let straight = DVec3::new(x.x, y.y, z.z);
    let is_straight = [x.y, x.z, y.x, y.z, z.x, z.y].iter().all(|&v| v == 0.0);
    let (turn, size) = if is_straight {
        // Two sizes below 0 are half a turn around the third axis, and an engine that reads the turn
        // alone, as the forward of an object, has to see it. Three are that turn around X, and a
        // mirror along X, as below. One alone is a mirror, kept along its own axis.
        let half_turn = match straight.to_array().map(|size| size < 0.0) {
            [_, true, true] => Some(DVec3::X),
            [true, false, true] => Some(DVec3::Y),
            [true, true, false] => Some(DVec3::Z),
            _ => None,
        };
        match half_turn {
            Some(axis) => (axis * 180.0, straight * (axis * 2.0 - DVec3::ONE)),
            None => (DVec3::ZERO, straight),
        }
    } else {
        let [a, b, c] = axes.map(DVec3::normalize_or_zero);
        let across = |a: DVec3, b: DVec3| a.dot(b).abs() <= ACROSS;
        if !(across(a, b) && across(b, c) && across(c, a)) {
            return Err(wrong("is sheared, which an FBX cannot say"));
        }
        let turned = right_angled(a, b, c);
        let [u, v, w] = turned;
        // In a mirror, X goes the other way.
        let size = DVec3::new(x.dot(u), y.dot(v), z.dot(w));
        (angles(turned), size)
    };
    let moved = local.w_axis.truncate().as_dvec3() * CENTIMETRES;
    Ok([moved, turn, size])
}

/// Three axes that a turn gives, along those of a part, of length 1 or 0. Nothing says where one of
/// length 0 goes: any that is across the others will do.
fn right_angled(x: DVec3, y: DVec3, z: DVec3) -> [DVec3; 3] {
    let any = |axis: DVec3| {
        axis.try_normalize()
            .map(|axis| axis.any_orthonormal_vector())
    };
    let v = y.try_normalize();
    let v = v.or_else(|| z.cross(x).try_normalize());
    let v = v.or_else(|| any(x)).or_else(|| any(z)).unwrap_or(DVec3::Y);
    let w = (z - v * v.dot(z)).try_normalize();
    let w = w.or_else(|| x.cross(v).try_normalize());
    let w = w.unwrap_or_else(|| v.any_orthonormal_vector());
    [v.cross(w), v, w]
}

/// The turn around X, then around Y, then around Z, in degrees.
///
/// Around 90 degrees on Y the two others turn around the same axis: the one on Z is taken first,
/// and the one on X is what is left of the turn once it is undone. By `libm`, that gives the same
/// bytes on every machine.
fn angles([u, v, w]: [DVec3; 3]) -> DVec3 {
    let z = libm::atan2(u.y, u.x);
    let y = libm::atan2(-u.z, (u.x * u.x + u.y * u.y).sqrt());
    DVec3::new(around_x(z, [v, w]), y, z).map(f64::to_degrees)
}

/// The turn around X of axes turned around Z by `z`, in radians: what is left once the turns
/// around Z and Y are undone.
pub(super) fn around_x(z: f64, [v, w]: [DVec3; 2]) -> f64 {
    let (sin, cos) = libm::sincos(z);
    libm::atan2(sin * w.x - cos * w.y, cos * v.y - sin * v.x)
}

/// One that an animation may move: tools look for that letter.
fn property(name: &str, value: DVec3) -> Record {
    let head = [name, name, "", "A"];
    let property = head.into_iter().fold(record("P"), Record::value);
    // -0 is 0.
    let value = value + DVec3::ZERO;
    value.to_array().into_iter().fold(property, Record::value)
}
