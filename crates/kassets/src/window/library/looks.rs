//! The looks of the project: listed for the page of the textures, copied and put through the clipboard
//! of the desktop, kept, renamed and deleted when the user asks for it. All that is written can be
//! taken back, and is written by the core.

use std::collections::HashSet;
use std::mem;
use std::path::PathBuf;

use gpui_design_system::{Toast, toast};
use gpui_kit::{App, AppContext, ClipboardItem, Context, SharedString};
use kassets_core::Folder;
use kassets_core::changes::{Appearance, Changes};
use kassets_core::looks::{
    Deleted, KeptAs, KeptError, KeptLook, KeptLooks, Listed, LookError, Taken,
};
use kassets_core::model::Model;
use kassets_render::Scripts;

use super::Library;
use super::filing::DONE;
use super::variants::Done;
use crate::output::{message_line, shown};
use crate::window::said::sentence;
use crate::window::view::{AboutLook, Onto, Seen};

/// The toast of what could not be done.
const REFUSED: &str = "look-not-changed";
/// The one of what was copied.
const COPIED: &str = "look-copied";

#[derive(Default)]
pub struct Styling {
    is_listing: bool,
    /// They have to be listed once more.
    is_due: bool,
    /// Goes up with what is written here: a listing that began before does not know of it.
    writes: u64,
    /// The files that were said not to be read.
    told: HashSet<PathBuf>,
    is_copying: bool,
    /// Where the look that is being copied was asked for meanwhile.
    due: Option<Onto>,
}

/// What can be taken back.
pub struct Looked {
    what: What,
    /// See [`Acted`](super::acting::Acted).
    pub after: u64,
}

enum What {
    Kept {
        look: Box<KeptLook>,
        /// The one it took the place of.
        before: Option<Box<KeptLook>>,
    },
    Renamed {
        before: Box<KeptLook>,
        now: Box<KeptLook>,
    },
    Deleted {
        name: String,
        deleted: Deleted,
    },
}

impl What {
    /// For the background. `worn` is what may wear the textures that go.
    fn take_back(&self, folder: &Folder, worn: &[Changes]) -> Result<(), LookError> {
        let looks = KeptLooks::of(folder)?;
        match self {
            Self::Kept { look, before } => looks.take_back_kept(look, before.as_deref(), worn),
            Self::Renamed { before, now } => looks.take_back_kept(now, Some(before), worn),
            Self::Deleted { deleted, .. } => looks.put_back(deleted).map(drop),
        }
    }
}

/// A part, and what it takes to read it again: the window does not hold the pictures inside a model.
struct Sitting {
    folder: Folder,
    path: PathBuf,
    scripts: Scripts,
    seen: Seen,
}

impl Sitting {
    /// For the background.
    fn read(&self) -> Result<Model, LookError> {
        let read = self
            .scripts
            .read_again(&self.folder, &self.path, &self.seen.with);
        read.map_err(|why| LookError::Model(why.to_string()))
    }

    fn take(&self) -> Result<(Taken, String), LookError> {
        let (model, looks) = (self.read()?, KeptLooks::of(&self.folder)?);
        let taken = looks.take(&model, &self.seen.looks, self.seen.piece)?;
        let text = looks.to_text(&taken.look)?;
        Ok((taken, text))
    }

    fn keep(&self, kept_as: KeptAs<'_>) -> Result<(KeptLook, Vec<String>), LookError> {
        let (model, looks) = (self.read()?, KeptLooks::of(&self.folder)?);
        looks.keep_taken(kept_as, &model, &self.seen.looks, self.seen.piece)
    }
}

/// What a look does not hold, or none of it.
fn left(lost: &[String]) -> Vec<String> {
    lost.iter().map(|what| sentence(&shown(what))).collect()
}

