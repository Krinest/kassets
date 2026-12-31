//! What a rope is tied to: the fixings on it, and at how many metres of its line each one is. `docs/ropes.md` says it
//! for whoever writes one.

use glam::DVec3;
use serde::Serialize;

use crate::Model;
use crate::changes::Looks;
use crate::fixings::{Judge, names};
use crate::made_of::{Ends, Fixing, MadeOf};
use crate::report::{Finding, FindingKind};
use crate::solids::Rope;

/// Two places on a line that are as near to a point, to this, in metres.
const ALIKE: f64 = 1e-5;

/// Where a point is along a rope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Along {
    /// How many metres of the line there are before the nearest place, the first of two that are as near.
    pub metres: f64,
    /// The metres of another place as near, on another bit of the line.
    pub also: Option<f64>,
    /// The nearest place, in the space of the line.
    pub at: [f64; 3],
}

/// The nearest place to a point on the line of a rope, in the space of its line. Two bits of the line that follow
/// each other are one place: a point near a corner is as near to both.
pub fn along(rope: &Rope, point: [f64; 3]) -> Along {
    let point = DVec3::from_array(point);
    let at = |it: &[f64; 4]| DVec3::new(it[0], it[1], it[2]);
    // For each bit, how far it is and where.
    let bits: Vec<(f64, f64, DVec3)> = (rope.line.windows(2))
        .map(|pair| {
            let (from, to) = (at(&pair[0]), at(&pair[1]));
            let step = to - from;
            let long = step.length_squared();
            let share = match long > 0.0 {
                true => ((point - from).dot(step) / long).clamp(0.0, 1.0),
                false => 0.0,
            };
            let near = from + step * share;
            let metres = pair[0][3] + (pair[1][3] - pair[0][3]) * share;
            (point.distance(near), metres, near)
        })
        .collect();
    let nearest = bits.iter().map(|it| it.0).fold(f64::INFINITY, f64::min);
    // The bits that are as near, in runs of bits that follow each other: each run is one place.
    let mut places: Vec<(f64, f64, DVec3)> = Vec::new();
    let mut last: Option<usize> = None;
    for (rank, &bit) in bits.iter().enumerate() {
        if bit.0 > nearest + ALIKE {
            continue;
        }
        let follows = last.is_some_and(|last| last + 1 == rank);
        last = Some(rank);
        match places.last_mut() {
            Some(place) if follows => {
                if bit.0 < place.0 {
                    *place = bit;
                }
            }
            _ => places.push(bit),
        }
    }
    // A line has a bit at least.
    let (_, metres, near) = places.first().copied().unwrap_or((0.0, 0.0, point));
    Along {
        metres,
        also: places.get(1).map(|it| it.1),
        at: near.to_array(),
    }
}

/// What is said of a place that is as near to two bits of a rope. None when there is one.
pub fn doubt(who: &str, rope: &str, along: &Along) -> Option<String> {
    let also = along.also?;
    let (first, also) = (metres(along.metres), metres(also));
    Some(format!(
        "{who} is as near to the rope {rope} at {first} m and at {also} m, and takes {first} m: move the point to one of them"
    ))
}

/// To the millimetre, as it is read.
fn metres(metres: f64) -> f64 {
    (metres * 1000.0).round() / 1000.0 + 0.0
}

