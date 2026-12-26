//! The pictures of reference: one that is dropped, chosen or pasted is read, and those of the project are
//! listed, written, renamed and deleted when the view asks for it and only then. All of it can be taken
//! back. The files are only written by the core, which refuses what something else has changed since.

use std::collections::HashSet;
use std::fs;
use std::mem;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_design_system::{Toast, toast};
use gpui_kit::{App, AppContext, Context, PathPromptOptions, SharedString};
use kassets_core::references::{
    Deleted, KeptError, REFERENCES, Reference, ReferenceError, References, Taken,
};
use kassets_core::{Folder, Limits};

use super::Library;
use super::filing::DONE;
use super::variants::Done;
use crate::output::{message_line, shown};
use crate::window::said::sentence;
use crate::window::view::{Laying, OnReference, SAME_REFERENCE, Source, Writing};

/// The toast of what could not be done.
const REFUSED: &str = "reference-not-changed";
const BUSY: &str = "Something else is being written.";

/// What the window knows of the reading of the references.
#[derive(Default)]
pub struct Referring {
    /// Goes up with what is written here: a listing that began before does not know of it.
    writes: u64,
    is_listing: bool,
    /// They have to be listed once more.
    is_due: bool,
    /// The files that were said not to be read.
    told: HashSet<PathBuf>,
    /// Goes up with each picture that is asked for: only the last one is laid.
    turn: u64,
}

/// What was done to a reference, and can be taken back.
pub struct Referred {
    step: Step,
    /// How many times something was tried before: what was done last is taken back first.
    pub after: u64,
}

/// The first text is the file of the model.
pub(super) enum Step {
    Kept {
        file: SharedString,
        now: Arc<Reference>,
        /// The folders that were made for it.
        made: Vec<PathBuf>,
    },
    Saved {
        file: SharedString,
        now: Arc<Reference>,
        before: Arc<Reference>,
    },
    Renamed {
        now: Arc<Reference>,
        before: Arc<Reference>,
    },
    Deleted {
        reference: Arc<Reference>,
        deleted: Deleted,
        /// It was on its model.
        laid: Option<(SharedString, Laying)>,
    },
    Left(SharedString, Laying),
}

/// For the background. `model` is the path of the model of one that is new.
pub(super) fn write(
    folder: &Folder,
    model: Option<PathBuf>,
    asked: Writing,
) -> Result<Step, ReferenceError> {
    let references = References::of(folder)?;
    Ok(match asked {
        Writing::Keep {
            file,
            name,
            picture,
            stood,
            placed,
        } => {
            let model = model.unwrap_or_else(|| folder.root().join(&*file));
            let made = references.not_there();
            let now = references.add(&model, &name, &picture, stood, placed)?;
            Step::Kept {
                file,
                now: Arc::new(now),
                made,
            }
        }
        Writing::Save {
            file,
            over,
            stood,
            placed,
        } => Step::Saved {
            file,
            now: Arc::new(references.keep_over(&over, stood, placed)?),
            before: over,
        },
        Writing::Rename(before, name) => Step::Renamed {
            now: Arc::new(references.rename(&before, &name)?),
            before,
        },
        Writing::Delete(reference) => Step::Deleted {
            deleted: references.delete(&reference, &Limits::default())?,
            reference,
            laid: None,
        },
    })
}

pub(super) fn sentence_of(why: &ReferenceError) -> String {
    match why {
        ReferenceError::Taken(_) => SAME_REFERENCE.to_owned(),
        ReferenceError::Kept(KeptError::Changed) => {
            "Something else has changed it since.".to_owned()
        }
        ReferenceError::Damaged(_, why) => sentence(&shown(why)),
        ReferenceError::Picture(_, why) => sentence(&shown(&why.to_string())),
        why => sentence(&shown(&why.to_string())),
    }
}

/// Something else wrote the file since it was read, or took it away.
fn is_other(why: &ReferenceError) -> bool {
    matches!(
        why,
        ReferenceError::Kept(KeptError::Changed | KeptError::NotThere)
    )
}

