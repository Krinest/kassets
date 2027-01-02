//! A model on the graphics card.

use std::cell::{Cell, RefCell};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use kassets_core::changes::{LayerLook, Worn};
use kassets_core::coordinates::Coordinates;
use kassets_core::glam::Vec3;
use kassets_core::model::{Bounds, Wrap};
use kassets_core::solids::grouped;
use kassets_core::{Finding, FindingKind};
use wgpu::util::DeviceExt;

use crate::broken::{Pieces, WHOLE_CORNERS};
use crate::camera;
use crate::draft::Draft;
use crate::drawn::{self, Groups};
use crate::gpu::with_memory;
use crate::layers::Layered;
use crate::lighting::{self, Lighting};
use crate::near::{self, Slot};
use crate::offscreen::extent;
use crate::packed::{Packed, at_once, pixels_of};
use crate::pipelines::{COLOURS_FORMAT, Layouts};
use crate::pixels::{Kind, Pixels};
use crate::posed::{Moment, Posed};
use crate::prepared::{
    self, FIRST_FACE, LENGTH, Look, LookKind, LookValues, PLACE_FLOATS, Prepared, ROLES, Tree,
    VERTEX_FLOATS, told,
};
use crate::renderer::Common;
use crate::sending::{Steps, Stop, wait};
use crate::wardrobe::{Dressed, Outfit};
use crate::wearing::{Change, Changed};
use crate::{Error, PieceKey};

/// The angles a texture is read from at most, when it is seen almost from its side.
const ANISOTROPY: u16 = 8;

/// A model that a [`Renderer`](crate::Renderer) has on its device.
pub struct Scene {
    /// The one of the [`Prepared`] it was made from.
    pub id: u64,
    pub(crate) pieces: Vec<Piece>,
    /// Shared with the scenes made from the same shapes.
    pub(crate) shapes: Vec<Option<Arc<Shape>>>,
    pub(crate) materials: Vec<Material>,
    /// Those of the model.
    pub(crate) pictures: Vec<Arc<OnCard>>,
    /// What it was made from, for the masks of its layers.
    pub(crate) geometry: near::Lent,
    /// Those masks, once a layer has needed them.
    pub(crate) near: Option<Arc<Slot>>,
    /// The moment of a movement they were looked for at. None at rest.
    pub(crate) masks_at: Option<Moment>,
    /// Whether `memory` has them.
    pub(crate) counts_near: bool,
    /// What came of its textures the last time, and of which arrivals. None when they changed since.
    pub(crate) dressed: Option<(u64, Dressed)>,
    /// Where each piece is, in the same order.
    pub(crate) places: wgpu::Buffer,
    /// Where each part is in the model, and who holds it: a movement starts from there.
    pub(crate) rest: Arc<Vec<[f32; PLACE_FLOATS]>>,
    pub(crate) tree: Arc<Tree>,
    /// The box around the model as it is made.
    pub(crate) bounds: Option<Bounds>,
    /// For a model in its pieces, what draws them and where they go: see [`Self::break_up`].
    pub(crate) apart: Option<Pieces>,
    /// The moment of a movement it shows, or what a hand moved, if any: see [`Self::pose`] and
    /// [`Self::place`].
    pub(crate) posed: Option<Posed>,
    /// The pieces whose shadows are drawn, in the order of the maps: see [`lighting::casters`].
    pub(crate) casters: Vec<u32>,
    /// The same on the card.
    pub(crate) casters_buffer: wgpu::Buffer,
    /// All its pieces, in the order that a picture draws them: see [`drawn::order`].
    pub(crate) order: Vec<u32>,
    /// Of each piece that is drawn at once with pieces of other shapes, the number its draws give: see
    /// [`BY_VERTEX`].
    pub(crate) by_vertex: Vec<Option<u32>>,
    /// What a picture draws at once, while nothing but the camera changes: see [`Self::forget_groups`].
    pub(crate) groups: RefCell<Option<Groups>>,
    /// Of those that a picture draws together, the ones in sight: written for each picture.
    pub(crate) numbers_in_sight: wgpu::Buffer,
    /// The draws of these, where the card can be asked for several at once: see `renderer::write_asks`.
    pub(crate) asks_in_sight: wgpu::Buffer,
    /// Where the pieces are, for them, with where the vertices of their shapes start in their rooms: one for
    /// each list of [`Pieces::corner_lists`], else one.
    pub(crate) places_groups: Vec<wgpu::BindGroup>,
    /// What each of them has in place of what its material says.
    pub(crate) changed: Changed,
    /// The ball around the model.
    pub(crate) center: Vec3,
    pub(crate) radius: f32,
    /// Its lowest point. A picture may give it another ground: see [`Self::stand_on`].
    pub(crate) ground: f32,
    pub(crate) lighting: Lighting,
    /// Over the picture.
    pub(crate) draft: Option<Draft>,
    /// See [`Self::hold`].
    pub(crate) is_held: bool,
    /// The draws of its pieces that were asked for and their triangles, its light left out: see
    /// [`Took`](crate::Took).
    pub(crate) asked: Cell<[usize; 2]>,
    /// Whether each piece is drawn alone, in sight or not.
    #[cfg(test)]
    pub(crate) alone: Cell<bool>,
    /// Whether the draws are asked one after the other, as on a card that cannot ask for several at once.
    #[cfg(test)]
    pub(crate) one_by_one: Cell<bool>,
    /// How many times what a picture draws at once was chosen and put in order anew.
    #[cfg(test)]
    pub(crate) sorted: Cell<usize>,
    /// The boxes that were looked at to find what is in sight.
    #[cfg(test)]
    pub(crate) looked: Cell<usize>,
    device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    /// The bytes it takes on the card.
    pub memory: u64,
    /// What this device could not take as it is.
    pub findings: Vec<Finding>,
}

