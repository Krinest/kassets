//! What is changed on a model during a trial: the differences only, never the model.
//!
//! [`Changes`] is the data: a few settings for each place of the model, by its names. [`Places`]
//! finds these places in a model as it was read, and gives a [`Looks`]: what each piece looks like
//! now. [`Trial`] is what a hand does with it, with its history. [`text`] writes it and reads it
//! back; `docs/changes.md` says it for whoever reads such a file.
//!
//! # Which one wins
//!
//! For each setting apart, the most precise place that says something: the material of one object,
//! then the object, then the nearest object that holds it, then the material wherever it is, then
//! the whole model. An object wins over a material because it is in one place, and is changed to
//! stand out of the rest.
//!
//! To hide is not a value that wins: what is inside something hidden is hidden, and is found again
//! as it was.
//!
//! Neither are the layers: those of all these places add up, in the same order, the widest under.
//!
//! # The model of a script
//!
//! Its [`Choices`] are the settings that are not as the script says. They are changes like the
//! others: compared, undone and kept with them.
//!
//! What is tried on [single pieces](Changes::placed) of an assembly is beside them, in a trial alone:
//! nothing keeps it.
//!
//! # A zone
//!
//! It is a place too, inside its object, and is kept with what was done to make it. It wins over all
//! that is said of the object, the material included: it is over it. It is only found on a model that
//! [`zones::put`](crate::zones::put()) has put the zones on.
//!
//! # A model exported again
//!
//! A change finds its place by names. [`lost()`] tells the parts that are not there any more and those
//! that may be them, and a [`Giving`] gives one to another.

mod appearance;
mod choices;
mod given;
mod layers;
mod looks;
mod lost;
mod placed;
pub mod text;
mod trial;
mod worn;

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::fmt;

use glam::Vec3;

use crate::zones::Steps;

pub use appearance::Appearance;
pub use choices::{Choices, Given, MOST_CHOICES};
pub use given::Giving;
pub use layers::{Layer, LayerChange, LayerId, LayerLook, Layers, MOST_LAYERS, Mask};
pub use looks::{Look, Looks, Piece, Places};
pub use lost::{Known, Likely, Lost, MOST_LIKELY, Reason, lost, lost_but};
pub use placed::{PieceTried, TriedVariant};
pub use trial::Trial;
use trial::highest_layer;
pub use worn::{TextureFile, Worn};

/// What a change is on, by the names `ka inspect` gives. They are ordered from the widest to the
/// most precise.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Target {
    Model,
    /// A material wherever it is: a [`Model::material_key`](crate::Model::material_key), or an
    /// empty text for the surfaces that have none.
    Material(String),
    /// An object and all it holds: a [`Model::part_path`](crate::Model::part_path).
    Object(String),
    /// A material on the surfaces of one object, without what that object holds.
    MaterialOf {
        object: String,
        material: String,
    },
    /// A zone of an object, by its name: no other part of that object has the same.
    Zone {
        object: String,
        zone: String,
    },
}

/// Whether a zone may have this name.
pub fn is_zone_name(name: &str) -> bool {
    /// The bytes of a name.
    const LONGEST: usize = 200;
    name.len() <= LONGEST && !name.trim().is_empty() && !name.contains(char::is_control)
}

impl Target {
    /// Its object and its material.
    fn names(&self) -> (Option<&str>, Option<&str>) {
        match self {
            Self::Model => (None, None),
            Self::Material(material) => (None, Some(material)),
            Self::Object(object) => (Some(object), None),
            Self::MaterialOf { object, material } => (Some(object), Some(material)),
            Self::Zone { object, .. } => (Some(object), None),
        }
    }

    /// None without a name.
    fn of_names(object: Option<String>, material: Option<String>) -> Option<Self> {
        Some(match (object, material) {
            (Some(object), Some(material)) => Self::MaterialOf { object, material },
            (Some(object), None) => Self::Object(object),
            (None, Some(material)) => Self::Material(material),
            (None, None) => return None,
        })
    }
}

/// A colour as it is seen: sRGB, eight bits for each of red, green and blue. It takes the place of
/// the colour of the material, and keeps the pattern of its picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Tint(pub [u8; 3]);

