//! How the pictures of a model lie on its surface: how far each is stretched, where it is laid on
//! coordinates that hold no surface, and how many of its pixels a metre has. A project may say how far
//! one may be stretched, and how many pixels a metre has to have.
//!
//! A false alarm is worse than nothing said, and small models are often painted with a palette: each
//! face is put on one colour, or along one gradient. What tells them from a mistake is written over
//! each constant, and in `docs/cli.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::ops::ControlFlow;
use std::sync::Arc;

use glam::{DMat3, DVec2, DVec3, Mat3, Vec2};

use crate::checking::Checking;
use crate::checks::maps;
use crate::facts::PartFacts;
use crate::known_parts::{Kept, OfParts};
use crate::layout::Picture;
use crate::limits::size_in_pixels;
use crate::model::{Material, Mesh, Model, Part, Texture};
use crate::project::{self, LeftOut};
use crate::{Finding, FindingKind, Folder};

/// From how many times longer one way than the other a picture is stretched. Common shapes do less:
/// the sphere of most tools does it twice around its middle, and a thin bar whose picture has to go
/// round it a whole number of times, up to 3.2 times in the demo chair. A project may say another number.
pub(crate) const STRETCHED: f64 = 4.0;

/// The share of the surface over which something is said. The poles of a sphere, and the bevels and the
/// rims that nobody lays with care, are less. A project may say another one of what is stretched.
pub(crate) const SHARE: f64 = 0.25;

/// A picture with no more pixels on one side holds colours or a gradient, and no drawing.
const FEW: u32 = 8;

/// The corners of a triangle nearer to each other than this, in pixels, are at one point: only the
/// rounding of the numbers keeps them apart. One colour was wanted there.
const POINT: f64 = 1.0 / 32.0;

/// From how many times longer than wide, and under how many pixels across, a triangle of the picture
/// is a line. Both: a long plank under a whole picture is stretched, and a small face has few pixels.
const LINE: f64 = 20.0;
const ACROSS: f64 = 4.0;

/// Lines are a gradient, unless the same picture is seen on this share of the surface at least, with
/// this share at least of the pixels by metre that they have. A box laid from its top has as many on it
/// as along its sides; a face left on a colour of a palette has far fewer than a gradient.
const SEEN: f64 = 0.1;
const AS_DENSE: f64 = 0.25;

/// A part whose surface has fewer pixels than this from side to side shows colours of a palette, on
/// which its faces were made small.
const DRAWING: f64 = 16.0;

/// In repeats of the picture. Farther, the numbers of a file do not tell one pixel from the next.
const FARTHEST: f32 = 1e4;

/// Beyond, how many times says nothing more.
const MOST_TIMES: f64 = 1e6;

/// What the rounding of a file may change of a number that is just what is asked.
const ROUNDING: f64 = 1e-4;

/// The bytes that the sentences and the names of the findings may take: many parts may show one mesh
/// of many materials, and a name may be as long as the file.
const MOST_TEXT: usize = 16 << 20;

/// How far from each other the logarithms of two numbers are to be counted apart: a hundredth. A number
/// is judged by the mean of those it is counted with, which is itself when they are the same.
const STEP: f64 = 0.01;

/// A share of a surface, and the mean of something there. The mean is that of the logarithms: twice as
/// much and half as much make one.
#[derive(Clone, Copy, Debug, Default)]
struct Spread {
    area: f64,
    logs: f64,
}

impl Spread {
    fn add(&mut self, area: f64, value: f64) {
        self.area += area;
        self.logs += area * value.ln();
    }

    fn add_all(&mut self, other: &Self) {
        self.area += other.area;
        self.logs += other.logs;
    }

    fn mean(&self) -> f64 {
        (self.logs / self.area).exp()
    }
}

/// How the picture of a material lies on a part.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Worn {
    /// Of the material on the part, in square metres, as the others are.
    area: f64,
    /// Where the picture is seen, and its pixels by metre.
    seen: Spread,
    /// Where it is stretched, and how many times.
    stretched: Spread,
    /// Where only a line of it is, and the pixels by metre along it.
    lines: Spread,
}

