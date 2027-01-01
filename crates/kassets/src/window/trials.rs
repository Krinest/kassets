//! What is tried on the models of the opened folder: the changes of each of them, and what a hand is
//! doing to the one that is shown. Plain values, which know nothing of a window.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::SharedString;
use kassets_core::changes::{
    Appearance, Changes, Choices, Given as Value, Layer, LayerChange, LayerId, Length, Look, Looks,
    MOST_LAYERS, Mask, PieceTried, Places, Said, Setting, Settings, Share, Target, Tint, Trial,
    TriedVariant, Worn,
};
use kassets_core::facts::{Facts, MaterialFacts};
use kassets_core::glam::Vec3;
use kassets_core::made_of::MadeWith;
use kassets_core::model::Material;
use kassets_core::sisters::name_of;
use kassets_core::variants::Variant;
use kassets_core::zones::Steps;
use kassets_core::{Folder, Role};
use kassets_render::PieceKey;
use kassets_script::Chosen;

use super::parts::{Tree, Unkept};
use super::variants::{Of, Variants, as_was_within};
use crate::output::shown;

/// What several pieces that are not alike say of a setting.
const MIXED: &str = "mixed";
/// What a piece says of a setting that its material gives by a picture: no single value is right.
const PICTURE: &str = "texture";
/// What a layer says of a setting that it leaves to what is under it. No longer than `100 %`: the
/// line of a slider gets longer when its word goes, under the pointer that took it.
const BELOW: &str = "below";

/// What a texture gives to a material and is drawn, in the words that say it.
const GIVEN: [(Role, &str); 5] = [
    (Role::Colour, "colour"),
    (Role::Normal, "normal"),
    (Role::Roughness, "roughness"),
    (Role::Metallic, "metal"),
    (Role::Occlusion, "occlusion"),
];

/// What a model that was read can be changed by, and what it says before that.
pub struct Opened {
    places: Arc<Places>,
    /// What each material says, then what the surfaces that have none do.
    materials: Vec<Own>,
    /// The zones that were looked for on it, found or not.
    zones: Vec<Target>,
    /// What it looks like without any change.
    looks: Arc<Looks>,
    /// The rows nothing is seen of then, and how many pieces that makes: those that the script hid.
    hidden: (Arc<HashSet<usize>>, usize),
}

/// What is there before anything is said: what a material of the model says, or what is under a
/// layer.
#[derive(Clone)]
struct Own {
    texture: Option<Arc<OwnTexture>>,
    tint: Given<Tint>,
    roughness: Given<Share>,
    metallic: Given<Share>,
}

/// The texture that a material of the model has.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct OwnTexture {
    name: SharedString,
    /// From the opened folder. None when it is inside the model, or not there.
    file: Option<PathBuf>,
    words: SharedString,
}

impl OwnTexture {
    /// None without a colour: it is by it that a texture is known.
    fn of(material: &MaterialFacts, facts: &Facts) -> Option<Self> {
        let textures = &material.textures;
        let colour = facts.textures.get(textures.base_color?)?;
        let file = colour.path.as_ref().map(PathBuf::from);
        let name = match &file {
            Some(file) => name_of(file),
            None => name_inside(&colour.name),
        };
        let has = |role: Role| match role {
            Role::Colour => true,
            Role::Normal => textures.normal.is_some(),
            Role::Roughness => textures.roughness.is_some(),
            Role::Metallic => textures.metallic.is_some(),
            Role::Occlusion => textures.occlusion.is_some(),
            _ => false,
        };
        Some(Self {
            name: shown(&name).into(),
            file,
            words: words(has),
        })
    }
}

/// The name of a picture that is in the model: as the one of a file, without an extension to drop.
fn name_inside(name: &str) -> String {
    match name.trim().is_empty() {
        true => "In the model".into(),
        false => name_of(Path::new(&format!("{name}.png"))),
    }
}

/// What is given, one after the other.
fn words(has: impl Fn(Role) -> bool) -> SharedString {
    let given = GIVEN.iter().filter(|(role, _)| has(*role));
    let given: Vec<&str> = given.map(|(_, word)| *word).collect();
    given.join(", ").into()
}

/// A texture that is seen on a place.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Texture {
    /// The one that is there without any change.
    Own(Arc<OwnTexture>),
    Worn(Worn),
}

impl Texture {
    pub fn name(&self) -> SharedString {
        match self {
            Self::Own(own) => own.name.clone(),
            Self::Worn(worn) => shown(&name_of(Path::new(first(worn)))).into(),
        }
    }

    /// The file whose picture stands for it, in full.
    pub fn file(&self, folder: &Folder) -> Option<PathBuf> {
        match self {
            Self::Own(own) => own.file.as_ref().map(|file| folder.root().join(file)),
            // One from elsewhere is whole already, and stays what it is.
            Self::Worn(worn) => Some(folder.root().join(first(worn))),
        }
    }

    /// What it gives: its files that go together.
    pub fn words(&self) -> SharedString {
        match self {
            Self::Own(own) => own.words.clone(),
            Self::Worn(worn) => words(|role| worn.map(role).is_some()),
        }
    }
}

/// The path of the file a texture is known by: the one of its colour.
pub fn first(worn: &Worn) -> &str {
    let files = worn.files();
    let file = files.get(&Role::Colour).or_else(|| files.values().next());
    file.map_or("", |file| file.path())
}

/// A value of the model, or of its changes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Given<T> {
    value: T,
    /// Said in place of the value: it multiplies a picture, or it is the one of what is under.
    word: Option<&'static str>,
}

impl<T> Given<T> {
    fn new(value: T, is_picture: bool) -> Self {
        Self {
            value,
            word: is_picture.then_some(PICTURE),
        }
    }

    /// What the script put in place of it, if it did.
    fn given(self, said: Option<T>) -> Self {
        match said {
            Some(value) => Self { value, word: None },
            None => self,
        }
    }

    /// The same under a layer, where a hand then starts from what is seen.
    fn below(self, said: Option<T>) -> Self {
        Self {
            value: said.unwrap_or(self.value),
            word: Some(BELOW),
        }
    }
}

impl Opened {
    pub fn places(&self) -> &Arc<Places> {
        &self.places
    }

    /// `tree` is that of the same model.
    pub fn of(places: Arc<Places>, facts: &Facts, tree: &Tree) -> Self {
        let tint = |[r, g, b]: [f32; 3], is_picture| {
            // One that is out of what a screen shows starts from the nearest one.
            let value = Tint::of_linear(Vec3::new(r, g, b).clamp(Vec3::ZERO, Vec3::ONE));
            Given::new(value.unwrap_or(Tint([0; 3])), is_picture)
        };
        let share = |value: f32, has_map: bool| {
            Given::new(nearest(f64::from(value)), has_map && value != 0.0)
        };
        let materials = facts.materials.iter().map(|it| Own {
            texture: OwnTexture::of(it, facts).map(Arc::new),
            tint: tint(it.base_color, it.textures.base_color.is_some()),
            roughness: share(it.roughness, it.textures.roughness.is_some()),
            metallic: share(it.metallic, it.textures.metallic.is_some()),
        });
        let neutral = Material::default();
        let neutral = Own {
            texture: None,
            tint: tint(neutral.base_color.to_array(), false),
            roughness: share(neutral.roughness, false),
            metallic: share(neutral.metallic, false),
        };
        let looks = places.looks(&Changes::default());
        let (rows, count) = match looks.is_dressed() {
            true => tree.hidden(|piece| looks.of(piece).hidden),
            false => (HashSet::new(), 0),
        };
        Self {
            places,
            materials: materials.chain([neutral]).collect(),
            zones: Vec::new(),
            looks: Arc::new(looks),
            hidden: (Arc::new(rows), count),
        }
    }

    /// About how many bytes it takes, without the places, which are those of the model.
    pub fn bytes(&self) -> usize {
        let own = self.materials.capacity() * size_of::<Own>();
        own + self.looks.bytes() + self.hidden.0.capacity() * size_of::<usize>()
    }

    /// Of a model that was given these zones.
    pub fn with_zones(self, zones: Vec<Target>) -> Self {
        Self { zones, ..self }
    }

    fn own(&self, piece: PieceKey) -> &Own {
        let last = self.materials.len() - 1;
        &self.materials[piece.material.unwrap_or(last).min(last)]
    }
}

/// The nearest value a setting can have.
fn nearest(value: f64) -> Share {
    let inside = if value.is_nan() { 0.0 } else { value };
    Share::new(inside.clamp(0.0, 1.0) as f32).expect("it is inside")
}

/// A share as a slider holds it, in hundredths.
pub fn hundredths(share: Share) -> f64 {
    (f64::from(share.get()) * 1000.0).round() / 10.0
}

pub fn of_hundredths(value: f64) -> Share {
    nearest(value / 100.0)
}

/// Which way a step of the history is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Undo,
    Redo,
}

/// What can be done with what was tried on the model that is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct History {
    pub can_undo: bool,
    pub can_redo: bool,
    /// The model is not as it was opened.
    pub is_changed: bool,
    /// It is not as it was kept, or opened when it wears no variant.
    pub is_unkept: bool,
    /// Some of that can be kept: see [`Trials::has_to_keep`].
    pub has_to_keep: bool,
}

/// What changed on a model or on one of its variants.
pub struct Changed {
    pub of: Of,
    /// None on the model as it was opened.
    pub variant: Option<Arc<Variant>>,
    /// All that is seen.
    pub changes: Changes,
    pub is_unkept: bool,
    pub moved: Option<Moved>,
}

/// The variant does not say any more what it did when something was tried on it: another one has changed
/// it on the disk. The number of what it said then, when it is known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved(pub Option<String>);

