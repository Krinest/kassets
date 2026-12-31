//! What a model is, whatever file it comes from. The renderer and the command line know only this.
//!
//! # Space
//!
//! Metres, right-handed, Y up, the front towards +Z: someone who looks at the front of a model has
//! its +X on their right. A reader converts to it, so that nothing after it asks where a model
//! comes from. The corners of a triangle turn counter-clockwise when its front is seen.
//!
//! # Pictures
//!
//! Texture coordinates start at the upper left corner of the picture, and V goes down. Colours are
//! linear in the materials; the pictures of [`Material::base_color_map`] and
//! [`Material::emissive_map`] are in sRGB, and all the others hold plain numbers. In a normal map,
//! green goes up (OpenGL).
//!
//! # What is missing
//!
//! Normals are always there: a reader computes them when the file has none. Tangents are there only
//! when the file has them. The core does not compute them: only a surface with a normal map needs
//! any, and the renderer derives them from the positions and the texture coordinates.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use glam::{Affine2, Mat4, Vec2, Vec3, Vec4};

use crate::Folder;
use crate::changes::Changes;
use crate::content::Number;
use crate::memory::Memory;
use crate::report::Problem;
use crate::solids::grouped;

mod hull;
mod volume;

pub use hull::{BYTES_A_POINT, MOST_CORNERS, NotConvex, convex, tolerance};
pub use volume::{MOST_OUTLINED, Volume, VolumeShape, Volumes};
pub(crate) use volume::{SHARP_DEGREES, edges};

/// Farther than this, in metres, a place is a mistake. The square of it is still a number.
pub(crate) const FARTHEST: f32 = 1e12;

/// Whether all of a place is near enough to be right.
fn is_near(world: &Mat4) -> bool {
    world.to_cols_array().iter().all(|v| v.abs() <= FARTHEST)
}

/// Objects inside each other. No tool goes near it.
pub(crate) const DEEPEST: u32 = 1_000;

pub(crate) fn too_deep() -> String {
    format!(
        "more than {} objects are inside each other",
        grouped(DEEPEST.into())
    )
}

/// A model as it was opened. Parts, meshes, materials and textures name each other by their index.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    /// The tree of the parts, each one after its parent.
    pub parts: Vec<Part>,
    pub meshes: Vec<Mesh>,
    pub materials: Vec<Material>,
    pub textures: Vec<Texture>,
    /// Whether the file holds an animation, which is not read. False when all its meshes are hidden:
    /// it is not a file that only moves.
    pub animated: bool,
    /// The zones that were put on it: see [`zones::put`](crate::zones::put()). None when nobody looked
    /// for them: one that is not there is then not one that finds nothing.
    pub zones: Option<Vec<ZonePart>>,
    /// What its script put on some of its parts: the variants that were placed. Those inside come before
    /// those that hold them. [`Places::of`](crate::changes::Places::of) puts them on, and what is changed
    /// on this model goes over them.
    pub dressed: Vec<Dressed>,
}

/// A part that a script gave under a variant, with all it holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Dressed {
    pub part: usize,
    /// The name the part had where the variant was made. It may go by another one here.
    pub name: String,
    /// Their paths go from that name. Those of their pictures go from the folder the model is read in.
    pub changes: Arc<Changes>,
    /// For the materials of a file that is placed, by their index here: the key that each one has in
    /// that file, which its variants name. Empty for a script, whose materials have the same key here.
    pub keys: Arc<[(usize, String)]>,
    /// Whether the part is the one that holds the roots of a file that has several: the paths of its
    /// variants begin under it.
    pub holder: bool,
}

/// A zone that was found on the shape of a part. It is a part of its own, after all those of the
/// file, with their mesh after all the others. The part it is on keeps all its triangles.
#[derive(Clone, Debug, PartialEq)]
pub struct ZonePart {
    /// Its place among the parts. Its mesh holds the triangles that have something of the zone, each
    /// with its own corners. It has none when the zone is hidden: what is under it is then as it was.
    pub part: usize,
    /// The part it is on.
    pub on: usize,
    /// One for each surface of its mesh.
    pub covers: Vec<Cover>,
}