/// How the picture of a material lies on a part, for what a project asks: how many of its pixels a metre
/// has, and how far it is stretched.
#[derive(Clone, Debug)]
pub(crate) struct Laid {
    /// Its rank in the model.
    pub part: usize,
    /// Its key.
    pub material: Arc<str>,
    /// Of the material on the part, in square metres.
    area: f64,
    /// Where the picture is seen: the surface that has each density.
    seen: Arc<[Spread]>,
    /// The same surface, by how many times it is stretched, the fewest first.
    times: Arc<[Spread]>,
}

impl Laid {
    /// The pixels by metre where they are not those that are asked, and the share of the surface. When
    /// there are too few in one place and too many in another, those of the larger one.
    pub fn outside(&self, [from, to]: [f64; 2]) -> Option<(f64, f64)> {
        let [mut sparse, mut dense] = [Spread::default(); 2];
        for spread in self.seen.iter() {
            let mean = spread.mean();
            if mean < from * (1.0 - ROUNDING) {
                sparse.add_all(spread);
            } else if mean > to * (1.0 + ROUNDING) {
                dense.add_all(spread);
            }
        }
        if sparse.area + dense.area <= SHARE * self.area {
            return None;
        }
        let larger = if sparse.area >= dense.area {
            sparse
        } else {
            dense
        };
        Some((larger.mean(), larger.area / self.area))
    }

    /// How many times the picture is stretched where it is more than `most`, and the share of the surface
    /// that is, when it is more than `share`.
    pub fn stretched(&self, most: f64, share: f64) -> Option<(f64, f64)> {
        if !self.is_drawing() {
            return None;
        }
        let over = self.beyond(most);
        (over.area > share * self.area * (1.0 + ROUNDING))
            .then(|| (over.mean(), over.area / self.area))
    }

    /// The least that lets this picture through, on so much of the surface. None for one that nobody
    /// judges.
    pub fn times(&self, share: f64) -> Option<f64> {
        let mut over = 0.0;
        let mut steps = self.times.iter().rev();
        let step = steps.find(|step| {
            over += step.area;
            over > share * self.area * (1.0 + ROUNDING)
        });
        let least = || step.map_or(1.0, Spread::mean);
        self.is_drawing().then(least)
    }

    /// The share of the surface on which the picture is stretched more than `most` times. None for one
    /// that nobody judges.
    pub fn share(&self, most: f64) -> Option<f64> {
        (self.is_drawing()).then(|| self.beyond(most).area / self.area)
    }

    fn beyond(&self, most: f64) -> Spread {
        let mut over = Spread::default();
        for step in self.times.iter() {
            if step.mean() > most * (1.0 + ROUNDING) {
                over.add_all(step);
            }
        }
        over
    }

    fn is_drawing(&self) -> bool {
        let mut seen = Spread::default();
        self.seen.iter().for_each(|step| seen.add_all(step));
        is_drawing(&seen, self.area)
    }
}

/// Whether a part shows enough of a picture for it to be a drawing: else its faces were put on the
/// colours of a palette. `area` is that of the material on the part.
fn is_drawing(seen: &Spread, area: f64) -> bool {
    seen.mean() * area.sqrt() >= DRAWING
}

/// How the picture lies on a triangle.
enum On {
    AtOnePoint,
    /// With its pixels by metre along the line.
    OnALine(f64),
    Seen {
        times: f64,
        /// Pixels by metre, the mean of all ways.
        density: f64,
    },
}

impl Worn {
    /// How many times the picture is stretched, and on which share of the surface.
    pub fn stretched(&self) -> Option<(f64, f64)> {
        let is_drawing = || is_drawing(&self.seen, self.area);
        let is_said = self.stretched.area > SHARE * self.area && is_drawing();
        is_said.then(|| (self.stretched.mean(), self.stretched.area / self.area))
    }

    /// The share of the surface whose coordinates hold none.
    pub fn flat(&self) -> Option<f64> {
        let is_seen = || {
            self.seen.area > SEEN * self.area && self.seen.mean() >= AS_DENSE * self.lines.mean()
        };
        let is_said = self.lines.area > SHARE * self.area && is_seen();
        is_said.then(|| self.lines.area / self.area)
    }

