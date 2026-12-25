//! The triangles of an FBX mesh, cut by material.

use std::collections::{BTreeMap, HashMap};

use glam::{DMat3, DMat4, DVec3, DVec4, Vec2, Vec3, Vec4};
use ufbx::{AllocatorOpts, ColorSet, UvSet, VertexStream};

use super::{Reader, own_allocator, place};
use crate::model::{FARTHEST, Mesh, Surface, mend_colours};
use crate::report::{FindingKind, Problem, ReadErrorKind};

/// The value a list gives to a corner, if the file has one there.
fn value<T: Copy>(values: &[T], indices: &[u32], corner: u32) -> Option<T> {
    let index = *indices.get(corner as usize)?;
    values.get(index as usize).copied()
}

/// The sets of texture coordinates of a mesh, in the order of [`Surface::uv_sets`].
pub(super) fn uv_sets(mesh: &ufbx::Mesh) -> impl Iterator<Item = &UvSet> {
    mesh.uv_sets.iter().filter(|set| set.vertex_uv.exists)
}

/// The layers of colours of a mesh. The first one is read.
fn color_sets(mesh: &ufbx::Mesh) -> impl Iterator<Item = &ColorSet> {
    mesh.color_sets.iter().filter(|set| set.vertex_color.exists)
}

