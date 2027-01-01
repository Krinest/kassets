//! The changes put on a model as it was read.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::mem;
use std::sync::Arc;

use super::layers::{Stack, Stacks};
use super::{
    Changes, Layer, LayerId, LayerLook, Layers, Length, Said, Setting, Settings, Share, Target,
    Tint, Worn,
};
use crate::Model;
use crate::model::{Dressed, Map, Material, key};

/// The material of one object: the smallest thing that is changed. By their indexes in the model,
/// so for as long as it is not read again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Piece {
    pub part: usize,
    /// None for the surfaces without a material.
    pub material: Option<usize>,
}

/// What a piece looks like now. None is what the model says.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Look {
    pub texture: Option<Worn>,
    pub pattern: Option<Length>,
    pub tint: Option<Tint>,
    pub roughness: Option<Share>,
    pub metallic: Option<Share>,
    pub hidden: bool,
    /// Those that change something, from the lowest to the highest: at most
    /// [`MOST_LAYERS`](super::MOST_LAYERS).
    pub layers: Arc<[LayerLook]>,
}

impl Look {
    pub(super) fn of(settings: Settings, layers: Arc<[LayerLook]>) -> Self {
        Self {
            texture: settings.texture.and_then(Said::value),
            pattern: settings.pattern.and_then(Said::value),
            tint: settings.tint.and_then(Said::value),
            roughness: settings.roughness.and_then(Said::value),
            metallic: settings.metallic.and_then(Said::value),
            hidden: settings.hidden,
            layers,
        }
    }
}

/// A target, once it is found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Place {
    Model,
    Material(Option<usize>),
    Object(usize),
    MaterialOf(Piece),
}

/// What a material of the model says of what can be changed.
#[derive(Clone, Copy, Default, PartialEq)]
struct Own {
    /// None when it has a picture, which no single colour is the same as.
    tint: Option<Tint>,
    /// None too when it has a picture, unless that one changes nothing.
    roughness: Option<Share>,
    metallic: Option<Share>,
}

impl Own {
    fn of(material: &Material) -> Self {
        let plain = material.base_color_map.is_none();
        let color = plain.then_some(material.base_color);
        let number = |value: f32, map: &Option<Map>| {
            let plain = map.is_none() || value == 0.0;
            plain.then_some(value).and_then(Share::new)
        };
        Self {
            tint: color.and_then(Tint::of_linear),
            roughness: number(material.roughness, &material.roughness_map),
            metallic: number(material.metallic, &material.metallic_map),
        }
    }
}

/// What the script of the model put on it: see [`Model::dressed`]. It is as the model was opened.
#[derive(Debug, Default, PartialEq)]
struct Given {
    /// None has nothing.
    pieces: HashMap<Piece, GivenLook>,
    /// The parts that are hidden with all they hold.
    hidden: HashSet<usize>,
}

#[derive(Debug, Default, PartialEq)]
struct GivenLook {
    /// None says "as opened".
    settings: Settings,
    layers: Arc<[Layer]>,
    /// These layers as they are drawn. None of them is among those that can be changed.
    stack: Stack,
}

/// The places of a model that can be changed, found by their names. It is made once for each model
/// that is read, and needs nothing of it after. The same changes give the same looks, by the same indexes,
/// in two models whose places are equal: the same parts and materials by their keys, wherever they are.
#[derive(PartialEq)]
pub struct Places {
    /// The parts by the step of their path: those at the root, then those under each part.
    steps: Vec<HashMap<String, usize>>,
    parents: Vec<Option<usize>>,
    /// The last step of the path of each part.
    names: Vec<String>,
    /// The mesh of each part.
    meshes: Vec<Option<usize>>,
    /// The materials of each mesh, each of them once, sorted.
    worn: Vec<Vec<Option<usize>>>,
    materials: HashMap<String, usize>,
    keys: Vec<String>,
    /// The zones by the part they are on and their name. None when nobody looked for them.
    zones: Option<HashMap<(usize, String), usize>>,
    /// The part under each zone, which is a part too, and the name of the zone.
    under_zones: HashMap<usize, (usize, String)>,
    /// By material, then for the surfaces that have none.
    own: Vec<Own>,
    given: Arc<Given>,
}