    fn add(&mut self, area: f64, on_it: Option<On>) {
        self.area += area;
        match on_it {
            None | Some(On::AtOnePoint) => {}
            Some(On::OnALine(density)) => self.lines.add(area, density),
            Some(On::Seen { times, density }) => {
                self.seen.add(area, density);
                if times >= STRETCHED {
                    self.stretched.add(area, times);
                }
            }
        }
    }
}

/// Two sides of a triangle in metres and the same two in pixels. `twice` is twice its area, over 0.
fn on([e, f]: [DVec3; 2], twice: f64, [p, q]: [DVec2; 2]) -> On {
    let longest = p.length().max(q.length()).max((q - p).length());
    if longest < POINT {
        return On::AtOnePoint;
    }
    // The pixels of a metre along the first side, then across it.
    let side = e.length();
    let along = p / side;
    let across = (q - along * (e.dot(f) / side)) * (side / twice);
    // The largest and the smallest number of pixels that a metre has, whatever its way: the sum of
    // their squares, and their product.
    let squares = along.length_squared() + across.length_squared();
    let covered = p.perp_dot(q).abs();
    let product = covered / twice;
    let half = (squares / (2.0 * product)).max(1.0);
    let times = (half + (half * half - 1.0).sqrt()).min(MOST_TIMES);
    if times >= LINE && covered / longest < ACROSS {
        On::OnALine(squares.sqrt())
    } else {
        On::Seen {
            times,
            density: product.sqrt(),
        }
    }
}

/// None for a picture that holds no drawing, or that is not read: it has a warning of its own. Without
/// its size, nothing tells whether the coordinates are right for it.
fn size(folder: &Folder, texture: &Texture) -> Option<DVec2> {
    let (width, height) = size_in_pixels(folder, texture)?;
    (width.min(height) > FEW).then(|| DVec2::new(width.into(), height.into()))
}

/// Findings that are each about a part and a material.
pub(crate) struct Listed {
    pub findings: Vec<Finding>,
    room: usize,
}

impl Listed {
    pub fn new() -> Self {
        Self {
            findings: Vec::new(),
            room: MOST_TEXT,
        }
    }

    /// It breaks when there is no room for more, which is said.
    pub fn add(&mut self, finding: Finding, part: &str, material: &str) -> ControlFlow<()> {
        let length = finding.what.len() + part.len() + material.len();
        let Some(left) = self.room.checked_sub(length) else {
            let what = "what else there is to say of its pictures is not listed";
            let finding = Finding::new(FindingKind::NotRead, "", what);
            self.findings.push(finding);
            return ControlFlow::Break(());
        };
        self.room = left;
        let finding = finding.about(Some(part.to_owned()), Some(material.to_owned()));
        self.findings.push(finding);
        ControlFlow::Continue(())
    }
}

pub(crate) struct Found {
    pub findings: Vec<Finding>,
    /// Why the materials that the project leaves out are not known, when something is said of one that
    /// it may leave out. None of them is then.
    pub not_left_out: Option<String>,
}

/// What is known of the parts of the model before.
pub(crate) type Known = OfParts<Key, Vec<Lies>, ()>;

/// What the way the pictures lie on a part goes by. Where the part is does not count, but how it is turned and
/// how large it is.
#[derive(PartialEq, Eq, Hash)]
pub(crate) struct Key {
    /// The number of its mesh, which has the material of each surface by its place in the model.
    mesh: String,
    axes: [u32; 9],
    /// Of each surface, from its coordinates to the pixels of its picture: see [`Onto`].
    onto: Vec<Option<(usize, [u64; 4])>>,
}

/// How the picture of a material lies on a part, for all that is asked of it: what is said of it, and its numbers.
pub(crate) struct Lies {
    /// Its rank in the model.
    material: usize,
    worn: Worn,
    /// See [`Laid`].
    seen: Arc<[Spread]>,
    times: Arc<[Spread]>,
}