/// What a zone has of a surface.
#[derive(Clone, Debug, PartialEq)]
pub struct Cover {
    /// Its place among those of the part the zone is on.
    pub surface: usize,
    /// The ranks of its triangles in that surface, in their order.
    pub triangles: Vec<u32>,
    /// How much of the zone there is at each of their corners, from 0 to 1.
    pub weights: Vec<[f32; 3]>,
}

/// An object of the model. One without a mesh only holds others together, or is a point to put
/// something at.
///
/// In the file of another tool, what holds nothing to show (a light, a camera, a bone, an empty) is
/// not a part. In one that Kassets wrote it is such a point.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// Empty when the file gives none. Not unique: see [`Model::part_path`].
    pub name: String,
    /// From 1, among the parts of the same name under the same parent. One that the file hides is
    /// not a part, and still counts: the others keep their paths when it is shown again.
    pub rank: usize,
    pub parent: Option<usize>,
    /// From the space of this part to the one of its parent. The pivot is the origin of the space
    /// of the part.
    pub local: Mat4,
    /// From the space of this part to the one of the model.
    pub world: Mat4,
    /// Several parts may share one mesh.
    pub mesh: Option<usize>,
    /// What a point carries, around its pivot and in its own space: a box along its own axes, or any
    /// other shape. What sizes the part sizes it too. It is never drawn, and has no meaning here.
    pub volume: Option<Volume>,
}

impl Part {
    /// The point the part turns around, in the space of the model.
    pub fn pivot(&self) -> Vec3 {
        self.world.w_axis.truncate()
    }

    /// The corners of its volume, in the space of the model: those of `x` from -1 to 1, then `y`, then
    /// `z`, as the bits of their index.
    /// None for another shape than a box.
    pub fn volume_corners(&self) -> Option<[Vec3; 8]> {
        let corners = self.volume.as_ref()?.corners()?;
        Some(corners.map(|corner| self.world.transform_point3(corner)))
    }

    /// The width, height and depth of its volume, in metres: those of the box around another shape,
    /// along the axes of the part.
    pub fn volume_size(&self) -> Option<Vec3> {
        let axes = [self.world.x_axis, self.world.y_axis, self.world.z_axis];
        let lengths = axes.map(|axis| axis.truncate().length());
        Some(self.volume.as_ref()?.size() * Vec3::from_array(lengths))
    }

