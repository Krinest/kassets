//! What a point carries and nothing draws: a box, or any other shape.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use glam::Vec3;

use super::{Bounds, Mesh, Model, Surface};
use crate::report::quoted;

/// A shape of fewer triangles has all its edges drawn: a few flat faces say little by their sharp
/// edges alone.
const FEW_TRIANGLES: usize = 64;
/// Two faces that meet at more than this angle make an edge that is drawn: the one under which the
/// faces of a script are smooth.
pub(crate) const SHARP_DEGREES: f32 = 40.0;
/// The edges of one outline. Those that bend most are kept: a shape of ten thousand triangles does not
/// make the window slow.
const MOST_EDGES: usize = 2_000;
/// The triangles of the shapes of one model whose edges are sought, at most: seeking them takes some
/// 300 bytes a triangle for a moment. Past them, a shape is outlined by the box around it.
pub const MOST_OUTLINED: usize = 1_000_000;

/// What a point carries, in its own space, around its pivot: see
/// [`Part::volume`](super::Part::volume).
#[derive(Clone, Debug, PartialEq)]
pub enum Volume {
    /// The width, height and depth of a box along the axes of the part.
    Box(Vec3),
    /// Any other shape.
    Shape(Arc<VolumeShape>),
}

/// A shape that a volume is. Its mesh is among no [`Model::meshes`](super::Model::meshes): what goes
/// over them, to draw, count or judge the model, never meets it.
#[derive(Clone, Debug, PartialEq)]
pub struct VolumeShape {
    /// Its surfaces have no material, no texture coordinates, no tangents and no colours.
    pub mesh: Mesh,
    /// The edges that the window draws, in the space of the part: those that are not smooth, and the
    /// open ones, or all of them for a shape of a few triangles. At most [`MOST_EDGES`]. The twelve
    /// of the box around it past [`MOST_OUTLINED`].
    pub outline: Vec<[Vec3; 2]>,
    /// The box around it, along the axes of the part.
    pub bounds: Bounds,
}

/// How a file holds the volumes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Volumes {
    /// A box as a point with its sides, which only a reader of Kassets knows. Another shape is a point
    /// with its name alone, and that is said.
    #[default]
    Points,
    /// Each one as a plain mesh, with a mark that a reader of Kassets knows it by.
    Meshes,
}

impl VolumeShape {
    /// Of a mesh as a script or a file gives it: only its corners and its light are kept.
    /// `outlined` counts the triangles of the shapes of one model that were outlined so far: past
    /// [`MOST_OUTLINED`], the outline is that of the box around the shape.
    pub fn new(mut mesh: Mesh, outlined: &mut usize) -> Self {
        for surface in &mut mesh.surfaces {
            surface.material = None;
            surface.tangents = Vec::new();
            surface.uv_sets = Vec::new();
            surface.colours = Vec::new();
        }
        let bounds = mesh.bounds().unwrap_or(Bounds {
            min: Vec3::ZERO,
            max: Vec3::ZERO,
        });
        let all = outlined.saturating_add(mesh.triangle_count());
        let outline = if all <= MOST_OUTLINED {
            *outlined = all;
            outline(&mesh)
        } else {
            box_edges(corners(bounds.min, bounds.max))
        };
        Self {
            outline,
            bounds,
            mesh,
        }
    }
}

impl Volume {
    /// Its width, height and depth in the space of its part: those of the box around a shape.
    pub fn size(&self) -> Vec3 {
        match self {
            Self::Box(size) => *size,
            Self::Shape(shape) => shape.bounds.size(),
        }
    }

    /// Those of a shape. None for a box.
    pub fn triangles(&self) -> Option<usize> {
        match self {
            Self::Box(_) => None,
            Self::Shape(shape) => Some(shape.mesh.triangle_count()),
        }
    }

