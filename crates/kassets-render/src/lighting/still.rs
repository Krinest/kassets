//! What does not move of a large model, while a movement moves the rest: its depth, seen from the few
//! directions that the light of such a model has then, is drawn once in maps apart. Each image copies them
//! to those that are read, and draws only what moves over them.
//!
//! The nearest is kept in a map, whatever comes first: these are to the bit the maps of the whole model.

use std::ops::Range;
use std::sync::{Arc, Weak};

use super::{Lighting, Main, Making, RAYS, SeenByMaps, has_room};
use crate::Light;
use crate::offscreen::extent;
use crate::prepared::LookKind;
use crate::renderer::Common;
use crate::scene::Scene;
use crate::wardrobe::Outfit;

/// The maps of what does not move, all there or on their way.
pub(super) struct Still {
    of: Of,
    making: Making,
}

/// What these maps are made from, beside their light and their place: they are drawn again as soon as it is
/// not the same. Nothing else says that they are old.
#[derive(PartialEq)]
struct Of {
    /// The pieces that are shown and do not move: see [`Scene::casting`].
    runs: Vec<Range<usize>>,
    /// What those with holes wear, for each of the runs that have some.
    worn: Vec<Holes>,
}

/// The outfit that says where the holes of a piece are, if it wears one. It is only known, not held: its
/// textures leave the card as they would.
struct Holes(Weak<Outfit>);

impl PartialEq for Holes {
    fn eq(&self, other: &Self) -> bool {
        Weak::ptr_eq(&self.0, &other.0)
    }
}

impl Lighting {
    /// The first map of what does not move.
    fn first_still(&self) -> usize {
        RAYS + 2 * self.few
    }

    /// Puts the depth of what does not move in these maps, which are as many.
    pub(super) fn copy_still(&self, encoder: &mut wgpu::CommandEncoder, to: &Range<usize>) {
        let from = |map: usize| wgpu::TexelCopyTextureInfo {
            origin: wgpu::Origin3d {
                z: map as u32,
                ..wgpu::Origin3d::ZERO
            },
            ..self.texture.as_image_copy()
        };
        let size = wgpu::Extent3d {
            depth_or_array_layers: to.len() as u32,
            ..extent(self.side, self.side)
        };
        encoder.copy_texture_to_texture(from(self.first_still()), from(to.start), size);
    }
}

impl Scene {
    /// The pieces that move, by their places in the scene, when the others are kept apart: a movement moves
    /// them, and the model is too large for a shadow of all of it in one image.
    pub(super) fn moving(&self) -> Option<Arc<[u32]>> {
        let posed = self.posed.as_ref().filter(|_| self.lighting.kept > 0)?;
        Some(posed.moving())
    }

    /// Draws the maps of what does not move, by what is `left` of what an image may ask, unless they are
    /// there. Gives their light and their place once they are, even if nothing is left to draw over them in
    /// this image.
    pub(super) fn keep_still(
        &self,
        common: &Common,
        still: &mut Option<Still>,
        moving: &[u32],
        light: Light,
        left: &mut [usize; 2],
    ) -> Option<(Light, SeenByMaps)> {
        let (of, seen) = (self.still_of(moving), self.seen_by_maps());
        // Those that are half way are finished even if the light has moved since, or the ball around the
        // model, as when a hand takes a piece out of it: else a shadow would not move as long as they do.
        let is_it = |still: &Still| {
            let making = &still.making;
            let is_now = making.main.light == light && making.seen == seen;
            still.of == of && (is_now || !making.is_drawn())
        };
        if !still.as_ref().is_some_and(is_it) {
            let first = self.lighting.first_still();
            let maps = first..first + self.lighting.kept;
            let main = Main {
                light,
                maps: maps.clone(),
                step: 1,
            };
            self.lighting.write_rays(common, seen, &main, first);
            let making = Making::new(maps.collect(), main, seen);
            *still = Some(Still { of, making });
        }
        let Still { of, making } = still.as_mut()?;
        while has_room(*left) && !making.is_drawn() {
            self.draw_some(common, making, &of.runs, left);
        }
        let is_drawn = making.is_drawn();
        is_drawn.then_some((making.main.light, making.seen))
    }

    /// What the maps of all but these pieces are made from now.
    fn still_of(&self, moving: &[u32]) -> Of {
        let runs = self.casting(|piece| moving.binary_search(&piece).is_err());
        let firsts = runs.iter().map(|run| self.casters[run.start] as usize);
        let firsts = firsts.map(|index| &self.pieces[index]);
        // The maps of what is solid read nothing of what it wears.
        let with_holes =
            firsts.filter(|piece| self.materials[piece.material].kind != LookKind::Opaque);
        let worn = with_holes.map(|piece| {
            let worn = piece.worn.as_ref();
            Holes(worn.map_or_else(Weak::new, Arc::downgrade))
        });
        Of {
            worn: worn.collect(),
            runs,
        }
    }
}

#[cfg(test)]
mod tests;
