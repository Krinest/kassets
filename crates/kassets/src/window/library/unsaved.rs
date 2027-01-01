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
use kassets_core::by_hand::writing::{Change, NotWritten};
use kassets_core::by_hand::{self, is_by_hand};
use kassets_core::folder::FolderError;
use kassets_core::scripts::MOST_BYTES;
use kassets_core::scripts::asking::{asking, its_model, names};
use kassets_core::solids::grouped;
use kassets_core::typed::{
    self, Line, NotSaved, Saved, Typed, changed, is_gone, save_again, save_all, undo_all,
};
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
                    over: match &draft.base {
                        Base::Read(over) if is_by_hand(&script) => Some(over.clone()),
                        _ => None,
                    },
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
            let is_without = |text: &&Text| match is_by_hand(&text.script) {
                // The first gesture of a hand makes the file of its places: it is not gone, it is not there
                // yet. Without their model, nothing leads to them.
                true => has_no_model(&project, &text.model),
                false => is_gone(&project, &text.script),
            };
            let gone = listed.texts.iter().filter(is_without);
            let gone = gone.map(|text| text.script.clone()).collect();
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

/// Whether nothing is at the place of a model, or leads to one from there. When the disk does not say it, it
/// may be there.
pub fn has_no_model(folder: &Folder, model: &Path) -> bool {
    let found = folder.locate(model);
    found.is_err_and(|why| !matches!(why, FolderError::Io(_)))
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
}

/// What one save wrote. It is taken back whole, or not at all.
#[derive(Default)]
pub struct SavedTexts {
    scripts: Vec<SavedScript>,
    /// Their files, and that of a script that has one line more.
    files: Vec<Saved>,
    /// The name of that script: it did not ask for its places yet.
    asking: Option<SharedString>,
    /// How many times something was tried before: what was done last is taken back first.
    pub after: u64,
}

impl SavedTexts {
    pub fn is_empty(&self) -> bool {
        self.scripts.is_empty()
    }

    /// The scripts whose text was saved.
    pub fn scripts(&self) -> impl ExactSizeIterator<Item = &Path> {
        self.scripts.iter().map(|one| &*one.script)
    }
}

/// Why nothing of a save is written.
pub struct Stopped {
    /// The text that stopped it.
    pub script: PathBuf,
    pub why: NotSaved,
    /// Others were to be saved with it.
    pub has_others: bool,
}

/// Makes the file of a script again, over nothing. For the background.
pub fn write_again(folder: &Folder, script: &Path, draft: Draft) -> Result<SavedTexts, NotSaved> {
    let project = Folder::open(project::root_of(folder)).map_err(NotSaved::Io)?;
    let saved = save_again(&project, script, &draft.text)?;
    Ok(SavedTexts {
        scripts: vec![SavedScript {
            script: script.to_owned(),
            draft,
            before: None,
        }],
        files: vec![saved],
        asking: None,
        after: 0,
    })
}

/// What the file of a script holds, once it is known to be the one that the text was typed over. None when
/// it is gone: it is then made again.
fn before_script(
    project: &Folder,
    script: &Path,
    draft: &Draft,
) -> Result<Option<Arc<str>>, NotSaved> {
    if matches!(project.locate(script), Err(FolderError::NotFound)) {
        return Ok(None);
    }
    match &draft.base {
        Base::Read(text) => Ok(Some(text.clone())),
        // Nobody looked at it since the start.
        Base::Known(_) => {
            let bytes = project.read(script, MOST_BYTES).map_err(NotSaved::File)?;
            let text = String::from_utf8(bytes).ok();
            let text = text.filter(|text| draft.base.is(text));
            Ok(Some(text.ok_or(NotSaved::Changed)?.into()))
        }
    }
}

/// The same for the places that a hand gave. None when there is no file yet: it is as an empty one.
fn before_places(project: &Folder, file: &Path, draft: &Draft) -> Result<Option<String>, NotSaved> {
    let bytes = match project.read(file, by_hand::MOST_BYTES) {
        Ok(bytes) => Some(bytes),
        Err(FolderError::NotFound) => None,
        Err(why) => return Err(NotSaved::File(why)),
    };
    // Nobody can choose between it and what is here.
    let not_a_text = |_| NotSaved::Refused("it is not UTF-8 on the disk any more".to_owned());
    let before = bytes.map(|bytes| String::from_utf8(bytes).map_err(not_a_text));
    let before = before.transpose()?;
    match draft.base.is(before.as_deref().unwrap_or_default()) {
        true => Ok(before),
        false => Err(NotSaved::Changed),
    }
}

