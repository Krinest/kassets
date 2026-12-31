//! Whether two outputs are the same shape, and whether one is its own mirror.
//!
//! The mirror of a box has the same faces, cut in two along the other diagonal. So a flat face counts by
//! its outline, and only the triangles that bend by themselves.

use std::collections::HashMap;

use glam::Vec3;
use sha2::{Digest, Sha256};

use crate::model::{Mesh, Surface};

type Hash = [u8; 32];

/// How far from the plane of a triangle the normals of its corners may be, for it to be flat.
const FLAT: f32 = 1e-5;

/// What tells the materials of a mesh from any other in the project, by their places.
pub(super) struct Worn<'a> {
    pub id: &'a str,
    /// Whether it wears a picture: how it lies counts then.
    pub is_pictured: bool,
}

/// The number of a shape, or of its mirror across X. The order of its triangles does not count, nor how
/// its flat faces are cut in triangles.
pub(super) fn number_of(mesh: &Mesh, worn: &[Worn], mirrored: bool) -> String {
    let mut sides: HashMap<(Hash, Hash), u32> = HashMap::new();
    let mut bent: Vec<[Hash; 3]> = Vec::new();
    for surface in &mesh.surfaces {
        let worn = surface.material.and_then(|material| worn.get(material));
        let corners = corners(surface, worn, mirrored);
        for &[a, b, c] in &surface.triangles {
            let is_flat = is_flat(surface, [a, b, c]);
            // The corners of a mirror turn the other way.
            let turned = if mirrored { [a, c, b] } else { [a, b, c] };
            let [a, b, c] = turned.map(|index| corners[index as usize]);
            if !is_flat {
                // From the same corner, whichever it was given from.
                let all = [[a, b, c], [b, c, a], [c, a, b]];
                bent.extend(all.into_iter().min());
                continue;
            }
            for (from, to) in [(a, b), (b, c), (c, a)] {
                // The side of two triangles of a face is no side of the face.
                match sides.get_mut(&(to, from)) {
                    Some(1) => {
                        sides.remove(&(to, from));
                    }
                    Some(count) => *count -= 1,
                    None => *sides.entry((from, to)).or_default() += 1,
                }
            }
        }
    }
    let mut sides: Vec<((Hash, Hash), u32)> = sides.into_iter().collect();
    sides.sort_unstable();
    bent.sort_unstable();
    let mut number = crate::content::Number::default();
    number.add(&(mesh.name.len() as u64).to_le_bytes());
    number.add(mesh.name.as_bytes());
    for ((from, to), count) in sides {
        number.add(&from);
        number.add(&to);
        number.add(&count.to_le_bytes());
    }
    number.add(b"bent");
    for triangle in bent {
        number.add(triangle.as_flattened());
    }
    number.digits()
}

/// Whether the mirror of a shape is the same one. Never when it wears a picture, which has a left and a
/// right.
pub(super) fn is_own_mirror(mesh: &Mesh, worn: &[Worn]) -> bool {
    let materials = mesh.surfaces.iter().filter_map(|surface| surface.material);
    let mut worn_here = materials.filter_map(|material| worn.get(material));
    !worn_here.any(|it| it.is_pictured)
        && number_of(mesh, worn, false) == number_of(mesh, worn, true)
}

/// A number for each corner of a surface.
fn corners(surface: &Surface, worn: Option<&Worn>, mirrored: bool) -> Vec<Hash> {
    let flip = |mut at: Vec3| {
        if mirrored {
            at.x = -at.x;
        }
        // -0 is 0.
        (at + Vec3::ZERO).to_array()
    };
    let of = |index: usize| -> Hash {
        let mut hash = Sha256::new();
        let mut add = |numbers: &[f32]| {
            for number in numbers {
                hash.update(number.to_le_bytes());
            }
        };
        add(&flip(surface.positions[index]));
        add(&flip(surface.normals[index]));
        if let Some(colour) = surface.colours.get(index) {
            add(&colour.to_array());
        }
        if worn.is_some_and(|it| it.is_pictured) {
            for uv in surface.uv_sets.iter().filter_map(|set| set.get(index)) {
                add(&uv.to_array());
            }
        }
        hash.update(worn.map_or("", |it| it.id).as_bytes());
        let mut number = Hash::default();
        number.copy_from_slice(&hash.finalize());
        number
    };
    (0..surface.positions.len()).map(of).collect()
}

/// Whether the light on a triangle is that of its plane.
fn is_flat(surface: &Surface, triangle: [u32; 3]) -> bool {
    let [a, b, c] = triangle.map(|index| surface.positions[index as usize]);
    let normals = triangle.map(|index| surface.normals[index as usize]);
    let plane = (b - a).cross(c - a).normalize_or_zero();
    normals[0] == normals[1]
        && normals[1] == normals[2]
        && plane != Vec3::ZERO
        && plane.abs_diff_eq(normals[0], FLAT)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square that looks towards +Z, cut along one diagonal or the other, from `x` on.
    fn square(x: f32, other: bool) -> Mesh {
        let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        let triangles = match other {
            false => vec![[0, 1, 2], [0, 2, 3]],
            true => vec![[1, 2, 3], [3, 0, 1]],
        };
        Mesh {
            name: "square".into(),
            surfaces: vec![Surface {
                material: Some(0),
                positions: corners.map(|(a, b)| Vec3::new(a + x, b, 0.0)).to_vec(),
                normals: vec![Vec3::Z; 4],
                triangles,
                ..Surface::default()
            }],
        }
    }

    fn worn(is_pictured: bool) -> [Worn<'static>; 1] {
        [Worn {
            id: "oak",
            is_pictured,
        }]
    }

    #[test]
    fn a_flat_face_is_the_same_however_it_is_cut() {
        let plain = worn(false);
        let number = |mesh: &Mesh| number_of(mesh, &plain, false);
        let one = square(0.0, false);
        assert_eq!(number(&one), number(&square(0.0, true)));
        assert_ne!(number(&one), number(&square(0.5, false)));
        let mut back = one.clone();
        back.surfaces[0].triangles = vec![[0, 2, 1], [0, 3, 2]];
        assert_ne!(number(&one), number(&back));
    }

    #[test]
    fn a_shape_around_the_middle_is_its_own_mirror() {
        let plain = worn(false);
        assert!(is_own_mirror(&square(-0.5, false), &plain));
        assert!(!is_own_mirror(&square(0.0, false), &plain));
        // A picture has a left and a right.
        assert!(!is_own_mirror(&square(-0.5, false), &worn(true)));
    }
}
