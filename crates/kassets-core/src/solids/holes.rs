//! Whether the holes of an outline are where they can be: apart from it and from each other, and in
//! it. Each side is looked at with every other one, so their points are bounded before.

use glam::DVec2;

use super::SMALLEST;

/// What is wrong, in a sentence that names the hole: the outline, then its holes, all flat.
pub(super) fn wrong(rings: &[Vec<DVec2>]) -> Option<String> {
    let sides: Vec<(usize, usize, [DVec2; 2])> = rings
        .iter()
        .enumerate()
        .flat_map(|(ring, points)| {
            let next = points.iter().cycle().skip(1);
            let sides = points.iter().zip(next).enumerate();
            sides.map(move |(side, (&p, &q))| (ring, side, [p, q]))
        })
        .collect();
    for (index, &(one, side, this)) in sides.iter().enumerate() {
        for &(other, next, that) in &sides[index + 1..] {
            let meets = meets(this, that);
            if one == other {
                // Those that follow each other share a point.
                let last = rings[one].len() - 1;
                let follows = next == side + 1 || (side == 0 && next == last);
                if meets && !follows {
                    let name = match one {
                        0 => "the outline".to_owned(),
                        _ => format!("hole {one}"),
                    };
                    return Some(format!("{name} crosses itself"));
                }
            } else if meets || distance(this, that) < SMALLEST {
                return Some(match (one, meets) {
                    (0, true) => format!("hole {other} crosses the outline"),
                    (0, false) => format!("hole {other} touches the outline"),
                    (_, true) => format!("holes {one} and {other} cross"),
                    (_, false) => format!("holes {one} and {other} touch"),
                });
            }
        }
    }
    // Nothing crosses: one point of each says where it is.
    for (hole, points) in rings.iter().enumerate().skip(1) {
        if !is_in(&rings[0], points[0]) {
            return Some(format!("hole {hole} is out of the outline"));
        }
        let mut others = rings.iter().enumerate().skip(1);
        if let Some((other, _)) =
            others.find(|&(other, ring)| other != hole && is_in(ring, points[0]))
        {
            return Some(format!("hole {hole} is inside hole {other}"));
        }
    }
    None
}

/// Whether two sides have a point in common.
fn meets([p, q]: [DVec2; 2], [s, t]: [DVec2; 2]) -> bool {
    let side = |a: DVec2, b: DVec2, c: DVec2| (b - a).perp_dot(c - a);
    let ways = [side(s, t, p), side(s, t, q), side(p, q, s), side(p, q, t)];
    let apart = |a: f64, b: f64| (a > 0.0 && b > 0.0) || (a < 0.0 && b < 0.0);
    if apart(ways[0], ways[1]) || apart(ways[2], ways[3]) {
        return false;
    }
    if ways.iter().any(|&way| way != 0.0) {
        return true;
    }
    // On one line: whether they go over each other.
    let over = |a: f64, b: f64, c: f64, d: f64| a.min(b).max(c.min(d)) <= a.max(b).min(c.max(d));
    over(p.x, q.x, s.x, t.x) && over(p.y, q.y, s.y, t.y)
}

/// The shortest way between two sides that do not meet.
fn distance(one: [DVec2; 2], other: [DVec2; 2]) -> f64 {
    let to = |p: DVec2, [a, b]: [DVec2; 2]| {
        let way = b - a;
        let along = (p - a).dot(way) / way.length_squared();
        p.distance(a + way * along.clamp(0.0, 1.0))
    };
    let ends = [to(one[0], other), to(one[1], other)];
    let others = [to(other[0], one), to(other[1], one)];
    ends.into_iter().chain(others).fold(f64::INFINITY, f64::min)
}

/// Whether a point is inside a ring, by how many of its sides the line from it to the right goes through.
fn is_in(ring: &[DVec2], p: DVec2) -> bool {
    let next = ring.iter().cycle().skip(1);
    let crossed = ring.iter().zip(next).filter(|&(a, b)| {
        (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y)
    });
    crossed.count() % 2 == 1
}
