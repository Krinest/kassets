//! A model drawn in its pieces, away from each other or not.
//!
//! All the pieces of a part are one mesh, and each corner has the middle of its own beside it: the card
//! moves them. A point goes to `point + apart × (middle − foot)`. For a corner `p` of a piece whose middle
//! is `c`, in a part that is at `R·x + t`, that is
//!
//! ```text
//! R·(p + apart·c)  +  t + apart·(t − foot)
//! ```
//!
//! The first half is in the shaders, and the second one is a place of the part, written here as those of a
//! movement are. A mirror and a size are right by themselves.

use std::cell::Cell;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable, cast_slice};
use kassets_core::changes::Tint;
use kassets_core::engine::breaks::{
    Break, Breaks, INSIDE, KeptPieces, Together, Unbroken, too_much,
};
use kassets_core::glam::{Vec3, Vec4};
use kassets_core::matters::{Breakable, Faces, cover};
use kassets_core::model::{Bounds, Surface};
use kassets_core::solids::{self, Budget, Inside, Refusal};
use kassets_core::threads::cores;

use crate::camera;
use crate::gpu::with_support;
use crate::pipelines::{Broken, OfModel};
use crate::prepared::{FIRST_FACE, LENGTH, Shape, told};
use crate::renderer::Common;
use crate::scene::{Piece, Scene, filled};
use crate::sending::{Steps, Stop};
use crate::{Breaking, Error};

/// The triangles that a model in its pieces shows at most, those of a mesh each time a part shows it: as
/// many as a script may show.
pub(crate) const MOST: u64 = 10_000_000;
/// Nearer than this, the faces inside are hidden by the outside, and are not drawn: what is seen through
/// would show them.
const TOGETHER: f32 = 0.001;
/// From there on, the cracks are not seen any more. The same as in `broken.wgsl`.
const NO_CRACKS: f32 = 0.05;

/// The colours of the pieces. They differ in lightness too, for who does not see all the hues.
const HUES: [[u8; 3]; 8] = [
    [122, 162, 204],
    [226, 178, 104],
    [116, 176, 142],
    [206, 122, 112],
    [176, 152, 206],
    [222, 214, 150],
    [92, 122, 150],
    [158, 112, 92],
];
/// That of what is not broken.
const WHOLE: [u8; 3] = [150, 150, 150];
/// Where the corners of a shape that is whole start, which all have the first one of a list. The same as in
/// `broken.wgsl`.
pub(crate) const WHOLE_CORNERS: u32 = u32::MAX;

/// A shape in its pieces, and what they show.
#[derive(Clone, Debug)]
pub struct InPieces {
    /// In the space of its part. Those that wear something else share it.
    pub broken: Arc<solids::BrokenPart>,
    /// The mark that [`Solid::broken`](solids::Solid::broken) was given for the faces inside.
    pub inside: u32,
    /// Of each shape of the part, what the faces of each mark show, those inside too. A mark that is not there is
    /// neutral.
    pub faces: Vec<Vec<Faces>>,
    /// Whether a matter says what the faces inside show: no change of the model is then on them. Without it,
    /// they are as the shape, and change with it.
    pub is_inside_said: bool,
}

/// The parts of a model that are broken, for [`Prepared::with_pieces`](crate::Prepared::with_pieces).
#[derive(Clone, Debug, Default)]
pub struct Shattered {
    /// By their indices. Those that share a break and wear the same share their pieces.
    pub parts: Vec<(usize, Arc<InPieces>)>,
    /// Those that were to be, and why they are not.
    pub whole: Vec<(usize, String)>,
}

/// Why the parts of a model are not given in their pieces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unshattered {
    /// They are too much, all together, at this part: those after it were not looked at.
    TooMuch { part: usize, why: Refusal },
    /// Whoever asked for them stopped it.
    Stopped,
}

/// What the faces of a shape wear, to the last bit, and its paint.
type WornShape = (
    Vec<(u32, Option<usize>, Option<u64>, Option<u32>)>,
    Option<usize>,
);

/// The same of each shape of a part, and what the matter gives the faces inside.
pub(crate) type Worn = (Vec<WornShape>, Option<usize>);

pub(crate) fn worn(own: &Breakable) -> Worn {
    let shapes = own.shapes.iter().map(|own| {
        let faces = own.faces.iter().map(|it| {
            let (pattern, cover) = (it.pattern.map(f64::to_bits), it.cover.map(f32::to_bits));
            (it.mark, it.material, pattern, cover)
        });
        (faces.collect(), own.paint)
    });
    (shapes.collect(), own.inside)
}

