//! A model of a script in its one picture and one material: see `docs/one-picture.md`. Its meshes
//! are written as their distances ask, with three sets of coordinates: the picture, the distances and
//! the metres.

use std::cmp::Ordering;
use std::collections::HashMap;

use glam::{Affine2, DVec2, Vec2, Vec3, Vec4};
use sha2::{Digest, Sha256};

use super::Seen;
use crate::distances::Setting;
use crate::layout::{Layout, Picture};
use crate::model::{
    Channel, Map, Material, Mesh, Model, Part, Surface, Texture, TextureSource, Transparency, Wrap,
};

/// The sets of coordinates of a mesh in one picture, in this order.
pub const SETS: usize = 3;

/// The model of one run of a script with its meshes laid in its picture: one for each list of
/// distances that its parts have. Its materials are still its own, for its changes to find them:
/// [`dress`] gives it the one material, once they are put on it.
///
/// The islands shown in `picture` are those of this run, and `setting` its distances.
pub fn in_picture(model: &Model, picture: &Picture, layout: &Layout, setting: &Setting) -> Model {
    let size = DVec2::new(f64::from(layout.width), f64::from(layout.height));
    // Each vertex is in one island: its triangles are those that share their corners.
    let mut spots: Vec<Vec<Vec<Option<Vec2>>>> = model
        .meshes
        .iter()
        .map(|mesh| {
            let surfaces = mesh.surfaces.iter();
            surfaces.map(|it| vec![None; it.positions.len()]).collect()
        })
        .collect();
    let shown = picture.shown.clone();
    let places = layout.places.get(shown.clone()).unwrap_or_default();
    for (island, place) in picture.islands[shown].iter().zip(places) {
        let surface = &model.meshes[island.mesh].surfaces[island.surface];
        if surface.uv_sets.is_empty() {
            continue;
        }
        let spots = &mut spots[island.mesh][island.surface];
        for &triangle in &island.triangles {
            for corner in surface.triangles[triangle as usize] {
                let spot = place.of(island.spot(surface, corner));
                spots[corner as usize] = Some((spot / size).as_vec2());
            }
        }
    }
    // A material that is kept apart reads its own pictures, where the script laid them.
    for (mesh, spots) in model.meshes.iter().zip(&mut spots) {
        for (surface, spots) in mesh.surfaces.iter().zip(spots) {
            if model.is_apart(surface.material)
                && let Some(own) = surface.uv_sets.first()
            {
                *spots = own.iter().copied().map(Some).collect();
            }
        }
    }
    let meshes = setting.meshes.iter().map(|written| {
        let mesh = &model.meshes[written.mesh];
        let surfaces = mesh.surfaces.iter().zip(&written.corners);
        let surfaces = surfaces.zip(&spots[written.mesh]);
        Mesh {
            name: mesh.name.clone(),
            surfaces: surfaces
                .map(|((surface, corners), spots)| {
                    laid(surface, model.metres(surface), corners, spots)
                })
                .collect(),
        }
    });
    let parts = model.parts.iter().zip(&setting.parts);
    let parts = parts.map(|(part, mesh)| Part {
        mesh: *mesh,
        ..part.clone()
    });
    Model {
        parts: parts.collect(),
        meshes: meshes.collect(),
        materials: model.materials.clone(),
        textures: model.textures.clone(),
        animated: model.animated,
        zones: None,
        dressed: model.dressed.clone(),
    }
}

/// A surface with its three sets. A vertex is written once for each place that its triangles give it
/// in the distances, the one set where they may disagree.
fn laid(
    surface: &Surface,
    metres: &[Vec2],
    corners: &[Option<[Vec2; 3]>],
    spots: &[Option<Vec2>],
) -> Surface {
    let vertices = surface.positions.len().min(surface.normals.len());
    let mut made = Surface {
        material: surface.material,
        ..Surface::default()
    };
    let mut sets: [Vec<Vec2>; SETS] = Default::default();
    let mut known: HashMap<(u32, [u32; 2]), u32> = HashMap::new();
    let triangles = surface.triangles.iter().zip(corners);
    for (triangle, corners) in triangles {
        // What a file holds that contradicts itself is refused when it is written.
        if triangle.iter().any(|&at| at as usize >= vertices) {
            continue;
        }
        let mut written = [0; 3];
        for (rank, &corner) in triangle.iter().enumerate() {
            let far = corners.map_or(Vec2::ZERO, |corners| corners[rank]);
            let key = (corner, far.to_array().map(f32::to_bits));
            written[rank] = *known.entry(key).or_insert_with(|| {
                let at = corner as usize;
                made.positions.push(surface.positions[at]);
                made.normals.push(surface.normals[at]);
                if let Some(tangent) = surface.tangents.get(at) {
                    made.tangents.push(*tangent);
                }
                if let Some(colour) = surface.colours.get(at) {
                    made.colours.push(*colour);
                }
                sets[0].push(spots.get(at).copied().flatten().unwrap_or(Vec2::ZERO));
                sets[1].push(far);
                sets[2].push(metres.get(at).copied().unwrap_or(Vec2::ZERO));
                (made.positions.len() - 1) as u32
            });
        }
        made.triangles.push(written);
    }
    // A list that only some vertices had is left out, as the file would refuse it.
    if made.tangents.len() != made.positions.len() {
        made.tangents = Vec::new();
    }
    if made.colours.len() != made.positions.len() {
        made.colours = Vec::new();
    }
    made.uv_sets = sets.into();
    made
}