/// What the script needs to ask for its places. None when it does already. `texts` stand for those of the
/// disk, that of the places among them, and `written` are the scripts that are saved with them.
fn line_for(
    (folder, project): (&Folder, &Folder),
    (scripts, texts): (&Scripts, &Typed),
    (file, model): (&Path, &Path),
    written: &[Change],
) -> Result<Option<Change>, NotSaved> {
    let name = name_of(model);
    let script = project.locate(model).map_err(|why| match why {
        FolderError::NotFound => NotSaved::Refused(format!(
            "its model, {name}, is not there any more, and nothing else asks for it"
        )),
        why => NotSaved::File(why),
    })?;
    let text = match written.iter().find(|it| it.path == script) {
        Some(change) => change.after.clone(),
        None => {
            let bytes = project.read(&script, MOST_BYTES).map_err(NotSaved::File)?;
            String::from_utf8(bytes).unwrap_or_default()
        }
    };
    let asks = |text: &str| {
        let texts = texts.with(&script, text.into());
        let asked = scripts.asks_for_places(folder, model, &texts);
        let asked =
            asked.map_err(|why| NotSaved::Refused(format!("{name} does not run: {why}")))?;
        Ok::<_, NotSaved>(asked.as_deref() == Some(file))
    };
    let own = script.with_extension(&by_hand::ENDING[1..]);
    let leads_there = || project.locate(&own).is_ok_and(|real| real == *file);
    if own != *file && !leads_there() {
        // Another file was asked for by a script, and may not be any more.
        return match names(&text, &name_of(file)) || asks(&text)? {
            true => Ok(None),
            false => Err(NotSaved::Refused(format!(
                "no script asks for it any more: {name} did"
            ))),
        };
    }
    let places = name_of(&own);
    let is_typed = texts.get(&script).is_some_and(|typed| **typed != *text);
    let first = || {
        NotSaved::Refused(format!(
            "{name} has a text that is not saved, and needs one line more: save it first"
        ))
    };
    let unsure = || {
        NotSaved::Refused(format!(
            "it is not sure where {name} is to ask for its places: write placed = \"./{places}\" in {}, \
             then save again",
            its_model(&text)
        ))
    };
    let Some(after) = asking(&typed::shown(&text), &format!("./{places}")) else {
        // The line is there, or in a helper that gives the model.
        return match names(&text, &places) || asks(&text)? {
            true => Ok(None),
            false if is_typed => Err(first()),
            false => Err(unsure()),
        };
    };
    if is_typed {
        return Err(first());
    }
    let after = typed::written(&text, &after);
    if !asks(&after)? {
        return Err(unsure());
    }
    Ok(Some(Change {
        path: script,
        before: Some(text),
        after,
    }))
}

