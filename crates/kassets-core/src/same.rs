//! Which objects of a model are the same piece, wherever they are and however they are turned.
//! What is the same, what is not and how far it is sure: `docs/same.md`.
//!
//! Three steps, each on what the one before left together. What can be counted sorts the objects:
//! the triangles of each material, and the tree of what they hold. Then those that show the same
//! meshes are told by their places alone. The others are compared for real, point by point.

mod fit;
mod skin;

use std::cell::Cell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

use glam::{DMat3, DMat4, DVec3, Mat4, Vec3};

use crate::model::{Model, Surface};
use fit::Known;
use skin::{Measure, Skin};

/// Points nearer than this are at one place: a share of the reach, which is how far an object goes
/// from its centre.
const TOLERANCE: f64 = 1e-3;

/// Two numbers of the same object are within this share of each other. Larger than what the
/// tolerance does to them: it only saves comparisons.
const ALIKE: f64 = 5e-3;

/// An object of more triangles is only the same as those that show the same meshes: comparing it
/// takes some hundred bytes for each.
const MOST_TRIANGLES: usize = 1_500_000;

/// The triangles that are kept ready to be compared with the next ones.
const MOST_READY: usize = 2_000_000;

/// The others an object is compared with, among those nearly as large.
const MOST_NEAR: usize = 256;

/// The steps a comparison may take, and so many more for each of its triangles. One step is about
/// a point looked at.
const STEPS: u64 = 50_000_000;
const STEPS_BY_TRIANGLE: u64 = 100;

/// The steps for a model, and so many more for each triangle that is shown, up to so many of them.
const ALL_STEPS: u64 = 500_000_000;
const MOST_COUNTED: usize = 5_000_000;

/// The triangles of one material, as whoever holds a model keeps them.
pub trait Shape {
    /// By the vertices.
    fn triangles(&self) -> &[[u32; 3]];
    fn place(&self, vertex: u32) -> Vec3;
    fn normal(&self, vertex: u32) -> Vec3;
    /// Its colour and its opacity. White when it has none.
    fn colour(&self, vertex: u32) -> [u8; 4];
}

impl Shape for &Surface {
    fn triangles(&self) -> &[[u32; 3]] {
        &self.triangles
    }

    fn place(&self, vertex: u32) -> Vec3 {
        self.positions[vertex as usize]
    }

    fn normal(&self, vertex: u32) -> Vec3 {
        self.normals[vertex as usize]
    }

    fn colour(&self, vertex: u32) -> [u8; 4] {
        let colour = self.colours.get(vertex as usize);
        colour.map_or([255; 4], |colour| {
            let steps = colour
                .to_array()
                .map(|value| (value * 65535.0).round() as u16);
            steps.map(|value| (value >> 8) as u8)
        })
    }
}

/// An object of a model.
#[derive(Clone, Debug)]
pub struct Object {
    /// The one that holds it, which comes before it.
    pub parent: Option<usize>,
    /// From its space to the one of the model.
    pub world: Mat4,
    /// What it shows itself: each shape by its index, and the material that is on it.
    pub shows: Vec<(usize, Option<usize>)>,
}

/// What objects show, each shape with its material. Several objects may show the same one.
type Mesh<'a, S> = Vec<(Option<usize>, &'a S)>;

/// The objects of a model that are the same.
#[derive(Clone, Debug, Default)]
pub struct Same {
    groups: Vec<Vec<Twin>>,
    /// The group of each part that has one.
    group_of: HashMap<usize, usize>,
    /// Whether a limit left something out.
    is_cut: bool,
}

/// One of several objects that are the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Twin {
    /// By its index among the objects.
    pub part: usize,
    /// Whether it is as in a mirror: no turn makes it the other one.
    pub mirrored: bool,
}

impl Same {
    /// Compares the objects of a model. It may take seconds on a large one: away from the window.
    pub fn of<S: Shape>(objects: &[Object], shapes: &[S]) -> Self {
        let objects = Objects::of(objects, shapes);
        let mut groups = Vec::new();
        for alike in objects.by_key() {
            for class in objects.compare(alike) {
                groups.extend(class.group());
            }
        }
        groups.sort_unstable_by_key(|group| group[0].part);
        let group_of = groups.iter().enumerate().flat_map(|(index, group)| {
            let parts = group.iter();
            parts.map(move |twin| (twin.part, index))
        });
        Self {
            group_of: group_of.collect(),
            groups,
            is_cut: objects.steps.has_missed.get(),
        }
    }

