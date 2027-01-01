//! Closing the tab of a model asks once for all that is not kept on it: what is tried on the model and
//! on each of its variants, with its picture and its name, the picture of reference that is not kept, and
//! the texts that are not saved. All of it is kept, left where it is, or thrown away, and `Undo` brings
//! the tab back with it. Closing the window asks nothing.
//!
//! [Several tabs](all) have a question of their own.

mod all;

use std::collections::{HashMap, HashSet};
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_design_system::{
    Button, CutText, Icon, Question, QuestionPicture, Toast, Type, palette, toast,
};
use gpui_kit::{
    AnyWindowHandle, App, AppContext, ClipboardItem, Context, Div, InteractiveElement, IntoElement,
    ParentElement, RenderImage, Role, SharedString, StatefulInteractiveElement, Styled,
    TestSupportExt, Window, div, px,
};
use kassets_core::changes::{Changes, Looks};
use kassets_core::references::ReferenceError;
use kassets_core::solids::grouped;
use kassets_core::variants::{
    LONGEST_NAME, VARIANTS, Variant, VariantError, Variants, folded, name_of, next_name,
};

pub(super) use self::all::ClosedTogether;
use self::all::Together;
use super::Library;
use super::filing::DONE;
use super::references::{self, Step as Referred};
use super::setting::Artist;
use super::unsaved::{self, Lost, SavedTexts};
use super::variants::{Came, Done, Writing, path_said, say_not_kept};
use super::written::{Place, Written};
use crate::output::{message_line, shown};
use crate::window::parts::{pieces_said, still_tried};
use crate::window::pictures;
use crate::window::rows::Row;
use crate::window::said::sentence;
use crate::window::tabs::{Gone, Id};
use crate::window::trials::{Left, Step, Thrown};
use crate::window::variants::{NOT_KEPT, Of};
use crate::window::view::{Draft, Laying, Writing as ToRefer};

/// The lines to write that are given, at most.
const MOST_WRITTEN: usize = 5;

/// Past so many pictures, each is drawn smaller: they are side by side.
const LARGE: usize = 2;

#[derive(Default)]
pub struct Closing {
    /// Goes up with each question: what is read or drawn for another one is not for this one.
    number: u64,
    /// What is asked, still drawn while the question goes away.
    leaving: Option<Leaving>,
    is_asked: bool,
    /// It was answered, and what is kept is being written: the tab goes once it is.
    is_answered: bool,
    /// The name under which something could not be kept: it is not to be typed again.
    proposed: SharedString,
    together: Together,
}

struct Leaving {
    tab: Id,
    row: Row,
    file: SharedString,
    trials: Vec<Unkept>,
    /// The texts that are not saved.
    lost: Vec<Lost>,
    picture: Option<Pictured>,
}

/// The picture of reference of the model, which is not kept as it is seen.
#[derive(Clone)]
struct Pictured {
    laying: Laying,
    /// What it is called once it is kept.
    name: SharedString,
    /// What keeps it.
    writing: ToRefer,
}

/// What is tried on the model, or on one of its variants, and is not kept.
#[derive(Clone)]
struct Unkept {
    of: Of,
    changes: Changes,
    goes: Goes,
    /// How much is not kept, when it can be counted.
    counted: Option<String>,
    /// The line to write for each piece of an assembly that something is tried on: nothing else keeps
    /// it. Only known of what is seen.
    lines: Vec<SharedString>,
    /// The script that they go in, when there is one for all.
    script: Option<SharedString>,
    /// An empty one until it is drawn.
    picture: Arc<RenderImage>,
}

/// Where a trial goes when it is kept.
#[derive(Clone)]
enum Goes {
    /// Under the name that is asked.
    Asked,
    Over(Arc<Variant>),
    /// The variant is not what it was tried on any more: beside it, under this name.
    Beside(Arc<Variant>, SharedString),
    /// The variant is not there any more: it is made again, under this name.
    Again(SharedString),
    /// Only single pieces of an assembly are tried on what has this name: no variant keeps that.
    Nowhere(SharedString),
}

impl Unkept {
    fn key(&self) -> SharedString {
        self.of.variant.clone().unwrap_or("as-opened".into())
    }

    fn name(&self) -> SharedString {
        match &self.goes {
            Goes::Asked => NOT_KEPT.into(),
            Goes::Over(variant) => shown(&variant.name).into(),
            Goes::Beside(_, name) | Goes::Again(name) => shown(name).into(),
            Goes::Nowhere(name) => name.clone(),
        }
    }

    /// Whether `Keep` writes something of it.
    fn has_to_keep(&self) -> bool {
        !matches!(self.goes, Goes::Nowhere(_))
    }

    /// What becomes of the pieces that something is tried on.
    fn pieces_said(&self) -> Option<String> {
        let (names, are_many) = pieces_said(&self.changes)?;
        let script = match &self.script {
            Some(script) => script.to_string(),
            None if are_many => "the script that places them".to_owned(),
            None => "the script that places it".to_owned(),
        };
        let line = if are_many { "their lines" } else { "its line" };
        Some(format!(
            "No variant keeps {names}: use \"Keep beside its place\", or write {line} in {script}."
        ))
    }

    /// What waits in its file for a variant that is not there any more, by the name of that file.
    fn waits(&self) -> Option<&SharedString> {
        let variant = self.of.variant.as_ref();
        variant.filter(|_| matches!(self.goes, Goes::Again(_)))
    }
}

/// A tab that was closed by an answer to the question, and what it takes to have it back.
pub(super) struct Closed {
    row: Row,
    file: SharedString,
    gone: Gone,
    was_shown: bool,
    window: AnyWindowHandle,
    answer: Answer,
    /// How many things were tried before.
    pub after: u64,
}