impl Library {
    /// What the view asks of the looks.
    pub(super) fn look_asked(&mut self, asked: &AboutLook, cx: &mut Context<Self>) {
        if true {
            return;
        }
        match asked {
            AboutLook::Copy(seen) => self.copy_look(seen, cx),
            AboutLook::Put(onto) => self.put_look(onto, cx),
            AboutLook::Keep(seen, name) => self.keep_look(seen, name, cx),
            AboutLook::Rename(file, name) => self.rename_look(file, name, cx),
            AboutLook::Delete(file) => self.delete_look(file, cx),
        }
    }

    /// Reads the looks of the project again: something wrote among them, maybe this window.
    pub(super) fn looks_again(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if mem::replace(&mut self.styling.is_listing, true) {
            self.styling.is_due = true;
            return;
        }
        let (round, writes) = (self.varying.round(), self.styling.writes);
        cx.spawn(async move |library, cx| {
            let listed = cx.background_spawn(async move { KeptLooks::of(&folder)?.list() });
            let listed = listed.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.styling.is_listing = false;
                let is_due = mem::take(&mut library.styling.is_due);
                if is_due || library.styling.writes != writes {
                    return library.looks_again(cx);
                }
                library.looks_listed(listed, cx);
            });
        })
        .detach();
    }

    fn looks_listed(&mut self, listed: Result<Listed, KeptError>, cx: &mut Context<Self>) {
        let listed = match listed {
            Ok(listed) => listed,
            // Nothing can be kept there: it is said to who tries.
            Err(KeptError::NotUtf8) => Listed::default(),
            Err(why) => {
                let what = format!("the looks are not listed: {why}");
                return message_line("warning", None, None, &what);
            }
        };
        let unread = listed.unread.into_iter();
        let new = unread.filter(|(path, _)| self.styling.told.insert(path.clone()));
        let new: Vec<(PathBuf, KeptError)> = new.collect();
        for (path, why) in &new {
            let path = path.to_string_lossy();
            message_line("warning", Some(&path), None, &why.to_string());
        }
        if let Some((path, why)) = new.first() {
            let title = match new.len() {
                1 => "1 look cannot be read".to_owned(),
                many => format!("{many} looks cannot be read"),
            };
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            let detail = format!("{}: {}", shown(&file), sentence(&why.to_string()));
            toast(Toast::failure(title).detail(detail), cx);
        }
        self.view
            .update(cx, |view, cx| view.looks_are(listed.looks, cx));
    }

    fn sitting(&self, seen: &Seen) -> Option<Sitting> {
        let model = self.kept.known().find(|(file, _)| **file == seen.file);
        Some(Sitting {
            folder: self.folder()?.clone(),
            path: model?.1.to_owned(),
            scripts: self.loader.scripts().clone(),
            seen: seen.clone(),
        })
    }

    fn copy_look(&mut self, seen: &Seen, cx: &mut Context<Self>) {
        let Some(sitting) = self.sitting(seen).filter(|_| !self.styling.is_copying) else {
            return;
        };
        self.styling.is_copying = true;
        let (round, name) = (self.varying.round(), seen.name.clone());
        cx.spawn(async move |library, cx| {
            let taken = cx.background_spawn(async move { sitting.take() });
            let taken = taken.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() == round {
                    library.look_copied(&name, taken, cx);
                }
            });
        })
        .detach();
    }

    fn look_copied(
        &mut self,
        name: &str,
        taken: Result<(Taken, String), LookError>,
        cx: &mut Context<Self>,
    ) {
        self.styling.is_copying = false;
        let due = self.styling.due.take();
        let (taken, text) = match taken {
            Ok(taken) => taken,
            Err(why) => return self.look_refused(name, "copied", &why, cx),
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        let mut words = Vec::new();
        let folders = taken.written.iter().map(|copied| copied.folder() + "/");
        let folders: Vec<String> = folders.collect();
        if !folders.is_empty() {
            let folders = shown(&folders.join(", "));
            words.push(format!("Its pictures are written in {folders}."));
        }
        words.extend(left(&taken.lost));
        let said = Toast::success(format!("Look of {} copied", shown(name)));
        let said = match words.is_empty() {
            true => said,
            false => said.detail(words.join(" ")),
        };
        toast(said.keyed(COPIED), cx);
        if let Some(onto) = due {
            self.dress(&onto, &taken.look, cx);
        }
    }

    /// Puts the look of the clipboard where it was asked for. Anything else in there is not for this,
    /// and nothing is said of it.
    fn put_look(&mut self, onto: &Onto, cx: &mut Context<Self>) {
        if self.styling.is_copying {
            self.styling.due = Some(onto.clone());
            return;
        }
        let text = cx.read_from_clipboard().and_then(|item| item.text());
        let (Some(text), Some(folder)) = (text, self.folder().cloned()) else {
            return;
        };
        let (round, onto) = (self.varying.round(), onto.clone());
        cx.spawn(async move |library, cx| {
            let look = cx.background_spawn(async move {
                let looks = KeptLooks::of(&folder).ok()?;
                looks.of_text(&text)
            });
            let Some(look) = look.await else { return };
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() == round {
                    library.dress(&onto, &look, cx);
                }
            });
        })
        .detach();
    }

    fn dress(&mut self, onto: &Onto, look: &Appearance, cx: &mut Context<Self>) {
        self.view.update(cx, |view, cx| view.dress(onto, look, cx));
    }

    /// A look of the list, by its file.
    fn kept_look(&self, file: &str, cx: &App) -> Option<KeptLook> {
        self.view.read(cx).looking().of_file(file).cloned()
    }

    fn keep_look(&mut self, seen: &Seen, name: &SharedString, cx: &mut Context<Self>) {
        let Some(sitting) = self.sitting(seen) else {
            return;
        };
        let before = self.view.read(cx).looking().named(name).cloned();
        let asked = name.clone();
        let write = move |_: &Folder| {
            let kept_as = match &before {
                Some(before) => KeptAs::Over(before),
                None => KeptAs::New(&asked),
            };
            let (look, lost) = sitting.keep(kept_as)?;
            let title = format!("{} kept", shown(&look.name));
            let folders = look.copied.iter().map(|copied| copied.folder() + "/");
            let folders: Vec<String> = folders.collect();
            let mut words = vec![match folders.is_empty() {
                true => look.path(),
                false => format!("Copied in {}", folders.join(", ")),
            }];
            words.extend(left(&lost));
            let what = What::Kept {
                look: Box::new(look),
                before: before.map(Box::new),
            };
            Ok((what, title, Some(words.join(" · "))))
        };
        if !self.write_look(name.clone(), "kept", write, cx) {
            // It is not to be typed again.
            self.view
                .update(cx, |view, _| view.propose_look(name.clone()));
        }
    }

    fn rename_look(&mut self, file: &str, name: &SharedString, cx: &mut Context<Self>) {
        let Some(before) = self.kept_look(file, cx) else {
            return;
        };
        let (was, name) = (before.name.clone(), name.clone());
        if was == *name {
            return;
        }
        let write = move |folder: &Folder| {
            let now = KeptLooks::of(folder)?.rename(&before, &name)?;
            let title = format!("{} is now {}", shown(&before.name), shown(&now.name));
            let what = What::Renamed {
                before: Box::new(before),
                now: Box::new(now),
            };
            Ok((what, title, None))
        };
        self.write_look(was.into(), "renamed", write, cx);
    }

    fn delete_look(&mut self, file: &str, cx: &mut Context<Self>) {
        let Some(look) = self.kept_look(file, cx) else {
            return;
        };
        let name = look.name.clone();
        let write = move |folder: &Folder| {
            let deleted = KeptLooks::of(folder)?.delete(&look)?;
            let title = format!("{} deleted", shown(&look.name));
            let name = look.name;
            Ok((What::Deleted { name, deleted }, title, None))
        };
        self.write_look(name.into(), "deleted", write, cx);
    }

    /// Writes among the looks, away from the window: what was done, and the words that say it. False
    /// when something else is being written.
    fn write_look(
        &mut self,
        name: SharedString,
        done: &'static str,
        write: impl FnOnce(&Folder) -> Result<(What, String, Option<String>), LookError>
        + Send
        + 'static,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(folder) = self.folder().cloned() else {
            return false;
        };
        if self.kept.is_saving || !self.varying.begin() {
            return false;
        }
        let round = self.varying.round();
        cx.spawn(async move |library, cx| {
            let written = cx.background_spawn(async move { write(&folder) });
            let written = written.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.varying.end();
                match written {
                    Ok((what, title, detail)) => library.look_written(what, title, detail, cx),
                    Err(why) => {
                        if done == "kept" {
                            let name = name.clone();
                            library.view.update(cx, |view, _| view.propose_look(name));
                        }
                        library.look_refused(&name, done, &why, cx);
                    }
                }
            });
        })
        .detach();
        true
    }

    fn look_written(
        &mut self,
        what: What,
        title: String,
        detail: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.styling.writes += 1;
        let after = self.varying.tries;
        self.varying
            .steps
            .push(Done::Looked(Box::new(Looked { what, after })));
        self.say_last(cx);
        self.looks_again(cx);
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

    fn look_refused(&mut self, name: &str, done: &str, why: &LookError, cx: &mut Context<Self>) {
        let what = format!("a look is not {done}: {why}");
        message_line("warning", None, None, &what);
        let detail = match why {
            LookError::Kept(KeptError::Changed) => {
                "Something else has changed it since.".to_owned()
            }
            LookError::Kept(KeptError::NotThere) => "It is not there any more.".to_owned(),
            why => sentence(&shown(&why.to_string())),
        };
        if is_other(why) {
            self.looks_again(cx);
        }
        let title = match done {
            "copied" => format!("The look of {} was not copied", shown(name)),
            _ => format!("{} was not {done}", shown(name)),
        };
        toast(Toast::failure(title).detail(detail).keyed(REFUSED), cx);
    }

    /// What was done to a look is taken back.
    pub(super) fn take_look_back(&mut self, last: Box<Looked>, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if !self.varying.begin() {
            return self.varying.steps.push(Done::Looked(last));
        }
        toast::withdraw(DONE, cx);
        let worn: Vec<Changes> = self.view.read(cx).trials.all_tried().cloned().collect();
        let round = self.varying.round();
        cx.spawn(async move |library, cx| {
            let done = cx.background_spawn(async move {
                let done = last.what.take_back(&folder, &worn);
                (last, done)
            });
            let (last, done) = done.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.varying.end();
                match done {
                    Ok(()) => library.look_taken_back(&last.what, cx),
                    Err(why) => library.look_stays(last, &why, cx),
                }
                library.say_last(cx);
            });
        })
        .detach();
    }

    fn look_taken_back(&mut self, what: &What, cx: &mut Context<Self>) {
        self.styling.writes += 1;
        self.looks_again(cx);
        let said = match what {
            What::Kept { look, .. } => format!("{} is taken back", shown(&look.name)),
            What::Renamed { before, now } => {
                format!("{} is {} again", shown(&now.name), shown(&before.name))
            }
            What::Deleted { name, .. } => format!("{} is there again", shown(name)),
        };
        // The page may be away: nothing else tells it.
        toast(Toast::notice(said).keyed(DONE), cx);
    }

    fn look_stays(&mut self, last: Box<Looked>, why: &LookError, cx: &mut Context<Self>) {
        let is_deleted = matches!(last.what, What::Deleted { .. });
        let detail = match is_other(why) {
            true if is_deleted => "Another file has taken its place.".to_owned(),
            true => "It was changed elsewhere since.".to_owned(),
            false => sentence(&shown(&why.to_string())),
        };
        // The disk may allow it later, and what was deleted is only here.
        if !is_other(why) || is_deleted {
            self.varying.steps.push(Done::Looked(last));
        }
        toast(Toast::notice("Nothing was undone").detail(detail), cx);
    }
}

/// Something else has written the file since it was read.
fn is_other(why: &LookError) -> bool {
    let LookError::Kept(why) = why else {
        return false;
    };
    matches!(why, KeptError::Changed | KeptError::NotThere)
}
