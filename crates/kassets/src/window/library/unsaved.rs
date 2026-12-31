//! The texts of the scripts that are typed and not saved: they are kept in the state folder of the
//! user a moment after the last key, and go to the project only by `Save`, which `Undo` takes back.
//! [Closing](super::closing) the tab of a model asks what becomes of its own.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use gpui_design_system::{DiffLine, DiffLines, Toast, Type, palette, toast};
use gpui_kit::{
    App, AppContext, Context, Div, ParentElement, SharedString, Styled, Window, div, px,
};
use kassets_core::by_hand::writing::{self, Change};
use kassets_core::by_hand::{self, is_by_hand};
use kassets_core::folder::FolderError;
use kassets_core::scripts::MOST_BYTES;
use kassets_core::scripts::asking::asking;
use kassets_core::typed::{self, Line, NotSaved, Saved, Typed, changed, is_gone, save, save_again};
use kassets_core::unsaved::{Listed, Text, Unsaved};
use kassets_core::{Folder, project};
use kassets_render::Scripts;

use super::Library;
use super::back::lock;
use super::filing::DONE;
use crate::output::{message_line, shown};
use crate::window::said::sentence;
use crate::window::view::{Base, Draft, Save};

/// How long the end of the window waits for the last texts.
const AT_THE_END: Duration = Duration::from_secs(2);

/// The toast of a text that is not kept.
const NOT_WRITTEN: &str = "text-not-kept";

/// The lines that are shown of a text before it is thrown away, and of each when there are several.
const MOST_LINES: usize = 8;
const MOST_OF_EACH: usize = 4;
/// The scripts whose lines are shown.
const MOST_SCRIPTS: usize = 3;
/// The characters that are shown of a line.
const LONGEST: usize = 200;

/// The texts in the state folder. What touches the disk is for the background.
pub struct Texts {
    unsaved: Unsaved,
    /// What is to be written of each script. None when nothing of it waits to be saved any more.
    given: Mutex<BTreeMap<PathBuf, Option<Draft>>>,
    /// Held while a file is written: the last to be written is the last that was given.
    turn: Mutex<()>,
}

impl Texts {
    pub fn new(unsaved: Unsaved) -> Self {
        Self {
            unsaved,
            given: Mutex::default(),
            turn: Mutex::default(),
        }
    }

    fn give(&self, script: PathBuf, draft: Option<Draft>) {
        lock(&self.given).insert(script, draft);
    }

    /// Writes all that was given. Gives the scripts whose text could not be, and why: they wait for
    /// the next time.
    pub fn write(&self) -> Vec<(PathBuf, String)> {
        let _turn = lock(&self.turn);
        let given = mem::take(&mut *lock(&self.given));
        let mut refused = Vec::new();
        for (script, draft) in given {
            let done = match &draft {
                Some(draft) => self.unsaved.keep(&Text {
                    script: script.clone(),
                    model: draft.model.clone(),
                    base: draft.base.number(),
                    text: draft.text.clone(),
                }),
                None => self.unsaved.forget(&script).map_err(Into::into),
            };
            if let Err(why) = done {
                lock(&self.given).entry(script.clone()).or_insert(draft);
                refused.push((script, why.to_string()));
            }
        }
        refused
    }

    /// Those of the project of a folder, and the scripts of them that are gone.
    pub fn list(&self, folder: &Folder) -> (Listed, BTreeSet<PathBuf>) {
        let listed = Folder::open(project::root_of(folder)).and_then(|project| {
            let listed = self.unsaved.list(&project)?;
            let scripts = listed.texts.iter().map(|text| &text.script);
            // The first gesture of a hand makes the file of its places: it is not gone, it is not there yet.
            let scripts = scripts.filter(|script| !is_by_hand(script));
            let gone = scripts.filter(|script| is_gone(&project, script)).cloned();
            let gone = gone.collect();
            Ok((listed, gone))
        });
        listed.unwrap_or_else(|error| {
            let what = format!("the texts that are not saved are not listed: {error}");
            message_line("warning", None, None, &what);
            Default::default()
        })
    }