    /// The same for a model as it is read, by whoever does not draw it.
    pub fn of_model(model: &Model) -> Self {
        let mut shapes: Vec<&Surface> = Vec::new();
        let meshes = model.meshes.iter().map(|mesh| {
            let surfaces = mesh.surfaces.iter();
            let surfaces = surfaces.filter(|surface| !surface.triangles.is_empty());
            let shows = surfaces.map(|surface| {
                shapes.push(surface);
                (shapes.len() - 1, surface.material)
            });
            shows.collect()
        });
        let meshes: Vec<Vec<(usize, Option<usize>)>> = meshes.collect();
        let objects = model.parts.iter().map(|part| Object {
            parent: part.parent,
            world: part.world,
            shows: part.mesh.map_or(Vec::new(), |mesh| meshes[mesh].clone()),
        });
        Self::of(&objects.collect::<Vec<_>>(), &shapes)
    }

    /// Whether all that could be the same was compared. When a limit was reached, an object may be
    /// missing from the groups, or be said mirrored when it is its own mirror.
    pub fn is_complete(&self) -> bool {
        !self.is_cut
    }

    /// Those of each group in the order of the model, two at least. `mirrored` is said from the
    /// first one.
    pub fn groups(&self) -> &[Vec<Twin>] {
        &self.groups
    }

    /// The objects that are the same as this one, without it. `mirrored` is said from this one.
    pub fn others(&self, part: usize) -> impl Iterator<Item = Twin> {
        let group = self.group_of.get(&part);
        let group = group.map_or(&[][..], |&group| &self.groups[group]);
        let own = group.iter().find(|twin| twin.part == part);
        let own = own.is_some_and(|twin| twin.mirrored);
        let others = group.iter().filter(move |twin| twin.part != part);
        others.map(move |twin| Twin {
            part: twin.part,
            mirrored: twin.mirrored != own,
        })
    }
}

/// Objects known to be the same. `mirrored` is said from the first one put in.
struct Class {
    twins: Vec<Twin>,
}

impl Class {
    fn new(part: usize) -> Self {
        Self {
            twins: vec![Twin {
                part,
                mirrored: false,
            }],
        }
    }

    fn first(&self) -> usize {
        self.twins[0].part
    }

    fn has_mirrored(&self) -> bool {
        self.twins.iter().any(|twin| twin.mirrored)
    }

    /// Adds the objects of another class, whose first one is mirrored or not from the one of this.
    fn take(&mut self, other: Self, mirrored: bool) {
        self.twins.extend(other.twins.into_iter().map(|twin| Twin {
            part: twin.part,
            mirrored: twin.mirrored != mirrored,
        }));
    }

    /// In the order of the model, unless the object is alone.
    fn group(mut self) -> Option<Vec<Twin>> {
        if self.twins.len() < 2 {
            return None;
        }
        self.twins.sort_unstable_by_key(|twin| twin.part);
        let first = self.twins[0].mirrored;
        for twin in &mut self.twins {
            twin.mirrored ^= first;
        }
        Some(self.twins)
    }
}

/// What is left of the steps. Without any, nothing more is said the same.
struct Steps {
    all: Cell<u64>,
    /// For the comparison under way.
    one: Cell<u64>,
    /// Whether something was not compared, for want of steps or by another limit.
    has_missed: Cell<bool>,
}

impl Steps {
    fn begin(&self, triangles: usize) {
        let one = STEPS + STEPS_BY_TRIANGLE * triangles as u64;
        self.one.set(one.min(self.all.get()));
    }

    fn take(&self, steps: usize) -> Option<()> {
        let steps = steps as u64;
        self.all.set(self.all.get().saturating_sub(steps));
        let left = self.one.get().checked_sub(steps);
        self.one.set(left.unwrap_or(0));
        if left.is_none() {
            self.has_missed.set(true);
        }
        left.map(|_| ())
    }
}