/// A picture of a model on the card, as long as a scene has it.
pub(crate) struct OnCard {
    pub view: wgpu::TextureView,
    pub memory: u64,
}

/// What some scenes have on the card, the pictures or the shapes, by what it was sent from: the next
/// scene does not send it again. Nothing is held here.
pub(crate) struct Sent<F, T> {
    /// By where what it was sent from is: no other can be there as long as it is known here.
    all: HashMap<usize, (Weak<F>, Weak<T>)>,
    /// How many were sent since the start.
    #[cfg(test)]
    pub count: usize,
}

impl<F, T> Default for Sent<F, T> {
    fn default() -> Self {
        Self {
            all: HashMap::new(),
            #[cfg(test)]
            count: 0,
        }
    }
}

impl<F, T> Sent<F, T> {
    fn find(&self, from: &Arc<F>) -> Option<Arc<T>> {
        let (_, sent) = self.all.get(&at(from))?;
        sent.upgrade()
    }

    fn keep(&mut self, new: Vec<(Weak<F>, Weak<T>)>) {
        #[cfg(test)]
        {
            self.count += new.len();
        }
        (self.all).retain(|_, (from, sent)| from.strong_count() > 0 && sent.strong_count() > 0);
        let new = new
            .into_iter()
            .map(|(from, sent)| (Weak::as_ptr(&from) as usize, (from, sent)));
        self.all.extend(new);
    }

    /// How many are there.
    #[cfg(test)]
    pub fn there(&self) -> usize {
        let there = self.all.values();
        there.filter(|(_, sent)| sent.strong_count() > 0).count()
    }
}

pub(crate) struct Piece {
    /// Its own, among the pieces of the scene.
    pub index: u32,
    /// What it is in the model, whatever it is drawn with.
    pub key: PieceKey,
    pub shape: usize,
    pub material: usize,
    pub corners: [Vec3; 8],
    pub center: Vec3,
    pub mirrored: bool,
    /// The lowest corner of the box around its shape, and the highest, in the space of its part.
    pub around: [Vec3; 2],
    pub coordinates: Coordinates,
    /// The rank of its first triangle among those of the model, as its place on the card says it.
    pub first_face: f32,
    /// The texture it should wear, and the one it is drawn with until that one is there.
    pub asked: Option<Worn>,
    pub worn: Option<Arc<Outfit>>,
    /// The same for its layers.
    pub asked_layers: Arc<[LayerLook]>,
    pub layered: Option<Arc<Layered>>,
    /// For a piece of a zone, what it is over and how much of it there is at each of its vertices.
    pub over: Option<Over>,
    /// See [`crate::prepared::Piece::instead_of`].
    pub instead_of: Option<PieceKey>,
    /// Then nothing of it is there, neither its shadow nor a place to click.
    pub is_hidden: bool,
    /// The same, when a hand took it away.
    pub is_gone: bool,
}

impl Piece {
    pub fn is_shown(&self) -> bool {
        !self.is_hidden && !self.is_gone
    }
}

/// See [`crate::prepared::Over`].
pub(crate) struct Over {
    pub piece: usize,
    pub triangles: Arc<Vec<u32>>,
    pub weights: wgpu::Buffer,
}

/// A shape on the card, in a room that it may share with others.
pub(crate) struct Shape {
    pub room: Arc<Room>,
    /// The first of its vertices in the room, and of its indexes, which count from the start of the room:
    /// shapes that follow each other there can be drawn in one draw.
    pub first_vertex: u32,
    pub first_index: u32,
    pub vertex_count: u32,
    /// Of its indexes.
    pub count: u32,
    /// The bytes of both.
    pub memory: u64,
}

/// Buffers that the shapes of a renderer share, so that a draw of a shape after another one of the same
/// room binds nothing. It goes with the last of its shapes, and what one gives back is taken by the next.
pub(crate) struct Room {
    pub vertices: wgpu::Buffer,
    pub triangles: wgpu::Buffer,
    /// What is free, in vertices and in indexes, in their order.
    free: Mutex<[Vec<Range<u32>>; 2]>,
}

/// The bytes of a vertex.
const VERTEX_BYTES: u64 = (VERTEX_FLOATS * 4) as u64;
/// Those of an index.
const INDEX_BYTES: u64 = 4;

/// The indexes of a shape that are counted from the start of its room at once, as it is sent.
const INDEXES_AT_ONCE: usize = 1 << 16;

/// A number of an instance with this bit draws, at once, pieces that are each the only one of their shape:
/// the rest of it is where the pieces of the vertices of their room start among the firsts of the pieces.
/// The same as in `together.wgsl`.
pub(crate) const BY_VERTEX: u32 = 1 << 31;

/// The corners that a room holds at most, 16 MiB of them. A room is kept whole for as long as one shape
/// of it is, and the shapes of the next model fill the holes of the last: the larger the rooms, the more a
/// small shape that stays keeps of a model that is gone. A model of some millions of triangles has a
/// dozen of them, and draws with as many changes of buffers. A shape that is larger has a room of its own.
const ROOM_VERTICES: u64 = (16 << 20) / VERTEX_BYTES;
/// The indexes that go with them, as a closed mesh has: two triangles for each corner.
const ROOM_INDEXES: u64 = ROOM_VERTICES * 6;

