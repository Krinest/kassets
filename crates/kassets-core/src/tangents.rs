//! The tangents of a surface that has none, for a normal map: normal maps are made for those of
//! MikkTSpace. The renderer draws with them and a written model holds them: both ask here.

use bevy_mikktspace::{Geometry, TangentSpace, generate_tangents};
use glam::{Affine2, Vec2};

use crate::model::Surface;

/// The tangent of each corner of each triangle, `w` being its side. `uv_set` holds the coordinates
/// of the normal map, and `uv_transform` is how the material turns or stretches them. None when the
/// surface has no such coordinates.
pub fn of_corners(
    surface: &Surface,
    uv_set: usize,
    uv_transform: Affine2,
) -> Option<Vec<[f32; 4]>> {
    struct Corners<'a> {
        surface: &'a Surface,
        uvs: Vec<Vec2>,
        tangents: Vec<[f32; 4]>,
    }

    impl Corners<'_> {
        fn at(&self, face: usize, corner: usize) -> usize {
            self.surface.triangles[face][corner] as usize
        }
    }

    impl Geometry for Corners<'_> {
        fn num_faces(&self) -> usize {
            self.surface.triangles.len()
        }

        fn num_vertices_of_face(&self, _: usize) -> usize {
            3
        }

        fn position(&self, face: usize, corner: usize) -> [f32; 3] {
            self.surface.positions[self.at(face, corner)].to_array()
        }

        fn normal(&self, face: usize, corner: usize) -> [f32; 3] {
            self.surface.normals[self.at(face, corner)].to_array()
        }

        fn tex_coord(&self, face: usize, corner: usize) -> [f32; 2] {
            let uv = self.uvs[self.at(face, corner)];
            // V goes down here, and up in a normal map.
            [uv.x, 1.0 - uv.y]
        }

        fn set_tangent(&mut self, space: Option<TangentSpace>, face: usize, corner: usize) {
            if let Some(space) = space {
                self.tangents[face * 3 + corner] = space.tangent_encoded();
            }
        }
    }

    let uvs = surface.uv_sets.get(uv_set)?;
    let uvs = uvs.iter().map(|&uv| uv_transform.transform_point2(uv));
    let mut corners = Corners {
        surface,
        uvs: uvs.collect(),
        tangents: vec![[0.0; 4]; surface.triangles.len() * 3],
    };
    generate_tangents(&mut corners).ok()?;
    Some(corners.tangents)
}
