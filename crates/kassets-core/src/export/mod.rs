//! A model as it is seen under its changes, ready to be written in a file: the textures it wears,
//! its tints, its numbers, without what is hidden. It is made from any model, that of a script as
//! that of a file, and reads the pictures without ever writing one.
//!
//! What is drawn is in `material.wgsl` and `wardrobe.rs` of the renderer, and is said in
//! `docs/changes.md`. An image test holds the two together.

mod laying;
pub mod one;
pub mod painting;
mod pictures;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

use glam::{Affine2, Mat4, Vec2, Vec3, Vec4};

use self::laying::Laying;
use crate::changes::{Look, Looks, Piece, Share, Target, TextureFile, Tint, Worn};
use crate::coordinates::{Coordinates, Laid};
use crate::folder::read_at_most;
use crate::glb::WriteError;
use crate::made_of::MadeOf;
use crate::model::{
    Channel, Map, Material, Mesh, Part, Ranks, Surface, Texture, TextureSource, Transparency, Wrap,
};
use crate::report::quoted;
use crate::solids::{Budget, grouped};
use crate::{Folder, Limits, Model, Role, has_extension, zones};

/// The pictures of a texture that are drawn.
const DRAWN: [Role; 5] = [
    Role::Colour,
    Role::Normal,
    Role::Roughness,
    Role::Metallic,
    Role::Occlusion,
];

/// The sets of texture coordinates the renderer reads. In place of a further one it reads the first.
const UV_SETS: usize = 2;

/// A model as it is seen.
#[derive(Debug)]
pub struct Seen {
    /// Without what is hidden, nor what nothing wears.
    pub model: Model,
    /// The part that each one of the model became. None for one that is not there any more.
    pub became: Vec<Option<usize>>,
    /// Where each of its materials comes from, in their order, as [`as_seen`] gives them.
    pub origins: Vec<Origin>,
    /// What it does not hold as it is seen, one sentence each. What
    /// [`glb::write`](crate::glb::write) cannot hold comes after.
    pub lost: Vec<String>,
}

/// What a material was before the changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origin {
    /// The one of the model it was made from. None for the surfaces without a material.
    pub of: Option<usize>,
    /// Whether it is what that one looks like wherever nothing more precise is said.
    pub is_usual: bool,
    /// The first part of the model that wears it.
    pub part: usize,
}

impl Seen {
    /// Says, once, that the labels are not written, when a part that is there has one. `made_of` is that
    /// of the model before its changes.
    pub fn say_labels(&mut self, made_of: &MadeOf) {
        let mut labels = made_of.labels.iter().zip(&self.became);
        if labels.any(|(label, became)| label.is_some() && became.is_some()) {
            let what = "the labels are not written: the parts go by their names";
            self.lost.push(what.to_owned());
        }
    }
}

/// Puts the changes on a model. The looks are those of this very model, and the paths of their
/// textures go from `folder`. The same model and the same changes give the same result.
///
/// `limits` holds for each file, and for the memory of all that is made. A picture that needs more is
/// said, and so is one that cannot be read. A shape that does is an error: nothing is given. So are more
/// triangles written again, for the parts that do not look as the others of their mesh, than a script
/// may make: a few numbers can ask for them on each of ten thousand parts.
pub fn as_seen(
    model: &Model,
    looks: &Looks,
    folder: &Folder,
    limits: &Limits,
) -> Result<Seen, WriteError> {
    let whole = model;
    let cut = cut(whole);
    let model = cut.as_ref().unwrap_or(whole);
    let mut making = Making::new((whole, model), looks, folder, limits);
    making.say_zones();
    let meshes: Vec<Option<usize>> = (0..model.parts.len())
        .map(|part| making.mesh(part))
        .collect::<Result<_, _>>()?;
    let (parts, became) = parts(model, looks, &meshes);
    making.say_layers();
    let (materials, ranks, origins) = making.named();
    let mut seen = Model {
        parts,
        meshes: making.meshes,
        materials,
        textures: Vec::new(),
        animated: model.animated,
        // They are parts as the others now.
        zones: None,
        // It is what they wear now.
        dressed: Vec::new(),
    };
    for surface in seen.meshes.iter_mut().flat_map(|mesh| &mut mesh.surfaces) {
        surface.material = surface.material.map(|at| ranks[at]);
    }
    let mut textures: Vec<Option<Cow<Texture>>> = making.textures.into_iter().map(Some).collect();
    // Those that are still used, in the order of the materials.
    let mut kept = HashMap::new();
    for map in seen.materials.iter_mut().flat_map(maps_mut).flatten() {
        map.texture = *kept.entry(map.texture).or_insert_with(|| {
            let texture = textures[map.texture].take().expect("it is taken once");
            seen.textures.push(texture.into_owned());
            seen.textures.len() - 1
        });
    }
    Ok(Seen {
        model: seen,
        became,
        origins,
        lost: making.lost,
    })
}