impl Shape {
    pub fn vertices(&self) -> wgpu::BufferSlice<'_> {
        let first = u64::from(self.first_vertex) * VERTEX_BYTES;
        let end = first + u64::from(self.vertex_count) * VERTEX_BYTES;
        self.room.vertices.slice(first..end)
    }

    pub fn triangles(&self) -> wgpu::BufferSlice<'_> {
        let first = u64::from(self.first_index) * INDEX_BYTES;
        let end = first + u64::from(self.count) * INDEX_BYTES;
        self.room.triangles.slice(first..end)
    }

    /// Its indexes in the room.
    pub fn indexes(&self) -> Range<u32> {
        self.first_index..self.first_index + self.count
    }
}

impl Drop for Shape {
    fn drop(&mut self) {
        let vertices = self.first_vertex..self.first_vertex + self.vertex_count;
        self.room.give_back([vertices, self.indexes()]);
    }
}

impl Room {
    /// Room for so many vertices and indexes.
    fn new(device: &wgpu::Device, [vertices, indexes]: [u32; 2]) -> Self {
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                // Read by the shader too, for some layers.
                usage: usage | wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Self {
            vertices: buffer(
                "vertices",
                u64::from(vertices) * VERTEX_BYTES,
                wgpu::BufferUsages::VERTEX,
            ),
            triangles: buffer(
                "triangles",
                u64::from(indexes) * INDEX_BYTES,
                wgpu::BufferUsages::INDEX,
            ),
            free: Mutex::new([vertices, indexes].map(|all| std::iter::once(0..all).collect())),
        }
    }

    /// Whether less than a quarter of it is in use.
    fn is_sparse(&self) -> bool {
        let free = self.free.lock().unwrap_or_else(PoisonError::into_inner);
        let sizes = [
            self.vertices.size() / VERTEX_BYTES,
            self.triangles.size() / INDEX_BYTES,
        ];
        let in_use = |at: usize| {
            let free: u64 = free[at]
                .iter()
                .map(|free| u64::from(free.end - free.start))
                .sum();
            sizes[at] - free
        };
        (0..2).all(|at| in_use(at) * 4 < sizes[at])
    }

    /// Takes room for so many vertices and indexes, if there is.
    fn take(self: &Arc<Self>, counts: [u32; 2]) -> Option<Shape> {
        let mut free = self.free.lock().unwrap_or_else(PoisonError::into_inner);
        let [vertices, indexes] = &mut *free;
        let first_vertex = take(vertices, counts[0])?;
        let Some(first_index) = take(indexes, counts[1]) else {
            give(vertices, first_vertex..first_vertex + counts[0]);
            return None;
        };
        Some(Shape {
            room: self.clone(),
            first_vertex,
            first_index,
            vertex_count: counts[0],
            count: counts[1],
            memory: u64::from(counts[0]) * VERTEX_BYTES + u64::from(counts[1]) * INDEX_BYTES,
        })
    }

    fn give_back(&self, [vertices, indexes]: [Range<u32>; 2]) {
        // Nothing that can panic is done while it is held.
        let mut free = self.free.lock().unwrap_or_else(PoisonError::into_inner);
        give(&mut free[0], vertices);
        give(&mut free[1], indexes);
    }
}

/// The first of so many that are free, taken.
fn take(free: &mut Vec<Range<u32>>, count: u32) -> Option<u32> {
    let at = free.iter().position(|it| it.end - it.start >= count)?;
    let first = free[at].start;
    free[at].start += count;
    if free[at].is_empty() {
        free.remove(at);
    }
    Some(first)
}

/// Those are free again, with those beside them.
fn give(free: &mut Vec<Range<u32>>, given: Range<u32>) {
    if given.is_empty() {
        return;
    }
    let at = free.partition_point(|it| it.start < given.start);
    free.insert(at, given);
    if free
        .get(at + 1)
        .is_some_and(|next| next.start == free[at].end)
    {
        free[at].end = free.remove(at + 1).end;
    }
    if at > 0 && free[at - 1].end == free[at].start {
        free[at - 1].end = free.remove(at).end;
    }
}

/// The shapes of the scenes whose memory was counted: see [`Scene::memory_beside`].
#[derive(Default)]
pub struct Counted(HashSet<usize>);

/// Where a value that an [`Arc`] holds is.
fn at<T>(held: &Arc<T>) -> usize {
    Arc::as_ptr(held) as usize
}

pub(crate) struct Material {
    pub values: wgpu::BindGroup,
    /// What it was made from.
    pub look: Look,
    pub kind: LookKind,
    pub double_sided: bool,
}

/// A sampler for each way to go past the edges.
pub(crate) struct Samplers(Vec<wgpu::Sampler>);

const WRAPS: [Wrap; 3] = [Wrap::Repeat, Wrap::Mirror, Wrap::Clamp];

impl Samplers {
    pub fn new(device: &wgpu::Device) -> Self {
        let mode = |wrap| match wrap {
            Wrap::Repeat => wgpu::AddressMode::Repeat,
            Wrap::Mirror => wgpu::AddressMode::MirrorRepeat,
            Wrap::Clamp => wgpu::AddressMode::ClampToEdge,
        };
        // Lavapipe (Mesa 23.2) reads some pixels far from their place when it does this between two
        // levels: specks of a wrong colour. Later ones (25.2) leave it out by themselves.
        let anisotropy = match device.adapter_info().device_type {
            wgpu::DeviceType::Cpu => 1,
            _ => ANISOTROPY,
        };
        let pairs = WRAPS.iter().flat_map(|&u| WRAPS.map(|v| (u, v)));
        let sampler = |(u, v)| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("texture"),
                address_mode_u: mode(u),
                address_mode_v: mode(v),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: anisotropy,
                ..Default::default()
            })
        };
        Self(pairs.map(sampler).collect())
    }

    pub fn get(&self, wrap: [Wrap; 2]) -> &wgpu::Sampler {
        let [u, v] = wrap.map(|wrap| match wrap {
            Wrap::Repeat => 0,
            Wrap::Mirror => 1,
            Wrap::Clamp => 2,
        });
        &self.0[u * WRAPS.len() + v]
    }
}

