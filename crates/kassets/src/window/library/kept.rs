//! What is tried on the models outlives their tabs and the window: it goes to the disk after each
//! gesture, comes back with its model, and is only thrown away when the user says so.
//!
//! A trial belongs to its model. Its first change gives the model a tab, marked by a dot; closing
//! that tab asks what becomes of the trial, with its picture. Quitting asks nothing.

use std::collections::{HashMap, HashSet};
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_design_system::{Question, QuestionPicture, Toast, toast};
use gpui_kit::{App, AppContext, Context, IntoElement, RenderImage, SharedString, Task, Window};
use kassets_core::changes::Changes;
use kassets_core::trials::{Listed, TrialError};
use kassets_core::{Folder, Limits};
use kassets_render::Portrait;

use super::written::{self, Heard, Read, Written};
use super::{Library, text};
use crate::output::{message_line, shown};
use crate::window::pictures;
use crate::window::rows::Row;
use crate::window::said::sentence;
use crate::window::tabs::{Id, LIBRARY};

/// Changes that come closer than this are written together.
const GATHERED: Duration = Duration::from_millis(200);

/// How long a model waits for its trial. Past that it is shown as it was opened, and the trial is put
/// on it when it comes.
pub const PATIENCE: Duration = Duration::from_secs(2);

/// What the tab of a model says when something is tried on it.
pub const NOT_KEPT: &str = "Changes not kept";

/// The toast of a trial that is not written.
const NOT_WRITTEN: &str = "trial-not-written";

#[derive(Default)]
pub struct Kept {
    /// Goes up with each folder: what is read for the one before is not for the next.
    round: u64,
    /// The models that were looked at, by their files from the folder.
    known: HashMap<SharedString, Known>,
    /// Those that are not as they were opened.
    tried: HashSet<PathBuf>,
    /// Those whose file was said to be wrong.
    told: HashSet<PathBuf>,
    /// Those another window has changed too, which was said.
    disputed: HashSet<PathBuf>,
    /// The loader has answered, and its model waits for its trial.
    pub is_answered: bool,
    is_writing: bool,
    /// There is more to write since.
    is_due: bool,
    /// It was said that the disk refuses: once is enough.
    is_refused: bool,
    /// The tab to close, still drawn while the question goes away.
    leaving: Option<Leaving>,
    is_asked: bool,
    /// The disk does not answer before the test closes this.
    #[cfg(test)]
    pub stuck: Option<async_channel::Receiver<()>>,
}

struct Known {
    row: Row,
    /// Its trial is on its way from the disk.
    is_coming: bool,
    /// What the window had when it was asked for.
    before: Changes,
    /// Ends that wait. Dropped when the model is asked for again.
    _late: Option<Task<()>>,
}

struct Leaving {
    /// What is drawn for another question is not for this one.
    number: u64,
    tab: Id,
    row: Row,
    file: SharedString,
    /// The place of the picture until it is there. None when there will not be one.
    picture: Option<Arc<RenderImage>>,
}

impl Kept {
    /// Another folder is opened.
    pub fn leave(&mut self) {
        *self = Self {
            round: self.round + 1,
            is_writing: self.is_writing,
            is_due: self.is_due,
            is_refused: self.is_refused,
            #[cfg(test)]
            stuck: self.stuck.take(),
            ..Self::default()
        };
    }

    pub fn is_tried(&self, model: &Path) -> bool {
        self.tried.contains(model)
    }

    /// The window waits for an answer: its own keys do nothing.
    pub fn is_asked(&self) -> bool {
        self.is_asked
    }

    #[cfg(test)]
    pub fn picture(&self) -> Option<&Arc<RenderImage>> {
        self.leaving.as_ref()?.picture.as_ref()
    }

    fn mark(&mut self, model: &Path, is_tried: bool) {
        if is_tried {
            self.tried.insert(model.to_owned());
        } else {
            self.tried.remove(model);
        }
    }
}

fn name_of(folder: &Folder, model: &Path) -> SharedString {
    Row::of(folder.root(), model.to_owned()).name
}

impl Library {
    fn file_of(&self, model: &Path) -> Option<SharedString> {
        let root = self.folder()?.root();
        Some(text(model.strip_prefix(root).unwrap_or(model)))
    }

