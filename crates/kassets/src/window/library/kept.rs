//! What is tried on the models outlives their tabs and the window: it goes to the disk after each
//! gesture, comes back with its model, and is only thrown away when the user says so.
//!
//! A trial belongs to its model, or to one of its variants. Its first change gives the model a tab,
//! marked by a dot; closing that tab asks what becomes of the trial, with its picture. Quitting asks
//! nothing.

use std::collections::{HashMap, HashSet};
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_design_system::{Question, QuestionPicture, Toast, toast};
use gpui_kit::{App, AppContext, Context, IntoElement, RenderImage, SharedString, Task, Window};
use kassets_core::Folder;
use kassets_core::changes::Changes;
use kassets_core::changes::text::{At, Wrong};
use kassets_core::trials::{Listed, TrialError};

use super::setting::Artist;
use super::unsaved::{self, Lost};
use super::variants::Came;
use super::written::{self, Heard, Place, Read, Written};
use super::{Library, text};
use crate::output::{message_line, shown};
use crate::window::pictures;
use crate::window::rows::Row;
use crate::window::said::sentence;
use crate::window::tabs::{Id, LIBRARY};
use crate::window::trials::{Changed, Moved};
use crate::window::variants::{self, Of};

/// Changes that come closer than this are written together.
const GATHERED: Duration = Duration::from_millis(200);

/// How long a model waits for its trial. Past that it is shown as it was opened, and the trial is put
/// on it when it comes.
pub const PATIENCE: Duration = Duration::from_secs(2);

/// What the tab of a model says when something is tried on it, and when a script is typed in it.
const NOT_KEPT: &str = "Changes not kept";
const NOT_SAVED: &str = "Script not saved";

/// The toast of a trial that is not written.
const NOT_WRITTEN: &str = "trial-not-written";

#[derive(Default)]
pub struct Kept {
    /// Goes up with each folder: what is read for the one before is not for the next.
    round: u64,
    /// The models that were looked at, by their files from the folder.
    known: HashMap<SharedString, Known>,
    /// Those on which something is tried and not kept, and on which of their variants.
    tried: HashMap<PathBuf, HashSet<Option<String>>>,
    /// Those whose file was said to be wrong.
    told: HashSet<Name>,
    /// Those another window has changed too, which was said.
    disputed: HashSet<Name>,
    /// The loader has answered, and its model waits for its trial.
    pub is_answered: bool,
    is_writing: bool,
    /// There is more to write since.
    is_due: bool,
    /// It was said that the disk refuses: once is enough.
    is_refused: bool,
    /// The models beside which a script is typed and not saved.
    pub unsaved: HashSet<PathBuf>,
    /// Scripts are being saved, or a save is taken back: one at a time.
    pub is_saving: bool,
    /// It was said that a text cannot be kept.
    pub is_text_refused: bool,
    /// The tab to close, still drawn while the question goes away.
    leaving: Option<Leaving>,
    is_asked: bool,
    /// The disk does not answer before the test closes this.
    #[cfg(test)]
    pub stuck: Option<async_channel::Receiver<()>>,
}

/// What tells a trial from the others of a folder: its model, and its variant.
type Name = (PathBuf, Option<String>);

struct Known {
    row: Row,
    /// Its trial is on its way from the disk.
    is_coming: bool,
    /// What the window had when it was asked for.
    before: HashMap<Of, Changes>,
    /// Ends that wait. Dropped when the model is asked for again.
    _late: Option<Task<()>>,
}

struct Leaving {
    /// What is drawn for another question is not for this one.
    number: u64,
    tab: Id,
    row: Row,
    file: SharedString,
    /// How much is not kept, when it can be counted.
    counted: Option<String>,
    /// The place of the picture until it is there. None when there will not be one.
    picture: Option<Arc<RenderImage>>,
    /// The texts that are not saved. When there are some, the question is about them.
    lost: Vec<Lost>,
    /// Something is tried on the model.
    is_tried: bool,
}

impl Kept {
    /// Another folder is opened.
    pub fn leave(&mut self) {
        *self = Self {
            round: self.round + 1,
            is_writing: self.is_writing,
            is_due: self.is_due,
            is_refused: self.is_refused,
            is_text_refused: self.is_text_refused,
            #[cfg(test)]
            stuck: self.stuck.take(),
            ..Self::default()
        };
    }

