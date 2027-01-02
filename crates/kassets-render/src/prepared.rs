//! A model made ready for the graphics card, without one: this part is slow and belongs to a thread
//! that draws nothing.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use kassets_core::coordinates::Coordinates;
use kassets_core::folder::FolderError;
use kassets_core::glam::{Mat2, Mat3, Mat4, Vec2, Vec3, Vec4};
use kassets_core::model::{
    Bounds, Channel, Map, Material, Part, Surface, Texture, TextureSource, Transparency, Wrap,
};
use kassets_core::same::{self, Object, Same};
use kassets_core::solids::{Refusal, grouped};
use kassets_core::{Finding, FindingKind, Folder, Limits, Model, tangents, zones};
use kassets_script::Inside;

use crate::PieceKey;
use crate::broken::{self, Apart, InPieces, Way};
use crate::decoded::{Decoded, Source};
use crate::packed::{InFile, Packed};
use crate::pixels::{self, Header, Kind, Pixels};

/// Position, normal, tangent and its side, two sets of texture coordinates.
pub(crate) const VERTEX_FLOATS: usize = 14;
/// The three rows of the place of a part, the rows of the matrix of its normals, and in the last
/// number of the first of those -1 for a mirrored part. The last number of the two others is for each
/// piece: [`LENGTH`] and [`FIRST_FACE`].
pub(crate) const PLACE_FLOATS: usize = 24;
/// How long one of the coordinates of a piece is, as [`told`] says it.
pub(crate) const LENGTH: usize = 19;
/// The rank of its first triangle among those of the model.
pub(crate) const FIRST_FACE: usize = 23;
/// The roles a picture has in a material, in the order of the shader.
pub(crate) const ROLES: usize = 7;
/// The sets of texture coordinates a vertex keeps.
const UV_SETS: usize = 2;

/// The pictures every model has, before its own.
pub(crate) const WHITE: usize = 0;
pub(crate) const FLAT_NORMAL: usize = 1;
const CHECKER: usize = 2;
/// How many they are.
pub(crate) const USUAL: usize = 3;

/// A model ready to be sent to a graphics card, with [`Renderer::upload`](crate::Renderer::upload).
/// It can be sent again when the device was lost.
///
/// An [`Uploader`](crate::Uploader) that has sent it lets go of its pixels: they are then decoded
/// again from what their files held, which stays, if it has to be sent once more.
pub struct Prepared {
    /// Not the same for two of them, even of the same file.
    pub id: u64,
    /// Lent to the scenes, whose edges are only looked for once a layer needs them: see `near.rs`. Each
    /// is shared with the models made after it whose mesh did not change, on the card too.
    pub(crate) shapes: Arc<Vec<Arc<Shape>>>,
    /// Of each part.
    pub(crate) places: Arc<Vec<[f32; PLACE_FLOATS]>>,
    /// Who holds each part: what a movement needs, with [`Self::places`].
    pub(crate) tree: Arc<Tree>,
    pub(crate) pieces: Vec<Piece>,
    pub(crate) materials: Vec<Look>,
    /// Shared with the models made from the same files, and on the card too.
    pub(crate) pictures: Vec<Arc<Packed>>,
    /// Where the pieces go, for a model in its pieces: see [`Self::with_pieces`].
    pub(crate) apart: Option<Apart>,
    /// The box around the model. None when it shows nothing.
    pub bounds: Option<Bounds>,
    /// What could not be shown as the model says.
    pub findings: Vec<Finding>,
    same: OnceLock<Arc<Same>>,
}

/// The part that holds each part, and where it is relative to that one.
pub(crate) struct Tree {
    pub parents: Vec<Option<usize>>,
    pub locals: Vec<Mat4>,
}

impl Tree {
    fn of(parts: &[Part]) -> Arc<Self> {
        Arc::new(Self {
            parents: parts.iter().map(|part| part.parent).collect(),
            locals: parts.iter().map(|part| part.local).collect(),
        })
    }
}

/// What is known of a model before it is prepared, which is not looked for again.
#[derive(Clone, Copy)]
pub(crate) struct Already<'a> {
    /// The box around it.
    pub bounds: Option<Bounds>,
    /// The [numbers](kassets_core::model::Mesh::number) of its meshes, in their order. None of them for a file.
    pub numbers: &'a [String],
    /// Where its textures that are inside a placed file come from: see
    /// [`Made::inside`](kassets_script::Made::inside).
    pub inside: &'a [Option<Inside>],
    /// When its reading began.
    pub began: SystemTime,
}

impl Already<'_> {
    fn of(model: &Model) -> Self {
        Self {
            bounds: model.bounds(),
            numbers: &[],
            inside: &[],
            began: SystemTime::now(),
        }
    }
}

/// How far the pictures of a model are read.
#[derive(Clone, Copy)]
struct Detail {
    /// The longest side that is kept.
    longest: u32,
    /// How many are decoded at once.
    at_once: usize,
}

/// So that what draws one takes it alone, or in what a [`Loader`](crate::Loader) gives.
impl AsRef<Prepared> for Prepared {
    fn as_ref(&self) -> &Prepared {
        self
    }
}

/// The triangles of a surface.
#[derive(Clone)]
pub(crate) struct Shape {
    pub vertices: Vec<[f32; VERTEX_FLOATS]>,
    /// Of the vertices, linear, and their opacity. Empty when the surface has none.
    pub colours: Vec<[u16; 4]>,
    pub triangles: Vec<[u32; 3]>,
    /// The lowest corner of the box around it, and the highest: each piece that has it needs them.
    pub around: [Vec3; 2],
}

/// What a shape is laid out from, to the last bit: two shapes that have the same are the same.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct ShapeKey {
    /// The [`number`](kassets_core::model::Mesh::number) of its mesh, a SHA-256 of all of it: no two
    /// meshes have the same by chance.
    mesh: Arc<str>,
    /// Its surface in that mesh.
    surface: usize,
    /// The set of coordinates and its transform that its tangents are made with, when it has none and
    /// its material has bumps: see [`Shape::new`].
    tangents: Option<(usize, [u32; 6])>,
}

impl ShapeKey {
    fn of(mesh: &Arc<str>, surface: usize, of: &Surface, normal_map: Option<&Map>) -> Self {
        let made = normal_map.filter(|_| of.tangents.is_empty());
        let transform = |map: &Map| map.uv_transform.to_cols_array().map(f32::to_bits);
        Self {
            mesh: mesh.clone(),
            surface,
            tangents: made.map(|map| (uv_set(map), transform(map))),
        }
    }
}

/// What the coordinates of a piece are measured from, to the last bit: see [`measured`].
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct MeasuredKey {
    /// Where its shape is, which a `Weak` beside the key keeps its own.
    shape: usize,
    world: [u32; 16],
    /// The transform of the coordinates and their set.
    uvs: [u32; 7],
}

impl MeasuredKey {
    fn of(shape: &Arc<Shape>, uvs: &MapValues, world: Mat4) -> Self {
        let [a, b, c, d] = uvs.turn.map(f32::to_bits);
        let [e, f] = uvs.shift.map(f32::to_bits);
        Self {
            shape: Arc::as_ptr(shape) as usize,
            world: world.to_cols_array().map(f32::to_bits),
            uvs: [a, b, c, d, e, f, uvs.uv_set],
        }
    }

    /// That of a shape so far along the first axis.
    #[cfg(test)]
    pub fn at(shape: &Arc<Shape>, x: f32) -> Self {
        let world = Mat4::from_translation(Vec3::new(x, 0.0, 0.0));
        Self::of(shape, &bytemuck::Zeroable::zeroed(), world)
    }
}

/// A surface of a part, which is what is drawn at once.
#[derive(Clone)]
pub(crate) struct Piece {
    pub key: PieceKey,
    pub shape: usize,
    pub material: usize,
    /// The corners of the box around it, in the space of the model, and its middle.
    pub corners: [Vec3; 8],
    pub center: Vec3,
    pub coordinates: Coordinates,
    /// For a piece of a zone, which is drawn over another one. None for one that has its triangles for
    /// itself.
    pub over: Option<Over>,
    /// For a piece of a zone that has its triangles for itself: the one they were taken from, which is seen
    /// there again when the zone is hidden.
    pub instead_of: Option<PieceKey>,
}