/// The model with each triangle in one part: that of a zone, or that of the object it is on. None
/// when it has no zone. What is lost of their soft edges is said by [`Making::say_zones`].
fn cut(model: &Model) -> Option<Model> {
    let zones = model.zones.as_ref().filter(|zones| !zones.is_empty())?;
    let mut cut = model.clone();
    let under: BTreeSet<usize> = zones.iter().map(|zone| zone.on).collect();
    for on in under {
        let Some(mesh) = model.parts[on].mesh else {
            continue;
        };
        // Another part may have the same one, and no zone.
        let mut own = model.meshes[mesh].clone();
        for (index, surface) in model.meshes[mesh].surfaces.iter().enumerate() {
            let owners = zones::owners(model, on, index);
            let of = |owner: Option<usize>| {
                let triangles = (0_u32..).zip(&owners);
                let triangles = triangles.filter(move |(_, own)| **own == owner);
                surface.picked(triangles.map(|(triangle, _)| triangle))
            };
            if owners.iter().any(Option::is_some) {
                own.surfaces[index] = of(None);
            }
            for (rank, zone) in zones.iter().enumerate().filter(|(_, zone)| zone.on == on) {
                let covers = zone.covers.iter().enumerate();
                for (at, _) in covers.filter(|(_, cover)| cover.surface == index) {
                    if let Some(mesh) = model.parts[zone.part].mesh {
                        cut.meshes[mesh].surfaces[at] = of(Some(rank));
                    }
                }
            }
        }
        cut.parts[on].mesh = Some(cut.meshes.len());
        cut.meshes.push(own);
    }
    Some(cut)
}

pub(crate) fn maps_mut(material: &mut Material) -> [&mut Option<Map>; 7] {
    [
        &mut material.base_color_map,
        &mut material.opacity_map,
        &mut material.metallic_map,
        &mut material.roughness_map,
        &mut material.normal_map,
        &mut material.occlusion_map,
        &mut material.emissive_map,
    ]
}

/// The tree, without what shows nothing any more. A part that showed nothing before and held nothing
/// is a point to put something at: it goes away only with what holds it. With it, what each part
/// became.
fn parts(
    model: &Model,
    looks: &Looks,
    meshes: &[Option<usize>],
) -> (Vec<Part>, Vec<Option<usize>>) {
    let mut is_there: Vec<bool> = meshes.iter().map(Option::is_some).collect();
    let zones: HashSet<usize> = model.zones.iter().flatten().map(|zone| zone.part).collect();
    let mut holds = vec![false; model.parts.len()];
    for (index, part) in model.parts.iter().enumerate().rev() {
        let shown = part
            .mesh
            .map_or(0, |mesh| model.meshes[mesh].triangle_count());
        // A zone that others cover all of is no point.
        let is_point = shown == 0 && !holds[index] && !zones.contains(&index);
        is_there[index] |= is_point && !looks.hides(index);
        if let Some(parent) = part.parent {
            holds[parent] = true;
            is_there[parent] |= is_there[index];
        }
    }
    let mut ranks = Ranks::default();
    let mut places: Vec<Option<usize>> = vec![None; model.parts.len()];
    let (mut parts, mut kept): (Vec<Part>, Vec<usize>) = (Vec::new(), Vec::new());
    for (index, part) in model.parts.iter().enumerate() {
        if !is_there[index] {
            continue;
        }
        let parent = part.parent.and_then(|parent| places[parent]);
        places[index] = Some(parts.len());
        kept.push(index);
        parts.push(Part {
            rank: ranks.next(parent, &part.name),
            parent,
            mesh: meshes[index],
            ..part.clone()
        });
    }
    (parts, places)
}

/// Where the pictures of a material are read on a surface.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    uv_set: usize,
    uv_transform: Affine2,
    wrap: [Wrap; 2],
}

impl Place {
    /// The coordinates of the first set, as they are.
    const FIRST: Self = Self {
        uv_set: 0,
        uv_transform: Affine2::IDENTITY,
        wrap: [Wrap::Repeat; 2],
    };

    fn of(map: &Map) -> Self {
        Self {
            uv_set: map.uv_set,
            uv_transform: map.uv_transform,
            wrap: map.wrap,
        }
    }

    fn map(self, texture: usize, channel: Channel) -> Map {
        Map {
            texture,
            channel,
            uv_set: self.uv_set,
            uv_transform: self.uv_transform,
            wrap: self.wrap,
        }
    }
}

/// All that a material of the model becomes another one by.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Dress {
    /// None for the surfaces without a material.
    of: Option<usize>,
    /// Whether it is under the colours of corners in place of a material.
    is_bare: bool,
    texture: Option<Worn>,
    /// Whether the coordinates of the texture are its own, and not those of the model.
    is_laid: bool,
    tint: Option<Tint>,
    roughness: Option<Share>,
    metallic: Option<Share>,
}

