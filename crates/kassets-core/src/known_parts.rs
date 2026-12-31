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
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};

use glam::Mat4;

use crate::{apart, conflicts, stretch};

/// The bytes that each of the four [`OfParts`] keeps at most, about: 64 MiB together. What is over is looked at again
/// each time.
const MOST: usize = 16 << 20;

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

    /// One check at a time has what is kept. Another judgement does not wait for it, which may take seconds: it looks
    /// with nothing known, and keeps nothing.
    pub(crate) fn with<T>(&self, look: impl FnOnce(&mut Kept) -> T) -> T {
        let mut kept = match self.kept.try_lock() {
            Ok(kept) => kept,
            // As in `lock`.
            Err(TryLockError::Poisoned(stopped)) => stopped.into_inner(),
            Err(TryLockError::WouldBlock) => return look(&mut Kept::default()),
        };
        let found = look(&mut kept);
        let bytes = kept.pictures.held() + kept.planes.held() + kept.gaps.held();
        self.bytes.store(bytes as u64, Ordering::Relaxed);
        found
    }
}

/// Where a part stands, to the last bit.
pub(crate) fn bits(world: &Mat4) -> [u32; 16] {
    world.to_cols_array().map(f32::to_bits)
}

/// What is kept says about how many bytes it holds beside its own size.
pub(crate) trait Holds {
    fn held(&self) -> usize;
}

impl Holds for () {
    fn held(&self) -> usize {
        0
    }
}

/// What a check found of the parts, by their keys, and of two of them.
pub(crate) struct OfParts<K, V, P> {
    /// How many models were looked at.
    turn: u64,
    /// The number of the last part that was looked at. No other one ever has it.
    last: u64,
    parts: HashMap<K, Known<V>>,
    pairs: HashMap<Pair, P>,
    /// About how many both take.
    bytes: usize,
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
            bytes: 0,
            looked: [0; 2],
        }
    }
}