/// What became of what was not kept. Nothing did of what was left.
#[derive(Default)]
struct Answer {
    /// Those that were kept, in the order they were written.
    kept: Vec<Step>,
    thrown: Vec<(Thrown, Option<Arc<Variant>>)>,
    /// What waited for a variant that is not there any more, by the name of its file.
    waited: Vec<(SharedString, Changes)>,
    /// The texts that were given up.
    typed: Vec<(PathBuf, Draft)>,
    saved: SavedTexts,
    /// The reference that was written, and the picture as it was before.
    pictured: Option<(Referred, Laying)>,
    /// The picture that was given up.
    unlaid: Option<Laying>,
}

impl Closing {
    /// Another folder is opened. The pictures that nobody shows any more.
    pub fn leave(&mut self) -> Vec<Arc<RenderImage>> {
        let leaving = self.leaving.take();
        *self = Self {
            number: self.number + 1,
            ..Self::default()
        };
        leaving.into_iter().flat_map(Leaving::pictures).collect()
    }

    /// The window waits for an answer: its own keys do nothing.
    pub fn is_asked(&self) -> bool {
        self.is_asked || self.together.is_asked()
    }

    #[cfg(test)]
    pub fn sentence(&self) -> String {
        let leaving = self.leaving.as_ref();
        leaving.map(Leaving::sentence).unwrap_or_default()
    }

    #[cfg(test)]
    pub fn lost_lines(&self) -> Vec<String> {
        let lost = self.leaving.iter().flat_map(|leaving| &leaving.lost);
        lost.flat_map(Lost::said).collect()
    }

    /// The first one.
    #[cfg(test)]
    pub fn picture(&self) -> Option<&Arc<RenderImage>> {
        Some(&self.leaving.as_ref()?.trials.first()?.picture)
    }
}

impl Leaving {
    fn pictures(self) -> impl Iterator<Item = Arc<RenderImage>> {
        self.trials.into_iter().map(|trial| trial.picture)
    }

    /// What the question says: how much is not kept, and what becomes of it.
    fn sentence(&self) -> String {
        let mut said = Vec::new();
        if !self.lost.is_empty() {
            said.push(unsaved::sentence_of(&self.lost));
        }
        match &self.trials[..] {
            [] => {}
            [one] => said.push(match &one.counted {
                Some(counted) => format!("{NOT_KEPT}: {counted}."),
                None => "What is tried on it is not kept.".to_owned(),
            }),
            all => {
                let is_own = |trial: &Unkept| trial.of.variant.is_none();
                let count = all.iter().filter(|trial| !is_own(trial)).count();
                let s = if count == 1 { "" } else { "s" };
                let on = match all.iter().any(is_own) {
                    true => format!("the model and on {} variant{s}", grouped(count as u64)),
                    false => format!("{} variant{s}", grouped(count as u64)),
                };
                said.push(format!("What is tried on {on} is not kept."));
            }
        }
        said.extend(self.trials.iter().filter_map(|trial| match &trial.goes {
            Goes::Beside(variant, name) => {
                let (variant, name) = (shown(&variant.name), shown(name));
                let why = format!("{variant} changed on the disk");
                Some(format!(
                    "{why}: what is tried here is kept beside it, as {name}."
                ))
            }
            Goes::Again(name) => {
                let name = shown(name);
                Some(format!(
                    "{name} is not there any more: kept, it is made again."
                ))
            }
            Goes::Asked | Goes::Over(_) | Goes::Nowhere(_) => None,
        }));
        said.extend(self.trials.iter().filter_map(Unkept::pieces_said));
        let has_others = !self.trials.is_empty() || !self.lost.is_empty();
        if let Some(Pictured { laying, name, .. }) = &self.picture {
            let (was, name) = (shown(&laying.name), shown(name));
            said.push(match laying.kept {
                Some(_) => format!("What is changed of the reference {name} is not saved."),
                None => format!("The picture {was} is not kept: kept, it is a reference, {name}."),
            });
        }
        if has_others {
            said.push("Left as it is, it is there the next time.".to_owned());
        }
        // Nothing of it is on the disk.
        if self.picture.is_some() {
            said.push("Left, the picture waits until the window is closed.".to_owned());
        }
        said.join(" ")
    }

    fn asks_a_name(&self) -> bool {
        let mut all = self.trials.iter();
        all.any(|trial| matches!(trial.goes, Goes::Asked))
    }

    /// Whether something can be kept or saved. What is tried on single pieces is not.
    fn has_to_keep(&self) -> bool {
        !self.lost.is_empty() || self.has_a_trial_to_keep()
    }

    fn has_a_trial_to_keep(&self) -> bool {
        self.picture.is_some() || self.trials.iter().any(Unkept::has_to_keep)
    }

    /// What the main action does, once it is known whether it takes the place of a variant.
    fn keeps(&self, is_over: bool) -> &'static str {
        let has_no_trial = !self.has_a_trial_to_keep();
        match (self.lost.is_empty(), has_no_trial, is_over) {
            (true, _, false) => "Keep",
            (true, _, true) => "Replace",
            (false, true, _) => "Save",
            (false, false, false) => "Save and keep",
            (false, false, true) => "Save and replace",
        }
    }
}

/// The lines to write in the scripts for what is tried on single pieces, each to copy.
fn lines_to_write(lines: &[&SharedString], cx: &App) -> Div {
    let colors = palette(cx);
    let lines = lines.iter().enumerate().map(|(at, line)| {
        let text = line.to_string();
        let copy = Button::icon(
            SharedString::from(format!("leave-copy-{at}")),
            Icon::Lucide("clipboard"),
            "Copy the line",
        )
        .on_click(move |_, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            toast(Toast::success("The line is copied").keyed("copied"), cx);
        });
        let line = SharedString::clone(line);
        let call = div()
            .id(SharedString::from(format!("leave-write-{at}")))
            .role(Role::Label)
            .aria_label(line.clone())
            .flex_1()
            .min_w_0()
            .mono(11.5)
            .text_color(colors.text)
            .child(CutText::new(
                SharedString::from(format!("leave-write-{at}-call")),
                line,
            ))
            .test_support();
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .pl(px(8.0))
            .rounded(px(7.0))
            .border_1()
            .border_color(colors.field_line)
            .bg(colors.field)
            .child(call)
            .child(copy)
    });
    div().flex().flex_col().gap(px(6.0)).children(lines)
}

