//! Points at random in the box of a shape, and around each its cell: all that is nearer to it than to the
//! others. Along a grain, a length counts for less, so the cells are long that way.
//!
//! What is made of the cells is found by several of them. So a point where things meet has a [`Name`],
//! what meets there, and its place is computed from its name alone, always in the same order: whoever
//! finds it has the same one, to the last bit.

use std::fmt::Write;

use glam::DVec3;
use sha2::{Digest, Sha256};

use super::Pieces;

/// The cells, at most. 300 are usual, and a wall of this many makes some 60,000 triangles.
pub(super) const MOST: u32 = 2_000;
/// How near the edge of its square of the grid a point may be, as a share of the square. Two points are
/// then twice that apart at least, and each cell holds a ball around its point that has that for its
/// radius: none is a sliver. Nearer to a half, the squares of the grid would be seen. At the ends of a grain, where
/// a square may be a half of the others, two points are 0.3 apart at least.
const EDGE: f64 = 0.2;
/// How far around the shape its box is taken, as a share of its longest side, as the cells count both: nothing of
/// the shape is on the box, and a cell goes no farther across the grain than it has to.
const AROUND: f64 = 0.01;
/// The sides of the box stand for cells beyond them: this one and the five after it, two for each axis.
const BOX: u32 = u32::MAX - 5;

/// What meets at a point, by its numbers, each list from the lowest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Name {
    /// A point of the shape.
    Corner(u32),
    /// An edge of the shape, by its two points, and two cells.
    Edge([u32; 2], [u32; 2]),
    /// A face of the shape and three cells.
    Face(u32, [u32; 3]),
    Cells([u32; 4]),
}

/// A corner of a flat polygon without a hollow.
#[derive(Clone, Copy, Debug)]
pub(super) struct Corner<A> {
    pub name: Name,
    pub place: DVec3,
    /// What the side from it to the next corner lies along.
    pub along: A,
}

/// What a cell shares with another one, seen from the other one: turning anticlockwise.
#[derive(Clone, Debug)]
pub(super) struct Facet {
    pub to: u32,
    /// Each side is along the cell that is across it.
    pub corners: Vec<Corner<u32>>,
}

/// A plane, by a way across it and how far it is along that way, as many times as the way is long.
pub(super) type Plane = (DVec3, f64);

/// The squares that hold a point each.
pub(super) struct Grid {
    low: DVec3,
    high: DVec3,
    counts: [u32; 3],
    /// See [`Pieces::shares`].
    shares: DVec3,
    /// The axis along which each column of squares starts at another place. None for lumps.
    grain: Option<usize>,
}

impl Grid {
    /// Over the box of a shape, each side of it cut in the number of pieces that makes them the nearest
    /// to what is asked.
    pub fn new(low: DVec3, high: DVec3, pieces: impl Into<Pieces>) -> Self {
        let pieces = pieces.into();
        let counts = pieces.squares(high - low).max(DVec3::ONE);
        Self {
            low,
            high,
            counts: counts.to_array().map(|count| count as u32),
            shares: pieces.shares(high - low),
            grain: pieces.grain(high - low),
        }
    }

    pub fn count(&self) -> f64 {
        self.counts.iter().map(|&count| f64::from(count)).product()
    }
}

pub(super) struct Cells {
    points: Vec<DVec3>,
    counts: [u32; 3],
    /// The sides of a square.
    step: DVec3,
    /// How much of a length counts along each axis: see [`Pieces::shares`].
    shares: DVec3,
    /// How many squares nearer than on a grid a cell may be: one with a grain, as two columns beside each other
    /// start up to one apart.
    nearer: f64,
    /// The two corners of the box.
    within: [DVec3; 2],
    facets: Vec<Vec<Facet>>,
}

