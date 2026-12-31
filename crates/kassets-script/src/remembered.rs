//! The shapes that the runs before made, for the next one to take them: a wheel does not change when the
//! back leans. The same function with the same numbers gives the same shape, to the last bit. A function
//! of a script says no such thing, as it may read what is around it: each `make` runs each time, and
//! `:warp` with it.

use std::collections::HashMap;
use std::mem;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use kassets_core::solids::{Budget, Detail, Refusal, Solid};

use crate::check::{Call, Taken};

/// The most that they weigh together, in bytes. They are counted by what the budget of a run gives for
/// them, which is over what they hold once they are made.
const MOST: u64 = 256 << 20;

/// What one takes beside its points and its numbers.
const ONE: u64 = 512;

/// The shapes that were made. Every clone holds the same ones. Nothing of a script is in it, so a text
/// that changes makes nothing of it wrong.
#[derive(Clone)]
pub struct Remembered(Arc<Mutex<Memory>>);

/// By their age, for those that no run asks for any more to leave without a list to keep in order: what is
/// asked for goes with the young ones, and the old ones leave together once the young ones are too many.
struct Memory {
    /// What those of one age may weigh.
    most: u64,
    young: Age,
    old: Age,
    made: u64,
}

#[derive(Default)]
struct Age {
    shapes: HashMap<Key, Kept>,
    weight: u64,
}

struct Kept {
    solid: Solid,
    /// What making it took from the budget.
    cost: Budget,
    weight: u64,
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
            most: most / 2,
            young: Age::default(),
            old: Age::default(),
            made: 0,
        })))
    }

    /// How many shapes were made, for want of being known.
    pub fn made(&self) -> u64 {
        self.lock().made
    }

    /// What they weigh, in bytes.
    pub fn weight(&self) -> u64 {
        let memory = self.lock();
        memory.young.weight + memory.old.weight
    }

    /// The shape of this key, that `make` makes when it is not known. It takes as much from the budget
    /// either way: a run is refused at the same place, whatever ran before it.
    pub(crate) fn shape(
        &self,
        key: Key,
        budget: &mut Budget,
        make: impl FnOnce(&mut Budget) -> Result<Solid, Refusal>,
    ) -> Result<Solid, Refusal> {
        let known = self.lock().known(&key);
        // One that is too much for what is left is made again, for its refusal to be said.
        if let Some((solid, cost)) = known
            && cost.triangles <= budget.triangles
            && cost.bytes <= budget.bytes
        {
            budget.triangles -= cost.triangles;
            budget.bytes -= cost.bytes;
            return Ok(solid);
        }
        let before = budget.clone();
        // Out of the lock: a run that is left to itself would keep it.
        let solid = make(budget)?;
        let cost = Budget {
            triangles: before.triangles - budget.triangles,
            bytes: before.bytes - budget.bytes,
        };
        let kept = Kept {
            solid: solid.clone(),
            weight: cost.bytes.saturating_add(key.weight()),
            cost,
        };
        let mut memory = self.lock();
        memory.made += 1;
        memory.keep(key, kept);
        Ok(solid)
    }

    fn lock(&self) -> MutexGuard<'_, Memory> {
        // At worst, a panic leaves a shape out of it.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Memory {
    fn known(&mut self, key: &Key) -> Option<(Solid, Budget)> {
        if let Some(kept) = self.young.shapes.get(key) {
            return Some((kept.solid.clone(), kept.cost.clone()));
        }
        let (key, kept) = self.old.shapes.remove_entry(key)?;
        self.old.weight -= kept.weight;
        let known = (kept.solid.clone(), kept.cost.clone());
        self.keep(key, kept);
        Some(known)
    }

    fn keep(&mut self, key: Key, kept: Kept) {
        if kept.weight > self.most {
            return;
        }
        if self.young.weight + kept.weight > self.most {
            self.old = mem::take(&mut self.young);
        }
        self.young.weight += kept.weight;
        // Two runs may have made the same one.
        if let Some(other) = self.young.shapes.insert(key, kept) {
            self.young.weight -= other.weight;
        }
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
