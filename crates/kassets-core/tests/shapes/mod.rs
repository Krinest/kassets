//! Shapes made in code to measure a zone: each face says which piece it was modelled as.
//!
//! The smooth ones are solids melted together, turned into one closed mesh by a grid: nothing in
//! the mesh tells where a piece ends. The blocks are the opposite, a few large faces and hard edges
//! whose corners are shared.

use kassets_core::glam::{DVec3, Vec3};
use kassets_core::model::Surface;

/// A mesh, and the piece each triangle comes from.
pub struct Made {
    pub surface: Surface,
    pub pieces: Vec<usize>,
}

/// The distance to a solid, negative inside.
type Solid = Box<dyn Fn(DVec3) -> f64>;

fn solid(distance: impl Fn(DVec3) -> f64 + 'static, melts: f64) -> (Solid, f64) {
    (Box::new(distance), melts)
}

pub struct Shape {
    pub name: &'static str,
    min: DVec3,
    max: DVec3,
    /// Each with how much it melts into those before it.
    solids: Vec<(Solid, f64)>,
    /// The piece that is wanted.
    pub wanted: usize,
    /// Where a click comes from, and where it goes.
    pub clicks: Vec<(Vec3, Vec3)>,
}

const DOWN: Vec3 = Vec3::NEG_Y;
const BACK: Vec3 = Vec3::NEG_Z;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn above(x: f32, z: f32) -> (Vec3, Vec3) {
    (Vec3::new(x, 2.0, z), DOWN)
}

fn ahead(x: f32, y: f32) -> (Vec3, Vec3) {
    (Vec3::new(x, y, 2.0), BACK)
}

fn aside(from: f32, y: f32, z: f32) -> (Vec3, Vec3) {
    (Vec3::new(from, y, z), Vec3::X * -from.signum())
}

/// A box with round edges, by its half sizes.
fn block(p: DVec3, centre: DVec3, half: DVec3, round: f64) -> f64 {
    let q = (p - centre).abs() - half + round;
    q.max(DVec3::ZERO).length() + q.max_element().min(0.0) - round
}

/// Upright, by half its height.
fn cylinder(p: DVec3, centre: DVec3, radius: f64, half: f64, round: f64) -> f64 {
    let p = p - centre;
    let out = p.x.hypot(p.z) - radius + round;
    let up = p.y.abs() - half + round;
    out.max(up).min(0.0) + out.max(0.0).hypot(up.max(0.0)) - round
}

fn bar(p: DVec3, from: DVec3, to: DVec3, radius: f64) -> f64 {
    let along = to - from;
    let share = ((p - from).dot(along) / along.length_squared()).clamp(0.0, 1.0);
    (p - from - along * share).length() - radius
}

fn melted(a: f64, b: f64, by: f64) -> f64 {
    if by == 0.0 {
        return a.min(b);
    }
    let near = (by - (a - b).abs()).max(0.0) / by;
    a.min(b) - near * near * by / 4.0
}

/// An armchair whose seat melts into the arms and the back.
pub fn armchair() -> Shape {
    let back = |p: DVec3| {
        let (sin, cos) = 0.2_f64.sin_cos();
        let (y, z) = (p.y - 0.53, p.z + 0.3);
        let leaning = v(p.x, cos * y - sin * z, sin * y + cos * z);
        block(leaning, DVec3::ZERO, v(0.35, 0.27, 0.06), 0.055)
    };
    let arms = |p: DVec3| {
        let p = v(p.x.abs(), p.y, p.z);
        block(p, v(0.325, 0.38, -0.02), v(0.05, 0.17, 0.3), 0.048)
    };
    let seat = |p: DVec3| {
        let crown = 0.02 * (p.x * 5.0).cos() * ((p.z - 0.03) * 5.0).cos();
        let half = v(0.262, 0.075, 0.285);
        block(p - DVec3::Y * crown, v(0.0, 0.335, 0.035), half, 0.06)
    };
    let legs = |p: DVec3| {
        let p = v(p.x.abs(), p.y, p.z);
        let front = bar(p, v(0.27, 0.02, 0.26), v(0.25, 0.22, 0.24), 0.022);
        front.min(bar(p, v(0.27, 0.02, -0.29), v(0.25, 0.22, -0.24), 0.022))
    };
    let base = |p| block(p, v(0.0, 0.235, 0.0), v(0.32, 0.055, 0.32), 0.04);
    Shape {
        name: "armchair",
        min: v(-0.42, -0.02, -0.47),
        max: v(0.42, 0.86, 0.42),
        solids: vec![
            solid(base, 0.0),
            solid(arms, 0.05),
            solid(back, 0.06),
            solid(seat, 0.035),
            solid(legs, 0.03),
        ],
        wanted: 3,
        clicks: vec![
            above(0.0, 0.05),
            above(0.15, 0.2),
            above(-0.18, -0.1),
            above(-0.22, 0.25),
            above(0.05, -0.18),
            above(0.23, 0.0),
            ahead(0.0, 0.34),
            ahead(0.15, 0.36),
        ],
    }
}

