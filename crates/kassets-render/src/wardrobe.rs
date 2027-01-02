//! The textures worn in place of those of a model. They are read, decoded and sent to the card by
//! threads of their own, and shared by all that wear them.
//!
//! What a scene is drawn with is a group of its material and of these pictures, in the places of the
//! ones they replace: a piece that wears one costs no more pictures to the shader than another. The
//! layers over it are in `layers.rs`, and their masks in `near.rs`: they are made ready here too.

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use kassets_core::changes::{LayerLook, Looks, TextureFile, Worn};
use kassets_core::folder::FolderError;
use kassets_core::model::{Channel, Wrap};
use kassets_core::solids::grouped;
use kassets_core::{Folder, Limits, Role};

use crate::gpu::with_memory;
use crate::layers::{Drawn, Layered, Set, Slices, Stack, is_near};
use crate::loader::spawn;
use crate::near::{self, Slot};
use crate::pixels::{self, Header, Kind, Pixels};
use crate::prepared::{COLOR, FLAT_NORMAL, METALLIC, NORMAL, OCCLUSION, ROUGHNESS, WHITE, WornMap};
use crate::renderer::Common;
use crate::scene::{Piece, Shape, material, send_slices};
use crate::sending::{Steps, Stop, wait};
use crate::{Error, Scene, Uploader};

/// Each may hold a picture of the largest size.
const READERS: usize = 2;

/// The pictures of a texture that are drawn, their places in the shader, and what they hold.
const DRAWN: [(Role, usize, Kind); 5] = [
    (Role::Colour, COLOR, Kind::Color),
    (Role::Metallic, METALLIC, Kind::Plain),
    (Role::Roughness, ROUGHNESS, Kind::Plain),
    (Role::Normal, NORMAL, Kind::Plain),
    (Role::Occlusion, OCCLUSION, Kind::Plain),
];

/// Reads the textures of the changes and puts them on a [`Scene`]. One serves all the scenes of a
/// [`Renderer`](crate::Renderer), one after the other. Dropping it waits for nothing.
///
/// It reads the files it is given, those said to be from elsewhere too: whether they may be read is
/// asked by its caller, before.
pub struct Wardrobe {
    shared: Arc<Shared>,
}

/// What became of the textures of a scene.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dressed {
    /// Something is not as it was, and has to be drawn again.
    pub is_changed: bool,
    /// Some are on their way. What waits for them is drawn as it was, and the scene has to be
    /// dressed again once the wardrobe has woken its owner.
    pub is_waiting: bool,
    /// The pictures that cannot be worn, by their paths. A part that asks for one of them is as
    /// opened, and a layer is not there.
    pub wrong: Vec<Wrong>,
    /// Why some layers are not there, when no picture is the reason. The others are.
    pub missing: Vec<String>,
}

/// A picture that cannot be worn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wrong {
    pub file: TextureFile,
    pub why: String,
}

/// A material under a texture, ready to be drawn.
pub(crate) struct Outfit {
    material: usize,
    worn: Worn,
    maps: Vec<WornCloth>,
    pub values: wgpu::BindGroup,
}

/// A picture on the card, or all those of the texture of a layer.
pub(crate) struct Cloth {
    pub view: wgpu::TextureView,
    pub lightness: f32,
    memory: u64,
}

struct WornCloth {
    role: usize,
    channel: Channel,
    cloth: Arc<Cloth>,
}

/// What is read at once.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    /// The same file may be a colour here and numbers there: their smaller levels are not the same.
    Picture(TextureFile, Kind),
    OfLayer(Set),
}

type Read = dyn Fn(&TextureFile, &Folder) -> Result<Vec<u8>, FolderError> + Send + Sync;

struct Shared {
    state: Mutex<State>,
    /// Something was asked for, has come, or the wardrobe is dropped.
    changed: Condvar,
    common: Arc<Common>,
    limits: Limits,
    /// The bytes that the textures nobody wears may take.
    memory: u64,
    read: Box<Read>,
    wake: Box<dyn Fn() + Send + Sync>,
}

#[derive(Default)]
struct State {
    folder: Option<Folder>,
    known: BTreeMap<Key, Known>,
    /// All that the last scene that was dressed needs.
    asked: BTreeSet<Key>,
    /// What the readers are at, with the bytes it will take once they are known.
    running: BTreeMap<Key, u64>,
    /// Whether what draws the layers has to be made: see [`Common::kit`].
    wants_kit: bool,
    /// The same for the zones: see [`Common::zones`].
    wants_zones: bool,
    /// How many times all was forgotten. What was begun before is of no use.
    age: u64,
    /// How many times what is known has changed.
    arrivals: u64,
    /// How many times a scene was dressed.
    turns: u64,
    /// What the card has no more use for, to be freed by a reader.
    leaving: Vec<Arc<dyn Any + Send + Sync>>,
    closed: bool,
}