/// What a piece of a zone is over.
#[derive(Clone)]
pub(crate) struct Over {
    /// The place of the piece under it.
    pub piece: usize,
    /// The ranks of its triangles in that one.
    pub triangles: Arc<Vec<u32>>,
    /// How much of the zone there is at each of its vertices, which are in the order of the corners of
    /// its triangles.
    pub weights: Vec<f32>,
}

/// What the coordinates of a shape are worth on a part. `uvs` are the ones of the pictures of the
/// material.
fn measured(shape: &Shape, uvs: &MapValues, world: Mat4) -> Coordinates {
    let corner = |index: u32| {
        let vertex = &shape.vertices[index as usize];
        let position = world.transform_point3(Vec3::from_slice(vertex));
        (position, uvs.place(vertex))
    };
    Coordinates::of(shape.triangles.len(), |triangle| {
        shape.triangles[triangle].map(corner)
    })
}

/// How long one of the coordinates is, for `layers.wgsl`.
pub(crate) fn told(coordinates: Coordinates) -> f32 {
    match coordinates {
        Coordinates::None => -1.0,
        Coordinates::Uneven => 0.0,
        Coordinates::Even(length) => length,
    }
}

impl Piece {
    fn new(key: PieceKey, shape: usize, material: usize, of: &Shape, world: Mat4) -> Self {
        let (corners, center) = boxed(of.around, &world);
        Self {
            key,
            shape,
            material,
            corners,
            center,
            coordinates: Coordinates::None,
            over: None,
            instead_of: None,
        }
    }
}

/// The corners of a box, from its lowest corner and its highest, and its middle, where a part puts
/// them.
pub(crate) fn boxed([low, high]: [Vec3; 2], world: &Mat4) -> ([Vec3; 8], Vec3) {
    let corner = |index: usize| {
        let side = |axis: usize| [low, high][index >> axis & 1][axis];
        world.transform_point3(Vec3::new(side(0), side(1), side(2)))
    };
    let center = world.transform_point3(low + (high - low) / 2.0);
    (std::array::from_fn(corner), center)
}

/// A material, as numbers and as what they are for.
#[derive(Clone)]
pub(crate) struct Look {
    pub values: LookValues,
    pub pictures: [(usize, [Wrap; 2]); ROLES],
    pub kind: LookKind,
    pub double_sided: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LookKind {
    Opaque,
    Cutout,
    /// Something is seen through it.
    Clear,
}

/// The same as `Material` in `model.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct LookValues {
    /// And the opacity.
    base_color: [f32; 4],
    /// And the transmission.
    emissive: [f32; 4],
    metallic: f32,
    roughness: f32,
    normal_scale: f32,
    occlusion: f32,
    /// The opacity a point needs to be there. Below 0 when the opacity mixes.
    cutoff: f32,
    /// How light the picture of the colour is on the average, which a tint needs. 0 without one.
    lightness: f32,
    /// One of the maps of the texture that is worn, from 1: they all have the same coordinates. 0
    /// without one.
    worn: u32,
    /// Whether the opacity is looked at: that of the corners counts then too.
    has_opacity: u32,
    /// Then how a texture is laid with the coordinates of the model.
    maps: [MapValues; ROLES + 1],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct MapValues {
    /// The two columns of the transform of the coordinates.
    turn: [f32; 4],
    shift: [f32; 2],
    uv_set: u32,
    channel: u32,
    /// What is past each side of the picture: 0 to repeat it, 1 to mirror it, 2 to go on with its
    /// edge.
    wrap: [u32; 2],
    /// Whether it is one of the texture that is worn, which may be laid another way.
    is_worn: u32,
    unused: u32,
}

impl MapValues {
    const NONE: Self = Self {
        turn: [1.0, 0.0, 0.0, 1.0],
        shift: [0.0; 2],
        uv_set: 0,
        channel: 0,
        wrap: [0; 2],
        is_worn: 0,
        unused: 0,
    };

    /// Where the picture is read for a vertex.
    fn place(&self, vertex: &[f32; VERTEX_FLOATS]) -> Vec2 {
        let uv = Vec2::from_slice(&vertex[10 + self.uv_set as usize * 2..]);
        Mat2::from_cols_array(&self.turn) * uv + Vec2::from(self.shift)
    }
}

/// A picture that is worn in place of one of a material.
pub(crate) struct WornMap {
    /// Its place among the [`ROLES`] of the shader.
    pub role: usize,
    pub channel: Channel,
    pub lightness: f32,
}

/// The roles that a texture replaces, in the order of the shader.
pub(crate) const COLOR: usize = 0;
pub(crate) const METALLIC: usize = 2;
pub(crate) const ROUGHNESS: usize = 3;
pub(crate) const NORMAL: usize = 4;
pub(crate) const OCCLUSION: usize = 5;

impl Look {
    /// The coordinates a texture is laid with, in place of those of the material or over them.
    fn own_coordinates(&self) -> MapValues {
        self.values.maps[ROLES]
    }

    /// The numbers of the material under a texture. Its bumps and its occlusion leave with its own
    /// pictures. What the texture does not say otherwise stays as it was, with its picture: neither
    /// the opacity nor what is emitted is ever replaced.
    pub fn worn(&self, maps: &[WornMap]) -> LookValues {
        let mut values = self.values;
        for role in [NORMAL, OCCLUSION] {
            values.maps[role] = MapValues::NONE;
        }
        values.occlusion = 0.0;
        // The flat of a picture is not quite flat along the tangents of the model.
        values.normal_scale = 0.0;
        let own = self.own_coordinates();
        for map in maps {
            values.maps[map.role] = MapValues {
                channel: channel(map.channel),
                wrap: [0; 2],
                is_worn: 1,
                ..own
            };
            values.worn = map.role as u32 + 1;
            match map.role {
                COLOR => {
                    values.base_color[..3].fill(1.0);
                    values.lightness = map.lightness;
                }
                METALLIC => values.metallic = 1.0,
                ROUGHNESS => values.roughness = 1.0,
                NORMAL => values.normal_scale = 1.0,
                _ => values.occlusion = 1.0,
            }
        }
        values
    }

    /// Whether light goes through it, as through glass, which stays glass: it keeps its own metal.
    pub fn is_glass(&self) -> bool {
        self.values.emissive[3] > 0.0
    }
}

pub(crate) fn channel(channel: Channel) -> u32 {
    match channel {
        Channel::Rgb | Channel::Red => 0,
        Channel::Green => 1,
        Channel::Blue => 2,
        Channel::Alpha => 3,
    }
}

impl Prepared {
    /// The triangles that one drawing of it takes: those of a shape count for each piece that has it.
    pub fn triangles_drawn(&self) -> usize {
        let pieces = self.pieces.iter();
        pieces
            .map(|piece| self.shapes[piece.shape].triangles.len())
            .sum()
    }

    /// Decodes the pictures and lays out the geometry. PNG, JPEG and TGA are read.
    ///
    /// `limits` holds for the files of the pictures, one by one, and for the memory of all of them
    /// together once decoded.
    pub fn new(folder: &Folder, model: &Model, limits: &Limits) -> Self {
        let already = Already::of(model);
        Self::after(folder, model, already, limits, &Decoded::default()).0
    }

    /// The same after other models, whose pictures it takes when they come from the same files. With
    /// the time its pictures took, which is part of the whole.
    pub(crate) fn after(
        folder: &Folder,
        model: &Model,
        already: Already<'_>,
        limits: &Limits,
        decoded: &Decoded,
    ) -> (Self, Duration) {
        let whole = Detail {
            longest: u32::MAX,
            at_once: 8,
        };
        Self::with(folder, (model, already), limits, whole, decoded)
    }

