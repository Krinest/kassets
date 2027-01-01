//! What was tried can be taken back: the steps of the history, all of it at once, and the model as
//! it was opened for as long as something holds it.

use gpui_design_system::motion::HOVER;
use gpui_design_system::{Button, Icon, Toast, fade, palette, toast};
use gpui_kit::{
    AnyElement, App, Context, Div, FocusHandle, IntoElement, KeyDownEvent, KeyUpEvent,
    ParentElement, Pixels, Styled, Window, div, px,
};
use kassets_render::PieceKey;

use super::{ModelView, TakeBack, sections};
use crate::window::tabs::LIBRARY;
use crate::window::trials::{History, Way};
use crate::window::variants::{as_was, as_was_within};

/// The height of the foot of the panel.
pub const FOOT: f32 = 47.0;
/// The key that is held to see the model as it was opened.
const KEY: &str = "b";

/// What holds the model as it was opened.
pub struct Comparing {
    /// The button, by the pointer or by a key on it.
    by_button: bool,
    /// The key, and what had the keyboard when it was pressed: once it has moved, the release may
    /// not be heard.
    by_key: Option<Option<FocusHandle>>,
    /// Of the button.
    focus: FocusHandle,
}

impl Comparing {
    pub fn new(cx: &mut Context<ModelView>) -> Self {
        Self {
            by_button: false,
            by_key: None,
            focus: cx.focus_handle().tab_stop(true),
        }
    }

    pub fn is_on(&self) -> bool {
        self.by_button || self.by_key.is_some()
    }

    /// Another model is shown, or none.
    pub fn release(&mut self) {
        self.by_button = false;
        self.by_key = None;
    }
}

impl ModelView {
    /// Takes the last step back, or does it again, when the history is what is at hand: the panel
    /// is there, or the model is in its tab. Whether it was.
    pub fn travel(&mut self, way: Way, cx: &mut Context<Self>) -> bool {
        if self.travel_in_zone(way == Way::Undo, cx) {
            return true;
        }
        let led = self.new_piece_name();
        if self.give_piece_back(cx) {
            // As for what else is undone: it says which one it took back.
            if let Some(name) = led {
                let said = Toast::notice(format!("{name} is taken back"));
                toast(said.keyed("new-piece-taken-back"), cx);
            }
            return true;
        }
        let is_at_hand = self.has_panel() || self.tab != LIBRARY;
        let history = self.trials.history();
        // What was kept is taken back by the window, which has the files.
        if way == Way::Undo && !history.can_undo && self.is_just_kept() {
            return false;
        }
        if self.shown.is_none() || !is_at_hand || !(history.can_undo || history.can_redo) {
            return false;
        }
        self.trials.finish();
        let has_text = self.trials.text_after(way).is_some();
        if let Some(changed) = self.trials.travel(way) {
            if let Some((text, over)) = self.trials.given_text().filter(|_| has_text) {
                self.write_places(&text, cx);
                if let (Some(over), Some(file)) = (over, self.places_file()) {
                    self.stands_over(&file, &over);
                }
                // Before the library looks at what the script is to run with.
                self.runs_as_saved();
            }
            self.show_changed(&changed, cx);
            cx.notify();
        }
        true
    }

    /// Chooses what a step changed, when the choice does not show all of it already.
    fn show_changed(&mut self, changed: &[PieceKey], cx: &mut Context<Self>) {
        if !self.has_panel() || changed.is_empty() {
            return;
        }
        let chosen = self.parts.pieces();
        if changed.iter().all(|piece| chosen.contains(piece)) {
            return;
        }
        self.parts.choose_pieces(changed);
        self.chose(cx);
    }

    /// The last thing that was done is to keep what is seen.
    fn is_just_kept(&self) -> bool {
        let worn = self.trials.worn();
        worn.is_some() && self.trials.just_kept == worn
    }

    fn all_as_kept(&mut self, cx: &mut Context<Self>) {
        self.trials.all_as_kept();
        cx.notify();
    }