enum Known {
    /// And the last turn it was asked for.
    Ready(Arc<Cloth>, u64),
    Wrong(Wrong),
}

enum Task {
    /// With what draws the zones, or without it.
    MakeKit(bool),
    Free(Vec<Arc<dyn Any + Send + Sync>>),
    Read(Folder, Box<Key>, u64),
}

/// What a material becomes under a texture.
enum Fit {
    Ready(Vec<WornCloth>),
    AsOpened,
    Waiting,
}

/// What is drawn of the layers of some pieces: None waits for a texture, and what they had stays.
type Fitted = Option<Arc<Vec<Drawn>>>;

/// The masks of the edges and of the hollows, for one piece.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Edges {
    There,
    Waiting,
    /// A hand is changing the model: they are not looked for, and nothing is said.
    Held,
    /// And why.
    Missing(String),
}

/// What came of the fitting of a scene.
#[derive(Default)]
struct Found {
    is_waiting: bool,
    wrong: BTreeMap<TextureFile, String>,
    missing: BTreeSet<String>,
}

impl Wardrobe {
    /// `limits` holds for each file, and for the memory of all the pictures that a scene wears.
    /// Those nobody wears any more are kept within `memory` bytes of the card, so that they come
    /// back at once.
    ///
    /// `wake` is called in another thread each time a picture is there, or cannot be: it should do no
    /// more than tell the window to call [`Self::dress`] again.
    pub fn new(
        uploader: &Uploader,
        limits: Limits,
        memory: u64,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let most = limits.file;
        let read = move |file: &TextureFile, folder: &Folder| file.read(folder, most);
        Self::with_reader(uploader, limits, memory, wake, read)
    }

    /// With another way to read, so that a test holds it as long as it wants.
    fn with_reader(
        uploader: &Uploader,
        limits: Limits,
        memory: u64,
        wake: impl Fn() + Send + Sync + 'static,
        read: impl Fn(&TextureFile, &Folder) -> Result<Vec<u8>, FolderError> + Send + Sync + 'static,
    ) -> io::Result<Self> {
        // Made first: if a thread cannot be, dropping it ends the others.
        let wardrobe = Self {
            shared: Arc::new(Shared {
                state: Mutex::default(),
                changed: Condvar::new(),
                common: uploader.0.clone(),
                limits,
                memory,
                read: Box::new(read),
                wake: Box::new(wake),
            }),
        };
        for _ in 0..READERS {
            let shared = wardrobe.shared.clone();
            spawn("read textures", move || shared.work())?;
        }
        Ok(wardrobe)
    }

