//! The pictures of a model. Their pixels are here until the card has them: a few times more than all
//! the rest of a model. After that only what their files held is kept, and decoded again when the
//! model has to be sent once more: to another device, or after it left this one. The files may have
//! changed since, or be gone.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use crate::Error;
use crate::pixels::{self, Header, Kind, Pixels};
use crate::sending::Stop;

/// Between two questions to who wants the pictures that are decoded again.
const PAUSE: Duration = Duration::from_millis(1);

pub(crate) struct Packed {
    pub width: u32,
    pub height: u32,
    pub kind: Kind,
    /// See [`Pixels::lightness`].
    pub lightness: f32,
    /// The bytes of its levels on a card, whether its pixels are here or not.
    pub on_card: u64,
    /// None for one that Kassets makes, which is small and stays.
    file: Option<InFile>,
    pixels: Mutex<Option<Arc<Pixels>>>,
}

/// What a picture is decoded from.
pub(crate) struct InFile {
    /// The whole file, shared by the kinds that are made of it.
    pub bytes: Arc<Vec<u8>>,
    pub header: Header,
    /// The longest side that is kept.
    pub longest: u32,
}

impl InFile {
    /// `rgba` is what [`pixels::decode_while`] gives. None once it is not wanted any more.
    fn made(&self, rgba: Vec<u8>, kind: Kind, still_wanted: &dyn Fn() -> bool) -> Option<Pixels> {
        let (width, height) = (self.header.width, self.header.height);
        let made = Pixels::made_while(width, height, rgba, kind, still_wanted)?;
        Some(made.no_longer_than(self.longest))
    }
}

impl Packed {
    /// One that Kassets makes.
    pub fn made(pixels: Pixels) -> Self {
        Self::new(pixels, None)
    }

    /// One of a file, whose pixels are `rgba`.
    pub fn of(file: InFile, rgba: Vec<u8>, kind: Kind) -> Self {
        let pixels = file.made(rgba, kind, &|| true);
        Self::new(pixels.expect("it is always wanted"), Some(file))
    }

    fn new(pixels: Pixels, file: Option<InFile>) -> Self {
        Self {
            width: pixels.width,
            height: pixels.height,
            kind: pixels.kind,
            lightness: pixels.lightness(),
            on_card: bytes(&pixels),
            file,
            pixels: Mutex::new(Some(Arc::new(pixels))),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Arc<Pixels>>> {
        // Nothing that can panic is done while it is held.
        self.pixels.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Its pixels, unless they were let go.
    pub fn there(&self) -> Option<Arc<Pixels>> {
        self.lock().clone()
    }

    /// Its pixels are no longer held here. They are given back: to free them takes time.
    pub fn let_go(&self) -> Option<Arc<Pixels>> {
        self.file.as_ref()?;
        self.lock().take()
    }

    /// The first level whose sides are no longer than this, and its size.
    pub fn first_level(&self, longest: u32) -> (usize, (u32, u32)) {
        let sizes = (0..32).map(|level| (level, pixels::size((self.width, self.height), level)));
        let mut sizes = sizes.filter(|(_, (width, height))| *width.max(height) <= longest);
        sizes.next().unwrap_or((0, (self.width, self.height)))
    }

    /// The bytes of its pixels that are held here.
    pub fn decoded(&self) -> u64 {
        self.there().map_or(0, |pixels| bytes(&pixels))
    }

    /// The bytes of its file.
    pub fn packed(&self) -> u64 {
        let file = self.file.as_ref();
        file.map_or(0, |file| file.bytes.len() as u64)
    }

    /// Whether it is decoded from these very bytes, which are then held once.
    pub fn shares(&self, bytes: &Arc<Vec<u8>>) -> bool {
        let file = self.file.as_ref();
        file.is_some_and(|file| Arc::ptr_eq(&file.bytes, bytes))
    }

    /// The same pixels as the first time.
    fn decode(&self, still_wanted: &dyn Fn() -> bool) -> Result<Arc<Pixels>, String> {
        let file = self.file.as_ref();
        let file = file.expect("one that is not in a file is never let go");
        let rgba = pixels::decode_while(&file.bytes, &file.header, still_wanted)?;
        let made = file.made(rgba, self.kind, still_wanted);
        made.map(Arc::new)
            .ok_or_else(|| "it is not wanted any more".to_owned())
    }
}

fn bytes(pixels: &Pixels) -> u64 {
    pixels.levels.iter().map(|level| level.len() as u64).sum()
}

/// How many pictures are decoded at once. Each may take all the memory of a large one.
pub(crate) fn at_once() -> usize {
    const MOST: usize = 8;
    thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MOST)
}

/// The pixels of some pictures, [a few](at_once) at most. Those that were let go are decoded again,
/// each in a thread, and are not kept here: they are for the card.
pub(crate) fn pixels_of(
    pictures: &[&Packed],
    still_wanted: &dyn Fn() -> bool,
) -> Result<Vec<Arc<Pixels>>, Stop> {
    let there: Vec<_> = pictures.iter().map(|picture| picture.there()).collect();
    let is_left = AtomicBool::new(false);
    let is_wanted = &|| !is_left.load(Ordering::Relaxed);
    let decoded = thread::scope(|scope| {
        let work: Vec<_> = pictures
            .iter()
            .zip(&there)
            .filter(|(_, there)| there.is_none())
            .map(|(picture, _)| scope.spawn(move || picture.decode(is_wanted)))
            .collect();
        // It is only asked here: it may be of this thread alone.
        while work.iter().any(|work| !work.is_finished()) {
            if !still_wanted() {
                is_left.store(true, Ordering::Relaxed);
            }
            thread::sleep(PAUSE);
        }
        let failed = |_| Err("Kassets failed while decoding it".to_owned());
        let decoded = work.into_iter();
        let decoded = decoded.map(|work| work.join().unwrap_or_else(failed));
        decoded.collect::<Vec<_>>()
    });
    if is_left.load(Ordering::Relaxed) {
        return Err(Stop::NotWanted);
    }
    let mut decoded = decoded.into_iter();
    let pixels = there.into_iter().map(|there| match there {
        Some(there) => Ok(there),
        None => decoded.next().expect("each has its thread"),
    });
    let pixels: Result<_, String> = pixels.collect();
    pixels.map_err(|why| Stop::Failed(Error::Read(why)))
}

#[cfg(test)]
mod tests;
