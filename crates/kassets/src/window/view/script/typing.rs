//! What is typed in the scripts and is not saved. Each such text is a draft: it goes to the model a
//! moment after the last key, from the memory, and to the disk of the project only when the user
//! saves it. The window has the files: it writes, and says here what became of them.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_design_system::{Button, Type, palette, presence_of};
use gpui_kit::base::input::{Redo, Undo};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, Context, EventEmitter, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Task,
    TestSupportExt, WeakEntity, Window, div, px,
};
use kassets_core::by_hand::is_by_hand;
use kassets_core::typed::{Typed, shown as as_shown, written};
use kassets_core::unsaved::{self, number_of};

use super::super::{Model, ModelView};
use super::{NOT_FOUND, name_of};

/// The model follows what is typed this long after the last key.
const REST: Duration = Duration::from_millis(250);

/// A hand that types without a rest is not waited for longer than this: what it typed is taken as it
/// is, for a process that is killed to lose no more.
const LONGEST: Duration = Duration::from_millis(500);

/// What a dot says of a script.
pub const NOT_SAVED: &str = "Not saved";

/// What is said over the places that a hand gives, whose text is only read here.
const BY_HAND: &str = "Written by the hand on the picture, and by ka place";

/// A script has to be written in its file.
pub struct Save(pub PathBuf);

impl EventEmitter<Save> for ModelView {}

/// The file that a text was typed over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Base {
    Read(Arc<str>),
    /// By its number: it was read before this window was open.
    Known(String),
}

impl Base {
    pub fn is(&self, file: &str) -> bool {
        match self {
            Self::Read(text) => **text == *file,
            Self::Known(number) => *number == number_of(file),
        }
    }

    /// It reads all of the text: it is for the background.
    pub fn number(&self) -> String {
        match self {
            Self::Read(text) => number_of(text),
            Self::Known(number) => number.clone(),
        }
    }
}

/// A text that is not saved.
#[derive(Clone, Debug)]
pub struct Draft {
    pub base: Base,
    /// All that the file would hold.
    pub text: Arc<str>,
    /// The model it was typed beside, as the list gives it.
    pub model: PathBuf,
    /// The file is another one now, and nobody said which text stays.
    is_disputed: bool,
}

impl Draft {
    pub fn is_disputed(&self) -> bool {
        self.is_disputed
    }
}

#[derive(Default)]
pub struct Typing {
    /// By the real paths of their scripts.
    drafts: BTreeMap<PathBuf, Draft>,
    /// The same, for what runs the scripts.
    typed: Typed,
    /// The scripts whose drafts are not those the window took last.
    changed: BTreeSet<PathBuf>,
    /// Those that are being typed in, until the hand rests.
    resting: HashMap<PathBuf, Task<()>>,
    /// The first key of each that is in no draft yet.
    since: HashMap<PathBuf, Instant>,
    /// The scripts of the project do not run: they are not typed in either.
    pub is_locked: bool,
    /// Somebody tried to.
    pub is_told: bool,
    /// What is said over the text asks which one stays: it still does while it goes away.
    is_asking: Cell<bool>,
}

impl Typing {
    pub fn has(&self, script: &Path) -> bool {
        self.drafts.contains_key(script)
    }

    /// Whether a hand types in it.
    pub fn is_resting(&self, script: &Path) -> bool {
        self.resting.contains_key(script)
    }

    /// Whether a hand types in any of them.
    pub fn is_any_resting(&self) -> bool {
        !self.resting.is_empty()
    }

    pub fn draft(&self, script: &Path) -> Option<&Draft> {
        self.drafts.get(script)
    }

    /// The scripts of the drafts that were typed beside a model.
    pub fn beside<'a>(&'a self, model: &'a Path) -> impl Iterator<Item = &'a PathBuf> {
        let all = self.drafts.iter();
        all.filter(move |(_, draft)| draft.model == model)
            .map(|(script, _)| script)
    }

    fn put(&mut self, script: &Path, draft: Option<Draft>) {
        let before = self.drafts.get(script).map(|draft| draft.text.clone());
        let is_same = before == draft.as_ref().map(|draft| draft.text.clone());
        match draft {
            Some(draft) => drop(self.drafts.insert(script.to_owned(), draft)),
            None => drop(self.drafts.remove(script)),
        }
        self.changed.insert(script.to_owned());
        if !is_same {
            self.gather();
        }
    }