    /// Puts the changes of the model on it, as [`Scene::wear`] does, with their textures and their
    /// layers. Never waits, neither for a disk nor for the card: what is not there yet is read in the
    /// background, in place of what the scene dressed before was waiting for. So are the edges and
    /// the hollows of the model, looked for once, when a layer first needs them: until then the other
    /// layers are drawn. The [`Prepared`](crate::Prepared) of the scene has to be there then, or these
    /// layers are said to be missing. They are not looked for while the scene is
    /// [held](Scene::hold).
    ///
    /// The files are those of this folder. Another one than the last time forgets them all.
    pub fn dress(&self, scene: &mut Scene, folder: &Folder, looks: &Looks) -> Dressed {
        let mut is_changed = scene.wear(looks);
        let mut state = self.shared.lock();
        let is_same = |known: &Folder| known.root() == folder.root();
        if !state.folder.as_ref().is_some_and(is_same) {
            state.forget();
            state.folder = Some(folder.clone());
        }
        let arrivals = state.arrivals;
        if let Some((known, dressed)) = &scene.dressed
            && *known == arrivals
            && !dressed.is_waiting
        {
            return Dressed {
                is_changed,
                ..dressed.clone()
            };
        }

        let mut found = Found::default();
        let edges = self.edges(scene);
        let has_kit = self.has_kit(scene, &mut state, &mut found);
        let fits = state.fit(scene, &mut found);
        let layers = state.fit_layers(scene, &edges, has_kit, &mut found);
        state.forget_wrong();
        drop(state);
        self.shared.changed.notify_all();

        // Those of the scene, to be used again.
        let mut there: HashMap<(usize, Worn), Arc<Outfit>> = HashMap::new();
        for outfit in scene.pieces.iter().filter_map(|piece| piece.worn.as_ref()) {
            let key = (outfit.material, outfit.worn.clone());
            there.entry(key).or_insert_with(|| outfit.clone());
        }
        // Without those that wait. None is as opened.
        let mut outfits: HashMap<(usize, Worn), Option<Arc<Outfit>>> = HashMap::new();
        for (key, fit) in fits {
            let outfit = match fit {
                Fit::Waiting => {
                    found.is_waiting = true;
                    continue;
                }
                Fit::AsOpened => None,
                Fit::Ready(maps) => match there.get(&key) {
                    Some(outfit) if outfit.is_of(&maps) => Some(outfit.clone()),
                    _ => match Outfit::new(&self.shared.common, scene, &key, maps) {
                        Ok(outfit) => Some(Arc::new(outfit)),
                        Err(error) => {
                            let file = key.1.files().values().next();
                            found
                                .wrong
                                .extend(file.map(|file| (file.clone(), error.to_string())));
                            None
                        }
                    },
                },
            };
            outfits.insert(key, outfit);
        }
        drop(there);

        let mut before = Vec::new();
        let mut is_worn = false;
        for piece in &mut scene.pieces {
            let new = match &piece.asked {
                None => None,
                Some(worn) => match outfits.get(&(piece.material, worn.clone())) {
                    Some(outfit) => outfit.clone(),
                    None => continue,
                },
            };
            let is_same = match (&piece.worn, &new) {
                (None, None) => true,
                (Some(before), Some(new)) => Arc::ptr_eq(before, new),
                _ => false,
            };
            if !is_same {
                is_worn = true;
                if let Some(outfit) = std::mem::replace(&mut piece.worn, new) {
                    before.push(outfit);
                }
            }
        }
        drop(outfits);
        let (is_other, layered_before) = self.put_layers(scene, layers, &mut found);
        if is_worn || is_other {
            is_changed = true;
            scene.forget_groups();
        }

        let wrong = found.wrong.into_iter();
        let dressed = Dressed {
            is_changed,
            is_waiting: found.is_waiting,
            wrong: wrong.map(|(file, why)| Wrong { file, why }).collect(),
            missing: found.missing.into_iter().collect(),
        };
        scene.dressed = Some((arrivals, dressed.clone()));
        let mut state = self.shared.lock();
        for outfit in before {
            // Some other piece may still wear it.
            let Some(Outfit { maps, values, .. }) = Arc::into_inner(outfit) else {
                continue;
            };
            state.leaving.push(Arc::new(values));
            state.leave(maps.into_iter().map(|map| map.cloth));
        }
        for layered in layered_before {
            let Some(Layered { group, stack, .. }) = Arc::into_inner(layered) else {
                continue;
            };
            state.leaving.push(Arc::new(group));
            if let Some(stack) = Arc::into_inner(stack) {
                state.leave(stack.cloths.into_iter().flatten());
            }
        }
        state.let_go(self.shared.memory);
        drop(state);
        self.shared.changed.notify_all();
        dressed
    }

    /// Whether each piece can have layers on its edges and in its hollows. They are looked for the
    /// first time one is asked for.
    fn edges(&self, scene: &mut Scene) -> Vec<Edges> {
        let is_asked = |layers: &[LayerLook]| layers.iter().any(is_near);
        let mut pieces = scene.pieces.iter();
        if !pieces.any(|piece| is_asked(&piece.asked_layers)) {
            return vec![Edges::Waiting; scene.pieces.len()];
        }
        let is_there = |slot: &&Arc<Slot>| !slot.is_given_up();
        // Those of another moment of a movement wait for the hand to rest too.
        let is_now = scene.masks_at == scene.moment();
        let there = scene.near.as_ref().filter(is_there).filter(|_| is_now);
        let slot = match there.cloned() {
            Some(slot) => slot,
            None if scene.is_held => return vec![Edges::Held; scene.pieces.len()],
            None => {
                scene.forget_masks();
                let slot = Arc::new(Slot::default());
                scene.near = Some(slot.clone());
                scene.masks_at = scene.moment();
                self.look_for_edges(scene, slot.clone());
                slot
            }
        };
        let all = match slot.get() {
            None => Edges::Waiting,
            Some(Err(why)) => Edges::Missing(format!(
                "the layers on the edges and in the hollows cannot be drawn: {why}"
            )),
            Some(Ok(near)) => {
                if !std::mem::replace(&mut scene.counts_near, true) {
                    scene.memory += near.buffer.size();
                }
                Edges::There
            }
        };
        let limits = self.shared.common.device.limits();
        let most = limits.max_storage_buffer_binding_size;
        // Its room is read whole.
        let is_large = |shape: &Shape| {
            let room = &shape.room;
            room.vertices.size().max(room.triangles.size()) > most
        };
        let of_piece = |piece: &Piece| {
            let shape = scene.shapes[piece.shape].as_deref();
            if all == Edges::There && shape.is_some_and(is_large) {
                let what = "a part is too large for this graphics card to have layers on its edges \
                            and in its hollows";
                return Edges::Missing(what.to_owned());
            }
            all.clone()
        };
        scene.pieces.iter().map(of_piece).collect()
    }