/// The pictures of one material, as PNG files: the colour, the normals, then occlusion, roughness and
/// metal, and the distances, which no material of glTF reads. With them, how the materials painted in
/// them are drawn: each way is a material of its own, which reads the same pictures.
#[derive(Clone, Debug, PartialEq)]
pub struct Pictures {
    pub colour: Vec<u8>,
    pub normals: Vec<u8>,
    pub orm: Vec<u8>,
    pub distances: Vec<u8>,
    pub drawn: Vec<Drawn>,
}

/// How a material is drawn in one picture. A material seen through or cut out keeps a material of its
/// own: in the one material, the whole model would be sorted and drawn as glass, or each of its pixels
/// tested.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drawn {
    Opaque,
    SeenThrough,
    /// By this threshold of the opacity.
    CutOut(f32),
}

impl Drawn {
    pub fn of(material: &Material) -> Self {
        match material.transparency {
            Transparency::Opaque => Self::Opaque,
            Transparency::Blend => Self::SeenThrough,
            Transparency::Cutout(threshold) => Self::CutOut(threshold),
        }
    }

    /// The order their materials are written in, which never changes: the opaque one, the one seen
    /// through, then those cut out from the lowest threshold.
    pub fn order(&self, other: &Self) -> Ordering {
        let rank = |drawn: &Self| match drawn {
            Self::Opaque => (0, 0.0),
            Self::SeenThrough => (1, 0.0),
            Self::CutOut(threshold) => (2, *threshold),
        };
        let ((one, at), (other, other_at)) = (rank(self), rank(other));
        one.cmp(&other).then(at.total_cmp(&other_at))
    }

    /// The material that draws so, from the one material of the model, `chair`: `chair - seen
    /// through`, `chair - cut out 0.5`. The opacity is in the alpha of the picture of its colour.
    fn material(self, one: &Material) -> Material {
        let through = || {
            let colour = one.base_color_map.clone()?;
            Some(Map {
                channel: Channel::Alpha,
                ..colour
            })
        };
        let (what, transparency) = match self {
            Self::Opaque => return one.clone(),
            Self::SeenThrough => ("seen through".to_owned(), Transparency::Blend),
            Self::CutOut(threshold) => (
                format!("cut out {threshold}"),
                Transparency::Cutout(threshold),
            ),
        };
        Material {
            name: format!("{} - {what}", one.name),
            opacity_map: through(),
            transparency,
            ..one.clone()
        }
    }
}

/// The name of the picture of the distances, beside the file, by its content: every export of the
/// script `name` that shares the picture names it the same, `chair-1a2b3c4d5e6f_distances.png`.
pub fn distances_file(name: &str, bytes: &[u8]) -> String {
    let kept = |c: char| match c.is_ascii_alphanumeric() || c == '-' {
        true => c,
        false => '_',
    };
    let name: String = name.chars().take(48).map(kept).collect();
    let number = Sha256::digest(bytes);
    let number: String = number.iter().take(6).map(|b| format!("{b:02x}")).collect();
    format!("{name}-{number}_distances.png")
}