impl Scene {
    pub(crate) fn new(
        common: &Common,
        prepared: &Prepared,
        map_side: u32,
        still_wanted: &dyn Fn() -> bool,
    ) -> Result<Self, Stop> {
        let Common { device, queue, .. } = common;
        let (layouts, samplers) = (&common.layouts, &common.samplers);
        let limits = device.limits();
        let mut findings = Vec::new();
        let (casters, draws) = lighting::casters(prepared);
        let (triangles, most) = (prepared.triangles_drawn(), common.triangles_an_image);
        let few = lighting::few(triangles, draws, most);
        let kept = lighting::kept(few, triangles, draws, most);
        let mut memory = lighting::memory(map_side, common.shadows.ground, few, kept);
        let count = prepared.pieces.len();
        let changes = vec![Change::NONE; count.max(1)];
        let changes_size = size_of_val(changes.as_slice()) as u64;
        // The maps of the light read the places too.
        let places_size = (count * PLACE_FLOATS * 4) as u64;
        if places_size > limits.max_buffer_size
            || places_size.max(changes_size) > limits.max_storage_buffer_binding_size
        {
            return Err(Error::Memory(format!("{} pieces", grouped(count as u64))).into());
        }
        let places = prepared.pieces.iter();
        let mut faces = 0;
        let places: Vec<_> = places
            .map(|piece| {
                let mut place = prepared.places[piece.key.part];
                place[LENGTH] = told(piece.coordinates);
                // Exact as far as there are masks.
                place[FIRST_FACE] = faces as f32;
                faces += prepared.shapes[piece.shape].triangles.len();
                place
            })
            .collect();
        let first_faces: Vec<f32> = places.iter().map(|place| place[FIRST_FACE]).collect();
        // A model without pieces has one all the same: the maps read them.
        let none = [0_u8; PLACE_FLOATS * 4];
        let places: &[u8] = if places.is_empty() {
            &none
        } else {
            bytemuck::cast_slice(&places)
        };
        let mut steps = Steps::new(device, queue, still_wanted)?;
        let longest = limits.max_texture_dimension_2d;
        let mut there = Vec::with_capacity(prepared.pictures.len());
        for picture in &prepared.pictures {
            let (first, (width, height)) = picture.first_level(longest);
            if first > 0 {
                findings.push(reduced(format!(
                    "a picture of {} x {} is too large for this graphics card: it is shown at \
                     {} x {}",
                    grouped(picture.width.into()),
                    grouped(picture.height.into()),
                    grouped(width.into()),
                    grouped(height.into())
                )));
            }
            there.push(common.sent().find(picture));
        }
        let missing: Vec<usize> = (0..there.len()).filter(|at| there[*at].is_none()).collect();
        let mut new = Vec::new();
        // A few at a time: they may have to be decoded again, and are only held until they are sent.
        for some in missing.chunks(at_once()) {
            let packed: Vec<&Packed> = some.iter().map(|at| &*prepared.pictures[*at]).collect();
            for (at, pixels) in some.iter().zip(pixels_of(&packed, still_wanted)?) {
                let first = pixels.first_level(longest);
                let (view, memory) = send(device, &mut steps, &pixels, first)?;
                let sent = Arc::new(OnCard { view, memory });
                let from = Arc::downgrade(&prepared.pictures[*at]);
                new.push((from, Arc::downgrade(&sent)));
                there[*at] = Some(sent);
            }
        }
        let pictures: Vec<Arc<OnCard>> = there.into_iter().flatten().collect();
        memory += pictures.iter().map(|picture| picture.memory).sum::<u64>();
        let materials = with_memory(device, || {
            let looks = prepared.materials.iter();
            looks
                .map(|look| {
                    let own = look.pictures.each_ref();
                    let maps =
                        own.map(|(picture, wrap)| (&pictures[*picture].view, samplers.get(*wrap)));
                    Material {
                        values: material(device, layouts, &look.values, maps),
                        look: look.clone(),
                        kind: look.kind,
                        double_sided: look.double_sided,
                    }
                })
                .collect()
        })?;
        // Those that another scene has are not sent again, nor those that this one has twice.
        let mut found: Vec<_> = {
            let sent = common.shapes();
            prepared
                .shapes
                .iter()
                .map(|shape| sent.find(shape))
                .collect()
        };
        let order = drawn::order(prepared);
        let mut here: HashMap<usize, Option<Arc<Shape>>> = HashMap::new();
        let mut missing = Vec::new();
        // In the order they are drawn in: those that follow each other in a room are drawn at once.
        let first_drawn = order.iter().map(|at| prepared.pieces[*at as usize].shape);
        for at_shape in first_drawn.chain(0..prepared.shapes.len()) {
            let (shape, found) = (&prepared.shapes[at_shape], found[at_shape].take());
            if let Entry::Vacant(entry) = here.entry(at(shape)) {
                if found.is_none() {
                    missing.push(shape);
                }
                entry.insert(found);
            }
        }
        let mut new_shapes = Vec::new();
        let sent = send_shapes(common, &mut steps, &missing, &mut findings)?;
        for (shape, sent) in missing.into_iter().zip(sent) {
            if let Some(sent) = &sent {
                new_shapes.push((Arc::downgrade(shape), Arc::downgrade(sent)));
            }
            here.insert(at(shape), sent);
        }
        let shapes: Vec<_> = prepared
            .shapes
            .iter()
            .map(|shape| here[&at(shape)].clone())
            .collect();
        memory += here
            .values()
            .flatten()
            .map(|shape| shape.memory)
            .sum::<u64>();
        let mut over = Vec::with_capacity(prepared.pieces.len());
        for piece in &prepared.pieces {
            let Some(own) = &piece.over else {
                over.push(None);
                continue;
            };
            let weights: &[u8] = bytemuck::cast_slice(&own.weights);
            memory += weights.len() as u64;
            let vertex = wgpu::BufferUsages::VERTEX;
            over.push(Some(Over {
                piece: own.piece,
                triangles: own.triangles.clone(),
                weights: filled(device, &mut steps, "zone", weights, vertex)?,
            }));
        }
        let apart = match &prepared.apart {
            Some(apart) => {
                let pieces = Pieces::new(common, &mut steps, apart, &prepared.shapes)?;
                memory += pieces.memory;
                Some(pieces)
            }
            None => None,
        };
        let colours = match colours(prepared, limits.max_texture_dimension_2d) {
            Ok(None) => None,
            Ok(Some((width, words))) => {
                let size = (width, words.len() as u32 / width);
                let texture = with_memory(device, || {
                    device.create_texture(&wgpu::TextureDescriptor {
                        label: Some("colours of the corners"),
                        size: extent(size.0, size.1),
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: COLOURS_FORMAT,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    })
                })?;
                let bytes: &[u8] = bytemuck::cast_slice(&words);
                steps.level(&texture, (0, 0), size, bytes)?;
                memory += bytes.len() as u64;
                Some(texture.create_view(&Default::default()))
            }
            Err(what) => {
                findings.push(reduced(what));
                None
            }
        };
        // The same: a buffer is never empty.
        let one = [0_u8; 4];
        let casters_bytes: &[u8] = if casters.is_empty() {
            &one
        } else {
            bytemuck::cast_slice(&casters)
        };
        memory += (places.len() + casters_bytes.len()) as u64 + changes_size;
        let vertex = wgpu::BufferUsages::VERTEX;
        let storage = wgpu::BufferUsages::STORAGE;
        let places = filled(device, &mut steps, "places", places, vertex | storage)?;
        let casters_buffer = filled(device, &mut steps, "casters", casters_bytes, vertex)?;
        let numbers_in_sight = with_memory(device, || {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pieces in sight"),
                // The same: never empty.
                size: count.max(1) as u64 * 4,
                usage: vertex | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        })?;
        memory += numbers_in_sight.size();
        let asks_in_sight = with_memory(device, || {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("draws in sight"),
                // The same: never empty. No more draws than pieces.
                size: count.max(1) as u64 * size_of::<wgpu::util::DrawIndexedIndirectArgs>() as u64,
                usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        })?;
        memory += asks_in_sight.size();
        let bytes: &[u8] = bytemuck::cast_slice(&changes);
        let buffer = filled(device, &mut steps, "changes", bytes, storage)?;
        let corners_of = |shape| {
            let own = apart.as_ref();
            own.map_or((0, WHOLE_CORNERS), |own| own.corners_of(shape))
        };
        // Of each piece, where the vertices of its shape start in its room, and its corners in their list: see
        // `together.wgsl`. The same: never empty.
        let mut firsts: Vec<[u32; 2]> = prepared
            .pieces
            .iter()
            .map(|piece| {
                let shape = shapes[piece.shape].as_ref();
                [
                    shape.map_or(0, |shape| shape.first_vertex),
                    corners_of(piece.shape).1,
                ]
            })
            .collect();
        if firsts.is_empty() {
            firsts.push([0; 2]);
        }
        let mut firsts = firsts.as_flattened().to_vec();
        let by_vertex = by_vertex(prepared, &shapes, &mut firsts, &limits);
        let firsts: &[u8] = bytemuck::cast_slice(&firsts);
        let no_corners = [0_u8; 16];
        memory += (firsts.len() + no_corners.len()) as u64;
        let firsts = filled(device, &mut steps, "firsts", firsts, storage)?;
        let no_corners = filled(device, &mut steps, "no corners", &no_corners, storage)?;
        steps.go()?;
        // Not before: another scene would be drawn without them.
        common.sent().keep(new);
        common.shapes().keep(new_shapes);
        let colours = colours.as_ref().unwrap_or(&common.no_colours);
        let lighting = with_memory(device, || {
            let maps = [few, kept];
            Lighting::new(common, map_side, maps, [&buffer, &places], colours)
        })?;
        let pieces = (0..).zip(&prepared.pieces).zip(over).zip(first_faces);
        let pieces = pieces.map(|(((index, piece), over), first_face)| Piece {
            index,
            key: piece.key,
            shape: piece.shape,
            material: piece.material,
            corners: piece.corners,
            center: piece.center,
            mirrored: prepared.places[piece.key.part][15] < 0.0,
            around: prepared.shapes[piece.shape].around,
            coordinates: piece.coordinates,
            first_face,
            asked: None,
            worn: None,
            asked_layers: Arc::default(),
            layered: None,
            over,
            instead_of: piece.instead_of,
            is_hidden: false,
            is_gone: false,
        });
        let lists = apart
            .as_ref()
            .map_or(std::slice::from_ref(&no_corners), |own| own.corner_lists());
        let places_groups = lists
            .iter()
            .map(|corners| {
                let resources = [&places, &firsts, corners].map(|it| it.as_entire_binding());
                bind(device, "places", &layouts.places, resources.to_vec())
            })
            .collect();
        // Of all that its pieces reach, so that the light does not move with them.
        let (center, radius, ground) = ball(prepared.bounds_apart(1.0).as_ref());
        Ok(Self {
            id: prepared.id,
            pieces: pieces.collect(),
            shapes,
            materials,
            pictures,
            geometry: near::Lent::by(prepared),
            near: None,
            masks_at: None,
            counts_near: false,
            dressed: None,
            places,
            rest: prepared.places.clone(),
            tree: prepared.tree.clone(),
            bounds: prepared.bounds,
            apart,
            posed: None,
            casters,
            casters_buffer,
            order,
            by_vertex,
            groups: RefCell::default(),
            numbers_in_sight,
            asks_in_sight,
            places_groups,
            changed: Changed::new(buffer, changes),
            center,
            radius,
            ground,
            lighting,
            draft: None,
            is_held: false,
            asked: Cell::default(),
            #[cfg(test)]
            alone: Cell::default(),
            #[cfg(test)]
            one_by_one: Cell::default(),
            #[cfg(test)]
            sorted: Cell::default(),
            #[cfg(test)]
            looked: Cell::default(),
            device: device.clone(),
            queue: queue.clone(),
            memory,
            findings,
        })
    }