/// The parts that show something, themselves or by what they hold.
struct Objects<'a, S> {
    all: &'a [Object],
    meshes: Vec<Mesh<'a, S>>,
    /// What each part shows itself.
    mesh_of: Vec<Option<usize>>,
    /// Each one, then all it holds.
    order: Vec<usize>,
    /// Where each part and what it holds are in the order. Empty for one that shows nothing.
    places: Vec<Range<usize>>,
    /// The triangles of each part, with those of what it holds.
    shown: Vec<usize>,
    /// The same for two parts that hold the same tree, with as many triangles of each material.
    keys: Vec<u32>,
    /// The box around each mesh. None when it shows nothing, or is not made of numbers.
    boxes: Vec<Option<[DVec3; 2]>>,
    /// Whether something of a part, or of what it holds, is not a number.
    broken: Vec<bool>,
    steps: Steps,
}

impl<'a, S: Shape> Objects<'a, S> {
    fn of(all: &'a [Object], shapes: &'a [S]) -> Self {
        let count = all.len();
        let (meshes, mesh_of) = meshes(all, shapes);
        let triangles = |(_, shape): &(Option<usize>, &S)| shape.triangles().len();
        let of_mesh = meshes.iter().map(|mesh| mesh.iter().map(triangles).sum());
        let of_mesh: Vec<usize> = of_mesh.collect();
        let own = |part: usize| mesh_of[part].map_or(0, |mesh: usize| of_mesh[mesh]);
        // A part comes after its parent.
        let mut shown: Vec<usize> = (0..count).map(own).collect();
        let mut sizes = vec![0; count];
        for part in (0..count).rev() {
            sizes[part] += usize::from(shown[part] > 0);
            if let Some(parent) = all[part].parent {
                shown[parent] += shown[part];
                sizes[parent] += sizes[part];
            }
        }

        // The next free place for what each part holds, and for the parts without a parent.
        let mut next = vec![0; count];
        let mut next_root = 0;
        let mut places = vec![0..0; count];
        for part in 0..count {
            if shown[part] == 0 {
                continue;
            }
            let free = match all[part].parent {
                Some(parent) => &mut next[parent],
                None => &mut next_root,
            };
            let start = *free;
            *free += sizes[part];
            next[part] = start + 1;
            places[part] = start..start + sizes[part];
        }
        let mut order = vec![0; next_root];
        for (part, place) in places.iter().enumerate() {
            if !place.is_empty() {
                order[place.start] = part;
            }
        }

        let boxes: Vec<_> = meshes.iter().map(|mesh| box_of(mesh)).collect();
        let is_broken = |part: usize| {
            let mesh = mesh_of[part].filter(|&mesh| of_mesh[mesh] > 0);
            !all[part].world.is_finite() || mesh.is_some_and(|mesh| boxes[mesh].is_none())
        };
        let mut broken: Vec<bool> = (0..count).map(is_broken).collect();
        for part in (0..count).rev() {
            if let (true, Some(parent)) = (broken[part], all[part].parent) {
                broken[parent] = true;
            }
        }

        let counted = (0..count).map(own).fold(0, usize::saturating_add);
        let counted = counted.min(MOST_COUNTED) as u64;
        Self {
            all,
            order,
            places,
            keys: keys(all, (&meshes, &mesh_of), &shown),
            meshes,
            mesh_of,
            shown,
            boxes,
            broken,
            steps: Steps {
                all: Cell::new(ALL_STEPS + STEPS_BY_TRIANGLE * counted),
                one: Cell::new(0),
                has_missed: Cell::new(false),
            },
        }
    }

    /// The parts that have the same key as another one, together.
    fn by_key(&self) -> Vec<Vec<usize>> {
        let mut by_key = HashMap::<u32, Vec<usize>>::new();
        for (part, &key) in self.keys.iter().enumerate() {
            if self.shown[part] > 0 && !self.broken[part] {
                by_key.entry(key).or_default().push(part);
            }
        }
        let mut several: Vec<_> = by_key.into_values().filter(|all| all.len() > 1).collect();
        // The steps go to the same ones each time.
        several.sort_unstable();
        several
    }

    /// The same ones among parts that have the same key.
    fn compare(&self, parts: Vec<usize>) -> Vec<Class> {
        // They all hold as many.
        let held = parts.first().map_or(0, |&part| self.held(part).len());
        self.steps.begin(0);
        if self.steps.take(parts.len() * held).is_none() {
            return Vec::new();
        }
        let mut classes = self.by_shape(self.by_place(parts));
        for class in classes.iter_mut().filter(|class| class.has_mirrored()) {
            // A wheel is its own mirror: there is nothing to say of it.
            if self.is_its_own_mirror(class.first()) {
                for twin in &mut class.twins {
                    twin.mirrored = false;
                }
            }
        }
        classes
    }