    fn look_for_edges(&self, scene: &Scene, slot: Arc<Slot>) {
        let shared = self.shared.clone();
        let Some(geometry) = scene.geometry() else {
            return slot.fail("the model it was made from is not there any more".to_owned());
        };
        let pieces = near::places(&scene.pieces);
        let own = slot.clone();
        let look = move || {
            let is_closed = || shared.lock().closed;
            if own.fill(&shared.common, &geometry, &pieces, &is_closed) {
                shared.lock().arrivals += 1;
                shared.changed.notify_all();
                (shared.wake)();
            }
        };
        if let Err(error) = spawn("look for edges", look) {
            slot.fail(error.to_string());
        }
    }

    /// Whether the layers can be drawn, None when they never can be. What draws them is asked for
    /// with the first one.
    fn has_kit(&self, scene: &Scene, state: &mut State, found: &mut Found) -> Option<bool> {
        // What draws the zones reads what the layers do, even without any.
        let has_zones = scene.pieces.iter().any(|piece| piece.over.is_some());
        let mut pieces = scene.pieces.iter();
        if !has_zones && pieces.all(|piece| piece.asked_layers.is_empty()) {
            return Some(true);
        }
        let zones = self.shared.common.zones[0].get();
        match (self.shared.common.kit.get(), zones) {
            (Some(Ok(_)), None) if has_zones => {
                state.wants_zones = true;
                Some(false)
            }
            (Some(Ok(_)), zones) => {
                if let (true, Some(Err(why))) = (has_zones, zones) {
                    let what = format!("the zones cannot be drawn: {why}");
                    found.missing.insert(what);
                }
                Some(true)
            }
            (Some(Err(why)), _) => {
                let what = format!("the layers cannot be drawn: {why}");
                found.missing.insert(what);
                None
            }
            (None, _) => {
                state.wants_kit = true;
                state.wants_zones = has_zones;
                Some(false)
            }
        }
    }

    /// Puts on each piece what is drawn of its layers. Whether something is not as it was, and what
    /// the pieces had before.
    fn put_layers(
        &self,
        scene: &mut Scene,
        fits: Vec<Fitted>,
        found: &mut Found,
    ) -> (bool, Vec<Arc<Layered>>) {
        let common = &self.shared.common;
        let mut is_changed = false;
        // The stacks that are there, and what all their pieces ask for now. None when these do not
        // ask for the same.
        type Next<'a> = (&'a Arc<Stack>, Option<&'a Arc<Vec<Drawn>>>);
        let mut there: HashMap<*const Stack, Next> = HashMap::new();
        for (piece, fit) in scene.pieces.iter().zip(&fits) {
            let Some(layered) = &piece.layered else {
                continue;
            };
            let next = there
                .entry(Arc::as_ptr(&layered.stack))
                .or_insert((&layered.stack, fit.as_ref()));
            let is_same = match (next.1, fit) {
                (Some(known), Some(own)) => Arc::ptr_eq(known, own),
                _ => false,
            };
            if !is_same {
                next.1 = None;
            }
        }
        // By what is asked for.
        let mut stacks: HashMap<*const Vec<Drawn>, Option<Arc<Stack>>> = HashMap::new();
        for (stack, next) in there.into_values() {
            let Some(layers) = next.filter(|layers| stack.fits(layers)) else {
                continue;
            };
            let known = stacks.entry(Arc::as_ptr(layers)).or_default();
            if known.is_none() {
                is_changed |= stack.put(scene, layers);
                *known = Some(stack.clone());
            }
        }
        let mut groups: HashMap<(*const Stack, Option<usize>), Arc<Layered>> = HashMap::new();
        for layered in scene
            .pieces
            .iter()
            .filter_map(|piece| piece.layered.as_ref())
        {
            let key = (Arc::as_ptr(&layered.stack), layered.shape);
            groups.entry(key).or_insert_with(|| layered.clone());
        }
        let near = scene.near.clone();
        let near = near.as_ref().and_then(|slot| slot.get()?.as_ref().ok());
        let mut before = Vec::new();
        for (index, fit) in fits.iter().enumerate() {
            let Some(layers) = fit else { continue };
            let shape = scene.pieces[index].shape;
            let is_zone = scene.pieces[index].over.is_some();
            let mut make = || -> Result<Option<Arc<Layered>>, String> {
                if layers.is_empty() && !is_zone {
                    return Ok(None);
                }
                let known = stacks.entry(Arc::as_ptr(layers)).or_default();
                let stack = match known {
                    Some(stack) => stack.clone(),
                    None => {
                        let made = Stack::new(common, scene, layers);
                        let made = Arc::new(made.map_err(|error| error.to_string())?);
                        known.insert(made).clone()
                    }
                };
                let by_faces = layers.iter().any(|(layer, _)| is_near(layer));
                let own = scene.shapes[shape].as_deref();
                let of = near.zip(own).filter(|_| by_faces);
                let of = of.map(|(near, own)| (shape, own, near));
                let key = (Arc::as_ptr(&stack), of.map(|_| shape));
                if let Some(layered) = groups.get(&key) {
                    return Ok(Some(layered.clone()));
                }
                let layered = Arc::new(Layered::new(common, stack, of)?);
                groups.insert(key, layered.clone());
                Ok(Some(layered))
            };
            let new = make().unwrap_or_else(|why| {
                found
                    .missing
                    .insert(format!("layers cannot be drawn: {why}"));
                None
            });
            let own = &mut scene.pieces[index].layered;
            if own.as_ref().map(Arc::as_ptr) != new.as_ref().map(Arc::as_ptr) {
                is_changed = true;
                before.extend(std::mem::replace(own, new));
            }
        }
        (is_changed, before)
    }

