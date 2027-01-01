//! The shapes that the runs before made, for the next one to take them: a wheel does not change when the
//! back leans. The same function with the same numbers gives the same shape, to the last bit. A function
//! of a script says no such thing, as it may read what is around it: each `make` runs each time, and
//! `:warp` with it. The mesh of a part whose shapes were all taken so, at the same places and with the same
//! materials, is that of the run before too.

use std::collections::HashMap;
use std::hash::Hash;
use std::mem;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use kassets_core::model::{Mesh, Surface};
use kassets_core::solids::{Budget, Detail, Refusal, Solid, Told};

use crate::check::{Call, Taken};

/// The most that they weigh together, in bytes: four fifths for the shapes, and one for the meshes. The shapes
/// are counted by what the budget of a run gives for them, which is over what they hold once they are made, and
/// the meshes by what they hold.
const MOST: u64 = 320 << 20;

/// What one takes beside its points and its numbers.
const ONE: u64 = 512;

/// The shapes that were made, and the meshes that were laid from them. Every clone holds the same ones. Nothing
/// of a script is in it, so a text that changes makes nothing of it wrong.
#[derive(Clone)]
pub struct Remembered(Arc<Mutex<Memory>>);

struct Memory {
    shapes: Ages<Key, Solid>,
    meshes: Ages<MeshKey, Arc<Numbered>>,
    made: u64,
    laid: u64,
}

/// By their age, for those that no run asks for any more to leave without a list to keep in order: what is
/// asked for goes with the young ones, and the old ones leave together once the young ones are too many.
struct Ages<K, T> {
    /// What those of one age may weigh.
    most: u64,
    young: Age<K, T>,
    old: Age<K, T>,
}

struct Age<K, T> {
    all: HashMap<K, Kept<T>>,
    weight: u64,
}

struct Kept<T> {
    thing: T,
    /// What making it took from the budget.
    cost: Budget,
    weight: u64,
}

/// A mesh and its [number](Mesh::number), which is only looked for once.
#[derive(Clone)]
pub struct Numbered {
    pub mesh: Mesh,
    pub number: String,
}

/// All that the mesh of a part is laid from.
#[derive(PartialEq, Eq, Hash)]
pub struct MeshKey {
    pub name: String,
    pub mirrored: bool,
    /// In the order of the part.
    pub shapes: Vec<LaidFrom>,
}

/// A shape of a mesh, as its part has it.
#[derive(PartialEq, Eq, Hash)]
pub struct LaidFrom {
    pub told: Told,
    /// Its place in the model.
    pub material: Option<usize>,
    /// The length of the pattern of its material, to the last bit.
    pub pattern: Option<u64>,
}

/// All that a shape is made from.
#[derive(PartialEq, Eq, Hash)]
pub struct Key {
    function: &'static str,
    is_light: bool,
    given: Vec<(&'static str, Bits)>,
}

/// What a function was given, to the last bit.
#[derive(PartialEq, Eq, Hash)]
enum Bits {
    Number(u64),
    Numbers(Vec<u64>),
    Text(String),
    Points(Vec<[u64; 4]>),
    Rings(Vec<Vec<[u64; 3]>>),
    Switch(bool),
}

impl Default for Remembered {
    fn default() -> Self {
        Self::within(MOST)
    }
}

impl Remembered {
    /// Those that weigh `most` bytes at most, all together.
    pub fn within(most: u64) -> Self {
        Self(Arc::new(Mutex::new(Memory {
            shapes: Ages::within(most / 5 * 4),
            meshes: Ages::within(most / 5),
            made: 0,
            laid: 0,
        })))
    }

    /// How many shapes were made, for want of being known.
    pub fn made(&self) -> u64 {
        self.lock().made
    }

    /// How many meshes were laid, for want of being known, among those that may be.
    pub fn laid(&self) -> u64 {
        self.lock().laid
    }

    /// What they weigh, in bytes.
    pub fn weight(&self) -> u64 {
        let memory = self.lock();
        memory.shapes.weight() + memory.meshes.weight()
    }

    /// The shape of this key, that `make` makes when it is not known. It takes as much from the budget
    /// either way: a run is refused at the same place, whatever ran before it.
    pub(crate) fn shape(
        &self,
        key: Key,
        budget: &mut Budget,
        make: impl FnOnce(&mut Budget) -> Result<Solid, Refusal>,
    ) -> Result<Solid, Refusal> {
        let known = self.lock().shapes.known(&key);
        if let Some((solid, cost)) = known
            && takes_again(&cost, budget)
        {
            return Ok(solid);
        }
        let before = budget.clone();
        // Out of the lock: a run that is left to itself would keep it.
        let solid = make(budget)?;
        let cost = spent(&before, budget);
        let kept = Kept {
            thing: solid.clone(),
            weight: cost.bytes.saturating_add(key.weight()),
            cost,
        };
        let mut memory = self.lock();
        memory.made += 1;
        memory.shapes.keep(key, kept);
        Ok(solid)
    }

    /// The mesh of this key, when it is known. It takes as much from the budget as when it was laid. None as
    /// well when that is too much for what is left.
    pub(crate) fn mesh(&self, key: &MeshKey, budget: &mut Budget) -> Option<Arc<Numbered>> {
        let (mesh, cost) = self.lock().meshes.known(key)?;
        takes_again(&cost, budget).then_some(mesh)
    }

