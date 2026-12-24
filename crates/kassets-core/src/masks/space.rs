//! Distances to segments and triangles.

use glam::DVec3;

pub type Segment = [DVec3; 2];

pub fn to_segment(point: DVec3, [from, to]: Segment) -> f64 {
    let along = to - from;
    let long = along.length_squared();
    let share = if long > 0.0 {
        ((point - from).dot(along) / long).clamp(0.0, 1.0)
    } else {
        0.0
    };
    point.distance(from + along * share)
}

fn between([from, to]: Segment, other: Segment) -> f64 {
    let (one, two) = (to - from, other[1] - other[0]);
    let apart = from - other[0];
    let (long, other_long, slant) = (one.length_squared(), two.length_squared(), one.dot(two));
    let square = long * other_long - slant * slant;
    // Where the two lines are the nearest, if it is on both segments. If not, it is at an end.
    let mut nearest = f64::INFINITY;
    if square > 1e-12 * long * other_long {
        let (a, b) = (one.dot(apart), two.dot(apart));
        let share = (slant * b - other_long * a) / square;
        let other_share = (long * b - slant * a) / square;
        if (0.0..=1.0).contains(&share) && (0.0..=1.0).contains(&other_share) {
            nearest = (from + one * share).distance(other[0] + two * other_share);
        }
    }
    let ends = [
        to_segment(from, other),
        to_segment(to, other),
        to_segment(other[0], [from, to]),
        to_segment(other[1], [from, to]),
    ];
    ends.into_iter().fold(nearest, f64::min)
}

/// A whole face.
pub struct Triangle {
    pub corners: [DVec3; 3],
    /// Of length 1, out of the solid.
    pub normal: DVec3,
}

impl Triangle {
    /// From a corner to the next one.
    pub fn side(&self, side: usize) -> Segment {
        [self.corners[side], self.corners[(side + 1) % 3]]
    }

    /// From a side into the face, at a right angle, of length 1.
    pub fn inward(&self, side: usize) -> DVec3 {
        let [from, to] = self.side(side);
        let along = (to - from).normalize_or_zero();
        let across = self.corners[(side + 2) % 3] - from;
        (across - along * across.dot(along)).normalize_or_zero()
    }

    pub fn to_point(&self, point: DVec3) -> f64 {
        let over = (0..3).all(|side| (point - self.corners[side]).dot(self.inward(side)) >= 0.0);
        if over {
            return (point - self.corners[0]).dot(self.normal).abs();
        }
        let sides = [0, 1, 2].map(|side| to_segment(point, self.side(side)));
        sides.into_iter().fold(f64::INFINITY, f64::min)
    }

    pub fn to_segment(&self, segment: Segment) -> f64 {
        let [from, to] = segment;
        let [before, after] = segment.map(|end| (end - self.corners[0]).dot(self.normal));
        if before * after < 0.0 {
            let through = from.lerp(to, before / (before - after));
            let inside = |side: usize| (through - self.corners[side]).dot(self.inward(side)) >= 0.0;
            if (0..3).all(inside) {
                return 0.0;
            }
        }
        let sides = [0, 1, 2].map(|side| between(segment, self.side(side)));
        let ends = segment.map(|end| self.to_point(end));
        let all = sides.into_iter().chain(ends);
        all.fold(f64::INFINITY, f64::min)
    }

    /// The farthest corner from a segment: no point of the face is farther.
    pub fn farthest_from(&self, segment: Segment) -> f64 {
        let far = self.corners.map(|corner| to_segment(corner, segment));
        far.into_iter().fold(0.0, f64::max)
    }

    /// Where a line of its plane goes into it and out of it, counted from a point of the line.
    pub fn cut(&self, from: DVec3, along: DVec3) -> Option<[f64; 2]> {
        let (mut enters, mut leaves) = (f64::NEG_INFINITY, f64::INFINITY);
        for side in 0..3 {
            let inward = self.inward(side);
            let inside = (from - self.corners[side]).dot(inward);
            let slope = along.dot(inward);
            if slope.abs() < 1e-12 {
                if inside < 0.0 {
                    return None;
                }
            } else if slope > 0.0 {
                enters = enters.max(-inside / slope);
            } else {
                leaves = leaves.min(-inside / slope);
            }
        }
        (enters < leaves).then_some([enters, leaves])
    }
}
