//! What a hand can put down in the model that is looked at: the models of the folder, as a list, and the one that
//! is chosen there, which is read away from the window and after what is looked at. It is refused here when the
//! model that would hold it is in it: nothing is written, and no script runs with it.

use std::path::{Path, PathBuf};

use gpui_kit::{AppContext, Context, SharedString, Window};
use kassets_core::by_hand::writing::holds_itself;
use kassets_core::glam::Vec3;
use kassets_core::scripts::is_script;
use kassets_core::{Folder, project};
use kassets_render::{Loaded, Loader, Unread, With};

use super::Library;
use super::guests::{FILES, MOST};
use crate::output::shown;
use crate::window::pictures::Shown;
use crate::window::rows::Row;
use crate::window::variants::Of;
use crate::window::view::{Found, Offer, PutDown, Who};

#[derive(Default)]
pub struct Putting {
    /// Made with the first one.
    loader: Option<Loader>,
    /// The one that is read, by its name.
    asked: Option<(SharedString, PathBuf)>,
    /// How many were chosen, or given up: the last one is of use.
    turn: u64,
    /// The models that the list offers, whose pictures are asked for before those of the library.
    sight: Vec<PathBuf>,
}

/// How wide the picture of a row of the list is, as the kit draws it.
const PICTURE: f32 = 48.0;

impl Putting {
    /// Another folder is opened, or nothing is put down any more.
    pub fn leave(&mut self) {
        self.asked = None;
        self.turn += 1;
        if let Some(loader) = &self.loader {
            loader.leave();
        }
    }
}

impl Library {
    pub(super) fn put_asked(&mut self, asked: &PutDown, cx: &mut Context<Self>) {
        match asked {
            // What is offered is given at the next image, which has the window.
            PutDown::List => {}
            PutDown::Model(file) => {
                if let Err(why) = self.read_new(file, cx) {
                    self.new_is_read(Err(why), cx);
                }
            }
            PutDown::End => self.putting.leave(),
        }
        cx.notify();
    }

    /// Asks for a model as it is written, from what is typed in the scripts too.
    fn read_new(
        &mut self,
        file: &SharedString,
        cx: &mut Context<Self>,
    ) -> Result<(), SharedString> {
        self.putting.leave();
        let Some(folder) = self.folder() else {
            return Ok(());
        };
        let path = folder.root().join(file.as_ref());
        let row = self.rows.find(&path);
        let name = row.map_or_else(|| file.clone(), |row| row.name.clone());
        if self.putting.loader.is_none() {
            let loader = self.loader.beside();
            let loader = loader.map_err(|why| format!("{name} is not put down: {why}"))?;
            self.putting.loader = Some(loader);
        }
        let with = match is_script(&path) {
            true => With {
                typed: self.view.read(cx).typed(),
                ..With::default()
            },
            false => With::default(),
        };
        if let (Some(loader), Some(folder)) = (&self.putting.loader, self.folder()) {
            loader.ask_again(folder, &path, &with);
        }
        self.putting.asked = Some((name, path));
        Ok(())
    }

