//! What is checked of the parts of a model where they stand, and of two of them, kept from a judgement to the
//! next: one crate that a hand moved is compared with what is near it, and nothing else is looked at again.
//!
//! A part goes by a key: the [number](crate::model::Mesh::number) of its mesh, where it stands, to the last bit,
//! and what else its check reads of it. Each check says its own. What is found of two parts goes by the two.
//!
//! It is of the last model that was judged: what was found of a part that is not in it any more goes, and what was
//! found of it with others too.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use glam::Mat4;

use crate::{apart, conflicts, stretch};

/// The most parts, and pairs of them, that each check keeps. What is over is looked at again each time. It is some
/// tens of megabytes.
const MOST: usize = 400_000;

/// What was found of the parts of the last model that was judged.
#[derive(Default)]
pub struct KnownParts {
    kept: Mutex<Kept>,
    /// Beside the lock, which a judgement holds for as long as it looks.
    bytes: AtomicU64,
}

/// By the check.
#[derive(Default)]
pub(crate) struct Kept {
    pub pictures: stretch::Known,
    pub planes: conflicts::Known,
    pub gaps: apart::Known,
}

/// How many times something was looked at, for want of what it is being known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Looked {
    /// The parts whose triangles were gone through for the way their pictures lie.
    pub pictures: u64,
    /// The pairs of parts whose faces were compared, a part with itself too.
    pub planes: u64,
    /// The pairs of pieces, or of parts, that were compared for the gaps between them.
    pub gaps: u64,
}

impl KnownParts {
    /// It waits for a judgement that is looking.
    pub fn looked(&self) -> Looked {
        let kept = self.lock();
        Looked {
            pictures: kept.pictures.looked[0],
            planes: kept.planes.looked[1],
            gaps: kept.gaps.looked(),
        }
    }

    /// How many parts and pairs are kept, all the checks together. It waits as [`Self::looked`] does.
    pub fn count(&self) -> usize {
        let kept = self.lock();
        kept.pictures.count() + kept.planes.count() + kept.gaps.count()
    }

    /// About how many it takes. It never waits.
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }

    fn lock(&self) -> MutexGuard<'_, Kept> {
        // What is kept is whole at any time, whatever stopped who had it.
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// One check at a time looks: another judgement waits until it is done, or given up.
    pub(crate) fn with<T>(&self, look: impl FnOnce(&mut Kept) -> T) -> T {
        let mut kept = self.lock();
        let found = look(&mut kept);
        let bytes =
            stretch::held(&kept.pictures) + conflicts::held(&kept.planes) + kept.gaps.held();
        self.bytes.store(bytes as u64, Ordering::Relaxed);
        found
    }
}

/// Where a part stands, to the last bit.
pub(crate) fn bits(world: &Mat4) -> [u32; 16] {
    world.to_cols_array().map(f32::to_bits)
}

/// What a check found of the parts, by their keys, and of two of them.
pub(crate) struct OfParts<K, V, P> {
    /// How many models were looked at.
    turn: u64,
    /// The number of the last part that was looked at. No other one ever has it.
    last: u64,
    parts: HashMap<K, Known<V>>,
    pairs: HashMap<Pair, P>,
    /// How many parts, then pairs, were looked at.
    looked: [u64; 2],
}

struct Known<V> {
    number: u64,
    /// The last one it was in.
    turn: u64,
    what: Arc<V>,
}

/// Two parts, by their numbers, or a piece of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Pair {
    pub parts: [u64; 2],
    /// 0 when it is about the whole of them.
    pub pieces: [u32; 2],
}

/// In place of the number of a second part, for one that is compared with itself.
pub(crate) const ITSELF: u64 = 0;

impl<K, V, P> Default for OfParts<K, V, P> {
    fn default() -> Self {
        Self {
            turn: 0,
            last: ITSELF,
            parts: HashMap::new(),
            pairs: HashMap::new(),
            looked: [0; 2],
        }
    }
}

impl<K: Eq + Hash, V, P: Default> OfParts<K, V, P> {
    /// Before the parts of a model.
    pub fn begin(&mut self) {
        self.turn += 1;
    }

    /// The number of a part and what is found of it, by `find` when it is not known. Without a key nothing is kept
    /// of it past [`Self::end`].
    pub fn part(&mut self, key: Option<K>, find: impl FnOnce() -> V) -> (u64, Arc<V>) {
        if let Some(key) = &key
            && let Some(known) = self.parts.get_mut(key)
        {
            known.turn = self.turn;
            return (known.number, known.what.clone());
        }
        self.looked[0] += 1;
        self.last += 1;
        let (number, what) = (self.last, Arc::new(find()));
        if let Some(key) = key.filter(|_| self.has_room()) {
            let known = Known {
                number,
                turn: self.turn,
                what: what.clone(),
            };
            self.parts.insert(key, known);
        }
        (number, what)
    }