/// The first of these names that is free, which is not any more.
fn free_name(name: &str, taken: &mut HashSet<String>) -> SharedString {
    let name = match taken.contains(&folded(name)) {
        true => next_name(name, taken),
        false => name.to_owned(),
    };
    taken.insert(folded(&name));
    name.into()
}

/// What a variant was called, from the name of its file, which is all that is left of it:
/// `blue-seat-8s6p` is `Blue seat`.
fn name_from(file: &str) -> String {
    let words = file.rsplit_once('-').map_or(file, |(words, _)| words);
    let words = words.replace('-', " ");
    let mut letters = words.chars();
    let first = letters.next().map(|letter| letter.to_ascii_uppercase());
    let name: String = first.into_iter().chain(letters).collect();
    name_of(&name).unwrap_or_else(|| "Variant".to_owned())
}

impl Library {
    /// Closes a tab, whatever asks for it. When something of its model is not kept nor saved, it is asked
    /// first what becomes of that, once what the disk has of it is known.
    pub(super) fn close(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing.is_answered {
            return;
        }
        self.hands_are_done(cx);
        let row = self.tabs.row(id).cloned();
        let Some(row) = row.filter(|row| self.kept.unkept(&row.place.path).is_some()) else {
            return self.close_tab(id, window, cx);
        };
        let model = row.place.path.clone();
        let (Some(folder), Some(file)) = (self.folder().cloned(), self.file_of(&model)) else {
            return;
        };
        self.closing.number += 1;
        let (number, round) = (self.closing.number, self.kept.round());
        // A tab may not have been looked at since the start.
        let is_known = self.kept.has(&file);
        let drafts = self.view.read(cx).drafts_of(&model);
        let (disk, index) = (self.back.disk(), self.varying.index());
        cx.spawn_in(window, async move |library, cx| {
            let from = model.clone();
            let read = cx.background_spawn(async move {
                let disk = disk.as_deref();
                let written = disk.map(|disk| disk.write()).unwrap_or_default();
                let came =
                    (!is_known).then(|| Came::read(disk, &folder, &from, index.as_deref(), None));
                let waiting = disk.map(|disk| disk.waits(&folder, &from));
                let lost = unsaved::lost(&folder, drafts);
                (written, came, waiting.unwrap_or_default(), lost)
            });
            let (written, came, waiting, lost) = read.await;
            // The window may be closed.
            let _ = library.update_in(cx, |library, window, cx| {
                let is_there = library.tabs.row(id).is_some() && !library.closing.is_asked();
                if library.kept.round() != round || library.closing.number != number || !is_there {
                    return;
                }
                library.read_to_close((&row, &file), written, came, cx);
                let trials = library.unkept_of(&file, waiting, cx);
                let picture = library.unkept_picture(id, &file, cx);
                if trials.is_empty() && lost.is_empty() && picture.is_none() {
                    return library.close_tab(id, window, cx);
                }
                let leaving = Leaving {
                    tab: id,
                    row,
                    file,
                    trials,
                    lost,
                    picture,
                };
                library.ask_to_leave(leaving, window, cx);
            });
        })
        .detach();
    }

    /// A hand that is still on a control, or on the keys, has done what it did.
    fn hands_are_done(&mut self, cx: &mut Context<Self>) {
        self.view.update(cx, |view, cx| {
            view.let_piece_go(cx);
            view.trials.finish();
            view.take_all_typed(cx);
        });
        self.keep_trials(cx);
        self.keep_texts(cx);
    }

    /// The picture of reference of a model, if it is not kept as it is, and what would keep it.
    fn unkept_picture(&self, tab: Id, file: &SharedString, cx: &App) -> Option<Pictured> {
        let view = self.view.read(cx);
        let laying = view.placing.on(file).filter(|laying| laying.is_unkept())?;
        let (name, writing) = match view.reference_to_save(file) {
            Some(writing) => (laying.name.clone(), writing),
            None => {
                let name = view.free_reference_name(file)?;
                let is_seen = view.shown().is_some_and(|shown| shown.file == *file);
                let pose = match is_seen {
                    true => &view.pose,
                    false => self.tabs.pose(tab),
                };
                let stood = pose.stood(cx.background_executor().now());
                let writing = view.reference_to_keep(file, name.clone(), stood)?;
                (name, writing)
            }
        };
        Some(Pictured {
            laying: laying.clone(),
            name,
            writing,
        })
    }

    fn read_to_close(
        &mut self,
        (row, file): (&Row, &SharedString),
        written: Vec<Written>,
        came: Option<Came>,
        cx: &mut Context<Self>,
    ) {
        self.trials_written(written, cx);
        if let Some(came) = came {
            self.kept.knows(file, row);
            self.came(file, &row.place.path, came, cx);
            self.say_gone(cx);
        }
    }