impl Tint {
    /// The nearest one to a colour of a material, which is linear. None when it is out of what a
    /// screen shows.
    pub fn of_linear(color: Vec3) -> Option<Self> {
        let shown = |light: f32| {
            let light = f64::from(light);
            let value = if light <= 0.003_130_8 {
                light * 12.92
            } else {
                1.055 * light.powf(1.0 / 2.4) - 0.055
            };
            (value * 255.0).round() as u8
        };
        let color = color.to_array();
        let inside = color.iter().all(|light| (0.0..=1.0).contains(light));
        inside.then(|| Self(color.map(shown)))
    }

    /// As the materials of a model hold their colours.
    pub fn linear(self) -> Vec3 {
        Vec3::from(self.0.map(|value| {
            let value = f64::from(value) / 255.0;
            let light = if value <= 0.040_45 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            };
            light as f32
        }))
    }

    /// `#8a5a3c`, whatever the case.
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let [_, red, green, blue] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
        Some(Self([red, green, blue]))
    }
}

impl fmt::Display for Tint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [red, green, blue] = self.0;
        write!(f, "#{red:02x}{green:02x}{blue:02x}")
    }
}

/// How rough or how metallic, from 0 to 1, to the thousandth: finer is not seen, and a slider would
/// write useless digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Share(u16);

impl Share {
    /// None out of 0 to 1, and for what is not a number.
    pub fn new(value: f32) -> Option<Self> {
        let inside = (0.0..=1.0).contains(&value);
        inside.then(|| Self((f64::from(value) * 1000.0).round() as u16))
    }

    pub fn get(self) -> f32 {
        self.exact() as f32
    }

    fn exact(self) -> f64 {
        f64::from(self.0) / 1000.0
    }
}

/// How long the pattern of a texture is, in metres and to the millimetre, up to a kilometre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Length(u32);

impl Length {
    /// None out of a millimetre to a kilometre, and for what is not a number.
    pub fn new(metres: f32) -> Option<Self> {
        let millimetres = (f64::from(metres) * 1000.0).round();
        let inside = (1.0..=1_000_000.0).contains(&millimetres);
        inside.then_some(Self(millimetres as u32))
    }

    pub fn get(self) -> f32 {
        self.exact() as f32
    }

    fn exact(self) -> f64 {
        f64::from(self.0) / 1000.0
    }
}

/// What a place says of a setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said<T> {
    /// As the model says, whatever a wider place says.
    AsOpened,
    To(T),
}

impl<T> Said<T> {
    /// None for what the model says.
    pub fn value(self) -> Option<T> {
        match self {
            Self::AsOpened => None,
            Self::To(value) => Some(value),
        }
    }
}

/// One setting, and what is said of it.
///
/// Roughness and metal take the place of the number of the material and of its picture.
///
/// A texture takes the place of the pictures of the material, but for its opacity and what it emits.
/// The size of its pattern is said apart: it stays when the texture changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setting {
    Texture(Said<Worn>),
    Pattern(Said<Length>),
    Tint(Said<Tint>),
    Roughness(Said<Share>),
    Metallic(Said<Share>),
}

impl Setting {
    /// The same setting, as the model says it.
    pub fn as_opened(&self) -> Self {
        match self {
            Self::Texture(_) => Self::Texture(Said::AsOpened),
            Self::Pattern(_) => Self::Pattern(Said::AsOpened),
            Self::Tint(_) => Self::Tint(Said::AsOpened),
            Self::Roughness(_) => Self::Roughness(Said::AsOpened),
            Self::Metallic(_) => Self::Metallic(Said::AsOpened),
        }
    }
}

/// What one place says. What is absent is left to the wider ones, and then to the model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub texture: Option<Said<Worn>>,
    pub pattern: Option<Said<Length>>,
    pub tint: Option<Said<Tint>>,
    pub roughness: Option<Said<Share>>,
    pub metallic: Option<Said<Share>>,
    pub hidden: bool,
}

impl Settings {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// What is said of the same setting as this one.
    pub fn like(&self, setting: &Setting) -> Option<Setting> {
        match setting {
            Setting::Texture(_) => self.texture.clone().map(Setting::Texture),
            Setting::Pattern(_) => self.pattern.map(Setting::Pattern),
            Setting::Tint(_) => self.tint.map(Setting::Tint),
            Setting::Roughness(_) => self.roughness.map(Setting::Roughness),
            Setting::Metallic(_) => self.metallic.map(Setting::Metallic),
        }
    }