    /// Says whether a hand is changing what the model is made with. What takes long then waits for it
    /// to rest: the light that a scene of [`Uploader::upload_held`](crate::Uploader::upload_held)
    /// lacks, and the masks that nobody has looked for. Whether it is not as it was: the scene has
    /// to be dressed and drawn again.
    pub fn hold(&mut self, is_held: bool) -> bool {
        let is_new = self.is_held != is_held;
        if is_new {
            self.is_held = is_held;
            self.dressed = None;
        }
        is_new
    }

    /// The bytes it takes beside the scenes that were counted before: what it shares with them is
    /// theirs. Then it is counted too.
    pub fn memory_beside(&self, counted: &mut Counted) -> u64 {
        let own = self.shapes.iter().flatten();
        let own: HashMap<usize, u64> = own.map(|shape| (at(shape), shape.memory)).collect();
        let theirs = own.iter().filter(|(shape, _)| counted.0.contains(*shape));
        let theirs: u64 = theirs.map(|(_, memory)| memory).sum();
        counted.0.extend(own.into_keys());
        self.memory - theirs
    }

    /// Whether the masks of its edges and of its hollows were looked for.
    pub fn has_masks(&self) -> bool {
        self.near.is_some()
    }

    /// Lets go of those masks, which are not of its places any more.
    pub(crate) fn forget_masks(&mut self) {
        let near = self.near.take();
        if std::mem::take(&mut self.counts_near)
            && let Some(Ok(near)) = near.as_ref().and_then(|slot| slot.get())
        {
            self.memory -= near.buffer.size();
        }
        self.masks_at = None;
    }