/// Writes texts in their files, all of them or none: those of scripts, and the places that a hand gave, as
/// `ka place` does, with the line of the script that asks for them when there is none. For the background.
fn write_texts(
    folder: &Folder,
    (scripts, texts): (&Scripts, &Typed),
    drafts: Vec<(PathBuf, Draft)>,
) -> Result<SavedTexts, Stopped> {
    let has_others = drafts.len() > 1;
    let stopped = |script: &Path, why| Stopped {
        script: script.to_owned(),
        why,
        has_others,
    };
    // The project may be above the folder that is opened, as for a run.
    let project = Folder::open(project::root_of(folder)).map_err(|why| {
        let first = drafts.first().map(|(script, _)| script.clone());
        stopped(&first.unwrap_or_default(), NotSaved::Io(why))
    })?;
    let (places, others): (Vec<_>, Vec<_>) =
        (drafts.into_iter()).partition(|(script, _)| is_by_hand(script));
    let (mut all, mut asking) = (Vec::new(), None);
    let mut written: Vec<Change> = Vec::new();
    for (script, draft) in others {
        let before = before_script(&project, &script, &draft);
        let before = before.map_err(|why| stopped(&script, why))?;
        written.push(Change {
            path: script.clone(),
            before: before.as_deref().map(str::to_owned),
            after: draft.text.to_string(),
        });
        all.push(SavedScript {
            script,
            draft,
            before,
        });
    }
    let mut changes = Vec::new();
    for (file, draft) in places {
        let before = before_places(&project, &file, &draft);
        let before = before.map_err(|why| stopped(&file, why))?;
        let texts = texts.with(&file, draft.text.clone());
        let of = (&*file, &*draft.model);
        let line = line_for((folder, &project), (scripts, &texts), of, &written);
        if let Some(line) = line.map_err(|why| stopped(&file, why))? {
            asking = Some(name_of(&draft.model));
            // Over what is typed in the script, when that is saved too: a file is written once.
            match written.iter_mut().find(|it| it.path == line.path) {
                Some(typed) => typed.after = line.after,
                None => written.push(line),
            }
        }
        changes.push(Change {
            path: file.clone(),
            before: before.clone(),
            after: draft.text.to_string(),
        });
        all.push(SavedScript {
            script: file,
            draft,
            // What takes it back gives an empty text for one that was not there.
            before: Some(before.unwrap_or_default().into()),
        });
    }
    // The places first: no script asks for those that are not there yet.
    changes.append(&mut written);
    let files = save_all(&project, &changes).map_err(|refused| {
        let own = all.iter().find(|one| one.script == refused.path);
        match (own, refused.left.is_empty()) {
            (Some(own), true) => stopped(&own.script, refused.why),
            // The script that has one line more, which is for the places.
            (own, _) => {
                let last = own.or(all.last()).map(|one| &*one.script);
                let name = name_of(&refused.path);
                let why = refused.said(|path| name_of(path).to_string());
                let why = NotSaved::Refused(format!("{name}: {why}"));
                stopped(last.unwrap_or(&refused.path), why)
            }
        }
    })?;
    Ok(SavedTexts {
        scripts: all,
        files,
        asking,
        after: 0,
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
        let more = (self.more > 0).then(|| format!("and {} more", grouped(self.more as u64)));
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

/// Several texts, as they are counted. Not all of them may be scripts.
pub fn counted<'a>(mut texts: impl ExactSizeIterator<Item = &'a Path>) -> String {
    let count = texts.len();
    match texts.any(is_by_hand) {
        true => format!("{} files", grouped(count as u64)),
        false => format!("{} scripts", grouped(count as u64)),
    }
}

impl Lost {
    fn is_placed(&self) -> bool {
        is_by_hand(Path::new(&*self.name))
    }
}

/// What the question of a tab says of the texts it would lose.
pub fn sentence_of(lost: &[Lost]) -> String {
    let (placed, typed): (Vec<_>, Vec<_>) = lost.iter().partition(|lost| lost.is_placed());
    let scripts = match &typed[..] {
        [one] => one.name.to_string(),
        all => format!("{} scripts", grouped(all.len() as u64)),
    };
    match (&placed[..], typed.is_empty()) {
        ([], _) => format!("What is typed in {scripts} is not saved."),
        ([one], true) => format!("What was placed by hand is not saved in {}.", one.name),
        (all, true) => {
            let count = all.len();
            format!(
                "What was placed by hand is not saved in {} files.",
                grouped(count as u64)
            )
        }
        (_, false) => {
            format!("What is typed in {scripts} and what was placed by hand are not saved.")
        }
    }
}

/// How the texts that a tab would lose came to be, in the words of its message.
pub fn made_by(lost: &[Lost]) -> Vec<&'static str> {
    let is_any = |is_placed: bool| lost.iter().any(|lost| lost.is_placed() == is_placed);
    let typed = is_any(false).then_some("typed");
    typed
        .into_iter()
        .chain(is_any(true).then_some("placed by hand"))
        .collect()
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
        let more =
            (lost.more > 0).then(|| small(format!("and {} more", grouped(lost.more as u64))));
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
        small(format!("and {} more script{s}", grouped(rest as u64)))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .children(lost.iter().take(MOST_SCRIPTS).enumerate().map(of))
        .children(rest)
}

fn say_not_saved(stopped: &Stopped, cx: &mut App) {
    let title = format!("{} is not saved", name_of(&stopped.script));
    let detail = match &stopped.why {
        NotSaved::Changed => "Something else changed it. Choose which text stays.".into(),
        why => {
            let why = sentence(&why.to_string());
            // Without their model, no piece is seen.
            let is_alone = matches!(stopped.why, NotSaved::Taken);
            match is_by_hand(&stopped.script) {
                true if is_alone => format!("{why} What was placed is still here."),
                true => format!("{why} The pieces stay where they are."),
                false => format!("{why} What is typed is still here."),
            }
        }
    };
    let detail = match stopped.has_others {
        true => format!("{detail} Nothing else is saved either."),
        false => detail,
    };
    toast(Toast::failure(title).detail(detail), cx);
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
                many => format!(
                    "{} texts that were not saved cannot be read",
                    grouped(many as u64)
                ),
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
            if (draft.model == *script || is_by_hand(script)) && self.waiting.has(script) {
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
            // A piece that is held is where it is.
            view.let_piece_go(cx);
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
            let written = cx
                .background_spawn(async move { write_texts(&folder, (&scripts, &texts), drafts) });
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

    /// Whether they are.
    pub(super) fn scripts_saved(
        &mut self,
        written: Result<SavedTexts, Stopped>,
        cx: &mut Context<Self>,
    ) -> bool {
        let saved = match written {
            Ok(saved) => saved,
            Err(stopped) => {
                // Its file may be another one, which is then asked about.
                self.view.update(cx, |view, cx| view.scripts_changed(cx));
                say_not_saved(&stopped, cx);
                return false;
            }
        };
        self.view.update(cx, |view, cx| {
            for one in &saved.scripts {
                view.was_saved(&one.script, &one.draft, cx);
            }
        });
        let title = match &saved.scripts[..] {
            [] => return true,
            [one] => format!("{} saved", name_of(&one.script)),
            _ => format!("{} saved", counted(saved.scripts())),
        };
        let detail = match (&saved.asking, saved.scripts().next()) {
            (Some(name), _) => Some(format!("And the line of {name} that asks for it.")),
            (None, first) => first.and_then(|first| {
                let root = self.folder().map(Folder::root);
                let place = root.and_then(|root| first.strip_prefix(root).ok());
                let place = place.unwrap_or(first).to_string_lossy();
                // At the root it is the name, which is said.
                place.contains('/').then(|| shown(&place))
            }),
        };
        let after = self.varying.tries;
        self.saved_some(SavedTexts { after, ..saved }, cx);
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
        true
    }

    /// Puts back what the files held before they were saved together.
    pub(super) fn unsave(&mut self, last: SavedTexts, cx: &mut Context<Self>) {
        toast::withdraw(DONE, cx);
        self.kept.is_saving = true;
        let round = self.kept.round();
        cx.spawn(async move |library, cx| {
            let undone = cx.background_spawn(async move {
                let done = undo_all(&last.files);
                (last, done)
            });
            let (last, done) = undone.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.kept.round() == round {
                    library.kept.is_saving = false;
                    library.unsaved_some(last, done, cx);
                }
            });
        })
        .detach();
    }

    fn unsaved_some(
        &mut self,
        last: SavedTexts,
        done: Result<(), NotWritten>,
        cx: &mut Context<Self>,
    ) {
        let Err(stopped) = done else {
            for one in last.scripts {
                self.view.update(cx, |view, cx| match &one.before {
                    Some(before) => view.was_taken_back(&one.script, (before, &one.draft), cx),
                    None => view.waits_again(&one.script, &one.draft, cx),
                });
                if one.before.is_none() {
                    self.waits(one.script, cx);
                }
            }
            return;
        };
        let name = name_of(&stopped.path);
        let is_changed = matches!(
            stopped.why,
            NotSaved::Changed | NotSaved::Moved | NotSaved::File(_)
        );
        let why = match is_changed && stopped.left.is_empty() {
            true => "It was changed elsewhere since it was saved.".to_owned(),
            false => sentence(&stopped.said(|path| name_of(path).to_string())),
        };
        let said = match last.files.len() {
            1 => Toast::notice(format!("{name} is left as it is")).detail(why),
            _ => {
                let what = format!("{name}: {why} The others are left with it.");
                Toast::notice("Nothing was undone").detail(what)
            }
        };
        toast(said, cx);
        if !is_changed {
            // The disk may allow it later.
            self.saved_some(last, cx);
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