    /// The same for a small picture, away from the eyes: textures are kept no longer than this on
    /// a side, and most of the processor is left to the others.
    pub(crate) fn small(folder: &Folder, model: &Model, limits: &Limits, longest: u32) -> Self {
        let small = Detail {
            longest,
            at_once: 2,
        };
        let model = (model, Already::of(model));
        Self::with(folder, model, limits, small, &Decoded::default()).0
    }

    fn with(
        folder: &Folder,
        (model, already): (&Model, Already<'_>),
        limits: &Limits,
        detail: Detail,
        decoded: &Decoded,
    ) -> (Self, Duration) {
        let mut findings = Vec::new();
        let mut materials = model.materials.clone();
        // The one of the surfaces that have none.
        materials.push(Material::default());
        // Then the one of those that have colours in its place.
        let mut surfaces = model.meshes.iter().flat_map(|mesh| &mesh.surfaces);
        if surfaces.any(is_bare) {
            materials.push(Material::under_colours());
        }

        let from = (folder, decoded);
        let start = Instant::now();
        let of = (model, already);
        let (pictures, known) = pictures(from, of, &materials, limits, detail, &mut findings);
        let pictures_took = start.elapsed();
        let looks: Vec<Look> = materials
            .iter()
            .map(|material| look(material, &known, &mut findings))
            .collect();

        // Those that a model still there has are taken as they are.
        let (mut keys, mut surfaces) = (Vec::new(), Vec::new());
        for (mesh_index, mesh) in model.meshes.iter().enumerate() {
            let mut number: Option<Arc<str>> = None;
            for (index, surface) in mesh.surfaces.iter().enumerate() {
                if surface.triangles.is_empty() {
                    continue;
                }
                let number = number.get_or_insert_with(|| match already.numbers.get(mesh_index) {
                    Some(number) => Arc::from(number.as_str()),
                    None => decoded.number(mesh),
                });
                let bare = model.materials.len() + usize::from(is_bare(surface));
                let material = surface.material.unwrap_or(bare);
                let normal_map = materials[material].normal_map.as_ref();
                keys.push(ShapeKey::of(number, index, surface, normal_map));
                surfaces.push(((mesh_index, index), material));
            }
        }
        let mut shapes = Vec::with_capacity(keys.len());
        let mut shape_of = HashMap::new();
        let mut laid = Vec::new();
        for (&(at, material), found) in surfaces.iter().zip(decoded.find_shapes(&keys)) {
            let shape = found.unwrap_or_else(|| {
                laid.push(shapes.len());
                let surface = &model.meshes[at.0].surfaces[at.1];
                let normal_map = materials[material].normal_map.as_ref();
                Arc::new(Shape::new(surface, normal_map))
            });
            shape_of.insert(at, (shapes.len(), material));
            shapes.push(shape);
        }
        let laid = laid.into_iter().map(|at| (keys[at].clone(), &shapes[at]));
        decoded.keep_shapes(laid.collect());

        let (mut pieces, mut measures) = (Vec::new(), Vec::new());
        for (part_index, part) in model.parts.iter().enumerate() {
            let Some(mesh) = part.mesh else { continue };
            for (index, surface) in model.meshes[mesh].surfaces.iter().enumerate() {
                let Some(&(shape, material)) = shape_of.get(&(mesh, index)) else {
                    continue;
                };
                let key = PieceKey {
                    part: part_index,
                    material: surface.material,
                };
                let of = &shapes[shape];
                pieces.push(Piece::new(key, shape, material, of, part.world));
                let uvs = looks[material].own_coordinates();
                measures.push(MeasuredKey::of(of, &uvs, part.world));
            }
        }
        // Those of a shape that is where it was are as they were.
        let found = decoded.find_measured(&measures);
        let mut new = Vec::new();
        for ((piece, key), found) in pieces.iter_mut().zip(&measures).zip(found) {
            piece.coordinates = found.unwrap_or_else(|| {
                let shape = &shapes[piece.shape];
                let uvs = looks[piece.material].own_coordinates();
                let measured = measured(shape, &uvs, model.parts[piece.key.part].world);
                new.push((*key, Arc::downgrade(shape), measured));
                measured
            });
        }
        decoded.keep_measured(new);
        if model.zones.iter().flatten().next().is_some() {
            put_zones(model, &materials, &looks, &mut shapes, &mut pieces);
        }
        let places = model.parts.iter().map(place).collect();
        let prepared = Self {
            id: next(),
            shapes: Arc::new(shapes),
            places: Arc::new(places),
            tree: Tree::of(&model.parts),
            pieces,
            materials: looks,
            pictures,
            apart: None,
            bounds: already.bounds,
            findings,
            same: OnceLock::new(),
        };
        (prepared, pictures_took)
    }

    /// The same model with its zones. `zoned` is the one that this was made from, once
    /// [`zones::put()`] has put them on it.
    ///
    /// Nothing is read nor decoded, and only the triangles of the zones are laid out: those of the model
    /// are copied. Its pictures are shared, on the card too.
    pub fn with_zones(&self, zoned: &Model) -> Self {
        // As in `with`.
        let mut materials = zoned.materials.clone();
        materials.push(Material::default());
        materials.push(Material::under_colours());
        let mut shapes = (*self.shapes).clone();
        let mut pieces = self.pieces.clone();
        for zone in zoned.zones.iter().flatten() {
            let part = &zoned.parts[zone.part];
            let Some(mesh) = part.mesh else { continue };
            for surface in &zoned.meshes[mesh].surfaces {
                let bare = zoned.materials.len() + usize::from(is_bare(surface));
                let material = surface.material.unwrap_or(bare);
                let shape = Shape::new(surface, materials[material].normal_map.as_ref());
                let key = PieceKey {
                    part: zone.part,
                    material: surface.material,
                };
                pieces.push(Piece::new(key, shapes.len(), material, &shape, part.world));
                shapes.push(Arc::new(shape));
            }
        }
        put_zones(zoned, &materials, &self.materials, &mut shapes, &mut pieces);
        Self {
            id: next(),
            shapes: Arc::new(shapes),
            places: Arc::new(zoned.parts.iter().map(place).collect()),
            tree: Tree::of(&zoned.parts),
            pieces,
            materials: self.materials.clone(),
            pictures: self.pictures.clone(),
            apart: None,
            bounds: self.bounds,
            findings: self.findings.clone(),
            same: OnceLock::new(),
        }
    }

    /// The same model with some of its parts in the pieces of a shape, each by its index and once.
    /// `model` is the one that this was made from. The parts that are given the same [`InPieces`] share
    /// one mesh.
    ///
    /// It is another model for the card: this one is not changed, and shares its pictures and the shapes
    /// that are not broken. The zones and the layers of a part that is broken are not shown on its pieces.
    ///
    /// It is refused when it would show too many triangles.
    pub fn with_pieces(
        &self,
        model: &Model,
        parts: &[(usize, Arc<InPieces>)],
    ) -> Result<Self, Refusal> {
        self.with_pieces_while(model, parts, &|| true)
    }

    /// The same, for whoever may stop it: `go_on` is asked for each part, and stays false from then on.
    pub(crate) fn with_pieces_while(
        &self,
        model: &Model,
        parts: &[(usize, Arc<InPieces>)],
        go_on: &dyn Fn() -> bool,
    ) -> Result<Self, Refusal> {
        broken::check(parts)?;
        // As in `with`.
        let mut materials = model.materials.clone();
        materials.push(Material::default());

        // A zone goes with what it is on.
        let holder = |piece: &Piece| match (&piece.over, piece.instead_of) {
            (Some(over), _) => self.pieces[over.piece].key.part,
            (None, Some(under)) => under.part,
            (None, None) => piece.key.part,
        };
        let is_broken: HashSet<usize> = parts.iter().map(|(part, _)| *part).collect();
        let holders: Vec<usize> = self.pieces.iter().map(holder).collect();
        let there = holders.iter().map(|part| !is_broken.contains(part));
        let there: Vec<bool> = there.collect();
        let mut pieces = self.pieces.clone();
        keep(&mut pieces, there.clone());
        let holders = holders.iter().zip(there).filter(|(_, there)| *there);

        // The shapes of what is broken stay behind.
        let mut shapes: Vec<Arc<Shape>> = Vec::new();
        let mut known = HashMap::new();
        for piece in &mut pieces {
            let from = piece.shape;
            piece.shape = *known.entry(from).or_insert_with(|| {
                shapes.push(self.shapes[from].clone());
                shapes.len() - 1
            });
        }

        let foot = self
            .bounds
            .map_or(Vec3::ZERO, |bounds| broken::foot(&bounds));
        let mut boxes: HashMap<usize, Bounds> = HashMap::new();
        for piece in &pieces {
            let world = self.world(piece.key.part);
            let vertices = shapes[piece.shape].vertices.iter();
            let places = vertices.map(|vertex| world.transform_point3(Vec3::from_slice(vertex)));
            let places = places.map(|at| Bounds { min: at, max: at });
            if let Some(own) = places.reduce(Bounds::and) {
                let around = boxes.entry(piece.key.part).or_insert(own);
                *around = around.and(own);
            }
        }
        let ways = pieces.iter().zip(holders).map(|(piece, (holder, _))| {
            // Under a zone that has taken all of it, nothing is left.
            let around = boxes.get(holder).or_else(|| boxes.get(&piece.key.part));
            Way::Whole(around.map_or(Vec3::ZERO, |around| broken::foot(around) - foot))
        });
        let mut apart = Apart::new(foot, ways.collect(), shapes.len());

        let mut laid: HashMap<*const InPieces, (Range<usize>, usize)> = HashMap::new();
        // Of each shape of the pieces: its material, as the model has it, and whether it is inside.
        let mut worn = Vec::new();
        let first = shapes.len();
        for (part, given) in parts {
            if !go_on() {
                return Err(Refusal {
                    what: "it was stopped".to_owned(),
                    over_budget: false,
                    shapes: Vec::new(),
                });
            }
            let (own, cracks) = match laid.get(&Arc::as_ptr(given)) {
                Some(known) => known.clone(),
                None => {
                    let start = shapes.len();
                    for joined in given.joined()? {
                        let material = joined.surface.material;
                        let look = &materials[material.unwrap_or(model.materials.len())];
                        let mut shape = Shape::new(&joined.surface, look.normal_map.as_ref());
                        let (corners, numbers, runs) = joined.corners(&shape);
                        // A corner of the box goes away as far as any of its pieces: see `Way::gone`.
                        for middle in broken::middles(&given.broken, &numbers) {
                            let [low, high] = shape.around;
                            shape.around = [low.min(middle), high.max(middle)];
                        }
                        apart.corners.push(Some(corners));
                        apart.numbers.push(Some(numbers));
                        apart.runs.push(Some(runs));
                        worn.push((material, joined.is_inside));
                        shapes.push(Arc::new(shape));
                    }
                    let new = (start..shapes.len(), apart.add_cracks(&given.broken));
                    laid.insert(Arc::as_ptr(given), new.clone());
                    new
                }
            };
            let world = self.world(*part);
            if !own.is_empty() {
                apart.cracks[cracks].pieces.push(pieces.len());
            }
            apart.count += given.broken.pieces.len();
            for shape in own {
                let (material, is_inside) = worn[shape - first];
                let key = PieceKey {
                    part: *part,
                    material,
                };
                let look = material.unwrap_or(model.materials.len());
                let of = &shapes[shape];
                let uvs = self.materials[look].own_coordinates();
                let mut piece = Piece::new(key, shape, look, of, world);
                piece.coordinates = measured(of, &uvs, world);
                pieces.push(piece);
                let way = world.w_axis.truncate() - foot;
                let is_said = is_inside && given.is_inside_said;
                apart.ways.push(Way::Broken {
                    way,
                    is_inside,
                    is_said,
                });
            }
        }
        Ok(Self {
            id: next(),
            shapes: Arc::new(shapes),
            places: self.places.clone(),
            tree: self.tree.clone(),
            pieces,
            materials: self.materials.clone(),
            pictures: self.pictures.clone(),
            apart: Some(apart),
            bounds: self.bounds,
            findings: self.findings.clone(),
            same: OnceLock::new(),
        })
    }

    /// A box that holds the model when its pieces are so far from each other, as
    /// [`Breaking::apart`](crate::Breaking::apart) says it: what a camera has to frame. It is the one of
    /// the model for one that is not in its pieces.
    pub fn bounds_apart(&self, apart: f32) -> Option<Bounds> {
        let own = self.apart.as_ref().filter(|_| apart > 0.0);
        let (Some(own), Some(bounds)) = (own, self.bounds) else {
            return self.bounds;
        };
        let pieces = self.pieces.iter().zip(&own.ways);
        let corners = pieces.flat_map(|(piece, way)| {
            let corners = piece.corners;
            corners.map(|corner| corner + way.gone(corner, own.foot) * apart)
        });
        let around = corners.map(|at| Bounds { min: at, max: at });
        let mut around = around.fold(bounds, Bounds::and);
        // The box of a part that leans is larger than the part, and nothing goes under the foot.
        around.min.y = bounds.min.y;
        Some(around)
    }

    /// The same for some of its pieces, those of [`Self::bounds_of`].
    pub fn bounds_apart_of(&self, pieces: &HashSet<PieceKey>, apart: f32) -> Option<Bounds> {
        let Some(own) = &self.apart else {
            return self.bounds_of(pieces);
        };
        let there = self.pieces.iter().zip(&own.ways);
        let there = there.filter(|(piece, _)| pieces.contains(&piece.key));
        let corners = there.flat_map(|(piece, way)| {
            let corners = piece.corners;
            corners.map(|corner| corner + way.gone(corner, own.foot) * apart)
        });
        let points = corners.map(|at| Bounds { min: at, max: at });
        points.reduce(Bounds::and)
    }

    /// From the space of a part to where one of its pieces is drawn, by the centre of that piece, when they
    /// are so far from each other, as [`Breaking::apart`](crate::Breaking::apart) says it.
    pub fn piece_apart(&self, part: usize, centre: [f64; 3], apart: f32) -> Mat4 {
        let world = self.world(part);
        let Some(own) = &self.apart else {
            return world;
        };
        let centre = world.transform_point3(Vec3::from(centre.map(|it| it as f32)));
        Mat4::from_translation((centre - own.foot) * apart) * world
    }

    /// One surface that no file holds, with a material without pictures.
    pub(crate) fn of_surface(
        surface: &Surface,
        material: &Material,
        world: Mat4,
        bounds: Bounds,
    ) -> Self {
        let known = Known {
            pictures: HashMap::new(),
            with_opacity: HashSet::new(),
            lightness: Vec::new(),
        };
        let shape = Shape::new(surface, None);
        let part = Part {
            name: String::new(),
            rank: 1,
            parent: None,
            local: world,
            world,
            mesh: Some(0),
            volume: None,
        };
        let key = PieceKey {
            part: 0,
            material: None,
        };
        Self {
            id: next(),
            pieces: vec![Piece::new(key, 0, 0, &shape, world)],
            shapes: Arc::new(vec![Arc::new(shape)]),
            places: Arc::new(vec![place(&part)]),
            tree: Tree::of(std::slice::from_ref(&part)),
            materials: vec![look(material, &known, &mut Vec::new())],
            pictures: usual_pictures(),
            apart: None,
            bounds: Some(bounds),
            findings: Vec::new(),
            same: OnceLock::new(),
        }
    }

    /// The bytes of the decoded pixels that are held here, whether a card has them or not. The usual
    /// pictures, which all the models share, are among them: 350 KB.
    pub fn decoded(&self) -> u64 {
        self.pictures.iter().map(|picture| picture.decoded()).sum()
    }

    /// Lets go of the pixels, which are on a card. To free them takes time.
    pub(crate) fn let_go(&self) {
        for picture in &self.pictures {
            drop(picture.let_go());
        }
    }

    /// The box around some pieces. None when the model has none of them.
    pub fn bounds_of(&self, pieces: &HashSet<PieceKey>) -> Option<Bounds> {
        self.bounds_moved(pieces, |_| None)
    }

    /// The same, with each part where `moved` says a movement put it in the model, by its index.
    /// None is where the model has it.
    pub fn bounds_moved(
        &self,
        pieces: &HashSet<PieceKey>,
        moved: impl Fn(usize) -> Option<Mat4>,
    ) -> Option<Bounds> {
        let there = self.pieces.iter().filter(|it| pieces.contains(&it.key));
        let corners = there.flat_map(|it| {
            let part = it.key.part;
            let by = moved(part).map(|world| world * self.world(part).inverse());
            // A part that is flattened to nothing has no way back from its place.
            let by = by.filter(Mat4::is_finite);
            it.corners
                .map(|at| by.map_or(at, |by| by.transform_point3(at)))
        });
        let points = corners.map(|at| Bounds { min: at, max: at });
        points.reduce(Bounds::and)
    }

    /// Where a part is in the model.
    fn world(&self, part: usize) -> Mat4 {
        let place = &self.places[part];
        let row = |row: usize| Vec4::from_slice(&place[row * 4..]);
        Mat4::from_cols(row(0), row(1), row(2), Vec4::W).transpose()
    }

    /// Which parts are the same, by their indices. The first call may take seconds on a large model:
    /// away from the window. The next ones have its answer.
    pub fn same(&self) -> Arc<Same> {
        let same = self.same.get_or_init(|| {
            let parts = self.tree.parents.iter().zip(self.places.iter());
            let object = |(parent, place): (&Option<usize>, &[f32; PLACE_FLOATS])| {
                let row = |row: usize| Vec4::from_slice(&place[row * 4..]);
                Object {
                    parent: *parent,
                    world: Mat4::from_cols(row(0), row(1), row(2), Vec4::W).transpose(),
                    shows: Vec::new(),
                }
            };
            let mut objects: Vec<Object> = parts.map(object).collect();
            for piece in &self.pieces {
                let shows = &mut objects[piece.key.part].shows;
                shows.push((piece.shape, piece.key.material));
            }
            let shapes: Vec<&Shape> = self.shapes.iter().map(Arc::as_ref).collect();
            Arc::new(Same::of(&objects, &shapes))
        });
        same.clone()
    }

    /// The same, when it was asked for already.
    pub fn known_same(&self) -> Option<Arc<Same>> {
        self.same.get().cloned()
    }
}

/// Puts the pieces of the zones over those they are on. Where something is seen through, there is
/// nothing to put them over: each triangle is then of the zone or of what is under it, as in a file.
fn put_zones(
    model: &Model,
    materials: &[Material],
    looks: &[Look],
    shapes: &mut Vec<Arc<Shape>>,
    pieces: &mut Vec<Piece>,
) {
    let mut left = Vec::new();
    for (rank, zone) in model.zones.iter().flatten().enumerate() {
        // The pieces of a part are in the order of its surfaces, without those that show nothing.
        let own = pieces.iter().position(|piece| piece.key.part == zone.part);
        let under = pieces.iter().position(|piece| piece.key.part == zone.on);
        let (Some(own), Some(under)) = (own, under) else {
            continue;
        };
        let Some(mesh) = model.parts[zone.on].mesh else {
            continue;
        };
        let surfaces = &model.meshes[mesh].surfaces;
        for (at, cover) in zone.covers.iter().enumerate() {
            let before = surfaces[..cover.surface].iter();
            let own = own + at;
            let under = under + before.filter(|it| !it.triangles.is_empty()).count();
            // As under it, so that a pattern goes on.
            pieces[own].coordinates = pieces[under].coordinates;
            let material = pieces[own].material;
            if looks[material].kind != LookKind::Clear {
                pieces[own].over = Some(Over {
                    piece: under,
                    triangles: Arc::new(cover.triangles.clone()),
                    weights: cover.weights.as_flattened().to_vec(),
                });
                continue;
            }
            let owners = zones::owners(model, zone.on, cover.surface);
            let normal_map = materials[material].normal_map.as_ref();
            let of = |owner: Option<usize>| {
                let triangles = (0_u32..).zip(&owners);
                let triangles = triangles.filter(|(_, own)| **own == owner);
                let surface = &surfaces[cover.surface];
                Shape::new(
                    &surface.picked(triangles.map(|(triangle, _)| triangle)),
                    normal_map,
                )
            };
            pieces[own].instead_of = Some(pieces[under].key);
            let shape = pieces[own].shape;
            shapes[shape] = Arc::new(of(Some(rank)));
            // Another part may have the same shape, and no zone.
            if !left.contains(&under) {
                left.push(under);
                pieces[under].shape = shapes.len();
                shapes.push(Arc::new(of(None)));
            }
        }
    }
    // One that has nothing left is not drawn.
    let is_there = |piece: &Piece| !shapes[piece.shape].triangles.is_empty();
    let there = pieces.iter().map(is_there).collect();
    keep(pieces, there);
}

/// Keeps the pieces that are there. Those that are over another keep its place.
fn keep(pieces: &mut Vec<Piece>, there: Vec<bool>) {
    let places = there.iter().scan(0, |next, is_there| {
        let place = *next;
        *next += usize::from(*is_there);
        Some(place)
    });
    let places: Vec<usize> = places.collect();
    let mut there = there.into_iter();
    pieces.retain(|_| there.next().unwrap_or(true));
    for over in pieces.iter_mut().filter_map(|piece| piece.over.as_mut()) {
        over.piece = places[over.piece];
    }
}

/// Whether it has only the colours of its corners.
fn is_bare(surface: &Surface) -> bool {
    surface.material.is_none() && !surface.colours.is_empty()
}

fn next() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// What a material has in place of the pictures it does not name.
fn usual_pictures() -> Vec<Arc<Packed>> {
    static PICTURES: LazyLock<[Arc<Packed>; USUAL]> = LazyLock::new(|| {
        let usual = [
            Pixels::flat([255; 4]),
            Pixels::flat([128, 128, 255, 255]),
            Pixels::checker(),
        ];
        usual.map(|pixels| Arc::new(Packed::made(pixels)))
    });
    PICTURES.to_vec()
}

fn place(part: &Part) -> [f32; PLACE_FLOATS] {
    place_of(&part.world)
}

/// The place of a part that is there in the model: the same as [`Part::is_mirrored`] says.
pub(crate) fn place_of(world: &Mat4) -> [f32; PLACE_FLOATS] {
    let world = *world;
    // The cofactors are the matrix of the normals up to a scale, even for a part that is flat.
    let [x, y, z] = [world.x_axis, world.y_axis, world.z_axis].map(|axis| axis.truncate());
    let mirrored = world.determinant() < 0.0;
    let side = if mirrored { -1.0 } else { 1.0 };
    let longest = x.length().max(y.length()).max(z.length()).max(1e-30);
    let [x, y, z] = [x / longest, y / longest, z / longest];
    let normals = Mat3::from_cols(y.cross(z), z.cross(x), x.cross(y)) * side;
    let mut place = [0.0; PLACE_FLOATS];
    for row in 0..3 {
        place[row * 4..][..4].copy_from_slice(&world.row(row).to_array());
        place[12 + row * 4..][..3].copy_from_slice(&normals.row(row).to_array());
    }
    place[15] = side;
    place
}

/// The lowest corner of the box around a shape, and the highest.
fn around(shape: &Shape) -> [Vec3; 2] {
    let mut low = Vec3::INFINITY;
    let mut high = Vec3::NEG_INFINITY;
    for vertex in &shape.vertices {
        let position = Vec3::new(vertex[0], vertex[1], vertex[2]);
        low = low.min(position);
        high = high.max(position);
    }
    [low, high]
}

impl same::Shape for &Shape {
    fn triangles(&self) -> &[[u32; 3]] {
        &self.triangles
    }