    /// The same, once all the textures are there or cannot be. It waits: not for a window.
    pub fn dress_whole(&self, scene: &mut Scene, folder: &Folder, looks: &Looks) -> Dressed {
        let mut is_changed = false;
        loop {
            let dressed = self.dress(scene, folder, looks);
            is_changed |= dressed.is_changed;
            if !dressed.is_waiting {
                return Dressed {
                    is_changed,
                    ..dressed
                };
            }
            let known = scene.dressed.as_ref().map(|(arrivals, _)| *arrivals);
            self.shared
                .wait(|state| (Some(state.arrivals) != known).then_some(()));
        }
    }

    /// Something changed on the disk: every file is read again when it is next asked for. What is
    /// worn stays until then.
    pub fn look_again(&self) {
        self.shared.lock().forget();
        self.shared.changed.notify_all();
    }
}

impl Drop for Wardrobe {
    fn drop(&mut self) {
        // A reader that is held keeps what is shared.
        self.shared.lock().closed = true;
        self.shared.changed.notify_all();
    }
}

impl Key {
    fn files(&self) -> Vec<&TextureFile> {
        match self {
            Self::Picture(file, _) => vec![file],
            Self::OfLayer(set) => set.files(),
        }
    }

    /// For what is not the fault of one file.
    fn wrong(&self, why: String) -> Wrong {
        let file = self.files()[0].clone();
        Wrong { file, why }
    }
}

impl Outfit {
    fn new(
        common: &Common,
        scene: &Scene,
        (of, worn): &(usize, Worn),
        maps: Vec<WornCloth>,
    ) -> Result<Self, Error> {
        let look = &scene.materials[*of].look;
        let own = look.pictures.each_ref();
        let mut views =
            own.map(|(picture, wrap)| (&scene.pictures[*picture].view, common.samplers.get(*wrap)));
        views[NORMAL].0 = &scene.pictures[FLAT_NORMAL].view;
        views[OCCLUSION].0 = &scene.pictures[WHITE].view;
        // A texture goes on past its sides, whatever the pictures of the model did.
        let repeated = common.samplers.get([Wrap::Repeat; 2]);
        for map in &maps {
            views[map.role] = (&map.cloth.view, repeated);
        }
        let said: Vec<WornMap> = maps
            .iter()
            .map(|map| WornMap {
                role: map.role,
                channel: map.channel,
                lightness: map.cloth.lightness,
            })
            .collect();
        let values = look.worn(&said);
        let device = &common.device;
        let values = with_memory(device, || material(device, &common.layouts, &values, views))?;
        Ok(Self {
            material: *of,
            worn: worn.clone(),
            maps,
            values,
        })
    }

    /// Whether it is made of the very same pictures.
    fn is_of(&self, maps: &[WornCloth]) -> bool {
        let same = |(own, other): (&WornCloth, &WornCloth)| Arc::ptr_eq(&own.cloth, &other.cloth);
        self.maps.len() == maps.len() && self.maps.iter().zip(maps).all(same)
    }
}

