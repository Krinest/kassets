//! How far each place is from the lines: a distance for each corner, and for a face too large or
//! crossed by a line, the lines near it.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::space::to_segment;
use super::{Line, Stopped, Work};
use crate::shape::{NONE, Shape};

/// A face with a side longer than this has its own lines: a share of the farthest distance kept.
const LARGE: f64 = 0.25;
/// The lines a face may have, the nearest first.
const MANY: usize = 256;
/// The lines all the faces may have, for each of them, and what a model of a few faces may have
/// more.
const EACH: usize = 32;
const MORE: usize = 65_536;
/// How often a point may be looked at from a face around it, for each face, before giving up.
const LOOKS: usize = 200;
/// The faces a line goes to from one. More are around the first face of a crowd only.
const BESIDE: usize = 64;
/// A line is not seen from a face turned away from both of its own: the cosine of the angle.
const TURNED: f32 = -0.2;

/// What is looked at next, the nearest first: the bits of a distance, and a point.
type Points = BinaryHeap<Reverse<(u32, u32)>>;
/// The same with a face and a line.
type Faces = BinaryHeap<Reverse<(u64, u32, u32)>>;

/// Two distances for each corner of each face, and which lines each face has.
pub struct Near {
    pub corners: Vec<[[f32; 2]; 3]>,
    pub lines: Vec<Vec<u32>>,
}

/// The nearest line of each point, of one kind.
struct Field {
    away: Vec<f32>,
    line: Vec<u32>,
}

pub fn near(shape: &Shape, lines: &[Line], reach: f64, work: &mut Work) -> Result<Near, Stopped> {
    let around = Around::new(shape);
    let fields = [
        field(shape, &around, lines, 0, reach, work)?,
        field(shape, &around, lines, 1, reach, work)?,
    ];
    let corners = shape.faces.iter().map(|face| {
        face.points.map(|point| match point {
            NONE => [f32::INFINITY; 2],
            point => [0, 1].map(|kind: usize| fields[kind].away[point as usize]),
        })
    });
    Ok(Near {
        corners: corners.collect(),
        lines: lists(shape, lines, &fields, reach, work)?,
    })
}

/// The whole faces around each point.
struct Around {
    faces: Vec<u32>,
    starts: Vec<u32>,
}

impl Around {
    fn new(shape: &Shape) -> Self {
        let whole = || {
            (0_u32..)
                .zip(&shape.faces)
                .filter(|(_, face)| face.is_whole())
        };
        let mut starts = vec![0_u32; shape.points.len() + 1];
        for point in whole().flat_map(|(_, face)| face.points) {
            starts[point as usize + 1] += 1;
        }
        let mut end = 0;
        for start in &mut starts {
            end += *start;
            *start = end;
        }
        let mut next = starts.clone();
        let mut faces = vec![0; end as usize];
        for (index, face) in whole() {
            for point in face.points {
                let place = &mut next[point as usize];
                faces[*place as usize] = index;
                *place += 1;
            }
        }
        Self { faces, starts }
    }

    fn of(&self, point: u32) -> &[u32] {
        let point = point as usize;
        &self.faces[self.starts[point] as usize..self.starts[point + 1] as usize]
    }
}

fn is_seen(shape: &Shape, line: &Line, from: u32) -> bool {
    let normal = shape.faces[from as usize].normal;
    let turned = |face: u32| shape.faces[face as usize].normal.dot(normal) <= TURNED;
    !line.faces.into_iter().all(turned)
}

