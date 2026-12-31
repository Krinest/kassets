//! What other tools change in the opened folder, while one of its models is looked at.
//!
//! Which change is one of the model is not decided here: after any of them the loader is asked again,
//! which looks at the files the model was read from, away from the window, and gives the same model
//! when none changed. So a texture, a missing one that comes, and a change that nobody told of are
//! all seen in one way.

use std::mem;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{AppContext, Context, Task};
use kassets_core::by_hand::is_by_hand;
use kassets_core::scripts::{is_luau, is_script};
use kassets_core::watch::{Changes, Watcher};
use kassets_core::{Folder, is_model, is_texture};
use kassets_render::Unread;

use super::{Library, Page};
use crate::output::message_line;

/// How long an error waits before it is said, when a change led to it: a tool may write in several
/// times, further apart than the [quiet](kassets_core::watch::QUIET) of the watch. It is counted from
/// the first error, so that a file that is broken again and again is told too.
pub const PATIENCE: Duration = Duration::from_secs(5);

/// What is known of the disk, and what the loader was last asked for.
#[derive(Default)]
pub struct Again {
    /// Tells the window that there is something to take. None when folders are not watched.
    pub(super) wake: Option<Arc<dyn Fn() + Send + Sync>>,
    /// Dropped with the folder, which ends it.
    watcher: Option<Watcher>,
    /// Some changes are not told: the folder is looked at when the window comes back.
    pub(super) is_blind: bool,
    /// Until the loader answers.
    pub(super) asked: Option<Asked>,
    /// Something changed since the loader was asked.
    is_due: bool,
    pub(super) held: Option<Held>,
    /// The last error that was said, until the model is read.
    said: Option<Unread>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// The model was chosen, or its tab shown.
    Chosen,
    Changed,
}

/// An error that is not said yet.
pub struct Held {
    error: Unread,
    /// It waited enough, but the model was being read again.
    is_over: bool,
    _timer: Task<()>,
}

impl Again {
    /// Another folder is opened.
    pub fn leave(&mut self) {
        *self = Self {
            wake: self.wake.take(),
            ..Self::default()
        };
    }

    /// The folder is there. Its watch is set up in the background.
    pub fn follow(&mut self, folder: &Folder) {
        let Some(wake) = self.wake.clone() else {
            return;
        };
        match Watcher::new(folder, move || wake()) {
            Ok(watcher) => self.watcher = Some(watcher),
            Err(error) => {
                let what = format!("the folder is not watched: {error}");
                message_line("warning", None, None, &what);
                self.is_blind = true;
            }
        }
    }

    /// A model is asked for by who looks: what is known of the one before is of no use.
    pub fn choose(&mut self) {
        self.asked = Some(Asked::Chosen);
        self.held = None;
        self.said = None;
    }

    /// The model is there.
    pub fn read(&mut self) {
        self.held = None;
        self.said = None;
    }
}

/// Every file that is said to have changed in some way.
fn moved_or_saved(changes: &Changes) -> impl Iterator<Item = &PathBuf> {
    let moved = changes.added.iter().chain(&changes.removed);
    moved.chain(&changes.changed)
}

impl Library {
    /// The folders opened from now on are watched. `wake` is called in another thread, and tells the
    /// window to call [`Self::woken`].
    pub fn watch(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        self.again.wake = Some(Arc::new(wake));
    }

    /// The loader or the watch has something to say, or a picture of the list changes.
    pub fn woken(&mut self, cx: &mut Context<Self>) {
        self.answered(cx);
        self.guest_answered(cx);
        self.new_answered(cx);
        self.hear_checks(cx);
        self.hear_engine(cx);
        self.sort_shapes(cx);
        self.follow_placed(cx);
        let changes = self.again.watcher.as_ref().and_then(Watcher::take);
        if let Some(changes) = changes {
            self.changed(&changes, cx);
        }
        self.follow_sizes(cx);
        self.view.update(cx, |view, cx| view.woken(cx));
        if self.pictures.is_some() && self.tabs.is_library() {
            cx.notify();
        }
    }