impl Step {
    /// For the background.
    pub(super) fn take_back(&self, folder: &Folder) -> Result<(), ReferenceError> {
        let references = References::of(folder)?;
        let limits = Limits::default();
        match self {
            Self::Kept { now, made, .. } => references.take_back(now, None, made, &limits),
            Self::Saved { now, before, .. } | Self::Renamed { now, before } => {
                references.take_back(now, Some(before), &[], &limits)
            }
            Self::Deleted { deleted, .. } => references.put_back(deleted).map(|_| ()),
            // Nothing of it was on the disk.
            Self::Left(..) => Ok(()),
        }
    }

    /// The name of the reference that is there now.
    pub(super) fn name(&self) -> String {
        match self {
            Self::Kept { now, .. } | Self::Saved { now, .. } | Self::Renamed { now, .. } => {
                shown(&now.name)
            }
            Self::Deleted { reference, .. } => shown(&reference.name),
            Self::Left(_, laying) => shown(&laying.name),
        }
    }

    /// What is said once it is done, and more of it.
    pub(super) fn said(&self) -> (String, Option<String>) {
        let name = self.name();
        match self {
            Self::Kept { now, .. } => (format!("{name} kept, with its camera"), Some(now.path())),
            Self::Saved { now, .. } => (format!("{name} saved"), Some(now.path())),
            Self::Renamed { before, .. } => {
                (format!("{} is now {name}", shown(&before.name)), None)
            }
            Self::Deleted { .. } => (format!("{name} deleted"), None),
            Self::Left(..) => (
                format!("{name} is left"),
                Some("Its file is as it was".into()),
            ),
        }
    }

    /// What is said once it is taken back.
    fn taken_back(&self) -> String {
        let name = self.name();
        match self {
            Self::Kept { .. } => format!("{name} is not kept any more"),
            Self::Saved { .. } => format!("{name} is as it was kept"),
            Self::Renamed { before, .. } => format!("{name} is {} again", shown(&before.name)),
            Self::Deleted { .. } | Self::Left(..) => format!("{name} is there again"),
        }
    }
}

impl Library {
    /// The path of a model that was looked at.
    pub(super) fn model_of(&self, file: &str) -> Option<PathBuf> {
        let row = self.kept.row(file)?;
        Some(row.place.path)
    }

