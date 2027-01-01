//! Several tabs are closed at once, or all that is tried is thrown away without closing one: one question
//! for all of it, which says on which models something is tried, and one `Undo`. What is not a trial, a
//! text that is not saved or a picture of reference, stays as it is unless its own line is ticked.

use std::collections::HashMap;
use std::mem;
use std::path::PathBuf;

use gpui_design_system::{
    ChoiceRow, CutText, FollowFocus, Question, ScrollArea, Toast, Type, palette, toast,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AppContext, Context, Div, FontWeight, Hsla,
    InteractiveElement, IntoElement, ParentElement, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};
use kassets_core::by_hand::is_by_hand;
use kassets_core::changes::Changes;
use kassets_core::solids::grouped;

use super::{Answer, Unkept};
use crate::window::library::Library;
use crate::window::library::filing::DONE;
use crate::window::library::unsaved::counted;
use crate::window::library::variants::{Came, Done};
use crate::window::parts::of_each;
use crate::window::rows::Row;
use crate::window::tabs::{GoneTogether, Id};
use crate::window::view::Laying;

/// The models that are named: the others are counted.
const NAMED: usize = 3;
/// Past this height, the lines that can be ticked scroll: three of them, and the top of the next.
const TALLEST: f32 = 180.0;

#[derive(Default)]
pub struct Together {
    /// What is asked, still drawn while the question goes away.
    asked: Option<Asked>,
    is_asked: bool,
    scroll: ScrollHandle,
}

struct Asked {
    what: What,
    /// Those on which something is not kept.
    models: Vec<Held>,
}

/// What is to be done once it is answered.
#[derive(Clone)]
enum What {
    /// These tabs are closed. One may stay, and is then what is looked at.
    Close(Vec<Id>, Option<Id>),
    /// All that is tried is thrown away. So many of the models have no tab.
    Throw(usize),
}

/// A model on which something is not kept.
#[derive(Clone)]
struct Held {
    row: Row,
    file: SharedString,
    /// As its tab says it.
    name: SharedString,
    trials: Vec<Unkept>,
    /// How many texts beside it are not saved, of its scripts and of what a hand placed, and what is said of
    /// them.
    texts: usize,
    texts_said: SharedString,
    is_pictured: bool,
    /// Their lines are ticked: they go too.
    are_texts_ticked: bool,
    is_picture_ticked: bool,
}

/// What a line that can be ticked is about.
#[derive(Clone, Copy)]
enum Other {
    Texts,
    Picture,
}

/// The tabs that were closed at once, what was thrown away, and what it takes to have all of it back.
pub struct ClosedTogether {
    /// None when no tab was closed.
    gone: Option<GoneTogether>,
    models: Vec<(Row, SharedString, Answer)>,
    window: AnyWindowHandle,
    /// How many things were tried before.
    pub after: u64,
}

impl Together {
    pub fn is_asked(&self) -> bool {
        self.is_asked
    }

    #[cfg(test)]
    pub fn title(&self) -> String {
        self.asked.as_ref().map(Asked::title).unwrap_or_default()
    }
}

#[cfg(test)]
impl super::Closing {
    pub fn title_of_all(&self) -> String {
        self.together.title()
    }
}

impl Asked {
    /// Those on which something is tried.
    fn tried(&self) -> impl Iterator<Item = &Held> {
        self.models.iter().filter(|held| !held.trials.is_empty())
    }

    fn title(&self) -> String {
        let tried = self.tried().count();
        match &self.what {
            What::Close(ids, _) => {
                let tabs = of_each(&[(ids.len(), "tab")]);
                match (ids.len(), tried) {
                    (_, 0) => format!("Close {tabs}?"),
                    (1, _) => format!("Close {tabs}, with something tried?"),
                    _ => format!(
                        "Close {tabs}, {} with something tried?",
                        grouped(tried as u64)
                    ),
                }
            }
            What::Throw(_) => {
                let models = of_each(&[(tried, "model")]);
                format!("Throw away all that is tried, in {models}?")
            }
        }
    }

    fn sentence(&self) -> Option<String> {
        let tried = self.tried().count();
        let is_in_no_file = "What is tried is in no file yet.";
        match (&self.what, tried) {
            (_, 0) => None,
            (What::Close(..) | What::Throw(0), _) => Some(is_in_no_file.to_owned()),
            (What::Throw(_), 1) => Some(format!("{is_in_no_file} The model has no tab.")),
            (What::Throw(1), _) => Some(format!("{is_in_no_file} 1 of them has no tab.")),
            (What::Throw(many), _) => Some(format!(
                "{is_in_no_file} {} of them have no tab.",
                grouped(*many as u64)
            )),
        }
    }
}

