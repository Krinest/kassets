//! The numbers of a written model, in the one buffer of a GLB, and the meshes that use them.

use std::collections::HashMap;

use glam::{Vec3, Vec4};
use serde_json::{Map as Object, Value, json};

use super::WriteError;
use super::materials::Materials;
use crate::model::{Mesh, Surface};
use crate::tangents;

/// The length of a GLB is a number of 32 bits.
const MOST: u64 = u32::MAX as u64;

const VERTICES: u32 = 34962;
const INDICES: u32 = 34963;

fn model(what: impl Into<String>) -> WriteError {
    WriteError::Model(what.into())
}

/// Whether so many bytes fit in a GLB.
pub(super) fn check_size(bytes: u64) -> Result<(), WriteError> {
    if bytes > MOST {
        return Err(model("the model is over 4 GiB, which a GLB cannot hold"));
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct Buffer {
    pub bytes: Vec<u8>,
    pub views: Vec<Value>,
    pub accessors: Vec<Value>,
}

impl Buffer {
    pub fn view(&mut self, bytes: &[u8], target: Option<u32>) -> Result<usize, WriteError> {
        // Each starts where numbers of 4 bytes may.
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        check_size(self.bytes.len() as u64 + bytes.len() as u64)?;
        let mut view = json!({
            "buffer": 0,
            "byteOffset": self.bytes.len(),
            "byteLength": bytes.len(),
        });
        if let Some(target) = target {
            view["target"] = json!(target);
        }
        self.bytes.extend_from_slice(bytes);
        self.views.push(view);
        Ok(self.views.len() - 1)
    }

    fn floats<const N: usize>(
        &mut self,
        items: impl ExactSizeIterator<Item = [f32; N]>,
        kind: &str,
    ) -> Result<usize, WriteError> {
        let count = items.len();
        let mut bytes = Vec::with_capacity(count * N * 4);
        for value in items.flatten() {
            if !value.is_finite() {
                return Err(model("the model holds a value that is not a number"));
            }
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        let view = self.view(&bytes, Some(VERTICES))?;
        self.accessors.push(json!({
            "bufferView": view,
            "componentType": 5126,
            "count": count,
            "type": kind,
        }));
        Ok(self.accessors.len() - 1)
    }

    fn indices(&mut self, triangles: &[[u32; 3]], vertices: usize) -> Result<usize, WriteError> {
        let corners = triangles.iter().flatten();
        // The largest number of 16 bits is not the one of a vertex.
        let (bytes, component): (Vec<u8>, u32) = if vertices <= usize::from(u16::MAX) {
            let bytes = corners.flat_map(|&i| (i as u16).to_le_bytes());
            (bytes.collect(), 5123)
        } else {
            (corners.flat_map(|&i| i.to_le_bytes()).collect(), 5125)
        };
        let view = self.view(&bytes, Some(INDICES))?;
        self.accessors.push(json!({
            "bufferView": view,
            "componentType": component,
            "count": triangles.len() * 3,
            "type": "SCALAR",
        }));
        Ok(self.accessors.len() - 1)
    }

    /// None when the mesh has no triangle: glTF has no empty mesh.
    pub fn mesh(
        &mut self,
        mesh: &Mesh,
        materials: &Materials,
    ) -> Result<Option<Value>, WriteError> {
        let mut primitives = Vec::new();
        for surface in &mesh.surfaces {
            if !surface.triangles.is_empty() {
                primitives.push(self.primitive(surface, materials)?);
            }
        }
        if primitives.is_empty() {
            return Ok(None);
        }
        let mut written = json!({ "primitives": primitives });
        if !mesh.name.is_empty() {
            written["name"] = json!(mesh.name);
        }
        Ok(Some(written))
    }

    fn primitive(&mut self, surface: &Surface, materials: &Materials) -> Result<Value, WriteError> {
        check(surface, materials.materials.len())?;
        let needed = surface.material.map_or(0, |at| materials.uv_sets[at]);
        let normal_map = surface
            .material
            .and_then(|at| materials.normal_maps[at].as_ref());

        // Without tangents, one that bends its normals gets those the renderer draws it with. A
        // vertex whose corners do not agree is written once for each.
        let made = normal_map
            .filter(|_| surface.tangents.is_empty())
            .map(|map| tangents::of_corners(surface, map.uv_set, map.uv_transform));
        let mut order: Vec<usize> = Vec::new();
        let mut directions: Vec<Vec4> = Vec::new();
        let triangles;
        if let Some(made) = made {
            let mut known: HashMap<(u32, [u32; 4]), u32> = HashMap::new();
            let mut corner = 0;
            triangles = surface
                .triangles
                .iter()
                .map(|triangle| {
                    triangle.map(|index| {
                        let made = made.as_ref().map_or(Vec4::ZERO, |made| made[corner].into());
                        corner += 1;
                        let tangent = direction(made, surface.normals[index as usize]);
                        let key = (index, tangent.to_array().map(f32::to_bits));
                        *known.entry(key).or_insert_with(|| {
                            order.push(index as usize);
                            directions.push(tangent);
                            (order.len() - 1) as u32
                        })
                    })
                })
                .collect::<Vec<_>>();
        } else {
            order.extend(0..surface.positions.len());
            let tangents = surface.tangents.iter().zip(&surface.normals);
            directions.extend(tangents.map(|(&tangent, &normal)| direction(tangent, normal)));
            triangles = surface.triangles.clone();
        }

        let mut attributes = Object::new();
        let positions = order.iter().map(|&at| surface.positions[at].to_array());
        let position = self.floats(positions, "VEC3")?;
        let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for &at in &order {
            low = low.min(surface.positions[at]);
            high = high.max(surface.positions[at]);
        }
        self.accessors[position]["min"] = json!(low.to_array());
        self.accessors[position]["max"] = json!(high.to_array());
        attributes.insert("POSITION".into(), json!(position));

        let normals = order.iter().map(|&at| unit(surface.normals[at]).to_array());
        attributes.insert("NORMAL".into(), json!(self.floats(normals, "VEC3")?));
        if !directions.is_empty() {
            let tangents = directions.iter().map(|t| t.to_array());
            attributes.insert("TANGENT".into(), json!(self.floats(tangents, "VEC4")?));
        }
        // A set that the material asks for and the surface lacks is all 0, as it is drawn.
        for set in 0..surface.uv_sets.len().max(needed) {
            let uvs = surface.uv_sets.get(set);
            let uvs = order
                .iter()
                .map(|&at| uvs.map_or([0.0; 2], |uvs| uvs[at].to_array()));
            let accessor = self.floats(uvs, "VEC2")?;
            attributes.insert(format!("TEXCOORD_{set}"), json!(accessor));
        }

        if !surface.colours.is_empty() {
            let colours = order.iter().map(|&at| surface.colours[at].to_array());
            attributes.insert("COLOR_0".into(), json!(self.floats(colours, "VEC4")?));
        }

        let indices = self.indices(&triangles, order.len())?;
        let mut primitive = json!({ "attributes": attributes, "indices": indices });
        if let Some(material) = surface.material {
            primitive["material"] = json!(material);
        }
        Ok(primitive)
    }
}

/// The lists of a surface agree with each other.
pub(crate) fn check(surface: &Surface, materials: usize) -> Result<(), WriteError> {
    let vertices = surface.positions.len();
    let is_wrong = surface.normals.len() != vertices
        || !(surface.tangents.is_empty() || surface.tangents.len() == vertices)
        || surface.uv_sets.iter().any(|set| set.len() != vertices)
        || !(surface.colours.is_empty() || surface.colours.len() == vertices)
        || surface
            .triangles
            .iter()
            .flatten()
            .any(|&index| index as usize >= vertices)
        || surface.material.is_some_and(|at| at >= materials);
    if is_wrong {
        return Err(model("a surface of the model contradicts itself"));
    }
    if !surface.normals.iter().all(|n| n.is_finite())
        || !surface.tangents.iter().all(|t| t.is_finite())
    {
        return Err(model("the model holds a value that is not a number"));
    }
    Ok(())
}

/// Of length 1. One that is already stays bit for bit.
pub(crate) fn unit(normal: Vec3) -> Vec3 {
    if (normal.length_squared() - 1.0).abs() < 1e-5 {
        normal
    } else {
        normal.normalize_or(Vec3::Y)
    }
}

/// A tangent as glTF wants it: of length 1, its side 1 or -1. One without a direction gets any
/// across the normal.
fn direction(tangent: Vec4, normal: Vec3) -> Vec4 {
    let along = tangent.truncate();
    let along = if (along.length_squared() - 1.0).abs() < 1e-5 {
        along
    } else {
        along.normalize_or(unit(normal).any_orthonormal_vector())
    };
    along.extend(if tangent.w < 0.0 { -1.0 } else { 1.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_of_4_gib_does_not_fit() {
        assert!(check_size(MOST).is_ok());
        assert!(check_size(MOST + 1).is_err());
    }
}