impl<K: Eq + Hash + Holds, V: Holds, P: Default + Holds> OfParts<K, V, P> {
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
        if let Some(key) = key {
            let bytes = Self::of_part(&key, &what);
            if self.has_room(bytes) {
                let known = Known {
                    number,
                    turn: self.turn,
                    what: what.clone(),
                };
                self.parts.insert(key, known);
                self.bytes += bytes;
            }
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

    /// `put` adds what was found of them to what is known. When there is no room for it, nothing is known of them.
    pub fn keep(&mut self, pair: Pair, put: impl FnOnce(&mut P)) {
        let known = self.pairs.remove(&pair);
        self.bytes -= known.as_ref().map_or(0, Self::of_pair);
        let mut found = known.unwrap_or_default();
        put(&mut found);
        let bytes = Self::of_pair(&found);
        if self.has_room(bytes) {
            self.pairs.insert(pair, found);
            self.bytes += bytes;
        }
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
        // After a model that is far larger, the room of its tables would stay.
        self.parts.shrink_to(2 * self.parts.len());
        self.pairs.shrink_to(2 * self.pairs.len());
        let parts = self.parts.iter();
        let parts = parts.map(|(key, known)| Self::of_part(key, &known.what));
        self.bytes = parts.sum::<usize>() + self.pairs.values().map(Self::of_pair).sum::<usize>();
    }

    #[cfg(test)]
    pub fn parts_looked(&self) -> u64 {
        self.looked[0]
    }

    pub fn pairs_looked(&self) -> u64 {
        self.looked[1]
    }

    pub fn count(&self) -> usize {
        self.parts.len() + self.pairs.len()
    }

    /// About how many bytes it takes.
    pub fn held(&self) -> usize {
        self.bytes
    }

    fn has_room(&self, bytes: usize) -> bool {
        self.bytes + bytes <= MOST
    }

    fn of_part(key: &K, what: &V) -> usize {
        size_of::<(K, Known<V>)>() + size_of::<V>() + key.held() + what.held()
    }

    fn of_pair(found: &P) -> usize {
        size_of::<(Pair, P)>() + found.held()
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
    use std::cell::Cell;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use super::*;
    use crate::checking::{Checking, KnownMeshes};
    use crate::model::Model;

    /// How many conflicts the parts of a model have. None once it is given up.
    fn conflicts_of(
        model: &Model,
        parts: &KnownParts,
        still_wanted: &dyn Fn() -> bool,
    ) -> Option<usize> {
        let checking = Checking {
            known: &KnownMeshes::default(),
            parts,
            numbers: &yard::numbers(model),
            still_wanted,
        };
        let look = |kept: &mut Kept| conflicts::of(model, &checking, &mut kept.planes);
        parts.with(look)?.ok().map(|found| found.len())
    }

    #[test]
    fn a_judgement_does_not_wait_for_the_one_that_looks() {
        let (model, parts) = (yard::row(6), KnownParts::default());
        assert_eq!(conflicts_of(&model, &parts, &|| true), Some(5));
        let kept = (parts.looked(), parts.count(), parts.bytes());
        let (say, said) = mpsc::channel();
        thread::scope(|scope| {
            let given = parts.with(|_| {
                scope.spawn(|| say.send(conflicts_of(&model, &parts, &|| true)));
                // Far more than it takes: one that waits ends only once this one does.
                said.recv_timeout(Duration::from_secs(60))
            });
            assert_eq!(given, Ok(Some(5)));
        });
        // It left what is kept as it was.
        assert_eq!((parts.looked(), parts.count(), parts.bytes()), kept);
    }

    #[test]
    fn a_panic_while_it_looks_leaves_what_was_found() {
        let (model, parts) = (yard::row(6), KnownParts::default());
        // It is asked for each part, then for each two that are compared: some of these are.
        let asked = Cell::new(0);
        let still_wanted = || {
            asked.set(asked.get() + 1);
            assert!(asked.get() < model.parts.len() + 4, "a mistake");
            true
        };
        let look = AssertUnwindSafe(|| conflicts_of(&model, &parts, &still_wanted));
        assert!(catch_unwind(look).is_err());
        let found = parts.looked().planes;
        assert!(found > 0);
        // The next one has it, and says the same as from nothing.
        assert_eq!(conflicts_of(&model, &parts, &|| true), Some(5));
        let whole = KnownParts::default();
        assert_eq!(conflicts_of(&model, &whole, &|| true), Some(5));
        assert_eq!(parts.looked(), whole.looked());
    }

    /// What is found of a part or of a pair, which holds so many bytes.
    #[derive(Debug, Default, PartialEq)]
    struct Heavy(usize);

    impl Holds for Heavy {
        fn held(&self) -> usize {
            self.0
        }
    }

    impl Holds for usize {
        fn held(&self) -> usize {
            0
        }
    }

    #[test]
    fn what_is_kept_of_the_parts_is_bounded() {
        let mut known: OfParts<usize, Heavy, Heavy> = OfParts::default();
        known.begin();
        let first = known.part(Some(0), || Heavy(7)).0;
        let pair = |at: u32| Pair {
            parts: [first; 2],
            pieces: [at, 0],
        };
        // A megabyte each: a few of them, and not one more, whatever comes after.
        for at in 0..40 {
            known.keep(pair(at), |it| it.0 = 1 << 20);
            assert!(known.held() <= MOST);
        }
        let count = known.count();
        assert!((10..=16).contains(&count), "{count}");
        // One that grows past what is left is not known any more, and leaves its room.
        known.keep(pair(0), |it| it.0 += MOST);
        assert_eq!((known.pair(&pair(0)), known.count()), (None, count - 1));
        known.keep(pair(0), |it| it.0 += 1 << 20);
        assert_eq!(known.count(), count);
        // A part that there is no room for is found all the same, each time.
        let numbers = [(); 2].map(|()| known.part(Some(1), || Heavy(MOST)));
        assert_eq!([numbers[0].1.0, numbers[1].1.0], [MOST; 2]);
        assert_ne!(numbers[0].0, numbers[1].0);
        assert_eq!(known.count(), count);
        // The first one is known still.
        assert_eq!(known.part(Some(0), || Heavy(9)).1.0, 7);
        known.end();
        assert_eq!(known.count(), count);
        // Once it is gone, all that was found of it is too, and there is room again.
        known.begin();
        known.part(Some(1), || Heavy(8));
        known.end();
        assert_eq!(known.count(), 1);
        assert!(known.held() < 1 << 10);
    }

    #[test]
    fn the_room_of_a_large_model_is_given_back() {
        let mut known: OfParts<usize, Heavy, Heavy> = OfParts::default();
        known.begin();
        for at in 0..10_000 {
            let number = known.part(Some(at), || Heavy(0)).0;
            let parts = [number, ITSELF];
            let pieces = [0; 2];
            known.keep(Pair { parts, pieces }, |_| {});
        }
        known.end();
        assert_eq!(known.count(), 20_000);
        known.begin();
        known.part(Some(0), || Heavy(0));
        known.end();
        assert_eq!(known.count(), 2);
        let tables = [known.parts.capacity(), known.pairs.capacity()];
        assert!(tables.iter().all(|room| *room < 100), "{tables:?}");
    }
}