    /// Whether the part is seen as in a mirror: the corners of its triangles then turn clockwise.
    pub fn is_mirrored(&self) -> bool {
        self.world.determinant() < 0.0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub name: String,
    /// One for each material. None when nothing of the mesh could be read.
    pub surfaces: Vec<Surface>,
}

/// The triangles of a mesh that have the same material. The lists of vertices have the same length.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    /// None for a neutral material.
    pub material: Option<usize>,
    pub positions: Vec<Vec3>,
    /// Of length 1.
    pub normals: Vec<Vec3>,
    /// Empty when the file has none. `w` is 1 or -1: the bitangent is `normal × tangent * w`.
    pub tangents: Vec<Vec4>,
    /// The sets of texture coordinates, none of them when the file has none.
    pub uv_sets: Vec<Vec<Vec2>>,
    /// Linear, and the opacity: from 0 to 1. They multiply those of the material. Empty when the file
    /// has none.
    pub colours: Vec<Vec4>,
    /// Every index is one of a vertex.
    pub triangles: Vec<[u32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    /// Empty when the file gives none. Not unique: see [`Model::material_key`].
    pub name: String,
    /// From 1, among the materials of the same name.
    pub rank: usize,
    /// Every value multiplies the picture of the same role.
    pub base_color: Vec3,
    pub base_color_map: Option<Map>,
    /// 1 when nothing is seen through.
    pub opacity: f32,
    pub opacity_map: Option<Map>,
    /// What is done with the opacity.
    pub transparency: Transparency,
    /// How much light goes through, as through glass: the colour tints it, reflections stay.
    pub transmission: f32,
    pub metallic: f32,
    pub metallic_map: Option<Map>,
    pub roughness: f32,
    pub roughness_map: Option<Map>,
    pub normal_map: Option<Map>,
    /// How strong the normal map is.
    pub normal_scale: f32,
    pub occlusion_map: Option<Map>,
    /// How strong the occlusion map is.
    pub occlusion_strength: f32,
    /// May be over 1.
    pub emissive: Vec3,
    pub emissive_map: Option<Map>,
    /// Whether the back of the triangles is seen too.
    pub double_sided: bool,
    /// A script lays it with `:sign` in place of an image: an engine gives its picture, and one picture
    /// keeps it apart. No file says it.
    pub is_apart: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Transparency {
    /// The opacity is ignored.
    Opaque,
    /// A point is there or not: it is when the opacity is at least this.
    Cutout(f32),
    /// The opacity mixes the surface with what is behind it.
    Blend,
}

impl Default for Material {
    /// The neutral material: light grey, neither smooth nor metallic.
    fn default() -> Self {
        Self {
            name: String::new(),
            rank: 1,
            base_color: Vec3::splat(0.6),
            base_color_map: None,
            opacity: 1.0,
            opacity_map: None,
            transparency: Transparency::Opaque,
            transmission: 0.0,
            metallic: 0.0,
            metallic_map: None,
            roughness: 0.7,
            roughness_map: None,
            normal_map: None,
            normal_scale: 1.0,
            occlusion_map: None,
            occlusion_strength: 1.0,
            emissive: Vec3::ZERO,
            emissive_map: None,
            double_sided: false,
            is_apart: false,
        }
    }
}

/// A picture in the role it has in a material.
#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    pub texture: usize,
    /// One picture may hold several roles, each in its channel.
    pub channel: Channel,
    /// The set of texture coordinates. A surface may not have it.
    pub uv_set: usize,
    /// From the coordinates of the surface to those of the picture.
    pub uv_transform: Affine2,
    /// What is seen past the edges of the picture, along U and along V.
    pub wrap: [Wrap; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// Red, green and blue together: a colour or a direction.
    Rgb,
    Red,
    Green,
    Blue,
    Alpha,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrap {
    Repeat,
    Mirror,
    /// The last pixel goes on.
    Clamp,
}

/// A picture. It is not decoded here: what it holds is not known to be a picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Texture {
    /// Empty when the file gives none.
    pub name: String,
    pub source: TextureSource,
    /// None for a picture held by the model, and for one that is missing.
    pub found: Option<Found>,
}

/// How the file of a texture was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// Where the model says it is.
    Path,
    /// By the name of the file the model names, elsewhere in the folder.
    Name,
    /// By the name of a material or of the model, and the role that follows it: the model names
    /// no picture for that material.
    Role,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextureSource {
    /// The real path of a file of the opened folder.
    File(PathBuf),
    /// The bytes of the picture file, held by the model, and shared with what is decoded from them.
    Embedded(Arc<Vec<u8>>),
    /// What the model names, as it is written, when there is no file to read there.
    Missing(String),
}

/// A box, its sides along the axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

impl Bounds {
    pub fn size(&self) -> Vec3 {
        self.max - self.min
    }

    fn around(points: impl Iterator<Item = Vec3>) -> Option<Self> {
        points.map(|p| Self { min: p, max: p }).reduce(Self::and)
    }

    /// The box around both.
    pub fn and(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }
}

impl Material {
    /// The one of a surface that has none, under the colours of its corners. glTF multiplies them by
    /// white: the grey of the neutral one would darken them.
    pub fn under_colours() -> Self {
        Self {
            base_color: Vec3::ONE,
            ..Self::default()
        }
    }

    /// See [`Model::material_key`].
    pub fn key(&self) -> String {
        key(&self.name, self.rank)
    }
}

impl Model {
    /// What identifies a part once the model has been exported again: the names from the root,
    /// `chair/frame/caster_1`.
    ///
    /// Among parts of the same name under the same parent, the second one is `name#2`; a part
    /// without a name is `#1`, `#2`… The order of those is the one of the file. In a name, `~`, `/`
    /// and `#` are written `~0`, `~1` and `~2`.
    pub fn part_path(&self, part: usize) -> String {
        let mut steps = Vec::new();
        let mut at = Some(part);
        while let Some(index) = at {
            let part = &self.parts[index];
            steps.push(self.part_step(part));
            at = part.parent;
        }
        steps.reverse();
        steps.join("/")
    }

    /// The same model for whoever opens the folder `to`, when the pictures of what is
    /// [put on it](Self::dressed) go from the folder `from`.
    pub fn dressed_for(&mut self, from: &Folder, to: &Folder) {
        let whole = |folder: &Folder| folder.root().to_str().map(str::to_owned);
        // What is not UTF-8 is in no text: the paths are then looked for from the opened folder.
        let (Some(from), Some(to)) = (whole(from), whole(to)) else {
            return;
        };
        if from == to {
            return;
        }
        let mut known: HashMap<*const Changes, Arc<Changes>> = HashMap::new();
        for dressed in &mut self.dressed {
            let old = dressed.changes.clone();
            let new = known.entry(Arc::as_ptr(&old));
            dressed.changes = new
                .or_insert_with(|| old.rebased(&from, &to).into())
                .clone();
        }
    }

    /// Whether one picture keeps this material beside its own: see [`Material::is_apart`].
    pub fn is_apart(&self, material: Option<usize>) -> bool {
        let material = material.and_then(|at| self.materials.get(at));
        material.is_some_and(|it| it.is_apart)
    }

    /// The coordinates in metres of a surface that a script made: its first set. The last one for a
    /// material that is kept apart, whose first one covers its picture on a sign.
    pub fn metres<'a>(&self, surface: &'a Surface) -> &'a [Vec2] {
        let metres = match self.is_apart(surface.material) {
            true => surface.uv_sets.last(),
            false => surface.uv_sets.first(),
        };
        metres.map_or(&[][..], Vec::as_slice)
    }