/// Gives the model as it is seen its one material, named `name`, which reads the pictures: they are
/// moved into it, those of the distances left out. A material seen through or cut out is one of its
/// own beside it, with the same pictures, and every file of the picture has the same materials. One
/// that is kept apart comes after them as the script says it, with its pictures and a rank of its own. The
/// surfaces of each mesh become one for each material: it is drawn at once, or in as few draws as
/// they are.
pub fn dress(seen: &mut Seen, name: &str, pictures: Pictures) {
    let map = |texture, channel| {
        Some(Map {
            texture,
            channel,
            uv_set: 0,
            uv_transform: Affine2::IDENTITY,
            // A picture of islands: nothing comes from its other side.
            wrap: [Wrap::Clamp; 2],
        })
    };
    let one = Material {
        name: name.to_owned(),
        rank: 1,
        base_color: Vec3::ONE,
        base_color_map: map(0, Channel::Rgb),
        normal_map: map(1, Channel::Rgb),
        occlusion_map: map(2, Channel::Red),
        roughness: 1.0,
        roughness_map: map(2, Channel::Green),
        metallic: 1.0,
        metallic_map: map(2, Channel::Blue),
        ..Material::default()
    };
    let texture = |what: &str, bytes: Vec<u8>| Texture {
        name: format!("{name} {what}"),
        source: TextureSource::Embedded(bytes.into()),
        found: None,
    };
    let mut drawn = pictures.drawn;
    if drawn.is_empty() {
        drawn.push(Drawn::Opaque);
    }
    let own = &seen.model;
    let mut apart: Vec<usize> = (0..own.materials.len()).collect();
    apart.retain(|&at| own.materials[at].is_apart);
    apart.sort_by_key(|&at| (&own.materials[at].name, own.materials[at].rank));
    // What each material of the model becomes: the first when it is not painted.
    let becomes = |at: Option<usize>| {
        if let Some(rank) = apart.iter().position(|it| Some(*it) == at) {
            return drawn.len() + rank;
        }
        let material = super::material_of(&seen.model, at);
        drawn
            .iter()
            .position(|it| *it == Drawn::of(material))
            .unwrap_or(0)
    };
    let meshes = seen.model.meshes.iter().map(|mesh| {
        let surfaces = mesh.surfaces.iter();
        surfaces.map(|it| becomes(it.material)).collect::<Vec<_>>()
    });
    let becoming: Vec<Vec<usize>> = meshes.collect();
    let mut materials: Vec<Material> = drawn.iter().map(|it| it.material(&one)).collect();
    let mut textures = vec![
        texture("colour", pictures.colour),
        texture("normals", pictures.normals),
        texture("occlusion roughness metal", pictures.orm),
    ];
    let mut known: HashMap<usize, usize> = HashMap::new();
    for &at in &apart {
        let mut material = own.materials[at].clone();
        // The model may have its name.
        let of_name = materials.iter().filter(|it| it.name == material.name);
        material.rank = of_name.count() + 1;
        for map in super::maps_mut(&mut material).into_iter().flatten() {
            map.texture = *known.entry(map.texture).or_insert_with(|| {
                textures.push(own.textures[map.texture].clone());
                textures.len() - 1
            });
        }
        materials.push(material);
    }
    let count = materials.len();
    let model = &mut seen.model;
    (model.materials, model.textures) = (materials, textures);
    for (mesh, becoming) in model.meshes.iter_mut().zip(becoming) {
        let mut surfaces: Vec<Vec<Surface>> = vec![Vec::new(); count];
        let taken = std::mem::take(&mut mesh.surfaces);
        for (surface, material) in taken.into_iter().zip(becoming) {
            surfaces[material].push(surface);
        }
        let surfaces = surfaces.into_iter().enumerate();
        let joined = surfaces.filter_map(|(material, surfaces)| joined(surfaces, material));
        mesh.surfaces = joined.collect();
    }
}

/// The picture of the occlusion, roughness and metal of the material that [`dress`] gives, which a
/// file keeps whole: the same bytes as the GLB holds, its alpha with them. None for another material.
pub(crate) fn kept_whole(material: &Material) -> Option<&Map> {
    let map = material.occlusion_map.as_ref()?;
    let is_read = |other: &Option<Map>, channel| {
        other.as_ref().is_some_and(|other| {
            *other
                == Map {
                    channel,
                    ..map.clone()
                }
        })
    };
    let is_it = map.channel == Channel::Red
        && map.wrap == [Wrap::Clamp; 2]
        && is_read(&material.roughness_map, Channel::Green)
        && is_read(&material.metallic_map, Channel::Blue)
        && (material.roughness, material.metallic) == (1.0, 1.0)
        && material.occlusion_strength == 1.0;
    is_it.then_some(map)
}

/// The surfaces of a mesh in one, of the material `material`. None when it has none.
fn joined(surfaces: Vec<Surface>, material: usize) -> Option<Surface> {
    let has_colours = surfaces.iter().any(|it| !it.colours.is_empty());
    let has_tangents = surfaces.iter().all(|it| !it.tangents.is_empty());
    let mut surfaces = surfaces.into_iter();
    let mut one = surfaces.next()?;
    let fill = |surface: &mut Surface| {
        if has_colours && surface.colours.is_empty() {
            surface.colours = vec![Vec4::ONE; surface.positions.len()];
        }
        if !has_tangents {
            surface.tangents = Vec::new();
        }
    };
    fill(&mut one);
    one.material = Some(material);
    for mut surface in surfaces {
        fill(&mut surface);
        let first = one.positions.len() as u32;
        one.positions.extend(surface.positions);
        one.normals.extend(surface.normals);
        one.tangents.extend(surface.tangents);
        one.colours.extend(surface.colours);
        for (to, from) in one.uv_sets.iter_mut().zip(surface.uv_sets) {
            to.extend(from);
        }
        let triangles = surface.triangles.into_iter();
        one.triangles
            .extend(triangles.map(|triangle| triangle.map(|at| at + first)));
    }
    Some(one)
}