    /// The places that the triangles of a shape meet at, each once, as an engine counts its corners.
    /// None for a box.
    pub fn corner_count(&self) -> Option<usize> {
        let Self::Shape(shape) = self else {
            return None;
        };
        let places = shape.mesh.surfaces.iter().flat_map(|it| &it.positions);
        // -0 and 0 are one place.
        let bits = |it: &Vec3| (*it + Vec3::ZERO).to_array().map(f32::to_bits);
        let places: BTreeSet<[u32; 3]> = places.map(bits).collect();
        Some(places.len())
    }

    /// The corners of a box: those of `x` from -1 to 1, then `y`, then `z`, as the bits of their index.
    pub fn corners(&self) -> Option<[Vec3; 8]> {
        let Self::Box(size) = self else {
            return None;
        };
        let half = *size / 2.0;
        Some(corners(-half, half))
    }

    /// The edges that are drawn of it, in the space of its part.
    pub fn outline(&self) -> Cow<'_, [[Vec3; 2]]> {
        match self {
            Self::Shape(shape) => Cow::Borrowed(&shape.outline),
            Self::Box(_) => Cow::Owned(box_edges(self.corners().unwrap_or_default())),
        }
    }

    /// The twelve edges of the box around it, in the space of its part: for who cannot draw them all.
    pub fn box_outline(&self) -> Cow<'_, [[Vec3; 2]]> {
        match self {
            Self::Shape(shape) => {
                Cow::Owned(box_edges(corners(shape.bounds.min, shape.bounds.max)))
            }
            Self::Box(_) => self.outline(),
        }
    }

    /// The plain mesh that a file holds of it, under the name of its part. A box has the twelve
    /// triangles of its six faces, which look out.
    pub fn mesh(&self, name: &str) -> Cow<'_, Mesh> {
        match self {
            Self::Shape(shape) => Cow::Borrowed(&shape.mesh),
            Self::Box(size) => Cow::Owned(box_mesh(*size, name)),
        }
    }
}

impl Model {
    /// The shapes of its volumes, each once however many parts carry it.
    pub fn volume_shapes(&self) -> Vec<&VolumeShape> {
        let mut known = HashSet::new();
        let shapes = self.parts.iter().filter_map(|part| match &part.volume {
            Some(Volume::Shape(shape)) => Some(&**shape),
            _ => None,
        });
        shapes
            .filter(|shape| known.insert(*shape as *const VolumeShape))
            .collect()
    }

    /// The second of two volumes that have one name under one part, and what is said of them: as
    /// meshes in a file, nothing else tells them apart.
    pub fn same_volumes(&self) -> Option<(usize, String)> {
        let mut known: HashSet<(Option<usize>, &str)> = HashSet::new();
        for (at, part) in self.parts.iter().enumerate() {
            if part.volume.is_none() || known.insert((part.parent, part.name.as_str())) {
                continue;
            }
            let under = match part.parent {
                Some(parent) => format!("under {}", quoted(&self.part_path(parent))),
                None => "at the root".to_owned(),
            };
            let name = quoted(&part.name);
            let what = format!(
                "two volumes are named {name} {under}: as meshes, only their names tell them apart"
            );
            return Some((at, what));
        }
        None
    }
}

/// Those of `x` from `min` to `max`, then `y`, then `z`, as the bits of their index.
fn corners(min: Vec3, max: Vec3) -> [Vec3; 8] {
    std::array::from_fn(|at| {
        let side = |bit: usize, min: f32, max: f32| if (at >> bit) & 1 == 0 { min } else { max };
        Vec3::new(
            side(0, min.x, max.x),
            side(1, min.y, max.y),
            side(2, min.z, max.z),
        )
    })
}

fn box_edges(corners: [Vec3; 8]) -> Vec<[Vec3; 2]> {
    let mut edges = Vec::with_capacity(12);
    // Each corner to those that are one side away from it, once.
    for from in 0..corners.len() {
        for side in [1, 2, 4].into_iter().filter(|side| from & side == 0) {
            edges.push([corners[from], corners[from | side]]);
        }
    }
    edges
}

