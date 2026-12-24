//! The search over the list: its field, the keys that go to it and those that leave it, and what is
//! offered when nothing is found.

use std::ops::Range;
use std::path::Path;

use gpui_design_system::{
    Button, SearchField, Type, enter, follow_theme, keys_held, palette, quoted_title,
};
use gpui_kit::base::input::{
    InputEvent, InputState, MoveDown, MovePageDown, MovePageUp, MoveUp, SelectAll,
};
use gpui_kit::{
    AnyElement, AppContext, Context, Div, Entity, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, KeyDownEvent, Modifiers, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, TestSupportExt, Window, actions, div, px,
};

use super::{Library, Page, text};
use crate::window::choice::How;
use crate::window::rows::ALONE;
use crate::window::tabs::LIBRARY;

actions!(kassets, [Find]);

/// The letters of a word that a button shows: the column is narrow.
const LETTERS: usize = 20;

pub struct Finding {
    pub(super) input: Entity<InputState>,
    /// The field takes the keyboard, with what it holds selected, at the next image.
    is_asked: bool,
    /// Another folder is opened: what was looked for in the one before goes, at the next image.
    is_left: bool,
    /// The keyboard on each of what is offered when nothing is found.
    offers: Vec<FocusHandle>,
    _typed: Subscription,
}

impl Finding {
    pub fn new(window: &mut Window, cx: &mut Context<Library>) -> Self {
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            follow_theme(&mut input, cx);
            input
        });
        let typed = cx.subscribe_in(
            &input,
            window,
            |library: &mut Library, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => library.typed(window, cx),
                InputEvent::PressEnter { .. } => library.enter(window, cx),
                InputEvent::Focus | InputEvent::Blur => {}
            },
        );
        Self {
            input,
            is_asked: false,
            is_left: false,
            // The words, and the button that empties the field.
            offers: (0..=ALONE)
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            _typed: typed,
        }
    }

    pub fn leave(&mut self) {
        self.is_left = true;
    }

    fn has_keys(&self, window: &Window, cx: &Context<Library>) -> bool {
        let focus = self.input.focus_handle(cx);
        focus.contains_focused(window, cx)
    }

    fn take_keys(&self, window: &mut Window, cx: &mut Context<Library>) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }
}