    /// Another folder is opened, or the window is closed. What could not be written still waits.
    pub fn leave(&self) {
        for (script, why) in self.write() {
            say(&script, &why);
        }
    }

    /// Writes what the window left as it closed.
    pub fn end(self: Arc<Self>) {
        if lock(&self.given).is_empty() {
            return;
        }
        let (say, written) = mpsc::channel();
        // It is left behind when it takes too long: the process ends without it.
        thread::spawn(move || {
            self.leave();
            let _ = say.send(());
        });
        if written.recv_timeout(AT_THE_END).is_err() {
            let what = "the last texts are not kept: the disk does not answer";
            message_line("warning", None, None, what);
        }
    }
}

fn say(script: &Path, why: &str) {
    let what = format!("its text that is not saved is not kept: {why}");
    message_line("warning", Some(&script.to_string_lossy()), None, &what);
}

/// A script that was saved, with the text that was typed in it.
pub struct SavedScript {
    script: PathBuf,
    draft: Draft,
    /// What the file held. None when it was gone.
    before: Option<Arc<str>>,
    saved: Saved,
    /// Its script, for places that were not asked for: it has a line more.
    asking: Option<Saved>,
}

impl SavedScript {
    pub fn script(&self) -> &Path {
        &self.script
    }

    /// Puts back what the files held. No script asks for places that are not there any more.
    fn undo(&self) -> Result<(), NotSaved> {
        self.asking.iter().try_for_each(Saved::undo)?;
        self.saved.undo()
    }
}

/// Makes the file of a script again, over nothing. For the background.
pub fn write_again(folder: &Folder, script: &Path, draft: Draft) -> Result<SavedScript, NotSaved> {
    let project = Folder::open(project::root_of(folder)).map_err(NotSaved::Io)?;
    let saved = save_again(&project, script, &draft.text)?;
    Ok(SavedScript {
        script: script.to_owned(),
        draft,
        before: None,
        saved,
        asking: None,
    })
}

/// Writes the places that a hand gave, as `ka place` does, with the line of the script that asks for them
/// when there is none. All of it is written, or none.
fn write_places(
    (folder, project): (&Folder, &Folder),
    (scripts, texts): (&Scripts, &Typed),
    file: &Path,
    draft: Draft,
) -> Result<SavedScript, NotSaved> {
    let bytes = match project.read(file, by_hand::MOST_BYTES) {
        Ok(bytes) => Some(bytes),
        Err(FolderError::NotFound) => None,
        Err(why) => return Err(NotSaved::File(why)),
    };
    let before = bytes.map(|bytes| String::from_utf8(bytes).map_err(|_| NotSaved::Changed));
    let before = before.transpose()?;
    // One that is not there is an empty one.
    if !draft.base.is(before.as_deref().unwrap_or_default()) {
        return Err(NotSaved::Changed);
    }
    let texts = texts.with(file, draft.text.clone());
    let line = line_for((folder, project), (scripts, &texts), file, &draft.model)?;
    let places = Change {
        path: file.to_owned(),
        before,
        after: draft.text.to_string(),
    };
    // The text first: no script asks for one that is not there yet.
    let changes: Vec<Change> = [places].into_iter().chain(line).collect();
    writing::save(&changes).map_err(|stopped| {
        match stopped.path == *file && stopped.left.is_empty() {
            true => stopped.why,
            false => {
                let name = name_of(&stopped.path);
                let why = stopped.said(|path| name_of(path).to_string());
                NotSaved::Refused(format!("{name}: {why}"))
            }
        }
    })?;
    let mut saved = changes.iter().map(|change| {
        let before = change.before.as_deref();
        Saved::of(project, &change.path, before, &change.after)
    });
    let first = saved.next().ok_or(NotSaved::Moved)?;
    Ok(SavedScript {
        script: file.to_owned(),
        // What takes it back gives an empty text for one that was not there.
        before: Some(changes[0].before.as_deref().unwrap_or_default().into()),
        draft,
        saved: first,
        asking: saved.next(),
    })
}

