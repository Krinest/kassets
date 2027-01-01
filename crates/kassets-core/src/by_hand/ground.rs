//! Where the ground of a model is: what stands on it touches something, though the model draws nothing there.

use glam::Mat4;

use super::Piece;
use super::carrying::LET;
use super::standing::{Placer, Puts};
use crate::Model;

/// The ground is y = 0, from where a script builds up, and the lowest point of the model too, where a window lets
/// a piece fall. No hand lowers it: a piece that one puts far under all the rest would stand on itself. A rope is not
/// counted: it hangs from what holds it, and a piece beside a quay would land where the rope sags.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ground {
    /// The height of that lowest point.
    pub(super) lowest: f64,
}

impl Ground {
    /// `model` is as it was made, `placer` is of it, and `puts` is what these pieces change in it.
    pub fn of(model: &Model, placer: &Placer, (pieces, puts): (&[Piece], &Puts)) -> Self {
        let mut worlds: Vec<Mat4> = model.parts.iter().map(|part| part.world).collect();
        put(&mut worlds, puts);
        let foot = |part: usize, world: Mat4| {
            let mesh = &model.meshes[model.parts[part].mesh?];
            Some(f64::from(mesh.bounds_at(&world)?.min.y))
        };
        Self::under(model, placer, pieces, (&worlds, &puts.gone), &foot)
    }

    /// The same, where these `worlds` have the parts, without those that are `gone`, in their order. `foot` says how
    /// low a part is there: None when it shows nothing.
    pub(super) fn under(
        model: &Model,
        placer: &Placer,
        pieces: &[Piece],
        (worlds, gone): (&[Mat4], &[usize]),
        foot: &dyn Fn(usize, Mat4) -> Option<f64>,
    ) -> Self {
        let mut homes: Vec<Mat4> = model.parts.iter().map(|part| part.world).collect();
        match placer.by_script(pieces) {
            Some(puts) => put(&mut homes, &puts),
            // Nobody knows what a hand lowered.
            None => homes.copy_from_slice(worlds),
        }
        let mut is_added = vec![false; worlds.len()];
        for part in 0..worlds.len() {
            if placer.before(part).is_some_and(|before| before.is_added) {
                placer.each(part, |inside| is_added[inside] = true);
            }
        }
        let (mut now, mut by_script) = (f64::INFINITY, f64::INFINITY);
        for (part, (world, home)) in worlds.iter().zip(&homes).enumerate() {
            if gone.binary_search(&part).is_ok() || placer.is_rope(part) {
                continue;
            }
            let Some(low) = foot(part, *world) else {
                continue;
            };
            now = now.min(low);
            if !is_added[part] {
                let there = if home == world {
                    Some(low)
                } else {
                    foot(part, *home)
                };
                by_script = by_script.min(there.unwrap_or(low));
            }
        }
        let lowest = now.max(by_script);
        // It has no end when the script shows nothing.
        Self {
            lowest: if lowest.is_finite() { lowest } else { 0.0 },
        }
    }

    /// Whether a thing whose lowest point is there stands on it.
    pub(crate) fn holds(self, foot: f64) -> bool {
        [0.0, self.lowest].iter().any(|it| (foot - it).abs() <= LET)
    }

    /// How high a thing whose lowest point is there is over it. None when it is under it.
    pub(crate) fn height(self, foot: f64) -> Option<f64> {
        let heights = [0.0, self.lowest].map(|it| foot - it).into_iter();
        heights.filter(|height| *height > 0.0).reduce(f64::min)
    }
}

/// Puts these places among those of all the parts.
fn put(worlds: &mut [Mat4], puts: &Puts) {
    for put in &puts.moved {
        if let Some(world) = worlds.get_mut(put.part) {
            *world = put.world;
        }
    }
}