    /// The references are read, or read again, in the background. No picture is.
    pub(super) fn references_again(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if mem::replace(&mut self.referring.is_listing, true) {
            self.referring.is_due = true;
            return;
        }
        let (round, writes) = (self.varying.round(), self.referring.writes);
        cx.spawn(async move |library, cx| {
            let listed = cx.background_spawn(async move {
                let listed = References::of(&folder)?.list()?;
                let all = listed.references.into_iter().map(|reference| {
                    let model = fs::canonicalize(&reference.model);
                    let model = model.unwrap_or_else(|_| reference.model.clone());
                    (model, Arc::new(reference))
                });
                Ok::<_, ReferenceError>((all.collect::<Vec<_>>(), listed.unread))
            });
            let listed = listed.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.referring.is_listing = false;
                let is_due = mem::take(&mut library.referring.is_due);
                if is_due || library.referring.writes != writes {
                    return library.references_again(cx);
                }
                match listed {
                    Ok((all, unread)) => {
                        let all = all.into_iter();
                        let all =
                            all.filter_map(|(model, it)| Some((library.file_of(&model)?, it)));
                        let all = all.collect();
                        library
                            .view
                            .update(cx, |view, cx| view.has_references(all, cx));
                        library.say_unread_references(&unread, cx);
                    }
                    Err(why) => {
                        let what = format!("the references are not listed: {why}");
                        message_line("warning", Some(REFERENCES), None, &what);
                    }
                }
            });
        })
        .detach();
    }

    fn say_unread_references(
        &mut self,
        unread: &[(PathBuf, ReferenceError)],
        cx: &mut Context<Self>,
    ) {
        for (path, why) in unread {
            if !self.referring.told.insert(path.clone()) {
                continue;
            }
            let what = why.to_string();
            message_line("warning", Some(&path.to_string_lossy()), None, &what);
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            let title = format!("The reference {} cannot be read", shown(&file));
            toast(Toast::failure(title).detail(sentence_of(why)), cx);
        }
    }

    pub(super) fn reference_asked(&mut self, asked: &OnReference, cx: &mut Context<Self>) {
        match asked {
            OnReference::Choose(file) => self.choose_picture(file.clone(), cx),
            OnReference::Take(file, source) => {
                self.take_picture(file.clone(), source.clone(), cx);
            }
            OnReference::Show(file, reference) => {
                self.show_reference(file.clone(), reference.clone(), cx);
            }
            OnReference::Left(file, laying) => {
                self.referred(Step::Left(file.clone(), laying.clone()), cx);
            }
            OnReference::Write(writing) => self.write_reference(writing.clone(), cx),
        }
    }

    /// The desktop is asked for the file of a picture.
    fn choose_picture(&mut self, file: SharedString, cx: &mut Context<Self>) {
        if mem::replace(&mut self.is_asking, true) {
            return;
        }
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn(async move |library, cx| {
            let answer = answer.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                library.is_asking = false;
                let refused = match answer {
                    // No path when the user changed their mind.
                    Ok(Ok(paths)) => {
                        if let Some(path) = paths.into_iter().flatten().next() {
                            library.take_picture(file, Source::File(path), cx);
                        }
                        return;
                    }
                    Ok(Err(error)) => format!("{error:#}"),
                    Err(_) => "no answer".to_owned(),
                };
                message_line(
                    "warning",
                    None,
                    None,
                    &format!("no file chooser: {refused}"),
                );
                let failure = Toast::failure("No window to choose a picture opens on this desktop");
                toast(failure.detail("Drop one on the view, or paste it."), cx);
            });
        })
        .detach();
    }

    /// Puts a picture from anywhere on a model. Its project has nothing of it.
    fn take_picture(&mut self, file: SharedString, source: Source, cx: &mut Context<Self>) {
        let name = match &source {
            Source::File(path) => {
                let name = path.file_name().unwrap_or_default();
                shown(&name.to_string_lossy())
            }
            Source::Copied(_) => "Pasted picture".to_owned(),
        };
        let read = move || {
            let limits = Limits::default();
            match source {
                Source::File(path) => Taken::of_file(&path, &limits),
                Source::Copied(bytes) => Taken::of_bytes(bytes, &limits)
                    .map_err(|why| ReferenceError::Damaged(PathBuf::new(), why)),
            }
        };
        let then = move |library: &mut Self, read, cx: &mut Context<Self>| match read {
            Ok(taken) => library.view.update(cx, |view, cx| {
                view.lay(file, Laying::new(Arc::new(taken), name.into()), cx);
            }),
            Err(why) => {
                let title = format!("{name} is not a picture that is read");
                toast(Toast::failure(title).detail(sentence_of(&why)), cx);
            }
        };
        self.read_picture(read, then, cx);
    }

    /// Reads a picture away from the window. `then` is told of it, unless another one is asked for
    /// meanwhile.
    fn read_picture(
        &mut self,
        read: impl FnOnce() -> Result<Taken, ReferenceError> + Send + 'static,
        then: impl FnOnce(&mut Self, Result<Taken, ReferenceError>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.referring.turn += 1;
        let (round, turn) = (self.varying.round(), self.referring.turn);
        let read = cx.background_spawn(async move { read() });
        cx.spawn(async move |library, cx| {
            let read = read.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() == round && library.referring.turn == turn {
                    then(library, read, cx);
                }
            });
        })
        .detach();
    }

    /// Looks at a reference again. One that is on its model already only has its camera back.
    fn show_reference(
        &mut self,
        file: SharedString,
        reference: Arc<Reference>,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        let is_there = self.view.update(cx, |view, cx| {
            let stood = view.laying().and_then(|laying| {
                let kept = laying.kept.as_ref().filter(|it| it.file == reference.file);
                kept.and(laying.stood)
            });
            if let Some(stood) = stood {
                view.look_from(file.clone(), stood, cx);
            }
            stood.is_some()
        });
        if is_there {
            return;
        }
        let wanted = reference.clone();
        let read = move || References::of(&folder)?.taken(&wanted, &Limits::default());
        let then = move |library: &mut Self, read, cx: &mut Context<Self>| match read {
            Ok(taken) => library.view.update(cx, |view, cx| {
                view.lay(file, Laying::of(reference, Arc::new(taken)), cx);
            }),
            Err(why) => {
                let title = format!("The picture of {} cannot be read", shown(&reference.name));
                toast(Toast::failure(title).detail(sentence_of(&why)), cx);
                // Its camera serves all the same.
                let stood = reference.stood;
                library
                    .view
                    .update(cx, |view, cx| view.look_from(file, stood, cx));
            }
        };
        self.read_picture(read, then, cx);
    }

    /// Writes among the references of the project.
    fn write_reference(&mut self, asked: Writing, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if self.kept.is_saving || !self.varying.begin() {
            return self.not_referred(&asked, BUSY.to_owned(), cx);
        }
        let model = match &asked {
            Writing::Keep { file, .. } => self.model_of(file),
            _ => None,
        };
        let round = self.varying.round();
        cx.spawn(async move |library, cx| {
            let given = asked.clone();
            let done = cx.background_spawn(async move { write(&folder, model, given) });
            let done = done.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.varying.end();
                match done {
                    Ok(step) => library.referred(step, cx),
                    Err(why) => {
                        library.not_referred(&asked, sentence_of(&why), cx);
                        // What it was refused for may not be known here yet.
                        library.references_again(cx);
                    }
                }
            });
        })
        .detach();
    }

    /// Something was written: the view knows of it, and the list is read again.
    pub(super) fn reference_written(&mut self, step: &mut Step, cx: &mut Context<Self>) {
        self.referring.writes += 1;
        self.view.update(cx, |view, cx| match step {
            Step::Kept { file, now, .. } | Step::Saved { file, now, .. } => {
                view.was_laid_as(file, now.clone(), cx);
            }
            Step::Deleted {
                reference, laid, ..
            } => {
                let shown = view.shown().map(|shown| shown.file.clone());
                let is_on = shown.filter(|file| {
                    let kept = view.placing.on(file).and_then(|it| it.kept.as_ref());
                    kept.is_some_and(|kept| kept.file == reference.file)
                });
                *laid = is_on.and_then(|file| Some((file.clone(), view.placing.take_off(&file)?)));
                cx.notify();
            }
            Step::Renamed { .. } | Step::Left(..) => {}
        });
        self.references_again(cx);
    }

    /// A picture that closing a tab had kept is a trial again, if the disk allows it.
    pub(super) fn picture_comes_back(
        &mut self,
        file: &SharedString,
        (step, laying): (Step, Laying),
        done: Result<(), ReferenceError>,
        cx: &mut Context<Self>,
    ) {
        self.referring.writes += 1;
        match done {
            Ok(()) => self
                .view
                .update(cx, |view, cx| view.lay_again(file.clone(), laying, cx)),
            Err(why) => {
                let title = format!("{} stays kept", step.name());
                toast(Toast::notice(title).detail(sentence_of(&why)), cx);
            }
        }
        self.references_again(cx);
    }

    fn referred(&mut self, mut step: Step, cx: &mut Context<Self>) {
        if !matches!(step, Step::Left(..)) {
            self.reference_written(&mut step, cx);
        }
        let (title, detail) = step.said();
        if matches!(step, Step::Left(..)) {
            // Each holds its pixels: only the last one comes back.
            self.varying.steps.retain(|done| match done {
                Done::Referred(before) => !matches!(before.step, Step::Left(..)),
                _ => true,
            });
        }
        let after = self.varying.tries;
        let last = Box::new(Referred { step, after });
        self.varying.steps.push(Done::Referred(last));
        self.say_last(cx);
        toast::withdraw(REFUSED, cx);
        let library = cx.weak_entity();
        let said = Toast::success(title).action("Undo", move |_, cx: &mut App| {
            // The window may be closed.
            let _ = library.update(cx, Self::undo);
        });
        let said = match detail {
            Some(detail) => said.detail(shown(&detail)),
            None => said,
        };
        toast(said.keyed(DONE), cx);
    }

    fn not_referred(&mut self, asked: &Writing, why: String, cx: &mut Context<Self>) {
        let (name, done) = match asked {
            Writing::Keep { name, .. } => {
                self.view
                    .update(cx, |view, _| view.propose_reference(name.clone()));
                (shown(name), "kept")
            }
            Writing::Save { over, .. } => (shown(&over.name), "saved"),
            Writing::Rename(reference, _) => (shown(&reference.name), "renamed"),
            Writing::Delete(reference) => (shown(&reference.name), "deleted"),
        };
        let what = format!("a reference is not {done}: {why}");
        message_line("warning", None, None, &what);
        let failure = Toast::failure(format!("{name} was not {done}"));
        toast(failure.detail(why).keyed(REFUSED), cx);
    }

    pub(super) fn take_reference_back(&mut self, last: Box<Referred>, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if !self.varying.begin() {
            return self.varying.steps.push(Done::Referred(last));
        }
        toast::withdraw(DONE, cx);
        let round = self.varying.round();
        cx.spawn(async move |library, cx| {
            let done = cx.background_spawn(async move {
                let done = last.step.take_back(&folder);
                (last, done)
            });
            let (last, done) = done.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.varying.end();
                library.referring.writes += 1;
                match done {
                    Ok(()) => {
                        let said = Toast::notice(last.step.taken_back());
                        toast(said.keyed(DONE), cx);
                        library.is_as_before(last.step, cx);
                    }
                    Err(why) => {
                        let nothing = Toast::notice("Nothing was undone");
                        toast(nothing.detail(sentence_of(&why)), cx);
                        if !is_other(&why) {
                            // It may be possible later.
                            library.varying.steps.push(Done::Referred(last));
                        }
                    }
                }
                library.references_again(cx);
                library.say_last(cx);
            });
        })
        .detach();
    }

    /// What was done is taken back on the disk. What is seen does not move: it is a trial again.
    fn is_as_before(&mut self, step: Step, cx: &mut Context<Self>) {
        self.view.update(cx, |view, cx| match step {
            Step::Saved { file, before, .. } => view.was_laid_as(&file, before, cx),
            Step::Deleted {
                laid: Some((file, laying)),
                ..
            }
            | Step::Left(file, laying) => view.lay_again(file, laying, cx),
            // The list that is read again says it.
            Step::Kept { .. } | Step::Renamed { .. } | Step::Deleted { .. } => {}
        });
    }

    /// The view was changed: the models whose picture is not kept are marked, and have a tab.
    pub(super) fn keep_references(&mut self, cx: &mut Context<Self>) {
        let changed = self.view.update(cx, |view, _| view.placing.take_changed());
        if changed.is_empty() {
            return;
        }
        let view = self.view.read(cx);
        let unkept: HashSet<SharedString> = view.placing.unkept().cloned().collect();
        let pose = view.pose.clone();
        self.kept.pictured = unkept
            .iter()
            .filter_map(|file| self.model_of(file))
            .collect();
        for file in changed.intersection(&unkept) {
            let row = self.kept.row(file);
            // What is looked at stays, and so does the keyboard.
            if let Some(row) = row.filter(|row| self.tabs.of(&row.place.path).is_none()) {
                self.tabs.open_behind(row, &pose);
            }
        }
        cx.notify();
    }
}