/// A material of the exported model, before it has its name and its place.
struct Made {
    material: Material,
    /// The first part that wears it.
    part: usize,
    /// Whether it is what the material looks like where nothing more precise is said.
    is_usual: bool,
}

/// The names that materials have already.
struct Names {
    taken: HashSet<String>,
    /// The last number that was given to each.
    numbers: HashMap<String, usize>,
}

impl Names {
    /// The name, with a number when it is taken.
    fn free(&mut self, name: String) -> String {
        if self.taken.insert(name.clone()) {
            return name;
        }
        let number = self.numbers.entry(name.clone()).or_insert(1);
        loop {
            *number += 1;
            let numbered = format!("{name} {number}");
            if self.taken.insert(numbered.clone()) {
                return numbered;
            }
        }
    }
}

/// What a surface becomes on one part.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Outfit {
    /// Its rank among those of its mesh.
    surface: usize,
    material: Option<usize>,
    /// The set of coordinates of its texture, when it wears one, and how that one lies.
    laid: Option<(usize, Laying)>,
    /// Whether another colour takes the place of the one of its material, and of those of its corners.
    is_recoloured: bool,
}

/// The pictures of a texture that is worn, each with its channel.
type Cloths = Vec<(Role, usize, Channel)>;

struct Making<'a> {
    /// Before its zones took their triangles.
    whole: &'a Model,
    model: &'a Model,
    looks: &'a Looks,
    folder: &'a Folder,
    limits: &'a Limits,
    /// The memory that what is made may still take.
    left: u64,
    /// The triangles that are written again.
    again: u64,
    lost: Vec<String>,
    meshes: Vec<Mesh>,
    /// By the mesh of the model and what its surfaces become.
    known_meshes: HashMap<(usize, Vec<Outfit>), usize>,
    /// Those of the model that were used once.
    used: HashSet<usize>,
    materials: Vec<Made>,
    /// The last number is the set of coordinates of the texture that is worn.
    dressed: HashMap<Dress, (usize, usize)>,
    /// Those of each material of the model.
    by_origin: HashMap<Option<usize>, Vec<usize>>,
    /// Some are not used in the end.
    textures: Vec<Cow<'a, Texture>>,
    /// By texture of the model.
    copied: HashMap<usize, usize>,
    /// None for a file that cannot be worn.
    files: HashMap<TextureFile, Option<usize>>,
    /// None for a picture that a tint is flat over.
    tinted: HashMap<(usize, Tint), Option<usize>>,
    /// Of one channel of a texture.
    means: HashMap<(usize, usize), Option<(f32, bool)>>,
    /// The textures of the model whose alpha says the opacity of some material.
    with_opacity: HashSet<usize>,
}

impl<'a> Making<'a> {
    fn new(
        (whole, model): (&'a Model, &'a Model),
        looks: &'a Looks,
        folder: &'a Folder,
        limits: &'a Limits,
    ) -> Self {
        let holed = model.materials.iter().filter_map(holes);
        let holed = holed.filter(|map| map.channel == Channel::Alpha);
        Self {
            whole,
            model,
            looks,
            folder,
            limits,
            left: limits.memory,
            again: 0,
            lost: Vec::new(),
            meshes: Vec::new(),
            known_meshes: HashMap::new(),
            used: HashSet::new(),
            materials: Vec::new(),
            dressed: HashMap::new(),
            by_origin: HashMap::new(),
            textures: Vec::new(),
            copied: HashMap::new(),
            files: HashMap::new(),
            tinted: HashMap::new(),
            means: HashMap::new(),
            with_opacity: holed.map(|map| map.texture).collect(),
        }
    }

    fn say(&mut self, what: String) {
        if !self.lost.contains(&what) {
            self.lost.push(what);
        }
    }

    // ------------------------------------------------------------ the shapes