    fn gather(&mut self) {
        let all = self.drafts.iter();
        self.typed = all
            .map(|(script, draft)| (script.clone(), draft.text.clone()))
            .collect();
    }
}

impl ModelView {
    /// The texts that stand for those of the disk.
    pub fn typed(&self) -> Typed {
        self.scripting.typing.typed.clone()
    }

    /// The drafts that were typed beside a model, by their scripts.
    pub fn drafts_of(&self, model: &Path) -> Vec<(PathBuf, Draft)> {
        let typing = &self.scripting.typing;
        let all = typing.beside(model);
        all.map(|script| (script.clone(), typing.drafts[script].clone()))
            .collect()
    }

    /// The drafts that the model of a script is made with, or that were typed beside it.
    pub fn drafts_used(&self, model: &Path) -> Vec<(PathBuf, Draft)> {
        let scripting = &self.scripting;
        let of = scripting.of.as_ref().filter(|of| of.path == model);
        let read = of.into_iter().flat_map(|of| [&of.used, &of.places]);
        let read: BTreeSet<&PathBuf> = read.flatten().flatten().collect();
        let is_used = |script: &PathBuf| script == model || read.contains(script);
        let all = scripting.typing.drafts.iter();
        let own = all.filter(|(script, draft)| draft.model == model || is_used(script));
        own.map(|(script, draft)| (script.clone(), draft.clone()))
            .collect()
    }

    pub fn draft_of(&self, script: &Path) -> Option<&Draft> {
        self.scripting.typing.draft(script)
    }

    /// The models beside which something is typed and not saved.
    pub fn unsaved_models(&self) -> impl Iterator<Item = &PathBuf> {
        let drafts = self.scripting.typing.drafts.values();
        drafts.map(|draft| &draft.model)
    }

    /// The drafts that changed since the last time. None for a script whose text is the one of its
    /// file again.
    pub fn take_drafts(&mut self) -> Vec<(PathBuf, Option<Draft>)> {
        let typing = &mut self.scripting.typing;
        let changed = mem::take(&mut typing.changed).into_iter();
        changed
            .map(|script| {
                let draft = typing.drafts.get(&script).cloned();
                (script, draft)
            })
            .collect()
    }

    /// The texts that were not saved when the last window went away.
    pub fn restore_drafts(&mut self, texts: Vec<unsaved::Text>, cx: &mut Context<Self>) {
        let typing = &mut self.scripting.typing;
        for text in texts {
            typing.drafts.entry(text.script).or_insert(Draft {
                base: match text.over {
                    Some(over) => Base::Read(over),
                    None => Base::Known(text.base),
                },
                text: text.text,
                model: text.model,
                is_disputed: false,
            });
        }
        typing.gather();
        self.scripting.is_due = true;
        self.by_hand.is_due = true;
        cx.notify();
    }

    /// The text that stands for this file: the one that is not saved, or the one of the disk. None while
    /// it was not read.
    pub(in crate::window::view) fn text_of(&self, file: &Path) -> Option<&Arc<str>> {
        let draft = self.scripting.typing.draft(file).map(|draft| &draft.text);
        draft.or_else(|| self.text_on_disk(file))
    }

    pub(in crate::window::view) fn text_on_disk(&self, file: &Path) -> Option<&Arc<str>> {
        self.scripting.sheets.get(file)?.disk.as_ref().ok()
    }

    /// Why the file cannot be read. None when it was, or was not yet.
    pub(in crate::window::view) fn why_not_on_disk(&self, file: &Path) -> Option<&SharedString> {
        self.scripting.sheets.get(file)?.disk.as_ref().err()
    }

    /// A hand on the pieces gives this text to their places, which is then to be saved unless it is the one
    /// of the disk.
    pub(in crate::window::view) fn hand_writes(
        &mut self,
        file: &Path,
        text: &Arc<str>,
        cx: &mut Context<Self>,
    ) {
        let disk = self.text_on_disk(file).cloned();
        let Some(of) = self.scripting.of.as_ref().map(|of| of.path.clone()) else {
            return;
        };
        let typing = &mut self.scripting.typing;
        let before = typing.draft(file).cloned();
        let draft = match (before, disk) {
            (_, Some(disk)) if disk == *text => None,
            (Some(before), _) => Some(Draft {
                text: text.clone(),
                ..before
            }),
            (None, Some(disk)) => Some(Draft {
                base: Base::Read(disk),
                text: text.clone(),
                model: of,
                is_disputed: false,
            }),
            // Nobody writes over what was not read.
            (None, None) => return,
        };
        typing.put(file, draft);
        cx.notify();
    }

