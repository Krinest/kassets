//! What is put over a part: a texture, a colour or both, with a strength and a mask.
//!
//! A layer is on a place, and covers all that is inside it. Those of all the places that hold a
//! piece add up, the widest under. The same layer can be on several places: a more precise one
//! then says it otherwise for what is inside it, or leaves it out.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use super::looks::{Place, Places};
use super::{Look, Piece, Setting, Settings, Share};

/// How many layers of one piece are drawn at most. When more of them change something the highest
/// are drawn, and [`Looks::too_many_layers`](super::Looks::too_many_layers) says so.
pub const MOST_LAYERS: usize = 5;

/// How many layers a place gives, and a piece holds, hidden ones included: far more than a hand
/// puts. What is over it is kept with the changes and is not looked at.
pub(super) const MOST_HELD: usize = 64;

/// What tells a layer from the others, whatever its name. It stays the same in the text. One that
/// was removed is not used again while the trial lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LayerId(u64);

impl LayerId {
    /// None for zero, and for what a text cannot hold.
    pub fn new(number: u64) -> Option<Self> {
        (number > 0 && i64::try_from(number).is_ok()).then_some(Self(number))
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

/// Where a layer is on the shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mask {
    Everywhere,
    Edges,
    Hollows,
    FromAbove,
    Patches,
    /// One that a text gives and that this Kassets does not know. The layer changes nothing: put
    /// everywhere, it would be wrong.
    NotKnown,
}

impl Mask {
    /// Those that can be chosen.
    pub const ALL: [Self; 5] = [
        Self::Everywhere,
        Self::Edges,
        Self::Hollows,
        Self::FromAbove,
        Self::Patches,
    ];
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub id: LayerId,
    /// Given by the user. Two layers may have the same.
    pub name: Arc<str>,
    pub strength: Share,
    pub mask: Mask,
    /// Those of a material. What is not said is left to what is under the layer, and so is what is
    /// said to be as opened. `hidden` hides the layer only.
    pub settings: Settings,
}

impl Layer {
    /// As it is when it is added: seen at once when it is given a colour, and half through.
    pub(super) fn new(id: LayerId, name: &str) -> Self {
        Self {
            id,
            name: name.into(),
            strength: Share(500),
            mask: Mask::Everywhere,
            settings: Settings::default(),
        }
    }

    /// None when it changes nothing. How large the pattern is says nothing without a texture.
    pub(crate) fn look(&self) -> Option<LayerLook> {
        let look = Look::of(self.settings.clone(), Arc::default());
        let says = look.texture.is_some()
            || look.tint.is_some()
            || look.roughness.is_some()
            || look.metallic.is_some();
        let is_seen = says && !look.hidden && self.strength > Share(0);
        (is_seen && self.mask != Mask::NotKnown).then_some(LayerLook {
            strength: self.strength,
            mask: self.mask,
            look,
        })
    }
}

/// A layer as it is drawn: without its name, which changes nothing of the picture.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LayerLook {
    pub strength: Share,
    pub mask: Mask,
    /// None is what is under the layer. It has no layers of its own.
    pub look: Look,
}

/// One change of a layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayerChange {
    /// As opened, the setting is left to what is under the layer.
    Setting(Setting),
    Strength(Share),
    Mask(Mask),
    Hidden(bool),
}

impl LayerChange {
    pub(super) fn put_on(&self, layer: &mut Layer) {
        match self {
            Self::Setting(setting) => {
                let settings = std::mem::take(&mut layer.settings);
                layer.settings = if *setting == setting.as_opened() {
                    settings.without(setting)
                } else {
                    settings.with(setting.clone())
                };
            }
            Self::Strength(strength) => layer.strength = *strength,
            Self::Mask(mask) => layer.mask = *mask,
            Self::Hidden(hidden) => layer.settings.hidden = *hidden,
        }
    }
}

/// What one place says of the layers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layers {
    /// From the lowest to the highest. One that a wider place has too takes the place of that one,
    /// all of it.
    pub list: Vec<Layer>,
    /// Those of wider places that are not here.
    pub without: BTreeSet<LayerId>,
}

impl Layers {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty() && self.without.is_empty()
    }

    pub(super) fn has(&self, id: LayerId) -> bool {
        self.list.iter().any(|layer| layer.id == id)
    }

    pub(super) fn is_full(&self) -> bool {
        self.list.len() >= MOST_HELD
    }

    /// Those that are over what a place can give.
    pub(super) fn left_out(&self) -> &[Layer] {
        self.list.get(MOST_HELD..).unwrap_or_default()
    }

    /// The layers of the wider places, with those of this one. What is new goes over all, and what
    /// a wider place has stays where it was, unless the order of this list puts it higher.
    fn over(&self, wider: &[Layer]) -> Vec<Layer> {
        let kept = wider.iter().filter(|it| !self.without.contains(&it.id));
        let mut stack: Vec<Layer> = kept.cloned().collect();
        // Just over the last one of the list that was put.
        let mut next = 0;
        for layer in self.list.iter().take(MOST_HELD) {
            match stack.iter().position(|it| it.id == layer.id) {
                Some(at) if at >= next => {
                    stack[at] = layer.clone();
                    next = at + 1;
                }
                Some(at) => {
                    stack.remove(at);
                    stack.insert(next - 1, layer.clone());
                }
                None if stack.len() < MOST_HELD => {
                    stack.push(layer.clone());
                    next = stack.len();
                }
                None => {}
            }
        }
        stack
    }

    /// What a place has to say for its layers to be these ones, over those of the wider places: as
    /// little as is easily found, so that a change of a wider place still comes through.
    pub(super) fn between(wider: &[Layer], wanted: &[Layer]) -> Self {
        let is_wanted = |id| wanted.iter().any(|it| it.id == id);
        let ids = wider.iter().map(|it| it.id);
        let without: BTreeSet<LayerId> = ids.filter(|&id| !is_wanted(id)).collect();
        let saying_from = |first: usize| {
            let list = wanted.iter().enumerate();
            let list = list.filter(|(rank, it)| *rank >= first || !wider.contains(it));
            Self {
                list: list.map(|(_, it)| it.clone()).collect(),
                without: without.clone(),
            }
        };
        let least = saying_from(wanted.len());
        let given = least.over(wider);
        if given == wanted {
            return least;
        }
        let mut both = given.iter().zip(wanted);
        let first = both.position(|(is, wanted)| is != wanted).unwrap_or(0);
        let some = saying_from(first);
        if some.over(wider) == wanted {
            return some;
        }
        // The whole list always gives itself.
        saying_from(0)
    }

    /// The same for several cases at once, of what is wider and of what is wanted. None when
    /// nothing was found that is right in all of them.
    pub(super) fn for_all(cases: &[(Arc<[Layer]>, Vec<Layer>)]) -> Option<Self> {
        let alone = cases
            .iter()
            .map(|(wider, wanted)| Self::between(wider, wanted));
        let all = alone.reduce(|mut most, other| {
            if other.list.len() > most.list.len() {
                most.list = other.list;
            }
            most.without.extend(other.without);
            most
        })?;
        let is_right = |(wider, wanted): &(Arc<[Layer]>, Vec<Layer>)| all.over(wider) == *wanted;
        cases.iter().all(is_right).then_some(all)
    }
}