impl Shattered {
    /// Breaks all of them, each break once: it may take seconds. The parts of each output have one limit, as in a
    /// build, and nothing more is broken past it. What is shown has another one: from the part that goes past it
    /// on, the parts are whole, and nothing more is broken. `go_on` is asked all along, inside a break too: false
    /// stops it, and stays false from then on. The pieces are taken from `kept` when they are there, and those
    /// that are made are kept there.
    pub fn of(
        all: &Breaks,
        go_on: &dyn Fn() -> bool,
        kept: Option<Arc<KeptPieces>>,
    ) -> Result<Self, Unshattered> {
        let ahead = Together::keeping(kept.clone());
        let mut ahead = ahead.ahead(all.breaks.iter().collect(), go_on, cores());
        // Each output has all of the limit to itself, as when the build breaks it, the one after the other.
        let mut togethers: HashMap<usize, Together> = HashMap::new();
        let mut shattered = Self::default();
        // Of each break, the pieces of the first part that has them, or why there are none.
        let mut firsts: Vec<Option<Result<Arc<InPieces>, String>>> = vec![None; all.breaks.len()];
        let mut known: HashMap<(usize, Worn), Arc<InPieces>> = HashMap::new();
        let mut shown = 0;
        // Why the parts are whole from the one that would show too much on, once one did.
        let mut past: Option<String> = None;
        for (part, own) in all.parts.iter().enumerate() {
            let own = match own {
                None => continue,
                Some(Err(why)) => {
                    shattered.whole.push((part, why.clone()));
                    continue;
                }
                Some(Ok(own)) => own,
            };
            if let Some(why) = &past {
                shattered.whole.push((part, why.clone()));
                continue;
            }
            let first = match &firsts[own.at] {
                Some(first) => first.clone(),
                None => {
                    let output = all.outputs[part];
                    let together = togethers
                        .entry(output)
                        .or_insert_with(|| Together::keeping(kept.clone()));
                    let made = match together.pieces_ahead(&mut ahead, own.at, go_on) {
                        Ok(broken) => {
                            Ok(Arc::new(InPieces::worn(Arc::new(broken), &own.breakable)))
                        }
                        Err(Unbroken::Alone(why)) => Err(why.to_string()),
                        Err(Unbroken::Heavy(why)) => {
                            return Err(Unshattered::TooMuch { part, why });
                        }
                        Err(Unbroken::Together) => {
                            let of_output = |at: &usize| all.outputs[*at] == output;
                            let is_broken =
                                |at: &usize| all.parts[*at].as_ref().is_some_and(Result::is_ok);
                            let to_break =
                                (0..all.parts.len()).filter(|at| of_output(at) && is_broken(at));
                            let done = shattered.parts.iter().filter(|(at, _)| of_output(at));
                            let why = Refusal {
                                what: too_much(done.count(), to_break.count()),
                                over_budget: true,
                                shapes: Vec::new(),
                            };
                            return Err(Unshattered::TooMuch { part, why });
                        }
                        Err(Unbroken::Stopped) => return Err(Unshattered::Stopped),
                    };
                    if let Ok(first) = &made {
                        known.insert((own.at, worn(&own.breakable)), Arc::clone(first));
                    }
                    firsts[own.at] = Some(made.clone());
                    made
                }
            };
            let first = match first {
                Ok(first) => first,
                Err(why) => {
                    shattered.whole.push((part, why));
                    continue;
                }
            };
            if shown + first.triangles() > MOST {
                let why = past_the_card(shattered.pieces());
                shattered.whole.push((part, why.clone()));
                past = Some(why);
                continue;
            }
            shown += first.triangles();
            // Painted otherwise, they break alike, and are not drawn alike.
            let key = (own.at, worn(&own.breakable));
            let own = known
                .entry(key)
                .or_insert_with(|| Arc::new(InPieces::worn(first.broken.clone(), &own.breakable)));
            shattered.parts.push((part, Arc::clone(own)));
        }
        Ok(shattered)
    }

    /// How many pieces are drawn.
    fn pieces(&self) -> usize {
        let parts = self.parts.iter();
        parts.map(|(_, own)| own.broken.pieces.len()).sum()
    }
}