fn box_mesh(size: Vec3, name: &str) -> Mesh {
    let half = size / 2.0;
    let axes = [Vec3::X, Vec3::Y, Vec3::Z];
    let mut surface = Surface::default();
    for axis in 0..3 {
        for sign in [-1.0, 1.0] {
            let normal = axes[axis] * sign;
            // So that `across × up` is the normal: the corners then turn counter-clockwise outside.
            let (across, up) = (axes[(axis + 1) % 3] * sign, axes[(axis + 2) % 3]);
            let first = surface.positions.len() as u32;
            for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                surface
                    .positions
                    .push(half * (normal + across * a + up * b));
                surface.normals.push(normal);
            }
            surface.triangles.push([first, first + 1, first + 2]);
            surface.triangles.push([first, first + 2, first + 3]);
        }
    }
    Mesh {
        name: name.to_owned(),
        surfaces: vec![surface],
    }
}

/// An edge between corners at the same place, whatever their vertices.
struct Edge {
    ends: [Vec3; 2],
    /// The normal of the first face it is on.
    normal: Vec3,
    /// The cosine of the largest angle between that face and another one.
    bend: f32,
    faces: u32,
    /// The group of the first face it is on, and whether it is between two of them.
    group: u32,
    is_between: bool,
}

fn outline(mesh: &Mesh) -> Vec<[Vec3; 2]> {
    let is_few = mesh.triangle_count() <= FEW_TRIANGLES;
    let triangles = mesh.surfaces.iter().flat_map(|surface| {
        let corners = move |triangle: &[u32; 3]| {
            let corners = triangle.map(|index| surface.positions.get(index as usize).copied());
            let [Some(a), Some(b), Some(c)] = corners else {
                return None;
            };
            Some(([a, b, c], 0))
        };
        surface.triangles.iter().filter_map(corners)
    });
    edges(triangles, (!is_few).then_some(SHARP_DEGREES))
}