/// The layers of one piece, all places together.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Stack {
    /// From the lowest to the highest.
    pub all: Arc<[Layer]>,
    pub drawn: Arc<[LayerLook]>,
    /// How many change something and are not drawn.
    pub too_many: usize,
}

impl Stack {
    /// `under` are those that the script of the model put there: they are drawn, and are not among
    /// those that can be changed.
    pub fn of(under: &[Layer], all: Arc<[Layer]>) -> Self {
        let mut drawn: Vec<LayerLook> = under.iter().chain(&*all).filter_map(Layer::look).collect();
        let too_many = drawn.len().saturating_sub(MOST_LAYERS);
        drawn.drain(..too_many);
        Self {
            all,
            drawn: drawn.into(),
            too_many,
        }
    }
}

/// The nearest part that says something, and the material as a place.
type Around = (Option<usize>, Option<Place>);

/// The layers that the places of a model say, and what they give once they are added up. Each
/// stack is made once, for all the pieces that have the same.
pub(super) struct Stacks<'a> {
    places: &'a Places,
    said: HashMap<Place, Layers>,
    /// For each part, itself or the nearest one that holds it, among those that say something.
    nearest: Vec<Option<usize>>,
    known: HashMap<Around, Arc<[Layer]>>,
}

impl<'a> Stacks<'a> {
    pub fn new(places: &'a Places, said: HashMap<Place, Layers>) -> Self {
        let mut nearest: Vec<Option<usize>> = Vec::with_capacity(places.parents().len());
        // A part comes after the one that holds it.
        for (part, parent) in places.parents().iter().enumerate() {
            let around = parent.and_then(|parent| nearest[parent]);
            // A zone is over the material of its object, which nothing else goes through.
            let says = said.contains_key(&Place::Object(part)) || places.is_zone(part);
            nearest.push(if says { Some(part) } else { around });
        }
        Self {
            places,
            said,
            nearest,
            known: HashMap::new(),
        }
    }

    pub fn said(&self, place: Place) -> Option<&Layers> {
        self.said.get(&place)
    }

    /// Changes what a place says. It is one that [`Self::new`] was given, and nothing inside it was
    /// asked for yet.
    pub fn say(&mut self, place: Place, layers: Layers) {
        self.said.insert(place, layers);
    }

    /// The layers a place finds under its own, on one of its materials: that one as a place, or
    /// None for an object that has nothing to draw.
    pub fn under(&mut self, place: Place, material: Option<Place>) -> Arc<[Layer]> {
        let around = match place {
            Place::Model => return Arc::default(),
            Place::Material(_) => return self.add(Place::Model, Arc::default()),
            Place::Object(part) => {
                if let (Some(on), Some(Place::Material(material))) =
                    (self.places.under_zone(part), material)
                {
                    return self.of(Piece { part: on, material });
                }
                let parent = self.places.parents()[part];
                parent.and_then(|parent| self.nearest[parent])
            }
            Place::MaterialOf(piece) => self.nearest[piece.part],
        };
        self.on(around, material)
    }

    /// The same with those of the place.
    pub fn through(&mut self, place: Place, material: Option<Place>) -> Arc<[Layer]> {
        let under = self.under(place, material);
        self.add(place, under)
    }

    pub fn of(&mut self, piece: Piece) -> Arc<[Layer]> {
        let material = Place::Material(piece.material);
        self.through(Place::MaterialOf(piece), Some(material))
    }

    fn on(&mut self, object: Option<usize>, material: Option<Place>) -> Arc<[Layer]> {
        if let Some(known) = self.known.get(&(object, material)) {
            return known.clone();
        }
        let made = match object {
            Some(part) => self.through(Place::Object(part), material),
            None => {
                let model = self.add(Place::Model, Arc::default());
                match material {
                    Some(material) => self.add(material, model),
                    None => model,
                }
            }
        };
        self.known.insert((object, material), made.clone());
        made
    }

    fn add(&self, place: Place, wider: Arc<[Layer]>) -> Arc<[Layer]> {
        match self.said.get(&place) {
            Some(layers) => layers.over(&wider).into(),
            None => wider,
        }
    }
}
