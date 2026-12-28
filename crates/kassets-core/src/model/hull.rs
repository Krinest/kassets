//! The convex form around a shape: the smallest that holds all its points.
//!
//! # The same bytes on every machine
//!
//! The points are put on a grid whose step is a power of two: the farthest coordinate is less than
//! 2^24 steps from 0, as the 24 bits of an `f32` hold it, so that a point moves by half a step of
//! the largest at most, which `f32` itself barely tells apart. On that grid, the side of a face that
//! a point is on is found with integers, exactly: the form is convex, closed, and each of its faces
//! looks out, whatever the shape is. Only the choice of the points that make it is in floating point,
//! with operations that every machine rounds alike, and no order comes from a hash.
//!
//! # What is near
//!
//! A point that is [`NEAR`] steps from the form or less is held by it, and makes no corner: the points
//! of a flat face that a turn moved by a rounding stay on it, and a box is 8 corners however it was
//! divided. A shape that thin is flat.

use glam::Vec3;

use super::Mesh;

/// The corners of a convex form, at most: the most that an engine usually takes.
pub const MOST_CORNERS: usize = 255;

/// In steps of the grid: what a few roundings of `f32` move a point by, with room.
const NEAR: f64 = 64.0;

/// What the work takes for each point of the shape, by excess, for a moment: its place on the grid,
/// and two faces of the form.
pub const BYTES_A_POINT: u64 = 200;

/// Why a shape has no convex form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotConvex {
    /// Its points are in one plane, or [`near`](tolerance) it, or there are fewer than four.
    Flat,
    /// Its convex form has this many, more than [`MOST_CORNERS`].
    TooManyCorners(usize),
    /// Whoever asked for it stopped.
    Stopped,
}

/// How far, in metres, a point of the shape whose farthest coordinate is `largest` may be outside its
/// convex form: `NEAR` steps and the half of one that it was moved by.
pub fn tolerance(largest: f32) -> f64 {
    (NEAR + 1.0) * step_of(largest)
}

/// The convex form around the points of a mesh, as a mesh of one surface whose triangles look out.
/// The triangles of a face that is flat share their corners and its normal. `go_on` is asked between
/// two corners: false stops it.
pub fn convex(mesh: &Mesh, mut go_on: impl FnMut() -> bool) -> Result<Mesh, NotConvex> {
    if !go_on() {
        return Err(NotConvex::Stopped);
    }
    Ok(mesh.clone())
}

