//! The search over the list: its field, the keys that go to it and those that leave it, and what is
//! offered when nothing is found.

use std::path::Path;

use gpui_design_system::{
    Button, SearchField, Type, enter, follow_theme, keys_held, palette, quoted_title,
};
use gpui_kit::base::input::{InputEvent, InputState, SelectAll};
use gpui_kit::{
    AnyElement, AppContext, Context, Div, Entity, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, KeyDownEvent, Modifiers, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, TestSupportExt, Window, actions, div, px,
};
use kassets_core::solids::grouped;

use super::column::Entry;
use super::scaling::Of;
use super::{Library, Page, text};
use crate::output::shown;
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
    /// Another folder is opened: at the next image, the field holds what is looked for in it.
    coming: Option<String>,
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
            coming: None,
            // The words, and the button that empties the field.
            offers: (0..=ALONE)
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            _typed: typed,
        }
    }

    pub fn leave(&mut self) {
        self.put(String::new());
    }

    /// The list already follows these words.
    pub fn put(&mut self, words: String) {
        self.coming = Some(words);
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
    /// Whether the keyboard is on the field.
    pub(super) fn is_finding(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.finding.has_keys(window, cx)
    }

    /// The next image gives the keyboard to the field, which is in the tab of the library.
    pub fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.go(LIBRARY, window, cx);
        self.leave_engine(cx);
        self.finding.is_asked = true;
        cx.notify();
    }

    /// Does what had to wait for a window. The field is there with the list.
    pub(super) fn settle(&mut self, is_there: bool, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.finding.input.clone();
        if let Some(words) = self.finding.coming.take()
            && *input.read(cx).value() != *words
        {
            input.update(cx, |input, cx| input.set_value(words, window, cx));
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
        // The list does not go back to where it was.
        self.back.first = None;
        if self.rows.chosen() != before.as_ref() {
            // Several were chosen, and the one that was shown is not found.
            self.show_chosen(cx);
        }
        // The best are there, and stay in sight while others are found.
        self.list.back_to_the_top();
        self.is_used = false;
        self.back.is_first_chosen = false;
        if self.rows.chosen().is_none() {
            self.show(0, How::Alone, cx);
        } else if self.rows.query().is_none() {
            self.list.bring_chosen();
        }
        self.say_count(cx);
        cx.notify();
    }

    /// Looks for something else than what is typed.
    pub(super) fn look_for(&mut self, words: &str, window: &mut Window, cx: &mut Context<Self>) {
        let words = words.to_owned();
        let input = &self.finding.input;
        input.update(cx, |input, cx| input.set_value(words, window, cx));
        self.search(cx);
    }

    /// Opens the chosen one in its tab, or else the first that is found.
    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_checking() {
            return self.open_check(window, cx);
        }
        let first = (self.rows.len() > 0).then_some(0);
        if let Some(index) = self.rows.chosen_index().or(first) {
            // Several stay chosen: the one the keys are on is opened.
            if self.rows.count_chosen() < 2 {
                self.choose(index, How::Alone, cx);
            }
            self.open_chosen(window, cx);
        }
    }

    /// Whether what is typed is for a field.
    pub(super) fn is_writing(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.finding.has_keys(window, cx)
            || self.view.read(cx).is_typed(window, cx)
            || self.column.is_naming()
            || self.varying.naming.is_some()
            || keys_held(cx)
    }

    /// Every model of the list, by the keys or from the menu of one.
    pub(super) fn choose_all(&mut self, cx: &mut Context<Self>) {
        if self.rows.choose_all() {
            self.show_chosen(cx);
        }
        cx.notify();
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
        if self.column.is_naming() || self.varying.naming.is_some() {
            return;
        }
        if self.is_finding(window, cx) {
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
        if self.is_for_engine() {
            // The other keys are for the models and for the picture, which are not seen there.
            if self.column_key(event, window, cx) {
                cx.stop_propagation();
            }
            return;
        }
        let is_alone = is_plain && !held.shift && !is_typed && !keys_held(cx);
        if is_alone && pressed.key == "g" && self.turn(window, cx) {
            return cx.stop_propagation();
        }
        if is_alone && pressed.key == "c" && !self.changeable().is_empty() {
            cx.stop_propagation();
            return self.filing.opener.open(window, cx);
        }
        if is_alone && pressed.key == "f" && self.turn_star(cx) {
            return cx.stop_propagation();
        }
        let is_in_list = self.list.focus.is_focused(window);
        let is_of_sizes = is_alone
            && self.view.update(cx, |view, cx| {
                view.sizes_key(pressed, is_in_list, window, cx)
            });
        if is_of_sizes {
            return cx.stop_propagation();
        }
        if held == Modifiers::shift() && pressed.key == "s" && !is_typed && !keys_held(cx) {
            cx.stop_propagation();
            // From the column, it is for the category.
            let of = match self.column_entry() {
                Entry::Category(id) if self.column.focus.is_focused(window) => Of::Category(id),
                _ => Of::Chosen,
            };
            return self.open_sizes(of, window, cx);
        }
        if self.column_key(event, window, cx) {
            return cx.stop_propagation();
        }
        if is_alone && pressed.key == "enter" && is_in_list && self.rows.chosen_index().is_some() {
            cx.stop_propagation();
            return self.open_chosen(window, cx);
        }
        if is_in_list && self.chosen_variant_key(event, window, cx) {
            return cx.stop_propagation();
        }
        let is_in_models = is_in_list && !self.is_checking();
        let is_menu = pressed.key == "menu" && !held.modified();
        if is_in_models && (is_menu || pressed.key == "f10" && held == Modifiers::shift()) {
            cx.stop_propagation();
            if let Some(row) = self.list.chosen_at {
                self.open_model_menu(row.bottom_left(), window, cx);
            }
            return;
        }
        // In a grid the list has taken it already, unless the keys are on what is out of sight.
        if is_in_models && is_alone && pressed.key == "space" && self.turn_fold(cx) {
            return cx.stop_propagation();
        }
        if is_in_models && pressed.key == "a" && held == Modifiers::control() {
            cx.stop_propagation();
            return self.choose_all(cx);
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
    pub(super) fn find_line(&self) -> Div {
        let field = SearchField::new("search", &self.finding.input, "Search the models");
        let field = field.placeholder("Search").moves(&self.list.keys);
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .pr(px(4.0))
            .child(div().flex_1().min_w_0().child(field))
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
        if !open.is_whole || self.rows.len() > 0 || self.rows.query().is_none() {
            return None;
        }
        let root = open.folder.as_ref()?.root();
        let folder = text(root.file_name().map_or(root, Path::new));
        let (models, files) = (self.rows.counts().models, self.rows.counts().files);
        let place = match self.chosen_name() {
            Some(name) => shown(name).into(),
            // It is in the folder all the same.
            None if files > 0 => "the models".into(),
            None => folder,
        };
        let words = quoted_title(self.rows.text());
        let title = format!("“{words}” is not in {}", quoted_title(&place));
        let title = SharedString::from(title);
        let words = self.rows.alone().iter().zip(&self.finding.offers);
        let words = words.enumerate().map(|(rank, ((word, count), focus))| {
            let id = SharedString::from(format!("alone-{rank}"));
            let word = word.clone();
            Button::secondary(id, format!("{}  {}", cut(&word), grouped(*count as u64)))
                .track_focus(focus)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.look_for(&word, window, cx);
                    this.finding.take_keys(window, cx);
                }))
        });
        // It is found, but not here: no word is offered then.
        let everywhere = (models > 0).then(|| {
            Button::secondary(
                "everywhere",
                format!("Everywhere  {}", grouped(models as u64)),
            )
            .track_focus(&self.finding.offers[0])
            .on_click(cx.listener(|this, _, window, cx| {
                this.choose_category(None, cx);
                this.finding.take_keys(window, cx);
            }))
        });
        let in_files = (files > 0).then(|| {
            Button::secondary("in-files", format!("Files  {}", grouped(files as u64)))
                .track_focus(&self.finding.offers[1])
                .on_click(cx.listener(|this, _, window, cx| {
                    this.look_in(Entry::Files, cx);
                    this.finding.take_keys(window, cx);
                }))
        });
        let elsewhere = everywhere.into_iter().chain(in_files);
        let words: Vec<Button> = elsewhere.chain(words).collect();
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