impl Places {
    pub fn of(model: &Model) -> Self {
        let mut steps = vec![HashMap::new(); model.parts.len() + 1];
        let names: Vec<String> = model.parts.iter().map(|it| model.part_step(it)).collect();
        let under_zones = model.zones.iter().flatten().map(|zone| {
            let name = model.parts[zone.part].name.clone();
            (zone.part, (zone.on, name))
        });
        let under_zones: HashMap<usize, (usize, String)> = under_zones.collect();
        let zones = model.zones.as_ref().map(|_| {
            let zones = under_zones.iter();
            zones.map(|(part, on)| (on.clone(), *part)).collect()
        });
        for (index, part) in model.parts.iter().enumerate() {
            if under_zones.contains_key(&index) {
                continue;
            }
            let under = part.parent.map_or(0, |parent| parent + 1);
            steps[under].insert(names[index].clone(), index);
        }
        let worn = model.meshes.iter().map(|mesh| {
            let mut worn: Vec<_> = mesh.surfaces.iter().map(|it| it.material).collect();
            worn.sort_unstable();
            worn.dedup();
            worn
        });
        let keys = (0..model.materials.len()).map(|index| model.material_key(index));
        let keys: Vec<String> = keys.collect();
        let neutral = Material::default();
        let materials = model.materials.iter().chain([&neutral]);
        let mut places = Self {
            steps,
            parents: model.parts.iter().map(|part| part.parent).collect(),
            names,
            meshes: model.parts.iter().map(|part| part.mesh).collect(),
            worn: worn.collect(),
            materials: keys.iter().cloned().zip(0..).collect(),
            keys,
            zones,
            under_zones,
            own: materials.map(Own::of).collect(),
            given: Arc::default(),
        };
        if !model.dressed.is_empty() {
            places.given = Arc::new(places.given(&model.dressed));
        }
        places
    }

    /// What the model was given with. Each one goes through the parts it is on, and through its changes.
    fn given(&self, dressed: &[Dressed]) -> Given {
        let mut given = Given::default();
        for it in dressed {
            let (alone, materials) = self.alone(it);
            let looks = alone.looks(&it.changes);
            let hidden = (0..alone.parents.len()).filter(|&part| looks.hides(part));
            given.hidden.extend(hidden.map(|part| it.part + part));
            for piece in alone.pieces() {
                let settings = looks.settings(piece);
                let layers = looks.layers(piece);
                let whole = Piece {
                    part: it.part + piece.part,
                    material: piece.material.map(|material| materials[material]),
                };
                // It was given with those that are inside it already.
                let known = given.pieces.remove(&whole).unwrap_or_default();
                let settings = settings.on(&known.settings);
                // Most pieces have those of one variant, which many share.
                let layers = match (known.layers.is_empty(), looks.layers.get(&piece)) {
                    (_, None) => known.layers,
                    (true, Some(stack)) => stack.all.clone(),
                    (false, Some(_)) => known.layers.iter().chain(layers).cloned().collect(),
                };
                if !settings.is_empty() || !layers.is_empty() {
                    let look = GivenLook {
                        settings,
                        stack: Stack::of(&layers, Arc::default()),
                        layers,
                    };
                    given.pieces.insert(whole, look);
                }
            }
        }
        given
    }

