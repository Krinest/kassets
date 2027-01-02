//! The thumbnails as the list shows them: images of the window, no larger than what they are drawn
//! in, let go once they are far from sight.

use std::collections::{HashMap, HashSet};
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::Instant;

use gpui_kit::{RenderImage, SharedString, Window};
use image::{Frame, RgbaImage};
use kassets_core::Folder;
use kassets_core::facts::Size;
use kassets_core::made_of::Placing;
use kassets_render::thumbnails::{Hold, Reason};
use kassets_render::{Filter, Picture, Thumbnail, Thumbnails};

use super::view::Current;

/// How many images are kept once they are out of sight, those seen last.
const AROUND: usize = 64;
/// How many are made for one image of the window. The next ones take the others.
const AT_ONCE: usize = 8;

/// What there is to show of a model.
#[derive(Clone)]
pub enum Shown {
    /// Its picture is not there yet. Whether it is being made now.
    Awaited { is_being_made: bool },
    /// The time when it came, if its place was seen empty.
    Picture(Arc<RenderImage>, Option<Instant>),
    /// It has none, and why.
    Unshown(Reason, SharedString),
}

pub struct Pictures {
    thumbnails: Thumbnails,
    /// The device that draws the windows now.
    device: Current,
    images: HashMap<PathBuf, Image>,
    /// Those to let go.
    gone: Vec<Arc<RenderImage>>,
    /// Those whose place is drawn empty, now and in the image before.
    awaited: HashSet<PathBuf>,
    were_awaited: HashSet<PathBuf>,
    /// None when nothing was asked for since the folder is opened.
    asked: Option<Vec<PathBuf>>,
    /// The files without a shape that were given last. None when the models are others since.
    shapeless: Option<u64>,
    /// The same for what the models place.
    placed: Option<u64>,
    /// Goes up with each image of the window.
    frame: u64,
    /// How many may still be made for this one, and whether some are left for the next.
    left: usize,
    is_behind: bool,
    /// While the model that is looked at is read.
    hold: Option<Hold>,
    /// The images made since the start.
    #[cfg(test)]
    pub made: Vec<Arc<RenderImage>>,
}

struct Image {
    image: Arc<RenderImage>,
    /// What it was made of, and by how much that was divided.
    of: Weak<Picture>,
    by: u32,
    came: Option<Instant>,
    /// When it was last drawn.
    frame: u64,
}

impl Pictures {
    pub fn new(thumbnails: Thumbnails, device: Current) -> Self {
        Self {
            thumbnails,
            device,
            images: HashMap::new(),
            gone: Vec::new(),
            awaited: HashSet::new(),
            were_awaited: HashSet::new(),
            asked: None,
            shapeless: None,
            placed: None,
            frame: 0,
            left: 0,
            is_behind: false,
            hold: None,
            #[cfg(test)]
            made: Vec::new(),
        }
    }

    pub fn open(&mut self, folder: &Folder) {
        self.thumbnails.open(folder);
        self.asked = None;
        self.placed = None;
    }

    /// How textures look on them: what the project says. Those that are there stay until the others
    /// are.
    pub fn draw_textures(&self, textures: Filter) {
        self.thumbnails.draw_textures(textures);
    }

    /// Another folder is being opened: nothing more is made for the one before.
    pub fn leave(&mut self) {
        self.go_on();
        self.in_folder(&[]);
        self.in_sight(Vec::new());
        self.draw_textures(Filter::default());
    }

    /// Every model of the folder.
    pub fn in_folder(&mut self, paths: &[PathBuf]) {
        self.thumbnails.in_folder(paths);
        self.shapeless = None;
    }

    /// The files that have no shape, when others are known than the last time.
    pub fn shapeless(&mut self) -> Option<Vec<PathBuf>> {
        self.thumbnails.shapeless(&mut self.shapeless)
    }

    /// What each model that was read places itself, by its path, when more of it is known than the last
    /// time, or it is another.
    pub fn placed(&mut self) -> Option<HashMap<PathBuf, Placing>> {
        self.thumbnails.placed(&mut self.placed)
    }