/// A box on a box, with a soft crease between them.
pub fn box_on_box() -> Shape {
    let under = |p| block(p, v(0.0, 0.2, 0.0), v(0.5, 0.2, 0.4), 0.02);
    let over = |p| block(p, v(0.05, 0.52, 0.0), v(0.25, 0.16, 0.22), 0.03);
    Shape {
        name: "box on box",
        min: v(-0.55, -0.05, -0.45),
        max: v(0.55, 0.75, 0.45),
        solids: vec![solid(under, 0.0), solid(over, 0.05)],
        wanted: 1,
        clicks: vec![
            above(0.05, 0.0),
            above(0.2, 0.15),
            ahead(0.05, 0.55),
            aside(2.0, 0.5, 0.1),
            aside(-2.0, 0.6, -0.1),
            ahead(0.2, 0.46),
        ],
    }
}

/// A long cylinder with a groove around it.
pub fn grooved_cylinder() -> Shape {
    let low = |p| cylinder(p, v(0.0, 0.3, 0.0), 0.1, 0.295, 0.01);
    let high = |p| cylinder(p, v(0.0, 0.8, 0.0), 0.1, 0.195, 0.01);
    let core = |p| cylinder(p, v(0.0, 0.6, 0.0), 0.085, 0.02, 0.0);
    Shape {
        name: "grooved cylinder",
        min: v(-0.13, -0.05, -0.13),
        max: v(0.13, 1.05, 0.13),
        solids: vec![solid(low, 0.0), solid(high, 0.0), solid(core, 0.004)],
        wanted: 0,
        clicks: vec![
            ahead(0.0, 0.3),
            ahead(0.0, 0.05),
            ahead(0.0, 0.55),
            aside(2.0, 0.4, 0.0),
            (Vec3::new(0.03, -1.0, 0.02), Vec3::Y),
        ],
    }
}

/// A cushion on a frame of four beams and a board.
pub fn cushion_on_frame() -> Shape {
    let sides = |p: DVec3| {
        let p = v(p.x.abs(), p.y, p.z);
        block(p, v(0.45, 0.15, 0.0), v(0.06, 0.15, 0.4), 0.02)
    };
    let beams = |p: DVec3| {
        let p = v(p.x, p.y, p.z.abs());
        block(p, v(0.0, 0.18, 0.35), v(0.45, 0.05, 0.05), 0.02)
    };
    let board = |p| block(p, v(0.0, 0.2, 0.0), v(0.45, 0.04, 0.35), 0.01);
    let cushion = |p| block(p, v(0.0, 0.29, 0.0), v(0.43, 0.08, 0.38), 0.07);
    Shape {
        name: "cushion on frame",
        min: v(-0.55, -0.05, -0.45),
        max: v(0.55, 0.45, 0.45),
        solids: vec![
            solid(sides, 0.0),
            solid(beams, 0.02),
            solid(board, 0.01),
            solid(cushion, 0.02),
        ],
        wanted: 3,
        clicks: vec![
            above(0.0, 0.0),
            above(0.35, 0.3),
            above(-0.3, -0.2),
            ahead(0.0, 0.29),
            aside(2.0, 0.31, 0.1),
            above(-0.38, 0.33),
        ],
    }
}