    /// The last step of the path of a part.
    pub(crate) fn part_step(&self, part: &Part) -> String {
        key(&part.name, part.rank)
    }

    /// The part a path names, if the model still has it.
    pub fn part_at(&self, path: &str) -> Option<usize> {
        let mut at = None;
        for step in path.split('/') {
            let is_it = |p: &Part| p.parent == at && key(&p.name, p.rank) == step;
            let found = self.parts.iter().position(is_it)?;
            at = Some(found);
        }
        at
    }

    /// What identifies a material once the model has been exported again, as in
    /// [`Self::part_path`].
    pub fn material_key(&self, material: usize) -> String {
        self.materials[material].key()
    }

    /// The material a key names, if the model still has it.
    pub fn material_at(&self, wanted: &str) -> Option<usize> {
        self.materials
            .iter()
            .position(|m| key(&m.name, m.rank) == wanted)
    }

    /// The triangles that are shown: those of a mesh count for each part that uses it.
    pub fn triangle_count(&self) -> usize {
        let of_mesh = |mesh: usize| self.meshes[mesh].triangle_count();
        self.parts.iter().filter_map(|p| p.mesh).map(of_mesh).sum()
    }

    /// The meshes that a file of the model holds, each once. One that no part shows, or that has no
    /// triangle, is never written.
    pub fn held_meshes(&self) -> impl Iterator<Item = &Mesh> {
        let mut seen = HashSet::new();
        let shown = self.parts.iter().filter_map(|part| part.mesh);
        let once = shown.filter(move |mesh| seen.insert(*mesh));
        let meshes = once.map(move |mesh| &self.meshes[mesh]);
        meshes.filter(|mesh| mesh.triangle_count() > 0)
    }

    /// The box around what a part shows, in the space of the model, without the parts under it.
    pub fn part_bounds(&self, part: usize) -> Option<Bounds> {
        let part = &self.parts[part];
        self.meshes[part.mesh?].bounds_at(&part.world)
    }

    /// The box around the whole model. None when it shows nothing.
    pub fn bounds(&self) -> Option<Bounds> {
        (0..self.parts.len())
            .filter_map(|part| self.part_bounds(part))
            .reduce(Bounds::and)
    }
}