/// What the script needs to ask for its places. None when it does already. `texts` stand for those of the
/// disk, that of the places among them.
fn line_for(
    (folder, project): (&Folder, &Folder),
    (scripts, texts): (&Scripts, &Typed),
    file: &Path,
    model: &Path,
) -> Result<Option<Change>, NotSaved> {
    let script = project.locate(model).map_err(NotSaved::File)?;
    // Another file was asked for by a script.
    let own = script.with_extension(&by_hand::ENDING[1..]);
    let leads_there = || project.locate(&own).is_ok_and(|real| real == *file);
    if own != *file && !leads_there() {
        return Ok(None);
    }
    let bytes = project.read(&script, MOST_BYTES);
    let text = String::from_utf8(bytes.map_err(NotSaved::File)?).unwrap_or_default();
    let (name, places) = (name_of(model), name_of(&own));
    let is_named = ['"', '\''].iter().any(|quote| {
        let end = format!("{places}{quote}");
        text.contains(&end)
    });
    let after = asking(&typed::shown(&text), &format!("./{places}"));
    let asks = |texts: &Typed| {
        let asks = scripts.asks_for_places(folder, model, texts);
        asks.map_err(|why| NotSaved::Refused(format!("{name} does not run: {why}")))
    };
    let unsure = || {
        NotSaved::Refused(format!(
            "it is not sure where {name} is to ask for its places: write placed = \"./{places}\" in its \
             ka.model, then save again"
        ))
    };
    let Some(after) = after else {
        // The line is there, or in a helper that gives the model.
        return match is_named || asks(texts)? {
            true => Ok(None),
            false => Err(unsure()),
        };
    };
    if texts.get(&script).is_some_and(|typed| **typed != *text) {
        return Err(NotSaved::Refused(format!(
            "{name} has a text that is not saved, and needs one line more: save it first"
        )));
    }
    let after = typed::written(&text, &after);
    if !asks(&texts.with(&script, after.as_str().into()))? {
        return Err(unsure());
    }
    Ok(Some(Change {
        path: script,
        before: Some(text),
        after,
    }))
}

/// Writes the text of a script in its file, which is made again when it is gone. For the background.
fn write_script(
    folder: &Folder,
    (scripts, texts): (&Scripts, &Typed),
    script: &Path,
    draft: Draft,
) -> Result<SavedScript, NotSaved> {
    // The project may be above the folder that is opened, as for a run.
    let project = Folder::open(project::root_of(folder)).map_err(NotSaved::Io)?;
    if is_by_hand(script) {
        return write_places((folder, &project), (scripts, texts), script, draft);
    }
    if matches!(project.locate(script), Err(FolderError::NotFound)) {
        return write_again(folder, script, draft);
    }
    let before = match &draft.base {
        Base::Read(text) => text.clone(),
        // Nobody looked at it since the start.
        Base::Known(_) => {
            let bytes = project.read(script, MOST_BYTES).map_err(NotSaved::File)?;
            let text = String::from_utf8(bytes).ok();
            let text = text.filter(|text| draft.base.is(text));
            text.ok_or(NotSaved::Changed)?.into()
        }
    };
    let saved = save(&project, script, &before, &draft.text)?;
    Ok(SavedScript {
        script: script.to_owned(),
        draft,
        before: Some(before),
        saved,
        asking: None,
    })
}

/// The lines of a text that would be lost.
pub struct Lost {
    name: SharedString,
    lines: Vec<Line>,
    /// How many more there are.
    more: usize,
}

#[cfg(test)]
impl Lost {
    pub fn said(&self) -> Vec<String> {
        let lines = self.lines.iter().map(|line| match line {
            Line::Removed(line) => format!("-{line}"),
            Line::Added(line) => format!("+{line}"),
        });
        let more = (self.more > 0).then(|| format!("and {} more", self.more));
        lines.chain(more).collect()
    }
}

