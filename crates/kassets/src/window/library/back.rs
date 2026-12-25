//! What comes back at the next start: the window as it was, and each folder with its tabs, their
//! cameras, its search and its list.
//!
//! What there is to keep is gathered when nothing has moved for a moment, and written away from the
//! thread of the window. It is gathered once more when another folder is opened and when the window
//! closes. The favourites wait for nothing: each change of them is written as it is made.

use std::collections::BTreeSet;
use std::fmt::Display;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use gpui_kit::{App, AppContext, Context, SharedString, Window, WindowBounds, px, size};
use kassets_core::looks::Pictures;
use kassets_core::state::{self, FolderState, Tab, WindowState};
use kassets_core::trials::Trials;
use kassets_core::unsaved::Unsaved;

use super::unsaved::Texts;
use super::written::Disk;
use super::{Library, text};
use crate::output::message_line;
use crate::window::choice::How;
use crate::window::pose::Pose;
use crate::window::rows::Row;
use crate::window::tabs::LIBRARY;

/// What is there is written once it was the same twice, this far apart.
const SETTLED: Duration = Duration::from_secs(1);

/// Reads and writes the files. None of it is done on the thread of the window while there is one.
pub struct Keeper {
    /// `state.toml`. The files of the folders are found from it.
    state: PathBuf,
    waiting: Mutex<Waiting>,
    /// Held while a file is read or written: the last to be written is the last that was put.
    files: Mutex<()>,
    trials: Arc<Disk>,
    texts: Arc<Texts>,
}

#[derive(Default)]
struct Waiting {
    window: Option<WindowState>,
    folders: Vec<(PathBuf, FolderState)>,
    /// The oldest first.
    stars: Vec<Stars>,
}

/// Models of a folder that become its favourites, or no longer are.
struct Stars {
    root: PathBuf,
    /// From the folder.
    models: Vec<PathBuf>,
    are_favourites: bool,
}

impl Keeper {
    pub fn new(state: PathBuf) -> Self {
        Self {
            trials: Arc::new(Disk::new(Trials::beside(&state))),
            texts: Arc::new(Texts::new(Unsaved::beside(&state))),
            state,
            waiting: Mutex::default(),
            files: Mutex::default(),
        }
    }

    /// The window as it was closed.
    pub fn window(&self) -> WindowState {
        let _files = lock(&self.files);
        let window = state::window(&self.state);
        self.say("the size of the window is not known", window)
            .unwrap_or_default()
    }

    /// The folder is the last one.
    fn opened(&self, root: &Path) {
        let _files = lock(&self.files);
        let kept = state::keep_last_folder(&self.state, root);
        self.say("the last folder is not kept", kept);
    }

    /// The folder as it was left. None the first time.
    fn folder(&self, root: &Path) -> Option<FolderState> {
        let _files = lock(&self.files);
        let folder = state::folder(&self.state, root);
        self.say("the folder opens as the first time", folder)?
    }

    /// Writes what was put. What is put meanwhile is for the next time.
    pub fn write(&self) {
        let _files = lock(&self.files);
        let Waiting {
            window,
            folders,
            stars,
        } = std::mem::take(&mut *lock(&self.waiting));
        if let Some(window) = window {
            let kept = state::keep_window(&self.state, &window);
            self.say("the size of the window is not kept", kept);
        }
        for (root, folder) in folders {
            let kept = state::keep_folder(&self.state, &root, &folder);
            self.say("the folder is not kept as it is", kept);
        }
        for it in stars {
            let kept = state::keep_favourites(&self.state, &it.root, &it.models, it.are_favourites);
            self.say("the favourites are not kept", kept);
        }
    }

    /// What the window left as it closed.
    pub fn end(&self) {
        self.write();
        self.trials.clone().end();
        self.texts.clone().end();
    }

    /// Nothing here stops the window: it only opens as the first time.
    fn say<T>(&self, what: impl Display, done: io::Result<T>) -> Option<T> {
        done.map_err(|error| {
            let state = self.state.to_string_lossy();
            message_line("warning", Some(&state), None, &format!("{what}: {error}"));
        })
        .ok()
    }
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where a window opens that was closed like this.
pub fn bounds(kept: WindowState, cx: &App) -> WindowBounds {
    let size = size(px(kept.width), px(kept.height));
    let usual = WindowBounds::centered(None, size, cx);
    match kept.is_maximized {
        true => WindowBounds::Maximized(usual.get_bounds()),
        false => usual,
    }
}

fn state_of(window: &Window) -> WindowState {
    let bounds = window.inner_window_bounds();
    let size = bounds.get_bounds().size;
    WindowState {
        width: size.width.into(),
        height: size.height.into(),
        is_maximized: matches!(bounds, WindowBounds::Maximized(_)),
        // The view knows it.
        ..WindowState::default()
    }
}

/// What is known of what was kept, and what of it did not come back yet.
pub struct Back {
    /// None when there is nowhere to write.
    keeper: Option<Arc<Keeper>>,
    window: WindowState,
    /// Something may have changed, and is looked at in a moment.
    is_stirred: bool,
    /// What there was then.
    seen: Option<Kept>,
    written: Option<Kept>,
    /// The chosen model, until it is in the list.
    chosen: Option<PathBuf>,
    /// The first model in sight, until the list is there and goes to it.
    pub(super) first: Option<PathBuf>,
    /// The first model of the list was chosen for want of another.
    pub(super) is_first_chosen: bool,
    /// The chosen model is the one of the last time, and the list did not go where it is yet.
    pub(super) is_brought: bool,
}

#[derive(Clone, PartialEq)]
struct Kept {
    window: WindowState,
    root: PathBuf,
    folder: FolderState,
}

impl Back {
    pub fn new(keeper: Option<Arc<Keeper>>, window: &Window) -> Self {
        Self {
            keeper,
            window: state_of(window),
            is_stirred: false,
            seen: None,
            written: None,
            chosen: None,
            first: None,
            is_first_chosen: false,
            is_brought: false,
        }
    }

