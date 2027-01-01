//! The pictures of the variants in the library. Each is drawn from the file of its model with what
//! its own file says, as in the list over the view: one after the other, only those that are in
//! sight, and never while something is read for who looks.

use std::collections::HashMap;
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use gpui_kit::{AppContext, Context, RenderImage, SharedString, Task};
use kassets_core::changes::Changes;
use kassets_core::scripts::is_script;
use kassets_core::variants::Variants;

use super::Library;
use super::setting::Artist;
use crate::output::message_line;
use crate::window::pictures::Shown;

/// More are not held than those seen last.
const MOST: usize = 128;

/// By how much the picture of a row is divided, and the one of a tile.
const IN_ROW: u32 = 4;
const IN_TILE: u32 = 2;

/// The path of a model, and the file of its variant.
pub type Key = (PathBuf, SharedString);

#[derive(Default)]
pub struct Shots {
    made: HashMap<Key, Shot>,
    /// Those in sight, the first to be made at the start.
    sight: Vec<Key>,
    /// The one that is being made. Dropped with the folder, which stops it.
    making: Option<(Key, Task<()>)>,
    /// Goes up with what is in sight.
    turn: u64,
    /// By how much they are divided now.
    by: u32,
}

struct Shot {
    /// None when it cannot be made.
    image: Option<Arc<RenderImage>>,
    /// When it came, if its place was seen empty.
    came: Option<Instant>,
    changes: Changes,
    by: u32,
    due: Due,
    /// When it was in sight last.
    turn: u64,
}

#[derive(Clone, Copy, PartialEq)]
enum Due {
    No,
    /// If its file says something else.
    Read,
    Drawn,
}

impl Shots {
    /// Another folder is opened. What nobody shows any more.
    pub fn leave(&mut self) -> Vec<Arc<RenderImage>> {
        let made = mem::take(self).made.into_values();
        made.filter_map(|shot| shot.image).collect()
    }

    pub fn look(&self, key: &Key) -> Shown {
        let shot = self.made.get(key);
        match shot.and_then(|shot| Some((shot.image.clone()?, shot.came))) {
            Some((image, came)) => Shown::Picture(image, came),
            None => Shown::Awaited {
                is_being_made: self
                    .making
                    .as_ref()
                    .is_some_and(|(making, _)| making == key),
            },
        }
    }

    /// The files of the variants may say something else.
    pub fn look_again(&mut self) {
        for shot in self.made.values_mut() {
            if shot.due == Due::No {
                shot.due = Due::Read;
            }
        }
    }

    /// These models, or what they wear, are not what they were.
    pub fn draw_again(&mut self, is_other: impl Fn(&Path) -> bool) {
        for ((model, _), shot) in &mut self.made {
            if is_other(model) {
                shot.due = Due::Drawn;
            }
        }
    }

    /// Textures look another way on all of them. The one that is being made is given up.
    pub fn draw_all_again(&mut self) {
        self.draw_again(|_| true);
        self.making = None;
    }

    /// What is in sight, for rows or for tiles.
    pub fn in_sight(&mut self, keys: Vec<Key>, is_grid: bool) {
        self.by = if is_grid { IN_TILE } else { IN_ROW };
        self.turn += 1;
        for key in &keys {
            if let Some(shot) = self.made.get_mut(key) {
                shot.turn = self.turn;
            }
        }
        self.sight = keys;
    }

    /// These are in sight too, and nothing is made of them.
    pub fn stay(&mut self, keys: impl IntoIterator<Item = Key>) {
        for key in keys {
            if let Some(shot) = self.made.get_mut(&key) {
                shot.turn = self.turn;
            }
        }
    }

    /// The next one to make, and what its picture was made of if that may still be right.
    fn next(&self) -> Option<(Key, Option<Changes>)> {
        self.sight.iter().find_map(|key| {
            let Some(shot) = self.made.get(key) else {
                return Some((key.clone(), None));
            };
            // One that is too small for its tile is made again, and none for being too large.
            let is_small = shot.image.is_some() && shot.by > self.by;
            match shot.due {
                Due::Drawn => Some((key.clone(), None)),
                _ if is_small => Some((key.clone(), None)),
                Due::Read => Some((key.clone(), Some(shot.changes.clone()))),
                Due::No => None,
            }
        })
    }