    /// All that the watch says comes here.
    pub(super) fn changed(&mut self, changes: &Changes, cx: &mut Context<Self>) {
        if changes.gone {
            // Its files did not leave it one by one.
            return self.is_away(cx);
        }
        self.again.is_blind |= changes.unwatched.is_some();
        // This list is only of use to find pictures. A model that comes or goes may change whose they
        // are, which is seen the next time: listing all again for each one would be long.
        let mut moved = changes.added.iter().chain(&changes.removed);
        let has_moved = moved.any(|path| !is_model(path));
        // What came between the first list and the start of the watch was never told.
        let has_begun = changes.began && !self.again.is_blind;
        if changes.list_again || has_moved || has_begun {
            self.list_again(cx);
        }
        if changes.list_again || has_moved {
            self.renew_pictures();
        }
        let mut all = moved_or_saved(changes);
        if changes.list_again || all.any(|path| is_texture(path)) {
            self.making.repainted();
            let saved: Vec<PathBuf> = changes.changed.iter().cloned().collect();
            self.view
                .update(cx, |view, cx| view.textures_changed(&saved, cx));
        }
        if changes.list_again || has_begun {
            self.following.look_at_all();
        }
        if changes.rules || changes.list_again || has_begun {
            self.models_changed();
            self.corrected_again(cx);
            self.limits_again(cx);
            self.pixels_again(cx);
        }
        if changes.variants || changes.list_again || has_begun {
            self.variants_again(cx);
        }
        if changes.views || changes.list_again || has_begun {
            self.views_again(cx);
        }
        if changes.references || changes.list_again || has_begun {
            self.references_again(cx);
        }
        if changes.looks || changes.list_again || has_begun {
            self.looks_again(cx);
        }
        self.follow_changes(changes, cx);
        // Any file may be one that went in an export, or one that was made.
        self.count_exports(cx);
        self.count_changed(cx);
        let is_kept = changes.rules || changes.variants || changes.textures;
        let is_another = moved_or_saved(changes).next().is_some();
        if is_kept || is_another || changes.list_again || has_begun {
            self.plan_again(cx);
        }
        // What a script that is running gives is of before.
        let has_script = moved_or_saved(changes).any(|path| is_luau(path) || is_by_hand(path));
        // It is made of the variants and the files that it may place too, of the data of a file, and of the
        // size that the project gives to one.
        let is_of_others = !self.view.read(cx).parts.tree().sources().is_empty();
        let is_data = |path: &PathBuf| {
            path.extension()
                .is_some_and(|it| it.eq_ignore_ascii_case("bin"))
        };
        let has_model = moved_or_saved(changes).any(|path| is_model(path) || is_data(path));
        if has_script || ((changes.variants || changes.rules || has_model) && is_of_others) {
            self.making.saved();
        }
        if has_script || changes.list_again || has_begun {
            self.view.update(cx, |view, cx| view.scripts_changed(cx));
        }
        self.look(has_script, cx);
        self.look_at_guest(cx);
    }

    /// The window has the focus again.
    pub(super) fn came_back(&mut self, cx: &mut Context<Self>) {
        // All that is read of a folder that is away is that it holds nothing.
        if self.following.is_gone() {
            return;
        }
        if self.again.is_blind {
            self.compare_soon(cx);
            self.variants_again(cx);
            self.looks_again(cx);
            self.views_again(cx);
            self.limits_again(cx);
            self.corrected_again(cx);
            self.references_again(cx);
            self.pixels_again(cx);
            self.count_exports(cx);
            self.count_changed(cx);
            self.plan_again(cx);
            self.view.update(cx, |view, cx| view.scripts_changed(cx));
        }
        // Also when it is watched: a texture in a hidden folder is not.
        self.look_again(cx);
        self.look_at_guest(cx);
    }