impl Reader<'_> {
    /// A mesh, moved to the space of its part. `slots` are the materials its faces choose from.
    pub(super) fn mesh(
        &mut self,
        mesh: &ufbx::Mesh,
        to_part: &DMat4,
        slots: &[u32],
    ) -> Result<Mesh, Problem> {
        let here = place("Geometry", &mesh.element);
        if color_sets(mesh).count() > 1 {
            let what = "only the first colours of the corners are read";
            self.findings.add(FindingKind::NotRead, &here, what);
        }
        if mesh.generated_normals && mesh.num_triangles > 0 {
            let what = "there are no normals: they are computed from the hard edges";
            self.findings.add(FindingKind::NoNormals, &here, what);
        }

        // Two slots may hold the same material: they make one surface, at the place of the first.
        let mut first = HashMap::new();
        let first: Vec<usize> = (0..)
            .zip(slots)
            .map(|(slot, material)| *first.entry(material).or_insert(slot))
            .collect();
        // A mesh is read again for each place it is put at, and its name with it.
        self.memory.take(&here, mesh.element.name.len(), 1)?;
        // Those of the largest polygon are there twice: it is cut on its own first.
        let corners = mesh.num_triangles.saturating_add(mesh.max_face_triangles);
        let corners = corners.saturating_mul(3);
        self.memory.take(&here, corners, size_of::<u32>())?;
        let by_slot = self.corners(mesh, to_part.determinant() < 0.0, &first, &here)?;
        self.memory.left += (corners * size_of::<u32>()) as u64;

        let mut surfaces = Vec::with_capacity(by_slot.len());
        for (slot, corners) in by_slot {
            let material = slots.get(slot).map(|&material| material as usize);
            surfaces.push(self.surface(mesh, material, &corners, to_part, &here)?);
        }
        Ok(Mesh {
            name: mesh.element.name.to_string(),
            surfaces,
        })
    }

    /// The corners of the triangles of each material, three by three.
    fn corners(
        &self,
        mesh: &ufbx::Mesh,
        mirrored: bool,
        first: &[usize],
        here: &str,
    ) -> Result<BTreeMap<usize, Vec<u32>>, Problem> {
        let positions = &mesh.vertex_position;
        let mut by_slot = BTreeMap::<usize, Vec<u32>>::new();
        let mut cut = Vec::new();
        for (index, face) in mesh.faces.iter().enumerate() {
            let sides = face.num_indices as usize;
            if sides < 3 || mesh.face_hole.get(index) == Some(&true) {
                continue;
            }
            let begin = face.index_begin as usize;
            let vertices = begin
                .checked_add(sides)
                .and_then(|end| positions.indices.get(begin..end));
            let is_there = |vertex: &u32| (*vertex as usize) < positions.values.len();
            if !vertices.is_some_and(|vertices| vertices.iter().all(is_there)) {
                let what = format!("polygon {index} uses a vertex that does not exist");
                return Err(Problem::damaged(here, what));
            }
            cut.resize((sides - 2) * 3, 0);
            let count = ufbx::triangulate_face(&mut cut, mesh, *face) as usize;
            // A face that names no material takes the first one.
            let slot = mesh.face_material.get(index).map_or(0, |&s| s as usize);
            let slot = first.get(slot).copied().unwrap_or(usize::MAX);
            let corners = by_slot.entry(slot).or_default();
            for &[a, b, c] in cut[..count * 3].as_chunks::<3>().0 {
                // Seen in a mirror, a triangle turns the other way.
                corners.extend(if mirrored { [a, c, b] } else { [a, b, c] });
            }
        }
        by_slot.retain(|_, corners| !corners.is_empty());
        Ok(by_slot)
    }

    fn surface(
        &mut self,
        mesh: &ufbx::Mesh,
        material: Option<usize>,
        corners: &[u32],
        to_part: &DMat4,
        here: &str,
    ) -> Result<Surface, Problem> {
        // The tangents of the first set are the ones of the pictures, in nearly every file.
        let tangents = uv_sets(mesh)
            .next()
            .filter(|set| set.vertex_tangent.exists && set.vertex_bitangent.exists);
        let colours = color_sets(mesh).next();
        let vertex = size_of::<Vec3>() * 2
            + size_of::<Vec2>() * uv_sets(mesh).count()
            + colours.map_or(0, |_| size_of::<Vec4>())
            + tangents.map_or(0, |_| size_of::<Vec4>());
        self.memory
            .take(here, corners.len(), vertex + size_of::<u32>())?;

        let mut surface = Surface {
            material,
            ..Surface::default()
        };
        let list = &mesh.vertex_position;
        surface.positions.reserve_exact(corners.len());
        for &corner in corners {
            let point = value(&list.values, &list.indices, corner).unwrap_or_default();
            let point = to_part.transform_point3(vector(point)).as_vec3();
            if !point.to_array().iter().all(|v| v.abs() <= FARTHEST) {
                let what = "a position is not a number, or is far too large";
                return Err(Problem::damaged(here, what));
            }
            surface.positions.push(point);
        }
        for set in uv_sets(mesh) {
            let list = &set.vertex_uv;
            let mut wrong = false;
            let mut uv = |corner: &u32| {
                let uv = value(&list.values, &list.indices, *corner);
                // V goes up in FBX, and down in the model.
                let uv = uv.map(|uv| Vec2::new(uv.x as f32, (1.0 - uv.y) as f32));
                uv.filter(|uv| uv.is_finite()).unwrap_or_else(|| {
                    wrong = true;
                    Vec2::ZERO
                })
            };
            surface.uv_sets.push(corners.iter().map(&mut uv).collect());
            if wrong {
                let what = "texture coordinates that are missing or not numbers are replaced by 0";
                self.findings.add(FindingKind::Damaged, here, what);
            }
        }
        if let Some(set) = colours {
            let list = &set.vertex_color;
            let colour = |corner: &u32| {
                let colour = value(&list.values, &list.indices, *corner);
                colour.map_or(Vec4::NAN, |it| {
                    let [red, green, blue] = [it.x, it.y, it.z].map(light_of);
                    DVec4::new(red, green, blue, it.w).as_vec4()
                })
            };
            surface.colours = corners.iter().map(colour).collect();
            for what in mend_colours(&mut surface.colours).into_iter().flatten() {
                self.findings.add(FindingKind::Damaged, here, what);
            }
            // The layer is the one of all the materials of the mesh: those that it leaves white have
            // no colours.
            if surface.colours.iter().all(|colour| *colour == Vec4::ONE) {
                surface.colours = Vec::new();
            }
        }
        self.directions(mesh, tangents, corners, to_part, &mut surface, here);

        // About as much again as what it makes smaller, for a moment.
        let most = usize::try_from(self.limits.memory.saturating_mul(2)).unwrap_or(usize::MAX);
        let count = weld(&mut surface, corners.len(), most).ok_or_else(|| {
            let what = "the model needs more memory than allowed";
            Problem::new(ReadErrorKind::TooLarge, here, what)
        })?;
        self.memory.left += ((corners.len() - count) * vertex) as u64;
        Ok(surface)
    }

    /// The normals and the tangents, one for each corner.
    fn directions(
        &mut self,
        mesh: &ufbx::Mesh,
        tangents: Option<&UvSet>,
        corners: &[u32],
        to_part: &DMat4,
        surface: &mut Surface,
        here: &str,
    ) {
        let linear = DMat3::from_mat4(*to_part);
        let for_normals = matrix_for_normals(&linear);
        let list = &mesh.vertex_normal;
        let mut wrong = false;
        let normal = |corner: &u32| {
            let normal = value(&list.values, &list.indices, *corner).map_or(DVec3::ZERO, vector);
            let normal = unit(for_normals * normal);
            wrong |= normal.is_none();
            normal.unwrap_or(Vec3::Y)
        };
        surface.normals = corners.iter().map(normal).collect();
        // A triangle without a surface has no normal to compute: it is not seen.
        if wrong && !mesh.generated_normals {
            let what = "normals without a direction are turned up";
            self.findings.add(FindingKind::Damaged, here, what);
        }

        let Some(set) = tangents else { return };
        let (along_u, along_v) = (&set.vertex_tangent, &set.vertex_bitangent);
        let tangent = |(corner, normal): (&u32, &Vec3)| {
            let tangent = value(&along_u.values, &along_u.indices, *corner)?;
            let bitangent = value(&along_v.values, &along_v.indices, *corner)?;
            let tangent = unit(linear * vector(tangent))?;
            let bitangent = unit(linear * vector(bitangent))?;
            let side = normal.cross(tangent).dot(bitangent);
            Some(tangent.extend(if side < 0.0 { -1.0 } else { 1.0 }))
        };
        let all: Option<Vec<Vec4>> = corners.iter().zip(&surface.normals).map(tangent).collect();
        match all {
            Some(all) => surface.tangents = all,
            None => {
                let what = "tangents without a direction are ignored";
                self.findings.add(FindingKind::Damaged, here, what);
            }
        }
    }
}

