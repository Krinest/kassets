//! How far the triangles of a model are from its edges and from its hollows, on the graphics card:
//! what the masks of these two need. They are looked for once for a model, by a thread of their own,
//! when a layer first needs them.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, OnceLock, Weak};

use kassets_core::Model;
use kassets_core::glam::{Mat4, Vec3, Vec4};
use kassets_core::masks::{Masks, NoMasks};
use kassets_core::model::{Mesh, Part, Surface};

use crate::prepared::{PLACE_FLOATS, Prepared, Shape};
use crate::renderer::Common;
use crate::scene::{Piece, filled};
use crate::sending::{Steps, Stop};

/// The triangles of a scene, as long as the [`Prepared`] it was made from is there. A window keeps
/// scenes that it does not show: they do not hold the memory of their model for layers that may never
/// come.
pub(crate) struct Lent {
    shapes: Weak<Vec<Arc<Shape>>>,
    places: Weak<Vec<[f32; PLACE_FLOATS]>>,
}

/// The same, held while the masks are made.
pub(crate) struct Geometry {
    shapes: Arc<Vec<Arc<Shape>>>,
    places: Arc<Vec<[f32; PLACE_FLOATS]>>,
}

impl Lent {
    pub fn by(prepared: &Prepared) -> Self {
        Self {
            shapes: Arc::downgrade(&prepared.shapes),
            places: Arc::downgrade(&prepared.places),
        }
    }

    pub fn get(&self) -> Option<Geometry> {
        Some(Geometry {
            shapes: self.shapes.upgrade()?,
            places: self.places.upgrade()?,
        })
    }

    /// The same with the parts at other places: those of a moment of a movement.
    pub fn at(&self, places: Vec<[f32; PLACE_FLOATS]>) -> Option<Geometry> {
        Some(Geometry {
            shapes: self.shapes.upgrade()?,
            places: Arc::new(places),
        })
    }
}

/// Where the masks of a scene come. It is held by the scene, and by the thread that makes them: they
/// are given up once the scene has left.
#[derive(Default)]
pub(crate) struct Slot(OnceLock<Result<Near, String>>);

pub(crate) struct Near {
    pub buffer: wgpu::Buffer,
}

impl Slot {
    pub fn get(&self) -> Option<&Result<Near, String>> {
        self.0.get()
    }

    /// Whether they never come: the wardrobe that made them was dropped.
    pub fn is_given_up(self: &Arc<Self>) -> bool {
        // In this order: they come before the thread lets go.
        Arc::strong_count(self) == 1 && self.get().is_none()
    }

    /// Makes them, and says whether they came. `is_closed` gives them up too.
    pub fn fill(
        self: &Arc<Self>,
        common: &Common,
        geometry: &Geometry,
        pieces: &[Faces],
        is_closed: &dyn Fn() -> bool,
    ) -> bool {
        let still_wanted = || Arc::strong_count(self) > 1 && !is_closed();
        let make = || {
            common.by_faces()?;
            if pieces.iter().any(|piece| piece.over.is_some()) {
                common.zones(true)?;
            }
            near(common, geometry, pieces, &still_wanted)
        };
        let failed = |_| Err("Kassets failed while looking for them".to_owned());
        let made = catch_unwind(AssertUnwindSafe(make)).unwrap_or_else(failed);
        // Nothing once they were given up.
        made.transpose()
            .is_some_and(|made| self.0.set(made).is_ok())
    }

    /// Says why they do not come.
    pub fn fail(&self, why: String) {
        // Nothing else fills one that has no thread.
        let _ = self.0.set(Err(why));
    }
}

/// All that the triangles of a piece need.
pub(crate) struct Faces {
    shape: usize,
    part: usize,
    /// For a piece of a zone, the piece it is over and the ranks of its triangles there: they are as
    /// far from an edge.
    over: Option<(usize, Arc<Vec<u32>>)>,
}

pub(crate) fn places(pieces: &[Piece]) -> Vec<Faces> {
    let faces = |piece: &Piece| Faces {
        shape: piece.shape,
        part: piece.key.part,
        over: piece
            .over
            .as_ref()
            .map(|over| (over.piece, over.triangles.clone())),
    };
    pieces.iter().map(faces).collect()
}

/// The rank that each triangle of a scene has among those of the pieces that are over no other.
fn ranks(geometry: &Geometry, pieces: &[Faces]) -> Vec<u32> {
    let mut end = 0;
    let mut firsts = Vec::with_capacity(pieces.len());
    let mut ranks = Vec::new();
    for piece in pieces {
        firsts.push(end);
        if piece.over.is_none() {
            end += geometry.shapes[piece.shape].triangles.len() as u32;
        }
    }
    for (index, piece) in pieces.iter().enumerate() {
        match &piece.over {
            None => {
                let count = geometry.shapes[piece.shape].triangles.len() as u32;
                ranks.extend(firsts[index]..firsts[index] + count);
            }
            Some((under, own)) => ranks.extend(own.iter().map(|own| firsts[*under] + own)),
        }
    }
    ranks
}