/// What a tab would lose, by its drafts. For the background.
pub fn lost(folder: &Folder, drafts: Vec<(PathBuf, Draft)>) -> Vec<Lost> {
    let most = match drafts.len() {
        1 => MOST_LINES,
        _ => MOST_OF_EACH,
    };
    let project = Folder::open(project::root_of(folder));
    let of = |(script, draft): (PathBuf, Draft)| {
        let file = match &draft.base {
            Base::Read(text) => Some(text.to_string()),
            Base::Known(_) => {
                let bytes = project.as_ref().ok();
                let bytes = bytes.and_then(|project| project.read(&script, MOST_BYTES).ok());
                bytes.and_then(|bytes| String::from_utf8(bytes).ok())
            }
        };
        let mut lines = changed(&file.unwrap_or_default(), &draft.text);
        let more = lines.len().saturating_sub(most);
        lines.truncate(most);
        Lost {
            name: name_of(&script),
            lines,
            more,
        }
    };
    drafts.into_iter().map(of).collect()
}

/// A script, as it is called when it is spoken of.
pub fn name_of(script: &Path) -> SharedString {
    let name = script.file_name().unwrap_or_default();
    shown(&name.to_string_lossy()).into()
}

/// What the question of a tab says of the texts it would lose.
pub fn sentence_of(lost: &[Lost]) -> String {
    match lost {
        [one] if is_by_hand(Path::new(&*one.name)) => {
            format!("What was placed by hand is not saved in {}.", one.name)
        }
        [one] => format!("What is typed in {} is not saved.", one.name),
        all => format!("What is typed in {} scripts is not saved.", all.len()),
    }
}