    /// The part, then all it holds.
    fn held(&self, part: usize) -> &[usize] {
        &self.order[self.places[part].clone()]
    }

    /// The mesh a part shows itself.
    fn mesh(&self, part: usize) -> Option<usize> {
        let mesh = self.mesh_of[part]?;
        self.boxes[mesh].is_some().then_some(mesh)
    }

    fn world(&self, part: usize) -> DMat4 {
        self.all[part].world.as_dmat4()
    }

    // ------------------------------------------------------------ the same meshes

    /// Puts together the objects that show the same meshes in the same places.
    fn by_place(&self, parts: Vec<usize>) -> Vec<Class> {
        let sorted = parts.into_iter().map(|part| {
            let mut meshes = DefaultHasher::new();
            // What the places do to the lengths, whatever the turn.
            let mut stretch = 0.0;
            for &held in self.held(part) {
                let mesh = self.mesh(held);
                mesh.hash(&mut meshes);
                if mesh.is_some() {
                    let to_model = DMat3::from_mat4(self.world(held));
                    let sides = [to_model.x_axis, to_model.y_axis, to_model.z_axis];
                    stretch += sides.iter().map(|side| side.length_squared()).sum::<f64>();
                }
            }
            (meshes.finish(), stretch, part)
        });
        let mut sorted: Vec<(u64, f64, usize)> = sorted.collect();
        sorted.sort_unstable_by(|a, b| (a.0.cmp(&b.0)).then(a.1.total_cmp(&b.1)));

        let mut classes: Vec<(u64, f64, Class)> = Vec::new();
        for (meshes, stretch, part) in sorted {
            let near = classes.iter_mut().rev().take_while(|(other, least, _)| {
                *other == meshes && *least >= stretch * (1.0 - ALIKE)
            });
            let mut near = near.take(MOST_NEAR).map(|(.., class)| class);
            let found = near.find_map(|class| {
                let mirrored = self.placed(class.first(), part)?;
                Some((class, mirrored))
            });
            match found {
                Some((class, mirrored)) => class.take(Class::new(part), mirrored),
                None => classes.push((meshes, stretch, Class::new(part))),
            }
        }
        classes.into_iter().map(|(.., class)| class).collect()
    }

    /// Whether one way takes each mesh of an object to the same mesh of another one, and whether
    /// that way is through a mirror.
    fn placed(&self, from: usize, to: usize) -> Option<bool> {
        let (from, to) = (self.held(from), self.held(to));
        self.steps.begin(0);
        self.steps.take(from.len() * 8)?;
        let mut way: Option<Way> = None;
        let (mut reach, mut apart) = (0.0_f64, 0.0_f64);
        for (&from, &to) in from.iter().zip(to) {
            let mesh = self.mesh(from);
            if mesh != self.mesh(to) {
                return None;
            }
            let Some([min, max]) = mesh.and_then(|mesh| self.boxes[mesh]) else {
                continue;
            };
            let (from, to) = (self.world(from), self.world(to));
            let way = match way {
                Some(way) => way,
                None => *way.insert(Way::between(from, to, (min + max) / 2.0)?),
            };
            // Inside a box, nothing goes farther from its place than the corners do.
            for corner in 0..8 {
                let side = |bit: u32| f64::from(corner >> bit & 1);
                let at = min + (max - min) * DVec3::new(side(0), side(1), side(2));
                let (from, to) = (
                    from.transform_point3(at) - way.from,
                    to.transform_point3(at),
                );
                reach = reach.max(from.length());
                apart = apart.max((way.turn * from + way.to).distance(to));
            }
        }
        let way = way?;
        // The corners of a box go farther than what is in it.
        (reach > 0.0 && apart <= reach / 2.0 * TOLERANCE).then_some(way.mirrored)
    }

    // ------------------------------------------------------------ the same shapes