/// The handle of a mug.
pub fn mug() -> Shape {
    let bowl = |p| {
        let hole = cylinder(p, v(0.0, 0.06, 0.0), 0.04, 0.055, 0.004);
        cylinder(p, v(0.0, 0.05, 0.0), 0.045, 0.05, 0.004).max(-hole)
    };
    let handle = |p: DVec3| {
        let ring = ((p.x - 0.047).hypot(p.y - 0.05) - 0.028).hypot(p.z) - 0.006;
        ring.max(0.043 - p.x)
    };
    Shape {
        name: "mug",
        min: v(-0.07, -0.01, -0.06),
        max: v(0.1, 0.11, 0.06),
        solids: vec![solid(bowl, 0.0), solid(handle, 0.006)],
        wanted: 1,
        clicks: vec![
            ahead(0.075, 0.05),
            aside(1.0, 0.05, 0.0),
            ahead(0.06, 0.075),
            ahead(0.07, 0.03),
        ],
    }
}

/// The ball of a lamp, on its foot.
pub fn lamp() -> Shape {
    let foot = |p| cylinder(p, v(0.0, 0.02, 0.0), 0.12, 0.02, 0.01);
    let pole = |p| bar(p, v(0.0, 0.03, 0.0), v(0.0, 0.5, 0.0), 0.015);
    let ball = |p: DVec3| p.distance(v(0.0, 0.55, 0.0)) - 0.14;
    Shape {
        name: "lamp",
        min: v(-0.2, -0.02, -0.2),
        max: v(0.2, 0.72, 0.2),
        solids: vec![solid(foot, 0.0), solid(pole, 0.02), solid(ball, 0.015)],
        wanted: 2,
        clicks: vec![
            above(0.0, 0.0),
            ahead(0.0, 0.55),
            aside(2.0, 0.45, 0.0),
            ahead(-0.05, 0.6),
        ],
    }
}

impl Shape {
    fn distance(&self, p: DVec3) -> f64 {
        let solids = self.solids.iter();
        solids.fold(f64::MAX, |all, (solid, by)| melted(all, solid(p), *by))
    }

    fn piece_at(&self, p: DVec3) -> usize {
        let distances = self.solids.iter().map(|(solid, _)| solid(p)).enumerate();
        distances.min_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0
    }

    /// One closed mesh, made with a grid of `cells` along the longest side: a point in each cell the
    /// skin goes through, and a square around each step of the grid that crosses it.
    pub fn mesh(&self, cells: u32) -> Made {
        let size = self.max - self.min;
        let step = size.max_element() / f64::from(cells);
        let count = (size / step)
            .to_array()
            .map(|cells| cells.ceil() as usize + 1);
        let index = |[x, y, z]: [usize; 3]| x + count[0] * (y + count[1] * z);
        let place = |at: [usize; 3]| self.min + DVec3::from(at.map(|i| i as f64)) * step;
        let grid = |margin: usize| {
            let [width, height, depth] = count.map(|n| n - margin);
            (0..depth).flat_map(move |z| {
                (0..height).flat_map(move |y| (0..width).map(move |x| [x, y, z]))
            })
        };
        let field: Vec<f64> = grid(0).map(|at| self.distance(place(at))).collect();

        let mut surface = Surface::default();
        let mut point_of = vec![None; field.len()];
        for at in grid(1) {
            let ends = [0, 1, 2, 3, 4, 5, 6, 7].map(|i| [i & 1, (i >> 1) & 1, i >> 2]);
            let values = ends.map(|end| field[index([0, 1, 2].map(|i| at[i] + end[i]))]);
            let mut sum = DVec3::ZERO;
            let mut crossed = 0;
            for (a, &value) in values.iter().enumerate() {
                for b in [1, 2, 4].map(|bit| a | bit) {
                    if a != b && (value < 0.0) != (values[b] < 0.0) {
                        let [from, to] = [a, b].map(|i| DVec3::from(ends[i].map(|v| v as f64)));
                        sum += from.lerp(to, value / (value - values[b]));
                        crossed += 1;
                    }
                }
            }
            if crossed > 0 {
                point_of[index(at)] = Some(surface.positions.len() as u32);
                let inside = sum / f64::from(crossed) * step;
                surface.positions.push((place(at) + inside).as_vec3());
            }
        }
        for at in grid(1).filter(|at| at.iter().all(|&i| i > 0)) {
            let inside = field[index(at)] < 0.0;
            for axis in 0..3 {
                let mut next = at;
                next[axis] += 1;
                if inside == (field[index(next)] < 0.0) {
                    continue;
                }
                let (one, two) = ((axis + 1) % 3, (axis + 2) % 3);
                let around = [(1, 1), (0, 1), (0, 0), (1, 0)].map(|(i, j)| {
                    let mut cell = at;
                    cell[one] -= i;
                    cell[two] -= j;
                    point_of[index(cell)].unwrap()
                });
                let [a, b, c, d] = around;
                let square = if inside { [a, b, c, d] } else { [a, d, c, b] };
                push_square(&mut surface, square, false);
            }
        }
        let pieces = surface.triangles.iter().map(|triangle| {
            let [a, b, c] = triangle.map(|i| surface.positions[i as usize].as_dvec3());
            self.piece_at((a + b + c) / 3.0)
        });
        let pieces = pieces.collect();
        Made { surface, pieces }
    }
}

