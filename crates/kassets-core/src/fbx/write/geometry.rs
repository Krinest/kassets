//! The shape of a mesh: its corners, its triangles, its normals, its places on the picture and its
//! colours.

use std::collections::{HashMap, HashSet};

use glam::{Affine2, DVec2, Vec2, Vec3, Vec4};

use super::records::{Record, record};
use super::{CENTIMETRES, WriteError, model};
use crate::glb::geometry::{check, unit};
use crate::model::Mesh;

/// An index is a number of 32 bits with its sign.
fn number(at: usize) -> Result<i32, WriteError> {
    let what = "the model has more corners than an FBX can number";
    i32::try_from(at).map_err(|_| model(what))
}

/// The materials of a mesh, None for no material, in the order they come in: a polygon says its own
/// by its place there.
pub(super) fn slots(mesh: &Mesh) -> Vec<Option<usize>> {
    let mut slots = Vec::new();
    let mut known = HashSet::new();
    for surface in mesh.surfaces.iter().filter(|s| !s.triangles.is_empty()) {
        if known.insert(surface.material) {
            slots.push(surface.material);
        }
    }
    slots
}

/// What a `Geometry` holds. The surfaces of the mesh are one after the other in it. `laid` is what the
/// corners of each material do to their coordinates, by set.
pub(super) fn records(
    mesh: &Mesh,
    materials: usize,
    slots: &[Option<usize>],
    laid: &[Vec<(usize, Affine2)>],
) -> Result<Vec<Record>, WriteError> {
    let mut places: Vec<f64> = Vec::new();
    // Corners at the same place are one point, whatever their normals: a tool that opens the file
    // would otherwise see faces that do not hold to each other.
    let mut known: HashMap<[u32; 3], i32> = HashMap::new();
    let mut polygons: Vec<i32> = Vec::new();
    let mut normals: Vec<f64> = Vec::new();
    // One without a triangle shows nothing: it is left out, as in a GLB.
    let surfaces = mesh.surfaces.iter().filter(|s| !s.triangles.is_empty());
    let sets = surfaces.clone().map(|surface| surface.uv_sets.len());
    let mut uv_sets: Vec<Vec<f64>> = vec![Vec::new(); sets.max().unwrap_or(0)];
    // One layer for the whole mesh: a surface without colours is white in it.
    let is_coloured = surfaces.clone().any(|surface| !surface.colours.is_empty());
    let mut colours: Vec<f64> = Vec::new();
    // Where a corner has its normal, its places on the picture and its colour.
    let mut vertices: Vec<i32> = Vec::new();
    let mut before = 0;
    let slots: HashMap<Option<usize>, usize> = slots.iter().copied().zip(0..).collect();
    // By polygon.
    let mut painted: Vec<i32> = Vec::new();
    for surface in surfaces {
        check(surface, materials)?;
        let slot = number(slots[&surface.material])?;
        painted.resize(painted.len() + surface.triangles.len(), slot);
        for triangle in &surface.triangles {
            for (side, &index) in triangle.iter().enumerate() {
                let index = index as usize;
                // -0 is 0.
                let place = surface.positions[index] + Vec3::ZERO;
                let next = number(known.len())?;
                let point = *known
                    .entry(place.to_array().map(f32::to_bits))
                    .or_insert_with(|| {
                        places.extend(place.to_array().map(|v| f64::from(v) * CENTIMETRES));
                        next
                    });
                // The last corner of a polygon says that it is.
                polygons.push(if side == 2 { !point } else { point });
                vertices.push(number(before + index)?);
            }
        }
        before += surface.positions.len();
        let directions = surface.normals.iter().flat_map(|&n| unit(n).to_array());
        normals.extend(directions.map(f64::from));
        let laid = surface.material.map_or(&[][..], |at| laid[at].as_slice());
        for (set, uvs) in uv_sets.iter_mut().enumerate() {
            let laid = laid.iter().find(|(of, _)| *of == set);
            let laid = laid.map(|(_, transform)| transform.as_daffine2());
            let of = |at: usize| -> DVec2 {
                let uv = surface.uv_sets.get(set).map_or(Vec2::ZERO, |s| s[at]);
                laid.map_or(uv.as_dvec2(), |it| it.transform_point2(uv.as_dvec2()))
            };
            let all = (0..surface.positions.len()).map(of);
            // V goes up in FBX, and down in the model.
            uvs.extend(all.flat_map(|uv| [uv.x, 1.0 - uv.y]));
        }
        if is_coloured {
            let of = |at: usize| surface.colours.get(at).copied().unwrap_or(Vec4::ONE);
            let all = (0..surface.positions.len()).map(of);
            colours.extend(all.flat_map(|colour| {
                let [red, green, blue, opacity] = colour.to_array().map(f64::from);
                [shown(red), shown(green), shown(blue), opacity]
            }));
        }
    }

    let mut written = vec![
        record("GeometryVersion").value(124),
        record("Vertices").value(places),
        record("PolygonVertexIndex").value(polygons),
        layer_element("LayerElementNormal", 0, "", "ByPolygonVertex").holds([
            record("Normals").value(normals),
            record("NormalsIndex").value(vertices.clone()),
        ]),
    ];
    // A layer has one set of places on the picture: the others are in layers of their own.
    let mut layers = vec![vec![in_layer("LayerElementNormal", 0)]];
    layers.resize_with(uv_sets.len().max(1), Vec::new);
    for (set, uvs) in uv_sets.into_iter().enumerate() {
        let at = number(set)?;
        layers[set].push(in_layer("LayerElementUV", at));
        let name = format!("UV{set}");
        written.push(
            layer_element("LayerElementUV", at, &name, "ByPolygonVertex").holds([
                record("UV").value(uvs),
                record("UVIndex").value(vertices.clone()),
            ]),
        );
    }
    if is_coloured {
        layers[0].push(in_layer("LayerElementColor", 0));
        written.push(
            layer_element("LayerElementColor", 0, "Col", "ByPolygonVertex").holds([
                record("Colors").value(colours),
                record("ColorIndex").value(vertices.clone()),
            ]),
        );
    }
    // Without a material at all, there is nothing to choose from.
    if slots.keys().any(Option::is_some) {
        layers[0].push(in_layer("LayerElementMaterial", 0));
        let chosen = record("Materials").value(painted);
        written.push(layer_element("LayerElementMaterial", 0, "", "ByPolygon").holds([chosen]));
    }
    for (at, used) in layers.into_iter().enumerate() {
        let version = record("Version").value(100);
        let layer = record("Layer").value(number(at)?);
        written.push(layer.holds([version]).holds(used));
    }
    Ok(written)
}

/// A light as the reader takes it: in sRGB. By `libm`: the same bytes on every machine.
fn shown(light: f64) -> f64 {
    if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * libm::pow(light, 1.0 / 2.4) - 0.055
    }
}

/// Values that each corner of each polygon, or each polygon, has its own of, found by an index.
fn layer_element(kind: &'static str, at: i32, name: &str, of: &str) -> Record {
    record(kind).value(at).holds([
        record("Version").value(101),
        record("Name").value(name),
        record("MappingInformationType").value(of),
        record("ReferenceInformationType").value("IndexToDirect"),
    ])
}

fn in_layer(kind: &str, at: i32) -> Record {
    record("LayerElement").holds([record("Type").value(kind), record("TypedIndex").value(at)])
}