    /// All that is tried on a model and not kept: on itself, on each of its variants, then what waits for
    /// those that are not there any more.
    fn unkept_of(
        &self,
        file: &SharedString,
        waiting: Vec<(String, Changes)>,
        cx: &App,
    ) -> Vec<Unkept> {
        let view = self.view.read(cx);
        let trials = &view.trials;
        let variants = trials.variants.list(file);
        let mut taken: HashSet<String> = variants.iter().map(|it| folded(&it.name)).collect();
        let mut all = Vec::new();
        let mut add = |of: Of, changes: Changes, goes: Goes| {
            // The lines are known of the model that is shown, as it is made now.
            let is_seen = trials.worn().as_ref() == Some(&of) && !changes.placed().is_empty();
            let lines = is_seen.then(|| view.lines_to_write()).flatten();
            all.push(Unkept {
                counted: trials.counted(&of, &changes),
                lines: lines.unwrap_or_default(),
                script: is_seen.then(|| view.script_of_pieces()).flatten(),
                of,
                changes,
                goes,
                picture: pictures::nothing(),
            });
        };
        let tried = |of: &Of| {
            let changes = trials.of(of).filter(|_| trials.is_unkept(of));
            changes.cloned()
        };
        let opened = Of::opened(file);
        if let Some(changes) = tried(&opened) {
            let goes = match trials.has_to_keep(&opened) {
                true => Goes::Asked,
                false => Goes::Nowhere(NOT_KEPT.into()),
            };
            add(opened, changes, goes);
        }
        for variant in variants {
            let of = Of::on(file, variant);
            let Some(changes) = tried(&of) else { continue };
            let goes = match (trials.has_to_keep(&of), trials.has_moved(&of)) {
                (false, _) => Goes::Nowhere(shown(&variant.name).into()),
                (true, true) => Goes::Beside(variant.clone(), free_name(&variant.name, &mut taken)),
                (true, false) => Goes::Over(variant.clone()),
            };
            add(of, changes, goes);
        }
        for (gone, changes) in waiting {
            // The window may not know yet that it is gone.
            if variants.iter().any(|variant| variant.file == gone) {
                continue;
            }
            let goes = Goes::Again(free_name(&name_from(&gone), &mut taken));
            let of = Of {
                file: file.clone(),
                variant: Some(gone.into()),
            };
            add(of, changes, goes);
        }
        all
    }

    fn ask_to_leave(&mut self, leaving: Leaving, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.closing.leaving.replace(leaving);
        for picture in before.into_iter().flat_map(Leaving::pictures) {
            // It is a texture of the window, which nobody shows any more.
            let _ = window.drop_image(picture);
        }
        self.closing.is_asked = true;
        // In a small window the last message is over the buttons of the question.
        toast::withdraw(DONE, cx);
        self.draw_leaving(cx);
        cx.notify();
    }