impl Cells {
    /// Those of a number of chance. Another `trial` gives other points. None when the cells do not fit,
    /// as where four planes meet almost at one point, and when `go_on`, asked before each cell, says false.
    pub fn new(grid: &Grid, seed: u64, trial: u32, go_on: &dyn Fn() -> bool) -> Option<Self> {
        let Grid {
            low,
            high,
            counts,
            shares,
            grain,
        } = *grid;
        let [across, up, deep] = counts;
        let step = (high - low) / DVec3::from_array(counts.map(f64::from));
        let chance_of = |[x, y, z]: [u32; 3], what: char| {
            let mut key = format!("{x} {y} {z} {what}");
            if trial > 0 {
                let _ = write!(key, " {trial}");
            }
            chance(seed, &key)
        };
        let mut points = Vec::with_capacity(grid.count() as usize);
        for z in 0..deep {
            for y in 0..up {
                for x in 0..across {
                    let square = [x, y, z];
                    let share = |axis| EDGE + chance_of(square, axis) * (1.0 - 2.0 * EDGE);
                    let share = DVec3::new(share('x'), share('y'), share('z'));
                    let mut at = DVec3::from_array(square.map(f64::from)) + share;
                    if let Some(grain) = grain {
                        // The limits between the squares of a column go up to a half of one to either side, all
                        // by as much, or the ends of the pieces would be in rows. Its two ends stay on the box: it
                        // has as many squares as the others, and none is under a half of one.
                        let mut column = square;
                        column[grain] = 0;
                        let off = chance_of(column, 'g') - 0.5;
                        let limit = |before: u32| {
                            let is_end = before == 0 || before == counts[grain];
                            f64::from(before) + if is_end { 0.0 } else { off }
                        };
                        let (from, to) = (limit(square[grain]), limit(square[grain] + 1));
                        at[grain] = from + share[grain] * (to - from);
                    }
                    points.push(low + step * at);
                }
            }
        }
        let more = DVec3::splat(((high - low) * shares).max_element() * AROUND) / shares;
        let mut cells = Self {
            points,
            counts,
            step,
            shares,
            nearer: if grain.is_some() { 1.0 } else { 0.0 },
            within: [low - more, high + more],
            facets: Vec::new(),
        };
        let facets = (0..cells.count()).map(|cell| match go_on() {
            true => cells.around(cell),
            false => None,
        });
        cells.facets = facets.collect::<Option<_>>()?;
        Some(cells)
    }

    pub fn count(&self) -> u32 {
        self.points.len() as u32
    }

    pub fn point(&self, cell: u32) -> DVec3 {
        self.points[cell as usize]
    }

    /// What a cell shares with the others, the sides of the box left out.
    pub fn facets(&self, cell: u32) -> impl Iterator<Item = &Facet> {
        let facets = self.facets[cell as usize].iter();
        facets.filter(|facet| !is_box(facet.to))
    }

    /// The cell that holds a place of the box, from one that is near it. Where a place is not in a cell,
    /// it is beyond one of its facets, and nearer to the point there.
    pub fn holding(&self, place: DVec3, mut cell: u32) -> u32 {
        // Each step is nearer, so they end: this is only a bound.
        for _ in 0..self.count() {
            let mut facets = self.facets(cell);
            let Some(facet) = facets.find(|facet| !self.keeps(cell, facet.to, place)) else {
                break;
            };
            cell = facet.to;
        }
        cell
    }

    /// The plane half way between two cells, the lower first, from the point of the first. Its way goes from
    /// one point to the other only where a length counts the same along all axes.
    pub fn plane(&self, one: u32, other: u32) -> Plane {
        let from = self.point(one);
        let Some(side) = other.checked_sub(BOX) else {
            let step = self.point(other) - from;
            let way = step * self.shares * self.shares;
            return (way, way.dot(step) / 2.0);
        };
        let axis = side as usize / 2;
        let is_high = side % 2 == 1;
        let mut way = DVec3::ZERO;
        way[axis] = if is_high { 1.0 } else { -1.0 };
        (way, way.dot(self.within[usize::from(is_high)] - from))
    }