fn push_square(surface: &mut Surface, [a, b, c, d]: [u32; 4], other_way: bool) {
    let halves = if other_way {
        [[b, c, d], [b, d, a]]
    } else {
        [[a, b, c], [a, c, d]]
    };
    surface.triangles.extend(halves);
}

/// Blocks side by side: the places where they are cut along each axis, and the piece that fills
/// each cell, if any. Their corners are shared, and each side of a cell is one square, cut in
/// triangles in one way or the other.
pub fn blocks(
    cuts: [&[f32]; 3],
    other_way: bool,
    piece: impl Fn(usize, usize, usize) -> Option<usize>,
) -> Made {
    let corners = cuts.map(<[f32]>::len);
    let index = |at: [usize; 3]| (at[0] + corners[0] * (at[1] + corners[1] * at[2])) as u32;
    let mut made = Made {
        surface: Surface::default(),
        pieces: Vec::new(),
    };
    for z in cuts[2] {
        for y in cuts[1] {
            let row = cuts[0].iter().map(|&x| Vec3::new(x, *y, *z));
            made.surface.positions.extend(row);
        }
    }
    let filled = |at: [usize; 3]| {
        let inside = (0..3).all(|axis| at[axis] + 1 < corners[axis]);
        if inside {
            piece(at[0], at[1], at[2])
        } else {
            None
        }
    };
    for z in 0..corners[2] - 1 {
        for y in 0..corners[1] - 1 {
            for x in 0..corners[0] - 1 {
                let at = [x, y, z];
                let Some(owner) = filled(at) else { continue };
                for axis in 0..3 {
                    let (one, two) = ((axis + 1) % 3, (axis + 2) % 3);
                    for far in [false, true] {
                        let mut beside = at;
                        // Past the first cell there is nothing: the index is out of the grid.
                        beside[axis] = if far {
                            beside[axis] + 1
                        } else {
                            beside[axis].wrapping_sub(1)
                        };
                        if beside[axis] != usize::MAX && filled(beside).is_some() {
                            continue;
                        }
                        let square = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(i, j)| {
                            let mut corner = at;
                            corner[axis] += usize::from(far);
                            corner[one] += i;
                            corner[two] += j;
                            index(corner)
                        });
                        let [a, b, c, d] = square;
                        let square = if far { square } else { [a, d, c, b] };
                        push_square(&mut made.surface, square, other_way);
                        made.pieces.extend([owner; 2]);
                    }
                }
            }
        }
    }
    made
}

pub const SEAT: usize = 3;

/// An armchair of blocks. Its seat comes forward by `forward`, or is flush with the arms.
pub fn block_chair(forward: f32, other_way: bool) -> Made {
    let x = [-0.4, -0.28, 0.28, 0.4];
    let y = [0.0, 0.2, 0.35, 0.6, 0.85];
    let z = [-0.4, -0.25, 0.4, 0.4 + forward];
    let depth = if forward > 0.0 { &z[..] } else { &z[..3] };
    blocks([&x, &y, depth], other_way, |x, y, z| match (x, y, z) {
        (1, 1, 1 | 2) => Some(SEAT),
        (_, _, 2) => None,
        (_, 0, _) => Some(0),
        (_, _, 0) => Some(2),
        (0 | 2, 1 | 2, 1) => Some(1),
        _ => None,
    })
}