    /// The model that is wanted comes with what was tried on it: that is asked for too, unless it
    /// goes on here already.
    pub(super) fn ask_trial(&mut self, cx: &mut Context<Self>) {
        let (Some(folder), Some(row)) = (self.folder().cloned(), self.wanted().cloned()) else {
            return;
        };
        let model = row.place.path.clone();
        let Some(file) = self.file_of(&model) else {
            return;
        };
        let trials = &self.view.read(cx).trials;
        let before = trials.of(&file).cloned().unwrap_or_default();
        let disk = self.back.disk().filter(|_| !trials.is_used(&file));
        let known = Known {
            row,
            is_coming: disk.is_some(),
            before,
            _late: disk.is_some().then(|| self.trial_is_late(file.clone(), cx)),
        };
        self.kept.known.insert(file.clone(), known);
        let Some(disk) = disk else { return };
        let round = self.kept.round;
        #[cfg(test)]
        let stuck = self.kept.stuck.clone();
        cx.spawn(async move |library, cx| {
            #[cfg(test)]
            if let Some(stuck) = stuck {
                let _ = stuck.recv().await;
            }
            let from = model.clone();
            let read = cx.background_spawn(async move { disk.read(&folder, &from) });
            let read = read.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.kept.round == round {
                    library.trial_read(&file, &model, read, cx);
                }
            });
        })
        .detach();
    }

    fn trial_is_late(&self, file: SharedString, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |library, cx| {
            cx.background_executor().timer(PATIENCE).await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if let Some(known) = library.kept.known.get_mut(&file)
                    && mem::take(&mut known.is_coming)
                {
                    library.answered_before(cx);
                }
            });
        })
    }

    /// Whether the model that is wanted would come without what was tried on it.
    pub(super) fn awaits_trial(&self) -> bool {
        let file = self.wanted().and_then(|row| self.file_of(&row.place.path));
        let known = file.and_then(|file| self.kept.known.get(&file));
        known.is_some_and(|known| known.is_coming)
    }

    fn trial_read(
        &mut self,
        file: &SharedString,
        model: &Path,
        read: Result<Read, TrialError>,
        cx: &mut Context<Self>,
    ) {
        let Some(known) = self.kept.known.get_mut(file) else {
            return;
        };
        known.is_coming = false;
        let before = known.before.clone();
        let name = known.row.name.clone();
        match read {
            Ok(Read { changes, heard }) => {
                self.say_heard(&name, model, &heard, cx);
                let trials = &self.view.read(cx).trials;
                let is_used = trials.is_used(file);
                let now = trials.of(file).cloned().unwrap_or_default();
                if !is_used {
                    self.put_trial(file, model, changes, cx);
                } else if changes != now && changes != before {
                    // Something was done here since, from what is not on the disk any more.
                    if let (Some(disk), Some(folder)) = (self.back.disk(), self.folder()) {
                        disk.dispute(folder, model);
                    }
                    self.write_trials_soon(cx);
                }
            }
            // These are only of use to say once there is something to write.
            Err(TrialError::NotUtf8 | TrialError::Model(_)) => {}
            Err(error) => {
                self.say_refused(&name, model, &error, cx);
            }
        }
        self.answered_before(cx);
    }

    /// What the loader said while the trial was waited for.
    fn answered_before(&mut self, cx: &mut Context<Self>) {
        if mem::take(&mut self.kept.is_answered) {
            self.answered(cx);
        }
    }

    /// The trial of a model is this one.
    fn put_trial(
        &mut self,
        file: &SharedString,
        model: &Path,
        changes: Changes,
        cx: &mut Context<Self>,
    ) {
        self.kept.mark(model, !changes.is_empty());
        self.view.update(cx, |view, cx| {
            view.trials.put(file, changes);
            cx.notify();
        });
        cx.notify();
    }

    /// The models of the folder that have a trial, before anything is asked for.
    pub(super) fn trials_listed(&mut self, listed: Listed) {
        for file in &listed.unread {
            let what = "this trial does not say its model";
            message_line("warning", Some(&file.to_string_lossy()), None, what);
        }
        // The window has no variant yet: only what was tried on the model as opened has its dot.
        let models = listed.models.into_iter().filter(|it| it.variant.is_none());
        let there = models.map(|model| model.path);
        self.kept.tried.extend(there);
    }

    /// The view was changed. After a gesture, whichever it was, the model has a tab and its trial
    /// goes to the disk.
    pub(super) fn keep_trials(&mut self, cx: &mut Context<Self>) {
        if !self.view.read(cx).trials.has_changed() {
            return;
        }
        let (changed, pose) = self.view.update(cx, |view, _| {
            (view.trials.take_changed(), view.pose.clone())
        });
        if changed.is_empty() {
            return;
        }
        for (file, changes) in &changed {
            let Some(row) = self.kept.known.get(file).map(|known| known.row.clone()) else {
                continue;
            };
            let model = &row.place.path;
            self.kept.mark(model, !changes.is_empty());
            // What is looked at stays, and so does the keyboard.
            if !changes.is_empty() && self.tabs.of(model).is_none() {
                self.tabs.open_behind(row, &pose);
            }
        }
        self.give(changed);
        self.write_trials_soon(cx);
        cx.notify();
    }

    /// The window closes, or opens another folder: a hand that is still on a control has done what
    /// it did.
    pub(super) fn give_trials(&mut self, cx: &mut App) {
        let changed = self.view.update(cx, |view, _| {
            view.trials.finish();
            view.trials.take_changed()
        });
        self.give(changed);
    }

    fn give(&self, changed: Vec<(SharedString, Changes)>) {
        let (Some(disk), Some(folder)) = (self.back.disk(), self.folder()) else {
            return;
        };
        for (file, changes) in changed {
            if let Some(known) = self.kept.known.get(&file) {
                disk.give(folder, &known.row.place.path, changes);
            }
        }
    }

    fn write_trials_soon(&mut self, cx: &mut Context<Self>) {
        let Some(disk) = self.back.disk() else { return };
        if self.kept.is_writing {
            self.kept.is_due = true;
            return;
        }
        self.kept.is_writing = true;
        cx.spawn(async move |library, cx| {
            cx.background_executor().timer(GATHERED).await;
            let written = cx.background_spawn(async move { disk.write() }).await;
            // The window may be closed: its end writes what waits.
            let _ = library.update(cx, |library, cx| {
                library.kept.is_writing = false;
                library.trials_written(written, cx);
                if mem::take(&mut library.kept.is_due) {
                    library.write_trials_soon(cx);
                }
            });
        })
        .detach();
    }

    fn trials_written(&mut self, written: Vec<Written>, cx: &mut Context<Self>) {
        let mut is_done = false;
        let mut refused = None;
        for written in written {
            let Written { folder, model, .. } = &written;
            let name = name_of(folder, model);
            self.say_heard(&name, model, &written.heard, cx);
            match &written.result {
                Ok(()) => {
                    is_done = true;
                    self.settled_with_the_other(model, cx);
                }
                Err(TrialError::Changed) => {
                    if self.kept.disputed.insert(model.clone()) {
                        written.say();
                        self.say_disputed(name, folder.clone(), model.clone(), cx);
                    }
                }
                Err(_) => refused = Some((name, written)),
            }
        }
        match refused {
            Some((name, written)) => {
                if let Err(error) = &written.result {
                    self.say_refused(&name, &written.model, error, cx);
                }
            }
            None if is_done && self.kept.is_refused => {
                self.kept.is_refused = false;
                toast::withdraw(NOT_WRITTEN, cx);
            }
            None => {}
        }
    }

    /// Once: what waits is tried again at the next change, and nothing more is said of it.
    fn say_refused(
        &mut self,
        name: &str,
        model: &Path,
        error: &TrialError,
        cx: &mut Context<Self>,
    ) {
        if mem::replace(&mut self.kept.is_refused, true) {
            return;
        }
        written::say(model, error);
        let failure = Toast::failure(format!("What is tried on {name} is not written"));
        let why = sentence(&error.to_string());
        let detail = format!("{why} It goes on in this window. The next change tries again.");
        toast(failure.detail(detail).keyed(NOT_WRITTEN), cx);
    }

    fn say_heard(&mut self, name: &str, model: &Path, heard: &Heard, cx: &mut Context<Self>) {
        if let Some(aside) = &heard.set_aside {
            let file = aside.file.file_name().unwrap_or_default();
            let failure = Toast::failure(format!("What was tried on {name} cannot be read"));
            let why = sentence(&aside.why.to_string());
            let file = shown(&file.to_string_lossy());
            let place = aside.file.to_string_lossy();
            message_line("warning", Some(&place), None, &format!("set aside: {why}"));
            toast(failure.detail(format!("{why} Its file is now {file}.")), cx);
        }
        if let Some(first) = heard.wrong.first()
            && self.kept.told.insert(model.to_owned())
        {
            let title = match heard.wrong.len() {
                1 => format!("1 change of {name} is not understood"),
                many => format!("{many} changes of {name} are not understood"),
            };
            for wrong in &heard.wrong {
                let place = model.to_string_lossy();
                message_line(
                    "warning",
                    Some(&place),
                    None,
                    &format!("its trial, {wrong}"),
                );
            }
            let first = shown(&first.to_string());
            let detail = format!("The others are there. First, {first}.");
            toast(Toast::failure(title).detail(detail), cx);
        }
    }

    fn say_disputed(
        &mut self,
        name: SharedString,
        folder: Folder,
        model: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let key = dispute_key(&model);
        let (library, other) = (cx.weak_entity(), cx.weak_entity());
        let (its_folder, its_model) = (folder.clone(), model.clone());
        let failure = Toast::failure(format!("Another window has changed {name} too"))
            .detail("What is tried here is not written until you choose.")
            .primary_action("Keep this one", move |_, cx: &mut App| {
                let _ = library.update(cx, |library, cx| {
                    library.keep_this_one(folder.clone(), model.clone(), cx);
                });
            })
            .action("Take the other", move |_, cx: &mut App| {
                let _ = other.update(cx, |library, cx| {
                    library.take_the_other(its_folder.clone(), its_model.clone(), cx);
                });
            });
        toast(failure.keyed(key), cx);
    }

    /// There is only one trial of a model again.
    fn settled_with_the_other(&mut self, model: &Path, cx: &mut Context<Self>) {
        if self.kept.disputed.remove(model) {
            toast::withdraw(&dispute_key(model), cx);
        }
    }

    fn keep_this_one(&mut self, folder: Folder, model: PathBuf, cx: &mut Context<Self>) {
        let Some(disk) = self.back.disk() else { return };
        // What is refused again is said again.
        self.kept.disputed.remove(&model);
        self.kept.is_refused = false;
        cx.spawn(async move |library, cx| {
            let written = cx.background_spawn(async move { disk.write_over(&folder, &model) });
            let written: Vec<Written> = written.await.into_iter().collect();
            let _ = library.update(cx, |library, cx| library.trials_written(written, cx));
        })
        .detach();
    }

    fn take_the_other(&mut self, folder: Folder, model: PathBuf, cx: &mut Context<Self>) {
        let Some(disk) = self.back.disk() else { return };
        self.kept.disputed.remove(&model);
        let is_here = self.folder().map(Folder::root) == Some(folder.root());
        let file = self.file_of(&model).filter(|_| is_here);
        let round = self.kept.round;
        cx.spawn(async move |library, cx| {
            let from = model.clone();
            let read = cx.background_spawn(async move { disk.read_other(&folder, &from) });
            let read = read.await;
            let _ = library.update(cx, |library, cx| {
                let Some(file) = file.filter(|_| library.kept.round == round) else {
                    return;
                };
                match read {
                    Ok(read) => library.put_trial(&file, &model, read.changes, cx),
                    Err(error) => library.say_refused(&file, &model, &error, cx),
                }
            });
        })
        .detach();
    }

    /// Closes a tab, whatever asks for it. One whose model is not as it was opened asks first what
    /// becomes of that.
    pub(super) fn close(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        // A hand that is still on a control has done what it did.
        self.view.update(cx, |view, _| view.trials.finish());
        self.keep_trials(cx);
        let row = self.tabs.row(id).cloned();
        let tried = row.filter(|row| self.kept.is_tried(&row.place.path));
        match tried {
            Some(row) => self.ask_to_leave(id, row, window, cx),
            None => self.close_tab(id, window, cx),
        }
    }

    fn ask_to_leave(&mut self, tab: Id, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(folder), Some(file)) = (self.folder().cloned(), self.file_of(&row.place.path))
        else {
            return;
        };
        let before = self.kept.leaving.take();
        let number = before.as_ref().map_or(0, |before| before.number + 1);
        if let Some(picture) = before.and_then(|before| before.picture) {
            // It is a texture of the window, which nobody shows any more.
            let _ = window.drop_image(picture);
        }
        let view = self.view.read(cx);
        let changes = view.trials.of(&file).cloned();
        let sitter = view.sitter(&file);
        let model = row.place.path.clone();
        self.kept.is_asked = true;
        self.kept.leaving = Some(Leaving {
            number,
            tab,
            row,
            file,
            picture: sitter.is_some().then(pictures::nothing),
        });
        cx.notify();
        let Some(sitter) = sitter else { return };
        let (disk, round) = (self.back.disk(), self.kept.round);
        cx.spawn(async move |library, cx| {
            let drawn = cx.background_spawn(async move {
                let portrait = Portrait {
                    device: &sitter.device,
                    queue: &sitter.queue,
                    folder: &folder,
                    limits: Limits::default(),
                };
                let drawn = match &sitter.seen {
                    Some((ready, looks)) => portrait.draw((**ready).as_ref(), looks),
                    None => {
                        // A tab that was not shown yet.
                        let read = || disk?.read(&folder, &model).ok().map(|it| it.changes);
                        let changes = changes.or_else(read).unwrap_or_default();
                        portrait.read(&model, &changes)
                    }
                };
                drawn.map(|picture| pictures::reduced(&picture, 1).map(Arc::new))
            });
            let drawn = drawn.await.unwrap_or_else(|error| {
                let what = format!("the question has no picture: {error}");
                message_line("warning", None, None, &what);
                None
            });
            let _ = library.update(cx, |library, cx| {
                let is_same = library.kept.round == round;
                let leaving = library.kept.leaving.as_mut();
                if let Some(leaving) = leaving.filter(|it| is_same && it.number == number) {
                    leaving.picture = drawn;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The question of a tab that is closed. It is drawn all the time, to come and go.
    pub(super) fn leaving(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let leaving = self.kept.leaving.as_ref();
        let name = leaving.map(|leaving| leaving.row.name.clone());
        let picture = leaving.and_then(|leaving| leaving.picture.clone());
        let picture = picture.map(|picture| QuestionPicture::new("tried", "As it is now", picture));
        let on = |answer: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let library = cx.weak_entity();
            move |window: &mut Window, cx: &mut App| {
                // It is what is drawn: it is there.
                let _ = library.update(cx, |library, cx| answer(library, window, cx));
            }
        };
        let name = name.unwrap_or_default();
        Question::new("leave", format!("Close {name}?"))
            .sentence("What is tried on it can stay with it, and be there the next time.")
            .open(self.kept.is_asked)
            .pictures(picture)
            .action("Close and leave it", on(Self::leave_it))
            .danger("Throw away", on(Self::throw_it_away))
            .on_cancel(on(|library, _, cx| {
                library.kept.is_asked = false;
                cx.notify();
            }))
    }

    /// The model keeps its trial, and loses its tab.
    fn leave_it(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !mem::take(&mut self.kept.is_asked) {
            return;
        }
        let tab = self.kept.leaving.as_ref().map_or(LIBRARY, |it| it.tab);
        self.close_tab(tab, window, cx);
    }

    fn throw_it_away(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !mem::take(&mut self.kept.is_asked) {
            return;
        }
        let Some(leaving) = &self.kept.leaving else {
            return;
        };
        let (tab, file) = (leaving.tab, leaving.file.clone());
        let model = leaving.row.place.path.clone();
        self.put_trial(&file, &model, Changes::default(), cx);
        if let (Some(disk), Some(folder)) = (self.back.disk(), self.folder()) {
            // The one of another window stays with the model.
            let is_other = disk.throw(folder, &model);
            self.kept.mark(&model, is_other);
        }
        self.settled_with_the_other(&model, cx);
        self.write_trials_soon(cx);
        self.close_tab(tab, window, cx);
    }
}

fn dispute_key(model: &Path) -> String {
    format!("trial-disputed-{}", model.to_string_lossy())
}
