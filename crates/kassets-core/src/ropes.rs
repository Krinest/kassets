//! What a rope is tied to: the fixings on it, and at how many metres of its line each one is. `docs/ropes.md` says it
//! for whoever writes one.

use std::collections::HashMap;

use glam::{DVec2, DVec3, Mat4};
use serde::Serialize;

use crate::Model;
use crate::changes::Looks;
use crate::engine::breaks::is_gone;
use crate::fixings::{FixingFacts, REACH, Reason};
use crate::made_of::MadeOf;
use crate::report::{Finding, FindingKind};
use crate::solids::Rope;

/// Two places on a line that are as near to a point, to this, in metres.
const ALIKE: f64 = 1e-5;

/// A rope that is no longer than its way by more than this is taut, in metres.
const TAUT: f64 = 1e-5;

/// Two ends whose places from above are nearer than this, in metres, are one over the other.
const OVER: f64 = 1e-3;

/// Under half a millimetre, a rope does not hang.
const LEAST: f64 = 5e-4;

/// Where a point is along a rope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Along {
    /// How many metres of the line there are before the nearest place, the first of two that are as near.
    pub metres: f64,
    /// The metres of another place as near, on another bit of the line.
    pub also: Option<f64>,
    /// Whether these two are one: the two ends of a closed rope.
    pub is_closed: bool,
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
    let length = rope.line.last().map_or(0.0, |it| it[3]);
    let is_end = |other: &(f64, f64, DVec3)| {
        other.2.distance(near) <= ALIKE && metres <= ALIKE && other.1 >= length - ALIKE
    };
    Along {
        metres,
        also: places.get(1).map(|it| it.1),
        is_closed: places.len() == 2 && places.get(1).is_some_and(is_end),
        at: near.to_array(),
    }
}

/// How far a rope hangs from the straight line between its two ends, across that line, or under the lower end where
/// it goes deeper, in metres, where `world` puts its part. Nothing for one that is taut from the one to the other, or
/// that hangs by less than half a millimetre.
pub fn hangs(rope: &Rope, world: &Mat4) -> f64 {
    let world = world.as_dmat4();
    let at = |it: &[f64; 4]| world.transform_point3(DVec3::new(it[0], it[1], it[2]));
    let (Some(first), Some(last)) = (rope.line.first(), rope.line.last()) else {
        return 0.0;
    };
    let (from, to) = (at(first), at(last));
    if last[3] - from.distance(to) <= TAUT {
        return 0.0;
    }
    let above = |way: DVec3| DVec2::new(way.x, way.z);
    let (across, lower) = (above(to - from), from.y.min(to.y));
    let under = rope.line.iter().map(at).map(|it| {
        let below = lower - it.y;
        if across.length() <= OVER {
            return below;
        }
        let share = above(it - from).dot(across) / across.length_squared();
        if !(0.0..=1.0).contains(&share) {
            return below;
        }
        let gap = from.y + (to.y - from.y) * share - it.y;
        // Across the line: a steep one is far over what is right beside it.
        below.max(gap * across.length() / from.distance(to))
    });
    let under = under.fold(0.0, f64::max);
    if under < LEAST { 0.0 } else { under }
}

/// What is said of a place that is as near to two bits of a rope. None when there is one, or when both are one place:
/// there is nowhere to move it.
pub fn doubt(who: &str, rope: &str, along: &Along) -> Option<String> {
    let also = along.also.filter(|_| !along.is_closed)?;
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
    /// How far it hangs in its model, as `hangs` says it, in metres.
    pub hangs: f64,
    /// As in a build: `x`, `y`, `z` in the space of its part, then the metres before the point.
    pub line: Vec<[f64; 4]>,
    /// The fixings that hold it, in the order of their points.
    pub ties: Vec<TieFacts>,
    /// Whether a fixing on it was not looked at: nobody knows then that one of its ends is free.
    #[serde(skip)]
    pub unseen: bool,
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
    /// The fixing, by its place among those of the model, and which of its ends is on the rope.
    #[serde(skip)]
    pub row: usize,
    #[serde(skip)]
    pub end: usize,
    /// The place of the line that is at `along`, in the space of the part.
    #[serde(skip)]
    pub at: [f64; 3],
}

