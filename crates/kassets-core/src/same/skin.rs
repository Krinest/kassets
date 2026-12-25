//! What an object shows, in the space of the model: a few numbers that no turn changes, then all
//! its triangles.

use glam::{DMat3, DMat4, DVec3, Vec3};

use super::{ALIKE, Shape, hash_of};

/// What sorts the objects before they are compared. How the flat parts are cut in triangles does
/// not change it.
pub struct Measure {
    area: f64,
    /// Of the surface, not of the corners: a file may write some of them several times.
    pub centre: DVec3,
    /// How far the surface is from the centre, in the mean of the squares.
    pub spread: f64,
}

impl Measure {
    /// None when nothing has an area.
    pub fn of<'a, S: Shape + 'a>(
        meshes: impl Iterator<Item = (&'a [(Option<usize>, &'a S)], DMat4)>,
    ) -> Option<Self> {
        // Near the object: far from the origin, the squares would lose what is looked for.
        let mut near = None;
        let (mut area, mut sum, mut squares) = (0.0, DVec3::ZERO, 0.0);
        for (mesh, world) in meshes {
            for &(_, shape) in mesh {
                for triangle in shape.triangles() {
                    let corners = triangle.map(|vertex| place(shape, vertex, &world));
                    let near = *near.get_or_insert(corners[0]);
                    let [a, b, c] = corners.map(|corner| corner - near);
                    let own = (b - a).cross(c - a).length() / 2.0;
                    let all = a + b + c;
                    area += own;
                    sum += all * (own / 3.0);
                    let corners = a.length_squared() + b.length_squared() + c.length_squared();
                    squares += own / 12.0 * (corners + all.length_squared());
                }
            }
        }
        let centre = sum / area;
        let spread = (squares / area - centre.length_squared()).sqrt();
        // Not a number without an area.
        (spread > 0.0 && spread.is_finite() && centre.is_finite()).then(|| Self {
            area,
            centre: centre + near.unwrap_or_default(),
            spread,
        })
    }

    pub fn is_like(&self, other: &Self) -> bool {
        // An area goes with the square of the lengths.
        (self.area - other.area).abs() <= self.area.max(other.area) * ALIKE * 2.0
    }
}

pub struct Skin {
    pub vertices: Vec<Vertex>,
    /// Counter-clockwise when their front is seen, whatever the place of the part.
    pub triangles: Vec<[u32; 3]>,
    /// How far it goes from its centre.
    pub reach: f64,
}

#[derive(Clone, Copy)]
pub struct Vertex {
    /// From the centre.
    pub at: Vec3,
    /// Of length 1, or nothing for a vertex without a direction.
    pub normal: Vec3,
    /// The same for two vertices that have the same material and the same colour in the same piece of
    /// the object.
    pub label: u64,
}

impl Skin {
    /// Each mesh with its place, and what tells its piece of the object from the others.
    pub fn new<'a, S: Shape + 'a>(
        meshes: impl Iterator<Item = (&'a [(Option<usize>, &'a S)], DMat4, u64)>,
        centre: DVec3,
    ) -> Option<Self> {
        let mut vertices = Vec::new();
        let mut triangles = Vec::new();
        for (mesh, world, piece) in meshes {
            let linear = DMat3::from_mat4(world);
            let mirrored = linear.determinant() < 0.0;
            let for_normals = for_normals(&linear, mirrored);
            for &(material, shape) in mesh {
                let label = hash_of(&(piece, material));
                // By the triangles: a file may keep the vertices of several meshes in one list.
                let mut used: Vec<u32> = shape.triangles().iter().flatten().copied().collect();
                used.sort_unstable();
                used.dedup();
                let first = vertices.len();
                vertices.extend(used.iter().map(|&vertex| Vertex {
                    at: (place(shape, vertex, &world) - centre).as_vec3(),
                    normal: normal(shape, vertex, &for_normals),
                    label: match shape.colour(vertex) {
                        [255, 255, 255, 255] => label,
                        colour => hash_of(&(label, colour)),
                    },
                }));
                triangles.extend(shape.triangles().iter().map(|&triangle| {
                    // Every vertex of a triangle was put there.
                    let own = |vertex: u32| used.partition_point(|&other| other < vertex);
                    let [a, b, c] = triangle.map(|vertex| (first + own(vertex)) as u32);
                    if mirrored { [a, c, b] } else { [a, b, c] }
                }));
            }
        }
        let lengths = vertices.iter().map(|vertex: &Vertex| vertex.at.length());
        let reach = f64::from(lengths.fold(0.0, f32::max));
        (reach > 0.0 && reach.is_finite()).then_some(Self {
            vertices,
            triangles,
            reach,
        })
    }
}

fn place(shape: &impl Shape, vertex: u32, world: &DMat4) -> DVec3 {
    world.transform_point3(shape.place(vertex).as_dvec3())
}

fn normal(shape: &impl Shape, vertex: u32, for_normals: &DMat3) -> Vec3 {
    let normal = *for_normals * shape.normal(vertex).as_dvec3();
    normal.normalize_or_zero().as_vec3()
}

/// The inverse transposed, up to its length. It exists for a flattened place too.
fn for_normals(m: &DMat3, mirrored: bool) -> DMat3 {
    let (x, y, z) = (m.x_axis, m.y_axis, m.z_axis);
    let side = if mirrored { -1.0 } else { 1.0 };
    DMat3::from_cols(y.cross(z) * side, z.cross(x) * side, x.cross(y) * side)
}
