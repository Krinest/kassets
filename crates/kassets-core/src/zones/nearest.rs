//! The place of a surface that is the nearest to a point: where a step of a zone was done, on a mesh
//! that may be another one.

use glam::DVec3;

use super::{Shape, Spot};

/// The faces of a last box of the tree.
const FEW: usize = 8;

/// A box around some faces.
#[derive(Debug)]
struct Node {
    min: DVec3,
    max: DVec3,
    /// Where its faces are in the order.
    faces: [u32; 2],
    /// The two boxes inside, unless it is one of the last.
    inside: Option<[u32; 2]>,
}

/// The faces of a shape in a tree of boxes.
#[derive(Debug)]
pub(super) struct Tree {
    order: Vec<u32>,
    nodes: Vec<Node>,
}

impl Tree {
    pub fn new(shape: &Shape) -> Self {
        let whole = (0..).zip(&shape.faces).filter(|(_, face)| face.is_whole());
        let mut tree = Self {
            order: whole.map(|(index, _)| index).collect(),
            nodes: Vec::new(),
        };
        if !tree.order.is_empty() {
            tree.build(shape, 0, tree.order.len());
        }
        tree
    }

    /// The length of the diagonal of the box around it all.
    pub fn size(&self) -> f64 {
        self.nodes
            .first()
            .map_or(0.0, |all| all.min.distance(all.max))
    }

    fn build(&mut self, shape: &Shape, from: usize, to: usize) -> u32 {
        let (mut min, mut max) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for &face in &self.order[from..to] {
            for corner in shape.corners(face as usize).into_iter().flatten() {
                (min, max) = (min.min(corner), max.max(corner));
            }
        }
        let index = self.nodes.len();
        self.nodes.push(Node {
            min,
            max,
            faces: [from as u32, to as u32],
            inside: None,
        });
        if to - from > FEW {
            let axis = (max - min).max_position();
            let middle = |face: u32| {
                let corners = shape.corners(face as usize).into_iter().flatten();
                corners.map(|corner| corner[axis]).sum::<f64>()
            };
            let half = (to - from) / 2;
            self.order[from..to].select_nth_unstable_by(half, |&a, &b| {
                middle(a).total_cmp(&middle(b)).then(a.cmp(&b))
            });
            let first = self.build(shape, from, from + half);
            let second = self.build(shape, from + half, to);
            self.nodes[index].inside = Some([first, second]);
        }
        index as u32
    }

    /// The nearest place of the shape, when it is not farther than `far`, and how many boxes and faces
    /// were looked at. Of two that are as near, the first in the order of the mesh.
    pub fn nearest(&self, shape: &Shape, point: DVec3, far: f64) -> (Option<Spot>, usize) {
        let mut looks = 0;
        let mut best: Option<(f64, u32, DVec3)> = None;
        let mut next: Vec<u32> = Vec::new();
        next.extend((!self.nodes.is_empty()).then_some(0));
        while let Some(node) = next.pop() {
            looks += 1;
            let node = &self.nodes[node as usize];
            if to_box(point, node) > best.map_or(far, |best| best.0) {
                continue;
            }
            if let Some([one, two]) = node.inside {
                let away = [one, two].map(|it| to_box(point, &self.nodes[it as usize]));
                // The nearer one is looked at first.
                next.extend(if away[0] <= away[1] {
                    [two, one]
                } else {
                    [one, two]
                });
                continue;
            }
            for &face in &self.order[node.faces[0] as usize..node.faces[1] as usize] {
                looks += 1;
                let Some(corners) = shape.corners(face as usize) else {
                    continue;
                };
                let at = closest(corners, point);
                let away = at.distance(point);
                let is_better = match best {
                    Some((least, first, _)) => away < least || (away == least && face < first),
                    None => away <= far,
                };
                if is_better {
                    best = Some((away, face, at));
                }
            }
        }
        let spot = best.map(|(_, face, at)| Spot {
            face: face as usize,
            point: at.as_vec3(),
        });
        (spot, looks)
    }
}

fn to_box(point: DVec3, node: &Node) -> f64 {
    point.distance(point.clamp(node.min, node.max))
}

/// The point of a whole face that is the nearest to another one.
fn closest([a, b, c]: [DVec3; 3], point: DVec3) -> DVec3 {
    let normal = (b - a).cross(c - a);
    let sides = [(a, b), (b, c), (c, a)];
    let is_over = |&(from, to): &(DVec3, DVec3)| {
        // Towards the inside of the face from this side.
        normal.cross(to - from).dot(point - from) >= 0.0
    };
    if sides.iter().all(is_over) {
        return point - normal * ((point - a).dot(normal) / normal.length_squared());
    }
    let on_side = sides.map(|(from, to)| {
        let along = to - from;
        let share = (point - from).dot(along) / along.length_squared();
        from + along * share.clamp(0.0, 1.0)
    });
    let nearer = |one: DVec3, two: DVec3| {
        if two.distance_squared(point) < one.distance_squared(point) {
            two
        } else {
            one
        }
    };
    nearer(nearer(on_side[0], on_side[1]), on_side[2])
}

#[cfg(test)]
mod tests {
    use glam::{Mat4, Vec3};

    use super::*;
    use crate::model::Surface;

    #[test]
    fn the_nearest_place_is_the_one_that_all_the_faces_say() {
        let mut surface = Surface::default();
        for at in 0..400_u32 {
            // Triangles here and there, about as far from each other as they are large.
            let place = |by: f32| (at as f32 * by).sin() * 8.0;
            let corner = Vec3::new(place(1.7), place(2.9), place(4.3));
            let corners = [corner, corner + Vec3::X, corner + Vec3::new(0.3, 1.0, 0.5)];
            surface.positions.extend(corners);
            surface.triangles.push([0, 1, 2].map(|it| at * 3 + it));
        }
        let shape = Shape::new([&surface], Mat4::IDENTITY);
        let tree = Tree::new(&shape);
        for at in 0..60 {
            let place = |by: f64| (f64::from(at) * by).cos() * 9.0;
            let point = DVec3::new(place(1.1), place(2.3), place(3.7));
            let all = (0..400).filter_map(|face| shape.corners(face));
            let all = all.map(|corners| closest(corners, point).distance(point));
            let least = all.fold(f64::INFINITY, f64::min);
            let (spot, looks) = tree.nearest(&shape, point, 100.0);
            let found = spot.unwrap().point.as_dvec3().distance(point);
            assert!(
                (found - least).abs() < 1e-5,
                "{point}: {found}, not {least}"
            );
            assert!(looks < 400, "{looks} looks");
            assert!(tree.nearest(&shape, point, least * 0.9).0.is_none());
        }
    }
}