impl Held {
    fn is_any(&self) -> bool {
        !self.trials.is_empty() || self.texts > 0 || self.is_pictured
    }

    /// How much is tried on it, as the foot of the panel counts it.
    fn counted(&self) -> String {
        if let [one] = &self.trials[..] {
            let counted = one.counted.clone();
            return counted.unwrap_or_else(|| "something tried".to_owned());
        }
        let on = self.trials.iter();
        let variants = on.filter(|trial| trial.of.variant.is_some()).count();
        let variants_said = of_each(&[(variants, "variant")]);
        match variants < self.trials.len() {
            true => format!("on the model and {variants_said}"),
            false => format!("on {variants_said}"),
        }
    }
}

/// The lines of a list, one under the other in a frame.
fn framed(color: Hsla) -> Div {
    div()
        .border_1()
        .border_color(color)
        .rounded(px(8.0))
        .overflow_hidden()
}

/// A line of a list: what it is about at the left, what is said of it at the right.
fn line(
    id: String,
    is_first: bool,
    (name, said): (SharedString, SharedString),
    cx: &App,
) -> AnyElement {
    let colors = palette(cx);
    let cut = SharedString::from(format!("{id}-name"));
    div()
        .id(SharedString::from(id))
        .role(Role::Label)
        .aria_label(format!("{name}, {said}"))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(9.0))
        .px(px(11.0))
        .py(px(7.0))
        .when(!is_first, |line| {
            line.border_t_1().border_color(colors.line)
        })
        .ui_text()
        .text_size(px(13.0))
        .line_height(px(20.0))
        .child(
            div()
                .min_w_0()
                .font_weight(FontWeight::MEDIUM)
                .child(CutText::new(cut, name)),
        )
        .child(
            div()
                .ml_auto()
                .flex_none()
                .text_size(px(12.5))
                .text_color(colors.faint)
                .child(said),
        )
        .test_support()
        .into_any_element()
}

impl Library {
    /// Closes all the tabs, but for one when it is said. It is asked first what becomes of what is not
    /// kept on their models, once what the disk has of it is known. No tab goes before the answer.
    pub fn close_tabs(&mut self, stays: Option<Id>, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing.is_answered {
            return;
        }
        self.hands_are_done(cx);
        let models = self.tabs.models().filter(|(id, _)| Some(*id) != stays);
        let ids: Vec<Id> = models.map(|(id, _)| id).collect();
        if ids.is_empty() {
            return;
        }
        let rows = ids.iter().filter_map(|id| self.tabs.row(*id));
        let rows = rows.filter(|row| self.kept.unkept(&row.place.path).is_some());
        let rows = rows.cloned().collect();
        self.ask_for_all(What::Close(ids, stays), rows, window, cx);
    }

    /// `Throw away all that is tried`: on the models that have a tab, then on the others.
    pub fn throw_all_tried(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing.is_answered {
            return;
        }
        self.hands_are_done(cx);
        let rows = self.tabs.models().map(|(_, row)| row);
        let rows = rows.filter(|row| self.kept.is_tried(&row.place.path));
        let mut rows: Vec<Row> = rows.cloned().collect();
        let others = self.kept.every_tried();
        let others = others.filter(|model| self.tabs.of(model).is_none());
        // One whose file is gone is seen nowhere: its trial waits for it to be found again.
        let mut others: Vec<Row> = others
            .filter_map(|model| self.rows.find(model).cloned())
            .collect();
        others.sort_by(|a, b| a.place.path.cmp(&b.place.path));
        let without = others.len();
        rows.extend(others);
        self.ask_for_all(What::Throw(without), rows, window, cx);
    }