impl Model {
    /// Puts parts at other places relative to the parts that hold them, as a moment of a movement
    /// gives them: see [`Noted::at`](crate::motions::Noted::at). What they hold follows them.
    pub fn put_places(&mut self, places: impl IntoIterator<Item = (usize, Mat4)>) {
        let mut is_moved = vec![false; self.parts.len()];
        for (part, local) in places {
            if let Some(it) = self.parts.get_mut(part) {
                it.local = local;
                is_moved[part] = true;
            }
        }
        let parents: Vec<Option<usize>> = self.parts.iter().map(|it| it.parent).collect();
        // A part comes after the one that holds it.
        for (part, parent) in parents.into_iter().enumerate() {
            is_moved[part] |= parent.is_some_and(|parent| is_moved[parent]);
            if is_moved[part] {
                let above = parent.map_or(Mat4::IDENTITY, |parent| self.parts[parent].world);
                let it = &mut self.parts[part];
                it.world = above * it.local;
            }
        }
    }

    /// Makes the whole model so many times as large, around the origin. False, and nothing is
    /// changed, when it would be larger than a file may say.
    pub(crate) fn scale(&mut self, factor: f64) -> bool {
        let scale = Mat4::from_scale(Vec3::splat(factor as f32));
        let worlds: Vec<Mat4> = self.parts.iter().map(|part| scale * part.world).collect();
        if !worlds.iter().all(is_near) {
            return false;
        }
        for (part, world) in self.parts.iter_mut().zip(worlds) {
            part.world = world;
            // The others follow the one that holds them.
            if part.parent.is_none() {
                part.local = scale * part.local;
            }
        }
        true
    }
}

impl Mesh {
    pub fn triangle_count(&self) -> usize {
        self.surfaces.iter().map(|s| s.triangles.len()).sum()
    }

    /// The box around what it shows, in its own space.
    pub fn bounds(&self) -> Option<Bounds> {
        Bounds::around(self.corners())
    }

    /// The same where a part puts it, in the space of the model.
    pub(crate) fn bounds_at(&self, world: &Mat4) -> Option<Bounds> {
        Bounds::around(self.corners().map(|p| world.transform_point3(p)))
    }

    /// By the triangles: a file may keep the vertices of several meshes in one list.
    fn corners(&self) -> impl Iterator<Item = Vec3> {
        self.surfaces.iter().flat_map(|surface| {
            let corners = surface.triangles.iter().flatten();
            corners.map(move |&index| surface.positions[index as usize])
        })
    }

    /// What tells it from any other mesh of its model, to the last bit: two that have the same number
    /// are the same. The materials count by their index.
    pub fn number(&self) -> String {
        // Whole, here and for the surfaces: a field that is added has to be counted to compile.
        let Self { name, surfaces } = self;
        let mut number = Number::default();
        add_count(&mut number, name.len());
        number.add(name.as_bytes());
        add_count(&mut number, surfaces.len());
        for surface in surfaces {
            let Surface {
                material,
                positions,
                normals,
                tangents,
                uv_sets,
                colours,
                triangles,
            } = surface;
            add_count(&mut number, material.map_or(0, |material| material + 1));
            add_floats(&mut number, positions, |it| it.to_array());
            add_floats(&mut number, normals, |it| it.to_array());
            add_floats(&mut number, tangents, |it| it.to_array());
            add_count(&mut number, uv_sets.len());
            for set in uv_sets {
                add_floats(&mut number, set, |it| it.to_array());
            }
            add_floats(&mut number, colours, |it| it.to_array());
            add_count(&mut number, triangles.len());
            for triangle in triangles {
                number.add(triangle.map(u32::to_le_bytes).as_flattened());
            }
        }
        number.digits()
    }
}

/// That of a list comes before it, so that the end of one is never taken for the start of the next.
fn add_count(number: &mut Number, count: usize) {
    number.add(&(count as u64).to_le_bytes());
}

/// By their bits: 0 and -0 are two.
fn add_floats<T, const N: usize>(number: &mut Number, all: &[T], of: impl Fn(&T) -> [f32; N]) {
    add_count(number, all.len());
    for one in all {
        number.add(of(one).map(f32::to_le_bytes).as_flattened());
    }
}