    fn place(&self, vertex: u32) -> Vec3 {
        Vec3::from_slice(&self.vertices[vertex as usize])
    }

    fn normal(&self, vertex: u32) -> Vec3 {
        Vec3::from_slice(&self.vertices[vertex as usize][3..])
    }

    fn colour(&self, vertex: u32) -> [u8; 4] {
        let colour = self.colours.get(vertex as usize);
        colour.map_or([255; 4], |colour| colour.map(|value| (value >> 8) as u8))
    }
}

impl Shape {
    /// The bytes its lists hold, with the room they have left.
    pub fn held(&self) -> u64 {
        fn of<T>(list: &Vec<T>) -> u64 {
            (list.capacity() * size_of::<T>()) as u64
        }
        of(&self.vertices) + of(&self.colours) + of(&self.triangles)
    }

    /// The bytes of its lists, on the card too.
    pub fn bytes(&self) -> u64 {
        size_of_val(&*self.vertices) as u64
            + size_of_val(&*self.colours) as u64
            + size_of_val(&*self.triangles) as u64
    }

    /// Only the vertices the triangles use are kept. Tangents are computed when a normal map needs
    /// them and the file has none.
    pub fn new(surface: &Surface, normal_map: Option<&Map>) -> Self {
        let made = normal_map
            .filter(|_| surface.tangents.is_empty())
            .and_then(|map| tangents::of_corners(surface, uv_set(map), map.uv_transform));
        let mut shape = Self {
            vertices: Vec::new(),
            colours: Vec::new(),
            triangles: Vec::with_capacity(surface.triangles.len()),
            around: [Vec3::ZERO; 2],
        };
        let mut known: HashMap<(u32, [u32; 4]), u32> = HashMap::new();
        for (face, triangle) in surface.triangles.iter().enumerate() {
            let mut corner = 0;
            shape.triangles.push(triangle.map(|index| {
                let at = index as usize;
                let tangent = match &made {
                    Some(made) => made[face * 3 + corner],
                    None => surface.tangents.get(at).map_or([0.0; 4], |t| t.to_array()),
                };
                corner += 1;
                *known
                    .entry((index, tangent.map(f32::to_bits)))
                    .or_insert_with(|| {
                        let mut vertex = [0.0; VERTEX_FLOATS];
                        vertex[..3].copy_from_slice(&surface.positions[at].to_array());
                        vertex[3..6].copy_from_slice(&surface.normals[at].to_array());
                        vertex[6..10].copy_from_slice(&tangent);
                        for (set, uvs) in surface.uv_sets.iter().take(UV_SETS).enumerate() {
                            vertex[10 + set * 2..][..2].copy_from_slice(&uvs[at].to_array());
                        }
                        shape.vertices.push(vertex);
                        // They are linear: eight bits would show steps in the dark.
                        let colour = surface.colours.get(at);
                        shape.colours.extend(colour.map(|colour| {
                            let whole = |value: f32| (value * f32::from(u16::MAX)).round() as u16;
                            colour.to_array().map(whole)
                        }));
                        (shape.vertices.len() - 1) as u32
                    })
            }));
        }
        shape.around = around(&shape);
        shape
    }
}

/// The set of coordinates that is used for a map: the first one instead of one that is not kept.
fn uv_set(map: &Map) -> usize {
    if map.uv_set < UV_SETS { map.uv_set } else { 0 }
}

/// The maps of a material in the order of the shader, with what their pixels stand for.
fn roles(material: &Material) -> [(Option<&Map>, bool); ROLES] {
    [
        (material.base_color_map.as_ref(), true),
        (material.opacity_map.as_ref(), false),
        (material.metallic_map.as_ref(), false),
        (material.roughness_map.as_ref(), false),
        (material.normal_map.as_ref(), false),
        (material.occlusion_map.as_ref(), false),
        (material.emissive_map.as_ref(), true),
    ]
}

/// The kind of the pixels a map reads. Opacity is often in the picture of the colour, which then
/// is sent once.
fn kind(map: &Map, color: bool, with_opacity: &HashSet<usize>) -> Kind {
    match (
        color || map.channel == Channel::Alpha,
        with_opacity.contains(&map.texture),
    ) {
        (true, true) => Kind::ColorAndOpacity,
        (true, false) => Kind::Color,
        (false, _) => Kind::Plain,
    }
}

/// The index of each picture by its texture and its kind.
struct Known {
    pictures: HashMap<(usize, Kind), usize>,
    with_opacity: HashSet<usize>,
    /// Of each picture, by its index.
    lightness: Vec<f32>,
}

fn look(material: &Material, known: &Known, findings: &mut Vec<Finding>) -> Look {
    let kind_of = |map: &Map, color| kind(map, color, &known.with_opacity);
    let roles = roles(material);
    let mut pictures = [(WHITE, [Wrap::Repeat; 2]); ROLES];
    let mut maps = [MapValues::NONE; ROLES + 1];
    // Which of the roles have a picture, or the squares in place of a colour that is not found.
    let mut has_map = [false; ROLES];
    pictures[4].0 = FLAT_NORMAL;
    for (role, (map, color)) in roles.into_iter().enumerate() {
        let Some(map) = map else { continue };
        if map.uv_set >= UV_SETS {
            let what = "a texture uses a third set of coordinates or a further one: the first set \
                        is used instead";
            let finding = Finding::new(FindingKind::NotRead, named(material), what);
            add(findings, finding.about(None, Some(material.key())));
        }
        match known.pictures.get(&(map.texture, kind_of(map, color))) {
            Some(&picture) => pictures[role] = (picture, map.wrap),
            // What is missing has to be seen, but only as a colour: a checker of roughness or of
            // bumps would be taken for the material.
            None if role == 0 => pictures[role].0 = CHECKER,
            None => continue,
        }
        has_map[role] = true;
        let turn = map.uv_transform.matrix2;
        maps[role] = MapValues {
            turn: turn.to_cols_array(),
            shift: map.uv_transform.translation.to_array(),
            uv_set: uv_set(map) as u32,
            channel: channel(map.channel),
            wrap: map.wrap.map(|wrap| match wrap {
                Wrap::Repeat => 0,
                Wrap::Mirror => 1,
                Wrap::Clamp => 2,
            }),
            ..MapValues::NONE
        };
    }
    let used = [COLOR, NORMAL, ROUGHNESS, METALLIC, OCCLUSION]
        .into_iter()
        .find(|&role| has_map[role]);
    if let Some(role) = used {
        maps[ROLES] = maps[role];
    }
    let clear = material.transparency == Transparency::Blend || material.transmission > 0.0;
    let cutoff = match material.transparency {
        Transparency::Cutout(cutoff) => cutoff.max(0.0),
        Transparency::Opaque | Transparency::Blend => -1.0,
    };
    let opacity = match material.transparency {
        Transparency::Opaque => 1.0,
        Transparency::Cutout(_) | Transparency::Blend => material.opacity,
    };
    if material.transparency == Transparency::Opaque {
        pictures[1].0 = WHITE;
    }
    Look {
        values: LookValues {
            base_color: material.base_color.extend(opacity).to_array(),
            emissive: material.emissive.extend(material.transmission).to_array(),
            metallic: material.metallic,
            roughness: material.roughness,
            normal_scale: material.normal_scale,
            occlusion: material.occlusion_strength,
            cutoff,
            lightness: match material.base_color_map {
                Some(_) => known.lightness[pictures[0].0],
                None => 0.0,
            },
            worn: 0,
            has_opacity: u32::from(material.transparency != Transparency::Opaque),
            maps,
        },
        pictures,
        kind: match material.transparency {
            _ if clear => LookKind::Clear,
            Transparency::Cutout(_) => LookKind::Cutout,
            _ => LookKind::Opaque,
        },
        double_sided: material.double_sided,
    }
}

/// A name written in a file, short and without what would act on a terminal.
fn quoted(name: &str) -> String {
    let short: String = name.chars().take(200).collect();
    format!("{short:?}")
}

fn named(material: &Material) -> String {
    format!("material {}", quoted(&material.name))
}

fn add(findings: &mut Vec<Finding>, finding: Finding) {
    let same = findings
        .iter_mut()
        .find(|known| known.kind == finding.kind && known.what == finding.what);
    match same {
        Some(known) => known.count += 1,
        None => findings.push(finding),
    }
}

/// The textures that the materials use, each with the kinds its pixels are read as, and those whose
/// colour goes with their opacity.
pub(crate) fn wanted(materials: &[Material]) -> (Vec<(usize, Vec<Kind>)>, HashSet<usize>) {
    let with_opacity: HashSet<usize> = materials
        .iter()
        .filter(|material| material.transparency != Transparency::Opaque)
        .filter_map(|material| material.opacity_map.as_ref())
        .filter(|map| map.channel == Channel::Alpha)
        .map(|map| map.texture)
        .collect();
    // The kinds of each texture, in the order of the materials so that findings do not move.
    let mut wanted: Vec<(usize, Vec<Kind>)> = Vec::new();
    let mut at = HashMap::new();
    for (map, color) in materials.iter().flat_map(roles) {
        let Some(map) = map else { continue };
        let kind = kind(map, color, &with_opacity);
        let index = *at.entry(map.texture).or_insert_with(|| {
            wanted.push((map.texture, Vec::new()));
            wanted.len() - 1
        });
        let kinds = &mut wanted[index].1;
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    (wanted, with_opacity)
}

/// Decodes what the materials use, unless it was already for a model that is still there.
fn pictures(
    (folder, decoded): (&Folder, &Decoded),
    (model, already): (&Model, Already<'_>),
    materials: &[Material],
    limits: &Limits,
    detail: Detail,
    findings: &mut Vec<Finding>,
) -> (Vec<Arc<Packed>>, Known) {
    let (wanted, with_opacity) = wanted(materials);

    // One after the other, so that the same pictures are refused each time when the memory allowed
    // is not enough. No pixel is read before.
    let mut left = limits.memory;
    let files: Vec<Result<File, Refused>> = wanted
        .iter()
        .map(|(texture, kinds)| {
            let inside = already.inside.get(*texture).and_then(Option::as_ref);
            let inside = inside.map(|inside| (inside, already.began));
            let texture = (&model.textures[*texture], inside);
            File::open((folder, decoded), texture, kinds, limits.file, &mut left)
        })
        .collect();

    let next = AtomicUsize::new(0);
    let done: Vec<OnceLock<Result<Vec<Arc<Packed>>, String>>> =
        files.iter().map(|_| OnceLock::new()).collect();
    let work = || {
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(file) = files.get(index) else { break };
            if let Ok(file) = file {
                // Each index is taken once.
                let _ = done[index].set(file.decode(&wanted[index].1, detail.longest, decoded));
            }
        }
    };
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        for _ in 1..workers.min(files.len()).min(detail.at_once) {
            scope.spawn(work);
        }
        work();
    });