/// What was tried on a variant that is not there any more.
pub struct Left {
    pub variant: Arc<Variant>,
    pub changes: Changes,
    /// What the variant said when it was tried, when it was asked which of the two stays.
    pub moved: Option<Moved>,
    /// It is on the model from now on. Otherwise something else is tried there, and it waits.
    pub is_brought: bool,
}

/// What it takes to go back to before a variant was kept.
pub struct Step {
    /// What it was tried on.
    pub from: Of,
    trial: Trial,
    pub kept: Arc<Variant>,
    /// What the variant was, when it was there.
    pub before: Option<Arc<Variant>>,
    /// What was tried on it, when it was not what was kept.
    covered: Option<Trial>,
    /// What the variant it was tried on said then.
    moved: Option<Moved>,
}

/// What was tried and is given up, with its steps.
pub struct Thrown {
    pub of: Of,
    trial: Trial,
    pub moved: Option<Moved>,
}

impl Thrown {
    pub fn changes(&self) -> &Changes {
        self.trial.changes()
    }
}

/// What a variant that is deleted takes with it.
pub struct TakenOut {
    trial: Option<Trial>,
    moved: Option<Moved>,
    pub is_worn: bool,
}

impl TakenOut {
    pub fn has_trial(&self) -> bool {
        self.trial.is_some()
    }
}

impl Step {
    /// What was kept, which is worn since.
    pub fn to(&self) -> Of {
        Of::on(&self.from.file, &self.kept)
    }
}

/// A setting over all that is chosen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown<T> {
    /// The one they all have, or where a hand starts from when there is none.
    pub value: T,
    /// Said in place of the value when there is no single one.
    pub word: Option<&'static str>,
    /// What the model says, when it is one value for all.
    pub opened: Option<T>,
    /// It is not as the model says somewhere.
    pub is_changed: bool,
    /// The values that are not alike, when they are not.
    pub spread: Option<Spread<T>>,
}

/// What several values that are not alike go over, read in place of a single one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spread<T> {
    pub low: T,
    pub high: T,
    /// How many values there are.
    pub kinds: usize,
}

/// What tells the values of a setting apart, in their order.
trait Ranked: Copy + PartialEq {
    fn rank(self) -> u32;
}

impl Ranked for Share {
    fn rank(self) -> u32 {
        (self.get() * 1000.0).round() as u32
    }
}

impl Ranked for Length {
    fn rank(self) -> u32 {
        (f64::from(self.get()) * 1000.0).round() as u32
    }
}

impl Ranked for Tint {
    fn rank(self) -> u32 {
        let [red, green, blue] = self.0;
        u32::from_be_bytes([0, red, green, blue])
    }
}

/// Those of the values given, once they are mixed. A picture is no value.
fn spread_of<T: Ranked>(values: Vec<T>) -> Option<Spread<T>> {
    let low = *values.iter().min_by_key(|it| it.rank())?;
    let high = *values.iter().max_by_key(|it| it.rank())?;
    let kinds = values
        .iter()
        .map(|it| it.rank())
        .collect::<HashSet<_>>()
        .len();
    Some(Spread { low, high, kinds })
}

/// The textures of a place: of all that is chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct Wearing {
    /// The one of the first piece.
    pub texture: Option<Texture>,
    /// How many there are that are not the same. Having none is one of them.
    pub kinds: usize,
    /// Some piece has none.
    pub has_none: bool,
    /// Something is not as the model says.
    pub is_changed: bool,
    /// The texture of the first piece without any change.
    pub opened: Option<Texture>,
}

impl Wearing {
    /// None without any piece. Each is what the model says of it, and what the changes do.
    fn over(mut pieces: impl Iterator<Item = (Option<Texture>, Option<Worn>)>) -> Option<Self> {
        let is_now = |own: &Option<Texture>, worn: Option<Worn>| {
            let worn = worn.map(Texture::Worn);
            worn.or_else(|| own.clone())
        };
        let (opened, worn) = pieces.next()?;
        let mut is_changed = worn.is_some();
        let texture = is_now(&opened, worn);
        let mut seen = HashSet::from([texture.clone()]);
        for (own, worn) in pieces {
            is_changed |= worn.is_some();
            seen.insert(is_now(&own, worn));
        }
        Some(Self {
            texture,
            kinds: seen.len(),
            has_none: seen.contains(&None),
            is_changed,
            opened,
        })
    }

    /// The texture that a choice put on all of it.
    pub fn worn(&self) -> Option<&Worn> {
        match &self.texture {
            Some(Texture::Worn(worn)) if self.kinds == 1 => Some(worn),
            _ => None,
        }
    }
}

/// The settings over all that is chosen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Values {
    /// How long the pattern is. None when no texture was put there: the one of a model is laid as
    /// the model says.
    pub pattern: Option<Shown<Length>>,
    pub tint: Shown<Tint>,
    pub roughness: Shown<Share>,
    pub metallic: Shown<Share>,
    /// What only a layer has. None for a material.
    pub layer: Option<LayerValues>,
    /// Nothing of what is chosen is seen.
    pub is_hidden: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerValues {
    pub strength: Shown<Share>,
    /// None when there is no single one.
    pub mask: Option<Mask>,
}

/// What stands for a material or a layer in the stack: nothing when there are several.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Swatch {
    pub tint: Option<Tint>,
    pub texture: Option<Texture>,
}

/// A layer that all that is chosen has.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: LayerId,
    pub name: SharedString,
    /// None when there is no single one.
    pub strength: Option<Share>,
    pub is_hidden: bool,
    /// Something of it is read or computed in the background.
    pub is_slow: bool,
    pub swatch: Swatch,
}

/// What is over the material of what is chosen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stack {
    /// From the highest to the lowest.
    pub rows: Vec<Row>,
    /// How many layers only some of it has.
    pub others: usize,
    /// Some of it has as many layers as are drawn.
    pub is_full: bool,
    /// How many of the lowest are not drawn, where there are the most.
    pub left_out: usize,
    /// The material of the first piece.
    pub under: Swatch,
}

/// From what the model says for each piece, and what the changes do.
fn over<T: Ranked>(mut pieces: impl Iterator<Item = (Given<T>, Option<T>)>) -> Option<Shown<T>> {
    let now = |(own, said): (Given<T>, Option<T>)| {
        let said = said.map(|value| Given { value, word: None });
        said.unwrap_or(own)
    };
    let first = pieces.next()?;
    let (own, is) = (first.0, now(first));
    let mut opened = own.word.is_none().then_some(own.value);
    let mut is_changed = is != own;
    let mut word = is.word;
    let mut values = Vec::from_iter(is.word.is_none().then_some(is.value));
    for piece in pieces {
        let (other, there) = (piece.0, now(piece));
        opened = opened.filter(|value| other.word.is_none() && *value == other.value);
        is_changed |= there != other;
        // Two pictures say as little as one.
        let is_alike = is.word.is_some() || is.value == there.value;
        if is.word != there.word || !is_alike {
            word = Some(MIXED);
        }
        if there.word.is_none() {
            values.push(there.value);
        }
    }
    let is_mixed = word == Some(MIXED);
    Some(Shown {
        value: is.value,
        word,
        opened,
        is_changed,
        spread: is_mixed.then(|| spread_of(values)).flatten(),
    })
}

/// The lengths of the patterns of several textures. `as_was` is said of one that nobody gave a
/// length: it is laid as the picture of the model was.
fn patterns(
    mut lengths: impl Iterator<Item = Option<Length>>,
    as_was: &'static str,
) -> Option<Shown<Length>> {
    let first = lengths.next()?;
    let mut word = first.is_none().then_some(as_was);
    let mut is_changed = first.is_some();
    let mut given = Vec::from_iter(first);
    for length in lengths {
        is_changed |= length.is_some();
        if length != first {
            word = Some(MIXED);
        }
        given.extend(length);
    }
    let is_mixed = word == Some(MIXED);
    Some(Shown {
        value: first.unwrap_or(Length::new(1.0).expect("it is a length")),
        word,
        // A model says where its picture goes, not how long it is.
        opened: None,
        is_changed,
        spread: is_mixed.then(|| spread_of(given)).flatten(),
    })
}

/// What a control tells of a setting, of a material or of a layer.
#[derive(Clone, Debug)]
pub enum Change {
    /// It is only looked at: anything but the same setting [done](Self::Done) gives it up.
    Tried(LayerChange),
    /// The hand goes on.
    Going(LayerChange),
    Done(LayerChange),
    /// The look of another part is only looked at, all of it.
    TriedLook(Arc<Appearance>),
    DoneLook(Arc<Appearance>),
    /// All is as it was before the hand came.
    GivenUp,
}

/// What a hand says.
enum What {
    One(LayerChange),
    /// All that a look holds.
    Look(Arc<Appearance>),
}

/// What a hand is doing. It holds on to what was chosen when it began.
struct Gesture {
    targets: Vec<Target>,
    /// The layer it is on. None for the material.
    on: Option<LayerId>,
    /// The last thing it said, until the next image.
    said: Option<What>,
    /// Which setting it is on, whatever its value. None for a look, which is on all of them.
    kind: Option<LayerChange>,
    /// It leaves nothing behind, unless it is done.
    is_tried: bool,
    /// The history when it began.
    before: History,
}

/// What the look of each piece is found from: as long as it is the same one, so are they all.
#[derive(Clone)]
pub struct SeenAs {
    file: SharedString,
    opened: Arc<Opened>,
    looks: Arc<Looks>,
}