impl Library {
    /// The next image gives the keyboard to the field, which is in the tab of the library.
    pub fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.go(LIBRARY, window, cx);
        self.finding.is_asked = true;
        cx.notify();
    }

    /// Does what had to wait for a window. The field is there with the list.
    pub(super) fn settle(&mut self, is_there: bool, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.finding.input.clone();
        if std::mem::take(&mut self.finding.is_left) && !input.read(cx).value().is_empty() {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        if std::mem::take(&mut self.finding.is_asked) && is_there {
            window.defer(cx, move |window, cx| {
                input.update(cx, |input, cx| input.focus(window, cx));
                window.dispatch_action(Box::new(SelectAll), cx);
            });
        }
    }

    fn typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search(cx);
        // The button that empties the field goes with the text, and may have had the keyboard.
        if self.rows.text().is_empty() && !self.list.focus.is_focused(window) {
            self.finding.take_keys(window, cx);
        }
    }

    /// The list follows the field. The picture does not: a word that is typed chooses nothing, and
    /// a model that is no longer in the list stays the chosen one, unless others chosen with it
    /// still are.
    fn search(&mut self, cx: &mut Context<Self>) {
        let typed = self.finding.input.read(cx).value();
        let before = self.rows.chosen().cloned();
        if !self.rows.search(&typed) {
            return;
        }
        if self.rows.chosen() != before.as_ref() {
            // Several were chosen, and the one that was shown is not found.
            self.show_chosen(cx);
        }
        // The best are there, and stay in sight while others are found.
        self.list.back_to_the_top();
        self.is_used = false;
        if self.rows.chosen().is_none() {
            self.show(0, How::Alone, cx);
        } else if self.rows.query().is_none()
            && let Some(index) = self.rows.chosen_index()
        {
            let now = cx.background_executor().now();
            self.list.bring(index, now, true);
        }
        self.say_count(cx);
        cx.notify();
    }

    /// Looks for something else than what is typed.
    fn look_for(&mut self, words: &str, window: &mut Window, cx: &mut Context<Self>) {
        let words = words.to_owned();
        let input = &self.finding.input;
        input.update(cx, |input, cx| input.set_value(words, window, cx));
        self.search(cx);
    }

    /// Opens the chosen one in its tab, or else the first that is found.
    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let first = (self.rows.len() > 0).then_some(0);
        if let Some(index) = self.rows.chosen_index().or(first) {
            // Several stay chosen: the one the keys are on is opened.
            if self.rows.count_chosen() < 2 {
                self.choose(index, How::Alone, cx);
            }
            self.open_chosen(window, cx);
        }
    }

    /// Moves in the list from the field.
    fn step(&mut self, key: &str, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let (chosen, count) = (self.rows.chosen_index(), self.rows.len());
        let to = self.list.asked(key, chosen, count);
        if let Some(to) = to {
            self.choose(to, How::Alone, cx);
        }
    }

    /// Whether what is typed is for a field.
    pub(super) fn is_writing(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.finding.has_keys(window, cx)
            || self.view.read(cx).is_typed(window, cx)
            || keys_held(cx)
    }

    /// A key that what has the keyboard did not take.
    pub(super) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pressed = &event.keystroke;
        let held = pressed.modifiers;
        let is_plain = !(held.control || held.alt || held.platform);
        if self.finding.has_keys(window, cx) {
            // What is typed is for the field, which keeps Escape while it holds something.
            if is_plain && pressed.key == "escape" {
                cx.stop_propagation();
                window.focus(&self.list.focus, cx);
            }
            return;
        }
        let is_typed = self.view.read(cx).is_typed(window, cx);
        if is_plain && pressed.key == "/" && !is_typed && !keys_held(cx) {
            cx.stop_propagation();
            return self.find(window, cx);
        }
        let is_in_list = self.list.focus.is_focused(window);
        if is_in_list && pressed.key == "a" && held == Modifiers::control() {
            cx.stop_propagation();
            if self.rows.choose_all() {
                self.show_chosen(cx);
            }
            return cx.notify();
        }
        if is_plain && pressed.key == "escape" && is_in_list && self.rows.count_chosen() > 1 {
            cx.stop_propagation();
            self.rows.choose_one();
            return cx.notify();
        }
        if is_plain && pressed.key == "escape" && is_in_list && !self.rows.text().is_empty() {
            cx.stop_propagation();
            return self.look_for("", window, cx);
        }
        self.view.update(cx, |view, cx| view.key(event, window, cx));
    }

    /// The field, and the count of what is in the list.
    pub(super) fn find_line(&self, cx: &mut Context<Self>) -> Div {
        let field = SearchField::new("search", &self.finding.input, "Search the models");
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.0))
            .pl(px(8.0))
            .pr(px(16.0))
            .pb(px(8.0))
            // Before the field, which would keep them for a text of several lines.
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.step("up", cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.step("down", cx)))
            .capture_action(cx.listener(|this, _: &MovePageUp, _, cx| this.step("pageup", cx)))
            .capture_action(cx.listener(|this, _: &MovePageDown, _, cx| this.step("pagedown", cx)))
            .child(div().flex_1().min_w_0().child(field.placeholder("Search")))
            .child(
                div()
                    .flex_none()
                    .mono(11.5)
                    .whitespace_nowrap()
                    .child(self.count.clone()),
            )
    }

    /// What does find something, once every model is read.
    pub(super) fn nothing_found(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Page::Open(open) = &self.page else {
            return None;
        };
        if !open.is_whole || self.rows.len() > 0 || self.rows.total() == 0 {
            return None;
        }
        let root = open.folder.as_ref()?.root();
        let folder = text(root.file_name().map_or(root, Path::new));
        let words = quoted_title(self.rows.text());
        let title = format!("“{words}” is not in {}", quoted_title(&folder));
        let title = SharedString::from(title);
        let words = self.rows.alone().iter().zip(&self.finding.offers);
        let words = words.enumerate().map(|(rank, ((word, count), focus))| {
            let id = SharedString::from(format!("alone-{rank}"));
            let word = word.clone();
            Button::secondary(id, format!("{}  {count}", cut(&word)))
                .track_focus(focus)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.look_for(&word, window, cx);
                    this.finding.take_keys(window, cx);
                }))
        });
        let words: Vec<Button> = words.collect();
        let clear = Button::secondary("empty-search", "Clear")
            .tooltip("Clear the search (Escape)")
            .track_focus(&self.finding.offers[ALONE])
            .on_click(cx.listener(|this, _, window, cx| {
                this.look_for("", window, cx);
                this.finding.take_keys(window, cx);
            }));
        let actions = div()
            .flex()
            .flex_wrap()
            .justify_center()
            .gap(px(8.0))
            .children(words)
            .child(clear);
        let said = div()
            .w_full()
            .ui_text()
            .text_size(px(14.0))
            .line_height(px(20.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(palette(cx).text)
            .child(title.clone());
        let nothing = div()
            .id("nothing-found")
            .role(Role::Status)
            .aria_label(title)
            .absolute()
            .inset_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .pt(px(64.0))
            .px(px(16.0))
            .text_center()
            .child(enter("nothing-said", 0, said))
            .child(enter("nothing-offers", 1, actions));
        Some(nothing.test_support().into_any_element())
    }
}

fn cut(word: &str) -> String {
    match word.char_indices().nth(LETTERS) {
        Some((end, _)) => format!("{}…", &word[..end]),
        None => word.to_owned(),
    }
}

/// A name in pieces, each with whether it is marked.
pub(super) fn pieces(name: &str, marks: &[Range<usize>]) -> Vec<(String, bool)> {
    let mut pieces = Vec::new();
    let mut at = 0;
    for mark in marks {
        if at < mark.start {
            pieces.push((name[at..mark.start].to_owned(), false));
        }
        pieces.push((name[mark.clone()].to_owned(), true));
        at = mark.end;
    }
    if at < name.len() {
        pieces.push((name[at..].to_owned(), false));
    }
    pieces
}