    /// Lets go of those seen the longest ago.
    fn prune(&mut self) -> Vec<Arc<RenderImage>> {
        let over = self.made.len().saturating_sub(MOST);
        if over == 0 {
            return Vec::new();
        }
        let mut old: Vec<(u64, Key)> = (self.made.iter())
            .filter(|(_, shot)| shot.turn < self.turn)
            .map(|(key, shot)| (shot.turn, key.clone()))
            .collect();
        old.sort();
        let gone = old.into_iter().take(over);
        let gone = gone.filter_map(|(_, key)| self.made.remove(&key)?.image);
        gone.collect()
    }
}

/// What was made of a variant.
enum Made {
    /// Its file says what it said.
    Same,
    Picture(Changes, Option<Arc<RenderImage>>),
}

impl Library {
    /// Makes the next picture of a variant, if one is due and nobody waits for something else.
    pub(super) fn shots_go_on(&mut self, cx: &mut Context<Self>) {
        let is_held = self.view.read(cx).is_setting_moved() || self.is_awaiting();
        if self.varying.shots.making.is_some() || is_held || self.pictures.is_none() {
            return;
        }
        let Some((key, before)) = self.varying.shots.next() else {
            return;
        };
        let (Some(folder), Some(file)) = (self.folder().cloned(), self.file_of(&key.0)) else {
            return;
        };
        let view = self.view.read(cx);
        let Some(sitter) = view.sitter(&file) else {
            return;
        };
        let artist = Artist {
            device: sitter.device,
            queue: sitter.queue,
            shadows: sitter.shadows,
            renderer: Arc::default(),
            folder,
            scripts: self.loader.scripts().clone(),
            typed: view.typed(),
            textures: self.varying.textures,
        };
        // One that is gone is drawn from where it is now.
        let model = self.moving.only(&key.0).unwrap_or(&key.0).clone();
        let (made, by) = (key.clone(), self.varying.shots.by);
        let task = cx.spawn(async move |library, cx| {
            let (from, file) = (model.clone(), made.1.clone());
            let with = artist.clone();
            let read = cx.background_spawn(async move {
                let variants = Variants::of(&with.folder).ok()?;
                let changes = variants.open(&file).ok()?.changes;
                // A script that may not run gives none: there is nothing to say of it.
                let is_drawn = !is_script(&from) || with.scripts.may_run(&with.folder);
                Some((changes, is_drawn))
            });
            let picture = match read.await {
                None => Made::Picture(Changes::default(), None),
                Some((changes, _)) if before.as_ref() == Some(&changes) => Made::Same,
                Some((changes, false)) => Made::Picture(changes, None),
                Some((changes, true)) => {
                    let drawn = artist.read(&model, &changes, by, cx).await;
                    let drawn = drawn.unwrap_or_else(|why| {
                        let what = format!("a variant has no picture: {why}");
                        message_line("warning", None, None, &what);
                        None
                    });
                    Made::Picture(changes, drawn)
                }
            };
            // The window may be closed.
            let _ = library.update(cx, |library, cx| library.shot(made, picture, by, cx));
        });
        self.varying.shots.making = Some((key, task));
        cx.notify();
    }

    fn shot(&mut self, key: Key, made: Made, by: u32, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let shots = &mut self.varying.shots;
        shots.making = None;
        match made {
            Made::Same => {
                if let Some(shot) = shots.made.get_mut(&key) {
                    shot.due = Due::No;
                }
            }
            Made::Picture(changes, image) => {
                let before = shots.made.remove(&key).and_then(|shot| shot.image);
                let shot = Shot {
                    came: before.is_none().then_some(now),
                    image,
                    changes,
                    by,
                    due: Due::No,
                    turn: shots.turn,
                };
                shots.made.insert(key, shot);
                let gone = shots.prune();
                for picture in before.into_iter().chain(gone) {
                    self.varying.gone(Some(picture));
                }
            }
        }
        cx.notify();
        self.shots_go_on(cx);
    }
}