impl PartialEq for SeenAs {
    fn eq(&self, other: &Self) -> bool {
        self.file == other.file
            && Arc::ptr_eq(&self.opened, &other.opened)
            && Arc::ptr_eq(&self.looks, &other.looks)
    }
}

/// The model that is shown.
struct Now {
    file: SharedString,
    opened: Arc<Opened>,
    tree: Arc<Tree>,
    /// What it looks like, with the two that follow.
    looks: Arc<Looks>,
    /// The rows nothing is seen of.
    hidden: Arc<HashSet<usize>>,
    /// How many pieces are hidden, but for those that the script hid.
    hidden_count: usize,
    /// The changes that these three were found for: others that [look as them](Changes::looks_as) give the
    /// same. None as it was opened.
    seen: Option<Changes>,
    /// What is not as it was kept. It is found when something changes, not when it is drawn.
    unkept: Arc<Unkept>,
    /// What was kept of what is worn, and what that looks like: made once for each.
    kept: Option<(Changes, Arc<Looks>)>,
    /// The last two that were compared part by part.
    compared: Option<Compared>,
    /// How many times the looks of all the parts were found, or compared.
    #[cfg(test)]
    found: usize,
}

/// What of the parts is not as it was kept, for all the changes that look as these.
struct Compared {
    tried: Changes,
    kept: Changes,
    unkept: Unkept,
}

/// What one piece has of what is chosen: before anything is said, then what is said.
struct Held {
    own: Own,
    look: Look,
    /// What the script put there, before any change. Nothing for a layer.
    given: Look,
}

impl Held {
    /// The texture it had, and the one that the changes put in its place.
    fn textures(self) -> (Option<Texture>, Option<Worn>) {
        let is_changed = self.look.texture != self.given.texture;
        let worn = self.look.texture.filter(|_| is_changed);
        let given = self.given.texture.map(Texture::Worn);
        (given.or_else(|| self.own.texture.map(Texture::Own)), worn)
    }
}

impl Now {
    /// None when the piece does not have this layer.
    fn held(&self, piece: PieceKey, on: Option<LayerId>) -> Option<Held> {
        let own = self.opened.own(piece).clone();
        let look = self.looks.of(piece);
        let Some(id) = on else {
            let given = self.opened.looks.of(piece);
            return Some(Held { own, look, given });
        };
        let own = Own {
            texture: None,
            tint: own.tint.below(look.tint),
            roughness: own.roughness.below(look.roughness),
            metallic: own.metallic.below(look.metallic),
        };
        let look = said_by(&self.layer(piece, id)?.settings);
        Some(Held {
            own,
            look,
            given: Look::default(),
        })
    }

    /// Whether what was found for the model stands for this one, which was read again: the looks go by its
    /// places, and what is said of its rows by these.
    fn is_as(&self, opened: &Opened, tree: &Tree) -> bool {
        self.opened.places == opened.places && self.tree.has_rows_of(tree)
    }

    /// Finds what is not as it was kept: `tried` is what is tried, if anything, over `kept`, or
    /// over the model as opened.
    fn compare(&mut self, tried: Option<&Changes>, kept: Option<&Changes>) {
        let none = Changes::default();
        let kept = kept.unwrap_or(&none);
        let Some(tried) = tried.filter(|tried| *tried != kept) else {
            self.unkept = Arc::default();
            return;
        };
        let mut unkept = self.other_looks(tried, kept);
        unkept.settings = other_settings(kept.choices(), tried.choices());
        self.tree.say_tried(tried.placed(), &mut unkept);
        self.unkept = Arc::new(unkept);
    }

    /// The parts that do not look as they were kept. They are gone through once for what these say of them:
    /// a setting of the script says nothing.
    fn other_looks(&mut self, tried: &Changes, kept: &Changes) -> Unkept {
        if tried.looks_as(kept) {
            return Unkept::default();
        }
        let is_it = |it: &&Compared| it.tried.looks_as(tried) && it.kept.looks_as(kept);
        if let Some(known) = self.compared.as_ref().filter(is_it) {
            return known.unkept.clone();
        }
        #[cfg(test)]
        {
            self.found += 1;
        }
        let known = self.kept.take().filter(|(of, _)| of.looks_as(kept));
        let (_, before) = self.kept.insert(known.unwrap_or_else(|| {
            let looks = self.opened.places.looks(kept);
            (kept.clone(), Arc::new(looks))
        }));
        let now = &self.looks;
        let unkept = self.tree.unkept(
            |piece| before.of(piece) != now.of(piece) || before.layers(piece) != now.layers(piece),
            |place| {
                kept.get(place) != tried.get(place)
                    || kept.layers(place) != tried.layers(place)
                    || kept.zone(place) != tried.zone(place)
            },
        );
        self.compared = Some(Compared {
            tried: tried.clone(),
            kept: kept.clone(),
            unkept: unkept.clone(),
        });
        unkept
    }

    fn layer(&self, piece: PieceKey, id: LayerId) -> Option<&Layer> {
        let layers = self.looks.layers(piece);
        layers.iter().find(|layer| layer.id == id)
    }
}

/// One trial for each model of the folder, and for each of its variants. They last as long as it is
/// open: what is on the disk is for the library.
#[derive(Default)]
pub struct Trials {
    /// None is as it was kept.
    by_worn: HashMap<Of, Trial>,
    pub variants: Variants,
    /// The variants that another one has changed on the disk since something is tried on them. It is
    /// asked which of the two stays, and nothing is kept over them meanwhile.
    moved: HashMap<Of, Moved>,
    /// What is shown for as long as it is pointed at, in place of what the model wears.
    pointed: Option<Of>,
    now: Option<Now>,
    gesture: Option<Gesture>,
    /// The setting of the script that a hand is changing, from its first value to its last, and the key
    /// of the piece that it is of. None for one of the model itself.
    choosing: Option<(Option<SharedString>, String)>,
    /// Those that changed and were not [taken](Self::take_changed) since.
    changed: HashSet<Of>,
    /// What was kept last, if that is what is to be undone next.
    pub just_kept: Option<Of>,
}

impl Trials {
    /// Another model is shown, or the same one that was read again: its changes are put on it.
    pub fn show(&mut self, file: &SharedString, opened: &Arc<Opened>, tree: &Arc<Tree>) {
        // A hand goes on over what it changes, and so does what is pointed at: each model that a
        // setting gives comes here.
        match &self.now {
            Some(now) if now.file == *file => {
                if self.gesture.is_some() {
                    self.finish();
                }
            }
            _ => self.leave(),
        }
        let before = self.now.take();
        #[cfg(test)]
        let found = before.as_ref().map_or(0, |now| now.found);
        let (opened, tree) = (opened.clone(), tree.clone());
        self.now = Some(match before.filter(|now| now.is_as(&opened, &tree)) {
            // Another value of a setting: what is seen of its parts is found already.
            Some(now) => Now {
                opened,
                tree,
                ..now
            },
            None => Now {
                file: file.clone(),
                looks: opened.looks.clone(),
                opened,
                tree,
                hidden: Arc::default(),
                hidden_count: 0,
                seen: None,
                unkept: Arc::default(),
                kept: None,
                compared: None,
                #[cfg(test)]
                found,
            },
        });
        self.see();
    }

    /// No model is shown any more. What was done to it stays.
    pub fn leave(&mut self) {
        self.finish();
        self.pointed = None;
        self.now = None;
    }

    /// The folder is not open any more.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// What changed since the last time, whatever did it. A gesture that is under way is for later:
    /// it is one change, once it ends.
    pub fn take_changed(&mut self) -> Vec<Changed> {
        let is_going = self.gesture.is_some() || self.choosing.is_some();
        let on = self.worn().filter(|_| is_going);
        // What is tried came to be what the variant says, but for single pieces: there is nothing to ask.
        let mut moved = mem::take(&mut self.moved);
        moved.retain(|of, _| Some(of) == on.as_ref() || self.has_to_keep(of));
        self.moved = moved;
        let all = self.changed.iter().filter(|of| Some(*of) != on.as_ref());
        let all: Vec<Of> = all.cloned().collect();
        let taken = all.into_iter().filter_map(|of| {
            self.changed.remove(&of);
            let variant = self.variants.get(&of).cloned();
            // One that is not there any more is for who took it away.
            (variant.is_some() || of.variant.is_none()).then(|| Changed {
                changes: self.of(&of).cloned().unwrap_or_default(),
                is_unkept: self.is_unkept(&of),
                moved: self.moved.get(&of).cloned(),
                variant,
                of,
            })
        });
        taken.collect()
    }

    /// A hand is changing something: more than looking at it.
    pub fn is_held(&self) -> bool {
        self.choosing.is_some() || self.gesture.as_ref().is_some_and(|it| !it.is_tried)
    }

    /// A hand is changing a setting of the script.
    pub fn is_choosing(&self) -> bool {
        self.choosing.is_some()
    }

    /// The setting of the model that a hand is changing, by its name. One of a piece moves nothing of the
    /// rest.
    pub fn chosen_setting(&self) -> Option<&str> {
        let (piece, name) = self.choosing.as_ref()?;
        piece.is_none().then_some(name.as_str())
    }

    pub fn has_changed(&self) -> bool {
        !self.changed.is_empty()
    }

    /// What the model that is shown wears.
    pub fn worn(&self) -> Option<Of> {
        let now = self.now.as_ref()?;
        Some(self.variants.worn(&now.file))
    }

    /// What is seen of a model or of one of its variants, as far as it is known here. None when
    /// nothing is changed.
    pub fn of(&self, of: &Of) -> Option<&Changes> {
        let tried = self.by_worn.get(of).map(Trial::changes);
        tried.or_else(|| self.variants.kept(of))
    }