/// The lines themselves.
pub fn lines_of(lost: &[Lost], cx: &App) -> Div {
    let colors = palette(cx);
    let mute = colors.mute;
    let small = move |said: String| {
        div()
            .ui_text()
            .text_size(px(12.0))
            .text_color(mute)
            .child(said)
    };
    let cut = |line: &String| -> SharedString {
        match line.char_indices().nth(LONGEST) {
            Some((at, _)) => format!("{}…", &line[..at]).into(),
            None => line.clone().into(),
        }
    };
    let is_several = lost.len() > 1;
    let of = |(at, lost): (usize, &Lost)| {
        let lines = lost.lines.iter().map(|line| match line {
            Line::Removed(line) => DiffLine::removed(cut(line)),
            Line::Added(line) => DiffLine::added(cut(line)),
        });
        let id = SharedString::from(format!("leave-lines-{at}"));
        // The sentence says the only one.
        let name = is_several.then(|| small(lost.name.to_string()));
        let more = (lost.more > 0).then(|| small(format!("and {} more", lost.more)));
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .children(name)
            .child(DiffLines::new(id, lines))
            .children(more)
    };
    let rest = lost.len().saturating_sub(MOST_SCRIPTS);
    let rest = (rest > 0).then(|| {
        let s = if rest > 1 { "s" } else { "" };
        small(format!("and {rest} more script{s}"))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .children(lost.iter().take(MOST_SCRIPTS).enumerate().map(of))
        .children(rest)
}

impl Library {
    /// The texts that waited since the last window.
    pub(super) fn texts_listed(
        &mut self,
        (listed, gone): (Listed, BTreeSet<PathBuf>),
        cx: &mut Context<Self>,
    ) {
        for why in &listed.unread {
            message_line("warning", None, None, &format!("a text not saved: {why}"));
        }
        if let Some(why) = listed.unread.first() {
            let title = match listed.unread.len() {
                1 => "A text that was not saved cannot be read".to_owned(),
                many => format!("{many} texts that were not saved cannot be read"),
            };
            let failure = Toast::failure(title).detail(sentence(why));
            toast(failure, cx);
        }
        if listed.texts.is_empty() {
            return;
        }
        self.view
            .update(cx, |view, cx| view.restore_drafts(listed.texts, cx));
        self.wait_without_script(gone, cx);
        self.mark_unsaved(cx);
    }

    fn mark_unsaved(&mut self, cx: &mut Context<Self>) {
        let models = self.view.read(cx).unsaved_models().cloned();
        self.kept.unsaved = models.collect();
        cx.notify();
    }

    /// The view was changed: what is typed goes to the state folder, and its model has a tab.
    pub(super) fn keep_texts(&mut self, cx: &mut Context<Self>) {
        let changed = self.view.update(cx, |view, _| view.take_drafts());
        if changed.is_empty() {
            return;
        }
        // The models that were made are of other texts. The places that a hand gives change none of them:
        // they are put on what is there, and nothing runs for them.
        if !changed.iter().all(|(script, _)| is_by_hand(script)) {
            self.making.saved();
        }
        let pose = self.view.read(cx).pose.clone();
        for (script, draft) in &changed {
            let Some(draft) = draft else {
                self.waits_no_more(script, cx);
                continue;
            };
            if draft.model == *script && self.waiting.has(script) {
                // It is seen with the others that wait: a tab would have no model.
                continue;
            }
            let known = self.file_of(&draft.model);
            let row = known.and_then(|file| self.kept.row(&file));
            // What is looked at stays, and so does the keyboard.
            if let Some(row) = row.filter(|_| self.tabs.of(&draft.model).is_none()) {
                self.tabs.open_behind(row, &pose);
            }
        }
        self.give_drafts(changed);
        self.mark_unsaved(cx);
        self.write_texts(cx);
    }

    fn give_drafts(&self, changed: Vec<(PathBuf, Option<Draft>)>) {
        if let Some(texts) = self.back.texts() {
            for (script, draft) in changed {
                texts.give(script, draft);
            }
        }
    }

    /// The window closes, or opens another folder: what is typed is taken as it is.
    pub(super) fn give_texts(&mut self, cx: &mut App) {
        let changed = self.view.update(cx, |view, cx| {
            view.take_all_typed(cx);
            view.take_drafts()
        });
        self.give_drafts(changed);
    }

    pub(super) fn write_texts(&mut self, cx: &mut Context<Self>) {
        let Some(texts) = self.back.texts() else {
            return;
        };
        cx.spawn(async move |library, cx| {
            let refused = cx.background_spawn(async move { texts.write() }).await;
            // The window may be closed: its end writes what waits.
            let _ = library.update(cx, |library, cx| library.texts_written(&refused, cx));
        })
        .detach();
    }

    /// Once: what waits is [tried again](Self::try_later).
    fn texts_written(&mut self, refused: &[(PathBuf, String)], cx: &mut Context<Self>) {
        let Some((script, why)) = refused.first() else {
            if mem::take(&mut self.kept.is_text_refused) {
                toast::withdraw(NOT_WRITTEN, cx);
                self.is_taken();
            }
            return;
        };
        self.try_later(cx);
        if mem::replace(&mut self.kept.is_text_refused, true) {
            return;
        }
        say(script, why);
        let name = name_of(script);
        let title = format!("What is typed in {name} would not be there after a crash");
        let detail = format!("{} It is tried again by itself.", sentence(why));
        let failure = Toast::failure(title).detail(detail);
        toast(failure.keyed(NOT_WRITTEN), cx);
    }

    /// `Save`, for one script.
    pub(super) fn save_script(&mut self, asked: &Save, cx: &mut Context<Self>) {
        let draft = self.view.read(cx).draft_of(&asked.0).cloned();
        if let Some(draft) = draft {
            self.save_scripts(vec![(asked.0.clone(), draft)], |_, _, _| {}, cx);
        }
    }

    /// Writes scripts of the project: the one place where that is done. `then` is told whether all
    /// of them are.
    pub(super) fn save_scripts(
        &mut self,
        drafts: Vec<(PathBuf, Draft)>,
        then: impl FnOnce(&mut Self, bool, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if self.kept.is_saving {
            return;
        }
        self.kept.is_saving = true;
        let round = self.kept.round();
        let (scripts, texts) = (self.loader.scripts().clone(), self.view.read(cx).typed());
        cx.spawn(async move |library, cx| {
            let written = cx.background_spawn(async move {
                let all = drafts.into_iter().map(|(script, draft)| {
                    let written = write_script(&folder, (&scripts, &texts), &script, draft);
                    written.map_err(|why| (script, why))
                });
                all.collect::<Vec<_>>()
            });
            let written = written.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.kept.round() == round {
                    library.kept.is_saving = false;
                    let is_done = library.scripts_saved(written, cx);
                    then(library, is_done, cx);
                }
            });
        })
        .detach();
    }

    /// Whether all of them are.
    pub(super) fn scripts_saved(
        &mut self,
        written: Vec<Result<SavedScript, (PathBuf, NotSaved)>>,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut done = Vec::new();
        let mut refused = Vec::new();
        for written in written {
            match written {
                Ok(saved) => done.push(saved),
                Err(why) => refused.push(why),
            }
        }
        self.view.update(cx, |view, cx| {
            for one in &done {
                view.was_saved(&one.script, &one.draft.text, cx);
            }
            if !refused.is_empty() {
                // Its file may be another one, which is then asked about.
                view.scripts_changed(cx);
            }
        });
        if let [first, others @ ..] = &done[..] {
            let title = match others.len() {
                0 => format!("{} saved", name_of(&first.script)),
                more => format!("{} scripts saved", more + 1),
            };
            let root = self.folder().map(Folder::root);
            let place = root.and_then(|root| first.script.strip_prefix(root).ok());
            let place = place.unwrap_or(&first.script).to_string_lossy();
            // At the root it is the name, which is said.
            let detail = place.contains('/').then(|| shown(&place));
            let asking = done.iter().find(|one| one.asking.is_some());
            let detail = match asking {
                Some(one) => {
                    let name = name_of(&one.draft.model);
                    Some(format!("And the line of {name} that asks for it."))
                }
                None => detail,
            };
            self.saved_some(done, cx);
            let library = cx.weak_entity();
            let said = Toast::success(title);
            let said = match detail {
                Some(detail) => said.detail(detail),
                None => said,
            };
            let said = said.action("Undo", move |_, cx: &mut App| {
                // The window may be closed.
                let _ = library.update(cx, Self::undo);
            });
            toast(said.keyed(DONE), cx);
        }
        for (script, why) in &refused {
            let title = format!("{} is not saved", name_of(script));
            let detail = match why {
                NotSaved::Changed => "Something else changed it. Choose which text stays.".into(),
                why => {
                    let why = sentence(&why.to_string());
                    match is_by_hand(script) {
                        true => format!("{why} The pieces stay where they are."),
                        false => format!("{why} What is typed is still here."),
                    }
                }
            };
            toast(Toast::failure(title).detail(detail), cx);
        }
        refused.is_empty()
    }

    /// Puts back what the files held before they were saved together.
    pub(super) fn unsave(&mut self, last: Vec<SavedScript>, cx: &mut Context<Self>) {
        toast::withdraw(DONE, cx);
        self.kept.is_saving = true;
        let round = self.kept.round();
        cx.spawn(async move |library, cx| {
            let done = cx.background_spawn(async move {
                let all = last.into_iter().map(|one| {
                    let done = one.undo();
                    (one, done)
                });
                all.collect::<Vec<_>>()
            });
            let done = done.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.kept.round() == round {
                    library.kept.is_saving = false;
                    library.unsaved_some(done, cx);
                }
            });
        })
        .detach();
    }

    fn unsaved_some(
        &mut self,
        done: Vec<(SavedScript, Result<(), NotSaved>)>,
        cx: &mut Context<Self>,
    ) {
        let mut left = Vec::new();
        for (one, done) in done {
            let Err(why) = done else {
                self.view.update(cx, |view, cx| match &one.before {
                    Some(before) => view.was_taken_back(&one.script, (before, &one.draft), cx),
                    None => view.waits_again(&one.script, &one.draft, cx),
                });
                if one.before.is_none() {
                    self.waits(one.script, cx);
                }
                continue;
            };
            let title = format!("{} is left as it is", name_of(&one.script));
            let detail = match why {
                NotSaved::Changed | NotSaved::Moved | NotSaved::File(_) => {
                    "It was changed elsewhere since it was saved.".to_owned()
                }
                why => {
                    // The disk may allow it later.
                    left.push(one);
                    sentence(&why.to_string())
                }
            };
            toast(Toast::notice(title).detail(detail), cx);
        }
        if !left.is_empty() {
            self.saved_some(left, cx);
        }
    }

    /// The texts are those of the files again.
    pub(super) fn throw_texts(
        &mut self,
        model: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let drafts = self.view.read(cx).drafts_of(model);
        self.view.update(cx, |view, cx| {
            for (script, _) in &drafts {
                view.throw_draft(script, window, cx);
            }
        });
    }
}