    /// Makes the pictures of the question, one after the other and away from the window.
    fn draw_leaving(&mut self, cx: &mut Context<Self>) {
        let (Some(folder), Some(leaving)) = (self.folder().cloned(), &self.closing.leaving) else {
            return;
        };
        let view = self.view.read(cx);
        let Some(sitter) = view.sitter(&leaving.file) else {
            return;
        };
        let due = leaving.trials.iter().map(|trial| {
            let looks = view.trials.looks_with(&leaving.file, Some(&trial.changes));
            (trial.changes.clone(), looks)
        });
        let due: Vec<(Changes, Option<Looks>)> = due.collect();
        let smaller = if due.len() > LARGE { 2 } else { 1 };
        let model = leaving.row.place.path.clone();
        let artist = Artist {
            device: sitter.device,
            queue: sitter.queue,
            folder,
            scripts: self.loader.scripts().clone(),
            typed: view.typed(),
            textures: self.varying.textures,
        };
        let (seen, number) = (sitter.seen, self.closing.number);
        cx.spawn(async move |library, cx| {
            for (at, (changes, looks)) in due.into_iter().enumerate() {
                let seen = seen.as_ref().zip(looks);
                let seen = seen.filter(|(seen, _)| seen.is_for(&changes));
                let drawn = match seen {
                    Some((seen, looks)) => {
                        let ready = seen.ready.clone();
                        artist.draw(ready, Arc::new(looks), smaller, cx).await
                    }
                    None => artist.read(&model, &changes, smaller, cx).await,
                };
                let picture = match drawn {
                    Ok(Some(picture)) => picture,
                    Ok(None) => continue,
                    Err(error) => {
                        let what = format!("the question has no picture: {error}");
                        message_line("warning", None, None, &what);
                        // The others may have theirs.
                        continue;
                    }
                };
                let is_wanted = library.update(cx, |library, cx| {
                    let closing = &mut library.closing;
                    let leaving = closing.leaving.as_mut();
                    let leaving = leaving.filter(|_| closing.number == number);
                    let trial = leaving.and_then(|leaving| leaving.trials.get_mut(at));
                    let Some(trial) = trial else { return false };
                    trial.picture = picture;
                    cx.notify();
                    true
                });
                // The window may be closed.
                if !is_wanted.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    /// The question of a tab that is closed. It is drawn all the time, to come and go.
    pub(super) fn leaving(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = |answer: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let library = cx.weak_entity();
            move |window: &mut Window, cx: &mut App| {
                // It is what is drawn: it is there.
                let _ = library.update(cx, |library, cx| answer(library, window, cx));
            }
        };
        let leaving = self.closing.leaving.as_ref();
        let name = leaving.map(|leaving| leaving.row.name.clone());
        let name = name.unwrap_or_default();
        let question = Question::new("leave", format!("Close {name}?"))
            .open(self.closing.is_asked)
            .on_cancel(on(|library, _, cx| {
                library.closing.is_asked = false;
                cx.notify();
            }));
        let Some(leaving) = leaving else {
            return question;
        };
        let pictures = leaving.trials.iter().map(|trial| {
            let picture = trial.picture.clone();
            let picture = QuestionPicture::new(trial.key(), trial.name(), picture);
            match trial.goes {
                Goes::Asked => picture.asked(),
                _ => picture,
            }
        });
        let question = question.sentence(leaving.sentence()).pictures(pictures);
        // Where nothing can be kept, to leave it is what is offered first.
        let question = match leaving.has_to_keep() {
            true => question.other("stay", "Leave it", on(Self::leave_it)),
            false => question,
        };
        let question = match leaving.trials.is_empty() && leaving.picture.is_none() {
            true => question.danger("Do not save", on(Self::throw_it_away)),
            false => question.danger("Throw away", on(Self::throw_it_away)),
        };
        let lines = leaving.trials.iter().flat_map(|trial| &trial.lines);
        let lines: Vec<&SharedString> = lines.take(MOST_WRITTEN).collect();
        let question = match (leaving.lost.is_empty(), lines.is_empty()) {
            (true, true) => question,
            (false, true) => question.body(unsaved::lines_of(&leaving.lost, cx)),
            (true, false) => question.body(lines_to_write(&lines, cx)),
            (false, false) => {
                let both = div().flex().flex_col().gap(px(12.0));
                let both = both.child(unsaved::lines_of(&leaving.lost, cx));
                question.body(both.child(lines_to_write(&lines, cx)))
            }
        };
        if !leaving.has_to_keep() {
            return question.action("Leave it", on(Self::leave_it));
        }
        if !leaving.asks_a_name() {
            let keep = on(|library, window, cx| {
                library.keep_it(None, window, cx);
            });
            return question.action(leaving.keeps(false), keep);
        }
        let taken = self.names_taken(leaving, cx);
        let words = [leaving.keeps(false), leaving.keeps(true)];
        let library = cx.weak_entity();
        question.named_action(
            self.closing.proposed.clone(),
            move |name, _: &App| {
                let there = taken.get(&folded(name));
                let word = words[usize::from(there.is_some())];
                if let Some(why) = there.copied().flatten() {
                    return (words[0].into(), Some(why.into()));
                }
                let why = name_of(name).is_none().then(|| {
                    let most = format!("A name is one line of {LONGEST_NAME} characters at most.");
                    most.into()
                });
                (word.into(), why)
            },
            move |name, window, cx| {
                let asked =
                    library.update(cx, |library, cx| library.keep_it(Some(name), window, cx));
                match asked.unwrap_or(true) {
                    true => Ok(()),
                    false => Err("Something else is being written. Try again.".into()),
                }
            },
        )
    }

    /// The names that the model has, folded, and why the one that is asked cannot be this one. It takes
    /// the place of the others.
    fn names_taken(&self, leaving: &Leaving, cx: &App) -> HashMap<String, Option<&'static str>> {
        let trials = &self.view.read(cx).trials;
        let variants = trials.variants.list(&leaving.file).iter();
        let variants = variants.map(|variant| {
            let has_moved = trials.has_moved(&Of::on(&leaving.file, variant));
            let why = has_moved.then_some("It changed on the disk. Give this another name.");
            (folded(&variant.name), why)
        });
        let mut taken: HashMap<_, _> = variants.collect();
        for trial in &leaving.trials {
            let mut why = "Something else is kept under this name. Give this another one.";
            let name = match &trial.goes {
                Goes::Asked => continue,
                Goes::Nowhere(_) => {
                    // The model as it was opened has no name.
                    let Some(variant) = trials.variants.get(&trial.of) else {
                        continue;
                    };
                    why = "Something is tried on its pieces. Give this another name.";
                    folded(&variant.name)
                }
                Goes::Over(variant) => folded(&variant.name),
                Goes::Beside(_, name) | Goes::Again(name) => folded(name),
            };
            taken.insert(name, Some(why));
        }
        taken
    }

    /// All of it stays where it was tried and typed, and the model loses its tab.
    fn leave_it(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if mem::take(&mut self.closing.is_asked) {
            self.closed(Answer::default(), window, cx);
        }
    }

    /// `Keep`: the texts are saved, then each trial is written in its variant, then the tab goes. It
    /// stays when something could not be. False when something else is being written.
    fn keep_it(
        &mut self,
        name: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.closing.is_asked {
            return true;
        }
        if self.varying.is_busy || self.kept.is_saving {
            return false;
        }
        let (Some(folder), Some(leaving)) = (self.folder().cloned(), &self.closing.leaving) else {
            return true;
        };
        let model = leaving.row.place.path.clone();
        let trials = &self.view.read(cx).trials;
        let writings = leaving.trials.iter().filter_map(|trial| {
            let (on, over, called) = match &trial.goes {
                Goes::Asked => {
                    let name = name.clone()?;
                    let over = trials.variants.named(&leaving.file, &name).cloned();
                    (None, over, name)
                }
                Goes::Over(variant) => {
                    let name = variant.name.clone().into();
                    (Some(variant.clone()), Some(variant.clone()), name)
                }
                Goes::Beside(variant, name) => (Some(variant.clone()), None, name.clone()),
                Goes::Again(name) => (None, None, name.clone()),
                Goes::Nowhere(_) => return None,
            };
            Some(Writing {
                folder: folder.clone(),
                model: model.clone(),
                from: trial.of.clone(),
                changes: trial.changes.clone(),
                on,
                name: over.as_ref().map_or(called, |it| it.name.clone().into()),
                over,
                is_named: matches!(trial.goes, Goes::Asked),
                then_export: false,
            })
        });
        let writings: Vec<Writing> = writings.collect();
        self.closing.is_asked = false;
        self.closing.is_answered = true;
        cx.notify();
        let window = window.window_handle();
        let drafts = self.view.read(cx).drafts_of(&model);
        if drafts.is_empty() {
            self.write_all(writings, SavedTexts::default(), window, cx);
            return true;
        }
        let then = move |library: &mut Self, is_done: bool, cx: &mut Context<Self>| {
            if !is_done {
                // It was said why.
                library.closing.is_answered = false;
                return;
            }
            // It is taken back with the rest.
            let saved = match library.varying.steps.pop() {
                Some(Done::Saved(saved)) => saved,
                other => {
                    library.varying.steps.extend(other);
                    SavedTexts::default()
                }
            };
            library.write_all(writings, saved, window, cx);
        };
        self.save_scripts(drafts, then, cx);
        true
    }

    /// Writes the trials one after the other, up to one that cannot be.
    fn write_all(
        &mut self,
        writings: Vec<Writing>,
        saved: SavedTexts,
        window: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) {
        self.varying.is_busy = true;
        let round = self.varying.round();
        let leaving = self.closing.leaving.as_ref();
        let pictured = leaving.and_then(|leaving| {
            let picture = leaving.picture.clone()?;
            let folder = self.folder()?.clone();
            Some((folder, leaving.row.place.path.clone(), picture.writing))
        });
        cx.spawn(async move |library, cx| {
            let given = writings.clone();
            let written = cx.background_spawn(async move {
                let mut all = Vec::new();
                for writing in &given {
                    all.push(writing.write());
                    if matches!(all.last(), Some(Err(_))) {
                        return (all, None);
                    }
                }
                let pictured = pictured
                    .map(|(folder, model, asked)| references::write(&folder, Some(model), asked));
                (all, pictured)
            });
            let (written, pictured) = written.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() == round {
                    library.varying.is_busy = false;
                    let written = writings.into_iter().zip(written);
                    library.all_written(written, pictured, saved, window, cx);
                }
            });
        })
        .detach();
    }