    pub fn with(mut self, setting: Setting) -> Self {
        match setting {
            Setting::Texture(texture) => self.texture = Some(texture),
            Setting::Pattern(pattern) => self.pattern = Some(pattern),
            Setting::Tint(tint) => self.tint = Some(tint),
            Setting::Roughness(roughness) => self.roughness = Some(roughness),
            Setting::Metallic(metallic) => self.metallic = Some(metallic),
        }
        self
    }

    /// Without what is said of the same setting as this one.
    pub fn without(mut self, setting: &Setting) -> Self {
        match setting {
            Setting::Texture(_) => self.texture = None,
            Setting::Pattern(_) => self.pattern = None,
            Setting::Tint(_) => self.tint = None,
            Setting::Roughness(_) => self.roughness = None,
            Setting::Metallic(_) => self.metallic = None,
        }
        self
    }

    /// What is said here, and by a wider place where nothing is.
    fn over(self, wider: &Self) -> Self {
        Self {
            texture: self.texture.or_else(|| wider.texture.clone()),
            pattern: self.pattern.or(wider.pattern),
            tint: self.tint.or(wider.tint),
            roughness: self.roughness.or(wider.roughness),
            metallic: self.metallic.or(wider.metallic),
            hidden: self.hidden || wider.hidden,
        }
    }

    /// What is said here, on a model that a script gives with `under` on it: as opened is as it was
    /// given.
    fn on(self, under: &Self) -> Self {
        fn said<T>(
            here: Option<Said<T>>,
            under: impl FnOnce() -> Option<Said<T>>,
        ) -> Option<Said<T>> {
            here.filter(|said| matches!(said, Said::To(_)))
                .or_else(under)
        }
        Self {
            texture: said(self.texture, || under.texture.clone()),
            pattern: said(self.pattern, || under.pattern),
            tint: said(self.tint, || under.tint),
            roughness: said(self.roughness, || under.roughness),
            metallic: said(self.metallic, || under.metallic),
            hidden: self.hidden || under.hidden,
        }
    }
}

/// All that one place says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Whole {
    settings: Settings,
    layers: Layers,
    /// Of a zone, which has always one, and of nothing else.
    zone: Option<Zone>,
}

impl Whole {
    /// Whether it says the same, whatever the number of the zone: only the order of these counts.
    fn says(&self, other: &Self) -> bool {
        let steps = |whole: &Self| whole.zone.as_ref().map(|zone| zone.steps.clone());
        (&self.settings, &self.layers) == (&other.settings, &other.layers)
            && steps(self) == steps(other)
    }
}

/// What makes a zone.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Zone {
    steps: Steps,
    /// The zones of an object are over those of a lower number.
    number: u32,
}

/// The changes of a model, by place. Those of a place the model does not have stay here, and wait
/// for it.
#[derive(Clone, Debug, Default)]
pub struct Changes {
    /// None says nothing.
    by_target: BTreeMap<Target, Whole>,
    /// For the model of a script.
    choices: Choices,
    /// For the pieces of an assembly, by their keys. None says nothing.
    placed: BTreeMap<String, PieceTried>,
}

/// The pieces of an assembly that something is tried on, at most, for a text that is read and for a new
/// gesture. What goes back to where it was is never refused.
pub const MOST_PLACED: usize = 1_000;

impl PartialEq for Changes {
    fn eq(&self, other: &Self) -> bool {
        self.choices == other.choices && self.placed == other.placed && self.looks_as(other)
    }
}