    /// Another question takes the place of the last one: its number, and the picture that nobody
    /// shows any more.
    fn leave_the_last(&mut self) -> (u64, Option<Arc<RenderImage>>) {
        let before = self.leaving.take();
        let number = before.as_ref().map_or(0, |before| before.number + 1);
        (number, before.and_then(|before| before.picture))
    }

    /// Whether something is not kept on a model, or on one of its variants.
    pub fn is_tried(&self, model: &Path) -> bool {
        self.tried.contains_key(model)
    }

    /// What waits on a model, for its dot.
    pub fn unkept(&self, model: &Path) -> Option<&'static str> {
        match self.unsaved.contains(model) {
            true => Some(NOT_SAVED),
            false => self.is_tried(model).then_some(NOT_KEPT),
        }
    }

    pub fn round(&self) -> u64 {
        self.round
    }

    /// A model that was looked at.
    pub fn row(&self, file: &str) -> Option<Row> {
        self.known.get(file).map(|known| known.row.clone())
    }

    pub fn is_tried_on(&self, model: &Path, variant: Option<&str>) -> bool {
        let tried = self.tried.get(model);
        tried.is_some_and(|tried| tried.contains(&variant.map(str::to_owned)))
    }

    /// The models that were looked at, by their files from the folder.
    pub fn known(&self) -> impl Iterator<Item = (&SharedString, &Path)> {
        let known = self.known.iter();
        known.map(|(file, known)| (file, known.row.place.path.as_path()))
    }

    /// The window waits for an answer: its own keys do nothing.
    pub fn is_asked(&self) -> bool {
        self.is_asked
    }

    /// What the question says: how much is not kept, and what becomes of it.
    pub fn sentence(&self) -> String {
        let after = "What is tried on it can stay with it, and be there the next time.";
        let counted = self.leaving.as_ref().and_then(|it| it.counted.as_ref());
        match counted {
            Some(counted) => format!("{}: {counted}. {after}", variants::NOT_KEPT),
            None => after.to_owned(),
        }
    }

    #[cfg(test)]
    pub fn lost_lines(&self) -> Vec<String> {
        let lost = self.leaving.iter().flat_map(|leaving| &leaving.lost);
        lost.flat_map(Lost::said).collect()
    }

    #[cfg(test)]
    pub fn picture(&self) -> Option<&Arc<RenderImage>> {
        self.leaving.as_ref()?.picture.as_ref()
    }

    pub fn mark(&mut self, model: &Path, variant: Option<&str>, is_tried: bool) {
        let variant = variant.map(str::to_owned);
        if is_tried {
            let tried = self.tried.entry(model.to_owned()).or_default();
            tried.insert(variant);
        } else if let Some(tried) = self.tried.get_mut(model) {
            tried.remove(&variant);
            if tried.is_empty() {
                self.tried.remove(model);
            }
        }
    }
}

/// How a trial is called when it is spoken of.
pub fn called(place: &Place) -> SharedString {
    let model = Row::of(place.folder.root(), place.model.clone()).name;
    match &place.variant {
        Some(variant) => format!("{} of {model}", shown(&variant.name)).into(),
        None => model,
    }
}

impl Library {
    pub(super) fn file_of(&self, model: &Path) -> Option<SharedString> {
        let root = self.folder()?.root();
        Some(text(model.strip_prefix(root).unwrap_or(model)))
    }

    /// Where what is tried on a model, or on one of its variants, goes on the disk.
    pub(super) fn place_of(&self, model: &Path, of: &Of, cx: &App) -> Option<Place> {
        let variant = self.view.read(cx).trials.variants.get(of).cloned();
        Some(Place {
            folder: self.folder()?.clone(),
            model: model.to_owned(),
            variant,
        })
    }