    pub(crate) fn pieces_shown(&self) -> impl Iterator<Item = &Piece> {
        self.pieces.iter().filter(|piece| self.is_shown(piece))
    }

    /// The triangles of a piece.
    pub(crate) fn triangles(&self, piece: &Piece) -> usize {
        let shape = self.shapes[piece.shape].as_ref();
        shape.map_or(0, |shape| shape.count as usize / 3)
    }

    /// The material of a piece, under its texture when it wears one.
    pub(crate) fn values<'a>(&'a self, piece: &'a Piece) -> &'a wgpu::BindGroup {
        let own = &self.materials[piece.material].values;
        piece.worn.as_ref().map_or(own, |outfit| &outfit.values)
    }

    /// The middle of the model, on its ground or on the one that is given.
    pub(crate) fn stands_at(&self, ground: Option<f32>) -> Vec3 {
        self.center.with_y(ground.unwrap_or(self.ground))
    }

    /// Lets go of it once the card has no more use for it. It takes time, and then the card gets its
    /// memory back here: not a thing to do in the thread of a window.
    pub fn free(self) {
        // After all that was asked with it.
        wait(&self.device, self.queue.submit([]));
    }
}

/// The middle of the ball around a model in a box, its radius, and its lowest point.
pub(crate) fn ball(bounds: Option<&Bounds>) -> (Vec3, f32, f32) {
    match bounds {
        Some(bounds) => (
            camera::center(bounds),
            (bounds.size().length() / 2.0).max(1e-6),
            bounds.min.y,
        ),
        None => (Vec3::ZERO, 1.0, 0.0),
    }
}

