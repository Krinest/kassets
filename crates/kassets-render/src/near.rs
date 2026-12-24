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
    shapes: Weak<Vec<Shape>>,
    places: Weak<Vec<[f32; PLACE_FLOATS]>>,
}

/// The same, held while the masks are made.
pub(crate) struct Geometry {
    shapes: Arc<Vec<Shape>>,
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
        pieces: &[(usize, usize)],
        is_closed: &dyn Fn() -> bool,
    ) -> bool {
        let still_wanted = || Arc::strong_count(self) > 1 && !is_closed();
        let make = || {
            common.by_faces()?;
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

/// The shape and the part of each piece: all that its triangles need.
pub(crate) fn places(pieces: &[Piece]) -> Vec<(usize, usize)> {
    let pieces = pieces.iter();
    pieces.map(|piece| (piece.shape, piece.key.part)).collect()
}

/// None once they are not wanted any more.
fn near(
    common: &Common,
    geometry: &Geometry,
    pieces: &[(usize, usize)],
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
    if size(&masks) as u64 * 4 > most {
        return Err("the model has more of them than this graphics card takes".to_owned());
    }
    let words = words(&masks);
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

/// The pieces in their order, each as a part: its first triangle is where the scene says.
fn model(geometry: &Geometry, pieces: &[(usize, usize)]) -> Model {
    let mesh = |shape: &Shape| {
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
    let part = |(index, &(shape, part)): (usize, &(usize, usize))| {
        let place = &geometry.places[part];
        let row = |row: usize| Vec4::from_slice(&place[row * 4..]);
        let world = Mat4::from_cols(row(0), row(1), row(2), Vec4::W).transpose();
        Part {
            name: String::new(),
            rank: index + 1,
            parent: None,
            local: world,
            world,
            mesh: Some(shape),
        }
    };
    Model {
        meshes: geometry.shapes.iter().map(mesh).collect(),
        parts: pieces.iter().enumerate().map(part).collect(),
        ..Model::default()
    }
}

/// What the buffer begins with: see `layers.wgsl`.
const HEAD: usize = 6;
const LINE: usize = 8;

fn size(masks: &Masks) -> usize {
    HEAD + masks.starts().len()
        + masks.of_faces().len()
        + masks.lines().len() * LINE
        + masks.corners().len() * 2
}

fn words(masks: &Masks) -> Vec<u32> {
    let starts = HEAD;
    let of_faces = starts + masks.starts().len();
    let lines = of_faces + masks.of_faces().len();
    let corners = lines + masks.lines().len() * LINE;
    let mut words = Vec::with_capacity(size(masks));
    words.extend([masks.reach().to_bits(), masks.length().to_bits()]);
    words.extend([starts, of_faces, lines, corners].map(|at| at as u32));
    words.extend(masks.starts());
    words.extend(masks.of_faces());
    for line in masks.lines() {
        let ends = [line.from, line.to].map(|end| end.to_array().map(f32::to_bits));
        words.extend(ends.as_flattened());
        words.extend([line.late.to_bits(), line.kind as u32]);
    }
    for [first, second, third] in masks.corners() {
        words.push(u32::from_le_bytes([
            first[0], first[1], second[0], second[1],
        ]));
        words.push(u32::from_le_bytes([third[0], third[1], 0, 0]));
    }
    words
}