    /// Reads what is not kept on these models, and asks when there is something.
    fn ask_for_all(
        &mut self,
        what: What,
        rows: Vec<Row>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        let models = rows.into_iter().filter_map(|row| {
            let file = self.file_of(&row.place.path)?;
            Some((row, file))
        });
        let models: Vec<(Row, SharedString)> = models.collect();
        if models.is_empty() {
            return self.all_goes(what, Vec::new(), false, window, cx);
        }
        self.closing.number += 1;
        let (number, round) = (self.closing.number, self.kept.round());
        // A tab may not have been looked at since the start.
        let due = models.iter().map(|(row, file)| {
            let is_known = self.kept.has(file);
            (row.place.path.clone(), is_known)
        });
        let due: Vec<(PathBuf, bool)> = due.collect();
        let (disk, index) = (self.back.disk(), self.varying.index());
        cx.spawn_in(window, async move |library, cx| {
            let read = cx.background_spawn(async move {
                let disk = disk.as_deref();
                let written = disk.map(|disk| disk.write()).unwrap_or_default();
                let read = due.into_iter().map(|(model, is_known)| {
                    let index = index.as_deref();
                    let came = (!is_known).then(|| Came::read(disk, &folder, &model, index, None));
                    let waiting = disk.map(|disk| disk.waits(&folder, &model));
                    (came, waiting.unwrap_or_default())
                });
                (written, read.collect::<Vec<_>>())
            });
            let (written, read) = read.await;
            // The window may be closed.
            let _ = library.update_in(cx, |library, window, cx| {
                let is_other = library.kept.round() != round || library.closing.number != number;
                if is_other || library.closing.is_asked() {
                    return;
                }
                library.trials_written(written, cx);
                let names = library.names_of_tabs();
                let mut held = Vec::new();
                for ((row, file), (came, waiting)) in models.into_iter().zip(read) {
                    library.read_to_close((&row, &file), Vec::new(), came, cx);
                    let name = names.get(&row.place.path).unwrap_or(&row.name).clone();
                    held.push(library.held_by(&what, (row, file, name), waiting, cx));
                }
                held.retain(Held::is_any);
                if held.is_empty() {
                    return library.all_goes(what, held, false, window, cx);
                }
                let models = held;
                let together = &mut library.closing.together;
                together.asked = Some(Asked { what, models });
                together.is_asked = true;
                together.scroll = ScrollHandle::default();
                // In a small window the last message is over the buttons of the question.
                toast::withdraw(DONE, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// What the tabs are called, by their models.
    fn names_of_tabs(&self) -> HashMap<PathBuf, SharedString> {
        let models = self.tabs.models().map(|(_, row)| row.place.path.clone());
        models.zip(self.tabs.names()).collect()
    }

    fn held_by(
        &self,
        what: &What,
        (row, file, name): (Row, SharedString, SharedString),
        waiting: Vec<(String, Changes)>,
        cx: &App,
    ) -> Held {
        let trials = self.unkept_of(&file, waiting, cx);
        let view = self.view.read(cx);
        // The others are nothing that is tried.
        let is_closed = matches!(what, What::Close(..));
        let (drafts, is_pictured) = match is_closed {
            true => (
                view.drafts_of(&row.place.path),
                view.placing.on(&file).is_some_and(Laying::is_unkept),
            ),
            false => (Vec::new(), false),
        };
        let texts_said = match &drafts[..] {
            [(script, _)] if is_by_hand(script) => "what was placed by hand, not saved".to_owned(),
            [_] => "text of the script, not saved".to_owned(),
            all => {
                let texts = counted(all.iter().map(|(script, _)| script.as_path()));
                format!("texts of {texts}, not saved")
            }
        };
        Held {
            row,
            file,
            name,
            trials,
            texts: drafts.len(),
            texts_said: texts_said.into(),
            is_pictured,
            are_texts_ticked: false,
            is_picture_ticked: false,
        }
    }

    /// The question of several tabs, or of all that is tried. It is drawn all the time, to come and go.
    pub fn leaving_together(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = |answer: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let library = cx.weak_entity();
            move |window: &mut Window, cx: &mut App| {
                // It is what is drawn: it is there.
                let _ = library.update(cx, |library, cx| answer(library, window, cx));
            }
        };
        let together = &self.closing.together;
        let title = together.asked.as_ref().map(Asked::title);
        let question = Question::new("leave-all", title.unwrap_or_default())
            .open(together.is_asked)
            .on_cancel(on(|library, _, cx| {
                library.closing.together.is_asked = false;
                cx.notify();
            }));
        let Some(asked) = &together.asked else {
            return question;
        };
        let question = match asked.sentence() {
            Some(sentence) => question.sentence(sentence),
            None => question,
        };
        let question = question.body(self.lines_of_all(asked, cx));
        let keep = on(|library, window, cx| library.answer_for_all(false, window, cx));
        let throw = on(|library, window, cx| library.answer_for_all(true, window, cx));
        match (&asked.what, asked.tried().next().is_some()) {
            (What::Throw(_), _) => question.danger("Throw away", throw),
            (What::Close(..), true) => question
                .other("throw", "Throw the trials away", throw)
                .action("Keep the trials", keep),
            (What::Close(..), false) => question.action("Close", keep),
        }
    }

    /// The models on which something is tried, then what is no trial.
    fn lines_of_all(&self, asked: &Asked, cx: &Context<Self>) -> Div {
        let colors = palette(cx);
        let tried = asked.tried().count();
        let named = asked.tried().take(NAMED).enumerate().map(|(at, held)| {
            let id = format!("leave-all-tried-{at}");
            let said = (held.name.clone(), held.counted().into());
            line(id, at == 0, said, cx)
        });
        let named: Vec<AnyElement> = named.collect();
        let rest = tried.saturating_sub(NAMED);
        let rest = (rest > 0).then(|| {
            div()
                .id("leave-all-more")
                .px(px(11.0))
                .py(px(7.0))
                .border_t_1()
                .border_color(colors.line)
                .ui_text()
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(colors.mute)
                .child(format!("and {} more", grouped(rest as u64)))
                .test_support()
        });
        let named = (tried > 0).then(|| framed(colors.line).children(named).children(rest));

        let others = asked.models.iter().enumerate().flat_map(|(at, held)| {
            let texts = (held.texts > 0).then(|| {
                let said = held.texts_said.clone();
                (at, held, Other::Texts, said, held.are_texts_ticked)
            });
            let picture = held.is_pictured.then(|| {
                let said = "reference that was placed".into();
                (at, held, Other::Picture, said, held.is_picture_ticked)
            });
            texts.into_iter().chain(picture)
        });
        let library = cx.weak_entity();
        let others = others.map(|(at, held, other, said, is_ticked)| {
            let key = match other {
                Other::Texts => "text",
                Other::Picture => "reference",
            };
            let library = library.clone();
            let id = SharedString::from(format!("leave-all-{key}-{at}"));
            let row = ChoiceRow::new(id, held.name.clone())
                .square()
                .description(said)
                .chosen(is_ticked)
                .on_click(move |_, cx| {
                    // It is what is drawn: it is there.
                    let _ = library.update(cx, |library, cx| {
                        library.tick(at, other, !is_ticked, cx);
                    });
                });
            row.into_any_element()
        });
        let others: Vec<AnyElement> = others.collect();
        let others = (!others.is_empty()).then(|| {
            let scroll = &self.closing.together.scroll;
            let area = ScrollArea::new("leave-all-others", scroll, px(TALLEST));
            let area = area.fading(colors.card).children(others);
            let title = div()
                .ui_text()
                .text_size(px(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .child("Not a trial: stays as it is, unless you tick it");
            let area = FollowFocus::new("leave-all-others", scroll, area);
            div()
                .flex()
                .flex_col()
                .gap(px(7.0))
                .child(title)
                .child(framed(colors.line).child(area))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .children(named)
            .children(others)
    }

    fn tick(&mut self, at: usize, other: Other, is_ticked: bool, cx: &mut Context<Self>) {
        let asked = self.closing.together.asked.as_mut();
        let Some(held) = asked.and_then(|asked| asked.models.get_mut(at)) else {
            return;
        };
        match other {
            Other::Texts => held.are_texts_ticked = is_ticked,
            Other::Picture => held.is_picture_ticked = is_ticked,
        }
        cx.notify();
    }

    fn answer_for_all(&mut self, throws: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !mem::take(&mut self.closing.together.is_asked) {
            return;
        }
        let Some(asked) = &self.closing.together.asked else {
            return;
        };
        let (what, models) = (asked.what.clone(), asked.models.clone());
        self.all_goes(what, models, throws, window, cx);
    }

    /// It was answered, or there was nothing to ask: what is thrown away is, then the tabs go. What was
    /// ticked goes with both answers.
    fn all_goes(
        &mut self,
        what: What,
        models: Vec<Held>,
        throws: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_left = !throws && models.iter().any(|held| !held.trials.is_empty());
        let mut done = Vec::new();
        for held in models {
            let model = held.row.place.path.clone();
            let mut answer = Answer::default();
            if held.are_texts_ticked {
                answer.typed = self.view.read(cx).drafts_of(&model);
                self.throw_texts(&model, window, cx);
            }
            if held.is_picture_ticked {
                answer.unlaid = self.take_picture_off(&held.file, cx);
            }
            if throws {
                self.throw_trials(&model, held.trials, &mut answer, cx);
            }
            done.push((held.row, held.file, answer));
        }
        let (closed, gone) = match what {
            What::Close(ids, stays) => {
                let gone = self.close_these(&ids, stays, window, cx);
                (Some(ids.len()), Some(gone))
            }
            What::Throw(_) => (None, None),
        };
        let thrown = thrown_of(&done);
        if closed.is_none() && thrown.is_empty() {
            return;
        }
        self.keep_trials(cx);
        self.varying
            .steps
            .push(Done::Together(Box::new(ClosedTogether {
                gone,
                models: done,
                window: window.window_handle(),
                after: self.varying.tries,
            })));
        self.say_last(cx);
        let said = match closed {
            Some(tabs) => {
                let said = Toast::notice(format!("{} closed", of_each(&[(tabs, "tab")])));
                match (thrown.is_empty(), is_left) {
                    (false, _) => said.detail(format!("{thrown} thrown away")),
                    (true, true) => said.detail("What is tried stays with its model, not kept."),
                    (true, false) => said,
                }
            }
            None => Toast::notice(format!("{thrown} thrown away"))
                .detail("The models are as their files say."),
        };
        let library = cx.weak_entity();
        let said = said.action("Undo", move |_, cx: &mut App| {
            // The window may be closed.
            let _ = library.update(cx, Self::undo);
        });
        toast(said.keyed(DONE), cx);
        cx.notify();
    }

    fn close_these(
        &mut self,
        ids: &[Id],
        stays: Option<Id>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> GoneTogether {
        let shown = self.tabs.shown();
        let view = self.view.read(cx);
        if ids.contains(&shown) && view.tab() == shown {
            // Where it is looked at from now.
            self.tabs.keep(shown, &view.pose);
        }
        let gone = self.tabs.close_together(ids);
        for id in ids {
            self.guest_tab_closed(*id, cx);
        }
        if self.tabs.shown() != shown {
            if let Some(stays) = stays {
                self.tabs.show(stays);
            }
            self.turn_to_shown(window, cx);
        }
        gone
    }

    /// `Undo`: the tabs are there again at their places, and all that was thrown away.
    pub fn reopen_together(&mut self, last: Box<ClosedTogether>, cx: &mut Context<Self>) {
        let (library, window) = (cx.weak_entity(), last.window);
        // The window is held while its library is.
        cx.defer(move |cx| {
            // It may be closed.
            let _ = window.update(cx, |_, window, cx| {
                let _ = library.update(cx, |library, cx| {
                    library.reopen_together_in(last, window, cx);
                });
            });
        });
    }

    fn reopen_together_in(
        &mut self,
        last: Box<ClosedTogether>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.hands_are_done(cx);
        let mut models = last.models.iter();
        // All of it comes back, or nothing does.
        let why = models.find_map(|(row, file, answer)| self.stays_closed(row, file, answer, cx));
        if let Some(why) = why {
            toast(Toast::notice("Nothing was undone").detail(why), cx);
            self.varying.steps.push(Done::Together(last));
            return self.say_last(cx);
        }
        toast::withdraw(DONE, cx);
        let ClosedTogether { gone, models, .. } = *last;
        let shown = self.tabs.shown();
        // First: what is not kept would give its model another tab.
        if let Some(gone) = gone {
            self.tabs.bring_back_together(gone);
        }
        let before = self.tabs.ids();
        let mut files = Vec::new();
        for (row, file, answer) in models {
            self.give_thrown_back(&row.place.path, &file, answer, window, cx);
            files.push(file);
        }
        self.keep_trials(cx);
        // A model that had no tab has none again, although something is tried on it.
        for id in self.tabs.ids() {
            if !before.contains(&id) {
                self.tabs.close(id);
            }
        }
        for file in &files {
            self.draw_again(file, cx);
        }
        self.say_last(cx);
        if self.tabs.shown() != shown {
            self.turn_to_shown(window, cx);
        }
        cx.notify();
    }
}

/// How much was thrown away: `8 trials, 1 text`. A model with several trials counts for one, as in the
/// question. Empty when nothing was.
fn thrown_of(done: &[(Row, SharedString, Answer)]) -> String {
    let answers = || done.iter().map(|(_, _, answer)| answer);
    let is_tried = |answer: &&Answer| !(answer.thrown.is_empty() && answer.waited.is_empty());
    let trials = answers().filter(is_tried).count();
    let texts: usize = answers().map(|answer| answer.typed.len()).sum();
    let pictures = answers().filter(|answer| answer.unlaid.is_some()).count();
    of_each(&[(trials, "trial"), (texts, "text"), (pictures, "reference")])
}