/// About how many bytes what is known takes.
pub(crate) fn held(known: &Known) -> usize {
    let of_lies = |it: &Lies| size_of::<Lies>() + size_of_val(&*it.seen) + size_of_val(&*it.times);
    known.held(
        |key, all| {
            let own = key.mesh.len() + size_of_val(&*key.onto);
            own + all.iter().map(of_lies).sum::<usize>()
        },
        |_| 0,
    )
}

/// How the pictures lie on each part, in the order of the parts, in one look for all that is asked of it. None
/// once it is given up.
fn known_or_found(
    model: &Model,
    folder: &Folder,
    checking: &Checking,
    known: &mut Known,
) -> Option<Vec<Arc<Vec<Lies>>>> {
    let mut onto = of_materials(model, folder);
    let mut worn = vec![(Worn::default(), Steps::default()); model.materials.len()];
    let add = |(worn, steps): &mut (Worn, Steps), area: f64, on_it: Option<On>| {
        steps.add(area, on_it.as_ref());
        worn.add(area, on_it);
    };
    known.begin();
    let mut found = Vec::with_capacity(model.parts.len());
    for part in &model.parts {
        checking.go_on()?;
        let Some(at) = part.mesh else {
            found.push(Arc::default());
            continue;
        };
        let mesh = &model.meshes[at];
        let surfaces = mesh.surfaces.iter().enumerate();
        let onto = surfaces.map(|(rank, surface)| onto(at, rank, surface.material?));
        let onto: Vec<Onto> = onto.collect();
        let key = checking.number_of(at).map(|mesh| Key {
            mesh,
            axes: Mat3::from_mat4(part.world)
                .to_cols_array()
                .map(f32::to_bits),
            onto: onto.iter().map(|onto| onto.map(bits)).collect(),
        });
        let (_, lies) = known.part(key, || {
            let mut used = wear(part, mesh, |rank, _| onto[rank], &add, &mut worn);
            // A material that comes twice is all there the first time.
            let mut once = BTreeSet::new();
            used.retain(|material| once.insert(*material));
            let all = used.into_iter().map(|material| {
                let (worn, steps) = mem::take(&mut worn[material]);
                Lies {
                    material,
                    worn,
                    seen: steps.seen.into_values().collect(),
                    times: steps.times.into_values().collect(),
                }
            });
            all.collect()
        });
        found.push(lies);
    }
    known.end();
    Some(found)
}

fn bits((set, [right, down]): (usize, [DVec2; 2])) -> (usize, [u64; 4]) {
    let sides = [right.x, right.y, down.x, down.y];
    (set, sides.map(f64::to_bits))
}

/// What `say` finds in the way the picture of each material lies on each part, given with the path of
/// that part. None once it is given up.
pub(crate) fn find(
    model: &Model,
    (folder, checking): (&Folder, &Checking),
    parts: &[PartFacts],
    say: impl Fn(&Worn, &str, &Material) -> Vec<Finding>,
) -> Option<Found> {
    let mut listed = Listed::new();
    let mut not_left_out = None;
    let mut left_out: Option<LeftOut> = None;
    let mut found = |worn: &Worn, part: usize, material: usize| {
        let part = &parts[part].path;
        let material = &model.materials[material];
        let said = say(worn, part, material);
        if said.is_empty() {
            return ControlFlow::Continue(());
        }
        // Read only when it matters: most models are right.
        let left_out = left_out.get_or_insert_with(|| {
            project::left_out(folder).unwrap_or_else(|error| {
                not_left_out = Some(error.to_string());
                LeftOut::default()
            })
        });
        if left_out.has(material) {
            return ControlFlow::Continue(());
        }
        let key = material.key();
        let mut said = said.into_iter();
        said.try_for_each(|finding| listed.add(finding, part, &key))
    };
    if checking.keeps() {
        let look = |kept: &mut Kept| known_or_found(model, folder, checking, &mut kept.pictures);
        let all = checking.parts.with(look)?;
        let mut all = all.iter().enumerate().flat_map(|(at, lies)| {
            let lies = lies.iter();
            lies.map(move |it| (at, it))
        });
        // It breaks once there is no room to say more.
        let _ = all.try_for_each(|(at, it)| found(&it.worn, at, it.material));
    } else {
        // What nobody asks for is not looked for.
        let onto = of_materials(model, folder);
        each(model, onto, Worn::add, |worn, part, material| {
            found(&worn, part, material)
        });
    }
    Some(Found {
        findings: listed.findings,
        not_left_out,
    })
}