    fn all_written(
        &mut self,
        written: impl Iterator<Item = (Writing, Result<Variant, VariantError>)>,
        pictured: Option<Result<Referred, ReferenceError>>,
        saved: SavedTexts,
        window: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) {
        let mut answer = Answer {
            saved,
            ..Answer::default()
        };
        let mut refused = None;
        for (writing, written) in written {
            match written {
                Ok(kept) => {
                    let step = self.is_kept(&writing, Arc::new(kept), cx);
                    if let Some(gone) = self.gone_variant(&step.from, cx) {
                        self.waits_as(&writing.model, &gone, Changes::default(), cx);
                    }
                    answer.kept.push(step);
                }
                Err(why) => refused = Some((writing, why)),
            }
        }
        self.keep_trials(cx);
        self.list_variants(cx);
        self.count_exports(cx);
        let Some((writing, why)) = refused else {
            match pictured {
                Some(Ok(mut step)) => {
                    let leaving = self.closing.leaving.as_ref();
                    let before = leaving.and_then(|leaving| leaving.picture.clone());
                    self.reference_written(&mut step, cx);
                    answer.pictured = before.map(|before| (step, before.laying));
                }
                Some(Err(why)) => {
                    self.stays_open(answer, cx);
                    let failure = Toast::failure("The picture was not kept");
                    return toast(failure.detail(references::sentence_of(&why)), cx);
                }
                None => {}
            }
            self.closing.proposed = SharedString::default();
            let library = cx.weak_entity();
            // The window is held while its library is.
            cx.defer(move |cx| {
                // It may be closed.
                let _ = window.update(cx, |_, window, cx| {
                    let _ = library.update(cx, |library, cx| library.closed(answer, window, cx));
                });
            });
            return;
        };
        if writing.is_named {
            self.closing.proposed = writing.name.clone();
        }
        self.stays_open(answer, cx);
        say_not_kept(&writing.name, &why, cx);
        if matches!(why, VariantError::Changed | VariantError::NotThere) {
            // Nobody told it: it is seen as it is, and asked.
            self.variants_again(cx);
        }
    }

    /// Something could not be kept: the tab stays, and what was done before is done.
    fn stays_open(&mut self, answer: Answer, cx: &mut Context<Self>) {
        self.closing.is_answered = false;
        let Some(leaving) = &self.closing.leaving else {
            return;
        };
        let model = leaving.row.place.path.clone();
        if !answer.saved.is_empty() {
            let mut saved = answer.saved;
            saved.after = self.varying.tries;
            self.varying.steps.push(Done::Saved(saved));
        }
        for step in answer.kept {
            let last = (model.clone(), step);
            self.varying.steps.push(Done::Kept(Box::new(last)));
        }
        self.say_last(cx);
    }

    /// The variant that a trial is made on, by the name of its file, when it is not there any more.
    pub(super) fn gone_variant(&self, of: &Of, cx: &App) -> Option<SharedString> {
        let trials = &self.view.read(cx).trials;
        let variant = of.variant.clone();
        variant.filter(|_| trials.variants.get(of).is_none())
    }

    /// What waits on a model for a variant that is not there any more is this.
    pub(super) fn waits_as(
        &mut self,
        model: &Path,
        gone: &SharedString,
        changes: Changes,
        cx: &mut Context<Self>,
    ) {
        let (Some(disk), Some(folder)) = (self.back.disk(), self.folder()) else {
            return;
        };
        let is_any = !changes.is_empty();
        disk.give_left(folder, model, gone, changes);
        self.kept.mark(model, Some(gone), is_any);
        self.varying.waits(model, gone, is_any);
        self.write_trials_soon(cx);
    }

    /// `Throw away`: the model and its variants are as they were kept, and the texts as they were saved.
    fn throw_it_away(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !mem::take(&mut self.closing.is_asked) {
            return;
        }
        let Some(leaving) = &self.closing.leaving else {
            return;
        };
        let model = leaving.row.place.path.clone();
        let trials = leaving.trials.clone();
        let pictured = leaving.picture.is_some().then(|| leaving.file.clone());
        let mut answer = Answer {
            typed: self.view.read(cx).drafts_of(&model),
            ..Answer::default()
        };
        self.throw_texts(&model, window, cx);
        if let Some(file) = pictured {
            answer.unlaid = self.take_picture_off(&file, cx);
        }
        self.throw_trials(&model, trials, &mut answer, cx);
        self.closed(answer, window, cx);
    }

    fn take_picture_off(&mut self, file: &str, cx: &mut Context<Self>) -> Option<Laying> {
        self.view.update(cx, |view, cx| {
            cx.notify();
            view.placing.take_off(file)
        })
    }

    /// The model and its variants are as they were kept. `answer` holds what it takes to try the same
    /// again.
    fn throw_trials(
        &mut self,
        model: &Path,
        trials: Vec<Unkept>,
        answer: &mut Answer,
        cx: &mut Context<Self>,
    ) {
        for trial in trials {
            if let Some(gone) = trial.waits().cloned() {
                self.waits_as(model, &gone, Changes::default(), cx);
                answer.waited.push((gone, trial.changes));
                continue;
            }
            let Some(place) = self.place_of(model, &trial.of, cx) else {
                continue;
            };
            let thrown = self.view.update(cx, |view, cx| {
                cx.notify();
                view.trials.throw(&trial.of)
            });
            let variant = place.variant.clone();
            answer.thrown.extend(thrown.map(|thrown| (thrown, variant)));
            self.throw_trial(place, cx);
        }
    }

    fn throw_trial(&mut self, place: Place, cx: &mut Context<Self>) {
        if let Some(disk) = self.back.disk() {
            // The one of another window stays with the model.
            let is_other = disk.throw(place.clone());
            let variant = place.variant.as_ref().map(|it| it.file.as_str());
            self.kept.mark(&place.model, variant, is_other);
        }
        self.settled_with_the_other(&place, cx);
        self.write_trials_soon(cx);
    }

