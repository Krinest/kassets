//! Where pieces that share no point meet: one stands on another, or goes into it.

use glam::DVec3;

use super::bends::Sides;
use super::space::to_segment;
use super::{Kind, Line, Stopped, Work, strength};
use crate::shape::{NONE, Shape};

/// Pieces nearer than this touch: a share of the diagonal of the model.
const TOUCH: f64 = 3e-4;
/// The sine of the angle under which two faces that cross are the same surface.
const FLAT: f64 = 0.15;
/// The faces of a last box of the tree.
const FEW: usize = 4;
/// What may be looked at for each face, before giving up: a usual model takes some tens.
const LOOKS: usize = 400;
/// The lines that may be found for each face, and what a model of a few faces may have more.
const EACH: usize = 2;
const MORE: usize = 10_000;

/// A box around some faces, in a tree.
struct Node {
    min: DVec3,
    max: DVec3,
    /// Where its faces are in the order.
    faces: [u32; 2],
    /// The two boxes inside, unless it is one of the last.
    inside: Option<[u32; 2]>,
    /// The only piece in it, or none.
    piece: u32,
}

struct Tree<'a> {
    shape: &'a Shape,
    pieces: &'a [u32],
    order: Vec<u32>,
    nodes: Vec<Node>,
}

/// Adds the hollows between pieces to the lines, and takes away what is inside another piece.
pub fn meet(
    shape: &Shape,
    sides: &Sides,
    lines: &mut Vec<Line>,
    diagonal: f64,
    work: &mut Work,
) -> Result<(), Stopped> {
    let mut order: Vec<u32> = (0..shape.faces.len() as u32).collect();
    order.retain(|&face| shape.faces[face as usize].is_whole());
    let piece = |face: &u32| sides.pieces[*face as usize];
    if order.windows(2).all(|two| piece(&two[0]) == piece(&two[1])) {
        return Ok(());
    }
    let mut tree = Tree {
        shape,
        pieces: &sides.pieces,
        order,
        nodes: Vec::new(),
    };
    tree.build(0, tree.order.len(), work)?;
    let end = work.looks + shape.faces.len() * LOOKS + MORE;
    let touch = diagonal * TOUCH;
    let mut cuts = Vec::new();
    let hollows = tree.hollows(sides, touch, &mut cuts, end, work)?;
    let far = diagonal * f64::from(super::REACH);
    *lines = tree.outside(lines, cuts, [touch, far], end, work)?;
    lines.extend(hollows);
    Ok(())
}

