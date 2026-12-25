//! How a texture lies on a surface, put in the texture coordinates of that surface.
//!
//! A file may say it in two ways: in the coordinates, or in a transform that a material makes of
//! them (`KHR_texture_transform`). The coordinates are read by every tool, the FBX ones included; the
//! transform is not, and two parts of one wood whose sizes differ would need a material each.

use std::collections::HashMap;

use glam::{Affine2, Mat3, Mat4, Vec2, Vec3};

use crate::coordinates::axes_of;
use crate::model::Surface;

/// As in `model.wgsl`: from this cosine on, the normal of the corners is that of a shape and not
/// the one of a leaf, which is bent.
const FOLLOWS: f32 = 0.7;
/// As in `model.wgsl`: a second axis is seen where the surface faces it by this share of the first.
const NEARLY: f32 = 0.75;

/// Two that are equal give the same coordinates to the same surface. The numbers are kept as their
/// bits, and only as fine as is seen: two equal chair legs do not differ by a rounding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Laying {
    /// The coordinates of the model, as they are.
    AsTheyAre,
    /// So many times as large.
    Times(u32),
    /// Along the axes of the part, by the matrix from its space to them, and the length of a pattern.
    Along { linear: [u32; 9], pattern: u32 },
}

/// A coordinate, on a surface or in a picture, of 1 is right to a hundred-thousandth.
const FINE: f32 = 65_536.0;

fn fine(value: f32, largest: f32) -> u32 {
    let step = largest.log2().ceil().exp2() / FINE;
    // Without the sign of a zero.
    ((value / step).round() * step + 0.0).to_bits()
}

impl Laying {
    pub fn times(scale: f32) -> Self {
        let scale = fine(scale, scale);
        if scale == 1.0_f32.to_bits() {
            Self::AsTheyAre
        } else {
            Self::Times(scale)
        }
    }

    pub fn along(world: &Mat4, pattern: f32) -> Self {
        let world = Mat3::from_mat4(*world);
        let linear = (axes_of(world).transpose() * world).to_cols_array();
        let largest = linear.iter().fold(f32::MIN_POSITIVE, |a, b| a.max(b.abs()));
        Self::Along {
            linear: linear.map(|value| fine(value, largest)),
            pattern: pattern.to_bits(),
        }
    }

    /// The surface with those coordinates in the set `slot`. `own` is where the model reads its
    /// pictures. Also says whether a side faces two axes almost as much: what is seen there is a mix
    /// of the two, and a surface has only one place in a picture.
    pub fn put(self, surface: &Surface, own: (usize, Affine2), slot: usize) -> (Surface, bool) {
        let mut laid = surface.clone();
        let mut has_seams = false;
        let coordinates = match self {
            Self::AsTheyAre => return (laid, false),
            Self::Times(scale) => {
                let scale = f32::from_bits(scale);
                let place = |uv: &Vec2| own.1.transform_point2(*uv) * scale;
                match surface.uv_sets.get(own.0) {
                    Some(uvs) => uvs.iter().map(place).collect(),
                    None => vec![Vec2::ZERO; surface.positions.len()],
                }
            }
            Self::Along { linear, pattern } => {
                let linear = Mat3::from_cols_array(&linear.map(f32::from_bits));
                let sides = Sides::of(linear, f32::from_bits(pattern));
                let coordinates;
                (laid, coordinates, has_seams) = sides.cut(surface);
                coordinates
            }
        };
        let vertices = laid.positions.len();
        while laid.uv_sets.len() <= slot {
            laid.uv_sets.push(vec![Vec2::ZERO; vertices]);
        }
        laid.uv_sets[slot] = coordinates;
        (laid, has_seams)
    }
}

/// The three axes of a part, each of which gives the picture to the sides that face it.
struct Sides {
    linear: Mat3,
    /// Of the normals.
    turn: Mat3,
    pattern: f32,
}

impl Sides {
    fn of(linear: Mat3, pattern: f32) -> Self {
        let [x, y, z] = [linear.x_axis, linear.y_axis, linear.z_axis];
        // The front of a mirrored part is turned over.
        let side = if linear.determinant() < 0.0 {
            -1.0
        } else {
            1.0
        };
        // Of the size of 1, whatever the unit of the file.
        let longest = x.length().max(y.length()).max(z.length()).max(1e-30);
        let [x, y, z] = [x / longest, y / longest, z / longest];
        Self {
            linear,
            turn: Mat3::from_cols(y.cross(z), z.cross(x), x.cross(y)) * side,
            pattern,
        }
    }

    /// The axis a triangle faces and which way, and whether another one is almost as much faced.
    fn faced(&self, surface: &Surface, triangle: [u32; 3]) -> ((usize, bool), bool) {
        let [a, b, c] = triangle.map(|index| surface.positions[index as usize]);
        let normals = triangle.map(|index| surface.normals[index as usize]);
        let corners = (self.turn * normals.iter().sum::<Vec3>()).normalize_or_zero();
        let plane = (self.turn * (b - a).cross(c - a)).normalize_or(corners);
        let faces = if plane.dot(corners) >= FOLLOWS {
            corners
        } else {
            plane
        };
        let much = faces.abs();
        let axis = much.max_position();
        let is_shared = (0..3).any(|it| it != axis && much[it] > much[axis] * NEARLY);
        ((axis, faces[axis] >= 0.0), is_shared)
    }

    /// Where the picture is read for a point, seen from one side.
    fn place(&self, point: Vec3, (axis, is_front): (usize, bool)) -> Vec2 {
        let at = self.linear * point;
        let side = if is_front { 1.0 } else { -1.0 };
        // The right and the top of the picture for who looks at each side of a box. V goes down.
        let place = match axis {
            0 => Vec2::new(-side * at.z, -at.y),
            1 => Vec2::new(at.x, side * at.z),
            _ => Vec2::new(side * at.x, -at.y),
        };
        place / self.pattern
    }

    /// The surface, whose corners are doubled where two sides share them, with its coordinates.
    fn cut(&self, surface: &Surface) -> (Surface, Vec<Vec2>, bool) {
        let mut known: HashMap<(u32, (usize, bool)), u32> = HashMap::new();
        let mut from: Vec<usize> = Vec::new();
        let mut coordinates = Vec::new();
        let mut has_seams = false;
        let mut triangles = Vec::with_capacity(surface.triangles.len());
        for &triangle in &surface.triangles {
            let (side, is_shared) = self.faced(surface, triangle);
            has_seams |= is_shared;
            triangles.push(triangle.map(|index| {
                *known.entry((index, side)).or_insert_with(|| {
                    let at = index as usize;
                    from.push(at);
                    coordinates.push(self.place(surface.positions[at], side));
                    (from.len() - 1) as u32
                })
            }));
        }
        let uv_sets = surface.uv_sets.iter();
        let cut = Surface {
            material: surface.material,
            positions: from.iter().map(|&at| surface.positions[at]).collect(),
            normals: from.iter().map(|&at| surface.normals[at]).collect(),
            tangents: Vec::new(),
            uv_sets: uv_sets
                .map(|set| from.iter().map(|&at| set[at]).collect())
                .collect(),
            // None when there are none.
            colours: from
                .iter()
                .filter_map(|&at| surface.colours.get(at).copied())
                .collect(),
            triangles,
        };
        (cut, coordinates, has_seams)
    }
}