    /// Where the trials are. None when there is nowhere to write.
    pub(super) fn disk(&self) -> Option<Arc<Disk>> {
        self.keeper.as_ref().map(|keeper| keeper.trials.clone())
    }

    /// Where the pictures of the looks that are copied go. The same.
    pub(super) fn pictures(&self) -> Option<Pictures> {
        let keeper = self.keeper.as_ref();
        keeper.map(|keeper| Pictures::beside(&keeper.state))
    }

    /// Where the texts that are not saved are. The same.
    pub(super) fn texts(&self) -> Option<Arc<Texts>> {
        self.keeper.as_ref().map(|keeper| keeper.texts.clone())
    }

    /// What reads a folder in the background, and what it says of it.
    pub(super) fn reader(&self) -> Reader {
        Reader(self.keeper.clone())
    }

    /// Another folder is opened.
    pub(super) fn leave(&mut self) {
        self.seen = None;
        self.written = None;
        self.chosen = None;
        self.first = None;
        self.is_first_chosen = false;
        self.is_brought = false;
    }

    /// Leaves out what is already written.
    fn put(&mut self, kept: Kept) {
        let Some(keeper) = &self.keeper else { return };
        let written = self.written.as_ref();
        let mut waiting = lock(&keeper.waiting);
        if written.map(|written| written.window) != Some(kept.window) {
            waiting.window = Some(kept.window);
        }
        if written.map(|written| (&written.root, &written.folder))
            != Some((&kept.root, &kept.folder))
        {
            waiting.folders.retain(|(root, _)| *root != kept.root);
            waiting
                .folders
                .push((kept.root.clone(), kept.folder.clone()));
        }
        drop(waiting);
        self.written = Some(kept);
    }
}

pub(super) struct Reader(Option<Arc<Keeper>>);

impl Reader {
    /// The one before is written first: it may be the same.
    pub fn left(&self) {
        if let Some(keeper) = &self.0 {
            keeper.write();
        }
    }

    pub fn folder(&self, root: &Path) -> Option<Box<FolderState>> {
        self.0.as_ref()?.folder(root).map(Box::new)
    }

    pub fn opened(&self, root: &Path) {
        if let Some(keeper) = &self.0 {
            keeper.opened(root);
        }
    }
}

impl Library {
    /// Something may have changed. Called at each image: it costs nothing.
    pub(super) fn stir(&mut self, cx: &mut Context<Self>) {
        if self.back.is_stirred || self.back.keeper.is_none() {
            return;
        }
        self.back.is_stirred = true;
        cx.spawn(async move |library, cx| {
            cx.background_executor().timer(SETTLED).await;
            // The window may be closed.
            let _ = library.update(cx, Self::settled);
        })
        .detach();
    }

    fn settled(&mut self, cx: &mut Context<Self>) {
        self.back.is_stirred = false;
        let now = self.kept(cx);
        if now.is_none() || now == self.back.written {
            self.back.seen = None;
        } else if now == self.back.seen {
            self.set_down(cx);
            let reader = self.back.reader();
            cx.background_spawn(async move { reader.left() }).detach();
        } else {
            // It may still be moving.
            self.back.seen = now;
            self.stir(cx);
        }
    }

    /// Gathers what there is to write, which the next [`Keeper::write`] does.
    pub(super) fn set_down(&mut self, cx: &App) {
        self.back.seen = None;
        if let Some(kept) = self.kept(cx) {
            self.back.put(kept);
        }
    }

    pub(super) fn resized(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.back.window = state_of(window);
        self.stir(cx);
    }