impl Tree<'_> {
    fn build(&mut self, from: usize, to: usize, work: &mut Work) -> Result<u32, Stopped> {
        let (mut min, mut max) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let mut piece = self.pieces[self.order[from] as usize];
        for &face in &self.order[from..to] {
            work.look()?;
            for corner in self.shape.corners(face as usize).into_iter().flatten() {
                (min, max) = (min.min(corner), max.max(corner));
            }
            if self.pieces[face as usize] != piece {
                piece = NONE;
            }
        }
        let index = self.nodes.len();
        self.nodes.push(Node {
            min,
            max,
            faces: [from as u32, to as u32],
            inside: None,
            piece,
        });
        if to - from > FEW {
            let axis = (max - min).max_position();
            let shape = self.shape;
            let middle = |face: u32| {
                let corners = shape.corners(face as usize).into_iter().flatten();
                corners.map(|corner| corner[axis]).sum::<f64>()
            };
            let half = (to - from) / 2;
            self.order[from..to].select_nth_unstable_by(half, |&a, &b| {
                middle(a).total_cmp(&middle(b)).then(a.cmp(&b))
            });
            let first = self.build(from, from + half, work)?;
            let second = self.build(from + half, to, work)?;
            self.nodes[index].inside = Some([first, second]);
        }
        Ok(index as u32)
    }

    fn faces_of(&self, node: &Node) -> &[u32] {
        &self.order[node.faces[0] as usize..node.faces[1] as usize]
    }

    /// The lines where faces of two pieces cross. `cuts` gets where each line ends on the side of a
    /// face: there, the side may go into the other piece.
    fn hollows(
        &self,
        sides: &Sides,
        touch: f64,
        cuts: &mut Vec<(u32, f64)>,
        end: usize,
        work: &mut Work,
    ) -> Result<Vec<Line>, Stopped> {
        let mut lines = Vec::new();
        let many = self.shape.faces.len() * EACH + MORE;
        let mut next = Vec::new();
        for &face in &self.order {
            let Some(corners) = self.shape.corners(face as usize) else {
                continue;
            };
            let [a, b, c] = corners;
            let (min, max) = (a.min(b).min(c) - touch, a.max(b).max(c) + touch);
            next.push(0);
            while let Some(node) = next.pop() {
                work.look()?;
                // Six places at most for a line, and some for those that are no hollow.
                if work.looks > end || lines.len() > many || cuts.len() > many * 6 {
                    return Ok(lines);
                }
                let node = &self.nodes[node as usize];
                let away = node.min.cmpgt(max).any() || node.max.cmplt(min).any();
                if away || node.piece == self.pieces[face as usize] {
                    continue;
                }
                if let Some(inside) = node.inside {
                    next.extend(inside);
                    continue;
                }
                for &other in self.faces_of(node) {
                    let same = self.pieces[other as usize] == self.pieces[face as usize];
                    if other > face && !same {
                        lines.extend(self.crossing([face, other], sides, touch, cuts));
                    }
                }
            }
        }
        Ok(lines)
    }

    fn crossing(
        &self,
        faces: [u32; 2],
        sides: &Sides,
        touch: f64,
        cuts: &mut Vec<(u32, f64)>,
    ) -> Option<Line> {
        let one = self.shape.triangle(faces[0] as usize)?;
        let two = self.shape.triangle(faces[1] as usize)?;
        let across = one.normal.cross(two.normal);
        let sine = across.length();
        if sine < FLAT {
            return None;
        }
        let along = across / sine;
        // A point of both planes, near the faces.
        let middle = one.corners[0];
        let height = (two.corners[0] - middle).dot(two.normal);
        let up_in_one = along.cross(one.normal);
        let from = middle + up_in_one * (height / up_in_one.dot(two.normal));
        // In front of the other piece, each face has to go on from the line. Looking a little there
        // finds what only stands on the other, and leaves what ends where the other does.
        let cosine = one.normal.dot(two.normal);
        let in_one = (two.normal - one.normal * cosine).normalize_or_zero();
        let in_two = (one.normal - two.normal * cosine).normalize_or_zero();
        let [enters, leaves] = one.cut(from + in_one * (touch * 2.0), along)?;
        let [other_enters, other_leaves] = two.cut(from + in_two * (touch * 2.0), along)?;
        let (start, stop) = (enters.max(other_enters), leaves.min(other_leaves));
        if stop - start <= touch {
            return None;
        }
        let ends = [from + along * start, from + along * stop];
        for (face, triangle) in faces.into_iter().zip([&one, &two]) {
            for side in 0..3 {
                let segment = triangle.side(side);
                let side = face * 3 + side as u32;
                // As in the lines, which keep the first of the two.
                let kept = side.min(sides.next[side as usize]);
                let Some(triangle) = self.shape.triangle(kept as usize / 3) else {
                    continue;
                };
                let [from, to] = triangle.side(kept as usize % 3);
                let long = to - from;
                for end in ends {
                    if to_segment(end, segment) < touch * 5.0 {
                        cuts.push((kept, (end - from).dot(long) / long.length_squared()));
                    }
                }
            }
        }
        let strength = strength(sine.atan2(cosine));
        (strength > 0.0).then_some(Line {
            ends,
            kind: Kind::Hollow,
            strength,
            faces,
            side: NONE,
        })
    }

    /// What is left of the lines once the parts of them inside another piece, or on it, are taken
    /// away.
    fn outside(
        &self,
        lines: &[Line],
        mut cuts: Vec<(u32, f64)>,
        [touch, far]: [f64; 2],
        end: usize,
        work: &mut Work,
    ) -> Result<Vec<Line>, Stopped> {
        cuts.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut left = Vec::with_capacity(lines.len());
        for line in lines {
            let [from, to] = line.ends;
            let long = from.distance(to);
            let first = cuts.partition_point(|cut| cut.0 < line.side);
            let own = cuts[first..]
                .iter()
                .take_while(|cut| cut.0 == line.side)
                .map(|cut| cut.1)
                .filter(|share| (0.0..=1.0).contains(share));
            let mut start = 0.0;
            // The part that goes on from the last one kept.
            let mut open: Option<[f64; 2]> = None;
            let mut keep = |part: Option<[f64; 2]>| {
                let ends = part.map(|part| part.map(|share| from.lerp(to, share)));
                left.extend(ends.map(|ends| Line { ends, ..*line }));
            };
            for stop in own.chain([1.0]) {
                if (stop - start) * long < touch * 2.0 && (start, stop) != (0.0, 1.0) {
                    continue;
                }
                let middle = from.lerp(to, f64::midpoint(start, stop));
                let piece = self.pieces[line.faces[0] as usize];
                if self.is_inside(middle, piece, [touch, far], end, work)? {
                    keep(open.take());
                } else {
                    open = Some([open.map_or(start, |open| open[0]), stop]);
                }
                start = stop;
            }
            keep(open);
        }
        Ok(left)
    }

    /// Whether a point is behind the nearest face of the other pieces, or on it.
    fn is_inside(
        &self,
        point: DVec3,
        piece: u32,
        [touch, far]: [f64; 2],
        end: usize,
        work: &mut Work,
    ) -> Result<bool, Stopped> {
        // Of faces as near as each other, at an edge, the one that looks at the point the most.
        let same = touch * 1e-3;
        let mut nearest = far;
        let mut height = f64::INFINITY;
        let mut next = vec![0];
        while let Some(node) = next.pop() {
            work.look()?;
            if work.looks > end {
                break;
            }
            let node = &self.nodes[node as usize];
            let away = point.distance(point.clamp(node.min, node.max)) > nearest + same;
            if away || node.piece == piece {
                continue;
            }
            if let Some(inside) = node.inside {
                next.extend(inside);
                continue;
            }
            for &face in self.faces_of(node) {
                if self.pieces[face as usize] == piece {
                    continue;
                }
                let Some(triangle) = self.shape.triangle(face as usize) else {
                    continue;
                };
                let away = triangle.to_point(point);
                let above = (point - triangle.corners[0]).dot(triangle.normal);
                let as_near = (away - nearest).abs() <= same && height.is_finite();
                if away < nearest - same || (as_near && above.abs() > height.abs()) {
                    nearest = nearest.min(away);
                    height = above;
                }
            }
        }
        Ok(height <= touch)
    }
}