    /// The text that a hand gave to the places is over this one, whatever the file holds now.
    pub(in crate::window::view) fn stands_over(&mut self, file: &Path, base: &Arc<str>) {
        if let Some(draft) = self.scripting.typing.drafts.get_mut(file) {
            draft.base = Base::Read(base.clone());
        }
        self.judge_draft(file);
    }

    /// A key changed a text: the model waits for the hand to rest.
    pub(super) fn typed_in(&mut self, script: PathBuf, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let since = self.scripting.typing.since.get(&script);
        if since.is_some_and(|since| now.saturating_duration_since(*since) >= LONGEST) {
            self.take_draft(&script, cx);
        }
        let since = &mut self.scripting.typing.since;
        since.entry(script.clone()).or_insert(now);
        let rested = script.clone();
        let rest = cx.spawn(async move |view, cx| {
            cx.background_executor().timer(REST).await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.take_draft(&rested, cx);
                // What is wrong may have waited for that.
                cx.notify();
            });
        });
        self.scripting.is_by_hand = true;
        self.scripting.leading.goes = false;
        self.scripting.typing.resting.insert(script, rest);
        // Its dot is there at once.
        cx.notify();
    }

    /// What is typed is taken as it is now, without waiting for a rest.
    pub fn take_all_typed(&mut self, cx: &mut Context<Self>) {
        let resting: Vec<PathBuf> = self.scripting.typing.resting.keys().cloned().collect();
        for script in resting {
            self.take_draft(&script, cx);
        }
    }

    /// The text of an editor becomes a draft, or no longer is one.
    pub(super) fn take_draft(&mut self, script: &Path, cx: &mut Context<Self>) {
        let scripting = &mut self.scripting;
        scripting.typing.resting.remove(script);
        scripting.typing.since.remove(script);
        // A hand on the pieces has that one: its editor only shows it.
        if is_by_hand(script) {
            return;
        }
        let Some(sheet) = scripting.sheets.get(script) else {
            return;
        };
        let Some(editor) = &sheet.editor else { return };
        let text = editor.read(cx).text(cx);
        let before = scripting.typing.draft(script);
        let disk = sheet.disk.as_ref().ok();
        if disk.is_some_and(|disk| as_shown(disk) == *text) {
            if before.is_some() {
                scripting.typing.put(script, None);
                cx.notify();
            }
            return;
        }
        let base = match (before, disk) {
            (Some(before), _) => before.base.clone(),
            (None, Some(disk)) => Base::Read(disk.clone()),
            // It is gone, and nothing was typed in it before.
            (None, None) => return,
        };
        // The ends of the lines are those of the file it was typed over.
        let over = match (&base, disk, before) {
            (Base::Read(text), ..) => text,
            (_, Some(text), _) => text,
            (_, None, Some(before)) => &before.text,
            (_, None, None) => return,
        };
        let text: Arc<str> = written(over, &text).into();
        if before.is_some_and(|before| before.text == text) {
            return;
        }
        let of = scripting.of.as_ref().map(|of| of.path.clone());
        let draft = Draft {
            base,
            text,
            model: match before {
                Some(before) => before.model.clone(),
                None => of.unwrap_or_else(|| script.to_owned()),
            },
            is_disputed: before.is_some_and(|before| before.is_disputed),
        };
        scripting.typing.put(script, Some(draft));
        cx.notify();
    }

    /// The file of a draft was read: it is the one it was typed over, or another one.
    pub(super) fn judge_draft(&mut self, script: &Path) {
        let scripting = &mut self.scripting;
        let Some(draft) = scripting.typing.draft(script) else {
            return;
        };
        let disk = scripting.sheets.get(script).map(|sheet| &sheet.disk);
        let Some(Ok(disk)) = disk else { return };
        if draft.text == *disk {
            return scripting.typing.put(script, None);
        }
        let is_disputed = !draft.base.is(disk);
        let is_same = draft.is_disputed == is_disputed;
        let mut draft = draft.clone();
        draft.is_disputed = is_disputed;
        if !is_disputed {
            if is_same && matches!(draft.base, Base::Read(_)) {
                return;
            }
            // Its lines can be compared from now on.
            draft.base = Base::Read(disk.clone());
        } else if is_same {
            return;
        }
        // Nothing of it is for the disk: it says the same.
        scripting.typing.drafts.insert(script.to_owned(), draft);
    }

    /// `Save`, for the script that is shown.
    pub fn save_script(&mut self, cx: &mut Context<Self>) {
        // What is saved is looked at as it is.
        self.stop_playing(cx);
        let Some(script) = self.scripting.path().cloned() else {
            return;
        };
        self.take_draft(&script, cx);
        // Which text stays is asked over it.
        let draft = self.scripting.typing.draft(&script);
        if draft.is_some_and(|draft| !draft.is_disputed) {
            cx.emit(Save(script));
        }
    }

    /// The file holds the text of this draft now, and this window wrote it.
    pub fn was_saved(&mut self, script: &Path, saved: &Draft, cx: &mut Context<Self>) {
        let text = &saved.text;
        let before = self.text_of(script).cloned();
        self.is_on_disk(script, text, cx);
        if is_by_hand(script) {
            if self.places_file().is_some_and(|file| file == script) {
                self.by_hand.saved_on = self.shown.as_ref().map(Model::read_id);
            }
            // A step may have been taken back since, up to the text that the disk had: it is then to be saved
            // over this one.
            let is_back =
                before.filter(|before| before != text && !self.scripting.typing.has(script));
            if let Some(before) = is_back {
                let draft = Draft {
                    base: Base::Read(text.clone()),
                    text: before,
                    model: saved.model.clone(),
                    is_disputed: false,
                };
                self.scripting.typing.put(script, Some(draft));
            }
        }
        let typing = &mut self.scripting.typing;
        if let Some(draft) = typing.draft(script) {
            // Something may be typed since.
            let draft = (draft.text != *text).then(|| Draft {
                base: Base::Read(text.clone()),
                is_disputed: false,
                ..draft.clone()
            });
            typing.put(script, draft);
        }
        cx.notify();
    }

    /// A save was taken back: the file holds what it did, and the text is as it was typed.
    pub fn was_taken_back(
        &mut self,
        script: &Path,
        (before, draft): (&Arc<str>, &Draft),
        cx: &mut Context<Self>,
    ) {
        self.take_draft(script, cx);
        self.is_on_disk(script, before, cx);
        if !self.scripting.typing.has(script)
            && let Some(sheet) = self.scripting.sheets.get_mut(script)
            && let Some(editor) = &sheet.editor
            && as_shown(&draft.text) != *editor.read(cx).text(cx)
        {
            // It had one line more since, which asked for its places: it is made again with what was typed.
            (sheet.editor, sheet._told) = (None, None);
        }
        let typing = &mut self.scripting.typing;
        let now = typing.draft(script).unwrap_or(draft).clone();
        let draft = Draft {
            base: Base::Read(before.clone()),
            is_disputed: false,
            ..now
        };
        typing.put(script, (draft.text != *before).then_some(draft));
        cx.notify();
    }

    /// The text of a script that is gone is to be saved again, as it was typed.
    pub fn waits_again(&mut self, script: &Path, draft: &Draft, cx: &mut Context<Self>) {
        self.take_draft(script, cx);
        if let Some(sheet) = self.scripting.sheets.get_mut(script) {
            sheet.disk = Err(NOT_FOUND.into());
        }
        let typing = &mut self.scripting.typing;
        let draft = Draft {
            is_disputed: false,
            ..typing.draft(script).unwrap_or(draft).clone()
        };
        typing.put(script, Some(draft));
        self.scripting.read_again();
        cx.notify();
    }

    fn is_on_disk(&mut self, script: &Path, text: &Arc<str>, cx: &mut Context<Self>) {
        if is_by_hand(script) {
            self.by_hand.read_again();
        }
        let Some(sheet) = self.scripting.sheets.get_mut(script) else {
            return;
        };
        sheet.disk = Ok(text.clone());
        if let Some(editor) = &sheet.editor {
            let text = as_shown(text).into_owned();
            editor.update(cx, |editor, cx| editor.set_saved(text, cx));
        }
        // What is being read may be from before.
        self.scripting.read_again();
    }

    /// The text that is shown is the one of the file again. One undo of the text takes it back.
    pub(super) fn take_the_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.scripting.path().cloned() {
            // As every gesture, it is a step of the history of the model.
            Some(script) if is_by_hand(&script) => {
                self.give_up_places(&script, cx);
            }
            Some(script) => self.throw_draft(&script, window, cx),
            None => {}
        }
    }

    /// What is typed in a script is given up.
    pub fn throw_draft(&mut self, script: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let scripting = &mut self.scripting;
        scripting.typing.resting.remove(script);
        scripting.typing.since.remove(script);
        if scripting.typing.has(script) {
            scripting.typing.put(script, None);
        }
        if let Some(sheet) = scripting.sheets.get_mut(script)
            && let (Ok(text), Some(editor)) = (&sheet.disk, &sheet.editor)
        {
            let text = SharedString::from(as_shown(text).into_owned());
            editor.update(cx, |editor, cx| {
                editor.set_text(text.clone(), window, cx);
                editor.set_saved(text, cx);
            });
            sheet.number = None;
        }
        cx.notify();
    }

    /// A text that was given up is to be saved again, as it was typed.
    pub fn type_again(
        &mut self,
        script: &Path,
        draft: Draft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let scripting = &mut self.scripting;
        if let Some(sheet) = scripting.sheets.get_mut(script) {
            if let Some(editor) = &sheet.editor {
                let text = as_shown(&draft.text).into_owned();
                editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
            }
            sheet.number = None;
        }
        scripting.typing.put(script, Some(draft));
        // Its file may be another one since.
        scripting.read_again();
        self.judge_draft(script);
        cx.notify();
    }

    /// The text that is typed stays, over the file as it is now. It is still to be saved.
    fn keep_mine(&mut self, cx: &mut Context<Self>) {
        if let Some(script) = self.scripting.path().cloned() {
            match is_by_hand(&script) {
                true => self.answer_places(&script, true, cx),
                false => self.keep_mine_of(&script, cx),
            }
            self.scripting.wants_keys = true;
        }
    }

    pub(in crate::window::view) fn keep_mine_of(&mut self, script: &Path, cx: &mut Context<Self>) {
        let scripting = &mut self.scripting;
        let disk = scripting.sheets.get(script).map(|sheet| &sheet.disk);
        let (Some(Ok(disk)), Some(draft)) = (disk, scripting.typing.draft(script)) else {
            return;
        };
        let draft = Draft {
            base: Base::Read(disk.clone()),
            is_disputed: false,
            ..draft.clone()
        };
        scripting.typing.put(script, Some(draft));
        cx.notify();
    }

    /// Whether what is shown of a script is not what its file holds.
    pub(super) fn is_unsaved(&self, script: &Path, cx: &App) -> bool {
        let scripting = &self.scripting;
        // The editor knows it before the hand rests.
        let editor = scripting.sheets.get(script);
        let editor = editor.and_then(|sheet| sheet.editor.as_ref());
        match editor.filter(|_| scripting.typing.resting.contains_key(script)) {
            Some(editor) => editor.read(cx).differs(),
            None => scripting.typing.has(script),
        }
    }

    /// Whether a script of the model that is looked at is not saved.
    pub(in crate::window::view) fn has_unsaved(&self, cx: &App) -> bool {
        let scripting = &self.scripting;
        let Some(of) = &scripting.of else {
            return false;
        };
        let used = of.used.iter().flatten();
        let tabs = scripting
            .tabs
            .iter()
            .filter(|_| scripting.tabs_of == of.path);
        let mut own = tabs.chain(used).chain([&of.path]);
        own.any(|script| self.is_unsaved(script, cx))
            || scripting.typing.beside(&of.path).next().is_some()
    }

    /// A key that would change a text that is only read: why nothing comes is said.
    fn tried_to_type(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let pressed = &event.keystroke;
        let held = pressed.modifiers;
        let is_typed = pressed.key_char.is_some()
            || matches!(
                pressed.key.as_str(),
                "enter" | "backspace" | "delete" | "tab"
            );
        let typing = &mut self.scripting.typing;
        if typing.is_locked && is_typed && !(held.control || held.alt || held.platform) {
            typing.is_told = true;
            cx.notify();
        }
    }

    /// Whether it is asked over the text that is shown which one stays.
    fn is_asked_over(&self) -> bool {
        let script = self.scripting.path();
        let is_awaited = script.is_some_and(|it| is_by_hand(it)) && self.is_join_awaited();
        let draft = script.and_then(|script| self.scripting.typing.draft(script));
        draft.is_some_and(Draft::is_disputed) && !is_awaited
    }

    /// What is said over the text that is shown, when it is not only a text.
    fn said_over(&self) -> Option<SharedString> {
        let scripting = &self.scripting;
        let script = scripting.path()?;
        let name = name_of(script);
        if let Some(draft) = scripting.typing.draft(script) {
            if self.is_asked_over() {
                let why = self.why_disputed(script).map(|why| format!(": {why}"));
                return Some(
                    format!("{name} changed on the disk{}", why.unwrap_or_default()).into(),
                );
            }
            if scripting.sheets.get(script)?.disk.is_err() {
                return Some(format!("{name} cannot be read on the disk any more").into());
            }
        }
        if is_by_hand(script) {
            return Some(BY_HAND.into());
        }
        let typing = &scripting.typing;
        let is_told = typing.is_locked && typing.is_told;
        is_told.then(|| "Only read: the scripts of this project do not run".into())
    }

    /// The line over the text: that its file is another one now, with the two ways to go on, or why
    /// nothing can be typed.
    pub(super) fn over_text(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (line, ink) = (palette(cx).line, palette(cx).text);
        let view = cx.weak_entity();
        let said = self.said_over();
        let is_asking = &self.scripting.typing.is_asking;
        if said.is_some() {
            is_asking.set(self.is_asked_over());
        }
        let is_asking = is_asking.get();
        presence_of("script-over", said, move |said| {
            let ways = is_asking.then(|| ways(view));
            div()
                .id("script-over-line")
                .role(Role::Status)
                .aria_label(said.clone())
                .flex()
                .items_center()
                .gap(px(8.0))
                .py(px(7.0))
                .pl(px(14.0))
                .pr(px(9.0))
                .border_b_1()
                .border_color(line)
                .ui_text()
                .text_size(px(12.5))
                .text_color(ink)
                .child(div().flex_1().min_w_0().child(said))
                .children(ways)
                .test_support()
                .into_any_element()
        })
    }

    /// The text, with what is said of a key that changes nothing.
    pub(super) fn around_text(
        &self,
        text: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .id("script-text")
            .flex_1()
            .min_h_0()
            .p(px(6.0))
            .when(self.scripting.typing.is_locked, |around| {
                around.capture_key_down(cx.listener(|view, event, _, cx| {
                    view.tried_to_type(event, cx);
                }))
            })
            .children(text)
    }

    /// Takes a step in the history of the text that is shown.
    pub(super) fn step_text(&mut self, is_back: bool, window: &mut Window, cx: &mut App) {
        let Some(editor) = self.scripting.editor() else {
            return;
        };
        let focus = editor.focus_handle(cx);
        window.focus(&focus, cx);
        match is_back {
            true => focus.dispatch_action(&Undo, window, cx),
            false => focus.dispatch_action(&Redo, window, cx),
        }
    }
}

/// `Take it` and `Keep mine`.
fn ways(view: WeakEntity<ModelView>) -> AnyElement {
    let other = view.clone();
    div()
        .flex_none()
        .flex()
        .gap(px(8.0))
        .child(
            Button::secondary("script-take", "Take it").on_click(move |_, window, cx| {
                // It is what is drawn: it is there.
                let _ = view.update(cx, |view, cx| match view.scripting.path().cloned() {
                    Some(places) if is_by_hand(&places) => view.answer_places(&places, false, cx),
                    _ => view.take_the_disk(window, cx),
                });
            }),
        )
        .child(
            Button::secondary("script-mine", "Keep mine").on_click(move |_, _, cx| {
                let _ = other.update(cx, |view, cx| view.keep_mine(cx));
            }),
        )
        .into_any_element()
}