    /// Models that came in the folder, or came back in it.
    pub fn also(&self, paths: &[PathBuf]) {
        self.thumbnails.also(paths);
        self.thumbnails.look_again(paths);
    }

    /// Models that are not there: the pictures they had stay.
    pub fn without(&mut self, paths: &[PathBuf]) {
        self.thumbnails.without(paths);
        // They are asked for again if they come back.
        self.asked = None;
    }

    /// Files that were saved again, models or what they are made of.
    pub fn look_again(&self, paths: &[PathBuf]) {
        self.thumbnails.look_again(paths);
    }

    /// The model that is looked at goes first: nothing is made until [`Self::go_on`].
    pub fn wait(&mut self) {
        if self.hold.is_none() {
            self.hold = Some(self.thumbnails.hold());
        }
    }

    pub fn go_on(&mut self) {
        self.hold = None;
    }

    /// The window begins an image.
    pub fn begin(&mut self) {
        self.frame += 1;
        self.left = AT_ONCE;
        self.is_behind = false;
        self.were_awaited = mem::take(&mut self.awaited);
        // The window draws all of itself again when its device is replaced.
        // One without Vulkan draws none: the place of the model says it for all of them.
        let device = (self.device)().filter(|it| !it.is_lost() && it.without_vulkan().is_none());
        let device = device.as_ref();
        let device = device.map(|device| (device.device(), device.queue(), device.shadows()));
        self.thumbnails.draw_with(device);
    }

    /// What to show of a model now, `width` pixels of the screen wide.
    pub fn look(&mut self, path: &Path, width: f32, now: Instant) -> Shown {
        let picture = match self.thumbnails.get(path) {
            Some(Thumbnail::Unshown { reason, what }) => {
                return Shown::Unshown(reason, SharedString::from(what.to_string()));
            }
            Some(Thumbnail::Picture(picture)) => Some(picture),
            None => None,
        };
        if let Some(picture) = picture {
            let by = divided_by(picture.width, width);
            let of = Arc::downgrade(&picture);
            let old = self.images.get(path);
            let is_right = old.is_some_and(|old| old.by == by && old.of.ptr_eq(&of));
            if !is_right && self.left == 0 {
                self.is_behind = true;
            } else if !is_right && let Some(image) = reduced(&picture, by) {
                self.left -= 1;
                let image = Arc::new(image);
                #[cfg(test)]
                self.made.push(image.clone());
                let came = match old {
                    Some(old) => old.came,
                    None => self.were_awaited.contains(path).then_some(now),
                };
                let new = Image {
                    image,
                    of,
                    by,
                    came,
                    frame: self.frame,
                };
                let old = self.images.insert(path.to_owned(), new);
                self.gone.extend(old.map(|old| old.image));
            }
        }
        // One that is no longer right stays until the new one is there.
        if let Some(image) = self.images.get_mut(path) {
            image.frame = self.frame;
            return Shown::Picture(image.image.clone(), image.came);
        }
        self.awaited.insert(path.to_owned());
        Shown::Awaited {
            is_being_made: self.thumbnails.is_being_made(path),
        }
    }

    /// The size that the file of a model says, None when it has none. None outside as long as that is not
    /// known. Nothing is asked for.
    pub fn size(&self, path: &Path) -> Option<Option<Size>> {
        let size = self.thumbnails.size(path);
        let is_unshown = || {
            let thumbnail = self.thumbnails.get(path);
            matches!(thumbnail, Some(Thumbnail::Unshown { .. }))
        };
        (size.is_some() || is_unshown()).then_some(size)
    }

    /// The image of a model, if it is there already: nothing is asked for.
    pub fn there(&self, path: &Path) -> Option<Arc<RenderImage>> {
        self.images.get(path).map(|image| image.image.clone())
    }

