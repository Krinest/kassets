//! The movements of a model as the animations of its GLB: one for each, under its name, whose keys
//! are the moments that were noted. See `docs/movements.md`.

use glam::{Quat, Vec3};
use serde_json::{Map as Object, Value, json};

use super::WriteError;
use super::geometry::Buffer;
use crate::Model;
use crate::motions::{Clip, Place};
use crate::report::quoted;

/// What glTF calls the straight line between two keys, and a turn by the shortest way.
const LINEAR: &str = "LINEAR";

/// What a place made again from a matrix may differ by in its last bits, and is no change: the size
/// of a part that only turns is 0.99999994 at a moment and 1 at another.
const NOISE: f32 = 1e-6;

/// The animations of the clips, in their order, and what is not written of them. The nodes that they
/// move say their places as a move, a turn and a size, the same that their keys are made of: glTF
/// moves no node that has a matrix.
pub(super) fn animations(
    clips: &[Clip],
    model: &Model,
    nodes: &mut [Object<String, Value>],
    buffer: &mut Buffer,
) -> Result<(Vec<Value>, Vec<String>), WriteError> {
    let mut animations = Vec::with_capacity(clips.len());
    let mut lost = Vec::new();
    for clip in clips {
        let noted = &clip.noted;
        let name = quoted(&clip.name);
        let count = noted.times.len();
        let mut samplers: Vec<Value> = Vec::new();
        let mut channels: Vec<Value> = Vec::new();
        // Written once, for all its channels, when one is.
        let mut times = None;
        for track in &noted.tracks {
            let wrong = |what: &str| WriteError::Model(format!("the movement {name} {what}"));
            let (Some(part), Some(node)) = (model.parts.get(track.part), nodes.get_mut(track.part))
            else {
                return Err(wrong("moves a part that is not there"));
            };
            let is_whole = track.translations.len() == count
                && track.rotations.len() == count
                && (track.scales.len() == 1 || track.scales.len() == count);
            if !is_whole {
                return Err(wrong("has a part without a place at each moment"));
            }
            let rest = Place::of(&part.local).ok_or_else(|| {
                let path = model.part_path(track.part);
                wrong(&format!(
                    "moves {path}, whose place is no move, turn and size"
                ))
            })?;
            let translations = track.translations.iter().map(|it| it.to_array());
            let rotations = track.rotations.iter().map(|it| it.to_array());
            let scales = (0..count).map(|at| track.scales[at.min(track.scales.len() - 1)]);
            let scales = scales.map(|it| it.to_array());
            let paths: [(&str, Vec<f32>, &str, bool); 3] = [
                (
                    "translation",
                    translations.flatten().collect(),
                    "VEC3",
                    track
                        .translations
                        .iter()
                        .all(|it| it.abs_diff_eq(rest.translation, NOISE)),
                ),
                (
                    "rotation",
                    rotations.flatten().collect(),
                    "VEC4",
                    track.rotations.iter().all(|it| {
                        // Both are one turn.
                        it.abs_diff_eq(rest.rotation, NOISE)
                            || (-*it).abs_diff_eq(rest.rotation, NOISE)
                    }),
                ),
                (
                    "scale",
                    scales.flatten().collect(),
                    "VEC3",
                    track
                        .scales
                        .iter()
                        .all(|it| it.abs_diff_eq(rest.scale, NOISE)),
                ),
            ];
            let mut is_moved = false;
            for (path, values, kind, is_still) in paths {
                if is_still {
                    continue;
                }
                let input = match times {
                    Some(times) => times,
                    None => {
                        let first = noted.times.first().copied().unwrap_or_default();
                        let bounds = Some((first, noted.seconds()));
                        let at = accessor(buffer, &noted.times, "SCALAR", count, bounds)?;
                        *times.insert(at)
                    }
                };
                let output = accessor(buffer, &values, kind, count, None)?;
                channels.push(json!({
                    "sampler": samplers.len(),
                    "target": { "node": track.part, "path": path },
                }));
                samplers.push(json!({
                    "input": input,
                    "interpolation": LINEAR,
                    "output": output,
                }));
                is_moved = true;
            }
            if is_moved {
                at_rest(node, &rest);
            }
        }
        if channels.is_empty() {
            lost.push(format!(
                "the movement {name} moves nothing that is written: it has no clip"
            ));
            continue;
        }
        animations.push(json!({
            "name": clip.name,
            "channels": channels,
            "samplers": samplers,
        }));
    }
    Ok((animations, lost))
}

/// The place of a node at rest as a move, a turn and a size, in place of what it says.
fn at_rest(node: &mut Object<String, Value>, rest: &Place) {
    for key in ["matrix", "translation", "rotation", "scale"] {
        node.remove(key);
    }
    if rest.translation != Vec3::ZERO {
        node.insert("translation".into(), json!(rest.translation.to_array()));
    }
    if rest.rotation != Quat::IDENTITY {
        node.insert("rotation".into(), json!(rest.rotation.to_array()));
    }
    if rest.scale != Vec3::ONE {
        node.insert("scale".into(), json!(rest.scale.to_array()));
    }
}

/// An accessor of numbers that no vertex uses, with its bounds when they are asked for: glTF asks for
/// those of the times.
fn accessor(
    buffer: &mut Buffer,
    values: &[f32],
    kind: &str,
    count: usize,
    bounds: Option<(f32, f32)>,
) -> Result<usize, WriteError> {
    if !values.iter().all(|it| it.is_finite()) {
        let what = "a movement holds a value that is not a number";
        return Err(WriteError::Model(what.into()));
    }
    let bytes: Vec<u8> = values.iter().flat_map(|it| it.to_le_bytes()).collect();
    let view = buffer.view(&bytes, None)?;
    let mut accessor = json!({
        "bufferView": view,
        "componentType": 5126,
        "count": count,
        "type": kind,
    });
    if let Some((min, max)) = bounds {
        accessor["min"] = json!([min]);
        accessor["max"] = json!([max]);
    }
    buffer.accessors.push(accessor);
    Ok(buffer.accessors.len() - 1)
}
