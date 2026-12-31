//! What is checked of a mesh alone, kept from a model to the next by the [number](Mesh::number) of the mesh: a
//! script that runs again gives most meshes again, and their triangles are not gone through again. What is
//! checked of a part where it stands is kept beside, in [`KnownParts`]. What is checked of the whole model is looked
//! for each time.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::faces::{self, Steps, Turned};
use crate::known_parts::KnownParts;
use crate::model::Mesh;

/// The most meshes that are known, from a model to the next. It is some megabytes.
const MOST: usize = 40_000;

/// How a model is checked.
pub struct Checking<'a> {
    /// What was checked of the models before.
    pub known: &'a KnownMeshes,
    /// What was found of the parts of the one before.
    pub parts: &'a KnownParts,
    /// The [numbers](Mesh::number) of the meshes of the model, in their order. None of them for a file, of which
    /// nothing is kept.
    pub numbers: &'a [String],
    /// Asked from a mesh to the next: once it says no, the check is given up.
    pub still_wanted: &'a dyn Fn() -> bool,
}

/// What was checked of the meshes of the models before.
#[derive(Default)]
pub struct KnownMeshes {
    all: Mutex<HashMap<String, Known>>,
    looked: AtomicU64,
}

#[derive(Clone, Default)]
struct Known {
    same_corners: Option<Option<usize>>,
    turned: Option<Judged>,
}

/// How a mesh is turned.
#[derive(Clone)]
struct Judged {
    /// Which of its surfaces are drawn on both sides: its number does not say it.
    both_sides: Vec<bool>,
    turned: Option<Turned>,
    /// What it took of the work that the model may ask for.
    steps: usize,
}