    /// The places of a part and of all it holds, as they were when it was a model of its own, with the
    /// rank that each of its materials has here.
    fn alone(&self, dressed: &Dressed) -> (Self, Vec<usize>) {
        let root = dressed.part;
        // What a part holds comes just after it.
        let after = self.parents.iter().skip(root + 1);
        let held = after.take_while(|parent| parent.is_some_and(|parent| parent >= root));
        let parts = root..root + 1 + held.count();
        let of_part = |part: usize| self.worn(part).iter().copied();
        let materials: BTreeSet<usize> = parts.clone().flat_map(of_part).flatten().collect();
        let materials: Vec<usize> = materials.into_iter().collect();
        let here = |material: usize| materials.binary_search(&material).ok();
        let under = |steps: &HashMap<String, usize>| -> HashMap<String, usize> {
            let steps = steps.iter();
            steps
                .map(|(step, part)| (step.clone(), part - root))
                .collect()
        };
        let mut names = self.names[parts.clone()].to_vec();
        names[0] = key(&dressed.name, 1);
        let first = match dressed.holder {
            // Alone, the parts that it holds are at the root.
            true => under(&self.steps[root + 1]),
            false => HashMap::from([(names[0].clone(), 0)]),
        };
        let steps = self.steps[parts.start + 1..=parts.end].iter().map(under);
        let own: HashMap<usize, &String> =
            dressed.keys.iter().map(|(at, key)| (*at, key)).collect();
        let keys = materials
            .iter()
            .map(|it| own.get(it).copied().unwrap_or(&self.keys[*it]));
        let keys: Vec<String> = keys.cloned().collect();
        let parents = self.parents[parts.clone()].iter();
        let worn = parts.clone().map(|part| {
            let worn = of_part(part).map(|material| material.and_then(here));
            worn.collect()
        });
        let alone = Self {
            steps: [first].into_iter().chain(steps).collect(),
            parents: parents
                .map(|parent| parent.and_then(|parent| parent.checked_sub(root)))
                .collect(),
            names,
            meshes: (0..parts.len()).map(Some).collect(),
            worn: worn.collect(),
            materials: keys.iter().cloned().zip(0..).collect(),
            keys,
            zones: None,
            under_zones: HashMap::new(),
            own: vec![Own::default(); materials.len() + 1],
            given: Arc::default(),
        };
        (alone, materials)
    }

    /// What a piece was given with. A zone has what is under it.
    fn given_to(&self, piece: Piece) -> Option<&GivenLook> {
        let part = self.under_zone(piece.part).unwrap_or(piece.part);
        self.given.pieces.get(&Piece { part, ..piece })
    }

    /// Every piece of the model, by part.
    pub fn pieces(&self) -> impl Iterator<Item = Piece> {
        (0..self.meshes.len()).flat_map(move |part| {
            let worn = self.worn(part).iter();
            worn.map(move |&material| Piece { part, material })
        })
    }

    pub fn has(&self, target: &Target) -> bool {
        self.find(target).is_some()
    }

    pub(super) fn is_zone(&self, part: usize) -> bool {
        self.under_zones.contains_key(&part)
    }

    /// The part a zone is on. None for a part that is no zone.
    pub(super) fn under_zone(&self, part: usize) -> Option<usize> {
        self.under_zones.get(&part).map(|(on, _)| *on)
    }

    /// Whether it is a zone of an object that is there, on a model whose zones nobody looked for:
    /// nothing says that it is gone.
    pub(super) fn waits_for_zones(&self, target: &Target) -> bool {
        let Target::Zone { object, .. } = target else {
            return false;
        };
        self.zones.is_none() && self.object(object).is_some()
    }

    /// Puts the changes on the model. It goes through them and through the parts once.
    pub fn looks(&self, changes: &Changes) -> Looks {
        let mut looks = self.looks_under_layers(changes);
        if !self.given.pieces.is_empty() {
            for piece in self.pieces() {
                let given = self.given_to(piece);
                if let Some(given) = given.filter(|it| !it.layers.is_empty()) {
                    looks.layers.insert(piece, given.stack.clone());
                }
            }
        }
        let said = self.layers(changes);
        if said.is_empty() {
            return looks;
        }
        let mut stacks = Stacks::new(self, said);
        for piece in self.pieces() {
            let all = stacks.of(piece);
            if !all.is_empty() {
                let given = self.given_to(piece).map(|it| &*it.layers);
                looks
                    .layers
                    .insert(piece, Stack::of(given.unwrap_or_default(), all));
            }
        }
        looks
    }