    /// What a part shows. None when it shows nothing.
    fn mesh(&mut self, part: usize) -> Result<Option<usize>, WriteError> {
        let model = self.model;
        let Some(origin) = model.parts[part].mesh else {
            return Ok(None);
        };
        let mut outfits = Vec::new();
        for (index, surface) in model.meshes[origin].surfaces.iter().enumerate() {
            let material = surface.material;
            let look = self.looks.of(Piece { part, material });
            if look.hidden || surface.triangles.is_empty() {
                continue;
            }
            outfits.push(self.outfit(part, index, surface, &look));
        }
        if outfits.is_empty() {
            return Ok(None);
        }
        let key = (origin, outfits);
        if let Some(&known) = self.known_meshes.get(&key) {
            return Ok(Some(known));
        }
        let outfits = &key.1;
        let mut surfaces = Vec::with_capacity(outfits.len());
        let mut has_seams = false;
        // What the model holds was counted when it was read.
        let is_a_copy = !self.used.insert(origin);
        for outfit in outfits {
            let surface = &model.meshes[origin].surfaces[outfit.surface];
            if is_a_copy {
                self.take(surface)?;
            }
            let mut made = match outfit.laid {
                None => surface.clone(),
                Some((slot, laying)) => {
                    let own = own_place(model, material_of(model, surface.material));
                    let own = (own.uv_set, own.uv_transform);
                    let (mut made, seams) = laying.put(surface, own, slot);
                    has_seams |= seams;
                    // They were those of the bumps that left.
                    made.tangents = Vec::new();
                    made
                }
            };
            if outfit.is_recoloured {
                whiten(&mut made.colours);
            }
            made.material = outfit.material;
            surfaces.push(made);
        }
        if has_seams {
            self.say(
                "where a surface faces two axes of its part almost as much, a texture that is laid \
                 along them has an edge: it is seen as a soft seam"
                    .to_owned(),
            );
        }
        self.meshes.push(Mesh {
            name: model.meshes[origin].name.clone(),
            surfaces,
        });
        self.known_meshes.insert(key, self.meshes.len() - 1);
        Ok(Some(self.meshes.len() - 1))
    }

    /// Counts the triangles of a surface, and its memory at its largest: each triangle with its own
    /// corners, and one more set of coordinates.
    fn take(&mut self, surface: &Surface) -> Result<(), WriteError> {
        self.again += surface.triangles.len() as u64;
        let most = Budget::default().triangles;
        if self.again > most {
            let (again, most) = (grouped(self.again), grouped(most));
            let what = format!(
                "the parts that are changed would make {again} triangles again: {most} at most"
            );
            return Err(WriteError::Model(what));
        }
        let sets = surface.uv_sets.len() + UV_SETS;
        let mut vertex = size_of::<Vec3>() * 2 + size_of::<[f32; 4]>() + size_of::<Vec2>() * sets;
        if !surface.colours.is_empty() {
            vertex += size_of::<Vec4>();
        }
        let corners = surface.triangles.len() * 3;
        let vertices = corners.max(surface.positions.len());
        let bytes = vertices as u64 * vertex as u64 + corners as u64 * 4;
        self.left = self.left.checked_sub(bytes).ok_or_else(|| {
            let what = "the model with its changes needs more memory than allowed";
            WriteError::Model(what.to_owned())
        })?;
        Ok(())
    }

    fn outfit(&mut self, part: usize, index: usize, surface: &Surface, look: &Look) -> Outfit {
        let of = surface.material;
        let is_bare = of.is_none() && !surface.colours.is_empty();
        let own: &Material = if is_bare {
            &UNDER_COLOURS
        } else {
            material_of(self.model, of)
        };
        let cloths = look.texture.as_ref();
        let cloths = cloths.and_then(|worn| self.cloths(worn, own.transmission > 0.0));
        let has_colour = |cloths: &Cloths| cloths.iter().any(|(role, ..)| *role == Role::Colour);
        let is_recoloured = !surface.colours.is_empty()
            && (look.tint.is_some() || cloths.as_ref().is_some_and(has_colour));
        let world = &self.model.parts[part].world;
        let laid = cloths
            .is_some()
            .then(|| self.laid(self.measured(part, index), look, own, world));
        let dress = Dress {
            of,
            is_bare,
            texture: look.texture.clone().filter(|_| cloths.is_some()),
            is_laid: laid.is_some_and(|laying| laying != Laying::AsTheyAre),
            tint: look.tint,
            roughness: look.roughness,
            metallic: look.metallic,
        };
        let is_plain = dress.texture.is_none()
            && (look.tint, look.roughness, look.metallic) == (None, None, None);
        if of.is_none() && is_plain {
            return Outfit {
                surface: index,
                material: None,
                laid: None,
                is_recoloured,
            };
        }
        let (material, slot) = match self.dressed.get(&dress) {
            Some(&known) => known,
            None => {
                let (material, slot) = self.material(own, &dress, cloths.unwrap_or_default());
                let at = self.kept(of, material, part);
                self.dressed.insert(dress, (at, slot));
                (at, slot)
            }
        };
        let usual = self.looks.of_material(of);
        let is_usual = (&look.texture, look.tint, look.roughness, look.metallic)
            == (&usual.texture, usual.tint, usual.roughness, usual.metallic);
        self.materials[material].is_usual |= is_usual;
        Outfit {
            surface: index,
            material: Some(material),
            laid: laid.map(|laying| (slot, laying)),
            is_recoloured,
        }
    }