impl Surface {
    /// Gives each triangle its own corners and the normal of its plane, for a file without normals.
    /// Smoothing would be a guess, and a wrong one on every hard edge.
    pub(crate) fn compute_normals(&mut self) {
        let mut normals = Vec::with_capacity(self.triangles.len() * 3);
        for triangle in &self.triangles {
            let [a, b, c] = triangle.map(|index| self.positions[index as usize]);
            // A triangle without a surface is not seen: any direction will do.
            normals.extend([(b - a).cross(c - a).normalize_or(Vec3::Y); 3]);
        }
        self.positions = by_corner(&self.positions, &self.triangles);
        for set in &mut self.uv_sets {
            *set = by_corner(set, &self.triangles);
        }
        if !self.colours.is_empty() {
            self.colours = by_corner(&self.colours, &self.triangles);
        }
        self.normals = normals;
        self.tangents = Vec::new();
        for (first, triangle) in (0_u32..).step_by(3).zip(&mut self.triangles) {
            *triangle = [first, first + 1, first + 2];
        }
    }
}

impl Surface {
    /// Some of its triangles, with the vertices they use and no other.
    pub fn picked(&self, triangles: impl IntoIterator<Item = u32>) -> Self {
        let mut known = HashMap::new();
        let mut from: Vec<u32> = Vec::new();
        let triangles = triangles.into_iter().map(|triangle| {
            self.triangles[triangle as usize].map(|index| {
                *known.entry(index).or_insert_with(|| {
                    from.push(index);
                    from.len() as u32 - 1
                })
            })
        });
        let triangles = triangles.collect();
        self.of_vertices(&from, triangles)
    }

    /// Some of its triangles, each with corners of its own: their vertices are in the order of the
    /// corners.
    pub(crate) fn apart(&self, triangles: &[u32]) -> Self {
        let corners = triangles.iter().flat_map(|at| self.triangles[*at as usize]);
        let corners: Vec<u32> = corners.collect();
        let count = corners.len() as u32;
        let own = (0..count).step_by(3).map(|at| [at, at + 1, at + 2]);
        self.of_vertices(&corners, own.collect())
    }

    fn of_vertices(&self, from: &[u32], triangles: Vec<[u32; 3]>) -> Self {
        fn some<T: Copy>(values: &[T], from: &[u32]) -> Vec<T> {
            // The tangents may not be there.
            let there = from.iter().filter_map(|&at| values.get(at as usize));
            there.copied().collect()
        }
        Self {
            material: self.material,
            positions: some(&self.positions, from),
            normals: some(&self.normals, from),
            tangents: some(&self.tangents, from),
            colours: some(&self.colours, from),
            uv_sets: self.uv_sets.iter().map(|set| some(set, from)).collect(),
            triangles,
        }
    }
}

/// Makes the colours of the corners what [`Surface::colours`] says, and gives what was wrong.
pub(crate) fn mend_colours(colours: &mut [Vec4]) -> [Option<&'static str>; 2] {
    let (mut is_lost, mut is_out) = (false, false);
    for colour in colours {
        if !colour.is_finite() {
            *colour = Vec4::ONE;
            is_lost = true;
        }
        let given = *colour;
        *colour = given.clamp(Vec4::ZERO, Vec4::ONE);
        is_out |= *colour != given;
    }
    [
        is_lost
            .then_some("colours of corners that are missing or not numbers are replaced by white"),
        is_out.then_some("colours of corners under 0 or above 1 are brought back to them"),
    ]
}

fn by_corner<T: Copy>(values: &[T], triangles: &[[u32; 3]]) -> Vec<T> {
    let corners = triangles.iter().flatten();
    corners.map(|&index| values[index as usize]).collect()
}

/// What a part, or a material, is in a path: its name, with its rank when it is not the first of it.
pub fn key(name: &str, rank: usize) -> String {
    let mut key = name
        .replace('~', "~0")
        .replace('/', "~1")
        .replace('#', "~2");
    if rank > 1 || name.is_empty() {
        key.push_str(&format!("#{rank}"));
    }
    key
}