    /// The layers that every piece of some places has, from the lowest to the highest: those a hand
    /// can change when it holds these places. Their order is that of the first piece.
    pub fn shared_layers(&self, looks: &Looks, targets: &[Target]) -> Vec<LayerId> {
        let found: Vec<Place> = targets.iter().filter_map(|it| self.find(it)).collect();
        let cover = self.cover(&found);
        let pieces = self.pieces();
        let mut pieces = pieces.filter(|&it| self.is_in(&cover, Place::MaterialOf(it)));
        let first = pieces.next().map(|piece| looks.layers(piece));
        let first = first.unwrap_or_default();
        let mut shared: Vec<LayerId> = first.iter().map(|layer| layer.id).collect();
        for piece in pieces {
            let has = looks.layers(piece);
            shared.retain(|id| has.iter().any(|layer| layer.id == *id));
        }
        shared
    }

    /// What the places of this model say of the layers.
    pub(super) fn layers(&self, changes: &Changes) -> HashMap<Place, Layers> {
        let said = changes.layered();
        let found = said.filter_map(|(target, it)| Some((self.find(target)?, it.clone())));
        found.collect()
    }

    /// The changes without the layers, which nothing else depends on.
    pub(super) fn looks_under_layers(&self, changes: &Changes) -> Looks {
        let mut looks = Looks {
            model: Settings::default(),
            materials: vec![Settings::default(); self.own.len()],
            objects: vec![Settings::default(); self.parents.len()],
            pieces: HashMap::new(),
            layers: HashMap::new(),
            given: self.given.clone(),
            waiting: Vec::new(),
            unlooked: Vec::new(),
            under_zones: self
                .under_zones
                .iter()
                .map(|(part, (on, _))| (*part, *on))
                .collect(),
        };
        for (target, settings) in changes.iter() {
            let settings = settings.clone();
            match self.find(target) {
                Some(Place::Model) => looks.model = settings,
                Some(Place::Material(material)) => {
                    looks.materials[self.rank(material)] = settings;
                }
                Some(Place::Object(part)) => looks.objects[part] = settings,
                Some(Place::MaterialOf(piece)) => {
                    looks.pieces.insert(piece, settings);
                }
                None if self.waits_for_zones(target) => looks.unlooked.push(target.clone()),
                None => looks.waiting.push(target.clone()),
            }
        }
        // A part comes after the one that holds it, which is then done.
        for (part, parent) in self.parents.iter().enumerate() {
            // What is under a zone is more than its object: it is looked at for each piece.
            if let Some(parent) = parent.filter(|_| !self.is_zone(part)) {
                let own = mem::take(&mut looks.objects[part]);
                looks.objects[part] = own.over(&looks.objects[parent]);
            }
        }
        looks
    }

    /// The places whose changes say how long a pattern is, where nothing wears the texture of a change: it
    /// changes nothing there. Those that are not in the model are not among them.
    pub fn patterns_alone(&self, changes: &Changes) -> Vec<Target> {
        let says = |settings: &Settings| matches!(settings.pattern, Some(Said::To(_)));
        let looks = self.looks_under_layers(changes);
        let bare = self.everywhere(|piece| looks.of(piece).texture.is_none());
        let is_alone = |target: &Target| {
            let place = self.find(target);
            place.is_some_and(|place| self.is_so(&bare, place))
        };
        let alone = changes
            .iter()
            .filter(|(target, settings)| says(settings) && is_alone(target));
        alone.map(|(target, _)| target.clone()).collect()
    }

    /// The pieces that do not look the same: all that a renderer has to be told of.
    pub fn changed(&self, before: &Looks, now: &Looks) -> Vec<Piece> {
        let pieces = self.pieces();
        let changed = pieces.filter(|&piece| before.of(piece) != now.of(piece));
        changed.collect()
    }