    /// The surface whose coordinates say how a texture is laid: all of the one a zone is on, as when it
    /// is drawn, so that a pattern goes on from one side of the edge to the other.
    fn measured(&self, part: usize, index: usize) -> &'a Surface {
        let whole = self.whole;
        let mut zones = whole.zones.iter().flatten();
        let zone = zones.find(|zone| zone.part == part);
        let (part, index) =
            zone.map_or((part, index), |zone| (zone.on, zone.covers[index].surface));
        let mesh = whole.parts[part].mesh.expect("it has this surface");
        &whole.meshes[mesh].surfaces[index]
    }

    /// How a texture that is worn lies on a surface.
    fn laid(&mut self, surface: &Surface, look: &Look, own: &Material, world: &Mat4) -> Laying {
        let place = own_place(self.model, own);
        let uvs = surface.uv_sets.get(place.uv_set);
        let corner = |index: u32| {
            let at = index as usize;
            let uv = uvs.map_or(Vec2::ZERO, |uvs| uvs[at]);
            let uv = place.uv_transform.transform_point2(uv);
            (world.transform_point3(surface.positions[at]), uv)
        };
        let triangles = &surface.triangles;
        let coordinates = Coordinates::of(triangles.len(), |at| triangles[at].map(corner));
        let laying = match coordinates.laid(look.pattern) {
            Laid::With(scale) => Laying::times(scale),
            Laid::Along(pattern) => Laying::along(world, pattern),
        };
        let worn = look.texture.as_ref();
        let has_colour = worn.is_some_and(|worn| worn.map(Role::Colour).is_some());
        let Some(holes) = holes(own).filter(|map| has_colour && self.is_there(map)) else {
            return laying;
        };
        // A file holds the opacity in the picture of the colour: the two lie the same way.
        if laying != Laying::AsTheyAre
            || Place::of(holes)
                != (Place {
                    wrap: [Wrap::Repeat; 2],
                    ..place
                })
        {
            self.say(format!(
                "the texture on the material {} is laid as its holes are: a file holds the two in one \
                 picture",
                quoted(&own.name)
            ));
        }
        Laying::AsTheyAre
    }

    // ------------------------------------------------------------ the materials

    /// The rank of a material among those that are made. Equal ones are one.
    fn kept(&mut self, of: Option<usize>, material: Material, part: usize) -> usize {
        let known = self.by_origin.entry(of).or_default();
        let same = known
            .iter()
            .find(|&&at| self.materials[at].material == material);
        if let Some(&at) = same {
            return at;
        }
        known.push(self.materials.len());
        self.materials.push(Made {
            material,
            part,
            is_usual: false,
        });
        self.materials.len() - 1
    }

    /// A material under its changes, and the set of coordinates of the texture it wears.
    fn material(&mut self, own: &Material, dress: &Dress, cloths: Cloths) -> (Material, usize) {
        let mut made = own.clone();
        let called = format!("the material {}", quoted(&own.name));
        let is_glass = own.transmission > 0.0;
        let is_worn = !cloths.is_empty();
        if is_worn {
            // Made for the pictures that are gone.
            made.normal_map = None;
            made.occlusion_map = None;
        }
        for (role, ..) in &cloths {
            match role {
                Role::Colour => {
                    made.base_color = Vec3::ONE;
                    made.base_color_map = None;
                }
                Role::Roughness => (made.roughness, made.roughness_map) = (1.0, None),
                Role::Metallic => (made.metallic, made.metallic_map) = (1.0, None),
                Role::Normal => made.normal_scale = 1.0,
                _ => made.occlusion_strength = 1.0,
            }
        }
        if let Some(roughness) = dress.roughness {
            (made.roughness, made.roughness_map) = (roughness.get(), None);
        }
        match dress.metallic {
            // Its light would stop at the metal in a file, and goes through it here.
            Some(metallic) if is_glass => {
                if metallic.get() != own.metallic || own.metallic_map.is_some() {
                    self.say(format!(
                        "the metal of {called}, a glass, is the one of the model"
                    ));
                }
            }
            Some(metallic) => (made.metallic, made.metallic_map) = (metallic.get(), None),
            None => {}
        }
        for map in maps_mut(&mut made).into_iter().flatten() {
            map.texture = self.copy(map.texture);
        }

        // Where the texture is read, beside what the pictures that stay need.
        let own_place = own_place(self.model, own);
        let has_colour = cloths.iter().any(|(role, ..)| *role == Role::Colour);
        let holes = holes(&made).filter(|map| has_colour && !self.is_missing(map.texture));
        let place = if let Some(holes) = holes {
            Place::of(holes)
        } else if dress.is_laid {
            let uv_set = free_set(&made, own_place.uv_set);
            if uv_set >= UV_SETS {
                self.say(format!(
                    "the texture of {called} is laid with a third set of coordinates, which few \
                     tools read"
                ));
            }
            Place {
                uv_set,
                ..Place::FIRST
            }
        } else {
            Place {
                wrap: [Wrap::Repeat; 2],
                ..own_place
            }
        };
        let (mut has_rough, mut has_metal) = (false, false);
        for (role, texture, channel) in cloths {
            let map = Some(place.map(texture, channel));
            match role {
                Role::Colour => made.base_color_map = map,
                Role::Normal => made.normal_map = map,
                Role::Roughness if dress.roughness.is_none() => {
                    made.roughness_map = map;
                    has_rough = true;
                }
                Role::Metallic if dress.metallic.is_none() => {
                    made.metallic_map = map;
                    has_metal = true;
                }
                Role::Roughness | Role::Metallic => {}
                _ => made.occlusion_map = map,
            }
        }
        // A file holds roughness and metal in one picture: the one of the model gives way.
        if let (Some(rough), Some(metal)) = (&made.roughness_map, &made.metallic_map)
            && has_rough != has_metal
            && Place::of(rough) != Place::of(metal)
        {
            if has_rough {
                let map = made.metallic_map.take().expect("it is there");
                made.metallic = self.number(made.metallic, &map, "metal", &called);
            } else {
                let map = made.roughness_map.take().expect("it is there");
                made.roughness = self.number(made.roughness, &map, "roughness", &called);
            }
        }
        if let Some(tint) = dress.tint {
            self.tint(&mut made, tint);
        }
        (made, place.uv_set)
    }

    /// The one number that stands for a picture and what it is multiplied by.
    fn number(&mut self, value: f32, map: &Map, what: &str, called: &str) -> f32 {
        if value == 0.0 || self.is_missing(map.texture) {
            return value;
        }
        let channel = match map.channel {
            Channel::Rgb | Channel::Red => 0,
            Channel::Green => 1,
            Channel::Blue => 2,
            Channel::Alpha => 3,
        };
        let key = (map.texture, channel);
        let known = match self.means.get(&key) {
            Some(known) => *known,
            None => {
                let mean = self
                    .bytes(map.texture)
                    .and_then(|(bytes, is_tga)| pictures::mean(&bytes, is_tga, channel, self.left));
                let mean = mean.map_err(|why| self.say_unread(map.texture, &why)).ok();
                self.means.insert(key, mean);
                mean
            }
        };
        let Some((mean, is_flat)) = known else {
            return value;
        };
        if !is_flat {
            self.say(format!(
                "the {what} of {called} is one number, the mean of its picture: a file cannot lay it \
                 apart from the texture that is worn"
            ));
        }
        (value * mean).clamp(0.0, 1.0)
    }

    /// A tint takes the place of the colour, and keeps the pattern of its picture.
    fn tint(&mut self, made: &mut Material, tint: Tint) {
        let over = made.base_color_map.take();
        made.base_color = tint.linear();
        let Some(over) = over else { return };
        let key = (over.texture, tint);
        let texture = match self.tinted.get(&key) {
            Some(known) => *known,
            None => {
                let texture = self.make_tinted(over.texture, tint);
                self.tinted.insert(key, texture);
                texture
            }
        };
        let Some(texture) = texture else { return };
        made.base_color = Vec3::ONE;
        // The holes are in the new picture too.
        if let Some(holes) = &mut made.opacity_map
            && (holes.texture, holes.channel) == (over.texture, Channel::Alpha)
        {
            holes.texture = texture;
        }
        made.base_color_map = Some(Map {
            texture,
            channel: Channel::Rgb,
            ..over
        });
    }

    fn make_tinted(&mut self, texture: usize, tint: Tint) -> Option<usize> {
        let opacity = self.with_opacity.iter();
        let opacity = opacity.filter_map(|of| self.copied.get(of));
        let opacity = opacity.copied().any(|at| at == texture);
        let made = self.bytes(texture).and_then(|(bytes, is_tga)| {
            // The file itself is in memory too.
            let left = self.left.saturating_sub(bytes.len() as u64);
            pictures::tinted(&bytes, is_tga, tint, opacity, left)
        });
        match made {
            Ok(made) => {
                let bytes = made?;
                self.left = self.left.saturating_sub(bytes.len() as u64);
                let tint = tint.to_string();
                let name = format!("{} {}", self.textures[texture].name, &tint[1..]);
                self.textures.push(Cow::Owned(Texture {
                    name: name.trim_start().to_owned(),
                    source: TextureSource::Embedded(bytes.into()),
                    found: None,
                }));
                Some(self.textures.len() - 1)
            }
            Err(why) => {
                self.say_unread(texture, &why);
                None
            }
        }
    }

    /// The materials with their names and their ranks, in the order of the model, where each of those
    /// that were made is, and where each comes from.
    fn named(&self) -> (Vec<Material>, Vec<usize>, Vec<Origin>) {
        let origins: BTreeSet<usize> = self.by_origin.keys().copied().flatten().collect();
        let origins = origins.into_iter().map(Some).chain([None]);
        let known = self.model.materials.iter();
        let mut names = Names {
            taken: known.map(|material| material.name.clone()).collect(),
            numbers: HashMap::new(),
        };
        let mut ranks = Ranks::default();
        let mut materials = Vec::with_capacity(self.materials.len());
        let mut came = Vec::with_capacity(self.materials.len());
        let mut places = vec![0; self.materials.len()];
        for of in origins {
            let made = self.by_origin.get(&of).map_or(&[][..], Vec::as_slice);
            // The one that keeps the name: a name that is chosen in an engine stays right.
            let usual = match (of, made) {
                (None, _) => None,
                (_, [one]) => Some(*one),
                _ => made.iter().copied().find(|&at| self.materials[at].is_usual),
            };
            for &at in made {
                let mut material = self.materials[at].material.clone();
                if usual != Some(at) {
                    material.name = names.free(self.name_of(&self.materials[at]));
                }
                material.rank = ranks.next(None, &material.name);
                places[at] = materials.len();
                materials.push(material);
                came.push(Origin {
                    of,
                    is_usual: self.materials[at].is_usual,
                    part: self.materials[at].part,
                });
            }
        }
        (materials, places, came)
    }

    /// The name of a material that stands out: its own, and the part it is on. Neither changes with a
    /// colour, so the file has the same names when it is written again.
    fn name_of(&self, made: &Made) -> String {
        let mut part = Some(made.part);
        let mut names = std::iter::from_fn(|| {
            let of = &self.model.parts[part?];
            part = of.parent;
            Some(of.name.as_str())
        });
        let part = names.find(|name| !name.is_empty()).unwrap_or("part");
        match made.material.name.as_str() {
            "" => part.to_owned(),
            own => format!("{own} - {part}"),
        }
    }

    // ------------------------------------------------------------ the pictures

    /// The place of a texture of the model among those of the exported one.
    fn copy(&mut self, texture: usize) -> usize {
        *self.copied.entry(texture).or_insert_with(|| {
            self.textures
                .push(Cow::Borrowed(&self.model.textures[texture]));
            self.textures.len() - 1
        })
    }

    fn is_missing(&self, texture: usize) -> bool {
        matches!(self.textures[texture].source, TextureSource::Missing(_))
    }

    /// Whether there is a picture for a map of the model.
    fn is_there(&self, map: &Map) -> bool {
        is_there(self.model, map)
    }

    /// The file of a picture, and whether it says it is a TGA.
    fn bytes(&self, texture: usize) -> Result<(Cow<'_, [u8]>, bool), String> {
        let texture = &self.textures[texture];
        match &texture.source {
            TextureSource::Embedded(bytes) => Ok((
                bytes.as_slice().into(),
                has_extension(Path::new(&texture.name), "tga"),
            )),
            TextureSource::File(path) => {
                let bytes = read_at_most(path, self.limits.file);
                let bytes = bytes.map_err(|error| error.to_string())?;
                Ok((bytes.into(), has_extension(path, "tga")))
            }
            TextureSource::Missing(_) => Err("it is missing".to_owned()),
        }
    }

    fn say_unread(&mut self, texture: usize, why: &str) {
        let name = quoted(&self.textures[texture].name);
        self.say(format!("the picture {name} is left out: {why}"));
    }

    /// The pictures of a texture that are drawn. None when there is none, or when one of them cannot
    /// be read, which is said: the part is then as it was opened.
    fn cloths(&mut self, worn: &Worn, is_glass: bool) -> Option<Cloths> {
        let mut cloths = Vec::new();
        let mut is_whole = true;
        for role in DRAWN {
            // A glass keeps its own metal.
            if is_glass && role == Role::Metallic {
                continue;
            }
            let Some((file, channel)) = worn.map(role) else {
                continue;
            };
            match self.file(file) {
                Some(texture) => cloths.push((role, texture, channel)),
                None => is_whole = false,
            }
        }
        (is_whole && !cloths.is_empty()).then_some(cloths)
    }

    /// A picture of the project, read to its end: a file that holds one that is cut is worth nothing.
    fn file(&mut self, file: &TextureFile) -> Option<usize> {
        if let Some(known) = self.files.get(file) {
            return *known;
        }
        let is_tga = has_extension(Path::new(file.path()), "tga");
        let read = || -> Result<Texture, String> {
            let path = file
                .locate(self.folder)
                .map_err(|error| error.to_string())?;
            let bytes = read_at_most(&path, self.limits.file).map_err(|error| error.to_string())?;
            let left = self.left.saturating_sub(bytes.len() as u64);
            pictures::decoded(&bytes, is_tga, None, left)?;
            let name = Path::new(file.path()).file_stem().unwrap_or_default();
            Ok(Texture {
                name: name.to_string_lossy().into_owned(),
                source: TextureSource::File(path),
                found: None,
            })
        };
        let known = match read() {
            Ok(texture) => {
                self.textures.push(Cow::Owned(texture));
                Some(self.textures.len() - 1)
            }
            Err(why) => {
                let name = quoted(file.path());
                self.say(format!("the texture of {name} is not worn: {why}"));
                None
            }
        };
        self.files.insert(file.clone(), known);
        known
    }

    // ------------------------------------------------------------ the layers

    /// Says the zones that are not written as they are drawn.
    fn say_zones(&mut self) {
        let looks = self.looks;
        for target in looks.unlooked() {
            if let Target::Zone { object, zone } = target {
                let (object, zone) = (quoted(object), quoted(zone));
                self.say(format!("the zone {zone} of {object} is not written"));
            }
        }
        let zones = self.whole.zones.iter().flatten();
        let soft = zones.filter(|zone| {
            let mut weights = zone.covers.iter().flat_map(|cover| &cover.weights);
            weights.any(|corners| *corners != [1.0; 3])
        });
        let names: Vec<String> = soft
            .map(|zone| quoted(&self.whole.parts[zone.part].name))
            .collect();
        for zone in names {
            self.say(format!(
                "the soft edge of the zone {zone} is not written: each triangle is all in it, or not"
            ));
        }
    }

    /// Says the layers that are seen, which a file does not hold.
    fn say_layers(&mut self) {
        let mut parts: BTreeMap<_, (&str, BTreeSet<usize>)> = BTreeMap::new();
        let looks = self.looks;
        for (part, mesh) in self.model.parts.iter().enumerate() {
            let Some(mesh) = mesh.mesh else { continue };
            for surface in &self.model.meshes[mesh].surfaces {
                let material = surface.material;
                let piece = Piece { part, material };
                let given = looks.given_layers(piece).iter().map(|layer| (true, layer));
                let layers = given.chain(looks.layers(piece).iter().map(|layer| (false, layer)));
                let mut layers = layers
                    .filter(|(_, layer)| layer.look().is_some())
                    .peekable();
                if layers.peek().is_none() || looks.of(piece).hidden {
                    continue;
                }
                for (is_given, layer) in layers {
                    // Each variant numbers its own.
                    let of = parts.entry((is_given, layer.id, is_given.then_some(&*layer.name)));
                    of.or_insert((&*layer.name, BTreeSet::new())).1.insert(part);
                }
            }
        }
        for (name, parts) in parts.into_values() {
            let layer = match name {
                "" => "a layer without a name".to_owned(),
                name => format!("the layer {}", quoted(name)),
            };
            let count = parts.len();
            let on = if count == 1 { "part has" } else { "parts have" };
            self.lost.push(format!(
                "{layer} is not written: {} {on} it",
                grouped(count as u64)
            ));
        }
    }
}

