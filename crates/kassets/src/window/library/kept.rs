//! What is tried on the models outlives their tabs and the window: it goes to the disk after each
//! gesture, comes back with its model, and is only thrown away when the user says so.
//!
//! A trial belongs to its model, or to one of its variants. Its first change gives the model a tab,
//! marked by a dot. Quitting asks nothing.

use std::collections::{HashMap, HashSet};
use std::mem;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_design_system::{Toast, toast};
use gpui_kit::{App, AppContext, Context, SharedString, Task};
use kassets_core::Folder;
use kassets_core::changes::Changes;
use kassets_core::changes::text::{At, Wrong};
use kassets_core::solids::grouped;
use kassets_core::trials::{Listed, TrialError};

use super::variants::Came;
use super::written::{self, Heard, Place, Read, Written};
use super::{Library, text};
use crate::output::{message_line, shown};
use crate::window::rows::Row;
use crate::window::said::sentence;
use crate::window::trials::{Changed, Moved};
use crate::window::variants::Of;

/// Changes that come closer than this are written together.
const GATHERED: Duration = Duration::from_millis(200);

/// How long a model waits for its trial. Past that it is shown as it was opened, and the trial is put
/// on it when it comes.
pub const PATIENCE: Duration = Duration::from_secs(2);

/// What the tab of a model says when something is tried on it, when a script is typed in it, and when a
/// picture of reference is tried beside it.
const NOT_KEPT: &str = "Changes not kept";
const NOT_SAVED: &str = "Script not saved";
const NOT_PICTURED: &str = "Picture not kept";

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
    pub is_refused: bool,
    /// The models beside which a script is typed and not saved.
    pub unsaved: HashSet<PathBuf>,
    /// The models whose picture of reference is not kept as it is.
    pub pictured: HashSet<PathBuf>,
    /// Scripts are being saved, or a save is taken back: one at a time.
    pub is_saving: bool,
    /// It was said that a text cannot be kept.
    pub is_text_refused: bool,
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

    /// Whether something is not kept on a model, or on one of its variants.
    pub fn is_tried(&self, model: &Path) -> bool {
        self.tried.contains_key(model)
    }

    /// What waits on a model, for its dot.
    pub fn unkept(&self, model: &Path) -> Option<&'static str> {
        if self.unsaved.contains(model) {
            return Some(NOT_SAVED);
        }
        let is_pictured = self.pictured.contains(model);
        let tried = self.is_tried(model).then_some(NOT_KEPT);
        tried.or(is_pictured.then_some(NOT_PICTURED))
    }

    pub fn round(&self) -> u64 {
        self.round
    }

    /// A model that was looked at.
    pub fn row(&self, file: &str) -> Option<Row> {
        self.known.get(file).map(|known| known.row.clone())
    }

    /// The models on which something is tried, with a tab or without, in no order.
    pub fn every_tried(&self) -> impl Iterator<Item = &Path> {
        self.tried.keys().map(PathBuf::as_path)
    }

    pub fn is_tried_on(&self, model: &Path, variant: Option<&str>) -> bool {
        let tried = self.tried.get(model);
        tried.is_some_and(|tried| tried.contains(&variant.map(str::to_owned)))
    }

    /// Whether a model was looked at, and its trials are here.
    pub fn has(&self, file: &str) -> bool {
        self.known.get(file).is_some_and(|known| !known.is_coming)
    }

    /// The trials of a model were read without looking at it.
    pub fn knows(&mut self, file: &SharedString, row: &Row) {
        self.known.entry(file.clone()).or_insert_with(|| Known {
            row: row.clone(),
            is_coming: false,
            before: HashMap::new(),
            _late: None,
        });
    }

    /// The models that were looked at, by their files from the folder.
    pub fn known(&self) -> impl Iterator<Item = (&SharedString, &Path)> {
        let known = self.known.iter();
        known.map(|(file, known)| (file, known.row.place.path.as_path()))
    }

    /// What is tried on a model is asked of the disk again.
    pub fn unmark(&mut self, model: &Path) {
        self.tried.remove(model);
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
                    if matches!(error, TrialError::Io(_) | TrialError::NotSetAside(..)) {
                        self.try_later(cx);
                    }
                }
            }
            None if is_done && self.kept.is_refused => {
                self.kept.is_refused = false;
                toast::withdraw(NOT_WRITTEN, cx);
                self.is_taken();
            }
            None => {}
        }
    }

    /// Once: what waits is [tried again](Self::try_later), and nothing more is said of it.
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
        let detail = format!("{why} It goes on in this window, and is tried again by itself.");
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
        // A command that kept the trial or gave it up writes it as a window does: which one did is not known.
        let failure = Toast::failure(format!("Something else has changed {name} too"))
            .detail(
                "Another window, or a command. What is tried here is not written until you choose.",
            )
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
    pub(super) fn settled_with_the_other(&mut self, place: &Place, cx: &mut Context<Self>) {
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
        many => format!(
            "{} {what}s of {name} are not understood",
            grouped(many as u64)
        ),
    }
}

fn dispute_key(place: &Place) -> String {
    let variant = place.variant.as_ref().map(|it| it.file.as_str());
    let model = place.model.to_string_lossy();
    format!("trial-disputed-{model}-{}", variant.unwrap_or_default())
}