    /// The models in sight, the first to make first. Nothing is asked for twice.
    pub fn in_sight(&mut self, paths: Vec<PathBuf>) {
        if self.asked.as_ref() != Some(&paths) {
            self.thumbnails.in_sight(&paths);
            self.asked = Some(paths);
        }
    }

    /// The images that are not let go.
    #[cfg(test)]
    pub fn kept(&self) -> Vec<Arc<RenderImage>> {
        let images = self.images.values();
        images.map(|image| image.image.clone()).collect()
    }

    #[cfg(test)]
    pub fn asked(&self) -> &[PathBuf] {
        self.asked.as_deref().unwrap_or_default()
    }

    #[cfg(test)]
    pub fn is_being_made(&self, path: &Path) -> bool {
        self.thumbnails.is_being_made(path)
    }

    /// Whether a place is drawn empty.
    #[cfg(test)]
    pub fn has_awaited(&self) -> bool {
        !self.awaited.is_empty()
    }

    /// The window has built its image: those far from sight are let go. Whether another one is
    /// needed for those that are left to make.
    pub fn end(&mut self, window: &mut Window) -> bool {
        let frame = self.frame;
        let away = self.images.iter().filter(|(_, image)| image.frame != frame);
        let away = away.map(|(path, image)| (image.frame, path.clone()));
        let mut away: Vec<_> = away.collect();
        if away.len() > AROUND {
            away.sort_unstable();
            away.truncate(away.len() - AROUND);
            let old = away.iter().filter_map(|(_, path)| self.images.remove(path));
            self.gone.extend(old.map(|old| old.image));
        }
        for image in self.gone.drain(..) {
            // The window waits by itself until it is not painted any more.
            let _ = window.drop_image(image);
        }
        self.is_behind
    }
}

/// By how much a picture `wide` pixels wide is divided to still fill `width` of them.
fn divided_by(wide: u32, width: f32) -> u32 {
    let fills = |by: &u32| wide as f32 / *by as f32 >= width;
    [8, 4, 2].into_iter().find(fills).unwrap_or(1)
}

/// The place of a picture that is not there yet, of its shape.
pub fn nothing() -> Arc<RenderImage> {
    Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(4, 3))]))
}

/// The average of each square of `by` pixels: the window alone would skip some of them.
pub fn reduced(picture: &Picture, by: u32) -> Option<RenderImage> {
    let (width, height) = (picture.width / by, picture.height / by);
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0; 4];
            for line in y * by..(y + 1) * by {
                let first = ((line * picture.width + x * by) * 4) as usize;
                let line = picture.rgba.get(first..first + (by * 4) as usize)?;
                for pixel in line.as_chunks::<4>().0 {
                    for (sum, value) in sum.iter_mut().zip(pixel) {
                        *sum += u32::from(*value);
                    }
                }
            }
            let [red, green, blue, alpha] = sum.map(|sum| (sum / (by * by)) as u8);
            // In the order the window wants them.
            pixels.extend([blue, green, red, alpha]);
        }
    }
    let image = RgbaImage::from_raw(width, height, pixels)?;
    Some(RenderImage::new(vec![Frame::new(image)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_as_large_as_it_is_shown() {
        assert_eq!(divided_by(384, 48.0), 8);
        assert_eq!(divided_by(384, 96.0), 4);
        assert_eq!(divided_by(384, 97.0), 2);
        assert_eq!(divided_by(384, 193.0), 1);
        assert_eq!(divided_by(384, 500.0), 1);

        let mut rgba = [10, 20, 30, 255].repeat(8);
        rgba[..4].copy_from_slice(&[50, 20, 30, 255]);
        let picture = Picture {
            width: 4,
            height: 2,
            rgba,
        };
        let image = reduced(&picture, 2).unwrap();
        let expected = [30, 20, 20, 255, 30, 20, 10, 255];
        assert_eq!(image.as_bytes(0), Some(expected.as_slice()));
        let cut = Picture {
            rgba: vec![0; 7],
            ..picture
        };
        assert!(reduced(&cut, 1).is_none());
    }
}