    let mut pictures = usual_pictures();
    let mut known = HashMap::new();
    for (((texture, _), file), done) in wanted.iter().zip(&files).zip(done) {
        let reason = match (file, done.into_inner()) {
            // The reader of the model has already said it.
            (Err(Refused::Missing), _) => continue,
            (Err(Refused::Because(reason)), _) => reason.clone(),
            (Ok(_), Some(Ok(made))) => {
                for picture in made {
                    known.insert((*texture, picture.kind), pictures.len());
                    pictures.push(picture);
                }
                continue;
            }
            (Ok(_), Some(Err(reason))) => reason,
            (Ok(_), None) => unreachable!("every file that was opened is decoded"),
        };
        let place = format!("texture {}", quoted(&model.textures[*texture].name));
        let what = format!("a picture cannot be shown: {reason}");
        add(findings, Finding::new(FindingKind::Damaged, place, what));
    }
    let known = Known {
        pictures: known,
        with_opacity,
        lightness: pictures.iter().map(|it| it.lightness).collect(),
    };
    (pictures, known)
}

pub(crate) fn is_tga(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".tga")
}

/// Takes what a picture needs, for so many kinds, from the memory that is left. `size` is the one of
/// its file. None, and nothing is taken, when there is not enough.
pub(crate) fn take(left: &mut u64, header: &Header, size: u64, kinds: usize) -> Option<()> {
    let memory = header.memory().saturating_mul(kinds as u64);
    *left = left.checked_sub(memory.saturating_add(size))?;
    Some(())
}