/// The ropes of a model that `looks` dresses, in the order of their parts, with what holds them. What a variant
/// hides is not there, nor a fixing that does not hold. `fixings` is what
/// [`fixings::facts`](crate::fixings::facts) says with the same looks, for nothing to be measured twice: none when
/// they are not looked at. Once `go_on` says no, what this gives is for nobody.
pub fn facts(
    model: &Model,
    made_of: &MadeOf,
    looks: &Looks,
    fixings: &[FixingFacts],
    go_on: impl Fn() -> bool,
) -> Vec<RopeFacts> {
    let mut facts: Vec<RopeFacts> = Vec::new();
    // The place of each among them, by its part.
    let mut places: HashMap<usize, usize> = HashMap::new();
    // As in a build: a part whose every material is hidden is not there either.
    let is_hidden = |part: usize| {
        let mesh = model.parts[part]
            .mesh
            .map(|mesh| &model.meshes[mesh].surfaces);
        let drawn = mesh
            .into_iter()
            .flatten()
            .filter(|it| !it.triangles.is_empty());
        looks.hides(part) || is_gone(looks, part, drawn.map(|surface| surface.material))
    };
    for (part, rope) in made_of.ropes.iter().enumerate() {
        let Some(rope) = rope.as_deref().filter(|_| !is_hidden(part)) else {
            continue;
        };
        places.insert(part, facts.len());
        facts.push(RopeFacts {
            path: model.part_path(part),
            width: rope.width,
            length: rope.line.last().map_or(0.0, |it| it[3]),
            hangs: hangs(rope, &model.parts[part].world),
            line: rope.line.clone(),
            ties: Vec::new(),
            unseen: false,
        });
    }
    if facts.is_empty() {
        return facts;
    }
    for (row, fixing) in made_of.fixings.iter().enumerate() {
        if !go_on() {
            break;
        }
        let known = fixings.get(row);
        let known = known.filter(|it| it.left_out != Some(Reason::NotLookedAt));
        for (end, on) in fixing.ends.all().iter().enumerate() {
            let rope = made_of.ropes.get(on.part).and_then(Option::as_deref);
            let (Some(rope), Some(&at)) = (rope, places.get(&on.part)) else {
                continue;
            };
            let Some(known) = known else {
                facts[at].unseen = true;
                continue;
            };
            if known.left_out.is_some() {
                continue;
            }
            let along = along(rope, on.place.at());
            // An anchor has one end.
            let other = known.ends.iter().enumerate().find(|(it, _)| *it != end);
            facts[at].ties.push(TieFacts {
                fixing: known.path.clone(),
                along: along.metres,
                also: along.also,
                other: other.map(|(_, other)| other.path.clone()),
                what: doubt(&known.who, &known.ends[end].name, &along),
                row,
                end,
                at: along.at,
            });
        }
    }
    facts
}

impl RopeFacts {
    /// Whether nothing holds its start, and its end. An end is held by what is as near to it, along the line, as a
    /// point may be to its part: at either of two places, as where a closed rope is tied.
    pub fn free(&self) -> [bool; 2] {
        [0.0, self.length].map(|end| {
            let places = self.ties.iter().flat_map(|tie| [Some(tie.along), tie.also]);
            let mut places = places.flatten();
            !self.unseen && !places.any(|at| (at - end).abs() <= REACH)
        })
    }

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
    use std::sync::Arc;

    use super::*;
    use crate::changes::{Changes, Places};
    use crate::fixings;
    use crate::made_of::{End, Ends, Fixing};
    use crate::model::Part;
    use crate::solids::{Budget, Detail, Place, RopeAsked, rope as made};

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
                is_closed: false,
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

    #[test]
    fn a_rope_hangs_under_the_straight_line_between_its_ends() {
        let hung = |to: [f64; 3], length: f64| {
            let points = [[0.0, 4.0, 0.0], to];
            let asked = RopeAsked {
                points: &points,
                width: 0.012,
                lengths: &[length],
            };
            let shape = made(&asked, Detail::Fine, &mut Budget::default()).unwrap();
            shape.rope().unwrap()
        };
        let level = hung([9.8, 4.0, 0.0], 10.0);
        let under = hangs(&level, &Mat4::IDENTITY);
        assert!((under - 0.863).abs() < 1e-3, "{under}");
        // Laid on its side with its part, it does not hang any more.
        let laid = Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
        assert!(hangs(&level, &laid) < 1e-3);
        // From the line, and not from the lower end.
        let steep = hung([4.0, 1.0, 0.0], 5.5);
        let lowest = steep.line.iter().map(|it| it[1]).fold(f64::MAX, f64::min);
        assert!(hangs(&steep, &Mat4::IDENTITY) > 1.0 - lowest);
        assert_eq!(hangs(&hung([3.0, 0.0, 0.0], 5.0), &Mat4::IDENTITY), 0.0);
        // Straight down, and one that comes back up to its start.
        let down = rope(&[[0.0, 3.0, 0.0], [0.0, 1.0, 0.0]]);
        assert_eq!(hangs(&down, &Mat4::IDENTITY), 0.0);
        let back = rope(&[[0.0, 3.0, 0.0], [0.2, 1.0, 0.0], [0.0, 3.0, 0.0]]);
        assert!((hangs(&back, &Mat4::IDENTITY) - 2.0).abs() < 1e-6);
    }