    pub(super) fn find(&self, target: &Target) -> Option<Place> {
        Some(match target {
            Target::Model => Place::Model,
            Target::Material(key) => {
                let material = self.material(key)?;
                let is_there = || self.worn.iter().any(|worn| worn.first() == Some(&None));
                if material.is_none() && !is_there() {
                    return None;
                }
                Place::Material(material)
            }
            Target::Object(path) => Place::Object(self.object(path)?),
            Target::MaterialOf { object, material } => {
                let part = self.object(object)?;
                let material = self.material(material)?;
                self.worn(part).binary_search(&material).ok()?;
                Place::MaterialOf(Piece { part, material })
            }
            Target::Zone { object, zone } => {
                let key = (self.object(object)?, zone.clone());
                Place::Object(*self.zones.as_ref()?.get(&key)?)
            }
        })
    }

    /// The path of the highest object that is not there, of those a path goes through. None when all
    /// of them are.
    pub(super) fn first_gone<'a>(&self, path: &'a str) -> Option<&'a str> {
        let (mut at, mut end) = (0, 0);
        for step in path.split('/') {
            end += step.len();
            match self.steps[at].get(step) {
                Some(part) => at = part + 1,
                None => return Some(&path[..end]),
            }
            end += 1;
        }
        None
    }

    pub(super) fn object(&self, path: &str) -> Option<usize> {
        let mut at = None;
        for step in path.split('/') {
            let under = at.map_or(0, |part: usize| part + 1);
            at = Some(*self.steps[under].get(step)?);
        }
        at
    }

    /// None when there is none of that name, and `Some(None)` for no material.
    pub(super) fn material(&self, key: &str) -> Option<Option<usize>> {
        if key.is_empty() {
            return Some(None);
        }
        self.materials.get(key).copied().map(Some)
    }

    pub(super) fn target_of(&self, piece: Piece) -> Target {
        // A zone is changed as a whole, whatever is under it.
        if let Some((on, zone)) = self.under_zones.get(&piece.part) {
            return Target::Zone {
                object: self.path_of(*on),
                zone: zone.clone(),
            };
        }
        let material = piece.material.map(|material| self.keys[material].clone());
        Target::MaterialOf {
            object: self.path_of(piece.part),
            material: material.unwrap_or_default(),
        }
    }

    pub(super) fn path_of(&self, part: usize) -> String {
        let mut steps = Vec::new();
        let mut at = Some(part);
        while let Some(part) = at {
            steps.push(self.names[part].as_str());
            at = self.parents[part];
        }
        steps.reverse();
        steps.join("/")
    }

    /// The last step of the path of each part.
    pub(super) fn names(&self) -> &[String] {
        &self.names
    }

    pub(super) fn keys(&self) -> &[String] {
        &self.keys
    }

    pub(super) fn parents(&self) -> &[Option<usize>] {
        &self.parents
    }

    /// The materials of the pieces of a place, as places: enough of them to see it under all that
    /// is wider. There is none when the place has no piece.
    pub(super) fn materials_in(&self, place: Place) -> Vec<Place> {
        let mut found: BTreeSet<Option<usize>> = BTreeSet::new();
        match place {
            // Nothing wider depends on a material: one stands for all.
            Place::Model => found.extend(self.pieces().next().map(|it| it.material)),
            Place::Material(material) => {
                let is_worn = self.pieces().any(|it| it.material == material);
                found.extend(is_worn.then_some(material));
            }
            Place::Object(part) => {
                let mut next = vec![part];
                while let Some(part) = next.pop() {
                    found.extend(self.worn(part));
                    next.extend(self.steps[part + 1].values());
                }
            }
            Place::MaterialOf(piece) => {
                found.insert(piece.material);
            }
        }
        found.into_iter().map(Place::Material).collect()
    }

    /// The materials of a part.
    pub(super) fn worn(&self, part: usize) -> &[Option<usize>] {
        self.meshes[part].map_or(&[], |mesh| &self.worn[mesh])
    }

    fn rank(&self, material: Option<usize>) -> usize {
        material.unwrap_or(self.own.len() - 1)
    }

    /// What a piece says as it was opened.
    fn own_of(&self, piece: Piece) -> Own {
        let own = self.own[self.rank(piece.material)];
        let Some(GivenLook { settings, .. }) = self.given_to(piece) else {
            return own;
        };
        // The numbers of the material are not what is seen under a texture.
        let own = match settings.texture {
            Some(_) => Own::default(),
            None => own,
        };
        Own {
            tint: settings.tint.and_then(Said::value).or(own.tint),
            roughness: settings.roughness.and_then(Said::value).or(own.roughness),
            metallic: settings.metallic.and_then(Said::value).or(own.metallic),
        }
    }

    /// The setting, as opened when it gives a piece what the model does.
    pub(super) fn plain(&self, piece: Piece, setting: &Setting) -> Setting {
        let own = self.own_of(piece);
        let same = match setting {
            Setting::Tint(Said::To(tint)) => own.tint == Some(*tint),
            Setting::Roughness(Said::To(share)) => own.roughness == Some(*share),
            Setting::Metallic(Said::To(share)) => own.metallic == Some(*share),
            // The model names its pictures its own way, and does not say how large it lays them. What it
            // was given with does.
            Setting::Texture(Said::To(_)) | Setting::Pattern(Said::To(_)) => {
                let given = self.given_to(piece);
                given.and_then(|it| it.settings.like(setting)).as_ref() == Some(setting)
            }
            _ => true,
        };
        if same {
            setting.as_opened()
        } else {
            setting.clone()
        }
    }

    /// Whether a piece looks as the setting asks, whoever says it.
    pub(super) fn is_seen(&self, looks: &Looks, piece: Piece, setting: &Setting) -> bool {
        let is = looks.settings(piece).like(setting);
        let is = is.unwrap_or_else(|| setting.as_opened());
        self.plain(piece, &is) == self.plain(piece, setting)
    }

    /// Whether something is true of every piece of each place.
    pub(super) fn everywhere(&self, is_so: impl Fn(Piece) -> bool) -> Everywhere {
        let mut all = Everywhere {
            model: true,
            materials: vec![true; self.own.len()],
            objects: vec![true; self.parents.len()],
            not: HashSet::new(),
        };
        for piece in self.pieces().filter(|&piece| !is_so(piece)) {
            all.model = false;
            all.materials[self.rank(piece.material)] = false;
            all.objects[piece.part] = false;
            all.not.insert(piece);
        }
        for (part, parent) in self.parents.iter().enumerate().rev() {
            if let (false, Some(parent)) = (all.objects[part], *parent) {
                all.objects[parent] = false;
            }
        }
        all
    }

    pub(super) fn is_so(&self, all: &Everywhere, place: Place) -> bool {
        match place {
            Place::Model => all.model,
            Place::Material(material) => all.materials[self.rank(material)],
            Place::Object(part) => all.objects[part],
            Place::MaterialOf(piece) => !all.not.contains(&piece),
        }
    }

    /// All that is inside some places, these places included.
    pub(super) fn cover(&self, places: &[Place]) -> Cover {
        let mut cover = Cover {
            model: false,
            materials: vec![false; self.own.len()],
            objects: vec![false; self.parents.len()],
            pieces: HashSet::new(),
        };
        for &place in places {
            match place {
                Place::Model => cover.model = true,
                Place::Material(material) => cover.materials[self.rank(material)] = true,
                Place::Object(part) => cover.objects[part] = true,
                Place::MaterialOf(piece) => {
                    cover.pieces.insert(piece);
                }
            }
        }
        for (part, parent) in self.parents.iter().enumerate() {
            cover.objects[part] |= parent.is_some_and(|parent| cover.objects[parent]);
        }
        cover
    }

    /// Whether a place is inside one of those of the cover that is not itself.
    pub(super) fn is_in_a_wider(&self, cover: &Cover, place: Place) -> bool {
        let is_covered = |part: usize| cover.objects[part];
        match place {
            Place::Model => false,
            Place::Material(_) => cover.model,
            Place::Object(part) => cover.model || self.parents[part].is_some_and(is_covered),
            Place::MaterialOf(piece) => {
                let of_material = cover.materials[self.rank(piece.material)];
                cover.model || of_material || is_covered(piece.part)
            }
        }
    }

    pub(super) fn is_in(&self, cover: &Cover, place: Place) -> bool {
        cover.model
            || match place {
                Place::Model => false,
                Place::Material(material) => cover.materials[self.rank(material)],
                Place::Object(part) => cover.objects[part],
                Place::MaterialOf(piece) => {
                    cover.materials[self.rank(piece.material)]
                        || cover.objects[piece.part]
                        || cover.pieces.contains(&piece)
                }
            }
    }
}