    /// How far a place is from another one, as the cells count it.
    fn off(&self, place: DVec3, from: DVec3) -> f64 {
        ((place - from) * self.shares).length()
    }

    /// Whether a place is on the side of a cell, of the plane between it and another one. Never on both.
    fn keeps(&self, cell: u32, other: u32, place: DVec3) -> bool {
        let first = cell.min(other);
        let (way, far) = self.plane(first, cell.max(other));
        let is_beyond = (place - self.point(first)).dot(way) > far;
        is_beyond != (cell == first)
    }

    /// What is left of a polygon on the side of a cell. A side that goes through the plane is cut where
    /// `crossing` says, from what it lies along, and the new side lies along `new`.
    pub fn clip<A: Copy>(
        &self,
        corners: &[Corner<A>],
        [cell, other]: [u32; 2],
        new: A,
        crossing: impl Fn(A) -> (Name, DVec3),
    ) -> Vec<Corner<A>> {
        let kept: Vec<bool> = corners
            .iter()
            .map(|corner| self.keeps(cell, other, corner.place))
            .collect();
        let mut left = Vec::with_capacity(corners.len() + 1);
        for (at, corner) in corners.iter().enumerate() {
            if kept[at] {
                left.push(*corner);
            }
            let comes_back = kept[(at + 1) % corners.len()];
            if kept[at] != comes_back {
                let (name, place) = crossing(corner.along);
                let along = if comes_back { corner.along } else { new };
                left.push(Corner { name, place, along });
            }
        }
        left
    }

    /// The facets of a cell: the box, cut by the plane of each other point, from the nearest.
    ///
    /// No plane is missed. The plane of a point is half way to it: when the point is farther than twice
    /// the farthest corner of what is left of the cell, it goes beyond all of it. The squares are looked
    /// at by rings around that of the cell, and no point of a ring is nearer than its squares are, less one along
    /// a grain.
    fn around(&self, cell: u32) -> Option<Vec<Facet>> {
        let from = self.point(cell);
        let far = |facets: &[Facet]| {
            let corners = facets.iter().flat_map(|facet| &facet.corners);
            let far = corners.map(|corner| self.off(corner.place, from));
            2.0 * far.fold(0.0, f64::max)
        };
        let mut facets = self.whole(cell);
        let mut reach = far(&facets);
        let sides = self.counts.iter().zip((self.step * self.shares).to_array());
        let least = sides
            .filter(|&(&count, _)| count > 1)
            .fold(f64::INFINITY, |least, (_, step)| least.min(step));
        let widest = self.counts.into_iter().max().unwrap_or(1);
        for ring in 1..widest {
            if (f64::from(ring - 1) + 2.0 * EDGE - self.nearer) * least >= reach {
                break;
            }
            let others = self.ring(cell, ring).into_iter();
            let mut others: Vec<(f64, u32)> = others
                .map(|other| (self.off(self.point(other), from), other))
                .collect();
            others.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            for (off, other) in others {
                if off >= reach {
                    break;
                }
                facets = self.cut(cell, other, facets)?;
                reach = far(&facets);
            }
        }
        Some(facets)
    }

    /// The cells whose square is `ring` squares away from that of a cell, on the axis where it is the
    /// farthest.
    fn ring(&self, cell: u32, ring: u32) -> Vec<u32> {
        let [across, up, _] = self.counts;
        let own = [cell % across, cell / across % up, cell / across / up];
        let [xs, ys, zs] = [0, 1, 2].map(|axis| {
            let last = self.counts[axis] - 1;
            own[axis].saturating_sub(ring)..=(own[axis] + ring).min(last)
        });
        let mut found = Vec::new();
        for z in zs {
            for y in ys.clone() {
                for x in xs.clone() {
                    let far = [x, y, z].into_iter().zip(own).map(|(a, b)| a.abs_diff(b));
                    if far.max() == Some(ring) {
                        found.push(x + across * (y + up * z));
                    }
                }
            }
        }
        found
    }