/// A rope for whoever reads.
#[derive(Clone, Debug, Serialize)]
pub struct RopeFacts {
    /// Of its part.
    pub path: String,
    pub width: f64,
    /// At rest, in metres.
    pub length: f64,
    /// As in a build: `x`, `y`, `z` in the space of its part, then the metres before the point.
    pub line: Vec<[f64; 4]>,
    /// The fixings that hold it, in the order of their points.
    pub ties: Vec<TieFacts>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TieFacts {
    /// Of its point.
    pub fixing: String,
    pub along: f64,
    /// Another place as near, on another bit of the line.
    pub also: Option<f64>,
    /// The part at the other end. None when it is outside.
    pub other: Option<String>,
    #[serde(skip)]
    pub what: Option<String>,
}

/// The ropes of a model that `looks` dresses, in the order of their parts, with what holds them. What a variant
/// hides is not there, nor a fixing that does not hold.
pub fn facts(model: &Model, made_of: &MadeOf, looks: &Looks) -> Vec<RopeFacts> {
    let has_ropes = made_of.ropes.iter().any(Option::is_some);
    if !has_ropes {
        return Vec::new();
    }
    let identities = identities_of(model, made_of);
    let holding = made_of.fixings.iter();
    let holding: Vec<&Fixing> = holding.filter(|it| made_of.is_on_rope(it)).collect();
    let all = holding.iter().copied();
    let mut judge = Judge::new((model, made_of), Some(looks), &identities, all);
    // Of one that takes too long to look at, nothing is known: the fixings say it.
    let holds: Vec<bool> = (holding.iter())
        .map(|fixing| judge.of(fixing).is_ok_and(|it| it.left_out.is_none()))
        .collect();
    let ropes = made_of.ropes.iter().enumerate();
    let ropes = ropes.filter(|(part, _)| !looks.hides(*part));
    let ropes = ropes.filter_map(|(part, rope)| Some((part, rope.as_deref()?)));
    let facts = ropes.map(|(part, rope)| {
        let ties = holding.iter().zip(&holds).filter(|(_, holds)| **holds);
        let ties = ties.flat_map(|(fixing, _)| ties_of(fixing, part));
        let ties = ties.map(|(fixing, end, other)| {
            let along = along(rope, fixing.ends.all()[end].place.at());
            let (who, name) = names(
                (model, made_of),
                &identities,
                fixing,
                &fixing.ends.all()[end],
            );
            TieFacts {
                fixing: model.part_path(fixing.point),
                along: along.metres,
                also: along.also,
                other: other.map(|other| model.part_path(other)),
                what: doubt(&who, &name, &along),
            }
        });
        RopeFacts {
            path: model.part_path(part),
            width: rope.width,
            length: rope.line.last().map_or(0.0, |it| it[3]),
            line: rope.line.clone(),
            ties: ties.collect(),
        }
    });
    facts.collect()
}

/// The ends of a fixing that are on a part, each with the part at the other end: None for an anchor.
pub(crate) fn ties_of(fixing: &Fixing, part: usize) -> Vec<(&Fixing, usize, Option<usize>)> {
    match &fixing.ends {
        Ends::Anchored(end) if end.part == part => vec![(fixing, 0, None)],
        Ends::Anchored(_) => Vec::new(),
        Ends::Between([one, other]) => {
            let mut ties = Vec::new();
            if one.part == part {
                ties.push((fixing, 0, Some(other.part)));
            }
            if other.part == part {
                ties.push((fixing, 1, Some(one.part)));
            }
            ties
        }
    }
}

/// What an engine holds each part by, or their names when that takes too many bytes.
fn identities_of(model: &Model, made_of: &MadeOf) -> Vec<String> {
    let mut left = 16 << 20;
    let identities = made_of.identities(model, &mut left);
    let names = || model.parts.iter().map(|part| part.name.clone()).collect();
    identities.unwrap_or_else(names)
}

impl RopeFacts {
    /// What is said of the ties that are as near to two places.
    pub fn findings(&self) -> Vec<Finding> {
        let said = self.ties.iter().filter_map(|tie| {
            let what = tie.what.clone()?;
            let path = tie.fixing.clone();
            let finding = Finding::new(FindingKind::TwoPlaces, path.clone(), what);
            Some(finding.about(Some(path), None))
        });
        said.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solids::{Budget, Detail, RopeAsked, rope as made};

    /// What a game keeps of a bit of a rope: the metres where it starts and ends, as the rope was made.
    type Bit = [f64; 2];

    /// Cuts the bit that holds `at` in two there, as `docs/ropes.md` tells a game to.
    fn cut(bits: &mut Vec<Bit>, at: f64) {
        let found = bits.iter().position(|[from, to]| *from < at && at < *to);
        let rank = found.expect("a cut inside a bit");
        let [from, to] = bits[rank];
        bits.splice(rank..=rank, [[from, at], [at, to]]);
    }

    #[test]
    fn a_rope_that_is_cut_twice_keeps_its_metres() {
        // The line of a build: a cord of 10 m between two posts 9.8 m apart, and a lamp in its middle.
        let asked = RopeAsked {
            points: &[[0.0, 4.0, 0.0], [9.8, 4.0, 0.0]],
            width: 0.012,
            lengths: &[10.0],
        };
        let shape = made(&asked, Detail::Fine, &mut Budget::default()).unwrap();
        let rope = shape.rope().unwrap();
        assert_eq!(rope.line.last().unwrap()[3], 10.0);
        let lowest = rope
            .line
            .iter()
            .min_by(|a, b| a[1].total_cmp(&b[1]))
            .unwrap();
        let lamp = along(&rope, [lowest[0], lowest[1], lowest[2]]);
        assert!((lamp.metres - 5.0).abs() < 0.1, "{lamp:?}");
        assert_eq!(lamp.also, None);

        let mut bits: Vec<Bit> = vec![[0.0, rope.line.last().unwrap()[3]]];
        cut(&mut bits, 3.0);
        cut(&mut bits, 7.0);
        let lengths: Vec<f64> = bits.iter().map(|[from, to]| to - from).collect();
        assert_eq!(lengths, [3.0, 4.0, 3.0]);
        let holder = bits
            .iter()
            .position(|[from, to]| *from <= lamp.metres && lamp.metres <= *to);
        assert_eq!(holder, Some(1));
    }

    fn rope(points: &[[f64; 3]]) -> Rope {
        let mut metres = 0.0;
        let mut line: Vec<[f64; 4]> = Vec::new();
        for point in points {
            if let Some(last) = line.last() {
                let from = DVec3::new(last[0], last[1], last[2]);
                metres += from.distance(DVec3::from_array(*point));
            }
            line.push([point[0], point[1], point[2], metres]);
        }
        Rope { width: 0.02, line }
    }

    #[test]
    fn a_corner_of_the_line_is_one_place() {
        let corner = rope(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]]);
        // Inside the corner, as near to both bits.
        let inside = along(&corner, [0.9, 0.1, 0.0]);
        assert_eq!(inside.also, None);
        assert!((inside.metres - 0.9).abs() < 1e-9 || (inside.metres - 1.1).abs() < 1e-9);
        // Outside it, both meet at the corner.
        let outside = along(&corner, [1.1, -0.1, 0.0]);
        assert_eq!(
            outside,
            Along {
                metres: 1.0,
                also: None,
                at: [1.0, 0.0, 0.0]
            }
        );
    }

    #[test]
    fn a_line_that_comes_back_has_two_places() {
        let back = rope(&[
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            [4.0, 0.0, 0.03],
            [0.0, 0.0, 0.03],
        ]);
        let found = along(&back, [2.0, 0.0, 0.015]);
        assert!((found.metres - 2.0).abs() < 1e-9, "{found:?}");
        assert!((found.also.unwrap() - 6.03).abs() < 1e-9, "{found:?}");
        assert_eq!(found.at, [2.0, 0.0, 0.0]);
        let said = doubt("the fixing \"ring\"", "\"cord\"", &found).unwrap();
        assert_eq!(
            said,
            "the fixing \"ring\" is as near to the rope \"cord\" at 2 m and at 6.03 m, and takes 2 m: move the point to one of them"
        );
        // Nearer to one of them, nothing is said.
        assert_eq!(along(&back, [2.0, 0.0, 0.01]).also, None);
    }
}