    /// The loader of what is put down may have an answer.
    pub(super) fn new_answered(&mut self, cx: &mut Context<Self>) {
        let Some(answer) = self.putting.loader.as_ref().and_then(Loader::take) else {
            return;
        };
        let Some((name, path)) = self.putting.asked.take() else {
            return;
        };
        let (Some(folder), Some(holder)) = (self.folder().cloned(), self.wanted()) else {
            return;
        };
        let holder = holder.place.path.clone();
        let loaded = match answer {
            Ok(loaded) => loaded,
            Err(error) => {
                let why = match error {
                    Unread::Untrusted(_) => "the scripts of its project are not run".to_owned(),
                    // The error says where it was: the name that the list had is enough.
                    _ if !path.exists() => "it is not there any more".to_owned(),
                    error => from_project(&shown(&error.to_string()), &folder),
                };
                let why = format!("{name} is not put down: {why}");
                return self.new_is_read(Err(why.into()), cx);
            }
        };
        let turn = self.putting.turn;
        // The disk may take its time.
        let found = cx.background_spawn(async move { found(&folder, &loaded, (&path, &holder)) });
        cx.spawn(async move |library, cx| {
            let found = found.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.putting.turn == turn {
                    let found = found
                        .unwrap_or_else(|why| Err(format!("{name} is not put down: {why}").into()));
                    library.new_is_read(found, cx);
                }
            });
        })
        .detach();
    }

    fn new_is_read(&mut self, found: Result<Found, SharedString>, cx: &mut Context<Self>) {
        self.view.update(cx, |view, cx| view.new_is_read(found, cx));
    }

    /// Says to the view what can be put down, as long as it is asked, with the pictures that are there. They are
    /// asked for as a list asks for its own: those at its top, in sight as it opens, first.
    pub(super) fn offer_to_put(&mut self, window: &Window, cx: &mut Context<Self>) {
        let view = self.view.read(cx);
        if !view.is_putting_listed() {
            self.putting.sight.clear();
            return;
        }
        let holder = view.shown().map(|shown| shown.file.clone());
        let (mut offers, paths): (Vec<Offer>, Vec<PathBuf>) = self
            .offers_to_put(&holder.unwrap_or_default())
            .into_iter()
            .unzip();
        if let Some(pictures) = &mut self.pictures {
            let now = cx.background_executor().now();
            let width = PICTURE * window.scale_factor();
            for (offer, path) in offers.iter_mut().zip(&paths) {
                offer.picture = match pictures.look(path, width, now) {
                    Shown::Picture(picture, _) => Some(picture),
                    Shown::Awaited { .. } | Shown::Unshown(..) => None,
                };
            }
        }
        self.putting.sight = paths;
        self.view.update(cx, |view, _| view.offer_to_put(offers));
    }

    /// The models in sight, after those of the list of what can be put down, which is over them.
    pub(super) fn with_put_first(&self, paths: Vec<PathBuf>) -> Vec<PathBuf> {
        let first = self.putting.sight.iter().cloned();
        first.chain(paths).collect()
    }

    /// The last models that were looked at, then the others by name, each as it is written, but for the one
    /// that would hold them, and for the exports. The files come after the scripts, which place them, and have
    /// some room whatever the number of these. Each with the path of its model.
    fn offers_to_put(&self, holder: &str) -> Vec<(Offer, PathBuf)> {
        let rows = &self.rows;
        // What was looked at is a copy of the row of then: the list says what is there now.
        let last = self.guests.last().iter();
        let last = last.filter(|row| row.place.variant.is_none());
        let last = last.filter_map(|row| rows.find(&row.place.path));
        let last = last.filter(|row| !rows.is_export(&row.place.path));
        let kept = rows.files().take(FILES).count();
        let mut offers = Vec::new();
        self.add_to_put(&mut offers, last.chain(rows.scripts()), holder, MOST - kept);
        self.add_to_put(&mut offers, rows.files(), holder, MOST);
        offers
    }

    /// Adds these to what is offered, each once, until there are so many.
    fn add_to_put<'a>(
        &self,
        offers: &mut Vec<(Offer, PathBuf)>,
        rows: impl Iterator<Item = &'a Row>,
        holder: &str,
        most: usize,
    ) {
        for row in rows {
            if offers.len() >= most {
                break;
            }
            let Some(file) = self.file_of(&row.place.path) else {
                continue;
            };
            let is_given = offers.iter().any(|(offer, _)| offer.who.of.file == file);
            // A file that is gone stays in the list for a while, and is not offered meanwhile.
            if !self.is_absent(row) && *file != *holder && !is_given {
                let offer = self.offer_to_put_of(row, &Of::opened(&file));
                offers.push((offer, row.place.path.clone()));
            }
        }
    }

    fn offer_to_put_of(&self, row: &Row, of: &Of) -> Offer {
        let line = match row.is_script() {
            true => row.folder.clone(),
            false => Some(match &row.folder {
                Some(folder) => format!("File · {} · {folder}", row.format).into(),
                None => format!("File · {}", row.format).into(),
            }),
        };
        Offer {
            who: Who {
                of: of.clone(),
                is_as_kept: false,
                is_now: false,
            },
            name: row.name.clone(),
            line,
            picture: None,
        }
    }
}

/// A text with the paths of the project made shorter: what is said of a file is said from the folder of the project,
/// and never with the place of that folder on this machine.
fn from_project(text: &str, folder: &Folder) -> String {
    let mut text = text.to_owned();
    for root in [project::root_of(folder), folder.root()] {
        // Its own path, then what is under it.
        text = text.replace(&*root.join("").to_string_lossy(), "");
        text = text.replace(&*root.to_string_lossy(), ".");
    }
    text
}

/// Where a model that was read is, and how high it is over its pivot, or the sentence that says why it cannot be
/// in `holder`. An error is one of the disk. For the background.
fn found(
    folder: &Folder,
    loaded: &Loaded,
    (path, holder): (&Path, &Path),
) -> Result<Result<Found, SharedString>, String> {
    // The project may be above the folder that is opened, as for a run.
    let project = Folder::open(project::root_of(folder)).map_err(|why| why.to_string())?;
    let locate = |path: &Path| project.locate(path).map_err(|why| why.to_string());
    let (path, holder) = (locate(path)?, locate(holder)?);
    let read = loaded.scripts();
    if let Some(why) = holds_itself(&project, (&path, &read), &holder) {
        return Ok(Err(why.into()));
    }
    let bounds = loaded.prepared.bounds;
    let bounds = bounds.ok_or("there is nothing to see in it")?;
    let mut roots = loaded.model.parts.iter().filter(|it| it.parent.is_none());
    // A file of several is placed by a part that holds them, whose pivot is the origin of the file.
    let pivot = match (roots.next(), roots.next()) {
        (Some(root), None) => root.pivot(),
        _ => Vec3::ZERO,
    };
    Ok(Ok(Found {
        path,
        low: bounds.min.y - pivot.y,
    }))
}
