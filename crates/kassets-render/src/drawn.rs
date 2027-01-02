//! What a picture draws of a model: the pieces that are in sight, and those of one mesh and one look
//! together.

use std::collections::HashMap;
use std::ops::Range;

use kassets_core::glam::{Mat4, Vec3};

use crate::broken::Through;
use crate::parts::is_away;
use crate::prepared::LookKind;
use crate::scene::{Piece, Scene};

/// How much wider than the picture the pieces are looked for in: see [`is_away`].
const WIDER: f32 = 1.1;

/// Pieces that are drawn at once.
pub(crate) struct Run<'a> {
    /// The first of them: the others have its mesh, its material and its faces.
    pub piece: &'a Piece,
    /// Their places among the numbers that are written for the picture.
    pub numbers: Range<u32>,
}

impl Scene {
    /// Finds the order that a picture draws its pieces in, once for all: those of one material follow each
    /// other, from the place of the first of them in the model, and among them those that can be drawn
    /// together, the same way; the zones come last, over the others.
    ///
    /// It says which is seen where two faces share a plane. Of what is solid, it is the one that comes last
    /// in this order; of what is cut out, the one that comes first, but for a zone, which is over what it
    /// was taken from; and what is solid is over what is cut out. A click follows it: see
    /// [`Renderer::ask`](crate::Renderer::ask). It only depends on the model, never on what a piece wears, on
    /// where the camera is nor on what is in sight: a texture that is tried on a piece does not change which
    /// face is seen elsewhere.
    pub(crate) fn put_in_order(&mut self) {
        // Only asked for what is in it: it gives no order.
        let (mut firsts, mut looks) = (HashMap::new(), HashMap::new());
        let keys = (0_u32..).zip(&self.pieces).map(|(index, piece)| {
            let (look, first) = match self.kind_of(piece) {
                Some(kind @ (material, _, is_turned)) => (
                    *looks.entry((material, is_turned)).or_insert(index),
                    *firsts.entry(kind).or_insert(index),
                ),
                None => (index, index),
            };
            (piece.over.is_some(), look, first, index)
        });
        let mut keys: Vec<_> = keys.collect();
        keys.sort_unstable();
        self.order = keys.into_iter().map(|(.., index)| index).collect();
    }

    /// The pieces that are shown, in that order.
    pub(crate) fn in_order(&self) -> impl Iterator<Item = &Piece> {
        let pieces = self.order.iter().map(|index| &self.pieces[*index as usize]);
        pieces.filter(|piece| self.is_shown(piece))
    }

    /// What the pieces that follow each other have in common: their material, their mesh, and whether a
    /// mirror turns the faces that are left out. None for one that is always drawn alone: it is a zone, or
    /// something is seen through it.
    fn kind_of(&self, piece: &Piece) -> Option<(usize, usize, bool)> {
        let material = &self.materials[piece.material];
        let is_alone = piece.over.is_some() || material.kind == LookKind::Clear;
        let is_turned = piece.mirrored && !material.double_sided;
        (!is_alone).then_some((piece.material, piece.shape, is_turned))
    }

    /// The same for those that are drawn at once: one that has a texture or layers of its own is drawn alone,
    /// between those before it and those after it.
    fn kind_at_once(&self, piece: &Piece) -> Option<(usize, usize, bool)> {
        if piece.worn.is_some() || piece.layered.is_some() {
            return None;
        }
        self.kind_of(piece)
    }

    /// What is solid or cut out in the picture of this view, without the zones, and the numbers of all these
    /// pieces. A movement may have turned a piece over since they were put in order: it only makes more
    /// runs.
    pub(crate) fn at_once(&self, view: &Mat4) -> (Vec<Run<'_>>, Vec<u32>) {
        #[cfg(test)]
        self.sorted.set(self.sorted.get() + 1);
        let mut runs: Vec<Run> = Vec::new();
        let mut numbers = Vec::new();
        let pieces = self.in_order().filter(|piece| {
            piece.over.is_none()
                && self.materials[piece.material].kind != LookKind::Clear
                && self.triangles(piece) > 0
                && self.is_in_sight(piece, view)
        });
        for piece in pieces {
            let at = numbers.len() as u32;
            numbers.push(piece.index);
            let kind = self.kind_at_once(piece);
            #[cfg(test)]
            let kind = if self.alone.get() { None } else { kind };
            match runs.last_mut() {
                Some(run) if kind.is_some() && self.kind_at_once(run.piece) == kind => {
                    run.numbers.end = at + 1;
                }
                _ => runs.push(Run {
                    piece,
                    numbers: at..at + 1,
                }),
            }
        }
        (runs, numbers)
    }

    /// Whether something of a piece may be in the picture of this view, by the box around where it is
    /// drawn: what a movement moves is where it moved it, and a broken piece where it went. What hides it
    /// is not looked at. Its shadow may be seen all the same, and its outline has its own list.
    pub(crate) fn is_in_sight(&self, piece: &Piece, view: &Mat4) -> bool {
        #[cfg(test)]
        if self.alone.get() {
            return true;
        }
        #[cfg(test)]
        self.looked.set(self.looked.get() + 1);
        !is_away(&self.corners(piece), view, WIDER)
    }

    /// What is seen through in the picture of this view, the farthest first from an eye that is towards
    /// `back`. What is out of sight is left out once all is sorted, so that the order is always the same.
    pub(crate) fn clear_in_sight(&self, view: &Mat4, back: Vec3) -> Vec<Through<'_>> {
        let pieces = self.pieces_shown().filter(|piece| {
            piece.over.is_none() && self.materials[piece.material].kind == LookKind::Clear
        });
        let mut clear = self.farthest_first(pieces, back);
        clear.retain(|seen| self.is_in_sight(seen.piece, view));
        clear
    }

    /// Counts a draw of so many triangles.
    pub(crate) fn asks(&self, triangles: usize) {
        let [draws, all] = self.asked.get();
        self.asked.set([draws + 1, all + triangles]);
    }
}

#[cfg(test)]
mod tests;