    /// Puts together the classes whose first objects have the same triangles.
    fn by_shape(&self, classes: Vec<Class>) -> Vec<Class> {
        if classes.len() < 2 {
            return classes;
        }
        let mut done = Vec::new();
        let mut measured = Vec::new();
        for class in classes {
            match self.measure(class.first()) {
                Some(measure) => measured.push((measure, class)),
                None => done.push(class),
            }
        }
        measured.sort_by(|a, b| a.0.spread.total_cmp(&b.0.spread));

        let mut near: Vec<Candidate> = Vec::new();
        // How far the last one that left for want of room went.
        let mut left_out: Option<f64> = None;
        for (measure, class) in measured {
            let too_small =
                |known: &Candidate| known.measure.spread < measure.spread * (1.0 - ALIKE);
            let gone = near.iter().take_while(|known| too_small(known)).count();
            done.extend(near.drain(..gone).map(|known| known.class));

            let mut skin = None;
            let mut found = None;
            for (index, known) in near.iter_mut().enumerate() {
                if !known.measure.is_like(&measure) {
                    continue;
                }
                let triangles = self.shown[class.first()];
                self.steps.begin(triangles);
                if skin.is_none() {
                    skin = self.skin(class.first(), &measure);
                }
                let (Some(skin), Some(known)) = (&skin, self.ready(known)) else {
                    continue;
                };
                if let Some(mirrored) = known.is_the_same(skin, &self.steps) {
                    found = Some((index, mirrored));
                    break;
                }
            }
            match found {
                Some((index, mirrored)) => near[index].class.take(class, mirrored),
                None => {
                    if left_out.is_some_and(|spread| spread >= measure.spread * (1.0 - ALIKE)) {
                        self.steps.has_missed.set(true);
                    }
                    if near.len() == MOST_NEAR {
                        let oldest = near.remove(0);
                        left_out = Some(oldest.measure.spread);
                        done.push(oldest.class);
                    }
                    near.push(Candidate {
                        measure,
                        class,
                        known: None,
                    });
                }
            }
            // The oldest are the farthest from the next one.
            let mut left = MOST_READY;
            for known in near.iter_mut().rev().filter(|known| known.known.is_some()) {
                match left.checked_sub(self.shown[known.class.first()]) {
                    Some(less) => left = less,
                    None => known.known = None,
                }
            }
        }
        done.extend(near.into_iter().map(|known| known.class));
        done
    }

    fn ready<'k>(&self, candidate: &'k mut Candidate) -> Option<&'k Known> {
        if candidate.known.is_none() {
            let skin = self.skin(candidate.class.first(), &candidate.measure)?;
            candidate.known = Known::new(skin, &self.steps);
        }
        candidate.known.as_ref()
    }

    fn is_its_own_mirror(&self, part: usize) -> bool {
        let is_it = || {
            let measure = self.measure(part)?;
            self.steps.begin(self.shown[part]);
            let skin = self.skin(part, &measure)?;
            let known = Known::new(skin, &self.steps)?;
            known.is_its_own_mirror(&self.steps)
        };
        is_it().is_some()
    }

    fn measure(&self, part: usize) -> Option<Measure> {
        self.steps.begin(self.shown[part]);
        self.steps.take(self.shown[part])?;
        if self.shown[part] > MOST_TRIANGLES {
            self.steps.has_missed.set(true);
            return None;
        }
        let meshes = self.held(part).iter().filter_map(|&held| {
            let mesh = &self.meshes[self.mesh(held)?];
            Some((mesh.as_slice(), self.world(held)))
        });
        Measure::of(meshes)
    }

    fn skin(&self, part: usize, measure: &Measure) -> Option<Skin> {
        self.steps.take(self.shown[part])?;
        let held = self.held(part);
        let first = self.places[part].start;
        // What tells a piece of an object from another: the way to it, by the keys.
        let mut ways: Vec<u64> = Vec::with_capacity(held.len());
        for &held in held {
            let above = self.all[held].parent;
            let above = above.filter(|_| !ways.is_empty());
            let above = above.map(|parent| ways[self.places[parent].start - first]);
            ways.push(hash_of(&above.map(|above| (above, self.keys[held]))));
        }
        let meshes = held.iter().zip(ways).filter_map(|(&held, way)| {
            let mesh = &self.meshes[self.mesh(held)?];
            Some((mesh.as_slice(), self.world(held), way))
        });
        Skin::new(meshes, measure.centre)
    }
}