/// Each point takes the line of a point near it when it has none nearer.
fn field(
    shape: &Shape,
    around: &Around,
    lines: &[Line],
    kind: usize,
    reach: f64,
    work: &mut Work,
) -> Result<Field, Stopped> {
    let mut field = Field {
        away: vec![f32::INFINITY; shape.points.len()],
        line: vec![NONE; shape.points.len()],
    };
    let mut next = Points::new();
    let take = |field: &mut Field, next: &mut Points, point: u32, line: u32| {
        let place = shape.points[point as usize].as_dvec3();
        let own = &lines[line as usize];
        let away = (to_segment(place, own.ends) + own.late(reach)) as f32;
        if away < field.away[point as usize] && f64::from(away) < reach {
            field.away[point as usize] = away;
            field.line[point as usize] = line;
            // The bits of numbers that are not negative are in the order of the numbers.
            next.push(Reverse((away.to_bits(), point)));
        }
    };
    for (index, line) in (0..).zip(lines) {
        if line.kind as usize == kind {
            for point in line
                .faces
                .map(|face| shape.faces[face as usize].points)
                .concat()
            {
                take(&mut field, &mut next, point, index);
            }
        }
    }
    let end = work.looks + shape.faces.len() * LOOKS;
    while let Some(Reverse((bits, point))) = next.pop() {
        if f32::from_bits(bits) > field.away[point as usize] {
            continue;
        }
        let line = field.line[point as usize];
        for &face in around.of(point) {
            work.look()?;
            if is_seen(shape, &lines[line as usize], face) {
                for other in shape.faces[face as usize].points {
                    take(&mut field, &mut next, other, line);
                }
            }
        }
        if work.looks > end {
            break;
        }
    }
    Ok(field)
}

/// The lines of the large faces and of those that are crossed. Each line goes from face to face, the
/// nearest first, and stops where others are nearer to the whole face.
fn lists(
    shape: &Shape,
    lines: &[Line],
    fields: &[Field; 2],
    reach: f64,
    work: &mut Work,
) -> Result<Vec<Vec<u32>>, Stopped> {
    let count = shape.faces.len();
    let is_large = |face: usize| {
        shape.triangle(face).is_some_and(|triangle| {
            let long = |side| {
                let [from, to] = triangle.side(side);
                from.distance(to)
            };
            (0..3).any(|side| long(side) > reach * LARGE)
        })
    };
    let mut listed: Vec<bool> = (0..count).map(is_large).collect();
    for line in lines.iter().filter(|line| line.side == NONE) {
        for face in line.faces {
            listed[face as usize] = true;
        }
    }
    let mut lists: Vec<Vec<u32>> = vec![Vec::new(); count];
    // For each face and each kind, how far its farthest point is from a line, at most.
    let mut farthest = vec![[reach; 2]; count];
    let mut next = Faces::new();
    let give = |list: &[u32], farthest: [f64; 2], next: &mut Faces, face: u32, line: u32| {
        let (at, own) = (face as usize, &lines[line as usize]);
        if !listed[at] || list.contains(&line) || !is_seen(shape, own, face) {
            return;
        }
        if let Some(triangle) = shape.triangle(at) {
            let away = triangle.to_segment(own.ends) + own.late(reach);
            if away < reach && away <= farthest[own.kind as usize] {
                next.push(Reverse((away.to_bits(), face, line)));
            }
        }
    };
    for (index, line) in (0..).zip(lines) {
        for face in line.faces {
            give(&[], [reach; 2], &mut next, face, index);
        }
    }
    for (index, face) in (0..).zip(&shape.faces) {
        if listed[index as usize] {
            for point in face.points {
                for line in fields.each_ref().map(|field| field.line[point as usize]) {
                    if line != NONE {
                        give(&[], [reach; 2], &mut next, index, line);
                    }
                }
            }
        }
    }
    let mut left = count * EACH + MORE;
    while let Some(Reverse((bits, face, line))) = next.pop() {
        work.look()?;
        let (at, own) = (face as usize, &lines[line as usize]);
        let kind = own.kind as usize;
        let list = &lists[at];
        let away = f64::from_bits(bits);
        if away > farthest[at][kind] || list.len() >= MANY || list.contains(&line) {
            continue;
        }
        if left == 0 {
            break;
        }
        left -= 1;
        lists[at].push(line);
        if let Some(triangle) = shape.triangle(at) {
            let far = triangle.farthest_from(own.ends) + own.late(reach);
            farthest[at][kind] = farthest[at][kind].min(far);
        }
        for link in shape.links_of(at).iter().take(BESIDE) {
            let to = link.to as usize;
            give(&lists[to], farthest[to], &mut next, link.to, line);
        }
    }
    // Those that came before a line that is nearer everywhere.
    for (face, list) in lists.iter_mut().enumerate() {
        if let Some(triangle) = shape.triangle(face) {
            list.retain(|&line| {
                let own = &lines[line as usize];
                let away = triangle.to_segment(own.ends) + own.late(reach);
                away <= farthest[face][own.kind as usize]
            });
        }
    }
    Ok(lists)
}