    /// Pictures that came since the folder was listed are found from now on.
    pub(super) fn list_again(&mut self, cx: &mut Context<Self>) {
        if let Page::Open(open) = &mut self.page
            && let Some(folder) = &mut open.folder
        {
            let again = folder.listed_again();
            self.view
                .update(cx, |view, cx| view.folder_again(&again, cx));
            let before = mem::replace(folder, again);
            // It may hold a hundred thousand names.
            cx.background_spawn(async move { drop(before) }).detach();
        }
    }

    /// Has the model that is shown read again if it changed. Nothing is said of it meanwhile.
    pub(super) fn look_again(&mut self, cx: &mut Context<Self>) {
        self.look(false, cx);
    }

    /// The same. When a script was saved, one that runs is stopped, and begins again.
    fn look(&mut self, has_script: bool, cx: &mut Context<Self>) {
        let (Some(folder), Some(row)) = (self.folder(), self.wanted()) else {
            return;
        };
        let path = row.place.path.clone();
        let is_script = is_script(&path);
        // It is asked for soon, with what was tried on it.
        if self.making.is_due() {
            return;
        }
        if self.again.asked.is_some() && !(is_script && has_script) {
            // What is being read may be from before the change, or from after.
            self.again.is_due = true;
            return;
        }
        let with = self.with(&path, cx);
        self.loader.ask_again(folder, &path, &with);
        self.making.ask(&path, &with);
        if let Some(pictures) = &mut self.pictures {
            pictures.wait();
        }
        self.again.asked.get_or_insert(Asked::Changed);
        self.again.is_due = false;
        if is_script {
            self.tell_run(&path, cx);
        }
    }

    /// What a hand said since the loader began is being made now.
    pub(super) fn goes_on(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.wanted().map(|row| row.place.path.clone()) else {
            return;
        };
        self.again.asked.get_or_insert(Asked::Changed);
        self.tell_run(&path, cx);
    }

    pub(super) fn is_awaiting(&self) -> bool {
        self.again.asked.is_some()
    }

    /// The loader has answered. Whether this is an error that is not said yet.
    pub(super) fn holds(&mut self, error: Option<&Unread>, cx: &mut Context<Self>) -> bool {
        let is_provoked = self.again.asked.take() == Some(Asked::Changed) || self.again.is_due;
        let Some(error) = error else {
            return false;
        };
        if !is_provoked {
            return false;
        }
        if self.again.said.as_ref() == Some(error) {
            self.again.held = None;
            return true;
        }
        // A script is written by hand: who saved it waits for what is wrong with it.
        if !matches!(error, Unread::File(_)) {
            self.again.held = None;
            return false;
        }
        match &mut self.again.held {
            Some(held) if held.is_over => return false,
            Some(held) => held.error = error.clone(),
            None => {
                let timer = cx.spawn(async move |library, cx| {
                    cx.background_executor().timer(PATIENCE).await;
                    // The window may be closed.
                    let _ = library.update(cx, Self::has_waited);
                });
                self.again.held = Some(Held {
                    error: error.clone(),
                    is_over: false,
                    _timer: timer,
                });
            }
        }
        true
    }

    /// What was held is said, unless the model is being read again: its answer decides.
    fn has_waited(&mut self, cx: &mut Context<Self>) {
        if self.again.asked.is_some() {
            if let Some(held) = &mut self.again.held {
                held.is_over = true;
            }
        } else if let Some(held) = self.again.held.take() {
            self.say(Err(held.error), cx);
        }
    }

    pub(super) fn refused(&mut self, error: &Unread) {
        self.again.held = None;
        self.again.said = Some(error.clone());
    }

    /// Looks at what changed while the loader was busy.
    pub(super) fn look_if_due(&mut self, cx: &mut Context<Self>) {
        if self.again.is_due {
            self.look_again(cx);
        }
    }
}