    /// The box, as the facets of a cell that is alone in it.
    fn whole(&self, cell: u32) -> Vec<Facet> {
        let side = |axis: usize, is_high: bool| BOX + 2 * axis as u32 + u32::from(is_high);
        let mut facets = Vec::with_capacity(6);
        for axis in 0..3 {
            let (right, up) = ((axis + 1) % 3, (axis + 2) % 3);
            for is_high in [false, true] {
                let to = side(axis, is_high);
                // Its corners by whether they are high on the two other axes, each with the side of the
                // box that the way to the next one goes along.
                let turn = [
                    (false, false, side(up, false)),
                    (true, false, side(right, true)),
                    (true, true, side(up, true)),
                    (false, true, side(right, false)),
                ];
                let mut corners = turn.map(|(is_right, is_up, along)| {
                    let mut place = DVec3::ZERO;
                    place[axis] = self.within[usize::from(is_high)][axis];
                    place[right] = self.within[usize::from(is_right)][right];
                    place[up] = self.within[usize::from(is_up)][up];
                    let others = [side(right, is_right), side(up, is_up)];
                    Corner {
                        name: Name::Cells(sorted([cell, to, others[0], others[1]])),
                        place,
                        along,
                    }
                });
                if !is_high {
                    // Seen from the other side: each side of it then starts where it ended.
                    corners.reverse();
                    let along = corners.map(|corner| corner.along);
                    for (at, corner) in corners.iter_mut().enumerate() {
                        corner.along = along[(at + 1) % 4];
                    }
                }
                facets.push(Facet {
                    to,
                    corners: corners.to_vec(),
                });
            }
        }
        facets
    }

    /// The facets of a cell once the plane of another point cut it. None when what is cut is not one ring.
    fn cut(&self, cell: u32, other: u32, facets: Vec<Facet>) -> Option<Vec<Facet>> {
        let mut left = Vec::with_capacity(facets.len() + 1);
        // The sides of the new facet, each with the corner where it ends.
        let mut rim: Vec<(Corner<u32>, Name)> = Vec::new();
        for Facet { to, corners } in facets {
            let crossing = |along: u32| {
                let meets = sorted([cell, to, along, other]);
                (Name::Cells(meets), self.meeting(meets))
            };
            let corners = self.clip(&corners, [cell, other], other, crossing);
            if corners.is_empty() {
                continue;
            }
            for (at, corner) in corners.iter().enumerate() {
                if corner.along == other {
                    let next = corners[(at + 1) % corners.len()];
                    rim.push((Corner { along: to, ..next }, corner.name));
                }
            }
            left.push(Facet { to, corners });
        }
        let Some(&(first, mut at)) = rim.first() else {
            return Some(left);
        };
        let mut corners = vec![first];
        while at != first.name {
            let &(corner, end) = rim.iter().find(|(corner, _)| corner.name == at)?;
            corners.push(corner);
            at = end;
            if corners.len() > rim.len() {
                return None;
            }
        }
        if corners.len() < rim.len() {
            return None;
        }
        left.push(Facet { to: other, corners });
        Some(left)
    }

    /// The point that is as far from four cells, the first of which is no side of the box.
    fn meeting(&self, [first, a, b, c]: [u32; 4]) -> DVec3 {
        let planes = [a, b, c].map(|other| self.plane(first, other));
        self.point(first) + common(planes)
    }
}

/// The point that three planes share.
pub(super) fn common([(p, a), (q, b), (r, c)]: [Plane; 3]) -> DVec3 {
    let (qr, rp, pq) = (q.cross(r), r.cross(p), p.cross(q));
    (qr * a + rp * b + pq * c) / p.dot(qr)
}