/// How the picture of each material lies on each part, but for the materials that the project leaves
/// out. When they are not known, all are there: it is said with the warnings.
pub(crate) fn laid(model: &Model, folder: &Folder) -> Vec<Laid> {
    laid_onto(model, folder, of_materials(model, folder))
}

/// The same, of what is known of the parts. None once it is given up.
pub(crate) fn laid_after(model: &Model, folder: &Folder, checking: &Checking) -> Option<Vec<Laid>> {
    if !checking.keeps() {
        return Some(laid(model, folder));
    }
    let look = |kept: &mut Kept| known_or_found(model, folder, checking, &mut kept.pictures);
    let all = checking.parts.with(look)?;
    let mut listed = ToList::new(model, folder);
    for (part, lies) in all.iter().enumerate() {
        for it in lies.iter() {
            let steps = [it.seen.clone(), it.times.clone()];
            listed.add((part, it.material), it.worn.area, steps);
        }
    }
    Some(listed.laid)
}

/// The same for the one picture that its script asks for, in place of those of its materials: a
/// material without a picture is not in it.
pub(crate) fn laid_in(model: &Model, folder: &Folder, picture: &Picture) -> Vec<Laid> {
    let by_surface = picture.by_surface();
    let onto = |mesh: usize, rank: usize, _: usize| {
        let by_metre = *by_surface.get(&(mesh, rank))?;
        Some((0, [DVec2::X * by_metre, DVec2::Y * by_metre]))
    };
    laid_onto(model, folder, onto)
}

fn laid_onto(
    model: &Model,
    folder: &Folder,
    onto: impl FnMut(usize, usize, usize) -> Onto,
) -> Vec<Laid> {
    let mut listed = ToList::new(model, folder);
    let add = |(area, steps): &mut (f64, Steps), more: f64, on_it: Option<On>| {
        *area += more;
        steps.add(more, on_it.as_ref());
    };
    each(model, onto, add, |(area, steps), part, material| {
        let steps = [steps.seen, steps.times].map(|steps| steps.into_values().collect());
        listed.add((part, material), area, steps);
        ControlFlow::Continue(())
    });
    listed.laid
}

/// The surface where a picture is seen, by its pixels by metre and by how many times it is stretched.
#[derive(Clone, Debug, Default)]
struct Steps {
    seen: BTreeMap<i32, Spread>,
    times: BTreeMap<i32, Spread>,
}

impl Steps {
    fn add(&mut self, area: f64, on_it: Option<&On>) {
        let in_step = |steps: &mut BTreeMap<i32, Spread>, value: f64| {
            let step = (value.ln() / STEP).round() as i32;
            steps.entry(step).or_default().add(area, value);
        };
        if let Some(On::Seen { times, density }) = on_it {
            in_step(&mut self.seen, *density);
            in_step(&mut self.times, *times);
        }
    }
}

/// The pictures that lie on the parts, but for those of the materials that the project leaves out.
struct ToList<'a> {
    model: &'a Model,
    folder: &'a Folder,
    /// Read once something is there.
    left_out: Option<LeftOut>,
    keys: Vec<Option<Arc<str>>>,
    laid: Vec<Laid>,
}

impl<'a> ToList<'a> {
    fn new(model: &'a Model, folder: &'a Folder) -> Self {
        Self {
            model,
            folder,
            left_out: None,
            keys: vec![None; model.materials.len()],
            laid: Vec::new(),
        }
    }

    fn add(&mut self, (part, at): (usize, usize), area: f64, [seen, times]: [Arc<[Spread]>; 2]) {
        let folder = self.folder;
        let left_out = self
            .left_out
            .get_or_insert_with(|| project::left_out(folder).unwrap_or_default());
        let material = &self.model.materials[at];
        if !seen.is_empty() && !left_out.has(material) {
            let key = || material.key().into();
            self.laid.push(Laid {
                part,
                material: self.keys[at].get_or_insert_with(key).clone(),
                area,
                seen,
                times,
            });
        }
    }
}