    /// The model that is wanted comes with its variants and with what was tried on them: they are
    /// asked for too, unless something goes on here already.
    pub(super) fn ask_trial(&mut self, cx: &mut Context<Self>) {
        let (Some(folder), Some(row)) = (self.folder().cloned(), self.wanted().cloned()) else {
            return;
        };
        let model = row.place.path.clone();
        let Some(file) = self.file_of(&model) else {
            return;
        };
        let trials = &self.view.read(cx).trials;
        let mut all = vec![Of::opened(&file)];
        let variants = trials.variants.list(&file).iter();
        all.extend(variants.map(|variant| Of::on(&file, variant)));
        let is_used = all.iter().any(|of| trials.is_used(of));
        let before = all.into_iter().map(|of| {
            let changes = trials.of(&of).cloned().unwrap_or_default();
            (of, changes)
        });
        let known = Known {
            row,
            is_coming: !is_used,
            before: before.collect(),
            _late: (!is_used).then(|| self.trial_is_late(file.clone(), cx)),
        };
        self.kept.known.insert(file.clone(), known);
        if is_used {
            return;
        }
        let round = self.kept.round;
        let (disk, index) = (self.back.disk(), self.varying.index());
        #[cfg(test)]
        let stuck = self.kept.stuck.clone();
        cx.spawn(async move |library, cx| {
            #[cfg(test)]
            if let Some(stuck) = stuck {
                let _ = stuck.recv().await;
            }
            let from = model.clone();
            let read = cx.background_spawn(async move {
                Came::read(disk.as_deref(), &folder, &from, index.as_deref(), None)
            });
            let read = read.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.kept.round == round {
                    library.trials_read(&file, &model, read, cx);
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

    fn trials_read(
        &mut self,
        file: &SharedString,
        model: &Path,
        came: Came,
        cx: &mut Context<Self>,
    ) {
        let Some(known) = self.kept.known.get_mut(file) else {
            return;
        };
        known.is_coming = false;
        self.came(file, model, came, cx);
        self.say_gone(cx);
        self.answered_before(cx);
    }

    /// What the disk has of a trial.
    pub(super) fn trial_read(
        &mut self,
        of: &Of,
        place: &Place,
        read: Result<Read, TrialError>,
        cx: &mut Context<Self>,
    ) {
        let name = called(place);
        match read {
            Ok(Read {
                changes,
                moved,
                heard,
            }) => {
                self.say_heard(&name, place, &heard, cx);
                let trials = &self.view.read(cx).trials;
                let is_used = trials.is_used(of);
                let now = trials.of(of).cloned().unwrap_or_default();
                let known = self.kept.known.get(&of.file);
                let before = known.and_then(|known| known.before.get(of).cloned());
                let before = before.unwrap_or_else(|| place.as_kept());
                if !is_used {
                    self.put_trial(of, &place.model, (changes, moved), cx);
                } else if changes != now && changes != before {
                    // Something was done here since, from what is not on the disk any more.
                    if let Some(disk) = self.back.disk() {
                        disk.dispute(place);
                    }
                    self.write_trials_soon(cx);
                }
            }
            // These are only of use to say once there is something to write.
            Err(TrialError::NotUtf8 | TrialError::Model(_)) => {}
            Err(error) => {
                self.say_refused(&name, &place.model, &error, cx);
            }
        }
    }

    /// What the loader said while the trial was waited for.
    fn answered_before(&mut self, cx: &mut Context<Self>) {
        self.ask_if_due(cx);
        if mem::take(&mut self.kept.is_answered) {
            self.answered(cx);
        }
    }

    /// What is tried on a model or on a variant is this.
    fn put_trial(
        &mut self,
        of: &Of,
        model: &Path,
        (changes, moved): (Changes, Option<Moved>),
        cx: &mut Context<Self>,
    ) {
        let is_unkept = self.view.update(cx, |view, cx| {
            view.trials.put(of, changes, moved);
            cx.notify();
            view.trials.is_unkept(of)
        });
        self.kept.mark(model, of.variant.as_deref(), is_unkept);
        cx.notify();
    }

    /// The trials of the folder, before anything is asked for.
    pub(super) fn trials_listed(&mut self, listed: Listed) {
        for file in &listed.unread {
            let what = "this trial does not say its model";
            message_line("warning", Some(&file.to_string_lossy()), None, what);
        }
        for tried in listed.models {
            match &tried.variant {
                // It is one of the model once that is looked at.
                Some(variant) if !variant.is_there => self.kept.mark(&tried.path, None, true),
                variant => {
                    let variant = variant.as_ref().map(|it| it.file.as_str());
                    self.kept.mark(&tried.path, variant, true);
                }
            }
        }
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
        self.varying.tries += 1;
        for changed in &changed {
            let known = self.kept.known.get(&changed.of.file);
            let Some(row) = known.map(|known| known.row.clone()) else {
                continue;
            };
            let model = &row.place.path;
            let variant = changed.of.variant.as_deref();
            self.kept.mark(model, variant, changed.is_unkept);
            // What is looked at stays, and so does the keyboard.
            if changed.is_unkept && self.tabs.of(model).is_none() {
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

    fn give(&self, all: Vec<Changed>) {
        let (Some(disk), Some(folder)) = (self.back.disk(), self.folder()) else {
            return;
        };
        for changed in all {
            if let Some(known) = self.kept.known.get(&changed.of.file) {
                let place = Place {
                    folder: folder.clone(),
                    model: known.row.place.path.clone(),
                    variant: changed.variant,
                };
                disk.give_on(place, changed.changes, changed.moved);
            }
        }
    }

    pub(super) fn write_trials_soon(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn trials_written(&mut self, written: Vec<Written>, cx: &mut Context<Self>) {
        let mut is_done = false;
        let mut refused = None;
        for written in written {
            let place = &written.place;
            let name = called(place);
            self.say_heard(&name, place, &written.heard, cx);
            match &written.result {
                Ok(()) => {
                    is_done = true;
                    self.settled_with_the_other(place, cx);
                }
                Err(TrialError::Changed) => {
                    if self.kept.disputed.insert(place.name()) {
                        written.say();
                        self.say_disputed(name, place.clone(), cx);
                    }
                }
                Err(_) => refused = Some((name, written)),
            }
        }
        match refused {
            Some((name, written)) => {
                if let Err(error) = &written.result {
                    self.say_refused(&name, &written.place.model, error, cx);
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

    fn say_heard(&mut self, name: &str, place: &Place, heard: &Heard, cx: &mut Context<Self>) {
        if let Some(aside) = &heard.set_aside {
            let file = aside.file.file_name().unwrap_or_default();
            let failure = Toast::failure(format!("What was tried on {name} cannot be read"));
            let why = sentence(&aside.why.to_string());
            let file = shown(&file.to_string_lossy());
            let place = aside.file.to_string_lossy();
            message_line("warning", Some(&place), None, &format!("set aside: {why}"));
            toast(failure.detail(format!("{why} Its file is now {file}.")), cx);
        }
        self.say_wrong(name, place, &heard.wrong, cx);
    }

    /// What is left out of a trial, or of a variant. Once.
    pub(super) fn say_wrong(
        &mut self,
        name: &str,
        place: &Place,
        all: &[Wrong],
        cx: &mut Context<Self>,
    ) {
        if let Some(first) = all.first()
            && self.kept.told.insert(place.name())
        {
            let title = title_of(name, all);
            for wrong in all {
                let model = place.model.to_string_lossy();
                message_line(
                    "warning",
                    Some(&model),
                    None,
                    &format!("its changes, {wrong}"),
                );
            }
            let first = shown(&first.to_string());
            let detail = format!("The others are there. First, {first}.");
            toast(Toast::failure(title).detail(detail), cx);
        }
    }

    fn say_disputed(&mut self, name: SharedString, place: Place, cx: &mut Context<Self>) {
        let key = dispute_key(&place);
        let (library, other) = (cx.weak_entity(), cx.weak_entity());
        let its = place.clone();
        let failure = Toast::failure(format!("Another window has changed {name} too"))
            .detail("What is tried here is not written until you choose.")
            .primary_action("Keep this one", move |_, cx: &mut App| {
                let _ = library.update(cx, |library, cx| {
                    library.keep_this_one(place.clone(), cx);
                });
            })
            .action("Take the other", move |_, cx: &mut App| {
                let _ = other.update(cx, |library, cx| {
                    library.take_the_other(its.clone(), cx);
                });
            });
        toast(failure.keyed(key), cx);
    }

    /// There is only one trial of a model again.
    fn settled_with_the_other(&mut self, place: &Place, cx: &mut Context<Self>) {
        if self.kept.disputed.remove(&place.name()) {
            toast::withdraw(&dispute_key(place), cx);
        }
    }

    fn keep_this_one(&mut self, place: Place, cx: &mut Context<Self>) {
        let Some(disk) = self.back.disk() else { return };
        // What is refused again is said again.
        self.kept.disputed.remove(&place.name());
        self.kept.is_refused = false;
        cx.spawn(async move |library, cx| {
            let written = cx.background_spawn(async move { disk.write_over(&place) });
            let written: Vec<Written> = written.await.into_iter().collect();
            let _ = library.update(cx, |library, cx| library.trials_written(written, cx));
        })
        .detach();
    }

    fn take_the_other(&mut self, place: Place, cx: &mut Context<Self>) {
        let Some(disk) = self.back.disk() else { return };
        self.kept.disputed.remove(&place.name());
        let is_here = self.folder().map(Folder::root) == Some(place.folder.root());
        let file = self.file_of(&place.model).filter(|_| is_here);
        let round = self.kept.round;
        cx.spawn(async move |library, cx| {
            let from = place.clone();
            let read = cx.background_spawn(async move { disk.read_other(&from) });
            let read = read.await;
            let _ = library.update(cx, |library, cx| {
                let Some(file) = file.filter(|_| library.kept.round == round) else {
                    return;
                };
                let of = match &place.variant {
                    Some(variant) => Of::on(&file, variant),
                    None => Of::opened(&file),
                };
                match read {
                    Ok(read) => {
                        library.put_trial(&of, &place.model, (read.changes, read.moved), cx);
                    }
                    Err(error) => {
                        library.say_refused(&called(&place), &place.model, &error, cx);
                    }
                }
            });
        })
        .detach();
    }

    /// Closes a tab, whatever asks for it. When what its model wears is not kept, it is asked first
    /// what becomes of that. What waits on its other variants stays there.
    pub(super) fn close(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        // A hand that is still on a control, or on the keys, has done what it did.
        self.view.update(cx, |view, cx| {
            view.trials.finish();
            view.take_all_typed(cx);
        });
        self.keep_trials(cx);
        self.keep_texts(cx);
        let row = self.tabs.row(id).cloned();
        let tried = row.filter(|row| {
            let model = &row.place.path;
            self.file_of(model).is_some_and(|file| {
                let worn = self.view.read(cx).trials.variants.worn(&file);
                self.kept.is_tried_on(model, worn.variant.as_deref())
            })
        });
        let row = self.tabs.row(id);
        if row.is_some_and(|row| self.kept.unsaved.contains(&row.place.path)) {
            return self.ask_of_texts(id, tried.is_some(), cx);
        }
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
        let (number, picture) = self.kept.leave_the_last();
        if let Some(picture) = picture {
            // It is a texture of the window, which nobody shows any more.
            let _ = window.drop_image(picture);
        }
        let view = self.view.read(cx);
        let worn = view.trials.variants.worn(&file);
        let changes = view.trials.of(&worn).cloned();
        let counted = changes.as_ref();
        let counted = counted.and_then(|changes| view.trials.counted(&worn, changes));
        let sitter = view.sitter(&file);
        let model = row.place.path.clone();
        let place = self.place_of(&model, &worn, cx);
        self.kept.is_asked = true;
        self.kept.leaving = Some(Leaving {
            number,
            tab,
            row,
            file,
            counted,
            picture: sitter.is_some().then(pictures::nothing),
            lost: Vec::new(),
            is_tried: true,
        });
        cx.notify();
        let Some(sitter) = sitter else { return };
        let (disk, round) = (self.back.disk(), self.kept.round);
        // What is shown says all of it.
        let changes = changes.or_else(|| sitter.seen.is_some().then(Changes::default));
        let artist = Artist {
            device: sitter.device,
            queue: sitter.queue,
            folder,
            scripts: self.loader.scripts().clone(),
            typed: self.view.read(cx).typed(),
        };
        cx.spawn(async move |library, cx| {
            let changes = cx.background_spawn(async move {
                // A tab that was not shown yet.
                let read = || disk?.read(&place?).ok().map(|it| it.changes);
                changes.or_else(read).unwrap_or_default()
            });
            let changes = changes.await;
            let is_asked = |library: &Library| {
                let leaving = library.kept.leaving.as_ref();
                library.kept.round == round && leaving.is_some_and(|it| it.number == number)
            };
            let _ = library.update(cx, |library, cx| {
                if !is_asked(library) {
                    return;
                }
                let counted = library.view.read(cx).trials.counted(&worn, &changes);
                let leaving = library.kept.leaving.as_mut();
                // One that was answered goes away as it was read.
                if let Some(leaving) = leaving.filter(|it| it.counted.is_none()) {
                    leaving.counted = counted;
                    cx.notify();
                }
            });
            let drawn = match sitter.seen {
                Some(seen) if seen.choices == *changes.choices() => {
                    artist.draw(seen.ready, seen.looks, 1, cx).await
                }
                _ => artist.read(&model, &changes, 1, cx).await,
            };
            let drawn = drawn.unwrap_or_else(|error| {
                let what = format!("the question has no picture: {error}");
                message_line("warning", None, None, &what);
                None
            });
            let _ = library.update(cx, |library, cx| {
                if !is_asked(library) {
                    return;
                }
                if let Some(leaving) = &mut library.kept.leaving {
                    leaving.picture = drawn;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The same, about the texts that are not saved. The trial stays with the model: one question is
    /// enough.
    pub(super) fn ask_with(
        &mut self,
        tab: Id,
        row: Row,
        lost: Vec<Lost>,
        is_tried: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(file) = self.file_of(&row.place.path) else {
            return;
        };
        let (number, picture) = self.kept.leave_the_last();
        self.varying.gone(picture);
        self.kept.is_asked = true;
        self.kept.leaving = Some(Leaving {
            number,
            tab,
            row,
            file,
            counted: None,
            picture: None,
            lost,
            is_tried,
        });
        cx.notify();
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
        let question = Question::new("leave", format!("Close {name}?")).open(self.kept.is_asked);
        let lost = leaving.filter(|leaving| !leaving.lost.is_empty());
        let question = match lost {
            Some(leaving) => question
                .sentence(unsaved::sentence_of(&leaving.lost, leaving.is_tried))
                .body(unsaved::lines_of(&leaving.lost, cx))
                .action("Save", on(Self::save_it))
                .danger("Do not save", on(Self::throw_it_away)),
            None => question
                .sentence(self.kept.sentence())
                .pictures(picture)
                .action("Close and leave it", on(Self::leave_it))
                .danger("Throw away", on(Self::throw_it_away)),
        };
        question.on_cancel(on(|library, _, cx| {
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

    /// Its texts are written in their files, and it loses its tab.
    fn save_it(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !mem::take(&mut self.kept.is_asked) {
            return;
        }
        cx.notify();
        if let Some(leaving) = &self.kept.leaving {
            let of = (leaving.tab, leaving.row.place.path.clone());
            self.save_and_leave(of, window, cx);
        }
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
        if !leaving.lost.is_empty() {
            self.throw_texts(&model, window, cx);
            return self.close_tab(tab, window, cx);
        }
        let worn = self.view.read(cx).trials.variants.worn(&file);
        let Some(place) = self.place_of(&model, &worn, cx) else {
            return;
        };
        self.put_trial(&worn, &model, (place.as_kept(), None), cx);
        if let Some(disk) = self.back.disk() {
            // The one of another window stays with the model.
            let is_other = disk.throw(place.clone());
            self.kept.mark(&model, worn.variant.as_deref(), is_other);
        }
        self.settled_with_the_other(&place, cx);
        self.write_trials_soon(cx);
        self.close_tab(tab, window, cx);
    }
}

/// What is not understood, by what it is.
fn title_of(name: &str, all: &[Wrong]) -> String {
    let settings = all
        .iter()
        .filter(|wrong| !matches!(wrong.at, At::Change(_)));
    let what = match settings.count() {
        0 => "change",
        many if many == all.len() => "setting",
        _ => "line",
    };
    match all.len() {
        1 => format!("1 {what} of {name} is not understood"),
        many => format!("{many} {what}s of {name} are not understood"),
    }
}

fn dispute_key(place: &Place) -> String {
    let variant = place.variant.as_ref().map(|it| it.file.as_str());
    let model = place.model.to_string_lossy();
    format!("trial-disputed-{model}-{}", variant.unwrap_or_default())
}