pub(super) fn is_box(cell: u32) -> bool {
    cell >= BOX
}

pub(super) fn sorted<const N: usize>(mut of: [u32; N]) -> [u32; N] {
    of.sort_unstable();
    of
}

/// From 0 up to 1, which is never reached: the share of `ka.random`, as `docs/scripts.md` says it.
fn chance(seed: u64, key: &str) -> f64 {
    whole(seed, key) as f64 / (1_u64 << 53) as f64
}

/// The same share, before it is one: how many times the least of them it is, as many as 53 bits say.
pub(super) fn whole(seed: u64, key: &str) -> u64 {
    let digest = Sha256::digest(format!("{seed}\n{key}"));
    let first = digest.iter().take(8);
    let bits = first.fold(0_u64, |bits, &byte| (bits << 8) | u64::from(byte));
    bits >> 11
}

#[cfg(test)]
mod tests {
    use super::super::Form;
    use super::*;

    #[test]
    fn the_chance_is_that_of_the_scripts() {
        // The numbers of docs/scripts.md.
        assert_eq!(chance(1, "book_1 thick"), 0.527_744_809_768_115_9);
        assert_eq!(chance(0, ""), 0.602_159_450_428_569_6);
    }

    /// Splinters of a size, across the grain.
    fn splinters(size: f64) -> Pieces {
        let into = Some(Form::Splinters);
        Pieces { size, into }
    }

    /// A box that is wide across the grain has cells that go far out of the shape: many more planes are tried.
    #[test]
    fn the_box_around_goes_by_what_a_length_counts() {
        let sides = DVec3::new(4.0, 0.2, 0.03);
        for (pieces, wanted) in [
            (Pieces::from(0.1), DVec3::splat(0.04)),
            (splinters(0.1), DVec3::new(0.04, 0.005, 0.005)),
        ] {
            let grid = Grid::new(DVec3::ZERO, sides, pieces);
            let cells = Cells::new(&grid, 1, 0, &|| true).expect("cells that fit");
            let [low, high] = cells.within;
            assert!(low.distance(-wanted) < 1e-12, "{pieces:?}: {low}");
            assert!(high.distance(sides + wanted) < 1e-12, "{pieces:?}: {high}");
        }
    }

    #[test]
    fn a_cell_has_all_its_neighbours() {
        // Flat on an axis, long on another: the squares are not cubes. In splinters, they are long, and so they
        // are in a rod, where the ring after the first one has neighbours too. In the thin board, by the first of its
        // numbers of chance, a cell has a neighbour of the second ring that is nearer than on a grid, as their
        // columns do not start together.
        for (sides, pieces, first) in [
            (DVec3::new(2.0, 1.4, 0.4), Pieces::from(0.25), 0),
            (DVec3::new(2.0, 1.4, 0.4), splinters(0.1), 0),
            (DVec3::new(4.0, 0.149, 0.149), splinters(0.1), 0),
            (DVec3::new(4.4, 0.75, 0.01), splinters(0.1), 64),
        ] {
            let grid = Grid::new(DVec3::ZERO, sides, pieces);
            for seed in first..first + 4 {
                let cells = Cells::new(&grid, seed, 0, &|| true).expect("cells that fit");
                for cell in 0..cells.count() {
                    let cut = |facets: Vec<Facet>, other| cells.cut(cell, other, facets);
                    let mut others = (0..cells.count()).filter(|&other| other != cell);
                    let all = others.try_fold(cells.whole(cell), cut);
                    let known = |facets: &[Facet]| {
                        let mut to: Vec<u32> = facets.iter().map(|facet| facet.to).collect();
                        to.sort_unstable();
                        to
                    };
                    let all = known(&all.expect("one ring"));
                    let found = known(&cells.facets[cell as usize]);
                    assert_eq!(found, all, "{pieces:?} {seed} {cell}");
                }
            }
        }
    }
}