/// The colours of the corners of a model, as `lacking` in `material.wgsl` reads them, and the width of
/// the picture that holds them, which is no wider nor higher than `side`: where those of each piece start, or 0
/// when it has none, then two words for each vertex. None when no piece has any.
fn colours(prepared: &Prepared, side: u32) -> Result<Option<(u32, Vec<u32>)>, String> {
    let shapes = prepared.shapes.iter();
    let count: usize = shapes.map(|shape| shape.colours.len()).sum();
    if count == 0 {
        return Ok(None);
    }
    let all = prepared.pieces.len() + count * 2;
    let width = all.min(side as usize);
    let height = all.div_ceil(width);
    if height > side as usize {
        return Err(format!(
            "the colours of {} corners are too many for this graphics card: they are not shown",
            grouped(count as u64)
        ));
    }
    let mut words = vec![0; prepared.pieces.len()];
    words.reserve_exact(width * height - words.len());
    let mut starts = Vec::with_capacity(prepared.shapes.len());
    for shape in prepared.shapes.iter() {
        let is_there = !shape.colours.is_empty();
        starts.push(if is_there { words.len() as u32 } else { 0 });
        let two = |low: u16, high: u16| u32::from(low) | (u32::from(high) << 16);
        let colours = shape.colours.iter();
        words.extend(colours.flat_map(|&[r, g, b, a]| [two(r, g), two(b, a)]));
    }
    for (word, piece) in words.iter_mut().zip(&prepared.pieces) {
        *word = starts[piece.shape];
    }
    words.resize(width * height, 0);
    Ok(Some((width as u32, words)))
}

/// The shapes that a new room is made for, by their place and their counts of vertices and of indexes, and
/// all of these counts.
type NewRoom = (Vec<(usize, [u32; 2])>, [u32; 2]);

/// Those shapes on the card: where others gave room back, then in new rooms. None, and a finding, for one that
/// is too large for the card, and for one without triangles.
fn send_shapes(
    common: &Common,
    steps: &mut Steps,
    shapes: &[&Arc<prepared::Shape>],
    findings: &mut Vec<Finding>,
) -> Result<Vec<Option<Arc<Shape>>>, Stop> {
    let device = &common.device;
    let limits = device.limits();
    let bytes = |[vertices, indexes]: [u64; 2]| [vertices * VERTEX_BYTES, indexes * INDEX_BYTES];
    // A room is read whole by the layers, whose binding may be smaller than a room: a room that is
    // larger than it holds the one shape that it is made for, and no other.
    let binding = limits
        .max_storage_buffer_binding_size
        .min(limits.max_buffer_size);
    let most = [
        ROOM_VERTICES.min(binding / VERTEX_BYTES),
        ROOM_INDEXES.min(binding / INDEX_BYTES),
    ];
    let mut sent: Vec<Option<Shape>> = (0..shapes.len()).map(|_| None).collect();
    let mut left = Vec::new();
    // A room that is mostly free is left to go: what it holds keeps all of it.
    let (sparse, there): (Vec<_>, Vec<_>) = common
        .rooms()
        .into_iter()
        .partition(|room| room.is_sparse());
    for (at, shape) in shapes.iter().enumerate() {
        let count = [shape.vertices.len(), shape.triangles.len() * 3].map(|count| count as u64);
        if count.contains(&0) {
            continue;
        }
        if bytes(count).into_iter().max().unwrap_or(0) > limits.max_buffer_size {
            findings.push(reduced(format!(
                "a surface of {} triangles is too large for this graphics card: it is not shown",
                grouped(shape.triangles.len() as u64)
            )));
            continue;
        }
        let count = count.map(|count| count as u32);
        match there.iter().find_map(|room| room.take(count)) {
            Some(shape) => sent[at] = Some(shape),
            None => left.push((at, count)),
        }
    }
    // Those that follow each other share a room as long as it holds them, or the first is alone.
    let mut rooms: Vec<NewRoom> = Vec::new();
    for (at, count) in left {
        let fits = rooms.last().is_some_and(|(_, total)| {
            let after = [0, 1].map(|one| u64::from(total[one]) + u64::from(count[one]));
            (0..2).all(|one| after[one] <= most[one])
        });
        if !fits {
            rooms.push((Vec::new(), [0; 2]));
        }
        let (own, total) = rooms.last_mut().expect("there is one");
        own.push((at, count));
        *total = [total[0] + count[0], total[1] + count[1]];
    }
    for (own, total) in rooms {
        match with_memory(device, || Room::new(device, total)) {
            Ok(room) => {
                let room = Arc::new(room);
                for (at, count) in own {
                    sent[at] = room.take(count);
                }
                common.keep_room(&room);
            }
            // Without the memory for another room, one that is mostly free is better than none.
            Err(error) => {
                for (at, count) in own {
                    sent[at] = sparse.iter().find_map(|room| room.take(count));
                    if sent[at].is_none() {
                        return Err(error.into());
                    }
                }
            }
        }
    }
    for (shape, sent) in shapes.iter().zip(&sent) {
        if let Some(sent) = sent {
            let vertices = u64::from(sent.first_vertex) * VERTEX_BYTES;
            let indexes = u64::from(sent.first_index) * INDEX_BYTES;
            steps.buffer_at(
                &sent.room.vertices,
                vertices,
                bytemuck::cast_slice(&shape.vertices),
            )?;
            // Counted from the start of the room, a few at a time: a large shape is not held twice.
            let some = shape.triangles.as_flattened().chunks(INDEXES_AT_ONCE);
            for (at, some) in (0_u64..).zip(some) {
                let absolute: Vec<u32> = some.iter().map(|it| it + sent.first_vertex).collect();
                let at = indexes + at * INDEXES_AT_ONCE as u64 * INDEX_BYTES;
                steps.buffer_at(&sent.room.triangles, at, bytemuck::cast_slice(&absolute))?;
            }
        }
    }
    Ok(sent.into_iter().map(|sent| sent.map(Arc::new)).collect())
}

/// A piece that is the only one of its shape, by its number.
type Alone<'a> = (u32, &'a Arc<Shape>);