/// Corners that are the same in everything become one vertex. Gives how many are left,
/// or nothing when there is no memory for it.
fn weld(surface: &mut Surface, corners: usize, most_memory: usize) -> Option<usize> {
    let mut indices = vec![0; corners];
    let mut streams = vec![
        VertexStream::new(&mut surface.positions),
        VertexStream::new(&mut surface.normals),
    ];
    if !surface.tangents.is_empty() {
        streams.push(VertexStream::new(&mut surface.tangents));
    }
    if !surface.colours.is_empty() {
        streams.push(VertexStream::new(&mut surface.colours));
    }
    let sets = surface.uv_sets.iter_mut();
    streams.extend(sets.map(|set| VertexStream::new(set)));
    let allocator = AllocatorOpts {
        memory_limit: most_memory,
        ..own_allocator()
    };
    let count = ufbx::generate_indices(&mut streams, &mut indices, allocator).ok()?;

    keep(&mut surface.positions, count);
    keep(&mut surface.normals, count);
    keep(&mut surface.tangents, count);
    keep(&mut surface.colours, count);
    for set in &mut surface.uv_sets {
        keep(set, count);
    }
    surface.triangles = indices.as_chunks().0.to_vec();
    Some(count)
}

fn keep<T>(values: &mut Vec<T>, count: usize) {
    values.truncate(count);
    values.shrink_to_fit();
}

/// A normal does not turn as a direction does when the sizes along the axes differ.
/// This is the inverse transposed, up to its length, and it exists for a flattened mesh too.
fn matrix_for_normals(m: &DMat3) -> DMat3 {
    let (x, y, z) = (m.x_axis, m.y_axis, m.z_axis);
    let side = if m.determinant() < 0.0 { -1.0 } else { 1.0 };
    DMat3::from_cols(y.cross(z) * side, z.cross(x) * side, x.cross(y) * side)
}

/// The light of a value in sRGB, which is what Blender writes in an FBX and reads in one unless it is
/// told otherwise.
fn light_of(value: f64) -> f64 {
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn unit(direction: DVec3) -> Option<Vec3> {
    let unit = direction.try_normalize()?.as_vec3();
    // Once more, for what the shorter numbers lost.
    unit.try_normalize()
}

fn vector(v: ufbx::Vec3) -> DVec3 {
    DVec3::new(v.x, v.y, v.z)
}