impl State {
    /// What each material of a scene becomes under each texture it is asked to wear. All that it
    /// needs is asked for, and nothing else is any more.
    fn fit(&mut self, scene: &Scene, found: &mut Found) -> HashMap<(usize, Worn), Fit> {
        self.turns += 1;
        self.asked.clear();
        let mut fits = HashMap::new();
        for piece in &scene.pieces {
            let Some(worn) = &piece.asked else { continue };
            let key = (piece.material, worn.clone());
            if fits.contains_key(&key) {
                continue;
            }
            let is_glass = scene.materials[piece.material].look.is_glass();
            let fit = self.fit_one(worn, is_glass, found);
            fits.insert(key, fit);
        }
        fits
    }

    /// One that failed is tried again when it is asked for again: it may be there by then.
    fn forget_wrong(&mut self) {
        let asked = &self.asked;
        self.known
            .retain(|key, known| matches!(known, Known::Ready(..)) || asked.contains(key));
    }

    /// What can be drawn of the layers of each piece. The textures that they need are asked for with
    /// those of [`Self::fit`]. `has_kit` is what [`Wardrobe::has_kit`] says.
    fn fit_layers(
        &mut self,
        scene: &Scene,
        edges: &[Edges],
        has_kit: Option<bool>,
        found: &mut Found,
    ) -> Vec<Fitted> {
        let mut fits: HashMap<(&[LayerLook], &Edges), Fitted> = HashMap::new();
        let pieces = scene.pieces.iter().zip(edges);
        let nothing = Arc::new(Vec::new());
        pieces
            .map(|(piece, edges)| {
                let is_plain = piece.asked_layers.is_empty() && piece.over.is_none();
                if is_plain || has_kit.is_none() {
                    return Some(nothing.clone());
                }
                let key = (&*piece.asked_layers, edges);
                let fit = fits
                    .entry(key)
                    .or_insert_with(|| self.fit_stack(&piece.asked_layers, edges, found));
                // Nothing is drawn before, but what is read meanwhile does not wait for it.
                found.is_waiting |= fit.is_none() || has_kit == Some(false);
                fit.clone().filter(|_| has_kit == Some(true))
            })
            .collect()
    }

    fn fit_stack(&mut self, layers: &[LayerLook], edges: &Edges, found: &mut Found) -> Fitted {
        let mut drawn = Vec::new();
        let mut is_whole = true;
        for layer in layers {
            let set = layer.look.texture.as_ref().and_then(Set::of);
            let texture = match set.map(|set| (set.clone(), self.cloth(Key::OfLayer(set)))) {
                None => None,
                Some((set, Some(Ok(cloth)))) => Some((set, cloth)),
                Some((_, Some(Err(Wrong { file, why })))) => {
                    found.wrong.insert(file, why);
                    continue;
                }
                Some((_, None)) => {
                    is_whole = false;
                    continue;
                }
            };
            match edges {
                Edges::Waiting if is_near(layer) => found.is_waiting = true,
                Edges::Held if is_near(layer) => {}
                Edges::Missing(why) if is_near(layer) => {
                    found.missing.insert(why.clone());
                }
                _ => drawn.push((layer.clone(), texture)),
            }
        }
        is_whole.then(|| Arc::new(drawn))
    }

    /// What was asked for, once it is there or cannot be.
    fn cloth(&mut self, key: Key) -> Option<Result<Arc<Cloth>, Wrong>> {
        let known = match self.known.get_mut(&key) {
            Some(Known::Ready(cloth, turn)) => {
                *turn = self.turns;
                Some(Ok(cloth.clone()))
            }
            Some(Known::Wrong(wrong)) => Some(Err(wrong.clone())),
            None => None,
        };
        self.asked.insert(key);
        known
    }

    /// Those that nothing else holds go at once: they are not idle while they wait to be freed.
    fn leave(&mut self, cloths: impl Iterator<Item = Arc<Cloth>>) {
        for cloth in cloths.filter(|cloth| Arc::strong_count(cloth) == 1) {
            self.leaving.push(cloth);
        }
    }

    fn fit_one(&mut self, worn: &Worn, is_glass: bool, found: &mut Found) -> Fit {
        let mut maps = Vec::new();
        let (mut is_waiting, mut is_wrong) = (false, false);
        for (role, place, kind) in DRAWN {
            if is_glass && role == Role::Metallic {
                continue;
            }
            let Some((file, channel)) = worn.map(role) else {
                continue;
            };
            match self.cloth(Key::Picture(file.clone(), kind)) {
                Some(Ok(cloth)) => maps.push(WornCloth {
                    role: place,
                    channel,
                    cloth,
                }),
                Some(Err(Wrong { file, why })) => {
                    is_wrong = true;
                    found.wrong.insert(file, why);
                }
                None => is_waiting = true,
            }
        }
        if is_wrong || (maps.is_empty() && !is_waiting) {
            Fit::AsOpened
        } else if is_waiting {
            Fit::Waiting
        } else {
            Fit::Ready(maps)
        }
    }