    pub fn pair(&self, pair: &Pair) -> Option<&P> {
        self.pairs.get(pair)
    }

    /// Two parts, or two pieces, are compared, for want of being known.
    pub fn looks_at_two(&mut self) {
        self.looked[1] += 1;
    }

    /// Where what is found of them goes, which has to be put there at once. None when there is no room for more.
    pub fn keep(&mut self, pair: Pair) -> Option<&mut P> {
        if !self.has_room() && !self.pairs.contains_key(&pair) {
            return None;
        }
        Some(self.pairs.entry(pair).or_default())
    }

    /// After the parts of a model, all of them: what was found of those that are not there goes. When a model is
    /// given up before that, what was found of it stays beside the rest.
    pub fn end(&mut self) {
        let turn = self.turn;
        self.parts.retain(|_, known| known.turn == turn);
        let there = self.parts.values().map(|known| known.number);
        let there: HashSet<u64> = there.chain([ITSELF]).collect();
        let is_there = |pair: &Pair| pair.parts.iter().all(|part| there.contains(part));
        self.pairs.retain(|pair, _| is_there(pair));
    }

    pub fn pairs_looked(&self) -> u64 {
        self.looked[1]
    }

    pub fn count(&self) -> usize {
        self.parts.len() + self.pairs.len()
    }

    fn has_room(&self) -> bool {
        self.count() < MOST
    }

    /// About how many bytes it takes: `of_part` and `of_pair` say what each has beside itself.
    pub fn held(&self, of_part: impl Fn(&K, &V) -> usize, of_pair: impl Fn(&P) -> usize) -> usize {
        let part = size_of::<(K, Known<V>)>() + size_of::<V>();
        let parts = self.parts.iter();
        let parts = parts.map(|(key, known)| part + of_part(key, &known.what));
        let pairs = self.pairs.values();
        let pairs = pairs.map(|found| size_of::<(Pair, P)>() + of_pair(found));
        parts.sum::<usize>() + pairs.sum::<usize>()
    }
}

/// What the checks are tried on.
#[cfg(test)]
pub(crate) mod yard {
    use glam::{Mat4, Vec3};

    use crate::model::{Material, Mesh, Model, Part};
    use crate::solids::{Budget, Detail, cuboid};

    /// Crates of a metre, in two colours in turn, each of which goes a little into the one before.
    pub fn row(count: usize) -> Model {
        let of_colour = |material: usize| {
            let budget = &mut Budget::default();
            let solid = cuboid([1.0; 3], 0.0, Detail::Fine, budget).unwrap();
            let mut surface = solid.surface(None, budget).unwrap();
            surface.material = Some(material);
            Mesh {
                name: "crate".to_owned(),
                surfaces: vec![surface],
            }
        };
        let put = |at: usize| {
            let world = Mat4::from_translation(Vec3::X * 0.9 * at as f32);
            Part {
                name: "crate".to_owned(),
                rank: at + 1,
                parent: None,
                local: world,
                world,
                mesh: Some(at % 2),
                volume: None,
            }
        };
        Model {
            parts: (0..count).map(put).collect(),
            meshes: vec![of_colour(0), of_colour(1)],
            materials: vec![Material::default(), Material::default()],
            ..Model::default()
        }
    }

    pub fn numbers(model: &Model) -> Vec<String> {
        model.meshes.iter().map(Mesh::number).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_of_the_parts_is_bounded() {
        let mut known: OfParts<usize, usize, usize> = OfParts::default();
        known.begin();
        let first = known.part(Some(0), || 7).0;
        for at in 0..MOST as u32 + 10 {
            let pair = Pair {
                parts: [first; 2],
                pieces: [at, 0],
            };
            let kept = known.keep(pair).map(|it| *it = 1);
            assert_eq!(kept.is_some(), at < MOST as u32 - 1);
        }
        assert_eq!(known.count(), MOST);
        // One over it is found all the same, each time.
        let numbers = [(); 2].map(|()| known.part(Some(1), || 8));
        assert_eq!([*numbers[0].1, *numbers[1].1], [8, 8]);
        assert_ne!(numbers[0].0, numbers[1].0);
        assert_eq!(known.count(), MOST);
        // The first one is known still.
        assert_eq!(known.part(Some(0), || 9), (first, Arc::new(7)));
        // Once it is gone, all that was found of it is too, and there is room again.
        known.begin();
        known.part(Some(1), || 8);
        known.end();
        assert_eq!(known.count(), 0);
        known.begin();
        known.part(Some(1), || 8);
        known.end();
        assert_eq!(known.count(), 1);
    }
}