    /// Whether something is tried there that is not kept. What is only looked at is not.
    pub fn is_unkept(&self, of: &Of) -> bool {
        match self.gesture.as_ref().filter(|it| it.is_tried) {
            Some(gesture) if self.worn().as_ref() == Some(of) => gesture.before.is_unkept,
            _ => self.is_other(of),
        }
    }

    /// Whether the trial is not what is kept, whatever made it so.
    fn is_other(&self, of: &Of) -> bool {
        let Some(trial) = self.by_worn.get(of) else {
            return false;
        };
        match self.variants.kept(of) {
            Some(kept) => trial.changes() != kept,
            None => !trial.changes().is_empty(),
        }
    }

    /// Whether something is tried there that a variant can keep: more than the settings of single pieces.
    pub fn has_to_keep(&self, of: &Of) -> bool {
        if let Some(gesture) = self.gesture.as_ref().filter(|it| it.is_tried)
            && self.worn().as_ref() == Some(of)
        {
            return gesture.before.has_to_keep;
        }
        let tried = self.by_worn.get(of).map(Trial::changes);
        let Some(tried) = tried.filter(|tried| !tried.placed().is_empty()) else {
            return self.is_unkept(of);
        };
        let tried = tried.without_placed();
        match self.variants.kept(of) {
            Some(kept) => tried != *kept,
            None => !tried.is_empty(),
        }
    }

    /// Whether a variant is not the one that was tried on any more: it is not to be kept over.
    pub fn has_moved(&self, of: &Of) -> bool {
        self.moved.contains_key(of)
    }

    /// The variant that is worn, when it is asked whether it is taken as the disk has it.
    pub fn asked(&self) -> Option<&Arc<Variant>> {
        let worn = self.worn()?;
        let is_asked = self.has_moved(&worn) && self.has_to_keep(&worn);
        self.variants.get(&worn).filter(|_| is_asked)
    }

    /// What is worn is as the disk has it, in one step: undoing it gives back what was tried, which can
    /// then be kept over what was seen. What is tried on single pieces is not of the variant: it stays.
    pub fn take_the_disk(&mut self) {
        let kept = self.worn().and_then(|worn| self.variants.kept(&worn));
        let kept = kept.cloned().unwrap_or_default();
        self.in_one_step(|trial, _| {
            let kept = kept.with_placed(trial.changes().placed());
            trial.all_as(&kept);
        });
        if let Some(worn) = self.worn() {
            self.moved.remove(&worn);
        }
    }

    /// Something is tried on a variant that said something else then, unless it says it again.
    fn ask(&mut self, of: &Of, moved: Moved) {
        let number = self.variants.get(of).map(|variant| &variant.number);
        match number.is_some() && moved.0.as_ref() != number {
            true => self.moved.insert(of.clone(), moved),
            false => self.moved.remove(of),
        };
    }

    /// Whether something was done here on a model or on a variant: what the disk says of it does not
    /// replace that.
    pub fn is_used(&self, of: &Of) -> bool {
        let trial = self.by_worn.get(of);
        let is_held = self.is_held() && self.worn().as_ref() == Some(of);
        is_held
            || self.changed.contains(of)
            || trial.is_some_and(|it| it.can_undo() || it.can_redo())
    }

    /// All that is tried on the models that were looked at, once this variant is not kept any more.
    pub fn every_without(&self, kept: &Of) -> impl Iterator<Item = &Changes> {
        let all = self.by_worn.iter();
        let all = all.filter(move |(of, _)| *of != kept || self.has_to_keep(of));
        all.map(|(_, trial)| trial.changes())
    }

    /// All that is tried on the models that were looked at.
    pub fn all_tried(&self) -> impl Iterator<Item = &Changes> {
        self.by_worn.values().map(Trial::changes)
    }

    /// All that is kept and tried on a model.
    pub fn every(&self, file: &SharedString) -> impl Iterator<Item = &Changes> {
        let tried = self.by_worn.iter().filter(move |(of, _)| of.file == *file);
        let kept = self.variants.list(file).iter();
        let kept = kept.map(|variant| &variant.changes);
        kept.chain(tried.map(|(_, trial)| trial.changes()))
    }

    /// What was tried is this, in place of all that was done here. Without a history.
    pub fn put(&mut self, of: &Of, changes: Changes, moved: Option<Moved>) {
        if self.worn().as_ref() == Some(of) {
            self.gesture = None;
            self.choosing = None;
        }
        self.changed.remove(of);
        self.by_worn.insert(of.clone(), Trial::new(changes));
        self.moved.remove(of);
        if !self.is_other(of) {
            self.by_worn.remove(of);
        } else if let Some(moved) = moved.filter(|_| self.has_to_keep(of)) {
            self.ask(of, moved);
        }
        self.see();
    }

    /// The model wears another variant, or none. What was tried on the one before waits there.
    pub fn wear(&mut self, of: &Of) {
        self.finish();
        self.pointed = None;
        self.variants.wear(of);
        self.see();
    }

    /// The model is shown with this, as long as it is pointed at: nothing changes, and it goes back
    /// to what it wears.
    pub fn point_at(&mut self, of: Option<Of>) {
        // The list of the model before may still speak.
        let now = self.now.as_ref();
        let of = of.filter(|of| now.is_some_and(|now| now.file == of.file));
        if self.pointed != of {
            self.finish();
            self.pointed = of;
            self.see();
        }
    }

    /// These are the variants of a model now. What was done on those that did not change stays, and what
    /// they were is forgotten of the others, unless something is tried on them: it stays, and it is
    /// asked which of the two does, but for single pieces, which are of no variant. `stays` says which of
    /// those that are not among them are not gone.
    ///
    /// What was tried on those that are gone.
    pub fn read_again(
        &mut self,
        file: &SharedString,
        mut all: Vec<Arc<Variant>>,
        stays: impl Fn(&str) -> bool,
    ) -> Vec<Left> {
        let (mut moved, mut left) = (Vec::new(), Vec::new());
        for before in self.variants.list(file).to_vec() {
            let of = Of::on(file, &before);
            let now = all.iter().position(|it| it.file == before.file);
            let is_held = self.is_held() && self.worn().as_ref() == Some(&of);
            let is_tried = is_held || self.is_unkept(&of);
            match now {
                Some(now) if all[now].is_as(&before) => all[now] = before,
                Some(now)
                    if is_tried
                        && !is_held
                        && self
                            .of(&of)
                            .is_some_and(|it| it.without_placed() == all[now].changes) =>
                {
                    // The same on both sides: nothing is left to keep, nor to ask.
                    self.moved.remove(&of);
                    self.changed.insert(of);
                }
                Some(now) if is_tried && !is_held && !self.has_to_keep(&of) => {
                    // Only pieces are tried: the variant is seen as it is now, with them. The steps
                    // before would bring back what it was.
                    let tried = self
                        .of(&of)
                        .map(|it| all[now].changes.with_placed(it.placed()));
                    self.forget_all_of(&of);
                    let trial = tried.map(|tried| (of.clone(), Trial::new(tried)));
                    self.by_worn.extend(trial);
                    self.changed.insert(of);
                }
                Some(_) if is_tried => {
                    let from = self.moved.get(&of).cloned();
                    moved.push((of, from.unwrap_or(Moved(Some(before.number.clone())))));
                }
                None if is_tried && stays(&before.file) => all.push(before),
                None if is_tried => left.extend(self.leave_to_the_model(&of, before)),
                _ => self.forget_all_of(&of),
            }
        }
        self.variants.set(file, all);
        for (of, from) in moved {
            self.ask(&of, from);
        }
        self.see();
        left
    }

    /// What is tried there is given up. None when nothing is.
    pub fn throw(&mut self, of: &Of) -> Option<Thrown> {
        if self.worn().as_ref() == Some(of) {
            self.finish();
        }
        let moved = self.moved.get(of).cloned();
        let trial = self.by_worn.get(of).cloned()?;
        self.forget_all_of(of);
        self.see();
        Some(Thrown {
            of: of.clone(),
            trial,
            moved,
        })
    }

    /// The same is tried again, with its steps.
    pub fn bring(&mut self, thrown: Thrown) {
        let Thrown { of, trial, moved } = thrown;
        self.by_worn.insert(of.clone(), trial);
        if let Some(moved) = moved {
            self.ask(&of, moved);
        }
        self.changed.insert(of);
        self.see();
    }

    /// What was done on a variant is of no use any more.
    pub fn forget_all_of(&mut self, of: &Of) {
        if self.worn().as_ref() == Some(of) {
            // What is only looked at is given up.
            self.finish();
        }
        self.by_worn.remove(of);
        self.changed.remove(of);
        self.moved.remove(of);
    }

    /// The same for all that was done on a model: its files say something else now.
    pub fn forget_model(&mut self, file: &SharedString) {
        if self.worn().is_some_and(|worn| worn.file == *file) {
            self.finish();
        }
        self.by_worn.retain(|of, _| of.file != *file);
        self.changed.retain(|of| of.file != *file);
        self.moved.retain(|of, _| of.file != *file);
        self.see();
    }

    /// The variant is gone. What was tried on it is tried on its model, with its steps, unless something
    /// else is already.
    fn leave_to_the_model(&mut self, of: &Of, variant: Arc<Variant>) -> Option<Left> {
        if self.worn().as_ref() == Some(of) {
            // The hand that was on it has done what it did.
            self.finish();
        }
        let trial = self.by_worn.remove(of);
        let moved = self.moved.remove(of);
        self.forget_all_of(of);
        let trial = trial.filter(|trial| *trial.changes() != variant.changes)?;
        let changes = trial.changes().clone();
        let opened = Of::opened(&of.file);
        let is_brought = !self.is_other(&opened);
        if is_brought {
            self.by_worn.insert(opened.clone(), trial);
            self.changed.insert(opened);
        }
        Some(Left {
            variant,
            changes,
            moved,
            is_brought,
        })
    }