pub(super) struct Everywhere {
    model: bool,
    materials: Vec<bool>,
    objects: Vec<bool>,
    /// The pieces it is not true of.
    not: HashSet<Piece>,
}

pub(super) struct Cover {
    model: bool,
    materials: Vec<bool>,
    objects: Vec<bool>,
    pieces: HashSet<Piece>,
}

/// What a model looks like under its changes. The question of a renderer is answered at once: no
/// name is read and the model is not gone through.
#[derive(Clone, Debug)]
pub struct Looks {
    model: Settings,
    materials: Vec<Settings>,
    /// What each object says, or the nearest one that holds it.
    objects: Vec<Settings>,
    pieces: HashMap<Piece, Settings>,
    /// None has none.
    layers: HashMap<Piece, Stack>,
    given: Arc<Given>,
    waiting: Vec<Target>,
    /// The zones of the objects that are there, on a model whose zones nobody looked for.
    unlooked: Vec<Target>,
    /// The part under each zone.
    under_zones: HashMap<usize, usize>,
}

impl Looks {
    /// About how many bytes it takes, without what it shares.
    pub fn bytes(&self) -> usize {
        let settings = self.materials.capacity() + self.objects.capacity();
        settings * size_of::<Settings>()
            + self.pieces.capacity() * size_of::<(Piece, Settings)>()
            + self.layers.capacity() * size_of::<(Piece, Stack)>()
    }