/// Why a part is whole, and those after it, as its pieces would show too many triangles: `drawn` pieces are drawn
/// of the parts before it.
pub(crate) fn past_the_card(drawn: usize) -> String {
    let most = solids::grouped(MOST);
    format!(
        "with its pieces, the model would show more than {most} triangles, and {most} are shown at most: the {} \
         pieces of the parts before it are drawn, and it and those after it are whole",
        solids::grouped(drawn as u64)
    )
}

/// The faces of all the pieces that show one material, outside or inside.
pub(crate) struct Joined {
    pub surface: Surface,
    pub is_inside: bool,
    /// What each of its vertices has of its piece, and the number of that piece.
    of: Vec<(Corner, u32)>,
}

/// Which piece each vertex of a shape is of: the first vertex of each run of them that are of one, in
/// their order, with its number.
pub(crate) type Numbers = Arc<[(u32, u32)]>;

/// Where the triangles of each piece of a shape start, as [`Numbers`] has the vertices.
pub(crate) type Runs = Arc<[Run]>;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Run {
    pub first: u32,
    pub number: u32,
    /// That of the piece, in the space of its part.
    pub middle: Vec3,
}

/// The number of the piece that a vertex is of.
pub(crate) fn number_of(numbers: &[(u32, u32)], vertex: u32) -> Option<u32> {
    let after = numbers.partition_point(|(first, _)| *first <= vertex);
    Some(numbers.get(after.checked_sub(1)?)?.1)
}

/// What a corner has of its piece, on the card. The same as `Broken` in `broken.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct Corner {
    middle: [f32; 3],
    /// Linear.
    colour: [u8; 4],
}

impl Corner {
    fn new(middle: Vec3, colour: [u8; 3]) -> Self {
        let [r, g, b] = Tint(colour).linear().to_array();
        let whole = |value: f32| (value * 255.0).round() as u8;
        Self {
            middle: middle.to_array(),
            colour: [whole(r), whole(g), whole(b), 255],
        }
    }
}

/// Refuses what would show too many triangles, before anything is laid out.
pub(crate) fn check(parts: &[(usize, Arc<InPieces>)]) -> Result<(), Refusal> {
    fits(parts.iter().map(|(_, given)| given.triangles()).sum())
}

/// Refuses to show so many triangles, or more.
fn fits(count: u64) -> Result<(), Refusal> {
    if count <= MOST {
        return Ok(());
    }
    let (count, most) = (solids::grouped(count), solids::grouped(MOST));
    Err(Refusal {
        what: format!(
            "in its pieces, the model would show {count} triangles or more, and {most} are shown at most"
        ),
        over_budget: true,
        shapes: Vec::new(),
    })
}

/// The middle of the lowest face of a box.
pub(crate) fn foot(bounds: &Bounds) -> Vec3 {
    camera::center(bounds).with_y(bounds.min.y)
}

impl InPieces {
    /// Breaks a part alone, which may take seconds. Its faces wear what those of a build do. For
    /// all those of a model, [`Shattered::of`] has one limit.
    pub fn of(made: &Break) -> Result<Self, Refusal> {
        Ok(Self::worn(Arc::new(made.pieces()?), &made.breakable))
    }

    /// The pieces of a part that wears this.
    pub(crate) fn worn(broken: Arc<solids::BrokenPart>, worn: &Breakable) -> Self {
        Self {
            broken,
            inside: INSIDE,
            faces: Self::faces_of(worn),
            is_inside_said: worn.inside.is_some(),
        }
    }

    /// What the faces of each shape show, those inside last.
    fn faces_of(worn: &Breakable) -> Vec<Vec<Faces>> {
        let shapes = worn.shapes.iter().map(|own| {
            let inside = Faces {
                mark: INSIDE,
                material: worn.inside.or(own.paint),
                pattern: None,
                cover: None,
            };
            own.faces.iter().copied().chain([inside]).collect()
        });
        shapes.collect()
    }

    /// The same pieces for a part that wears this. None when it is what they wear.
    pub(crate) fn dressed(&self, worn: &Breakable) -> Option<Self> {
        let seen = |it: &Faces| (it.mark, it.material, it.pattern, it.cover);
        let faces = Self::faces_of(worn);
        let is_same = self.is_inside_said == worn.inside.is_some()
            && faces
                .iter()
                .flatten()
                .map(seen)
                .eq(self.faces.iter().flatten().map(seen));
        (!is_same).then(|| Self::worn(self.broken.clone(), worn))
    }

    pub(crate) fn triangles(&self) -> u64 {
        let pieces = self.broken.pieces.iter();
        pieces.map(|piece| piece.triangle_count() as u64).sum()
    }

