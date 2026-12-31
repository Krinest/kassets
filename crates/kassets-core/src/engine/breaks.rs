//! What the parts of a model are broken into, for a build and for whoever looks at the model: what is seen is
//! what an engine gets.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use super::cut::{cut, flipped, is_occurrence, number_of};
use super::same::is_own_mirror;
use super::worn::described;
use super::{EngineError, dressed, identities_of, shapes, worn_of};
use crate::changes::{Changes, Looks, Piece, Places};
use crate::export::as_seen;
use crate::folder::Folder;
use crate::glb::pictures::Images;
use crate::made_of::MadeOf;
use crate::matters::Breakable;
use crate::model::Surface;
use crate::solids::{Axis, Broken, Budget, Refusal, SIGNS, Solid, seed_of};
use crate::{Limits, Model, project};

/// The mark of the faces inside. No cut has one so high, and those of the signs come after it.
pub const INSIDE: u32 = SIGNS - 1;

/// Why a part is not broken that a variant changes more than its pieces can show.
const CHANGED: &str = "a variant hides some of its faces, or puts a texture on them";

/// What each piece draws: its surfaces, by their marks.
pub(super) type Drawn = Vec<Vec<(u32, Surface)>>;

/// How a part is broken in the output that an engine has of it. Nothing is broken before
/// [`Break::pieces`].
#[derive(Clone, Debug)]
pub struct Break {
    /// What its faces wear, those inside too.
    pub breakable: Arc<Breakable>,
    /// Where it is in its part: not in a mirror when the output is not.
    pub shape: Solid,
    pub size: f64,
    pub seed: u64,
    /// See [`Solid::broken_from`].
    pub from: [u8; 32],
}

impl Break {
    /// Two that have the same have the same pieces to the last bit, whatever they wear.
    pub fn key(&self) -> [[u8; 32]; 2] {
        [self.from, self.shape.looks_from()]
    }

    /// Breaks it, which may take seconds.
    pub fn pieces(&self) -> Result<Broken, Refusal> {
        self.pieces_while(&|| true)
    }

    /// The same, for whoever may stop it: see [`Solid::broken_while`].
    pub fn pieces_while(&self, go_on: &dyn Fn() -> bool) -> Result<Broken, Refusal> {
        Ok(self.drawn(&mut Budget::default(), go_on)?.0)
    }

    /// The same with what the pieces draw, which has to fit too.
    pub(super) fn drawn(
        &self,
        budget: &mut Budget,
        go_on: &dyn Fn() -> bool,
    ) -> Result<(Broken, Drawn), Refusal> {
        let (size, seed) = (self.size, self.seed);
        let broken = self.shape.broken_while(size, seed, INSIDE, budget, go_on)?;
        // That of the faces under a sign, which may hide all of them.
        let pattern = |under: u32| {
            let mut faces = self.breakable.faces.iter();
            let found = faces.find(|it| self.shape.under(it.mark) == under);
            found.and_then(|it| it.pattern)
        };
        let drawn = broken.pieces.iter();
        let drawn = drawn.map(|piece| piece.shape.surfaces(pattern, budget));
        let drawn = drawn.collect::<Result<_, _>>()?;
        Ok((broken, drawn))
    }
}

/// How a part is broken, or why it is not. None when nothing asks for it. `id` is its identity in its output,
/// `is_changed` what [`is_changed`] says, and `is_folded` whether the output is in a mirror that is itself.
pub(super) fn broken_as(
    made_of: &MadeOf,
    part: usize,
    id: &str,
    is_changed: bool,
    is_folded: impl FnOnce() -> bool,
) -> Option<Result<Break, String>> {
    if let Some(why) = made_of.not_broken.get(part).copied().flatten() {
        return Some(Err(why.to_string()));
    }
    let breakable = made_of.breakable.get(part)?.as_ref()?;
    let matter = made_of.matter(part)?;
    let size = matter.pieces?;
    if is_changed {
        return Some(Err(CHANGED.to_owned()));
    }
    // The plain one is taken in its place once it is there: the two have the same pieces.
    let shape = match is_folded() {
        true => breakable.shape.mirrored(Axis::X),
        false => breakable.shape.clone(),
    };
    let seed = seed_of(matter.seed.unwrap_or_default(), id);
    Some(Ok(Break {
        from: shape.broken_from(size, seed),
        breakable: Arc::clone(breakable),
        shape,
        size,
        seed,
    }))
}

/// Whether a variant changes a part that wears these materials more than its pieces can show.
pub(super) fn is_changed(
    looks: &Looks,
    part: usize,
    mut materials: impl Iterator<Item = Option<usize>>,
) -> bool {
    materials.any(|material| {
        let look = looks.of(Piece { part, material });
        look.hidden || look.texture.is_some()
    })
}

/// Whether nothing tells an output from its mirror: neither its shapes, nor the places in it. `worn` are its
/// materials, each with whether it wears a picture, and `is_so` says the same of what a part of it places.
pub(super) fn is_symmetric(
    model: &Model,
    worn: &[(String, bool)],
    mut is_so: impl FnMut(usize) -> bool,
) -> bool {
    let worn = worn_of(worn);
    let mut parts = model.parts.iter().enumerate();
    parts.all(|(at, part)| flipped(part.local) == part.local && is_so(at))
        && shapes(model).all(|mesh| is_own_mirror(mesh, &worn))
}