    /// The question was answered: the tab goes, and all of it can be taken back.
    fn closed(&mut self, answer: Answer, window: &mut Window, cx: &mut Context<Self>) {
        self.closing.is_answered = false;
        let Some(leaving) = &self.closing.leaving else {
            return;
        };
        let (tab, row, file) = (leaving.tab, leaving.row.clone(), leaving.file.clone());
        let said = self.said_of(&answer, leaving);
        let view = self.view.read(cx);
        if view.tab() == tab {
            // Where it is looked at from now.
            self.tabs.keep(tab, &view.pose);
        }
        let was_shown = tab == self.tabs.shown();
        let Some(gone) = self.tabs.close(tab) else {
            return;
        };
        self.guest_tab_closed(tab, cx);
        if was_shown {
            self.turn_to_shown(window, cx);
        }
        self.keep_trials(cx);
        self.varying.steps.push(Done::Closed(Box::new(Closed {
            row,
            file,
            gone,
            was_shown,
            window: window.window_handle(),
            answer,
            after: self.varying.tries,
        })));
        self.say_last(cx);
        let library = cx.weak_entity();
        let said = said.action("Undo", move |_, cx: &mut App| {
            // The window may be closed.
            let _ = library.update(cx, Self::undo);
        });
        toast(said.keyed(DONE), cx);
        cx.notify();
    }

    /// What the message says of an answer.
    fn said_of(&self, answer: &Answer, leaving: &Leaving) -> Toast {
        let Leaving {
            row,
            trials,
            lost,
            picture,
            ..
        } = leaving;
        let is_tried = !trials.is_empty() || picture.is_some();
        let is_typed = !lost.is_empty();
        let made_by = unsaved::made_by(lost);
        let made = made_by.join(" and ");
        let tried = match made_by.len() {
            2 => format!("tried, {made}"),
            _ => format!("tried and {made}"),
        };
        let mut scripts = answer.saved.scripts();
        let saved = match (scripts.len(), scripts.next()) {
            (1, Some(one)) => Some((
                format!("{} saved", unsaved::name_of(one)),
                // At the root it is the name, which is said.
                self.file_of(one)
                    .filter(|file| file.contains('/'))
                    .unwrap_or_default(),
            )),
            (_, None) => None,
            _ => {
                let all = unsaved::counted(answer.saved.scripts());
                Some((format!("{all} saved"), Default::default()))
            }
        };
        let kept = match &answer.kept[..] {
            [] => None,
            [one] => Some((
                format!("{} kept", shown(&one.kept.name)),
                path_said(&one.kept).into(),
            )),
            all => Some((
                format!("{} variants kept", grouped(all.len() as u64)),
                format!("{VARIANTS}/").into(),
            )),
        };
        let pictured = answer.pictured.as_ref().map(|(step, _)| {
            let (title, detail) = step.said();
            (title, shown(&detail.unwrap_or_default()).into())
        });
        let all: Vec<(String, SharedString)> =
            [saved, kept, pictured].into_iter().flatten().collect();
        let titles: Vec<&str> = all.iter().map(|(title, _)| title.as_str()).collect();
        let (title, detail) = match all.last() {
            Some((_, detail)) => (titles.join(", "), detail.clone()),
            None => {
                let is_thrown = !(answer.thrown.is_empty()
                    && answer.waited.is_empty()
                    && answer.typed.is_empty())
                    || answer.unlaid.is_some();
                let detail = match (is_thrown, is_tried) {
                    (true, true) if !is_typed => "What was tried on it is thrown away.".to_owned(),
                    (true, true) => format!("What was {tried} is thrown away."),
                    (true, false) => format!("What was {made} in it is not saved."),
                    (false, true) if !is_typed => {
                        "What is tried on it stays with it, not kept.".to_owned()
                    }
                    (false, true) => format!("What is {tried} stays with it, not kept."),
                    (false, false) => format!("What is {made} in it stays with it, not saved."),
                };
                let title = format!("{} closed", row.name);
                return Toast::notice(title).detail(detail);
            }
        };
        // A variant says nothing of single pieces: they wait with the model.
        let left = leaving.trials.iter().find_map(|trial| {
            let is_thrown = |(thrown, _): &(Thrown, _)| thrown.of == trial.of;
            let is_left = !answer.thrown.iter().any(is_thrown);
            still_tried(&trial.changes, trial.script.as_deref()).filter(|_| is_left)
        });
        let detail = match (detail.is_empty(), left) {
            (true, None) => return Toast::success(title),
            (false, None) => detail,
            (true, Some(left)) => left.into(),
            (false, Some(left)) => format!("{detail}. {left}").into(),
        };
        Toast::success(title).detail(detail)
    }

    /// `Undo`: the tab is there again, at its place, with all that was not kept.
    pub(super) fn reopen(&mut self, last: Box<Closed>, cx: &mut Context<Self>) {
        let (library, window) = (cx.weak_entity(), last.window);
        // The window is held while its library is.
        cx.defer(move |cx| {
            // It may be closed.
            let _ = window.update(cx, |_, window, cx| {
                let _ = library.update(cx, |library, cx| library.reopen_in(last, window, cx));
            });
        });
    }