/// Counts the things of the same name under the same parent.
#[derive(Default)]
pub struct Ranks(HashMap<(Option<usize>, String), usize>);

impl Ranks {
    /// The [`Part::rank`] of the next one of that name under that parent.
    pub fn next(&mut self, parent: Option<usize>, name: &str) -> usize {
        let rank = self.0.entry((parent, name.to_owned())).or_default();
        *rank += 1;
        *rank
    }
}

/// The part that each object became, if it is one.
pub(crate) type PartOf = Vec<Option<usize>>;

/// An object as a reader finds it, before the ones that show nothing are left out.
pub(crate) struct RawPart {
    pub name: String,
    /// The index of one that comes before.
    pub parent: Option<usize>,
    pub local: Mat4,
    /// For a hidden one it is never looked up: that there is one is enough.
    pub mesh: Option<usize>,
    /// It is left out. What is under it has to be hidden too.
    pub hidden: bool,
    pub volume: Option<Vec3>,
}

/// The size of a volume that a file gives, once in the space of its part. None for one that is not
/// above 0 and near enough on each axis.
pub(crate) fn volume_of(size: [f64; 3]) -> Option<Vec3> {
    let size = Vec3::from_array(size.map(|side| side as f32));
    let is_right = size.cmpgt(Vec3::ZERO).all() && size.cmple(Vec3::splat(FARTHEST)).all();
    is_right.then_some(size)
}

/// Said of a volume that [`volume_of`] refuses.
pub(crate) const WRONG_VOLUME: &str =
    "a volume that is not three numbers above 0, none of them too large, is left out";

/// The tree of the parts, with the part that each object became, or the index of the first one whose
/// place is not a number. `with_points` keeps those that show nothing, unless they are hidden.
pub(crate) fn tree(raw: Vec<RawPart>, with_points: bool) -> Result<(Vec<Part>, PartOf), usize> {
    // Those that would be parts if nothing was hidden: they have a rank.
    let mut counts: Vec<bool> = raw
        .iter()
        .map(|part| with_points || part.mesh.is_some())
        .collect();
    let mut shows: Vec<bool> = raw
        .iter()
        .zip(&counts)
        .map(|(part, &counts)| counts && !part.hidden)
        .collect();
    for (index, part) in raw.iter().enumerate().rev() {
        if let Some(parent) = part.parent {
            counts[parent] |= counts[index];
            shows[parent] |= shows[index];
        }
    }
    let mut parts: Vec<Part> = Vec::new();
    let mut ranks = Ranks::default();
    let mut new_index: Vec<Option<usize>> = vec![None; raw.len()];
    for (index, part) in raw.into_iter().enumerate() {
        let parent = part.parent.and_then(|parent| new_index[parent]);
        // Under one that is left out, nothing is shown: no rank is asked for.
        if !counts[index] || parent.is_none() && part.parent.is_some() {
            continue;
        }
        let rank = ranks.next(parent, &part.name);
        if !shows[index] {
            continue;
        }
        let world = match parent {
            Some(parent) => parts[parent].world * part.local,
            None => part.local,
        };
        if !is_near(&world) {
            return Err(index);
        }
        new_index[index] = Some(parts.len());
        parts.push(Part {
            rank,
            name: part.name,
            parent,
            local: part.local,
            world,
            mesh: part.mesh,
            volume: part.volume.map(Volume::Box),
        });
    }
    Ok((parts, new_index))
}