/// None once they are not wanted any more.
fn near(
    common: &Common,
    geometry: &Geometry,
    pieces: &[Faces],
    still_wanted: &dyn Fn() -> bool,
) -> Result<Option<Near>, String> {
    let Common { device, queue, .. } = common;
    let masks = match Masks::new(&model(geometry, pieces), still_wanted) {
        Ok(masks) => masks,
        Err(NoMasks::NotWanted) => return Ok(None),
        Err(NoMasks::TooLarge) => return Err("the model has too many triangles".to_owned()),
    };
    let limits = device.limits();
    let most = limits
        .max_storage_buffer_binding_size
        .min(limits.max_buffer_size);
    let ranks = ranks(geometry, pieces);
    if size(&masks, &ranks) as u64 * 4 > most {
        return Err("the model has more of them than this graphics card takes".to_owned());
    }
    let words = words(&masks, &ranks);
    drop(masks);
    let send = || -> Result<Near, Stop> {
        let mut steps = Steps::new(device, queue, still_wanted)?;
        let bytes = bytemuck::cast_slice(&words);
        let storage = wgpu::BufferUsages::STORAGE;
        let buffer = filled(device, &mut steps, "edges and hollows", bytes, storage)?;
        steps.go()?;
        Ok(Near { buffer })
    };
    match send() {
        Ok(near) => Ok(Some(near)),
        Err(Stop::NotWanted) => Ok(None),
        Err(Stop::Failed(error)) => Err(error.to_string()),
    }
}

/// The pieces in their order, each as a part: its first triangle is where the scene says. Those of the
/// zones are not there: they would be faces that touch others everywhere.
fn model(geometry: &Geometry, pieces: &[Faces]) -> Model {
    let mesh = |shape: &Arc<Shape>| {
        let vertices = shape.vertices.iter();
        Mesh {
            name: String::new(),
            surfaces: vec![Surface {
                positions: vertices.map(|vertex| Vec3::from_slice(vertex)).collect(),
                triangles: shape.triangles.clone(),
                ..Surface::default()
            }],
        }
    };
    let pieces = pieces.iter().filter(|piece| piece.over.is_none());
    let part = |(index, piece): (usize, &Faces)| {
        let place = &geometry.places[piece.part];
        let row = |row: usize| Vec4::from_slice(&place[row * 4..]);
        let world = Mat4::from_cols(row(0), row(1), row(2), Vec4::W).transpose();
        Part {
            name: String::new(),
            rank: index + 1,
            parent: None,
            local: world,
            world,
            mesh: Some(piece.shape),
            volume: None,
        }
    };
    Model {
        meshes: geometry.shapes.iter().map(mesh).collect(),
        parts: pieces.enumerate().map(part).collect(),
        ..Model::default()
    }
}

/// What the buffer begins with: see `layers.wgsl`.
const HEAD: usize = 6;
const LINE: usize = 8;

/// The lines of a triangle, by its rank in the masks.
fn lines_of(masks: &Masks, rank: u32) -> &[u32] {
    let rank = rank as usize;
    let [start, end] = [rank, rank + 1].map(|at| masks.starts()[at] as usize);
    &masks.of_faces()[start..end]
}

fn size(masks: &Masks, ranks: &[u32]) -> usize {
    let of_faces = ranks.iter().map(|rank| lines_of(masks, *rank).len());
    HEAD + ranks.len() * 3 + 1 + of_faces.sum::<usize>() + masks.lines().len() * LINE
}

/// `ranks` is what [`ranks`] gives: each triangle of the scene has the numbers of the one it is.
fn words(masks: &Masks, ranks: &[u32]) -> Vec<u32> {
    let mut end = 0;
    let starts = ranks.iter().map(|rank| {
        end += lines_of(masks, *rank).len() as u32;
        end
    });
    let starts: Vec<u32> = starts.collect();
    let of_faces = HEAD + starts.len() + 1;
    let lines = of_faces + end as usize;
    let corners = lines + masks.lines().len() * LINE;
    let mut words = Vec::with_capacity(size(masks, ranks));
    words.extend([masks.reach().to_bits(), masks.length().to_bits()]);
    words.extend([HEAD, of_faces, lines, corners].map(|at| at as u32));
    words.push(0);
    words.extend(starts);
    words.extend(ranks.iter().flat_map(|rank| lines_of(masks, *rank)));
    for line in masks.lines() {
        let ends = [line.from, line.to].map(|end| end.to_array().map(f32::to_bits));
        words.extend(ends.as_flattened());
        words.extend([line.late.to_bits(), line.kind as u32]);
    }
    for rank in ranks {
        let [first, second, third] = masks.corners()[*rank as usize];
        words.push(u32::from_le_bytes([
            first[0], first[1], second[0], second[1],
        ]));
        words.push(u32::from_le_bytes([third[0], third[1], 0, 0]));
    }
    words
}