    fn reopen_in(&mut self, mut last: Box<Closed>, window: &mut Window, cx: &mut Context<Self>) {
        self.hands_are_done(cx);
        if let Some(why) = self.stays_closed(&last.row, &last.file, &last.answer, cx) {
            toast(Toast::notice("Nothing was undone").detail(why), cx);
            self.varying.steps.push(Done::Closed(last));
            return self.say_last(cx);
        }
        toast::withdraw(DONE, cx);
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        let trials = &self.view.read(cx).trials;
        let back = last.answer.kept.iter().rev().map(|step| {
            let worn: Vec<Changes> = trials.every_without(&step.to()).cloned().collect();
            (step.kept.clone(), step.before.clone(), worn)
        });
        let back: Vec<_> = back.collect();
        let pictured = last.answer.pictured.take();
        if back.is_empty() && pictured.is_none() {
            return self.come_back(last, Vec::new(), window, cx);
        }
        self.varying.is_busy = true;
        let round = self.varying.round();
        cx.spawn_in(window, async move |library, cx| {
            let done = cx.background_spawn(async move {
                let all = back.into_iter().map(|(kept, before, worn)| {
                    Variants::of(&folder)?.take_back_kept(&kept, before.as_deref(), &worn)
                });
                let all = all.collect::<Vec<_>>();
                let pictured = pictured.map(|(step, laying)| {
                    let done = step.take_back(&folder);
                    ((step, laying), done)
                });
                (all, pictured)
            });
            let (done, pictured) = done.await;
            // The window may be closed.
            let _ = library.update_in(cx, |library, window, cx| {
                if library.varying.round() == round {
                    library.varying.is_busy = false;
                    if let Some((before, done)) = pictured {
                        library.picture_comes_back(&last.file, before, done, cx);
                    }
                    library.come_back(last, done, window, cx);
                }
            });
        })
        .detach();
    }

    /// Why what was closed cannot come back: something else is there since.
    fn stays_closed(&self, row: &Row, file: &str, answer: &Answer, cx: &App) -> Option<String> {
        let view = self.view.read(cx);
        let trials = &view.trials;
        let Answer {
            kept,
            thrown,
            typed,
            ..
        } = answer;
        let is_tried = kept.iter().any(|step| !trials.can_take_back(step))
            || thrown
                .iter()
                .any(|(thrown, _)| trials.is_unkept(&thrown.of));
        // Another picture was put on it.
        let had_one = answer.pictured.is_some() || answer.unlaid.is_some();
        let now = view.placing.on(file);
        let is_laid = had_one && now.is_some_and(Laying::is_unkept);
        if is_tried || is_laid {
            let name = &row.name;
            return Some(format!(
                "Something else is tried on {name} since. Take it back first."
            ));
        }
        let mut typed = typed.iter().map(|(script, _)| script);
        let script = typed.find(|script| view.draft_of(script).is_some())?;
        let name = unsaved::name_of(script);
        Some(format!(
            "Something else is typed in {name} since. Take it back first."
        ))
    }

    /// `done` says whether each of those that were kept is not any more, from the last one.
    fn come_back(
        &mut self,
        last: Box<Closed>,
        done: Vec<Result<(), VariantError>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Closed {
            row,
            file,
            gone,
            was_shown,
            mut answer,
            ..
        } = *last;
        let model = row.place.path.clone();
        // First: what is not kept would give its model another tab.
        let tab = match self.tabs.of(&model) {
            Some(tab) => tab,
            None => self.tabs.bring_back(gone),
        };
        for (step, done) in mem::take(&mut answer.kept).into_iter().rev().zip(done) {
            match done {
                Ok(()) => {
                    self.give_back(&model, step, cx);
                }
                Err(why) => self.stays_kept(&model, step, &why, cx),
            }
        }
        let saved = mem::take(&mut answer.saved);
        self.give_thrown_back(&model, &file, answer, window, cx);
        if !saved.is_empty() {
            self.unsave(saved, cx);
        }
        self.keep_trials(cx);
        self.list_variants(cx);
        self.count_exports(cx);
        self.draw_again(&file, cx);
        self.say_last(cx);
        if was_shown {
            self.go(tab, window, cx);
        }
        cx.notify();
    }

    /// What was thrown away of a model is there again.
    fn give_thrown_back(
        &mut self,
        model: &Path,
        file: &SharedString,
        answer: Answer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for (thrown, variant) in answer.thrown {
            self.bring_trial(model, thrown, variant, cx);
        }
        for (gone, changes) in answer.waited {
            self.waits_as(model, &gone, changes, cx);
        }
        self.view.update(cx, |view, cx| {
            for (script, draft) in answer.typed {
                view.type_again(&script, draft, window, cx);
            }
            if let Some(laying) = answer.unlaid {
                view.lay_again(file.clone(), laying, cx);
            }
            cx.notify();
        });
    }

    fn stays_kept(&mut self, model: &Path, step: Step, why: &VariantError, cx: &mut App) {
        let title = format!("{} stays kept", shown(&step.kept.name));
        let detail = match why {
            VariantError::Changed | VariantError::NotThere => {
                "It was changed elsewhere since.".to_owned()
            }
            why => {
                // The disk may allow it later.
                let last = (model.to_owned(), step);
                self.varying.steps.push(Done::Kept(Box::new(last)));
                sentence(&shown(&why.to_string()))
            }
        };
        toast(Toast::notice(title).detail(detail), cx);
    }

    /// What was thrown away is tried again.
    fn bring_trial(
        &mut self,
        model: &Path,
        thrown: Thrown,
        variant: Option<Arc<Variant>>,
        cx: &mut Context<Self>,
    ) {
        match variant.filter(|_| self.gone_variant(&thrown.of, cx).is_some()) {
            // Something else took its variant away meanwhile.
            Some(variant) => {
                let changes = thrown.changes().clone();
                let left = Left {
                    variant,
                    changes,
                    moved: thrown.moved,
                    is_brought: false,
                };
                self.were_left(model, vec![left], cx);
                self.say_gone(cx);
            }
            None => self.view.update(cx, |view, cx| {
                view.trials.bring(thrown);
                cx.notify();
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variant_that_is_gone_is_called_by_its_file() {
        assert_eq!(name_from("blue-seat-8s6p"), "Blue seat");
        assert_eq!(name_from("8s6p"), "8s6p");
        assert_eq!(name_from("-8s6p"), "Variant");
        let mut taken = HashSet::from(["blue seat".to_owned()]);
        assert_eq!(free_name("Blue seat", &mut taken), "Blue seat 2");
        assert_eq!(free_name("Blue seat", &mut taken), "Blue seat 3");
    }
}