/// A class that the next ones are compared with.
struct Candidate {
    measure: Measure,
    class: Class,
    /// Made when it is first needed.
    known: Option<Known>,
}

/// A turn, or a mirror and a turn, that takes one point to another.
#[derive(Clone, Copy)]
struct Way {
    from: DVec3,
    turn: DMat3,
    to: DVec3,
    mirrored: bool,
}

impl Way {
    /// The nearest to what takes one place to another, around a point of the mesh. None when one of
    /// them is flattened.
    fn between(from: DMat4, to: DMat4, middle: DVec3) -> Option<Self> {
        let whole = DMat3::from_mat4(to) * DMat3::from_mat4(from).inverse();
        let mirrored = whole.determinant() < 0.0;
        let x = whole.x_axis.try_normalize()?;
        let y = (whole.y_axis - x * whole.y_axis.dot(x)).try_normalize()?;
        let z = x.cross(y) * if mirrored { -1.0 } else { 1.0 };
        Some(Self {
            from: from.transform_point3(middle),
            turn: DMat3::from_cols(x, y, z),
            to: to.transform_point3(middle),
            mirrored,
        })
    }
}

fn hash_of(value: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// What the objects show, each once, and which one each object has.
fn meshes<'a, S>(objects: &'a [Object], shapes: &'a [S]) -> (Vec<Mesh<'a, S>>, Vec<Option<usize>>) {
    let mut known: HashMap<&[(usize, Option<usize>)], usize> = HashMap::new();
    let mut meshes = Vec::new();
    let of_objects = objects.iter().map(|object| {
        let shows = object.shows.as_slice();
        (!shows.is_empty()).then(|| {
            *known.entry(shows).or_insert_with(|| {
                let shows = shows.iter();
                let shows = shows.map(|&(shape, material)| (material, &shapes[shape]));
                meshes.push(shows.collect());
                meshes.len() - 1
            })
        })
    });
    let of_objects = of_objects.collect();
    (meshes, of_objects)
}

/// None when it shows nothing, or when a corner is not a number.
fn box_of<S: Shape>(mesh: &[(Option<usize>, &S)]) -> Option<[DVec3; 2]> {
    let mut around: Option<[DVec3; 2]> = None;
    for (_, shape) in mesh {
        for &vertex in shape.triangles().iter().flatten() {
            let at = shape.place(vertex).as_dvec3();
            if !at.is_finite() {
                return None;
            }
            let [min, max] = around.unwrap_or([at; 2]);
            around = Some([min.min(at), max.max(at)]);
        }
    }
    around
}

/// A number for each part, the same when they hold the same tree of parts, each with as many
/// triangles of each material. What shows nothing is left out.
fn keys<S: Shape>(
    objects: &[Object],
    (meshes, mesh_of): (&[Mesh<S>], &[Option<usize>]),
    shown: &[usize],
) -> Vec<u32> {
    let mut of_counts = HashMap::new();
    let counts = meshes.iter().map(|mesh| {
        let counts = mesh.iter();
        let counts = counts.map(|(material, shape)| (*material, shape.triangles().len()));
        let mut counts: Vec<(Option<usize>, usize)> = counts.filter(|it| it.1 > 0).collect();
        // Two shapes of one material are one.
        counts.sort_unstable();
        counts.dedup_by(|next, kept| {
            let same = next.0 == kept.0;
            kept.1 += if same { next.1 } else { 0 };
            same
        });
        let new = of_counts.len() as u32;
        (!counts.is_empty()).then(|| *of_counts.entry(counts).or_insert(new))
    });
    let counts: Vec<Option<u32>> = counts.collect();

    let mut known = HashMap::new();
    let mut keys = vec![0; objects.len()];
    let mut held: Vec<Vec<u32>> = vec![Vec::new(); objects.len()];
    for (index, object) in objects.iter().enumerate().rev() {
        if shown[index] == 0 {
            continue;
        }
        let mut held_here = std::mem::take(&mut held[index]);
        held_here.sort_unstable();
        let own = mesh_of[index].and_then(|mesh| counts[mesh]);
        let new = known.len() as u32;
        keys[index] = *known.entry((own, held_here)).or_insert(new);
        if let Some(parent) = object.parent {
            held[parent].push(keys[index]);
        }
    }
    keys
}