    /// What is seen on `from` was written in a variant, which is worn from now on. What was tried
    /// goes with it, and leaves `from` as it was. `changes` are those that were written: what was
    /// done since is on the variant, and so is what was tried on single pieces, which it does not keep:
    /// on `from`, and on the variant itself for the other pieces.
    pub fn keep(
        &mut self,
        from: &Of,
        changes: &Changes,
        kept: Arc<Variant>,
        before: Option<Arc<Variant>>,
    ) -> Step {
        if self.worn().as_ref() == Some(from) {
            self.finish();
        }
        let to = Of::on(&from.file, &kept);
        let trial = self.by_worn.remove(from);
        let trial = trial.unwrap_or_else(|| Trial::new(changes.clone()));
        let covered = self.by_worn.remove(&to);
        let own = own_pieces(covered.as_ref(), &trial);
        // Another one may change it before this is taken back.
        let number = self.variants.get(from).map(|it| it.number.clone());
        let moved = self.moved.remove(from);
        let moved = moved.or_else(|| Some(Moved(Some(number?))));
        self.moved.remove(&to);
        let has_more = trial.changes() != changes;
        let mut after = match has_more {
            true => trial.clone(),
            false => Trial::new(kept.changes.with_placed(changes.placed())),
        };
        for (key, tried) in own {
            after.bring_placed(&key, tried);
        }
        if has_more || *after.changes() != kept.changes {
            self.by_worn.insert(to.clone(), after);
        }
        let is_worn = self.variants.worn(&from.file) == *from;
        self.variants.put(&from.file, kept.clone());
        if is_worn {
            self.pointed = None;
            self.variants.wear(&to);
        }
        self.changed.extend([from.clone(), to]);
        self.see();
        Step {
            from: from.clone(),
            trial,
            kept,
            before,
            covered,
            moved,
        }
    }

    /// Another reading of a variant that is here, or one that came: what is tried on it stays.
    pub fn put_variant(&mut self, file: &SharedString, variant: Arc<Variant>) {
        self.variants.put(file, variant);
        self.see();
    }

    /// A variant goes, with what is tried on it. A model that wore it is as it was opened.
    pub fn take_out(&mut self, of: &Of) -> TakenOut {
        if self.worn().as_ref() == Some(of) {
            self.finish();
        }
        if self.pointed.as_ref() == Some(of) {
            self.pointed = None;
        }
        let is_worn = self.variants.worn(&of.file) == *of;
        let trial = self.by_worn.remove(of);
        let moved = self.moved.remove(of);
        self.changed.remove(of);
        self.variants.remove(of);
        self.see();
        TakenOut {
            trial,
            moved,
            is_worn,
        }
    }

    /// The same one again. It is worn if it was, unless another one is since.
    pub fn put_in(&mut self, file: &SharedString, variant: Arc<Variant>, out: TakenOut) {
        let of = Of::on(file, &variant);
        self.variants.put(file, variant);
        if let Some(trial) = out.trial {
            self.by_worn.insert(of.clone(), trial);
        }
        if let Some(moved) = out.moved {
            self.ask(&of, moved);
        }
        match out.is_worn && self.variants.worn(file).variant.is_none() {
            true => self.wear(&of),
            false => self.see(),
        }
    }

    /// Whether what was kept can be taken back: something else may be tried since where it would go.
    pub fn can_take_back(&self, step: &Step) -> bool {
        step.from == step.to() || !self.is_unkept(&step.from)
    }

    /// What was kept is not any more: it is tried again where it was, with what was done since.
    pub fn take_back(&mut self, step: Step) {
        let to = step.to();
        if self.worn().is_some_and(|worn| worn.file == to.file) {
            self.finish();
        }
        // What is tried on single pieces was left there: it goes back with the rest, as it is now. That of
        // the variant itself stays on it, as it is now too.
        let own = own_pieces(step.covered.as_ref(), &step.trial);
        let placed = self.of(&to).map(|now| now.placed().clone());
        let placed = placed.unwrap_or_default().into_iter();
        let (stays, placed): (BTreeMap<_, _>, BTreeMap<_, _>) =
            placed.partition(|(key, _)| own.contains_key(key));
        let is_since = self.has_to_keep(&to);
        let since = self.by_worn.remove(&to).filter(|_| is_since);
        let is_worn = self.variants.worn(&to.file) == to;
        match step.before {
            Some(before) => self.variants.put(&to.file, before),
            None => self.variants.remove(&to),
        }
        if let Some(mut covered) = step.covered {
            let mut all = covered.changes().placed().clone();
            all.retain(|key, _| !own.contains_key(key));
            all.extend(stays);
            let now = covered.changes().with_placed(&all);
            covered.all_as(&now);
            self.by_worn.insert(to.clone(), covered);
        }
        let trial = match since {
            Some(mut since) => {
                for key in own.keys() {
                    since.bring_placed(key, PieceTried::default());
                }
                since
            }
            None => {
                let mut trial = step.trial;
                let now = trial.changes().with_placed(&placed);
                trial.all_as(&now);
                trial
            }
        };
        self.by_worn.insert(step.from.clone(), trial);
        self.moved.remove(&to);
        if let Some(moved) = step.moved {
            self.ask(&step.from, moved);
        }
        if is_worn {
            self.pointed = None;
            self.variants.wear(&step.from);
        }
        self.changed.extend([step.from, to]);
        self.see();
    }

    /// What is seen of the model that is shown.
    pub fn seen(&self) -> Option<&Changes> {
        let now = self.now.as_ref()?;
        let worn = || self.variants.worn(&now.file);
        self.of(&self.pointed.clone().unwrap_or_else(worn))
    }

    /// What is seen says these settings of the script.
    pub fn choices(&self) -> Choices {
        let seen = self.seen();
        seen.map(|changes| changes.choices().clone())
            .unwrap_or_default()
    }

    /// What is seen says this of single pieces, by their keys.
    pub fn placed(&self) -> BTreeMap<String, PieceTried> {
        let seen = self.seen();
        seen.map(|changes| changes.placed().clone())
            .unwrap_or_default()
    }

    /// The same of one piece.
    pub fn placed_on(&self, key: &str) -> PieceTried {
        let said = self.seen().and_then(|changes| changes.placed().get(key));
        said.cloned().unwrap_or_default()
    }

    /// What a control says of a setting of the script. All of a gesture is one step of the trial.
    pub fn choose(&mut self, settings: &[Chosen], name: &str, value: Value, is_done: bool) {
        self.choose_in(None, name, is_done, |trial| {
            kassets_script::choose(trial, settings, name, value);
        });
    }

    /// The same of a setting of one piece, by its key: `given` is what it is made with when none of its
    /// settings is tried, and `is_known` whether it is so now: otherwise the value stays, whatever it is.
    pub fn choose_placed(
        &mut self,
        (key, given, is_known): (&SharedString, &MadeWith, bool),
        name: &str,
        value: Value,
        is_done: bool,
    ) {
        self.choose_in(Some(key), name, is_done, |trial| {
            match is_known {
                true => kassets_script::choose_placed(trial, key, given, name, value),
                false => kassets_script::put_placed(trial, key, &given.settings, name, value),
            };
        });
    }

    /// Whether something can be tried on a piece, by its key: so many can be at once.
    pub fn has_room_for(&self, key: &str) -> bool {
        let changes = self.worn_changes();
        changes.is_none_or(|changes| changes.has_room_for(key))
    }

    /// A gesture on a setting, of the model or of a piece.
    fn choose_in(
        &mut self,
        piece: Option<&SharedString>,
        name: &str,
        is_done: bool,
        choose: impl FnOnce(&mut Trial),
    ) {
        let is_it = |(of, on): &(Option<SharedString>, String)| of.as_ref() == piece && on == name;
        if !self.choosing.as_ref().is_some_and(is_it) {
            self.finish();
            let Some((trial, _)) = self.trial() else {
                return;
            };
            trial.begin();
            self.choosing = Some((piece.cloned(), name.to_owned()));
        }
        if let Some((trial, _)) = self.trial() {
            choose(trial);
        }
        self.look();
        if is_done {
            self.finish();
        }
    }

    /// Every setting that the script has is as it says, in one step.
    pub fn all_as_written(&mut self, settings: &[Chosen]) {
        self.in_one_step(|trial, _| {
            for chosen in settings {
                trial.choose(&chosen.setting.name, None, &[]);
            }
        });
    }

    /// A piece is as the assembly places it, in one step. It may not be there any more.
    pub fn as_placed(&mut self, key: &str) {
        self.in_one_step(|trial, _| trial.leave_placed(key));
    }

    /// The same of several.
    pub fn leave_pieces(&mut self, keys: &[String]) {
        self.in_one_step(|trial, _| {
            for key in keys {
                trial.leave_placed(key);
            }
        });
    }

    /// Tries another variant on a piece, or leaves that of the assembly, in one step.
    pub fn wear_placed(&mut self, key: &str, variant: TriedVariant) {
        self.in_one_step(|trial, _| trial.wear_placed(key, variant));
    }

    /// Takes away what is said of one setting of a piece, in one step.
    pub fn forget_placed(&mut self, key: &str, name: &str) {
        self.in_one_step(|trial, _| trial.choose_placed(key, name, None, &[]));
    }