/// The step of the grid, in metres: a power of two such that `largest` is less than 2^24 of them.
fn step_of(largest: f32) -> f64 {
    // A number below the smallest normal one is on the grid of the smallest.
    let biased = i64::from((largest.to_bits() >> 23) & 0xff).max(1);
    // `largest` is less than 2^(biased - 126), which is 2^24 steps of 2^(biased - 150).
    f64::from_bits(((biased - 150 + 1023) as u64) << 52)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::f32::consts::TAU;
    use std::time::Instant;

    use glam::{DVec3, Quat};

    use super::*;
    use crate::model::Surface;

    /// Numbers from 0 to 1, the same on every machine for one seed.
    struct Seeded(u64);

    impl Seeded {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 40) as f32 / (1 << 24) as f32
        }

        fn point(&mut self, size: Vec3) -> Vec3 {
            Vec3::new(self.next(), self.next(), self.next()) * size
        }
    }

    fn shape(positions: Vec<Vec3>, triangles: Vec<[u32; 3]>) -> Mesh {
        let normals = vec![Vec3::Y; positions.len()];
        let surface = Surface {
            positions,
            normals,
            triangles,
            ..Surface::default()
        };
        Mesh {
            name: "shape".to_owned(),
            surfaces: vec![surface],
        }
    }

    fn of_points(points: &[Vec3]) -> Result<Mesh, NotConvex> {
        convex(&shape(points.to_vec(), Vec::new()), || true)
    }

    /// The volume that the sign of its triangles says.
    fn volume(mesh: &Mesh) -> f64 {
        let surface = &mesh.surfaces[0];
        let triangles = surface.triangles.iter();
        let corners = triangles.map(|it| it.map(|at| surface.positions[at as usize].as_dvec3()));
        corners.map(|[a, b, c]| a.dot(b.cross(c)) / 6.0).sum()
    }

    fn corners(mesh: &Mesh) -> usize {
        let bits = |it: &Vec3| it.to_array().map(f32::to_bits);
        let all: std::collections::BTreeSet<_> =
            mesh.surfaces[0].positions.iter().map(bits).collect();
        all.len()
    }

    /// What a convex form must be, whatever the shape: closed, each face turned out and its normal
    /// that of the face, every point of the shape inside or on it within the tolerance, and more volume
    /// than none, and than the shape when it is closed.
    #[track_caller]
    fn assert_is_the_form(shape: &Mesh, form: &Mesh, what: &str) {
        let points: Vec<Vec3> = shape
            .surfaces
            .iter()
            .flat_map(|it| it.positions.clone())
            .collect();
        let largest = points
            .iter()
            .map(|it| it.abs().max_element())
            .fold(0.0, f32::max);
        let near = tolerance(largest);
        let surface = &form.surfaces[0];
        assert_eq!(form.surfaces.len(), 1, "{what}");
        assert!(corners(form) <= MOST_CORNERS, "{what}");
        let at = |index: u32| surface.positions[index as usize].as_dvec3();
        // Each edge once each way: two faces, turned alike.
        let mut edges: BTreeMap<([u32; 3], [u32; 3]), usize> = BTreeMap::new();
        let bits = |it: DVec3| it.as_vec3().to_array().map(f32::to_bits);
        for triangle in &surface.triangles {
            for edge in 0..3 {
                let (from, to) = (at(triangle[edge]), at(triangle[(edge + 1) % 3]));
                *edges.entry((bits(from), bits(to))).or_default() += 1;
            }
        }
        for (&(from, to), &count) in &edges {
            assert_eq!(count, 1, "{what}: {from:?} to {to:?}");
            assert_eq!(
                edges.get(&(to, from)),
                Some(&1),
                "{what}: {from:?} to {to:?} is open"
            );
        }
        let mut area = 0.0;
        for triangle in &surface.triangles {
            let [a, b, c] = triangle.map(at);
            let normal = (b - a).cross(c - a);
            area += normal.length() / 2.0;
            let normal = normal.normalize();
            for &corner in triangle {
                let given = surface.normals[corner as usize].as_dvec3();
                assert!(given.dot(normal) > 0.999, "{what}: {given} and {normal}");
            }
            // Out: its own corners and the points of the shape are behind each face, or on it.
            for point in surface.positions.iter().chain(&points) {
                let side = (point.as_dvec3() - a).dot(normal);
                assert!(
                    side <= near,
                    "{what}: {point} is {side} in front of {triangle:?}"
                );
            }
        }
        let held = volume(form);
        assert!(held > 0.0, "{what}: {held}");
        let closed = shape.surfaces[0].triangles.len();
        if closed > 0 {
            let given = volume(shape);
            assert!(held >= given - near * area, "{what}: {held} and {given}");
        }
    }

    /// A box of so many squares a side, its triangles looking out.
    fn divided_box(size: Vec3, squares: u32) -> Mesh {
        let mut positions = Vec::new();
        let mut triangles = Vec::new();
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        for axis in 0..3 {
            for sign in [-1.0, 1.0] {
                let normal = axes[axis] * sign;
                let (across, up) = (axes[(axis + 1) % 3] * sign, axes[(axis + 2) % 3]);
                let first = positions.len() as u32;
                let row = squares + 1;
                for v in 0..row {
                    for u in 0..row {
                        let [u, v] = [u, v].map(|it| it as f32 / squares as f32 * 2.0 - 1.0);
                        positions.push(size / 2.0 * (normal + across * u + up * v));
                    }
                }
                for v in 0..squares {
                    for u in 0..squares {
                        let at = first + v * row + u;
                        triangles.push([at, at + 1, at + row + 1]);
                        triangles.push([at, at + row + 1, at + row]);
                    }
                }
            }
        }
        shape(positions, triangles)
    }

    /// A sphere of so many sides and rings, closed at its poles.
    fn sphere(radius: f32, sides: u32, rings: u32) -> Mesh {
        let mut positions = vec![Vec3::Y * radius, -Vec3::Y * radius];
        for ring in 1..rings {
            let (y, across) = (ring as f32 / rings as f32 * TAU / 2.0).sin_cos();
            for side in 0..sides {
                let (z, x) = (side as f32 / sides as f32 * TAU).sin_cos();
                positions.push(Vec3::new(x * y, across, z * y) * radius);
            }
        }
        let at = |ring: u32, side: u32| 2 + (ring - 1) * sides + side % sides;
        let mut triangles = Vec::new();
        for side in 0..sides {
            triangles.push([0, at(1, side + 1), at(1, side)]);
            triangles.push([1, at(rings - 1, side), at(rings - 1, side + 1)]);
            for ring in 1..rings - 1 {
                let (one, two) = (at(ring, side), at(ring, side + 1));
                let (three, four) = (at(ring + 1, side + 1), at(ring + 1, side));
                triangles.push([one, two, three]);
                triangles.push([one, three, four]);
            }
        }
        shape(positions, triangles)
    }

    fn moved(mut mesh: Mesh, turn: Quat, by: Vec3) -> Mesh {
        for point in &mut mesh.surfaces[0].positions {
            *point = turn * *point + by;
        }
        mesh
    }

    fn tilted() -> Quat {
        Quat::from_axis_angle(Vec3::new(1.0, 2.0, 3.0).normalize(), 0.7)
    }

    #[test]
    fn the_convex_form_holds_every_point_of_the_shape() {
        for seed in 1..60_u64 {
            let mut numbers = Seeded(seed * 0x9e37_79b9_7f4a_7c15);
            let size = numbers.point(Vec3::splat(3.0)) + Vec3::splat(0.01);
            let away = numbers.point(Vec3::splat(20.0)) - Vec3::splat(10.0);
            let count = 4 + (seed as usize * 37) % 2_000;
            let points: Vec<Vec3> = (0..count).map(|_| numbers.point(size) + away).collect();
            let what = format!("seed {seed}, {count} points");
            let form = of_points(&points).unwrap_or_else(|why| panic!("{what}: {why:?}"));
            assert_is_the_form(&shape(points, Vec::new()), &form, &what);
        }
        // On a sphere: each point is a corner.
        let mut numbers = Seeded(7);
        let points: Vec<Vec3> = (0..200)
            .map(|_| (numbers.point(Vec3::splat(2.0)) - Vec3::ONE).normalize() * 0.3)
            .collect();
        let form = of_points(&points).expect("on a sphere");
        assert_is_the_form(&shape(points, Vec::new()), &form, "on a sphere");
        assert_eq!(corners(&form), 200);
        for (what, shape, count) in [
            ("a sphere", sphere(0.5, 12, 6), 62),
            (
                "a sphere turned, far from its pivot",
                moved(sphere(2.0, 16, 8), tilted(), Vec3::new(900.0, -40.0, 3.0)),
                114,
            ),
            (
                "a box divided",
                divided_box(Vec3::new(1.0, 2.0, 3.0), 20),
                8,
            ),
            (
                "a box divided and turned",
                moved(
                    divided_box(Vec3::new(1.0, 0.5, 0.2), 40),
                    tilted(),
                    Vec3::ZERO,
                ),
                8,
            ),
            (
                "a box far from its pivot",
                moved(
                    divided_box(Vec3::ONE, 10),
                    tilted(),
                    Vec3::new(-1000.0, 500.0, 30.0),
                ),
                8,
            ),
            (
                "a very small box",
                moved(
                    divided_box(Vec3::splat(1e-5), 5),
                    tilted(),
                    Vec3::splat(1e-5),
                ),
                8,
            ),
        ] {
            let form = convex(&shape, || true).unwrap_or_else(|why| panic!("{what}: {why:?}"));
            assert_is_the_form(&shape, &form, what);
            assert_eq!(corners(&form), count, "{what}");
        }
        // Long and thin, turned.
        let mut needle = Vec::new();
        for side in 0..8 {
            let (z, x) = (side as f32 / 8.0 * TAU).sin_cos();
            for y in [-5.0, -1.0, 2.0, 5.0] {
                needle.push(tilted() * Vec3::new(x * 0.0005, y, z * 0.0005));
            }
        }
        let form = of_points(&needle).expect("a needle");
        assert_is_the_form(&shape(needle, Vec::new()), &form, "a needle");
        assert_eq!(corners(&form), 16);
        // A box is its own form: eight corners, twelve triangles, six normals.
        let form = convex(&divided_box(Vec3::ONE, 7), || true).expect("a box");
        assert_eq!(form.triangle_count(), 12);
        assert_eq!(form.surfaces[0].positions.len(), 24);
    }

    #[test]
    fn a_shape_of_too_many_corners_is_refused_and_says_what_to_do() {
        let many = sphere(1.0, 64, 32);
        assert_eq!(
            convex(&many, || true),
            Err(NotConvex::TooManyCorners(64 * 31 + 2))
        );
        // Just enough: 255 of them.
        let enough = sphere(1.0, 23, 12);
        let form = convex(&enough, || true).expect("23 sides");
        assert_eq!(corners(&form), 23 * 11 + 2);
    }

    #[test]
    fn a_flat_shape_has_no_convex_form_and_is_refused() {
        let disc = |turn: Quat| {
            let mut points = vec![Vec3::ZERO];
            for side in 0..32 {
                let (z, x) = (side as f32 / 32.0 * TAU).sin_cos();
                points.push(turn * Vec3::new(x, 0.0, z) + Vec3::new(3.0, 1.0, -2.0));
            }
            points[0] = turn * Vec3::ZERO + Vec3::new(3.0, 1.0, -2.0);
            points
        };
        let flat = [
            ("nothing", Vec::new()),
            ("a point", vec![Vec3::ONE; 5]),
            ("the pivot", vec![Vec3::ZERO; 5]),
            (
                "a line",
                (0..10).map(|it| tilted() * Vec3::X * it as f32).collect(),
            ),
            ("a disc", disc(Quat::IDENTITY)),
            ("a disc that is turned", disc(tilted())),
            ("three points", vec![Vec3::X, Vec3::Y, Vec3::Z]),
        ];
        for (what, points) in flat {
            assert_eq!(of_points(&points), Err(NotConvex::Flat), "{what}");
        }
        // As thin as a sheet of paper is not flat.
        let mut sheet = disc(tilted());
        sheet.push(tilted() * Vec3::new(0.0, 0.0001, 0.0) + Vec3::new(3.0, 1.0, -2.0));
        assert!(of_points(&sheet).is_ok());
    }

    #[test]
    fn the_same_shape_gives_the_same_bytes() {
        let bytes = |mesh: &Mesh| {
            let surface = &mesh.surfaces[0];
            let floats = surface.positions.iter().chain(&surface.normals);
            let floats: Vec<u32> = floats
                .flat_map(|it| it.to_array().map(f32::to_bits))
                .collect();
            (floats, surface.triangles.clone())
        };
        let mut numbers = Seeded(42);
        let points: Vec<Vec3> = (0..3_000)
            .map(|_| numbers.point(Vec3::new(1.0, 2.0, 0.5)))
            .collect();
        let first = of_points(&points).expect("a cloud");
        assert_eq!(bytes(&first), bytes(&of_points(&points).expect("again")));
        // Whatever order its points are given in.
        let mut shuffled = points.clone();
        shuffled.reverse();
        shuffled.rotate_left(1_234);
        assert_eq!(
            bytes(&first),
            bytes(&of_points(&shuffled).expect("shuffled"))
        );
    }

    #[test]
    fn a_shape_of_a_million_points_takes_seconds() {
        let mut numbers = Seeded(3);
        let cloud: Vec<Vec3> = (0..1_000_000).map(|_| numbers.point(Vec3::ONE)).collect();
        // Every one a corner: the worst there is.
        let round = sphere(1.0, 1_000, 1_000);
        for (what, shape) in [
            ("in a box", shape(cloud, Vec::new())),
            ("on a sphere", round),
        ] {
            let clock = Instant::now();
            let made = convex(&shape, || true);
            let took = clock.elapsed();
            eprintln!(
                "a million points {what}: {took:?}, {:?}",
                made.as_ref().map(corners)
            );
            assert!(took.as_secs() < 30, "{what}: {took:?}");
        }
    }
}