    fn forget(&mut self) {
        self.age += 1;
        self.arrivals += 1;
        for known in std::mem::take(&mut self.known).into_values() {
            if let Known::Ready(cloth, _) = known {
                self.leaving.push(cloth);
            }
        }
    }

    /// Lets go of the pictures that nobody wears, the oldest first, past so many bytes.
    fn let_go(&mut self, memory: u64) {
        let idle = self.known.iter().filter_map(|(key, known)| match known {
            Known::Ready(cloth, turn)
                if Arc::strong_count(cloth) == 1 && !self.asked.contains(key) =>
            {
                Some((*turn, cloth.memory, key.clone()))
            }
            _ => None,
        });
        let mut idle: Vec<(u64, u64, Key)> = idle.collect();
        idle.sort_unstable();
        let mut held: u64 = idle.iter().map(|(_, memory, _)| memory).sum();
        for (_, bytes, key) in idle {
            if held <= memory {
                break;
            }
            held -= bytes;
            if let Some(Known::Ready(cloth, _)) = self.known.remove(&key) {
                self.leaving.push(cloth);
            }
        }
    }

    fn next(&mut self) -> Option<Task> {
        if !self.leaving.is_empty() {
            return Some(Task::Free(std::mem::take(&mut self.leaving)));
        }
        let with_zones = std::mem::take(&mut self.wants_zones);
        if std::mem::take(&mut self.wants_kit) || with_zones {
            return Some(Task::MakeKit(with_zones));
        }
        let is_new = |key: &&Key| !self.known.contains_key(key) && !self.running.contains_key(key);
        let key = self.asked.iter().find(is_new)?.clone();
        let folder = self.folder.clone()?;
        self.running.insert(key.clone(), 0);
        Some(Task::Read(folder, Box::new(key), self.age))
    }

    fn still_wants(&self, key: &Key, age: u64) -> bool {
        !self.closed && self.age == age && self.asked.contains(key)
    }

