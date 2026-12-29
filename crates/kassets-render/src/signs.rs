//! The signs of a script that asks for one picture, as they are drawn before its export: see
//! `docs/one-picture.md`.

use std::sync::{Arc, Mutex, PoisonError};

use kassets_core::export::painting;
use kassets_core::layout::{self, Signs};
use kassets_core::model::{Texture, TextureSource};
use kassets_core::{Limits, Model};

/// The bytes of the painted signs that are kept from a run to the next: a setting that is dragged
/// paints none again while its signs stay as they are.
const KEPT: usize = 64 << 20;

/// A painted sign: what it is painted from, as one number, and its file.
type Painted = ([u8; 32], Arc<Vec<u8>>);

/// The signs painted or drawn last, the last one first.
static PAINTED: Mutex<Vec<Painted>> = Mutex::new(Vec::new());

/// Gives `draw` the model of a script that asks for one picture, `picture`, with the image of each
/// of its `signs` over what is under it where it is seen through, as its export paints it, then makes
/// the model as it was again: what is not drawn reads the images. Without one picture or without a
/// sign, it is the model as it is, whose images hide all that is under them, as in its export.
pub fn with_signs_shown<T>(
    model: &mut Model,
    (picture, signs): (Option<layout::Asked>, &Signs),
    limits: &Limits,
    draw: impl FnOnce(&Model) -> T,
) -> T {
    let Some(asked) = picture.filter(|_| !signs.is_empty()) else {
        return draw(model);
    };
    let painted: Vec<(usize, Arc<Vec<u8>>)> = painting::signs_to_draw(model, signs, asked)
        .iter()
        .filter_map(|sign| Some((sign.material, painted(model, signs, sign, limits)?)))
        .collect();
    let textures = model.textures.len();
    let mut kept = Vec::new();
    for (material, png) in painted {
        let next = model.textures.len();
        let Some(map) = model.materials[material].base_color_map.as_mut() else {
            continue;
        };
        let name = model.textures[map.texture].name.clone();
        kept.push((material, map.texture));
        map.texture = next;
        model.textures.push(Texture {
            name,
            source: TextureSource::Embedded(png.to_vec()),
            found: None,
        });
    }
    let drawn = draw(model);
    for (material, texture) in kept {
        if let Some(map) = model.materials[material].base_color_map.as_mut() {
            map.texture = texture;
        }
    }
    model.textures.truncate(textures);
    drawn
}

/// The picture of a sign, painted for a run before when nothing it is painted from changed since.
fn painted(
    model: &Model,
    signs: &Signs,
    sign: &painting::ToDraw,
    limits: &Limits,
) -> Option<Arc<Vec<u8>>> {
    let lock = || PAINTED.lock().unwrap_or_else(PoisonError::into_inner);
    let known = keep(&mut lock(), sign.key, None);
    if known.is_some() {
        return known;
    }
    // Not while it is held: another thread may draw meanwhile.
    let png = Arc::new(painting::sign_drawn(model, signs, sign, limits)?);
    keep(&mut lock(), sign.key, Some(png))
}

/// Puts the sign of `key` first, `png` when it is given, and lets go of those that were drawn least
/// lately past [`KEPT`] bytes. None when it is not there.
fn keep(all: &mut Vec<Painted>, key: [u8; 32], png: Option<Arc<Vec<u8>>>) -> Option<Arc<Vec<u8>>> {
    let known = all
        .iter()
        .position(|(it, _)| *it == key)
        .map(|at| all.remove(at).1);
    let png = png.or(known)?;
    all.insert(0, (key, Arc::clone(&png)));
    let mut bytes = 0;
    all.retain(|(_, it)| {
        bytes += it.len();
        bytes <= KEPT
    });
    Some(png)
}