    /// What the faces of a shape show, by its rank.
    fn faces_on(&self, shape: u32) -> &[Faces] {
        self.faces
            .get(shape as usize)
            .map_or(&[][..], Vec::as_slice)
    }

    /// The faces of all the pieces, those outside first.
    pub(crate) fn joined(&self) -> Result<Vec<Joined>, Refusal> {
        // They were counted: see `check`.
        let mut budget = Budget {
            triangles: MOST,
            bytes: u64::MAX,
            ..Budget::default()
        };
        let mut joined = Vec::new();
        let pieces = self.broken.pieces.iter().zip(colours(&self.broken));
        let bits = pieces.enumerate().flat_map(|(number, (piece, colour))| {
            let corner = (Corner::new(middle(piece), HUES[colour]), number as u32);
            piece.bits.iter().map(move |bit| (bit, corner))
        });
        for (bit, corner) in bits {
            let shown = self.faces_on(bit.of);
            // That of the faces under a sign, which may hide all of them.
            let pattern = |under: u32| {
                let mut faces = shown.iter();
                let found = faces.find(|it| bit.shape.under(it.mark) == under);
                found.and_then(|it| it.pattern)
            };
            for (mark, mut surface) in bit.shape.surfaces(pattern, &mut budget)? {
                let faces = shown.iter().find(|faces| faces.mark == mark);
                surface.material = faces.and_then(|it| it.material);
                if let Some(pattern) = faces.and_then(|it| it.cover) {
                    cover(&mut surface, pattern);
                }
                if mark != self.inside {
                    join(&mut joined, surface, false, corner);
                    continue;
                }
                // A cut may have given that mark to a face that was outside before.
                let is_new = |triangle: &u32| {
                    let inside = bit.inside.get(*triangle as usize);
                    inside.is_some_and(|it| *it != Inside::Other)
                };
                let all = 0..surface.triangles.len() as u32;
                let (new, old): (Vec<u32>, Vec<u32>) = all.partition(is_new);
                for (triangles, is_inside) in [(new, true), (old, false)] {
                    if !triangles.is_empty() {
                        join(&mut joined, surface.picked(triangles), is_inside, corner);
                    }
                }
            }
        }
        joined.sort_by_key(|own| own.is_inside);
        Ok(joined)
    }
}

fn middle(piece: &solids::PartPiece) -> Vec3 {
    Vec3::from(piece.centre.map(|value| value as f32))
}

/// The middle of each piece that a shape has faces of. Those of the faces inside, or of one material, may
/// be out of the box around these faces.
pub(crate) fn middles(
    broken: &solids::BrokenPart,
    numbers: &Numbers,
) -> impl Iterator<Item = Vec3> {
    let numbers = numbers.iter();
    numbers.map(|(_, number)| middle(&broken.pieces[*number as usize]))
}

/// Puts the faces of a piece with those that show the same.
fn join(joined: &mut Vec<Joined>, surface: Surface, is_inside: bool, corner: (Corner, u32)) {
    let of = vec![corner; surface.positions.len()];
    // The faces of a sign have a set of coordinates more than others.
    let same = joined.iter_mut().find(|own| {
        own.is_inside == is_inside
            && own.surface.material == surface.material
            && own.surface.uv_sets.len() == surface.uv_sets.len()
    });
    let Some(own) = same else {
        joined.push(Joined {
            surface,
            is_inside,
            of,
        });
        return;
    };
    let to = &mut own.surface;
    let first = to.positions.len() as u32;
    to.positions.extend(surface.positions);
    to.normals.extend(surface.normals);
    for (to, from) in to.uv_sets.iter_mut().zip(surface.uv_sets) {
        to.extend(from);
    }
    let triangles = surface.triangles.into_iter();
    to.triangles
        .extend(triangles.map(|triangle| triangle.map(|index| index + first)));
    own.of.extend(of);
}

