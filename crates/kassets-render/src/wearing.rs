//! The changes of a model on the graphics card: some numbers for each piece, and what is hidden.
//!
//! Nothing of the model is read, decoded nor sent again for them.

use bytemuck::{Pod, Zeroable, cast_slice};
use kassets_core::changes::{Look, Looks};

use crate::prepared::Coordinates;
use crate::{PieceKey, Scene};

/// What a piece has in place of what its material says. The same as `Change` in `material.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct Change {
    /// Linear. The last number is 0 when there is none.
    tint: [f32; 4],
    /// Below 0 when there is none.
    roughness: f32,
    metallic: f32,
    /// What the coordinates of the model are multiplied by for the texture that is worn.
    scale: f32,
    /// The length of its pattern in metres when it is laid without them. 0 when it is not.
    projected: f32,
}

/// The length of a pattern nobody said, on a piece without coordinates.
const USUAL_PATTERN: f32 = 1.0;

impl Change {
    /// As the model was opened.
    pub const NONE: Self = Self {
        tint: [0.0; 4],
        roughness: -1.0,
        metallic: -1.0,
        scale: 1.0,
        projected: 0.0,
    };

    fn of(look: &Look, coordinates: Coordinates) -> Self {
        let tint = look.tint.map(|tint| tint.linear().extend(1.0).to_array());
        Self {
            tint: tint.unwrap_or(Self::NONE.tint),
            roughness: look.roughness.map_or(-1.0, |share| share.get()),
            metallic: look.metallic.map_or(-1.0, |share| share.get()),
            ..Self::NONE
        }
        .laid(look, coordinates)
    }

    /// How the texture is laid: see `docs/changes.md`.
    fn laid(self, look: &Look, coordinates: Coordinates) -> Self {
        if look.texture.is_none() {
            return self;
        }
        let pattern = look.pattern.map(|length| length.get());
        match (coordinates, pattern) {
            (Coordinates::Even(length), Some(pattern)) => Self {
                scale: length / pattern,
                ..self
            },
            (Coordinates::Even(_) | Coordinates::Uneven, None) => self,
            (Coordinates::Uneven | Coordinates::None, _) => Self {
                projected: pattern.unwrap_or(USUAL_PATTERN),
                ..self
            },
        }
    }
}

/// The changes of the pieces of a scene, in their order.
pub(crate) struct Changed {
    pub buffer: wgpu::Buffer,
    /// What the buffer holds.
    values: Vec<Change>,
    /// The bytes that were sent since the model was.
    #[cfg(test)]
    sent: usize,
}

impl Changed {
    pub fn new(buffer: wgpu::Buffer, values: Vec<Change>) -> Self {
        Self {
            buffer,
            values,
            #[cfg(test)]
            sent: 0,
        }
    }
}

impl Scene {
    /// Puts the changes of the model on it, in place of those it had: the next image has them. The
    /// tint, the roughness, the metal and what is hidden are drawn. The textures and the layers stay
    /// as they were: a [`Wardrobe`](crate::Wardrobe) has to make them ready.
    ///
    /// The looks are those of the model it was made from. Whether something is not as it was, and
    /// has to be drawn again.
    pub fn wear(&mut self, looks: &Looks) -> bool {
        self.wear_each(|piece| looks.of(piece))
    }

    /// The same, from the look of each piece.
    pub(crate) fn wear_each(&mut self, look: impl Fn(PieceKey) -> Look) -> bool {
        let mut is_moved = false;
        // The first that is not the same, and the last one.
        let mut changed: Option<(usize, usize)> = None;
        let pieces = self.pieces.iter_mut().zip(&mut self.changed.values);
        for (index, (piece, value)) in pieces.enumerate() {
            let look = look(piece.key);
            is_moved |= piece.is_hidden != look.hidden;
            piece.is_hidden = look.hidden;
            if piece.asked != look.texture || piece.asked_layers != look.layers {
                self.dressed = None;
            }
            let new = Change::of(&look, piece.coordinates);
            piece.asked = look.texture;
            piece.asked_layers = look.layers;
            if *value != new {
                *value = new;
                changed = Some((changed.map_or(index, |(first, _)| first), index));
            }
        }
        if is_moved {
            self.lighting.has_moved();
        }
        if let Some((first, last)) = changed {
            // In one go, with those between them: they are small.
            let bytes: &[u8] = cast_slice(&self.changed.values[first..=last]);
            let place = (first * size_of::<Change>()) as u64;
            self.queue.write_buffer(&self.changed.buffer, place, bytes);
            #[cfg(test)]
            {
                self.changed.sent += bytes.len();
            }
        }
        is_moved || changed.is_some()
    }
}

#[cfg(test)]
mod tests;