enum Refused {
    Missing,
    Because(String),
}

/// The file of a picture, whose size is known and accepted.
struct File {
    bytes: Arc<Vec<u8>>,
    header: Header,
    /// None when it is in the model, and nobody says from which file.
    source: Option<Source>,
    /// What was made from it for another model. Its bytes are not read then.
    made: Option<Vec<Arc<Packed>>>,
}

impl File {
    fn open(
        (folder, decoded): (&Folder, &Decoded),
        (texture, inside): (&Texture, Option<(&Inside, SystemTime)>),
        kinds: &[Kind],
        largest: u64,
        left: &mut u64,
    ) -> Result<Self, Refused> {
        // The same ones are refused whether they were decoded before or not.
        let mut takes = |header: &Header, size: u64| {
            let taken = take(left, header, size, kinds.len());
            taken.ok_or_else(|| {
                let (width, height) = (header.width, header.height);
                Refused::Because(format!(
                    "its {} x {} pixels are more than the memory allowed",
                    grouped(width.into()),
                    grouped(height.into())
                ))
            })
        };
        let again = match (&texture.source, inside) {
            (TextureSource::File(path), _) => decoded.find(folder, path, kinds, largest),
            (TextureSource::Embedded(_), Some((inside, _))) => decoded.find_inside(inside, kinds),
            (TextureSource::Embedded(_) | TextureSource::Missing(_), _) => None,
        };
        if let Some(again) = again {
            takes(&again.header, again.size)?;
            return Ok(Self {
                bytes: Arc::default(),
                header: again.header,
                source: None,
                made: Some(again.made),
            });
        }
        let (bytes, tga, source) = match &texture.source {
            TextureSource::Missing(_) => return Err(Refused::Missing),
            TextureSource::Embedded(bytes) => {
                let size = bytes.len() as u64;
                let source = inside.and_then(|(inside, began)| Source::inside(inside, began, size));
                (bytes.clone(), is_tga(&texture.name), source)
            }
            TextureSource::File(path) => {
                let refused = |error: FolderError| Refused::Because(error.to_string());
                let file = folder.locate(path).map_err(refused)?;
                let began = SystemTime::now();
                let bytes = folder.read(&file, largest).map_err(refused)?;
                let source = Source::of_file(file, began, bytes.len() as u64);
                let tga = is_tga(&path.to_string_lossy());
                (Arc::new(bytes), tga, Some(source))
            }
        };
        let header = pixels::header(&bytes, tga).map_err(Refused::Because)?;
        takes(&header, bytes.len() as u64)?;
        Ok(Self {
            bytes,
            header,
            source,
            made: None,
        })
    }