    /// Whether nothing is said of this piece: neither of its settings nor by a layer, even one that
    /// does not show. The one answer for all that says what was changed.
    pub fn is_as_opened(&self, piece: Piece) -> bool {
        let said = Look::of(self.settings(piece), Arc::default());
        self.layers(piece).is_empty() && said == Look::default()
    }

    /// Whether the script of the model placed variants on it that change what is seen: it is then not all as
    /// its materials say, even as opened.
    pub fn is_dressed(&self) -> bool {
        !self.given.pieces.is_empty()
    }

    /// The layers that the model was opened with, from the lowest to the highest. They are under
    /// [those](Self::layers) that can be changed.
    pub fn given_layers(&self, piece: Piece) -> &[Layer] {
        self.given_to(piece).map_or(&[], |it| &it.layers)
    }

    fn given_to(&self, piece: Piece) -> Option<&GivenLook> {
        let part = self.under_zones.get(&piece.part);
        let part = part.copied().unwrap_or(piece.part);
        self.given.pieces.get(&Piece { part, ..piece })
    }

    pub fn of(&self, piece: Piece) -> Look {
        let layers = self.layers.get(&piece).map(|stack| stack.drawn.clone());
        let mut settings = self.settings(piece);
        if let Some(given) = self.given_to(piece) {
            settings = settings.on(&given.settings);
        }
        Look::of(settings, layers.unwrap_or_default())
    }

    /// Whether an object is hidden with all it holds, by itself or by one that holds it. It may show
    /// nothing even so, when each of its materials is hidden.
    pub fn hides(&self, part: usize) -> bool {
        let is_hidden = |part: &usize| {
            let said = self.objects.get(*part).is_some_and(|said| said.hidden);
            said || self.given.hidden.contains(part)
        };
        is_hidden(&part) || self.under_zones.get(&part).is_some_and(is_hidden)
    }