/// What the parts of a model that a script made break into, as [a build](super) breaks them.
#[derive(Clone, Debug)]
pub struct Breaks {
    /// For each part: the place of its own among the breaks, or why it is not broken. None when nothing asks
    /// for it, and for one that is hidden.
    pub parts: Vec<Option<Result<usize, String>>>,
    /// Each once: the parts that share one have the same pieces to the last bit.
    pub breaks: Vec<Break>,
}

impl Breaks {
    /// Finds them, and breaks nothing. `made_of` holds the shapes, which a run gives when it is asked:
    /// see [`MadeOf::breakable`]. `looks` is what the parts of this very model look like.
    pub fn of(
        model: &Model,
        made_of: &MadeOf,
        looks: &Looks,
        folder: &Folder,
    ) -> Result<Self, EngineError> {
        let identities = identities_of(model, made_of)?;
        let mut mirrors = Mirrors {
            model,
            made_of,
            folder,
            root: project::root_of(folder),
            is_dressed: dressed(model),
            known: HashMap::new(),
        };
        let mut all = Self {
            parts: Vec::with_capacity(model.parts.len()),
            breaks: Vec::new(),
        };
        let mut known = HashMap::new();
        // The part that is the root of the output of each one.
        let mut roots: Vec<usize> = Vec::with_capacity(model.parts.len());
        for (at, part) in model.parts.iter().enumerate() {
            let holder = part.parent.filter(|_| !is_occurrence(model, made_of, at));
            let root = holder.map_or(at, |holder| roots[holder]);
            roots.push(root);
            if looks.hides(at) {
                all.parts.push(None);
                continue;
            }
            let id = match root == at {
                true => "",
                false => identities[at].as_str(),
            };
            let surfaces = part.mesh.map(|mesh| &model.meshes[mesh].surfaces);
            let surfaces = surfaces.into_iter().flatten();
            let surfaces = surfaces.filter(|surface| !surface.triangles.is_empty());
            let is_changed = is_changed(looks, at, surfaces.map(|surface| surface.material));
            let own = broken_as(made_of, at, id, is_changed, || mirrors.is_folded(root));
            all.parts.push(own.map(|own| {
                let own = own?;
                let next = all.breaks.len();
                let key = (own.from, own.shape.looks_from());
                let place = *known.entry(key).or_insert(next);
                if place == next {
                    all.breaks.push(own);
                }
                Ok(place)
            }));
        }
        Ok(all)
    }
}

/// The occurrences of a model that are in a mirror.
struct Mirrors<'a> {
    model: &'a Model,
    made_of: &'a MadeOf,
    folder: &'a Folder,
    /// That of the project.
    root: &'a Path,
    /// For each part, whether a variant that is placed may change it, or something in it.
    is_dressed: Vec<bool>,
    /// Whether an occurrence is its own mirror, by its number.
    known: HashMap<String, bool>,
}

impl Mirrors<'_> {
    /// Whether the output of an occurrence is the plain one, though it is placed in a mirror.
    fn is_folded(&mut self, at: usize) -> bool {
        self.made_of.is_in_a_mirror(at) && self.is_symmetric(at)
    }

    fn is_symmetric(&mut self, at: usize) -> bool {
        let number = (!self.is_dressed[at]).then(|| number_of(self.model, self.made_of, at));
        if let Some(&known) = number.as_ref().and_then(|number| self.known.get(number)) {
            return known;
        }
        // One that cannot be said has no build either.
        let is_symmetric = self.compared(at).unwrap_or(false);
        if let Some(number) = number {
            self.known.insert(number, is_symmetric);
        }
        is_symmetric
    }

    /// None when its output cannot be said.
    fn compared(&mut self, at: usize) -> Option<bool> {
        let (model, made_of) = (self.model, self.made_of);
        let ranks = made_of.parts.get(at)?.as_ref()?;
        if made_of.sources.get(*ranks.first()?)?.motions > 0 {
            return Some(false);
        }
        let cut = cut(model, made_of, at, "");
        let looks = Places::of(&cut.model).looks(&Changes::default());
        let seen = as_seen(&cut.model, &looks, self.folder, &Limits::default()).ok()?;
        let mut images = Images::new(&seen.model);
        let mut worn = Vec::with_capacity(seen.origins.len());
        for (index, origin) in seen.origins.iter().enumerate() {
            let whole = origin.of.map(|material| cut.materials[material]);
            let id = whole.map(|whole| made_of.material_identity(model, whole, self.root));
            let id = id.unwrap_or_default();
            let known = described(&mut images, (&seen.model, index), (&id, &id), self.root).ok()?;
            let is_pictured = known.laid.is_some() || seen.model.materials[index].is_apart;
            worn.push((id, is_pictured));
        }
        let mut whole = vec![at; seen.model.parts.len()];
        for (before, now) in seen.became.iter().enumerate() {
            if let Some(now) = now {
                whole[*now] = cut.parts[before];
            }
        }
        Some(is_symmetric(&seen.model, &worn, |part| {
            let placed = whole[part];
            placed == at || !is_occurrence(model, made_of, placed) || self.is_symmetric(placed)
        }))
    }
}