/// Which pieces are drawn at once with pieces of other shapes: those that are each the only one of their shape,
/// in a room where there are several of them. Adds the piece of each vertex of such a room to `firsts`, from
/// its first vertex on, and gives the number of each piece that is: see [`BY_VERTEX`]. A room that would make
/// the list too long to be read at once has none.
fn by_vertex(
    prepared: &Prepared,
    shapes: &[Option<Arc<Shape>>],
    firsts: &mut Vec<u32>,
    limits: &wgpu::Limits,
) -> Vec<Option<u32>> {
    let mut count: HashMap<usize, u32> = HashMap::new();
    for shape in prepared
        .pieces
        .iter()
        .filter_map(|it| shapes[it.shape].as_ref())
    {
        *count.entry(at(shape)).or_default() += 1;
    }
    // Of each room, the pieces that are alone with their shape, and where they are drawn at once.
    let mut rooms: Vec<(&Arc<Room>, Vec<Alone>)> = Vec::new();
    for (index, piece) in (0_u32..).zip(&prepared.pieces) {
        let look = &prepared.materials[piece.material];
        let Some(shape) = shapes[piece.shape].as_ref() else {
            continue;
        };
        if piece.over.is_some() || look.kind == LookKind::Clear || count[&at(shape)] > 1 {
            continue;
        }
        match rooms
            .iter_mut()
            .find(|(room, _)| Arc::ptr_eq(*room, &shape.room))
        {
            Some((_, own)) => own.push((index, shape)),
            None => rooms.push((&shape.room, vec![(index, shape)])),
        }
    }
    let longest = (limits.max_storage_buffer_binding_size / 4).min(u64::from(BY_VERTEX));
    let mut numbers = vec![None; prepared.pieces.len()];
    for (_, own) in rooms.iter().filter(|(_, own)| own.len() > 1) {
        let end = own
            .iter()
            .map(|(_, shape)| shape.first_vertex + shape.vertex_count);
        let end = end.max().unwrap_or(0);
        let start = firsts.len();
        if (start + end as usize) as u64 > longest {
            continue;
        }
        firsts.resize(start + end as usize, 0);
        for (index, shape) in own {
            let first = start + shape.first_vertex as usize;
            firsts[first..first + shape.vertex_count as usize].fill(*index);
            numbers[*index as usize] = Some(BY_VERTEX | start as u32);
        }
    }
    numbers
}

/// A buffer with those bytes in it.
pub(crate) fn filled(
    device: &wgpu::Device,
    steps: &mut Steps,
    label: &str,
    bytes: &[u8],
    usage: wgpu::BufferUsages,
) -> Result<wgpu::Buffer, Stop> {
    let buffer = with_memory(device, || {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: bytes.len() as u64,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    })?;
    steps.buffer(&buffer, bytes)?;
    Ok(buffer)
}

fn reduced(what: String) -> Finding {
    Finding::new(FindingKind::NotRead, "", what)
}

/// A group whose bindings are numbered in this order.
pub(crate) fn bind(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    resources: Vec<wgpu::BindingResource>,
) -> wgpu::BindGroup {
    let entries: Vec<_> = (0_u32..)
        .zip(resources)
        .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &entries,
    })
}

/// The numbers of a material and its pictures, in the order of the shader.
pub(crate) fn material(
    device: &wgpu::Device,
    layouts: &Layouts,
    values: &LookValues,
    maps: [(&wgpu::TextureView, &wgpu::Sampler); ROLES],
) -> wgpu::BindGroup {
    let values = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("material"),
        contents: bytemuck::bytes_of(values),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let mut resources = vec![values.as_entire_binding()];
    resources.extend(maps.map(|(view, _)| wgpu::BindingResource::TextureView(view)));
    resources.extend(maps.map(|(_, sampler)| wgpu::BindingResource::Sampler(sampler)));
    bind(device, "material", &layouts.material, resources)
}

/// Sends a picture from its level `first` on. Gives how many bytes it takes too.
pub(crate) fn send(
    device: &wgpu::Device,
    steps: &mut Steps,
    pixels: &Pixels,
    first: usize,
) -> Result<(wgpu::TextureView, u64), Stop> {
    let slices = std::slice::from_ref(pixels);
    send_slices(device, steps, slices, first, wgpu::TextureViewDimension::D2)
}

/// The same for pictures of the same size and kind, in one texture.
pub(crate) fn send_slices(
    device: &wgpu::Device,
    steps: &mut Steps,
    slices: &[Pixels],
    first: usize,
    dimension: wgpu::TextureViewDimension,
) -> Result<(wgpu::TextureView, u64), Stop> {
    let texture = with_memory(device, || texture(device, slices, first))?;
    let mut memory = 0;
    for (slice, pixels) in (0_u32..).zip(slices) {
        for (level, bytes) in (0_u32..).zip(&pixels.levels[first..]) {
            let size = pixels.size(first + level as usize);
            steps.level(&texture, (slice, level), size, bytes)?;
            memory += bytes.len() as u64;
        }
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(dimension),
        ..Default::default()
    });
    Ok((view, memory))
}

/// The room for pictures from their level `first` on.
fn texture(device: &wgpu::Device, slices: &[Pixels], first: usize) -> wgpu::Texture {
    let pixels = &slices[0];
    let (width, height) = pixels.size(first);
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("texture"),
        size: wgpu::Extent3d {
            depth_or_array_layers: slices.len() as u32,
            ..extent(width, height)
        },
        mip_level_count: (pixels.levels.len() - first) as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: match pixels.kind {
            Kind::Plain => wgpu::TextureFormat::Rgba8Unorm,
            Kind::Color | Kind::ColorAndOpacity => wgpu::TextureFormat::Rgba8UnormSrgb,
        },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

#[cfg(test)]
mod tests;