impl Joined {
    /// What each vertex of the shape that was made from its surface has of its piece, and which one it is,
    /// with where the triangles of each piece start: they follow each other, a piece after the other.
    pub fn corners(&self, shape: &Shape) -> (Vec<Corner>, Numbers, Runs) {
        let mut corners = vec![(Corner::zeroed(), 0); shape.vertices.len()];
        let mut runs: Vec<Run> = Vec::new();
        let triangles = shape.triangles.iter().zip(&self.surface.triangles);
        for (first, (laid, own)) in triangles.enumerate() {
            for (to, from) in laid.iter().zip(own) {
                corners[*to as usize] = self.of[*from as usize];
            }
            let (corner, number) = self.of[own[0] as usize];
            if runs.last().is_none_or(|run| run.number != number) {
                let middle = Vec3::from(corner.middle);
                runs.push(Run {
                    first: first as u32,
                    number,
                    middle,
                });
            }
        }
        let mut numbers: Vec<(u32, u32)> = Vec::new();
        for (vertex, (_, number)) in corners.iter().enumerate() {
            if numbers.last().is_none_or(|(_, last)| last != number) {
                numbers.push((vertex as u32, *number));
            }
        }
        let corners = corners.into_iter().map(|(corner, _)| corner);
        (corners.collect(), numbers.into(), runs.into())
    }
}

/// The place of the colour of each piece among [`HUES`]: one that none of those it touches has, or the one
/// that the fewest of them have. The same pieces always have the same.
fn colours(broken: &solids::BrokenPart) -> Vec<usize> {
    let mut near = vec![Vec::new(); broken.pieces.len()];
    for contact in &broken.contacts {
        let [one, other] = contact.pieces.map(|piece| piece as usize);
        near[one].push(other);
        near[other].push(one);
    }
    let mut colours: Vec<usize> = Vec::with_capacity(near.len());
    for (piece, near) in near.iter().enumerate() {
        let mut around = [0; HUES.len()];
        // Those that come after it have none yet.
        for colour in near.iter().filter_map(|other| colours.get(*other)) {
            around[*colour] += 1;
        }
        // From another one each time, so that all of them are seen.
        let hues = (0..HUES.len()).map(|step| (piece * 3 + step) % HUES.len());
        colours.push(hues.min_by_key(|hue| around[*hue]).unwrap_or(0));
    }
    colours
}

/// What a model in its pieces has more than a whole one.
pub(crate) struct Apart {
    /// The point that everything goes away from.
    pub foot: Vec3,
    /// Of each of its pieces, a part and a material, in their order.
    pub ways: Vec<Way>,
    /// Of each vertex of each shape. None for a shape that is whole.
    pub corners: Vec<Option<Vec<Corner>>>,
    /// The same.
    pub numbers: Vec<Option<Numbers>>,
    /// The same.
    pub runs: Vec<Option<Runs>>,
    pub cracks: Vec<Cracks>,
    /// The broken pieces of all the parts, each part as many times as it is there.
    pub count: usize,
}

/// How a part goes away: how far from its place its origin is when `apart` is 1.
#[derive(Clone, Copy)]
pub(crate) enum Way {
    Whole(Vec3),
    /// Its pieces go away from its origin too.
    Broken {
        way: Vec3,
        /// Whether these are the faces between the pieces.
        is_inside: bool,
        /// Whether no change is on them: see [`InPieces::is_inside_said`].
        is_said: bool,
    },
}

/// The cracks of a shape: the two ends of each, with the middle of a piece beside it.
pub(crate) struct Cracks {
    lines: Vec<[[[f32; 3]; 2]; 2]>,
    /// One of the pieces of each part that has them, which says where it is.
    pub pieces: Vec<usize>,
}

impl Apart {
    /// For a model whose shapes are all whole so far.
    pub fn new(foot: Vec3, ways: Vec<Way>, shapes: usize) -> Self {
        Self {
            foot,
            ways,
            corners: (0..shapes).map(|_| None).collect(),
            numbers: vec![None; shapes],
            runs: vec![None; shapes],
            cracks: Vec::new(),
            count: 0,
        }
    }

    /// Gives their place among [`Self::cracks`].
    pub fn add_cracks(&mut self, broken: &solids::BrokenPart) -> usize {
        let lines = broken.contacts.iter().flat_map(|contact| {
            let middle = middle(&broken.pieces[contact.pieces[0] as usize]).to_array();
            let cracks = contact.cracks.iter();
            cracks.map(move |ends| ends.map(|end| [end.to_array(), middle]))
        });
        self.cracks.push(Cracks {
            lines: lines.collect(),
            pieces: Vec::new(),
        });
        self.cracks.len() - 1
    }
}

impl Way {
    fn of_part(self) -> Vec3 {
        match self {
            Self::Whole(way) | Self::Broken { way, .. } => way,
        }
    }

    /// How far a point of the model is from its place when `apart` is 1. Of a corner of the box around the
    /// pieces of a part, it is as far as any of them goes: their [middles] are in it.
    pub fn gone(self, point: Vec3, foot: Vec3) -> Vec3 {
        match self {
            Self::Whole(way) => way,
            Self::Broken { .. } => point - foot,
        }
    }
}