/// Leaves only the opacity of the colours of corners, and nothing when they have none.
fn whiten(colours: &mut Vec<Vec4>) {
    for colour in colours.iter_mut() {
        *colour = Vec3::ONE.extend(colour.w);
    }
    if colours.iter().all(|colour| colour.w == 1.0) {
        *colours = Vec::new();
    }
}

/// See [`Material::under_colours`].
static UNDER_COLOURS: LazyLock<Material> = LazyLock::new(Material::under_colours);

/// The material of a surface, which is the neutral one when it has none.
pub(crate) fn material_of(model: &Model, material: Option<usize>) -> &Material {
    static NEUTRAL: LazyLock<Material> = LazyLock::new(Material::default);
    material.map_or(&NEUTRAL, |at| &model.materials[at])
}

/// The picture of the opacity, when it is looked at.
fn holes(material: &Material) -> Option<&Map> {
    let is_opaque = material.transparency == Transparency::Opaque;
    material.opacity_map.as_ref().filter(|_| !is_opaque)
}

fn is_there(model: &Model, map: &Map) -> bool {
    !matches!(
        model.textures[map.texture].source,
        TextureSource::Missing(_)
    )
}

/// Where a texture is read when nothing says how long its pattern is: as the first picture of the
/// material it takes the place of. The same as in `prepared.rs`.
fn own_place(model: &Model, material: &Material) -> Place {
    // A colour that is missing is seen, as squares.
    let colour = material.base_color_map.as_ref();
    let others = [
        &material.normal_map,
        &material.roughness_map,
        &material.metallic_map,
        &material.occlusion_map,
    ];
    let mut others = others.into_iter().flatten();
    let map = colour.or_else(|| others.find(|map| is_there(model, map)));
    let mut place = map.map_or(Place::FIRST, Place::of);
    if place.uv_set >= UV_SETS {
        place.uv_set = 0;
    }
    place
}

/// The set of coordinates that a texture may have for itself: its own, or the first that no picture
/// of the material reads.
fn free_set(material: &Material, own: usize) -> usize {
    let read: Vec<usize> = [
        &material.base_color_map,
        &material.metallic_map,
        &material.roughness_map,
        &material.emissive_map,
    ]
    .into_iter()
    .flatten()
    .chain(holes(material))
    .map(|map| map.uv_set)
    .collect();
    let mut sets = [own].into_iter().chain(0..);
    let free = sets.find(|set| !read.contains(set));
    free.expect("there is always a further one")
}
