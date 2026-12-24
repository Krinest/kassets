//! The textures worn in place of those of a model. They are read, decoded and sent to the card by
//! threads of their own, and shared by all that wear them.
//!
//! What a scene is drawn with is a group of its material and of these pictures, in the places of the
//! ones they replace: a piece that wears one costs no more pictures to the shader than another.

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use kassets_core::changes::{Looks, TextureFile, Worn};
use kassets_core::folder::FolderError;
use kassets_core::model::{Channel, Wrap};
use kassets_core::{Folder, Limits, Role};

use crate::gpu::with_memory;
use crate::loader::spawn;
use crate::pixels::{self, Kind, Pixels};
use crate::prepared::{COLOR, FLAT_NORMAL, METALLIC, NORMAL, OCCLUSION, ROUGHNESS, WHITE, WornMap};
use crate::renderer::Common;
use crate::scene::{material, send};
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
    /// The pictures that cannot be worn, by their paths. What asks for one of them is as opened.
    pub wrong: Vec<Wrong>,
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

/// A picture on the card.
struct Cloth {
    view: wgpu::TextureView,
    lightness: f32,
    memory: u64,
}

struct WornCloth {
    role: usize,
    channel: Channel,
    cloth: Arc<Cloth>,
}

/// The same file may be a colour here and numbers there: their smaller levels are not the same.
type Key = (TextureFile, Kind);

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
    Wrong(String),
}

enum Task {
    Free(Vec<Arc<dyn Any + Send + Sync>>),
    Read(Folder, Key, u64),
}

/// What a material becomes under a texture.
enum Fit {
    Ready(Vec<WornCloth>),
    AsOpened,
    Waiting,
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

    /// Puts the changes of the model on it, as [`Scene::wear`] does, with their textures. Never
    /// waits, neither for a disk nor for the card: what is not there yet is read in the background,
    /// in place of what the scene dressed before was waiting for.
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

        let mut wrong = BTreeMap::new();
        let fits = state.fit(scene, &mut wrong);
        drop(state);
        self.shared.changed.notify_all();