impl Eq for Changes {}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.by_target.is_empty() && self.choices.is_empty() && self.placed.is_empty()
    }

    /// Whether both say the same of what is seen on the parts of a model: they give it the same
    /// [looks](Places::looks). The settings of its script, and what is tried on single pieces, make another
    /// model and dress none: no look goes by them.
    pub fn looks_as(&self, other: &Self) -> bool {
        let says = |((at, whole), (other_at, other)): ((&Target, &Whole), (&Target, &Whole))| {
            at == other_at && whole.says(other)
        };
        self.by_target.len() == other.by_target.len()
            && self.by_target.iter().zip(&other.by_target).all(says)
            && self
                .zones()
                .map(|zone| zone.0)
                .eq(other.zones().map(|zone| zone.0))
    }

    /// The settings of the script that are not as it says.
    pub fn choices(&self) -> &Choices {
        &self.choices
    }

    pub fn put_choices(&mut self, choices: Choices) {
        self.choices = choices;
    }

    /// What is tried on single pieces of an assembly, by their keys, which are the paths of their parts.
    /// Only a trial has it: the script of the assembly does not say it, and [no variant keeps
    /// it](Self::without_placed).
    pub fn placed(&self) -> &BTreeMap<String, PieceTried> {
        &self.placed
    }

    /// All that is tried on a piece, as it is given. Nothing is, with none.
    pub fn put_placed(&mut self, key: &str, tried: PieceTried) {
        if tried.is_empty() {
            self.placed.remove(key);
        } else {
            self.placed.insert(key.to_owned(), tried);
        }
    }

    /// Whether something can be tried on this piece: it is already, or there are fewer than
    /// [`MOST_PLACED`].
    pub fn has_room_for(&self, key: &str) -> bool {
        self.placed.len() < MOST_PLACED || self.placed.contains_key(key)
    }

    /// The same changes, with this tried on single pieces and nothing else on them.
    pub fn with_placed(&self, placed: &BTreeMap<String, PieceTried>) -> Self {
        Self {
            placed: placed.clone(),
            ..self.clone()
        }
    }

    /// What a variant can keep: all but what is tried on single pieces.
    pub fn without_placed(&self) -> Self {
        Self {
            placed: BTreeMap::new(),
            ..self.clone()
        }
    }

    /// Takes out what the others say too, by the names alone: the settings of the script, the places with
    /// all that is said of them, and what is tried on single pieces. It is given back as it was here.
    pub fn take_out(&mut self, of: &Self) -> Self {
        let mut out = Self {
            choices: self.choices.take_out(&of.choices),
            ..Self::default()
        };
        for target in of.by_target.keys() {
            if let Some((target, whole)) = self.by_target.remove_entry(target) {
                out.by_target.insert(target, whole);
            }
        }
        for (key, said) in &of.placed {
            if let Some(mut tried) = self.placed.remove(key) {
                out.put_placed(key, tried.take_out(said));
                self.put_placed(key, tried);
            }
        }
        out
    }

    /// The settings of each place, from the widest to the most precise, then by name. They are
    /// empty for a place that only has layers.
    pub fn iter(&self) -> impl Iterator<Item = (&Target, &Settings)> {
        self.by_target.iter().map(|(it, is)| (it, &is.settings))
    }

    /// The places that say something of the layers, in the same order.
    pub fn layered(&self) -> impl Iterator<Item = (&Target, &Layers)> {
        let all = self.by_target.iter().map(|(it, is)| (it, &is.layers));
        all.filter(|(_, layers)| !layers.is_empty())
    }

    /// The zones with what makes them, by object, each after those it is over.
    pub fn zones(&self) -> impl Iterator<Item = (&Target, &Steps)> {
        let all = self.by_target.iter();
        let zones = all.filter_map(|(it, is)| Some((it, is.zone.as_ref()?)));
        let mut zones: Vec<(&Target, &Zone)> = zones.collect();
        zones.sort_by_key(|(it, zone)| (it.names().0, zone.number));
        zones.into_iter().map(|(it, zone)| (it, &zone.steps))
    }

    pub fn zone(&self, target: &Target) -> Option<&Steps> {
        Some(&self.by_target.get(target)?.zone.as_ref()?.steps)
    }

    /// What makes a zone, as it is given. A new one goes over the others of its object, and one that is
    /// there stays where it is, with all that is set on it. None takes it away with all of that.
    pub fn put_zone(&mut self, target: Target, steps: Option<Steps>) {
        let whole = self.with_steps(&target, steps);
        self.put_whole(target, whole);
    }

    /// What is said of a zone, once it is made of these steps.
    fn with_steps(&self, target: &Target, steps: Option<Steps>) -> Whole {
        let mut whole = self.whole(target);
        let numbers = self.by_target.values().filter_map(|is| is.zone.as_ref());
        let next = || numbers.map(|zone| zone.number).max().map_or(1, |it| it + 1);
        whole.zone = steps.map(|steps| Zone {
            steps,
            number: whole.zone.as_ref().map_or_else(next, |zone| zone.number),
        });
        whole
    }

    /// Puts the zones of other changes over those that are there, or in place of those of the same
    /// name. Their layers are new ones.
    pub fn take_zones(&mut self, from: &Self) {
        for (target, steps) in from.zones() {
            self.put_zone(target.clone(), None);
            self.put_zone(target.clone(), Some(steps.clone()));
            self.put(target.clone(), from.get(target));
            let mut last = highest_layer(self);
            let mut layers = from.layers(target);
            layers.list.retain_mut(|layer| {
                last += 1;
                let id = LayerId::new(last);
                layer.id = id.unwrap_or(layer.id);
                id.is_some()
            });
            self.put_layers(target.clone(), layers);
        }
    }

    pub fn get(&self, target: &Target) -> Settings {
        self.whole(target).settings
    }

    pub fn layers(&self, target: &Target) -> Layers {
        self.whole(target).layers
    }

    /// All the settings of a place, as they are given. The whole model is never hidden: there would
    /// be nothing left to choose.
    pub fn put(&mut self, target: Target, settings: Settings) {
        let mut whole = self.whole(&target);
        whole.settings = settings;
        self.put_whole(target, whole);
    }

    /// All that a place says of the layers, as it is given.
    pub fn put_layers(&mut self, target: Target, layers: Layers) {
        let mut whole = self.whole(&target);
        whole.layers = layers;
        self.put_whole(target, whole);
    }

    fn whole(&self, target: &Target) -> Whole {
        self.by_target.get(target).cloned().unwrap_or_default()
    }

    fn put_whole(&mut self, target: Target, mut whole: Whole) {
        whole.settings.hidden &= target != Target::Model;
        // Nothing is said of a zone that is not made of anything.
        let is_zone = matches!(target, Target::Zone { .. });
        whole.zone = whole.zone.filter(|_| is_zone);
        if whole == Whole::default() || (is_zone && whole.zone.is_none()) {
            self.by_target.remove(&target);
        } else {
            self.by_target.insert(target, whole);
        }
    }

    /// The pictures of all the textures that are worn, by the layers too.
    pub(crate) fn pictures(&self) -> impl Iterator<Item = &TextureFile> {
        let settings = self.by_target.values().flat_map(|whole| {
            let of_layers = whole.layers.list.iter().map(|it| &it.settings);
            of_layers.chain([&whole.settings])
        });
        let worn = settings.filter_map(|settings| settings.texture.as_ref());
        worn.filter_map(|said| match said {
            Said::To(worn) => Some(worn.files().values()),
            Said::AsOpened => None,
        })
        .flatten()
    }

    /// The same without some of the pictures. A texture that has no other is not worn.
    pub(crate) fn without_pictures(&self, is_out: impl Fn(&TextureFile) -> bool) -> Self {
        let mut changes = self.clone();
        for whole in changes.by_target.values_mut() {
            let of_layers = whole.layers.list.iter_mut().map(|it| &mut it.settings);
            for settings in of_layers.chain([&mut whole.settings]) {
                if let Some(Said::To(worn)) = &settings.texture
                    && worn.files().values().any(&is_out)
                {
                    let files = worn.files().iter().filter(|(_, file)| !is_out(file));
                    let files = files.map(|(role, file)| (*role, file.clone())).collect();
                    settings.texture = Worn::new(files).map(Said::To);
                }
            }
        }
        changes
    }

    /// The same, for whoever opens the folder `to`, when the paths of the pictures go from the
    /// folder `from`. Both are whole.
    pub(crate) fn rebased(&self, from: &str, to: &str) -> Self {
        if from == to {
            return self.clone();
        }
        let Ok(changes) = self.with_textures(|worn| Ok::<_, Infallible>(worn.rebased(from, to)));
        changes
    }

    /// The same, with what `to` gives in place of each texture.
    pub(crate) fn with_textures<E>(
        &self,
        mut to: impl FnMut(&Worn) -> Result<Worn, E>,
    ) -> Result<Self, E> {
        let mut changes = self.clone();
        for whole in changes.by_target.values_mut() {
            let of_layers = whole.layers.list.iter_mut().map(|it| &mut it.settings);
            for settings in of_layers.chain([&mut whole.settings]) {
                if let Some(Said::To(worn)) = &mut settings.texture {
                    *worn = to(worn)?;
                }
            }
        }
        Ok(changes)
    }
}