/// Makes the mesh of each object that a file marks as a volume that volume, once [`tree`] gave their
/// parts: `marked` holds those objects. It was read and bounded as any other. A mesh that no part shows
/// any more goes, so that nothing that goes over the meshes meets it; one that a drawn part shows too
/// is copied, and the copy is taken from `memory`.
pub(crate) fn take_volumes(
    parts: &mut [Part],
    meshes: &mut Vec<Mesh>,
    part_of: &PartOf,
    marked: &[usize],
    memory: &mut Memory,
) -> Result<(), Problem> {
    let mut is_volume = vec![false; parts.len()];
    let marked = marked
        .iter()
        .filter_map(|&object| part_of.get(object).copied().flatten());
    let marked: Vec<usize> = marked.filter(|&part| parts[part].mesh.is_some()).collect();
    if marked.is_empty() {
        return Ok(());
    }
    marked.iter().for_each(|&part| is_volume[part] = true);
    let mut is_shown = vec![false; meshes.len()];
    let drawn = parts
        .iter()
        .zip(&is_volume)
        .filter(|(_, is_volume)| !**is_volume);
    for mesh in drawn.filter_map(|(part, _)| part.mesh) {
        is_shown[mesh] = true;
    }
    let mut shapes: HashMap<usize, Arc<VolumeShape>> = HashMap::new();
    let mut outlined = 0;
    for part in marked {
        let Some(mesh) = parts[part].mesh.take() else {
            continue;
        };
        let shape = match shapes.get(&mesh) {
            Some(shape) => Arc::clone(shape),
            None => {
                let taken = if is_shown[mesh] {
                    let bytes = meshes[mesh].surfaces.iter().map(|it| {
                        (it.positions.len() + it.normals.len() + it.triangles.len()) * 12
                    });
                    memory.take(&parts[part].name, bytes.sum(), 1)?;
                    corners_of(&meshes[mesh])
                } else {
                    std::mem::take(&mut meshes[mesh])
                };
                let shape = Arc::new(VolumeShape::new(taken, &mut outlined));
                shapes.insert(mesh, Arc::clone(&shape));
                shape
            }
        };
        parts[part].volume = Some(Volume::Shape(shape));
    }
    let mut now = vec![None; meshes.len()];
    let mut kept = Vec::with_capacity(meshes.len());
    for (at, mesh) in std::mem::take(meshes).into_iter().enumerate() {
        if is_shown[at] {
            now[at] = Some(kept.len());
            kept.push(mesh);
        }
    }
    *meshes = kept;
    for part in parts.iter_mut() {
        part.mesh = part.mesh.and_then(|mesh| now[mesh]);
    }
    Ok(())
}

/// A copy of what a volume keeps of a mesh: its corners and its light.
fn corners_of(mesh: &Mesh) -> Mesh {
    let surfaces = mesh.surfaces.iter().map(|surface| Surface {
        positions: surface.positions.clone(),
        normals: surface.normals.clone(),
        triangles: surface.triangles.clone(),
        ..Surface::default()
    });
    Mesh {
        name: mesh.name.clone(),
        surfaces: surfaces.collect(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_bit_of_a_mesh_is_in_its_number() {
        let mesh = Mesh {
            name: "box".into(),
            surfaces: vec![Surface {
                positions: vec![Vec3::ZERO; 3],
                normals: vec![Vec3::Y; 3],
                uv_sets: vec![vec![Vec2::ZERO; 3]],
                triangles: vec![[0, 1, 2]],
                ..Surface::default()
            }],
        };
        let changes: [fn(&mut Mesh); 13] = [
            |it| it.name.push('2'),
            |it| it.surfaces.push(Surface::default()),
            |it| it.surfaces[0].material = Some(0),
            |it| it.surfaces[0].material = Some(1),
            |it| it.surfaces[0].positions[1].x = -0.0,
            |it| it.surfaces[0].positions[1].y = f32::from_bits(1),
            |it| it.surfaces[0].normals[2] = Vec3::X,
            |it| it.surfaces[0].tangents = vec![Vec4::ONE; 3],
            |it| it.surfaces[0].colours = vec![Vec4::ONE; 3],
            |it| it.surfaces[0].uv_sets[0][0].y = 1.0,
            // The same numbers, cut elsewhere.
            |it| it.surfaces[0].uv_sets = vec![vec![Vec2::ZERO; 2], vec![Vec2::ZERO]],
            |it| it.surfaces[0].uv_sets.push(Vec::new()),
            |it| it.surfaces[0].triangles[0] = [0, 2, 1],
        ];
        let mut known = HashSet::from([mesh.number()]);
        assert!(!known.insert(mesh.clone().number()));
        for (at, change) in changes.into_iter().enumerate() {
            let mut other = mesh.clone();
            change(&mut other);
            assert!(known.insert(other.number()), "the change {at}");
        }
    }
}