/// What is drawn at once of a piece that is seen through: all of it, or the triangles of one of its broken
/// pieces. See [`Scene::farthest_first`].
pub(crate) struct Through<'a> {
    pub piece: &'a Piece,
    pub triangles: Option<Range<usize>>,
    /// Those of a group follow each other.
    pub group: u32,
    nearness: f32,
}

/// What a scene has of a model in its pieces.
pub(crate) struct Pieces {
    pipelines: Arc<Broken>,
    foot: Vec3,
    ways: Vec<Way>,
    /// What the corners of the shapes in pieces have of them, those of a shape after the other, after one as
    /// those of `whole`: the pieces drawn together read them as a list, and the others a shape at a time. In
    /// several lists when one would be too long to be read at once.
    corners: Vec<wgpu::Buffer>,
    /// Of each shape, its list and its corners there. None for one that is whole.
    starts: Vec<Option<(usize, Range<u32>)>>,
    /// The same: the card never has them.
    numbers: Vec<Option<Numbers>>,
    /// The same.
    runs: Vec<Option<Runs>>,
    /// The corners of all of these: they do not move, and are grey.
    whole: Option<wgpu::Buffer>,
    /// With how many ends there are, and the pieces of [`Cracks`].
    cracks: Vec<(wgpu::Buffer, u32, Vec<usize>)>,
    /// What the places on the card are those of.
    shown: Cell<Breaking>,
    /// See [`Apart::count`].
    pub count: usize,
    /// The bytes of its buffers.
    pub memory: u64,
}

impl Common {
    /// What draws the models in their pieces. The first time takes as long as for the zones.
    fn broken(&self) -> Result<Arc<Broken>, Error> {
        if let Some(made) = self.broken.get() {
            return Ok(made.clone());
        }
        let device = &self.device;
        let made = with_support(device, || Broken::new(device, &self.layouts))?;
        Ok(self.broken.get_or_init(|| Arc::new(made)).clone())
    }
}

impl Pieces {
    /// `shapes` are those of the model.
    pub fn new(
        common: &Common,
        steps: &mut Steps,
        apart: &Apart,
        shapes: &[Arc<Shape>],
    ) -> Result<Self, Stop> {
        let device = &common.device;
        let limits = device.limits();
        let mut memory = 0;
        let mut sent = |bytes: &[u8], usage| {
            memory += bytes.len() as u64;
            filled(device, steps, "pieces", bytes, usage)
        };
        let grey = Corner::new(Vec3::ZERO, WHOLE);
        let longest = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        let longest = (longest / size_of::<Corner>() as u64) as usize;
        let mut lists = vec![vec![grey]];
        let mut starts = Vec::with_capacity(apart.corners.len());
        for own in &apart.corners {
            let Some(own) = own else {
                starts.push(None);
                continue;
            };
            // A shape is never too long alone: its vertices are longer.
            if lists
                .last()
                .is_some_and(|list| list.len() > 1 && list.len() + own.len() > longest)
            {
                lists.push(vec![grey]);
            }
            let at = lists.len() - 1;
            let list = &mut lists[at];
            let start = list.len() as u32;
            list.extend_from_slice(own);
            starts.push(Some((at, start..list.len() as u32)));
        }
        let mut corners = Vec::with_capacity(lists.len());
        for list in &lists {
            let usage = wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::STORAGE;
            corners.push(sent(cast_slice(list), usage)?);
        }
        let whole = shapes.iter().zip(&apart.corners);
        let whole = whole.filter(|(_, own)| own.is_none());
        let longest = whole.map(|(shape, _)| shape.vertices.len()).max();
        let whole = match longest {
            Some(count) => {
                let still = vec![grey; count];
                Some(sent(cast_slice(&still), wgpu::BufferUsages::VERTEX)?)
            }
            None => None,
        };
        let mut cracks = Vec::new();
        // A buffer is never empty.
        for own in apart.cracks.iter().filter(|own| !own.lines.is_empty()) {
            let lines = own.lines.as_flattened().as_flattened();
            let lines = sent(cast_slice(lines), wgpu::BufferUsages::VERTEX)?;
            cracks.push((lines, own.lines.len() as u32 * 2, own.pieces.clone()));
        }
        Ok(Self {
            pipelines: common.broken()?,
            foot: apart.foot,
            ways: apart.ways.clone(),
            corners,
            starts,
            numbers: apart.numbers.clone(),
            runs: apart.runs.clone(),
            whole,
            cracks,
            shown: Cell::default(),
            count: apart.count,
            memory,
        })
    }