    #[test]
    fn a_steep_rope_hangs_across_its_line_and_not_under_it() {
        let hung = |from: [f64; 3], to: [f64; 3], length: f64| {
            let points = [from, to];
            let asked = RopeAsked {
                points: &points,
                width: 0.012,
                lengths: &[length],
            };
            let shape = made(&asked, Detail::Fine, &mut Budget::default()).unwrap();
            shape.rope().unwrap()
        };
        let stays = [
            // 10 m up and 1 m across, with 1 cm of slack.
            (hung([0.0, 0.0, 0.0], [1.0, 10.0, 0.0], 10.06), 0.183),
            // 5.8 m up and 0.3 m across, with 5 mm.
            (
                hung([0.0, 0.0, 0.0], [0.3, 5.8, 0.0], 0.3_f64.hypot(5.8) + 0.005),
                0.087,
            ),
            // The mast of docs/ropes.md, 6.51 m long.
            (hung([0.06, 5.8, 0.0], [3.0, 0.0, 0.0], 6.51), 0.134),
            // Its bottom is past its lower end.
            (hung([0.0, 2.0, 0.0], [0.3, 0.0, 0.0], 2.4), 0.195),
        ];
        for (rope, wanted) in stays {
            let under = hangs(&rope, &Mat4::IDENTITY);
            assert!((under - wanted).abs() < 2e-3, "{under}, and not {wanted}");
        }
        // Taut, and 1 m to the side of its ends: a fifth of a millimetre at one end changes nothing.
        for x in [0.0011, 0.0009] {
            let aside = rope(&[[0.0, 4.0, 0.0], [-1.0, 2.0, 0.0], [x, 1.0, 0.0]]);
            assert_eq!(hangs(&aside, &Mat4::IDENTITY), 0.0, "{x}");
        }
    }

    #[test]
    fn a_closed_rope_tied_where_it_closes_is_not_free() {
        let closed = rope(&[
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 0.0, 0.0],
        ]);
        let length = closed.line.last().unwrap()[3];
        let knot = along(&closed, [0.0, 0.0, 0.0]);
        assert_eq!(knot.metres, 0.0);
        assert!((knot.also.unwrap() - length).abs() < 1e-9, "{knot:?}");
        // They are one place: nothing is said of it, though it is of where a rope crosses itself.
        assert_eq!(doubt("the fixing \"knot\"", "\"cord\"", &knot), None);
        let crossed = rope(&[
            [-1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
        ]);
        let cross = along(&crossed, [0.0, 0.0, 0.0]);
        assert!(doubt("the fixing \"knot\"", "\"cord\"", &cross).is_some());
        let tie = TieFacts {
            fixing: "loop/knot".to_owned(),
            along: knot.metres,
            also: knot.also,
            other: None,
            what: None,
            row: 0,
            end: 0,
            at: knot.at,
        };
        let cord = RopeFacts {
            path: "loop/cord".to_owned(),
            width: closed.width,
            length,
            hangs: 0.0,
            line: closed.line.clone(),
            ties: vec![tie],
            unseen: false,
        };
        assert_eq!(cord.free(), [false, false]);
    }

    #[test]
    fn a_rope_whose_fixings_are_not_looked_at_is_not_said_to_be_free() {
        // Its two ends are held to what is outside, and nothing of it is drawn: each is as far as can be.
        let part = |name: &str, parent: Option<usize>| Part {
            name: name.to_owned(),
            rank: 1,
            parent,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: None,
            volume: None,
        };
        let model = Model {
            parts: vec![
                part("yard", None),
                part("cord", Some(0)),
                part("start", Some(0)),
                part("end", Some(0)),
            ],
            ..Model::default()
        };
        let held = [(2, 0.0), (3, 4.0)].map(|(point, x)| {
            let place = Place::HERE.moved([x, 0.0, 0.0]).unwrap();
            Fixing {
                point,
                ends: Ends::Anchored(End::of(1, &place, &Place::HERE).unwrap()),
                line: None,
                by_hand: None,
            }
        });
        let cord = Arc::new(rope(&[[0.0, 0.0, 0.0], [4.0, 0.0, 0.0]]));
        let made_of = MadeOf {
            roles: vec![None; 4],
            fixings: held.into(),
            ropes: vec![None, Some(cord), None, None],
            ..MadeOf::default()
        };
        let looks = Places::of(&model).looks(&Changes::default());
        let (mut known, _) = fixings::facts(&model, &made_of, &looks, || true).unwrap();
        let free = |known: &[FixingFacts]| {
            let ropes = facts(&model, &made_of, &looks, known, || true);
            (ropes[0].free(), ropes[0].ties.len())
        };
        // They hold nothing, and it is known.
        assert_eq!(free(&known), ([true, true], 0));
        known[0].left_out = None;
        assert_eq!(free(&known), ([false, true], 1));
        // Of a model that takes too long, whatever was found of the other one.
        known[1].left_out = Some(Reason::NotLookedAt);
        assert_eq!(free(&known), ([false, false], 1));
        // Of all the models.
        assert_eq!(free(&[]), ([false, false], 0));
    }
}