        let mut is_waiting = false;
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
                    is_waiting = true;
                    continue;
                }
                Fit::AsOpened => None,
                Fit::Ready(maps) => match there.get(&key) {
                    Some(outfit) if outfit.is_of(&maps) => Some(outfit.clone()),
                    _ => match Outfit::new(&self.shared.common, scene, &key, maps) {
                        Ok(outfit) => Some(Arc::new(outfit)),
                        Err(error) => {
                            let file = key.1.files().values().next();
                            wrong.extend(file.map(|file| (file.clone(), error.to_string())));
                            None
                        }
                    },
                },
            };
            outfits.insert(key, outfit);
        }
        drop(there);

        let mut before = Vec::new();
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
                is_changed = true;
                if let Some(outfit) = std::mem::replace(&mut piece.worn, new) {
                    before.push(outfit);
                }
            }
        }
        drop(outfits);

        let dressed = Dressed {
            is_changed,
            is_waiting,
            wrong: wrong
                .into_iter()
                .map(|(file, why)| Wrong { file, why })
                .collect(),
        };
        scene.dressed = Some((arrivals, dressed.clone()));
        let mut state = self.shared.lock();
        for outfit in before {
            // Some other piece may still wear it.
            let Some(Outfit { maps, values, .. }) = Arc::into_inner(outfit) else {
                continue;
            };
            state.leaving.push(Arc::new(values));
            let last = maps.into_iter().map(|map| map.cloth);
            let last = last.filter(|cloth| Arc::strong_count(cloth) == 1);
            for cloth in last {
                state.leaving.push(cloth);
            }
        }
        state.let_go(self.shared.memory);
        drop(state);
        self.shared.changed.notify_all();
        dressed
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
            own.map(|(picture, wrap)| (&scene.pictures[*picture], common.samplers.get(*wrap)));
        views[NORMAL].0 = &scene.pictures[FLAT_NORMAL];
        views[OCCLUSION].0 = &scene.pictures[WHITE];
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
    fn fit(
        &mut self,
        scene: &Scene,
        wrong: &mut BTreeMap<TextureFile, String>,
    ) -> HashMap<(usize, Worn), Fit> {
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
            let fit = self.fit_one(worn, is_glass, wrong);
            fits.insert(key, fit);
        }
        // One that failed is tried again when it is asked for again: it may be there by then.
        let asked = &self.asked;
        self.known
            .retain(|key, known| matches!(known, Known::Ready(..)) || asked.contains(key));
        fits
    }

    fn fit_one(
        &mut self,
        worn: &Worn,
        is_glass: bool,
        wrong: &mut BTreeMap<TextureFile, String>,
    ) -> Fit {
        let mut maps = Vec::new();
        let (mut is_waiting, mut is_wrong) = (false, false);
        for (role, place, kind) in DRAWN {
            if is_glass && role == Role::Metallic {
                continue;
            }
            let Some((file, channel)) = worn.map(role) else {
                continue;
            };
            let key = (file.clone(), kind);
            match self.known.get_mut(&key) {
                Some(Known::Ready(cloth, turn)) => {
                    *turn = self.turns;
                    maps.push(WornCloth {
                        role: place,
                        channel,
                        cloth: cloth.clone(),
                    });
                }
                Some(Known::Wrong(why)) => {
                    is_wrong = true;
                    wrong.insert(file.clone(), why.clone());
                }
                None => is_waiting = true,
            }
            self.asked.insert(key);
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
        let is_new = |key: &&Key| !self.known.contains_key(key) && !self.running.contains_key(key);
        let key = self.asked.iter().find(is_new)?.clone();
        let folder = self.folder.clone()?;
        self.running.insert(key.clone(), 0);
        Some(Task::Read(folder, key, self.age))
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
                Task::Read(folder, key, age) => (folder, key, age),
            };
            let read = || self.cloth(&folder, &key, age);
            let failed = |_| Some(Err("Kassets failed while reading it".to_owned()));
            let cloth = catch_unwind(AssertUnwindSafe(read)).unwrap_or_else(failed);
            let mut state = self.lock();
            state.running.remove(&key);
            let Some(cloth) = cloth.filter(|_| state.age == age) else {
                // It may have been asked for again since.
                continue;
            };
            let known = match cloth {
                Ok(cloth) => Known::Ready(Arc::new(cloth), state.turns),
                Err(why) => Known::Wrong(why),
            };
            state.known.insert(key, known);
            state.arrivals += 1;
            state.let_go(self.memory);
            drop(state);
            self.changed.notify_all();
            (self.wake)();
        }
    }

    /// Reads, decodes and sends a picture. None once it is not wanted any more, which is asked at
    /// each step: a pointer goes over many of them.
    fn cloth(&self, folder: &Folder, key: &Key, age: u64) -> Option<Result<Cloth, String>> {
        let still_wanted = || self.lock().still_wants(key, age);
        let made = self.pixels(folder, key, &still_wanted);
        // A reading that was given up fails too.
        if !still_wanted() {
            return None;
        }
        let pixels = match made {
            Ok(pixels) => pixels?,
            Err(why) => return Some(Err(why)),
        };
        let Common { device, queue, .. } = &*self.common;
        let first = pixels.first_level(device.limits().max_texture_dimension_2d);
        let sent = || -> Result<Cloth, Stop> {
            let mut steps = Steps::new(device, queue, &still_wanted)?;
            let (view, memory) = send(device, &mut steps, &pixels, first)?;
            steps.go()?;
            Ok(Cloth {
                view,
                lightness: pixels.lightness(),
                memory,
            })
        };
        match sent() {
            Ok(cloth) => Some(Ok(cloth)),
            Err(Stop::NotWanted) => None,
            Err(Stop::Failed(error)) => Some(Err(error.to_string())),
        }
    }

    fn pixels(
        &self,
        folder: &Folder,
        key: &Key,
        still_wanted: &dyn Fn() -> bool,
    ) -> Result<Option<Pixels>, String> {
        let (file, kind) = key;
        let bytes = (self.read)(file, folder).map_err(|error| error.to_string())?;
        if !still_wanted() {
            return Ok(None);
        }
        let is_tga = file.path().to_ascii_lowercase().ends_with(".tga");
        let header = pixels::header(&bytes, is_tga)?;
        let (width, height) = (header.width, header.height);
        let memory = header.memory().saturating_add(bytes.len() as u64);
        if !self.lock().takes(key, memory, self.limits.memory) {
            return Err(format!(
                "its {width} x {height} pixels are more than the memory allowed"
            ));
        }
        let rgba = pixels::decode_while(&bytes, &header, still_wanted)?;
        Ok(Pixels::made_while(width, height, rgba, *kind, still_wanted))
    }
}

#[cfg(test)]
mod tests;