    /// The lists of what the corners have of the broken pieces, as the pieces drawn together read them.
    pub fn corner_lists(&self) -> &[wgpu::Buffer] {
        &self.corners
    }

    /// The list that the corners of a shape are in, and where they start there: see [`WHOLE_CORNERS`] for one
    /// that is whole.
    pub fn corners_of(&self, shape: usize) -> (usize, u32) {
        let own = self.starts[shape].as_ref();
        own.map_or((0, WHOLE_CORNERS), |(list, corners)| (*list, corners.start))
    }

    fn way(&self, piece: &Piece) -> Way {
        self.ways[piece.index as usize]
    }

    /// Whether no change of the model is on a piece: see [`InPieces::is_inside_said`].
    pub fn is_said(&self, piece: &Piece) -> bool {
        matches!(self.way(piece), Way::Broken { is_said: true, .. })
    }
}

impl Scene {
    /// Puts its pieces as far from each other as a picture asks: only the place of each part is written
    /// for the card, and the light is drawn again. Nothing for a model that is whole.
    pub(crate) fn break_up(&self, asked: Breaking) {
        let Some(own) = &self.apart else { return };
        let asked = Breaking {
            apart: asked.apart.clamp(0.0, 1.0),
            colours: asked.colours.clamp(0.0, 1.0),
            faint: asked.faint.clamp(0.0, 1.0),
        };
        if own.shown.replace(asked).apart == asked.apart {
            return;
        }
        self.forget_groups();
        let places = self.pieces.iter().map(|piece| {
            let mut place = self.rest[piece.key.part];
            let way = own.way(piece).of_part() * asked.apart;
            for (row, by) in way.to_array().into_iter().enumerate() {
                place[row * 4 + 3] += by;
            }
            place[LENGTH] = told(piece.coordinates);
            place[FIRST_FACE] = piece.first_face;
            place
        });
        let places: Vec<_> = places.collect();
        self.queue
            .write_buffer(&self.places, 0, cast_slice(&places));
        self.lighting.were_put_apart();
    }

    /// How its pieces are drawn: as nothing for a model that is whole.
    pub(crate) fn breaking(&self) -> Breaking {
        let own = self.apart.as_ref();
        own.map(|own| own.shown.get()).unwrap_or_default()
    }

    /// What draws it.
    pub(crate) fn pipelines<'a>(&'a self, common: &'a Common) -> &'a OfModel {
        match &self.apart {
            Some(own) => &own.pipelines.model,
            None => &common.pipelines.model,
        }
    }

    /// Whether a piece is the faces between the broken ones of its part.
    pub(crate) fn is_between(&self, piece: &Piece) -> bool {
        self.apart.as_ref().is_some_and(|own| {
            matches!(
                own.way(piece),
                Way::Broken {
                    is_inside: true,
                    ..
                }
            )
        })
    }

    /// Whether a piece is drawn: it is not hidden, and is not between two pieces that touch.
    pub(crate) fn is_shown(&self, piece: &Piece) -> bool {
        let is_shut = self.is_between(piece) && self.breaking().apart < TOGETHER;
        piece.is_shown() && !is_shut
    }

    /// Whether the layers of a piece are drawn: what draws them knows neither the pieces nor their colours.
    pub(crate) fn shows_layers(&self, piece: &Piece) -> bool {
        self.apart.as_ref().is_none_or(|own| {
            matches!(own.way(piece), Way::Whole(_)) && own.shown.get().colours == 0.0
        })
    }

    /// How far a point of a piece is from its place.
    fn gone(&self, piece: &Piece, point: Vec3) -> Vec3 {
        self.apart.as_ref().map_or(Vec3::ZERO, |own| {
            own.way(piece).gone(point, own.foot) * own.shown.get().apart
        })
    }

    /// The corners of a box around a piece, where it is drawn.
    pub(crate) fn corners(&self, piece: &Piece) -> [Vec3; 8] {
        piece
            .corners
            .map(|corner| corner + self.gone(piece, corner))
    }

    /// The middle of that box.
    pub(crate) fn middle(&self, piece: &Piece) -> Vec3 {
        piece.center + self.gone(piece, piece.center)
    }