impl KnownMeshes {
    /// How many times the triangles of a mesh were gone through, for want of what it is being known.
    pub fn looked(&self) -> u64 {
        self.looked.load(Ordering::Relaxed)
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Known>> {
        // Nothing that can panic is done while it is held, nor anything long.
        self.all.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn keep(&self, number: &str, put: impl FnOnce(&mut Known)) {
        let mut all = self.lock();
        if all.len() >= MOST && !all.contains_key(number) {
            // All of them: those that are of use are found again, once.
            all.clear();
        }
        put(all.entry(number.to_owned()).or_default());
    }
}

impl Checking<'_> {
    /// Checks something with nothing known, and nothing kept, that nobody gives up.
    pub(crate) fn from_nothing<T>(check: impl FnOnce(&Checking) -> T) -> T {
        check(&Checking {
            known: &KnownMeshes::default(),
            parts: &KnownParts::default(),
            numbers: &[],
            still_wanted: &|| true,
        })
    }

    /// Whether what is found serves another check.
    pub(crate) fn keeps(&self) -> bool {
        !self.numbers.is_empty()
    }

    /// See [`Self::numbers`]. `at` is the place of the mesh in the model.
    pub(crate) fn number_of(&self, at: usize) -> Option<String> {
        self.numbers.get(at).cloned()
    }

    /// None once it is not wanted any more.
    pub(crate) fn go_on(&self) -> Option<()> {
        (self.still_wanted)().then_some(())
    }

    fn known_of(&self, at: usize) -> Option<Known> {
        self.known.lock().get(self.numbers.get(at)?).cloned()
    }

    fn looks(&self) {
        self.known.looked.fetch_add(1, Ordering::Relaxed);
    }

    /// See [`faces::same_corners`]. `at` is the place of the mesh in the model.
    pub(crate) fn same_corners(&self, at: usize, mesh: &Mesh) -> Option<usize> {
        if let Some(count) = self.known_of(at).and_then(|known| known.same_corners) {
            return count;
        }
        self.looks();
        let count = faces::same_corners(mesh);
        if let Some(number) = self.numbers.get(at) {
            self.known
                .keep(number, |known| known.same_corners = Some(count));
        }
        count
    }

    /// See [`faces::turned`]. It takes the same steps when it is known, so that the meshes after it are judged
    /// as they would be.
    pub(crate) fn turned(
        &self,
        at: usize,
        mesh: &Mesh,
        is_both_sides: impl Fn(Option<usize>) -> bool,
        steps: &mut Steps,
    ) -> Option<Turned> {
        let surfaces = mesh.surfaces.iter();
        let both_sides: Vec<bool> = surfaces.map(|it| is_both_sides(it.material)).collect();
        let known = self.known_of(at).and_then(|known| known.turned);
        let is_it = |known: &Judged| known.both_sides == both_sides && known.steps <= steps.left();
        if let Some(known) = known.filter(is_it) {
            steps.take(known.steps);
            return known.turned;
        }
        self.looks();
        // Its own: one that ran short before it does not say that this one did.
        let mut own = Steps::of(steps.left());
        let turned = faces::turned(mesh, is_both_sides, &mut own);
        let took = steps.left() - own.left();
        steps.take(took);
        // One that was not judged to its end may be, in another model.
        if let Some(number) = self.numbers.get(at).filter(|_| !own.is_short()) {
            self.known.keep(number, |known| {
                known.turned = Some(Judged {
                    both_sides,
                    turned,
                    steps: took,
                });
            });
        }
        turned
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::model::Surface;

    /// A crate whose faces all look inward.
    fn inside_out() -> Mesh {
        let corner = |at: u8| Vec3::from([0, 1, 2].map(|axis| f32::from(at >> axis & 1)));
        let positions: Vec<Vec3> = (0..8).map(corner).collect();
        let sides: [[u32; 4]; 6] = [
            [0, 1, 3, 2],
            [4, 6, 7, 5],
            [0, 4, 5, 1],
            [2, 3, 7, 6],
            [0, 2, 6, 4],
            [1, 5, 7, 3],
        ];
        let halves = sides.map(|[a, b, c, d]| [[a, b, c], [a, c, d]]);
        Mesh {
            name: "crate".to_owned(),
            surfaces: vec![Surface {
                normals: vec![Vec3::Y; positions.len()],
                positions,
                triangles: halves.concat(),
                ..Surface::default()
            }],
        }
    }

    #[test]
    fn a_mesh_is_judged_as_far_as_the_model_may_go() {
        let mesh = inside_out();
        let numbers = [mesh.number()];
        let known = KnownMeshes::default();
        let checking = Checking {
            known: &known,
            parts: &KnownParts::default(),
            numbers: &numbers,
            still_wanted: &|| true,
        };
        let judge = |steps: usize| {
            let mut steps = Steps::of(steps);
            let turned = checking.turned(0, &mesh, |_| false, &mut steps);
            (turned.map(|it| it.triangles), steps.left())
        };
        // Without a step left, nothing is said of it, and that is not kept.
        assert_eq!(judge(0), (None, 0));
        assert_eq!(judge(9), (Some(12), 8));
        assert_eq!(known.looked(), 2);
        // Known, it takes as much, and it is not said either where there was nothing left for it.
        assert_eq!(judge(9), (Some(12), 8));
        assert_eq!(known.looked(), 2);
        assert_eq!(judge(0), (None, 0));
    }

    #[test]
    fn a_mesh_after_one_that_ran_short_is_kept() {
        // Two crates in one mesh: the box of each is looked at for the other.
        let one = inside_out();
        let mut two = one.clone();
        let mut other = one.surfaces[0].clone();
        for place in &mut other.positions {
            *place += Vec3::X * 5.0;
        }
        two.surfaces.push(other);
        let meshes = [two, one];
        let numbers = [meshes[0].number(), meshes[1].number()];
        let known = KnownMeshes::default();
        let checking = Checking {
            known: &known,
            numbers: &numbers,
            parts: &KnownParts::default(),
            still_wanted: &|| true,
        };
        let judge = || {
            let mut steps = Steps::of(3);
            let turned = [0, 1].map(|at| {
                let turned = checking.turned(at, &meshes[at], |_| false, &mut steps);
                turned.map(|it| it.triangles)
            });
            (turned, steps.left())
        };
        // Each crate of the first takes two steps: its second one is not judged.
        assert_eq!(judge(), ([Some(12), Some(12)], 0));
        assert_eq!(known.looked(), 2);
        // Only the one that ran short is gone through again.
        assert_eq!(judge(), ([Some(12), Some(12)], 0));
        assert_eq!(known.looked(), 3);
    }

    #[test]
    fn what_is_known_of_the_meshes_is_bounded() {
        let known = KnownMeshes::default();
        for at in 0..MOST + 10 {
            known.keep(&at.to_string(), |_| {});
            assert!(known.lock().len() <= MOST);
        }
    }
}
