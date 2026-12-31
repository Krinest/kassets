//! A model on the card with the places that a hand gives to its pieces, before its script runs again.

use std::collections::HashSet;

use kassets_core::by_hand::standing::Puts;

use super::{Posed, next};
use crate::Scene;

impl Scene {
    /// Shows a model where a hand puts its pieces: what `puts` moves is there, what it takes away is
    /// hidden, and the others are where the model has them, whatever was shown before. `puts` has to be of
    /// the model of this scene. As with [`Self::pose`], only places are written, and the light is that of a
    /// scene that is [held](Self::hold) or the exact one. [`Self::rest`] gives all back.
    ///
    /// The ball around the model and its lowest point are those of the model as it is made with what
    /// moved: they depend on these places alone, and not on the way there.
    pub fn place(&mut self, puts: &Puts) {
        if *puts == Puts::default() {
            return self.rest();
        }
        let moving: Vec<usize> = puts.moved.iter().map(|put| put.part).collect();
        // A hand moves the same piece again and again.
        if self.posed.as_ref().is_some_and(|it| !it.is_of(&moving)) {
            self.rest();
        }
        let was_current = self.has_masks_of_now();
        let mut posed = match self.posed.take() {
            Some(posed) => posed,
            None => Posed::of(self, &moving),
        };
        posed.id = next();
        posed.stand(puts);
        posed.bounds = self.bounds;
        let gone: HashSet<usize> = puts.gone.iter().copied().collect();
        for piece in &mut self.pieces {
            piece.is_gone = gone.contains(&piece.key.part);
        }
        self.show(posed, was_current);
    }
}

impl Posed {
    /// Whether it is what a hand moved, and these parts.
    fn is_of(&self, moving: &[usize]) -> bool {
        let own = self.tracks.iter().map(|at| Some(self.parts[(*at)?]));
        self.noted.is_none() && own.eq(moving.iter().map(|part| Some(*part)))
    }

    /// Puts the parts where a hand has them, to the last bit: only one that `puts` does not know, a zone
    /// that was put on the model since, is counted from what holds it.
    fn stand(&mut self, puts: &Puts) {
        let mut given = vec![None; self.parts.len()];
        for (at, put) in self.tracks.iter().zip(&puts.moved) {
            if let Some(at) = *at {
                given[at] = Some(put.world);
            }
        }
        self.settle(|at| given[at]);
    }
}

#[cfg(test)]
mod tests;