    /// Takes away what is said of one setting, which the script may not have any more, in one step.
    pub fn forget_setting(&mut self, name: &str) {
        self.in_one_step(|trial, _| trial.choose(name, None, &[]));
    }

    /// Gives several settings of the script their values, or none for the script to say them, in one
    /// step.
    pub fn choose_all(
        &mut self,
        settings: &[Chosen],
        said: impl Iterator<Item = (String, Option<Value>)>,
    ) {
        let order = settings.iter().map(|it| it.setting.name.as_str());
        let order: Vec<&str> = order.collect();
        self.in_one_step(|trial, _| {
            for (name, value) in said {
                trial.choose(&name, value, &order);
            }
        });
    }

    /// What a model looks like with some changes, if it is the one that is shown.
    pub fn looks_with(&self, file: &SharedString, changes: Option<&Changes>) -> Option<Looks> {
        let now = self.now.as_ref().filter(|now| now.file == *file)?;
        let places = &now.opened.places;
        Some(places.looks(changes.unwrap_or(&Changes::default())))
    }

    /// The changes whose part the model that is shown does not have. A zone that it was not given yet is
    /// not one of them.
    pub fn waiting(&self) -> Vec<Target> {
        let Some(now) = &self.now else {
            return Vec::new();
        };
        let waiting = now.looks.waiting().iter();
        let waiting = waiting.filter(|place| {
            !matches!(place, Target::Zone { .. }) || now.opened.zones.contains(*place)
        });
        let mut waiting: Vec<Target> = waiting.cloned().collect();
        // So does what is tried on a piece that is not there.
        let pieces = self
            .seen()
            .into_iter()
            .flat_map(|seen| seen.placed().keys());
        let pieces = pieces.cloned().map(Target::Object);
        let gone = pieces.filter(|piece| !now.opened.places.has(piece) && !waiting.contains(piece));
        let gone: Vec<Target> = gone.collect();
        waiting.extend(gone);
        waiting
    }

    /// Makes a zone of the model that is shown, changes what makes it, or takes it away with all that is
    /// set on it, in one step.
    pub fn put_zone(&mut self, zone: &Target, steps: Option<Steps>) {
        self.in_one_step(|trial, _| trial.put_zone(zone.clone(), steps));
    }

    pub fn rename_zone(&mut self, zone: &Target, name: &str) {
        self.in_one_step(|trial, _| trial.rename_zone(zone, name));
    }

    /// The changes of what the model that is shown wears, unless there are none.
    fn worn_changes(&self) -> Option<&Changes> {
        self.of(&self.worn()?)
    }

    /// What makes a zone of the model that is shown.
    pub fn steps_of(&self, zone: &Target) -> Option<Steps> {
        self.worn_changes()?.zone(zone).cloned()
    }

    /// The names of the zones of an object, and how many zones the whole model has.
    pub fn zones_of(&self, object: &str) -> (Vec<String>, usize) {
        let zones = self.worn_changes().into_iter().flat_map(Changes::zones);
        let zones: Vec<&Target> = zones.map(|(zone, _)| zone).collect();
        let named = zones.iter().filter_map(|zone| match zone {
            Target::Zone { object: on, zone } if on == object => Some(zone.clone()),
            _ => None,
        });
        (named.collect(), zones.len())
    }

    /// What the model looks like without one of its zones, which is being corrected.
    pub fn looks_without(&self, zone: &Target) -> Option<Arc<Looks>> {
        let mut changes = self.worn_changes()?.clone();
        let mut settings = changes.get(zone);
        settings.hidden = true;
        changes.put(zone.clone(), settings);
        let places = &self.now.as_ref()?.opened.places;
        Some(Arc::new(places.looks(&changes)))
    }

    /// What the model that is shown looks like now.
    pub fn looks(&self) -> Option<&Arc<Looks>> {
        self.now.as_ref().map(|now| &now.looks)
    }

    /// What [`Self::values`], [`Self::wearing`] and [`Self::stack`] find what they say from.
    pub fn seen_as(&self) -> Option<SeenAs> {
        self.now.as_ref().map(|now| SeenAs {
            file: now.file.clone(),
            opened: now.opened.clone(),
            looks: now.looks.clone(),
        })
    }

    /// What it looked like when it was opened.
    pub fn as_opened(&self) -> Option<&Arc<Looks>> {
        self.now.as_ref().map(|now| &now.opened.looks)
    }

    /// How many times the looks of all the parts of the model that is shown were found, or compared.
    #[cfg(test)]
    pub fn found(&self) -> usize {
        self.now.as_ref().map_or(0, |now| now.found)
    }

    /// The rows nothing is seen of.
    pub fn hidden(&self) -> Arc<HashSet<usize>> {
        let now = self.now.as_ref();
        now.map(|now| now.hidden.clone()).unwrap_or_default()
    }

    /// How many pieces are hidden.
    pub fn hidden_count(&self) -> usize {
        self.now.as_ref().map_or(0, |now| now.hidden_count)
    }

    /// What of the model that is shown is not kept. What is only looked at is not.
    pub fn unkept(&self) -> Arc<Unkept> {
        let now = self.now.as_ref();
        now.map(|now| now.unkept.clone()).unwrap_or_default()
    }

    /// How much of `tried` is not kept there, as the foot of the panel says it. The parts of a model
    /// that is not shown are not known: they are said without their number. None when there is
    /// nothing to count.
    pub fn counted(&self, of: &Of, tried: &Changes) -> Option<String> {
        self.counted_all(&[(of, tried)])
    }

    /// The same for several of a model, its variants and itself: what is not kept on each, added up.
    pub fn counted_all(&self, all: &[(&Of, &Changes)]) -> Option<String> {
        let mut sum = Unkept::default();
        let mut is_unknown = false;
        for (of, tried) in all {
            let (unkept, has_unknown) = self.unkept_on(of, tried);
            is_unknown |= has_unknown;
            sum.count += unkept.count;
            sum.settings.extend(unkept.settings);
            sum.pieces.extend(unkept.pieces);
        }
        let parts = is_unknown.then(|| "some parts".to_owned());
        let all: Vec<String> = parts.into_iter().chain(sum.counted()).collect();
        (!all.is_empty()).then(|| all.join(", "))
    }

    /// What is not kept on one of a model, and whether some of its parts cannot be counted.
    fn unkept_on(&self, of: &Of, tried: &Changes) -> (Unkept, bool) {
        if self.worn().as_ref() == Some(of) {
            return (Unkept::clone(&self.unkept()), false);
        }
        let none = Changes::default();
        let kept = self.variants.kept(of).unwrap_or(&none);
        let is_same = kept.iter().eq(tried.iter()) && kept.layered().eq(tried.layered());
        let mut settings = Unkept {
            settings: other_settings(kept.choices(), tried.choices()),
            ..Unkept::default()
        };
        // Of no model that is shown: its rows are not known.
        Tree::default().say_tried(tried.placed(), &mut settings);
        (settings, !is_same)
    }

    /// The changes of what the model that is shown wears.
    #[cfg(test)]
    pub fn changes(&self) -> Changes {
        let worn = self.worn();
        let changes = worn.and_then(|worn| self.of(&worn).cloned());
        changes.unwrap_or_default()
    }

    pub fn history(&self) -> History {
        let Some(worn) = self.worn() else {
            return History::default();
        };
        // What is tried is no change yet.
        if let Some(gesture) = self.gesture.as_ref().filter(|it| it.is_tried) {
            return gesture.before;
        }
        let trial = self.by_worn.get(&worn);
        History {
            // A gesture that is under way is a step once it ends, which undoing does first.
            can_undo: trial.is_some_and(Trial::can_undo)
                || self.gesture.is_some()
                || self.choosing.is_some(),
            can_redo: trial.is_some_and(Trial::can_redo),
            is_changed: self.of(&worn).is_some_and(|changes| !changes.is_empty()),
            is_unkept: self.is_unkept(&worn),
            has_to_keep: self.has_to_keep(&worn),
        }
    }

    /// Whether something is looked at, and not done.
    pub fn is_trying(&self) -> bool {
        self.gesture.as_ref().is_some_and(|it| it.is_tried)
    }

    /// Notes a gesture on the text of the places given by hand: one step among those of the changes, or
    /// more of the last one when it `goes_on`. The text is a draft, as that of a script.
    pub fn place(&mut self, was: &Arc<str>, is: &Arc<str>, goes_on: bool) {
        self.finish();
        if let Some((trial, _)) = self.trial() {
            trial.place(was, is, goes_on);
        }
        // Nothing of it is a change to keep, but it was done after all that the library did.
        let worn = self.worn();
        self.changed.extend(worn);
    }

    /// What is tried on a piece is kept in that text, and is not tried any more: both are one step.
    pub fn keep_placed(&mut self, key: &str, was: &Arc<str>, is: &Arc<str>) {
        self.finish();
        if let Some((trial, _)) = self.trial() {
            trial.keep_placed(key, was, is);
        }
        self.look();
    }

    /// The text that the next step this way gives to the places, once what is under way is ended.
    pub fn text_after(&self, way: Way) -> Option<Arc<str>> {
        let trial = self.by_worn.get(&self.worn()?)?;
        trial.text_after(way == Way::Undo).cloned()
    }

    /// Notes what another tool wrote in the file of the places meanwhile: see [`Trial::join`].
    pub fn join(&mut self, texts: [&Arc<str>; 2], files: [&Arc<str>; 2], kept: &[String]) {
        if let Some(trial) = self.worn().and_then(|worn| self.by_worn.get_mut(&worn)) {
            trial.join(texts, files, kept);
        }
    }