    /// The same, where only the pieces that `is_seen` are drawn: a way of looking, which no change
    /// says. What a change hides stays hidden.
    pub fn only(
        &self,
        pieces: impl IntoIterator<Item = Piece>,
        is_seen: impl Fn(Piece) -> bool,
    ) -> Self {
        let mut looks = self.clone();
        for piece in pieces.into_iter().filter(|piece| !is_seen(*piece)) {
            looks.pieces.entry(piece).or_default().hidden = true;
        }
        looks
    }

    /// The same, where these pieces have a colour of their own: a way of looking too, which no change says.
    pub fn tinted(&self, pieces: impl IntoIterator<Item = (Piece, Tint)>) -> Self {
        let mut looks = self.clone();
        for (piece, tint) in pieces {
            looks.pieces.entry(piece).or_default().tint = Some(Said::To(tint));
        }
        looks
    }

    /// The same, with nothing said but what hides, nor by a variant that the script placed: what a
    /// model in one picture wears is painted, and none of its materials changes.
    pub fn hiding_only(&self) -> Self {
        let hiding = |said: &Settings| Settings {
            hidden: said.hidden,
            ..Settings::default()
        };
        let pieces = self.given.pieces.iter().map(|(piece, given)| {
            let given = GivenLook {
                settings: hiding(&given.settings),
                ..GivenLook::default()
            };
            (*piece, given)
        });
        let given = Given {
            pieces: pieces.collect(),
            hidden: self.given.hidden.clone(),
        };
        Self {
            model: hiding(&self.model),
            materials: self.materials.iter().map(hiding).collect(),
            objects: self.objects.iter().map(hiding).collect(),
            pieces: self
                .pieces
                .iter()
                .map(|(at, said)| (*at, hiding(said)))
                .collect(),
            layers: HashMap::new(),
            given: Arc::new(given),
            waiting: self.waiting.clone(),
            unlooked: self.unlooked.clone(),
            under_zones: self.under_zones.clone(),
        }
    }

    /// What a material looks like wherever nothing more precise is said, a variant that a script placed
    /// included. It has no layers here.
    pub(crate) fn of_material(&self, material: Option<usize>) -> Look {
        // No model has so many parts.
        let part = usize::MAX;
        Look::of(self.settings(Piece { part, material }), Arc::default())
    }

    /// All the layers of a piece, from the lowest to the highest, with those that change nothing.
    pub fn layers(&self, piece: Piece) -> &[Layer] {
        self.layers.get(&piece).map_or(&[], |stack| &stack.all)
    }

    /// The pieces where more than [`MOST_LAYERS`](super::MOST_LAYERS) change something, and how
    /// many of the lowest are not drawn. It is to be said.
    pub fn too_many_layers(&self) -> Vec<(Piece, usize)> {
        let all = self.layers.iter().map(|(piece, it)| (*piece, it.too_many));
        let mut over: Vec<(Piece, usize)> = all.filter(|(_, too_many)| *too_many > 0).collect();
        over.sort_unstable();
        over
    }

    /// The changes whose place the model does not have. They are kept, and are to be said.
    pub fn waiting(&self) -> &[Target] {
        &self.waiting
    }

    /// The zones that are neither there nor gone: the model was not given them.
    pub(crate) fn unlooked(&self) -> &[Target] {
        &self.unlooked
    }

    /// What is said of a piece in the end. A piece the model does not have is as opened.
    fn settings(&self, piece: Piece) -> Settings {
        if let Some(&part) = self.under_zones.get(&piece.part) {
            let own = self.objects.get(piece.part).cloned();
            return own
                .unwrap_or_default()
                .over(&self.settings(Piece { part, ..piece }));
        }
        let last = self.materials.len().saturating_sub(1);
        let wider = [
            self.objects.get(piece.part),
            self.materials.get(piece.material.unwrap_or(last)),
            Some(&self.model),
        ];
        let own = self.pieces.get(&piece).cloned().unwrap_or_default();
        wider.into_iter().flatten().fold(own, Settings::over)
    }
}