    /// What the pipelines of [`Self::pipelines`] read in their third buffer: what the corners of a piece have of
    /// the broken ones. None for a model that is whole, whose pipelines have two. Those that draw pieces
    /// together read [`Pieces::corner_lists`].
    pub(crate) fn third(&self, piece: &Piece) -> Option<wgpu::BufferSlice<'_>> {
        let own = self.apart.as_ref()?;
        match &own.starts[piece.shape] {
            Some((list, corners)) => {
                let bytes = |corner: u32| u64::from(corner) * size_of::<Corner>() as u64;
                Some(own.corners[*list].slice(bytes(corners.start)..bytes(corners.end)))
            }
            None => own.whole.as_ref().map(|whole| whole.slice(..)),
        }
    }

    /// What the pipelines that draw pieces together read of where the pieces are, for these.
    pub(crate) fn places_group(&self, piece: &Piece) -> &wgpu::BindGroup {
        let own = self.apart.as_ref();
        let (list, _) = own.map_or((0, 0), |own| own.corners_of(piece.shape));
        &self.places_groups[list]
    }

    /// Which of the broken pieces each vertex of a piece is of. None for one that is whole.
    pub(crate) fn numbers(&self, piece: &Piece) -> Option<Numbers> {
        self.apart.as_ref()?.numbers[piece.shape].clone()
    }

    /// These pieces, seen through, the farthest first from an eye that is towards `back`. A broken piece is
    /// where it went, with all its faces, those inside too: they are drawn together, as a group. The order of
    /// the model decides between two that are as far. What it costs is the number of the broken pieces shown,
    /// with those of the pieces that are whole: not that of the triangles.
    pub(crate) fn farthest_first<'a>(
        &'a self,
        pieces: impl Iterator<Item = &'a Piece>,
        back: Vec3,
    ) -> Vec<Through<'a>> {
        let mut seen = Vec::new();
        let mut groups: HashMap<(usize, u32), u32> = HashMap::new();
        let mut count = 0;
        for piece in pieces {
            let runs = self
                .apart
                .as_ref()
                .and_then(|own| own.runs[piece.shape].as_ref());
            let Some(runs) = runs else {
                let nearness = self.middle(piece).dot(back);
                seen.push(Through {
                    piece,
                    triangles: None,
                    group: count,
                    nearness,
                });
                count += 1;
                continue;
            };
            // One that is too large for the card has none.
            let end = self.triangles(piece);
            for (at, run) in runs.iter().enumerate() {
                let next = runs.get(at + 1).map_or(end, |next| next.first as usize);
                let triangles = (run.first as usize).min(end)..next.min(end);
                if triangles.is_empty() {
                    continue;
                }
                let group = *groups
                    .entry((piece.key.part, run.number))
                    .or_insert_with(|| {
                        count += 1;
                        count - 1
                    });
                let nearness = self.drawn_at(piece, run.middle).dot(back);
                seen.push(Through {
                    piece,
                    triangles: Some(triangles),
                    group,
                    nearness,
                });
            }
        }
        seen.sort_by(|one, other| {
            let nearness = one.nearness.total_cmp(&other.nearness);
            nearness.then(one.group.cmp(&other.group))
        });
        seen
    }

    /// Where a point of a piece, in the space of its part, is drawn.
    fn drawn_at(&self, piece: &Piece, point: Vec3) -> Vec3 {
        let place = &self.rest[piece.key.part];
        let row = |row: usize| Vec4::from_slice(&place[row * 4..]).dot(point.extend(1.0));
        let still = Vec3::new(row(0), row(1), row(2));
        still + self.gone(piece, still)
    }

    /// Draws the cracks over what is there.
    pub(crate) fn put_cracks(&self, pass: &mut wgpu::RenderPass) {
        let own = self.apart.as_ref();
        let Some(own) = own.filter(|own| own.shown.get().apart < NO_CRACKS) else {
            return;
        };
        pass.set_pipeline(&own.pipelines.cracks);
        pass.set_vertex_buffer(1, self.places.slice(..));
        for (lines, ends, pieces) in &own.cracks {
            pass.set_vertex_buffer(0, lines.slice(..));
            let pieces = pieces.iter().map(|piece| &self.pieces[*piece]);
            // One that is too large for the card is not there.
            for piece in pieces.filter(|it| self.is_shown(it) && self.triangles(it) > 0) {
                pass.set_bind_group(1, self.values(piece), &[]);
                pass.draw(0..*ends, piece.index..piece.index + 1);
            }
        }
    }
}

#[cfg(test)]
mod tests;