/// The edges of triangles that are each in a group: those that bend by more than so many degrees, the open
/// ones, and those between two groups. All of them without a number of degrees.
pub(crate) fn edges(
    triangles: impl Iterator<Item = ([Vec3; 3], u32)>,
    degrees: Option<f32>,
) -> Vec<[Vec3; 2]> {
    // Sorted, so that the same mesh has the same outline.
    let mut edges: BTreeMap<([u32; 3], [u32; 3]), Edge> = BTreeMap::new();
    let bits = |point: Vec3| point.to_array().map(f32::to_bits);
    for ([a, b, c], group) in triangles {
        let normal = (b - a).cross(c - a).normalize_or_zero();
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let (one, other) = (bits(from), bits(to));
            if one == other {
                continue;
            }
            let key = if one < other {
                (one, other)
            } else {
                (other, one)
            };
            let edge = edges.entry(key).or_insert(Edge {
                ends: [from, to],
                normal,
                bend: 1.0,
                faces: 0,
                group,
                is_between: false,
            });
            edge.faces += 1;
            edge.is_between |= edge.group != group;
            if edge.faces > 1 {
                edge.bend = edge.bend.min(edge.normal.dot(normal));
            }
        }
    }
    let sharp = degrees.map(|degrees| degrees.to_radians().cos());
    let mut kept: Vec<(f32, [Vec3; 2])> = edges
        .into_values()
        .filter_map(|edge| {
            // An open edge is the sharpest of all, with one between two groups.
            let is_sure = edge.faces == 1 || edge.is_between;
            let bend = if is_sure { -1.0 } else { edge.bend };
            sharp
                .is_none_or(|sharp| bend < sharp)
                .then_some((bend, edge.ends))
        })
        .collect();
    // Stable: those that bend as much keep their order.
    kept.sort_by(|one, other| one.0.total_cmp(&other.0));
    kept.truncate(MOST_EDGES);
    kept.into_iter().map(|(_, ends)| ends).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_looks_out_and_is_outlined_by_its_twelve_edges() {
        let volume = Volume::Box(Vec3::new(0.4, 0.3, 0.2));
        let mesh = volume.mesh("col_box");
        assert_eq!((mesh.name.as_str(), mesh.triangle_count()), ("col_box", 12));
        let surface = &mesh.surfaces[0];
        for triangle in &surface.triangles {
            let [a, b, c] = triangle.map(|index| surface.positions[index as usize]);
            let middle = (a + b + c) / 3.0;
            // Outward: the turn of its corners points away from the middle of the box.
            assert!((b - a).cross(c - a).dot(middle) > 0.0, "{triangle:?}");
        }
        let shape = VolumeShape::new(mesh.into_owned(), &mut 0);
        assert_eq!(shape.bounds.size(), volume.size());
        // Few triangles: all their edges, diagonals of the faces included.
        assert_eq!(shape.outline.len(), 18);
        assert_eq!(volume.outline().len(), 12);
    }

    /// A sheet of so many squares, flat or folded at each of them.
    fn sheet(squares: u32, folded: bool) -> Mesh {
        let mut surface = Surface::default();
        let row = squares + 1;
        for z in 0..row {
            for x in 0..row {
                let y = if folded { ((x + z) % 2) as f32 } else { 0.0 };
                surface.positions.push(Vec3::new(x as f32, y, z as f32));
                surface.normals.push(Vec3::Y);
            }
        }
        for z in 0..squares {
            for x in 0..squares {
                let at = z * row + x;
                surface.triangles.push([at, at + row, at + 1]);
                surface.triangles.push([at + 1, at + row, at + row + 1]);
            }
        }
        Mesh {
            name: String::new(),
            surfaces: vec![surface],
        }
    }

    #[test]
    fn a_large_shape_is_outlined_by_its_sharp_and_open_edges_and_never_too_many() {
        // Flat: its rim alone.
        let flat = VolumeShape::new(sheet(100, false), &mut 0);
        assert_eq!(flat.outline.len(), 400);
        // Folded everywhere: the sharpest ones, as many as may be drawn, the open ones first.
        let folded = VolumeShape::new(sheet(100, true), &mut 0);
        assert_eq!(folded.outline.len(), MOST_EDGES);
        assert_eq!(folded, VolumeShape::new(sheet(100, true), &mut 0));
    }

    #[test]
    fn past_the_triangles_that_a_model_outlines_a_shape_is_outlined_by_its_box() {
        // As though other shapes of the model had been outlined: room for 300 triangles more.
        let mut outlined = MOST_OUTLINED - 300;
        let first = VolumeShape::new(sheet(10, true), &mut outlined);
        assert_eq!(outlined, MOST_OUTLINED - 100);
        assert!(first.outline.len() > 12, "{}", first.outline.len());
        // 200 triangles would be too many: its box alone, and nothing more is counted.
        let second = VolumeShape::new(sheet(10, true), &mut outlined);
        assert_eq!((second.outline.len(), outlined), (12, MOST_OUTLINED - 100));
        assert_eq!(second.bounds.size(), Vec3::new(10.0, 1.0, 10.0));
        assert_eq!(
            Volume::Shape(Arc::new(second.clone())).box_outline(),
            second.outline
        );
        let ends = second.outline.iter().flatten();
        assert!(ends.clone().any(|it| *it == Vec3::ZERO));
        assert!(ends.clone().any(|it| *it == Vec3::new(10.0, 1.0, 10.0)));
        // A smaller one still is, after it.
        let small = VolumeShape::new(Volume::Box(Vec3::ONE).mesh("").into_owned(), &mut outlined);
        assert_eq!((small.outline.len(), outlined), (18, MOST_OUTLINED - 88));
    }

    #[test]
    fn the_size_of_a_shape_is_kept_when_it_is_made() {
        let mut shape = VolumeShape::new(sheet(3, true), &mut 0);
        // Its mesh is not gone over again: many parts may carry it, and it may be large.
        shape.mesh.surfaces.clear();
        let volume = Volume::Shape(Arc::new(shape));
        assert_eq!(volume.size(), Vec3::new(3.0, 1.0, 3.0));
    }
}