    /// Keeps a mesh that was laid. `before` and `after` are what was left of the budget around it.
    pub(crate) fn keep_mesh(
        &self,
        key: MeshKey,
        mesh: &Arc<Numbered>,
        (before, after): (&Budget, &Budget),
    ) {
        let kept = Kept {
            thing: Arc::clone(mesh),
            cost: spent(before, after),
            weight: key.weight() + mesh.weight(),
        };
        let mut memory = self.lock();
        memory.laid += 1;
        memory.meshes.keep(key, kept);
    }

    fn lock(&self) -> MutexGuard<'_, Memory> {
        // At worst, a panic leaves one out of it.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn spent(before: &Budget, after: &Budget) -> Budget {
    Budget {
        triangles: before.triangles - after.triangles,
        bytes: before.bytes - after.bytes,
        // No shape takes any.
        looks: 0,
    }
}

/// Takes from the budget what something took when it was made. False, and nothing is taken, when it is too
/// much for what is left: it is then made again, for its refusal to be said.
fn takes_again(cost: &Budget, budget: &mut Budget) -> bool {
    let fits = cost.triangles <= budget.triangles && cost.bytes <= budget.bytes;
    if fits {
        budget.triangles -= cost.triangles;
        budget.bytes -= cost.bytes;
    }
    fits
}

impl<K, T> Default for Age<K, T> {
    fn default() -> Self {
        Self {
            all: HashMap::new(),
            weight: 0,
        }
    }
}

impl<K: Eq + Hash, T: Clone> Ages<K, T> {
    fn within(most: u64) -> Self {
        Self {
            most: most / 2,
            young: Age::default(),
            old: Age::default(),
        }
    }

    fn weight(&self) -> u64 {
        self.young.weight + self.old.weight
    }

    fn known(&mut self, key: &K) -> Option<(T, Budget)> {
        if let Some(kept) = self.young.all.get(key) {
            return Some((kept.thing.clone(), kept.cost.clone()));
        }
        let (key, kept) = self.old.all.remove_entry(key)?;
        self.old.weight -= kept.weight;
        let known = (kept.thing.clone(), kept.cost.clone());
        self.keep(key, kept);
        Some(known)
    }

    fn keep(&mut self, key: K, kept: Kept<T>) {
        if kept.weight > self.most {
            return;
        }
        if self.young.weight + kept.weight > self.most {
            self.old = mem::take(&mut self.young);
        }
        self.young.weight += kept.weight;
        // Two runs may have made the same one.
        if let Some(other) = self.young.all.insert(key, kept) {
            self.young.weight -= other.weight;
        }
    }
}

impl Numbered {
    /// None when it shows nothing.
    pub fn of(mesh: Mesh) -> Option<Arc<Self>> {
        if mesh.surfaces.is_empty() {
            return None;
        }
        let number = mesh.number();
        Some(Arc::new(Self { mesh, number }))
    }

    /// What it holds, with the room that its lists have left.
    fn weight(&self) -> u64 {
        fn room<T>(list: &Vec<T>) -> usize {
            list.capacity() * size_of::<T>()
        }
        let surfaces = self.mesh.surfaces.iter().map(|surface| {
            // Whole: a field that is added has to be counted to compile.
            let Surface {
                material: _,
                positions,
                normals,
                tangents,
                uv_sets,
                colours,
                triangles,
            } = surface;
            let sets = uv_sets.iter().map(room).sum::<usize>() + room(uv_sets);
            let points = room(positions) + room(normals) + room(tangents) + room(colours);
            points + sets + room(triangles)
        });
        let own = room(&self.mesh.surfaces) + self.mesh.name.len() + self.number.len();
        (own + surfaces.sum::<usize>()) as u64
    }
}

impl MeshKey {
    fn weight(&self) -> u64 {
        let shape = size_of::<LaidFrom>() + Told::WEIGHT;
        ONE + (self.name.len() + self.shapes.len() * shape) as u64
    }
}

impl Key {
    /// None when it was given something that cannot be compared.
    pub fn of(call: &Call, detail: Detail) -> Option<Self> {
        let bits = |numbers: &[f64; 4]| numbers.map(f64::to_bits);
        let given = call.taken().iter().map(|(name, taken)| {
            let taken = match taken {
                Taken::Number(number) => Bits::Number(number.to_bits()),
                Taken::Numbers(numbers) => {
                    Bits::Numbers(numbers.iter().map(|it| it.to_bits()).collect())
                }
                Taken::Text(text) => Bits::Text(text.clone()),
                Taken::Points(points) => Bits::Points(points.iter().map(bits).collect()),
                Taken::Rings(rings) => {
                    let ring = |ring: &Vec<[f64; 3]>| {
                        let points = ring.iter().map(|point| point.map(f64::to_bits));
                        points.collect()
                    };
                    Bits::Rings(rings.iter().map(ring).collect())
                }
                Taken::Value(mlua::Value::Boolean(is_on)) => Bits::Switch(*is_on),
                Taken::Value(_) => return None,
            };
            Some((*name, taken))
        });
        Some(Self {
            function: call.of.name,
            is_light: detail == Detail::Light,
            given: given.collect::<Option<_>>()?,
        })
    }

    fn weight(&self) -> u64 {
        let given = self.given.iter().map(|(_, bits)| match bits {
            Bits::Number(_) | Bits::Switch(_) => 0,
            Bits::Numbers(numbers) => size_of_val(numbers.as_slice()),
            Bits::Text(text) => text.len(),
            Bits::Points(points) => size_of_val(points.as_slice()),
            Bits::Rings(rings) => {
                let points = rings.iter().map(|ring| size_of_val(ring.as_slice()));
                size_of_val(rings.as_slice()) + points.sum::<usize>()
            }
        });
        let own = size_of_val(self.given.as_slice()) + given.sum::<usize>();
        ONE + own as u64
    }
}
