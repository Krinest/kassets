//! Broken lines whose corners are rounded.

use std::f64::consts::PI;

use glam::DVec3;

use super::{Detail, NEAR, Refusal, Said};

/// In how many flat faces an arc is cut. `turn` is in radians.
pub(super) fn steps(detail: Detail, radius: f64, turn: f64) -> usize {
    // A light arc may be one face: its normals still turn with it.
    let widest = match detail {
        Detail::Fine => 36_f64,
        Detail::Light => 100.0,
    }
    .to_radians();
    // For a radius under the tolerance, the widest face decides.
    let depth = (1.0 - detail.tolerance() / radius.max(1e-9)).max(-1.0);
    let face = (2.0 * libm::acos(depth)).min(widest);
    ((turn / face - 1e-9).ceil() as usize).clamp(1, 256)
}

/// A point of a line, with what it becomes.
pub(super) enum Corner {
    Sharp(DVec3),
    Round {
        centre: DVec3,
        /// From the centre to where the arc starts and to where it ends.
        ends: [DVec3; 2],
        turn: f64,
        steps: usize,
    },
}

impl Corner {
    pub fn count(&self) -> usize {
        match self {
            Self::Sharp(_) => 1,
            Self::Round { steps, .. } => steps + 1,
        }
    }

    /// The points, each with whether it is on an arc.
    pub fn points(&self) -> impl Iterator<Item = (DVec3, bool)> + '_ {
        (0..self.count()).map(move |step| match self {
            Self::Sharp(at) => (*at, false),
            Self::Round {
                centre,
                ends: [start, end],
                turn,
                steps,
            } => {
                let t = step as f64 / *steps as f64;
                let from = libm::sin((1.0 - t) * turn);
                let to = libm::sin(t * turn);
                let out = (*start * from + *end * to) / libm::sin(*turn);
                (*centre + out, true)
            }
        })
    }
}

/// A line, by its points and the radius of each. That of its first and of its last point is not
/// looked at: they are no corners. `sharpest` is the most it may turn where it has no radius, in
/// degrees.
pub(super) fn corners(
    points: &[(DVec3, f64)],
    detail: Detail,
    sharpest: f64,
) -> Result<Vec<Corner>, Refusal> {
    // Each with its number for who wrote it, from 1. A point said twice is one.
    let mut line: Vec<(usize, DVec3, f64)> = Vec::with_capacity(points.len());
    for (index, &(at, radius)) in points.iter().enumerate() {
        match line.last_mut() {
            Some(last) if last.1.distance(at) < NEAR => last.2 = last.2.max(radius),
            _ => line.push((index + 1, at, radius)),
        }
    }
    if line.len() < 2 {
        return Err(Refusal::new("all the points of the line are in one place"));
    }
    let mut corners = vec![Corner::Sharp(line[0].1)];
    // What the corner before takes of the line between both.
    let mut before = Taken {
        number: line[0].0,
        radius: 0.0,
        cut: 0.0,
    };
    for around in line.windows(3) {
        let [(_, last, _), (number, at, radius), (_, next, _)] = [around[0], around[1], around[2]];
        let (back, ahead) = ((last - at).normalize(), (next - at).normalize());
        let turn = libm::atan2(back.cross(ahead).length(), -back.dot(ahead));
        if turn > PI - 0.002 {
            return Err(Refusal::new(format!(
                "the line goes back on itself at point {number}"
            )));
        }
        let half = turn / 2.0;
        // So little that nobody would see the arc.
        let is_round = radius > 0.0 && turn > 0.01;
        if !is_round && turn > sharpest.to_radians() {
            return Err(Refusal::new(format!(
                "the line turns back at point {number}, which has no radius"
            )));
        }
        let cut = if is_round {
            radius * libm::tan(half)
        } else {
            0.0
        };
        let taken = Taken {
            number,
            radius,
            cut,
        };
        fits(&before, &taken, last.distance(at))?;
        before = taken;
        corners.push(if is_round {
            let centre = at + (back + ahead).normalize() * (radius / libm::cos(half));
            Corner::Round {
                centre,
                ends: [at + back * cut - centre, at + ahead * cut - centre],
                turn,
                steps: steps(detail, radius, turn),
            }
        } else {
            Corner::Sharp(at)
        });
    }
    let [(_, last, _), (number, at, _)] = [line[line.len() - 2], line[line.len() - 1]];
    let end = Taken {
        number,
        radius: 0.0,
        cut: 0.0,
    };
    fits(&before, &end, last.distance(at))?;
    corners.push(Corner::Sharp(at));
    Ok(corners)
}

/// What a corner takes of the lines on each side of it.
struct Taken {
    number: usize,
    radius: f64,
    cut: f64,
}

/// Whether two corners that follow each other have room for their arcs.
fn fits(one: &Taken, other: &Taken, length: f64) -> Result<(), Refusal> {
    let needed = one.cut + other.cut;
    if needed <= length + 1e-9 {
        return Ok(());
    }
    let what = if one.cut > 0.0 && other.cut > 0.0 {
        format!(
            "the radii of points {} and {} need {} between them, and there is {}",
            one.number,
            other.number,
            Said(needed),
            Said(length)
        )
    } else {
        let corner = if one.cut > 0.0 { one } else { other };
        format!(
            "the radius of point {} is {}, and there is room for {}",
            corner.number,
            Said(corner.radius),
            Said(corner.radius * length / needed)
        )
    };
    Err(Refusal::new(what))
}