/// From the coordinates of a surface to the pixels of its picture: the set of coordinates, and the
/// pixels that a step of one along each of them is.
type Onto = Option<(usize, [DVec2; 2])>;

/// How the picture of each material lies, by the material: that of the colour, or else the first of
/// the others, in the size of its file.
fn of_materials(model: &Model, folder: &Folder) -> impl FnMut(usize, usize, usize) -> Onto {
    let mut sizes: Vec<Option<Option<DVec2>>> = vec![None; model.textures.len()];
    move |_, _, material| {
        let map = maps(&model.materials[material]).next()?;
        let texture = model.textures.get(map.texture)?;
        let pixels = (*sizes[map.texture].get_or_insert_with(|| size(folder, texture)))?;
        let turn = map.uv_transform.matrix2;
        let onto = [turn.x_axis, turn.y_axis].map(|axis| axis.as_dvec2() * pixels);
        Some((map.uv_set, onto))
    }
}

/// Gives to `found` each material of each part, by their ranks, with what `add` made of its triangles:
/// their surface, and how the picture lies on them where it can be told. `onto` gives it for a surface,
/// by its mesh, its rank there and its material. A part is measured as it stands in the model.
fn each<T: Clone + Default>(
    model: &Model,
    mut onto: impl FnMut(usize, usize, usize) -> Onto,
    add: impl Fn(&mut T, f64, Option<On>),
    mut found: impl FnMut(T, usize, usize) -> ControlFlow<()>,
) {
    // By material, for one part at a time.
    let mut worn = vec![T::default(); model.materials.len()];
    for (at, part) in model.parts.iter().enumerate() {
        let Some(mesh) = part.mesh else { continue };
        let surfaces = &model.meshes[mesh];
        let onto = |rank: usize, material: usize| onto(mesh, rank, material);
        for material in wear(part, surfaces, onto, &add, &mut worn) {
            // A material that comes twice has nothing left the second time.
            if found(mem::take(&mut worn[material]), at, material).is_break() {
                return;
            }
        }
    }
}

/// Adds the triangles of a part to its materials in `worn`, and gives these materials, by the surface. `onto` is
/// asked for the rank of a surface and its material.
fn wear<T>(
    part: &Part,
    mesh: &Mesh,
    mut onto: impl FnMut(usize, usize) -> Onto,
    add: &impl Fn(&mut T, f64, Option<On>),
    worn: &mut [T],
) -> Vec<usize> {
    let mut used = Vec::new();
    let world = DMat3::from_mat4(part.world.as_dmat4());
    for (rank, surface) in mesh.surfaces.iter().enumerate() {
        let Some(material) = surface.material else {
            continue;
        };
        let Some((set, [right, down])) = onto(rank, material) else {
            continue;
        };
        let Some(spots) = surface.uv_sets.get(set) else {
            continue;
        };
        used.push(material);
        let worn = &mut worn[material];
        for triangle in &surface.triangles {
            let [a, b, c] = triangle.map(|at| surface.positions[at as usize].as_dvec3());
            let sides = [world * (b - a), world * (c - a)];
            let twice = sides[0].cross(sides[1]).length();
            if !(twice > 0.0 && twice.is_finite()) {
                continue;
            }
            let spots = triangle.map(|at| spots[at as usize]);
            let is_near = |spot: &Vec2| spot.abs().cmple(Vec2::splat(FARTHEST)).all();
            let on_picture = spots.iter().all(is_near).then(|| {
                let [a, b, c] = spots.map(|spot| spot.as_dvec2());
                [b - a, c - a].map(|step| right * step.x + down * step.y)
            });
            let on_picture = on_picture.filter(|it| it.iter().all(|side| side.is_finite()));
            let on_it = on_picture.map(|on_picture| on(sides, twice, on_picture));
            add(worn, twice / 2.0, on_it);
        }
    }
    used
}