    /// Takes this many bytes for a picture that is being read, if all that is asked for together
    /// leaves them.
    fn takes(&mut self, key: &Key, memory: u64, most: u64) -> bool {
        let ready = self
            .asked
            .iter()
            .filter_map(|key| match self.known.get(key) {
                Some(Known::Ready(cloth, _)) => Some(cloth.memory),
                _ => None,
            });
        let held = ready.chain(self.running.values().copied());
        let is_room = held.fold(memory, u64::saturating_add) <= most;
        if is_room {
            self.running.insert(key.clone(), memory);
        }
        is_room
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        // Nothing that can panic is done while it is held.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for what `take` finds in the state. None when the wardrobe is dropped.
    fn wait<T>(&self, take: impl Fn(&mut State) -> Option<T>) -> Option<T> {
        let mut state = self.lock();
        while !state.closed {
            if let Some(found) = take(&mut state) {
                return Some(found);
            }
            let woken = self.changed.wait(state);
            state = woken.unwrap_or_else(PoisonError::into_inner);
        }
        None
    }

    /// A thread that reads, and frees.
    fn work(&self) {
        while let Some(task) = self.wait(State::next) {
            let (folder, key, age) = match task {
                Task::Free(leaving) => {
                    // After all that was asked with them.
                    let Common { device, queue, .. } = &*self.common;
                    wait(device, queue.submit([]));
                    drop(leaving);
                    continue;
                }
                Task::MakeKit(with_zones) => {
                    let why = "Kassets failed while making what draws them";
                    // It holds why there is none.
                    if catch_unwind(AssertUnwindSafe(|| self.common.kit().is_ok())).is_err() {
                        let _ = self.common.kit.set(Err(why.to_owned()));
                    }
                    let zones = || !with_zones || self.common.zones(false).is_ok();
                    if catch_unwind(AssertUnwindSafe(zones)).is_err() {
                        let _ = self.common.zones[0].set(Err(why.to_owned()));
                    }
                    self.lock().arrivals += 1;
                    self.changed.notify_all();
                    (self.wake)();
                    continue;
                }
                Task::Read(folder, key, age) => (folder, *key, age),
            };
            let read = || self.cloth(&folder, &key, age);
            let failed = |_| {
                let why = "Kassets failed while reading it".to_owned();
                Some(Err(key.wrong(why)))
            };
            let cloth = catch_unwind(AssertUnwindSafe(read)).unwrap_or_else(failed);
            let mut state = self.lock();
            state.running.remove(&key);
            let Some(cloth) = cloth.filter(|_| state.age == age) else {
                // It may have been asked for again since.
                continue;
            };
            let known = match cloth {
                Ok(cloth) => Known::Ready(Arc::new(cloth), state.turns),
                Err(wrong) => Known::Wrong(wrong),
            };
            state.known.insert(key, known);
            state.arrivals += 1;
            state.let_go(self.memory);
            drop(state);
            self.changed.notify_all();
            (self.wake)();
        }
    }

    /// Reads, decodes and sends the pictures of a key. None once they are not wanted any more, which
    /// is asked at each step: a pointer goes over many of them.
    fn cloth(&self, folder: &Folder, key: &Key, age: u64) -> Option<Result<Cloth, Wrong>> {
        let still_wanted = || self.lock().still_wants(key, age);
        let made = self.pixels(folder, key, &still_wanted);
        // A reading that was given up fails too.
        if !still_wanted() {
            return None;
        }
        let slices = match made {
            Ok(slices) => slices?,
            Err(wrong) => return Some(Err(wrong)),
        };
        let Common { device, queue, .. } = &*self.common;
        // They all have the same size.
        let first = slices[0].first_level(device.limits().max_texture_dimension_2d);
        let dimension = match key {
            Key::Picture(..) => wgpu::TextureViewDimension::D2,
            Key::OfLayer(_) => wgpu::TextureViewDimension::D2Array,
        };
        let sent = || -> Result<Cloth, Stop> {
            let mut steps = Steps::new(device, queue, &still_wanted)?;
            let (view, memory) = send_slices(device, &mut steps, &slices, first, dimension)?;
            steps.go()?;
            Ok(Cloth {
                view,
                lightness: slices[0].lightness(),
                memory,
            })
        };
        match sent() {
            Ok(cloth) => Some(Ok(cloth)),
            Err(Stop::NotWanted) => None,
            Err(Stop::Failed(error)) => Some(Err(key.wrong(error.to_string()))),
        }
    }

    /// The slices of its texture: one for a picture.
    fn pixels(
        &self,
        folder: &Folder,
        key: &Key,
        still_wanted: &dyn Fn() -> bool,
    ) -> Result<Option<Vec<Pixels>>, Wrong> {
        let mut read = Vec::new();
        for file in key.files() {
            let wrong = |why| Wrong {
                file: file.clone(),
                why,
            };
            let bytes = (self.read)(file, folder).map_err(|error| wrong(error.to_string()))?;
            if !still_wanted() {
                return Ok(None);
            }
            let is_tga = file.path().to_ascii_lowercase().ends_with(".tga");
            let header = pixels::header(&bytes, is_tga).map_err(wrong)?;
            read.push((file, bytes, header));
        }
        let largest = read.iter().max_by_key(|(_, _, header)| header.memory());
        let (file, _, largest) = largest.expect("a key has a file");
        let side = |of: fn(&Header) -> u32| read.iter().map(|(_, _, header)| of(header)).max();
        // Of the slices of a layer.
        let size = side(|header| header.width).zip(side(|header| header.height));
        let size = size.expect("a key has a file");
        let bytes = read.iter().map(|(_, bytes, _)| bytes.len() as u64);
        let mut memory = bytes.fold(largest.memory(), u64::saturating_add);
        if let Key::OfLayer(set) = key {
            let slice = pixels::memory(size);
            memory = memory.saturating_add(slice.saturating_mul(set.count() as u64));
        }
        if !self.lock().takes(key, memory, self.limits.memory) {
            return Err(Wrong {
                file: (*file).clone(),
                why: format!(
                    "its {} x {} pixels are more than the memory allowed",
                    grouped(largest.width.into()),
                    grouped(largest.height.into())
                ),
            });
        }
        let decode = |file: &TextureFile, bytes: &[u8], header: &Header| {
            pixels::decode_while(bytes, header, still_wanted).map_err(|why| Wrong {
                file: file.clone(),
                why,
            })
        };
        match key {
            Key::Picture(_, kind) => {
                let (file, bytes, header) = &read[0];
                let rgba = decode(file, bytes, header)?;
                let (width, height) = size;
                let made = Pixels::made_while(width, height, rgba, *kind, still_wanted);
                Ok(made.map(|pixels| vec![pixels]))
            }
            Key::OfLayer(set) => {
                let mut slices = Slices::new(set, size);
                for (file, bytes, header) in &read {
                    let rgba = decode(file, bytes, header)?;
                    let own = (header.width, header.height);
                    if slices.put(file, rgba, own, still_wanted).is_none() {
                        return Ok(None);
                    }
                }
                Ok(slices.made(still_wanted))
            }
        }
    }
}

#[cfg(test)]
mod tests;