    fn decode(
        &self,
        kinds: &[Kind],
        longest: u32,
        decoded: &Decoded,
    ) -> Result<Vec<Arc<Packed>>, String> {
        if let Some(made) = &self.made {
            return Ok(made.clone());
        }
        decoded.decodes();
        let rgba = pixels::decode(&self.bytes, &self.header)?;
        let make = |&kind: &Kind| {
            let file = InFile {
                bytes: self.bytes.clone(),
                header: self.header,
                longest,
            };
            Arc::new(Packed::of(file, rgba.clone(), kind))
        };
        let made: Vec<_> = kinds.iter().map(make).collect();
        if let Some(source) = &self.source {
            decoded.keep(source.clone(), self.header, &made);
        }
        Ok(made)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kassets_core::Reading;
    use kassets_core::glam::{Affine2, Vec2Swizzles, Vec4};
    use kassets_core::model::Mesh;
    use kassets_core::sizes::Correction;

    fn map(texture: usize) -> Map {
        Map {
            texture,
            channel: Channel::Rgb,
            uv_set: 0,
            uv_transform: Affine2::IDENTITY,
            wrap: [Wrap::Repeat; 2],
        }
    }

    /// A square of one metre that faces +Z, its picture upright.
    fn square() -> Surface {
        Surface {
            material: Some(0),
            positions: vec![Vec3::ZERO, Vec3::X, Vec3::new(1.0, 1.0, 0.0), Vec3::Y],
            normals: vec![Vec3::Z; 4],
            tangents: Vec::new(),
            uv_sets: vec![vec![Vec2::Y, Vec2::ONE, Vec2::X, Vec2::ZERO]],
            colours: Vec::new(),
            triangles: vec![[0, 1, 2], [0, 2, 3]],
        }
    }

    fn model(material: Material, sources: Vec<TextureSource>) -> Model {
        let texture = |(index, source)| Texture {
            found: None,
            name: format!("picture {index}"),
            source,
        };
        Model {
            parts: vec![Part {
                name: "square".to_owned(),
                rank: 1,
                parent: None,
                local: Mat4::IDENTITY,
                world: Mat4::IDENTITY,
                mesh: Some(0),
                volume: None,
            }],
            meshes: vec![Mesh {
                name: String::new(),
                surfaces: vec![square()],
            }],
            materials: vec![material],
            textures: sources.into_iter().enumerate().map(texture).collect(),
            ..Model::default()
        }
    }

    fn prepare(model: &Model, limits: &Limits) -> Prepared {
        let home = tempfile::tempdir().unwrap();
        Prepared::new(&Folder::open(home.path()).unwrap(), model, limits)
    }

    #[test]
    fn a_tangent_follows_the_picture_and_its_side_goes_up() {
        let shape = Shape::new(&square(), Some(&map(0)));
        assert_eq!((shape.vertices.len(), shape.triangles.len()), (4, 2));
        for vertex in &shape.vertices {
            let tangent = Vec4::from_slice(&vertex[6..10]);
            assert!((tangent.truncate() - Vec3::X).length() < 1e-5, "{tangent}");
            let up = Vec3::Z.cross(tangent.truncate()) * tangent.w;
            assert!((up - Vec3::Y).length() < 1e-5, "{tangent}");
        }
        // Without a normal map nothing is computed.
        let shape = Shape::new(&square(), None);
        assert!(shape.vertices.iter().all(|v| v[6..10] == [0.0; 4]));
    }

    #[test]
    fn a_length_is_measured_on_coordinates_that_are_even() {
        let of_square = |change: fn(Vec2) -> Vec2, size: Vec3| {
            let mut surface = square();
            surface.uv_sets[0] = surface.uv_sets[0].iter().map(|uv| change(*uv)).collect();
            let shape = Shape::new(&surface, None);
            measured(&shape, &MapValues::NONE, Mat4::from_scale(size))
        };
        let near = |found: Coordinates, wanted: f32| match found {
            Coordinates::Even(length) => assert!((length - wanted).abs() < 1e-5, "{length}"),
            _ => panic!("{found:?}"),
        };
        near(of_square(|uv| uv, Vec3::ONE), 1.0);
        near(of_square(|uv| uv * 4.0, Vec3::splat(2.0)), 0.5);
        // Turned and mirrored.
        near(
            of_square(|uv| uv.yx() * 2.0, Vec3::new(-1.0, 1.0, 1.0)),
            0.5,
        );
        let stretched = of_square(|uv| uv * Vec2::new(2.0, 1.0), Vec3::ONE);
        assert_eq!(stretched, Coordinates::Uneven);
        // The part is stretched, and its coordinates make up for it.
        near(
            of_square(|uv| uv * Vec2::new(3.0, 1.0), Vec3::new(3.0, 1.0, 1.0)),
            1.0,
        );
        let at_one_point = of_square(|_| Vec2::ONE, Vec3::ONE);
        assert_eq!(at_one_point, Coordinates::None);
        let mut without = square();
        without.uv_sets.clear();
        let shape = Shape::new(&without, None);
        let found = measured(&shape, &MapValues::NONE, Mat4::IDENTITY);
        assert_eq!(found, Coordinates::None);
    }

    /// The length of a pattern is said in metres: those of the corrected model.
    #[test]
    fn a_variant_and_a_trial_hold_on_a_corrected_model() {
        let reading = Reading {
            model: model(Material::default(), Vec::new()),
            findings: Vec::new(),
        };
        let correction = Correction {
            factor: 0.01,
            place: "./".to_owned(),
        };
        let as_said = prepare(&reading.model, &Limits::default());
        assert_eq!(as_said.pieces[0].coordinates, Coordinates::Even(1.0));
        let (reading, _) = reading.corrected(Ok(Some(correction)));
        let corrected = prepare(&reading.model, &Limits::default());
        match corrected.pieces[0].coordinates {
            Coordinates::Even(length) => assert!((length - 0.01).abs() < 1e-6, "{length}"),
            found => panic!("{found:?}"),
        }
        // Without coordinates, the picture is laid by the places in metres.
        assert!((corrected.pieces[0].corners[7].x - 0.01).abs() < 1e-6);
    }

    #[test]
    fn a_picture_that_fails_is_reported_and_seen() {
        let material = Material {
            base_color_map: Some(map(0)),
            roughness_map: Some(map(1)),
            normal_map: Some(map(2)),
            ..Material::default()
        };
        let sources = vec![
            TextureSource::Embedded(b"not a picture".to_vec().into()),
            TextureSource::Embedded(b"nor this one".to_vec().into()),
            TextureSource::Missing("gone.png".to_owned()),
        ];
        let prepared = prepare(&model(material, sources), &Limits::default());
        let look = &prepared.materials[0];
        assert_eq!(look.pictures[0].0, CHECKER);
        assert_eq!(look.pictures[3].0, WHITE);
        assert_eq!(look.pictures[4].0, FLAT_NORMAL);
        // The missing one was reported by the reader of the model.
        assert_eq!(prepared.findings.len(), 1, "{:?}", prepared.findings);
        let finding = &prepared.findings[0];
        assert_eq!(finding.kind, FindingKind::Damaged);
        assert_eq!(finding.place, "texture \"picture 0\"");
        assert_eq!(finding.count, 2);
    }

    #[test]
    fn an_image_that_unpacks_to_a_huge_size_is_refused() {
        // Too many pixels, then few enough but on one line.
        for (width, height) in [(30_000, 30_000), (1, 100_000_000)] {
            // The head of a PNG, with almost nothing behind it.
            let mut bytes = Vec::new();
            let encoder = png::Encoder::new(&mut bytes, width, height);
            let mut writer = encoder.write_header().unwrap();
            writer.write_chunk(png::chunk::IDAT, &[0; 8]).unwrap();
            drop(writer);
            let material = Material {
                base_color_map: Some(map(0)),
                ..Material::default()
            };
            let model = model(material, vec![TextureSource::Embedded(bytes.into())]);
            let prepared = prepare(&model, &Limits::default());
            assert_eq!(prepared.findings.len(), 1);
            let what = &prepared.findings[0].what;
            let [width, height] = [width, height].map(|it| grouped(it.into()));
            let size = format!("its {width} x {height} pixels are more than");
            assert!(what.contains(&size), "{what}");
            assert_eq!(prepared.materials[0].pictures[0].0, CHECKER);
        }
    }

    #[test]
    fn a_flat_or_mirrored_part_keeps_its_normals() {
        let place = |world| {
            place(&Part {
                name: String::new(),
                rank: 1,
                parent: None,
                local: world,
                world,
                mesh: None,
                volume: None,
            })
        };
        let normal = |place: [f32; PLACE_FLOATS], n: Vec3| {
            let row = |at: usize| Vec3::from_slice(&place[at..]).dot(n);
            Vec3::new(row(12), row(16), row(20)).normalize()
        };
        let mirrored = place(Mat4::from_scale(Vec3::new(-2.0, 1.0, 1.0)));
        assert_eq!(mirrored[15], -1.0);
        assert!((normal(mirrored, Vec3::X) - Vec3::NEG_X).length() < 1e-5);
        assert!((normal(mirrored, Vec3::Z) - Vec3::Z).length() < 1e-5);
        let flat = place(Mat4::from_scale(Vec3::new(1.0, 1.0, 0.0)));
        assert!((normal(flat, Vec3::Z) - Vec3::Z).length() < 1e-5);
    }
}