    /// None as long as the folder is not there.
    fn kept(&self, cx: &App) -> Option<Kept> {
        let root = self.folder()?.root();
        let below = |path: &Path| path.strip_prefix(root).unwrap_or(path).to_owned();
        let view = self.view.read(cx);
        let look = |id, path: &Path| {
            let is_in_view = view.tab() == id;
            let pose = if is_in_view {
                &view.pose
            } else {
                self.tabs.pose(id)
            };
            pose.look(&text(path))
        };
        let tabs = self.tabs.models().map(|(id, row)| {
            let path = below(&row.place.path);
            let look = look(id, &path);
            Tab { path, look }
        });
        let used = self.tabs.used().map(|row| Some(below(&row?.place.path)));
        let chosen = self.rows.chosen().map(|place| &place.path);
        let chosen = chosen.or(self.back.chosen.as_ref());
        let chosen = chosen.map(|path| below(path));
        let first = match self.back.first.as_ref().filter(|_| self.is_untouched()) {
            Some(first) => Some(below(first)),
            None => self.first_in_sight().map(|row| below(&row.place.path)),
        };
        let (list_width, grid_width, is_grid) = self.widths.kept();
        let folder = FolderState {
            tabs: tabs.collect(),
            used: used.collect(),
            library: look(LIBRARY, chosen.as_deref().unwrap_or(Path::new(""))),
            chosen,
            words: self.rows.text().to_owned(),
            category: self.chosen_category().map(str::to_owned),
            first,
            list_width: Some(list_width),
            grid_width,
            is_grid,
            // They are written by themselves.
            favourites: BTreeSet::new(),
        };
        Some(Kept {
            window: WindowState {
                has_panel: view.is_panel_wanted(),
                ..self.back.window
            },
            root: root.to_owned(),
            folder,
        })
    }

    /// Writes at once that these models became favourites, or no longer are.
    pub(super) fn keep_favourites(
        &self,
        paths: &[PathBuf],
        are_favourites: bool,
        cx: &mut Context<Self>,
    ) {
        let (Some(keeper), Some(folder)) = (&self.back.keeper, self.folder()) else {
            return;
        };
        let root = folder.root();
        let below = |path: &PathBuf| path.strip_prefix(root).unwrap_or(path).to_owned();
        lock(&keeper.waiting).stars.push(Stars {
            root: root.to_owned(),
            models: paths.iter().map(below).collect(),
            are_favourites,
        });
        let reader = self.back.reader();
        cx.background_spawn(async move { reader.left() }).detach();
    }

    /// Nobody scrolled nor chose since the folder is opened: the list may still go to its place.
    pub(super) fn is_untouched(&self) -> bool {
        !self.is_used && self.list.scrolled() <= 0.0
    }

    /// The folder is there again. Its tabs are there at once, and the model of the one that is shown
    /// is asked for. The list comes by itself, whatever the time a model takes.
    pub(super) fn restore(&mut self, kept: FolderState, cx: &mut Context<Self>) {
        let Some(root) = self.folder().map(|folder| folder.root().to_owned()) else {
            return;
        };
        self.widths
            .restore(kept.list_width, kept.grid_width, kept.is_grid);
        let favourites = kept.favourites.into_iter();
        self.rows
            .set_favourites(favourites.map(|path| root.join(path)));
        self.choose_category(kept.category, cx);
        // Unless something else is typed already.
        if self.rows.text().is_empty() {
            self.back.first = kept.first.map(|path| root.join(path));
            if self.rows.search(&kept.words) {
                self.finding.put(kept.words);
            }
        }

        for Tab { path, look } in kept.tabs {
            let pose = Pose::of(&look, text(&path));
            let path = root.join(path);
            if self.tabs.of(&path).is_none() {
                let id = self.tabs.open(Row::of(&root, path));
                self.tabs.keep(id, &pose);
            }
        }
        let file = kept.chosen.as_deref().map(text);
        let file: SharedString = file.unwrap_or_default();
        self.tabs.keep(LIBRARY, &Pose::of(&kept.library, file));
        self.back.chosen = kept.chosen.map(|path| root.join(path));
        self.tabs.show(LIBRARY);
        for path in kept.used {
            let id = match path {
                Some(path) => self.tabs.of(&root.join(path)),
                None => Some(LIBRARY),
            };
            if let Some(id) = id {
                self.tabs.show(id);
            }
        }

        let shown = self.tabs.shown();
        let pose = self.tabs.pose(shown).clone();
        self.view.update(cx, |view, cx| view.begin(shown, pose, cx));
        // Another folder: the list is there, or is not. It does not slide.
        self.openings += 1;
        if !self.tabs.is_library() {
            self.takes_focus = true;
            self.ask(cx);
        }
    }

    /// The list has more models. The one that was chosen is chosen again when it comes, or else the
    /// first one is.
    pub(super) fn choose_first(&mut self, is_whole: bool, cx: &mut Context<Self>) {
        if self.rows.chosen().is_some() {
            return;
        }
        if let Some(chosen) = &self.back.chosen {
            // One that is an export since is under its script.
            let chosen = self.rows.script_of(chosen).unwrap_or(chosen).to_owned();
            if self.rows.choose_path(&chosen) {
                self.back.chosen = None;
                self.back.is_brought = true;
                self.follow_files(cx);
                if self.tabs.is_library() {
                    self.ask(cx);
                }
                return cx.notify();
            }
            if !is_whole {
                return;
            }
            self.back.chosen = None;
        }
        self.back.is_first_chosen = true;
        self.show(0, How::Alone, cx);
    }
}