    /// The text that the last step gave to the places, and the file that it is over when it is
    /// [an older one](Trial::over).
    pub fn given_text(&self) -> Option<(Arc<str>, Option<Arc<str>>)> {
        let trial = self.by_worn.get(&self.worn()?)?;
        Some((trial.text()?.clone(), trial.over().cloned()))
    }

    /// The text of the places is this one, whatever made it so.
    pub fn follow_text(&mut self, now: &Arc<str>) {
        if let Some(trial) = self.worn().and_then(|worn| self.by_worn.get_mut(&worn)) {
            trial.follow_text(now);
        }
    }

    /// See [`Trial::written_as`].
    pub fn written_as(&mut self, now: &Arc<str>) {
        if let Some(trial) = self.worn().and_then(|worn| self.by_worn.get_mut(&worn)) {
            trial.written_as(now);
        }
    }

    /// Takes the last step back, or does it again. A gesture that is under way is ended first: it
    /// is then the last one. The pieces that do not look the same, or none when there was no step.
    pub fn travel(&mut self, way: Way) -> Option<Vec<PieceKey>> {
        self.finish();
        let before = self.now.as_ref()?.looks.clone();
        let (trial, _) = self.trial()?;
        let is_done = match way {
            Way::Undo => trial.undo(),
            Way::Redo => trial.redo(),
        };
        if !is_done {
            return None;
        }
        self.look();
        let now = self.now.as_ref()?;
        Some(now.opened.places.changed(&before, &now.looks))
    }

    /// Puts one setting of some places back as the model says it, in one step. The one of a layer is
    /// left to what is under it.
    pub fn put_back(&mut self, targets: &[Target], on: Option<LayerId>, setting: Setting) {
        self.in_one_step(|trial, now| {
            let places = &now.opened.places;
            match on {
                Some(id) => {
                    let change = LayerChange::Setting(setting.as_opened());
                    trial.change_layer(places, targets, id, &change);
                }
                None => trial.put_back(places, targets, setting),
            }
        });
    }

    /// Puts a layer over all that these places have, in one step. None when one of them has as many
    /// as are drawn.
    pub fn add_layer(&mut self, targets: &[Target], pieces: &[PieceKey]) -> Option<LayerId> {
        let mut added = None;
        self.in_one_step(|trial, now| {
            let layers = || pieces.iter().map(|piece| now.looks.layers(*piece));
            if layers().any(|layers| layers.len() >= MOST_LAYERS) {
                return;
            }
            let names: HashSet<&str> = layers().flatten().map(|it| it.name.as_ref()).collect();
            let mut free = (1..=names.len() + 1).map(|number| format!("Layer {number}"));
            let name = free.find(|name| !names.contains(name.as_str()));
            added = trial.add_layer(&now.opened.places, targets, &name.unwrap_or_default());
        });
        added
    }

    pub fn remove_layer(&mut self, targets: &[Target], id: LayerId) {
        self.in_one_step(|trial, now| trial.remove_layer(&now.opened.places, targets, id));
    }

    /// Puts a layer just over another one, or under all of them.
    pub fn move_layer(&mut self, targets: &[Target], id: LayerId, over: Option<LayerId>) {
        self.in_one_step(|trial, now| trial.move_layer(&now.opened.places, targets, id, over));
    }

    pub fn rename_layer(&mut self, id: LayerId, name: &str) {
        self.in_one_step(|trial, _| trial.rename_layer(id, name));
    }

    pub fn hide_layer(&mut self, targets: &[Target], id: LayerId, is_hidden: bool) {
        let change = LayerChange::Hidden(is_hidden);
        self.in_one_step(|trial, now| {
            trial.change_layer(&now.opened.places, targets, id, &change);
        });
    }

    /// Takes back all that is not kept, in one step.
    pub fn all_as_kept(&mut self) {
        let kept = self.worn().and_then(|worn| self.variants.kept(&worn));
        let kept = kept.cloned().unwrap_or_default();
        self.in_one_step(|trial, _| trial.all_as(&kept));
    }

    fn in_one_step(&mut self, change: impl FnOnce(&mut Trial, &Now)) {
        self.finish();
        let Some((trial, now)) = self.trial() else {
            return;
        };
        trial.begin();
        change(trial, now);
        self.finish();
        self.look();
    }

    /// What the settings are over these pieces, of their material or of one of their layers. None
    /// without any.
    pub fn values(&self, pieces: &[PieceKey], on: Option<LayerId>) -> Option<Values> {
        let now = self.now.as_ref()?;
        let held = pieces.iter().filter_map(|piece| now.held(*piece, on));
        let held: Vec<Held> = held.collect();
        let all = || held.iter();
        let worn = all().filter(|it| it.look.texture.is_some());
        let pattern = patterns(worn.map(|it| it.look.pattern), as_was_within(&now.file));
        let layer = |id| {
            let layers = pieces.iter().filter_map(|piece| now.layer(*piece, id));
            let layers: Vec<&Layer> = layers.collect();
            let strength = |layer: &&Layer| (Given::new(layer.strength, false), None);
            Some(LayerValues {
                strength: Shown {
                    opened: None,
                    ..over(layers.iter().map(strength))?
                },
                mask: alike(layers.iter().map(|layer| layer.mask)),
            })
        };
        Some(Values {
            pattern: pattern.map(|shown| Shown {
                is_changed: all().any(|it| it.look.pattern != it.given.pattern),
                ..shown
            }),
            tint: over(all().map(|Held { own, look, given }| {
                // The colour of a texture is a picture too.
                let own = under(own.tint, look, Role::Colour);
                (own.given(given.tint), look.tint)
            }))?,
            roughness: over(all().map(|Held { own, look, given }| {
                let own = under(own.roughness, look, Role::Roughness);
                (own.given(given.roughness), look.roughness)
            }))?,
            metallic: over(all().map(|Held { own, look, given }| {
                let own = under(own.metallic, look, Role::Metallic);
                (own.given(given.metallic), look.metallic)
            }))?,
            layer: on.and_then(layer),
            is_hidden: pieces.iter().all(|piece| now.looks.of(*piece).hidden),
        })
    }

    /// The textures of these pieces, or of one of their layers. None without any.
    pub fn wearing(&self, pieces: &[PieceKey], on: Option<LayerId>) -> Option<Wearing> {
        let now = self.now.as_ref()?;
        let held = pieces.iter().filter_map(|piece| now.held(*piece, on));
        Wearing::over(held.map(Held::textures))
    }

    /// The layers over these pieces, which are all that is in these places.
    pub fn stack(&self, targets: &[Target], pieces: &[PieceKey]) -> Stack {
        let Some(now) = &self.now else {
            return Stack::default();
        };
        let looks = &now.looks;
        let shared = now.opened.places.shared_layers(looks, targets);
        let row = |id: &LayerId| {
            let layers = pieces.iter().filter_map(|piece| now.layer(*piece, *id));
            let layers: Vec<&Layer> = layers.collect();
            let first = layers.first()?;
            let swatches = layers.iter().map(|layer| {
                let look = said_by(&layer.settings);
                Swatch {
                    tint: look.tint,
                    texture: look.texture.map(Texture::Worn),
                }
            });
            let is_computed = |layer: &&Layer| matches!(layer.mask, Mask::Edges | Mask::Hollows);
            let has_texture = |layer: &&Layer| said_by(&layer.settings).texture.is_some();
            Some(Row {
                id: *id,
                name: named(&first.name),
                strength: alike(layers.iter().map(|layer| layer.strength)),
                is_hidden: layers.iter().all(|layer| layer.settings.hidden),
                is_slow: layers.iter().any(|it| is_computed(it) || has_texture(it)),
                swatch: alike(swatches).unwrap_or_default(),
            })
        };
        let layers = || pieces.iter().map(|piece| looks.layers(*piece));
        let all: HashSet<LayerId> = layers().flatten().map(|layer| layer.id).collect();
        let too_many = looks.too_many_layers().into_iter();
        let left_out = too_many.filter(|(piece, _)| pieces.contains(piece));
        let held = pieces.iter().filter_map(|piece| now.held(*piece, None));
        let under = held.map(|Held { own, look, .. }| {
            let texture = look.texture.map(Texture::Worn);
            let texture = texture.or_else(|| own.texture.map(Texture::Own));
            let has_none = texture.is_none();
            Swatch {
                tint: look.tint.or_else(|| has_none.then_some(own.tint.value)),
                texture,
            }
        });
        Stack {
            rows: shared.iter().rev().filter_map(row).collect(),
            others: all.len() - shared.len(),
            is_full: layers().any(|layers| layers.len() >= MOST_LAYERS),
            left_out: left_out.map(|(_, count)| count).max().unwrap_or_default(),
            under: alike(under).unwrap_or_default(),
        }
    }

    /// What a control says. It is on the model at the next [`Self::settle`]; what is done is one step
    /// of the trial, on the `targets` of its beginning. `on` is the layer it changes there.
    pub fn change(
        &mut self,
        change: Change,
        on: Option<LayerId>,
        targets: impl FnOnce() -> Vec<Target>,
    ) {
        let (what, is_done, is_tried) = match change {
            Change::Tried(setting) => (What::One(setting), false, true),
            Change::Going(setting) => (What::One(setting), false, false),
            Change::Done(setting) => (What::One(setting), true, false),
            Change::TriedLook(look) => (What::Look(look), false, true),
            Change::DoneLook(look) => (What::Look(look), true, false),
            Change::GivenUp => return self.give_up(),
        };
        let kind = match &what {
            What::One(setting) => Some(kind(setting)),
            What::Look(_) => None,
        };
        let is_another = |it: &Gesture| it.kind != kind || it.on != on;
        if self.gesture.as_ref().is_some_and(is_another) {
            self.finish();
        }
        match &mut self.gesture {
            Some(gesture) => {
                gesture.said = Some(what);
                gesture.is_tried &= is_tried;
            }
            None => {
                let before = self.history();
                let targets = targets();
                if targets.is_empty() || self.trial().is_none() {
                    return;
                }
                self.gesture = Some(Gesture {
                    targets,
                    on,
                    said: Some(what),
                    kind,
                    is_tried,
                    before,
                });
                if let Some((trial, _)) = self.trial() {
                    trial.begin();
                }
            }
        }
        if is_done {
            self.finish();
        }
    }