    /// Whether it was the key that shows the model as it was opened.
    pub(super) fn before_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let pressed = &event.keystroke;
        if pressed.key != KEY || pressed.modifiers.modified() {
            return false;
        }
        // It repeats as long as it is held: only the press counts.
        if !event.is_held && self.trials.history().is_changed {
            self.comparing.by_key = Some(window.focused(cx));
            cx.notify();
        }
        true
    }

    pub fn key_up(&mut self, event: &KeyUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.reference_key_up(&event.keystroke.key, window, cx);
        if event.keystroke.key == KEY {
            self.let_go_of_b(cx);
        }
    }

    pub(super) fn let_go_of_b(&mut self, cx: &mut Context<Self>) {
        if self.comparing.by_key.take().is_some() {
            cx.notify();
        }
    }

    /// Ends what cannot be ended by its release any more.
    pub(super) fn compare(&mut self, window: &Window, cx: &App) {
        let now = window.focused(cx);
        if self.comparing.by_key.as_ref().is_some_and(|it| *it != now) {
            self.comparing.by_key = None;
        }
    }

    /// `Before`, in the bar, once the model is not as it was opened.
    pub(super) fn before_button(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let is_there = self.shown.is_some() && self.trials.history().is_changed;
        let shown = fade("before-there", is_there, HOVER, window, cx);
        if shown <= 0.0 {
            return None;
        }
        let file = self.shown.as_ref().map(|shown| shown.file.clone());
        let was = as_was(&file.unwrap_or_default());
        let what = format!("{was}, while held (B)");
        // The kit draws a button on while it is held itself: the key has to say so.
        let button = match (
            self.folded().has_only_icons(),
            self.comparing.by_key.is_some(),
        ) {
            (true, _) => Button::icon("before", Icon::Lucide("rotate-ccw-clock"), what),
            (false, false) => Button::secondary("before", "Before").tooltip(what),
            (false, true) => Button::choice("before", "Before", true).tooltip(what),
        };
        let button = button
            .track_focus(&self.comparing.focus)
            .disabled(!is_there)
            .on_hold(cx.listener(|view, is_held, _, cx| {
                view.comparing.by_button = *is_held;
                cx.notify();
            }));
        Some(
            div()
                .flex_none()
                .opacity(shown)
                .child(button)
                .into_any_element(),
        )
    }

    /// What is under the top of the foot of the panel, from the bottom of the window: nothing covers
    /// it. Nothing without the panel.
    pub fn foot(&self, window: &Window) -> Pixels {
        match self.has_panel() {
            true => {
                window.viewport_size().height - self.hand.picture.bottom()
                    + px(FOOT + self.told_at_foot())
            }
            false => px(0.0),
        }
    }

    fn told_at_foot(&self) -> f32 {
        match self.is_script_side() {
            true => self.scripting.told_height(),
            false => 0.0,
        }
    }

    /// At the bottom of the panel: the history, all of it at once, and what keeps it.
    pub(super) fn panel_foot(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colors = palette(cx);
        let mut history = self.trials.history();
        let is_just_kept = self.is_just_kept() && !self.is_choosing_a_zone();
        if let Some([can_undo, can_redo]) = self.choosing.history() {
            // Those of the zone alone: the rest waits for it.
            history = History {
                can_undo,
                can_redo,
                is_unkept: false,
                ..history
            };
        }
        // Stops of the Tab key, as what the keys do not do is reached by them too.
        let can_undo = history.can_undo || is_just_kept;
        let stop = sections::stop_of("part-undo", window, cx).tab_stop(can_undo);
        let undo = Button::icon("part-undo", Icon::Lucide("undo-2"), "Undo (Ctrl Z)")
            .disabled(!can_undo)
            .track_focus(&stop)
            .on_click(cx.listener(|view, _, _, cx| {
                if !view.travel(Way::Undo, cx) {
                    cx.emit(TakeBack);
                }
            }));
        let stop = sections::stop_of("part-redo", window, cx).tab_stop(history.can_redo);
        let redo = Button::icon("part-redo", Icon::Lucide("redo-2"), "Redo (Ctrl Shift Z)")
            .disabled(!history.can_redo)
            .track_focus(&stop)
            .on_click(cx.listener(|view, _, _, cx| {
                view.travel(Way::Redo, cx);
            }));
        let worn = self.trials.worn();
        let is_on_one = worn.as_ref().is_some_and(|worn| worn.variant.is_some());
        let file = worn.map(|worn| worn.file).unwrap_or_default();
        let what = match is_on_one {
            true => "All as kept".to_owned(),
            false => format!("All {}", as_was_within(&file)),
        };
        let stop = sections::stop_of("part-all", window, cx).tab_stop(history.is_unkept);
        let all = Button::icon("part-all", Icon::Lucide("rotate-ccw"), what)
            .disabled(!history.is_unkept)
            .track_focus(&stop)
            .on_click(cx.listener(|view, _, _, cx| view.all_as_kept(cx)));
        let row = div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .child(undo)
            .child(redo)
            .child(all);
        let row = match self.places_foot(window, cx) {
            Some(places) => row.child(places),
            None => row
                .children(self.unkept_said(window, cx))
                .child(self.keep_buttons(window, cx)),
        };
        div()
            .relative()
            .flex_none()
            .mt_auto()
            .flex()
            .items_center()
            .h(px(FOOT))
            .px(px(9.0))
            .bg(colors.rail)
            .border_t_1()
            .border_color(colors.line)
            // The field of the name has none of its own.
            .text_color(colors.text)
            .child(self.asked_name(row, cx))
            .children(self.unkept_list(window, cx))
    }
}