    /// Puts on the model what the hand said last. Once for each image, however often it speaks.
    pub fn settle(&mut self) {
        let Some(gesture) = &mut self.gesture else {
            return;
        };
        let Some(what) = gesture.said.take() else {
            return;
        };
        let (targets, on) = (mem::take(&mut gesture.targets), gesture.on);
        if let Some((trial, now)) = self.trial() {
            let places = &now.opened.places;
            match (on, what) {
                (_, What::Look(look)) => trial.dress(places, &targets, &look),
                (Some(id), What::One(change)) => trial.change_layer(places, &targets, id, &change),
                (None, What::One(LayerChange::Setting(setting))) => {
                    trial.set(places, &targets, setting);
                }
                // A material has nothing else.
                (None, What::One(_)) => {}
            }
        }
        if let Some(gesture) = &mut self.gesture {
            gesture.targets = targets;
        }
        self.look();
    }

    /// Puts a look on some places, in one step.
    pub fn dress(&mut self, targets: &[Target], look: &Appearance) {
        self.in_one_step(|trial, now| trial.dress(&now.opened.places, targets, look));
    }

    /// Hides some places, or shows their pieces again when all of them are hidden.
    pub fn turn(&mut self, targets: &[Target], pieces: &[PieceKey]) {
        self.in_one_step(|trial, now| {
            if pieces.iter().any(|piece| !now.looks.of(*piece).hidden) {
                trial.hide(&now.opened.places, targets, true);
            } else {
                show(trial, now, pieces);
            }
        });
    }

    /// Shows all that is hidden.
    pub fn show_all(&mut self) {
        self.in_one_step(|trial, now| {
            let hidden = hidden(trial.changes());
            trial.hide(&now.opened.places, &hidden, false);
        });
    }

    fn give_up(&mut self) {
        let Some(gesture) = self.gesture.take() else {
            return;
        };
        if let Some((trial, _)) = self.trial() {
            trial.give_up();
        }
        if gesture.is_tried {
            self.see();
        } else {
            self.look();
        }
    }

    /// The one place where a gesture ends, whatever it was: there is one more step in the trial, if
    /// it changed something. Nothing is left of what was only tried.
    pub fn finish(&mut self) {
        if self.gesture.as_ref().is_some_and(|it| it.is_tried) {
            return self.give_up();
        }
        self.settle();
        self.gesture = None;
        self.choosing = None;
        if let Some((trial, _)) = self.trial() {
            trial.end();
        }
    }

    /// The trial of what the model that is shown wears.
    fn trial(&mut self) -> Option<(&mut Trial, &Now)> {
        let now = self.now.as_ref()?;
        let worn = self.variants.worn(&now.file);
        let kept = self.variants.kept(&worn);
        let trial = self.by_worn.entry(worn);
        let trial = trial.or_insert_with(|| Trial::new(kept.cloned().unwrap_or_default()));
        Some((trial, now))
    }

    /// The model that is shown was changed. What is only tried is no change.
    fn look(&mut self) {
        let is_trying = self.is_trying();
        if let Some(worn) = self.worn().filter(|_| !is_trying) {
            self.changed.insert(worn);
        }
        self.see();
    }

    /// Finds what the model looks like from its changes, unless it is known for all that they say of its
    /// parts: this is the one place where it is judged.
    fn see(&mut self) {
        // What is only looked at changes nothing of what is kept.
        let is_worn_seen = self.pointed.is_none() && !self.is_trying();
        let Some(now) = &mut self.now else { return };
        let worn = self.variants.worn(&now.file);
        let of = self.pointed.clone().unwrap_or_else(|| worn.clone());
        let tried = self.by_worn.get(&of).map(Trial::changes);
        let changes = tried.or_else(|| self.variants.kept(&of));
        match changes.filter(|changes| !changes.looks_as(&Changes::default())) {
            Some(changes) if now.seen.as_ref().is_some_and(|it| it.looks_as(changes)) => {}
            Some(changes) => {
                let looks = now.opened.places.looks(changes);
                let (rows, count) = now.tree.hidden(|piece| looks.of(piece).hidden);
                now.looks = Arc::new(looks);
                now.hidden = Arc::new(rows);
                now.hidden_count = count.saturating_sub(now.opened.hidden.1);
                now.seen = Some(changes.clone());
                #[cfg(test)]
                {
                    now.found += 1;
                }
            }
            None => {
                now.looks = now.opened.looks.clone();
                now.hidden = now.opened.hidden.0.clone();
                now.hidden_count = 0;
                now.seen = None;
            }
        }
        if is_worn_seen {
            let tried = self.by_worn.get(&worn).map(Trial::changes);
            now.compare(tried, self.variants.kept(&worn));
        }
    }
}

/// What was tried on the pieces of a variant that something was kept over, but for those that `over`, which
/// was tried elsewhere, has too.
fn own_pieces(covered: Option<&Trial>, over: &Trial) -> BTreeMap<String, PieceTried> {
    let all = covered.into_iter().flat_map(|it| it.changes().placed());
    let own = all.filter(|(key, _)| !over.changes().placed().contains_key(*key));
    own.map(|(key, tried)| (key.clone(), tried.clone()))
        .collect()
}

/// The names of the settings of a script that do not say the same, or that only one of them says.
fn other_settings(before: &Choices, now: &Choices) -> Vec<SharedString> {
    let changed = now
        .iter()
        .filter(|(name, it)| before.get(name) != Some(*it));
    let gone = before.iter().filter(|(name, _)| now.get(name).is_none());
    let all = changed.chain(gone).map(|(name, _)| name.to_owned().into());
    all.collect()
}

/// What the model says of a setting, under the texture that is worn over it: the picture it has for
/// it comes before the number of the material.
fn under<T>(own: Given<T>, look: &Look, role: Role) -> Given<T> {
    let has_picture = |worn: &Worn| worn.map(role).is_some();
    let is_covered = look.texture.as_ref().is_some_and(has_picture);
    Given {
        word: if is_covered { Some(PICTURE) } else { own.word },
        ..own
    }
}

/// The settings that have a value.
fn said_by(settings: &Settings) -> Look {
    Look {
        texture: settings.texture.clone().and_then(Said::value),
        pattern: settings.pattern.and_then(Said::value),
        tint: settings.tint.and_then(Said::value),
        roughness: settings.roughness.and_then(Said::value),
        metallic: settings.metallic.and_then(Said::value),
        hidden: settings.hidden,
        ..Look::default()
    }
}

/// Which control something comes from, whatever it says.
fn kind(change: &LayerChange) -> LayerChange {
    match change {
        LayerChange::Setting(setting) => LayerChange::Setting(setting.as_opened()),
        LayerChange::Strength(_) => LayerChange::Strength(nearest(0.0)),
        LayerChange::Mask(_) => LayerChange::Mask(Mask::Everywhere),
        LayerChange::Hidden(_) => LayerChange::Hidden(false),
    }
}

/// The one they all are.
fn alike<T: PartialEq>(mut all: impl Iterator<Item = T>) -> Option<T> {
    let first = all.next()?;
    all.all(|it| it == first).then_some(first)
}

/// A name may be missing from a file that was written by hand.
fn named(name: &str) -> SharedString {
    match name.trim() {
        "" => "Layer".into(),
        name => shown(name).into(),
    }
}

/// The places that are said to be hidden.
fn hidden(changes: &Changes) -> Vec<Target> {
    let hidden = changes.iter().filter(|(_, settings)| settings.hidden);
    hidden.map(|(target, _)| target.clone()).collect()
}

/// Shows these pieces, and nothing else: of what was hidden around them, the rest stays hidden.
fn show(trial: &mut Trial, now: &Now, pieces: &[PieceKey]) {
    let places = &now.opened.places;
    let rows = now.tree.places();
    // A zone is only seen with what it is on.
    let under = pieces
        .iter()
        .filter_map(|piece| now.tree.under_zone(*piece));
    let wanted: HashSet<PieceKey> = pieces.iter().copied().chain(under).collect();
    let piece = |row: usize| now.tree.get(row).and_then(|part| part.piece);
    let is_wanted = |row: &usize| piece(*row).is_some_and(|it| wanted.contains(&it));
    let mut around = HashSet::new();
    let mut shown = Vec::new();
    for target in hidden(trial.changes()) {
        let inside = now.tree.inside(&target, rows);
        if inside.iter().any(is_wanted) {
            around.extend(inside.into_iter().filter(|row| !is_wanted(row)));
            shown.push(target);
        }
    }
    trial.hide(places, &shown, false);
    let looks = places.looks(trial.changes());
    let left = around.into_iter().filter_map(|row| now.tree.get(row));
    let left = left.filter(|part| part.piece.is_some_and(|it| !looks.of(it).hidden));
    let left: Vec<Target> = left.map(|part| part.target.clone()).collect();
    trial.hide(places, &left, true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_inside_the_model_has_a_name() {
        let names = ["", "fabric_basecolor", "wood.001"].map(name_inside);
        assert_eq!(names, ["In the model", "fabric", "wood.001"]);
    }
}
