//! The panel at the right of the view: the parts of the model, then what is chosen of them. On its
//! other side is the script that the model comes from. It comes over the picture, where only a model
//! that it would cut moves: a second click lands where the first one did.
//!
//! It is there from the start, and closing it is a choice that the window keeps. A part that is chosen
//! brings it all the same, for as long as one is.

use std::mem;
use std::sync::Arc;

use gpui_design_system::motion::{HOVER, Motion, PANEL};
use gpui_design_system::{
    Button, CutText, Icon, KeyList, ListKeys, SearchField, Segmented, Tooltip, TreeNode, TreeRow,
    Type, enter, fade, follow_theme, palette, quoted_title,
};
use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, AppContext, Context, Div, Entity, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, Keystroke, Modifiers, MouseButton, MouseDownEvent,
    ParentElement, Pixels, Point, Role, ScrollHandle, SharedString, StatefulInteractiveElement,
    Styled, Subscription, TestSupportExt, Window, div, point, px,
};
use kassets_core::solids::grouped;

use super::changing::eye;
use super::history::FOOT;
use super::knowing::sign;
use super::made_of::sign_of_source;
use super::script::{NOT_SAVED, NeedsRoom};
use super::sections::{Drawn, Section};
use super::{ModelView, moment};
use crate::window::card::Ready;
use crate::window::choice::How;
use crate::window::parts::{Part, Row, Said, Twins, WHOLE};
use crate::window::variants::NOT_KEPT;

/// With the parts. The script takes more.
pub const WIDTH: f32 = 300.0;
pub const HEAD: f32 = 46.0;
/// The height of a row, which is the one of the kit.
pub const ROW: f32 = 28.0;
/// The least height of the line that names what is chosen.
const NAME: f32 = 26.0;
/// The most that a row leaves to the name of the model, and to that of the source of an occurrence.
const MODEL_NAME: f32 = 150.0;
const SOURCE_NAME: f32 = 110.0;
/// What is left of the dot of a row that only holds a changed part.
const HELD_DOT: f32 = 0.45;
/// The share of the panel that the list keeps, and the least it keeps of it: three rows.
const LIST_SHARE: f32 = 0.36;
const LIST_LEAST: f32 = 3.0 * ROW + 12.0;

pub struct Panel {
    /// The hand did not close it. It is what the window keeps.
    is_wanted: bool,
    /// It would leave enough to the model, and comes by itself.
    pub has_room: bool,
    /// The hand opened it where it does not come by itself.
    is_forced: bool,
    /// The one of the list.
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// The height the list had.
    tall: Pixels,
    /// How much of the share of the list a search gives back: one while something is found.
    searched: Motion,
    /// The keys of the search that move in the list.
    keys: ListKeys,
    input: Entity<InputState>,
    _typed: Subscription,
    /// Stays while the block that says it folds away.
    said: Said,
    /// The objects of a model are being compared.
    is_comparing: bool,
    /// The side that the last image had: that of the script.
    was_script: bool,
    /// A setting is under a hand, or plays: what is said stays that of the whole model, whatever is
    /// chosen meanwhile.
    is_held: bool,
}

impl Panel {
    pub fn new(window: &mut Window, cx: &mut Context<ModelView>) -> Self {
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            follow_theme(&mut input, cx);
            input
        });
        let typed = cx.subscribe(
            &input,
            |view: &mut ModelView, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let words = input.read(cx).value();
                    view.parts.search(&words);
                    // The best are there.
                    view.panel.scroll.set_offset(point(px(0.0), px(0.0)));
                    cx.notify();
                }
            },
        );
        Self {
            is_wanted: true,
            // Until the window says how much there is.
            has_room: false,
            is_forced: false,
            focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            tall: px(0.0),
            searched: Motion::settled(0.0),
            keys: ListKeys::new(),
            input,
            _typed: typed,
            said: Said::default(),
            is_comparing: false,
            was_script: false,
            is_held: false,
        }
    }

    /// What is chosen, or was while the block that says it folds away.
    pub fn said(&self) -> Said {
        self.said.clone()
    }

    /// By the hand: it is there from now on.
    pub fn open(&mut self) {
        self.is_wanted = true;
        self.is_forced |= !self.has_room;
    }

    fn close(&mut self) {
        self.is_wanted = false;
        self.is_forced = false;
    }

    /// Whether the keyboard is on its search.
    pub fn is_typed(&self, window: &Window, cx: &App) -> bool {
        self.input.focus_handle(cx).contains_focused(window, cx)
    }

    fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx) || self.is_typed(window, cx)
    }

    /// Whether the keys move in its list.
    pub fn is_moved_in(&self, window: &Window) -> bool {
        self.focus.is_focused(window) && window.last_input_was_keyboard()
    }

    /// Gives the keyboard to its list.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    /// The left of the list, under one of its rows.
    pub fn under(&self, row: usize) -> Point<Pixels> {
        let bounds = self.scroll.bounds();
        let top = self.scroll.offset().y + px(ROW) * (row + 1) as f32;
        point(bounds.left(), bounds.top() + top)
    }

    /// The list got lower, for the window did or something unfolded under it: the row that is
    /// chosen stays in sight, if it was.
    fn keep_in_sight(&mut self, row: Option<usize>) {
        let tall = self.scroll.bounds().size.height;
        let before = mem::replace(&mut self.tall, tall);
        let Some(row) = row.filter(|_| tall > px(0.0) && tall < before) else {
            return;
        };
        let from = self.scroll.offset();
        let top = from.y + px(ROW) * row as f32;
        let bottom = top + px(ROW);
        // A pixel for what is rounded.
        if top >= px(-1.0) && bottom <= before + px(1.0) && bottom > tall {
            self.scroll
                .set_offset(point(from.x, from.y - (bottom - tall)));
        }
    }
}

impl ModelView {
    /// How much of the right of the picture the panel covers, once it is there.
    pub(super) fn taken(&self, window: &Window) -> f32 {
        match (self.has_panel(), self.is_script_side()) {
            (false, _) => 0.0,
            (true, false) => WIDTH,
            (true, true) => Self::script_width(window),
        }
    }

    /// Whether the panel is there. Without a model there is only its script to show.
    pub fn has_panel(&self) -> bool {
        // Its page of the limits is about the project: it needs no model.
        if self.limiting.is_open() {
            return true;
        }
        let is_script = self.is_script_side();
        let has_room = is_script || self.panel.has_room || self.panel.is_forced;
        // For itself, and gone with it.
        let is_called = self.parts.on().is_some() || self.keeping.is_asked();
        let is_there = self.panel.is_wanted && has_room || is_called;
        is_there && (self.shown.is_some() || is_script)
    }

    /// Whether there is something to show in it, or to close.
    pub fn can_turn_panel(&self) -> bool {
        self.shown.is_some() || self.has_panel()
    }

    /// Whether it was left open, there or not.
    pub fn is_panel_wanted(&self) -> bool {
        self.panel.is_wanted
    }

    /// As it was left.
    pub fn want_panel(&mut self, is_wanted: bool) {
        self.panel.is_wanted = is_wanted;
    }

    /// Whether the keyboard is on the side of the parts.
    fn has_parts_keys(&self, window: &Window, cx: &App) -> bool {
        self.texturing.has_keys(window, cx)
            || self.deciding.has_keys(window, cx)
            || self.by_hand.has_keys(window, cx)
            || self.panel.has_keys(window, cx)
            || self.changing.has_keys(window, cx)
    }

    /// Escape in the mode `Place`, from what is on the panel: the keyboard goes to the list, and from there to the
    /// picture, where the arrows move what was chosen. Whether it was on the panel.
    pub(super) fn leaves_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.has_parts_keys(window, cx) {
            return false;
        }
        match self.panel.focus.is_focused(window) {
            true => window.focus(&self.focus, cx),
            false => self.panel.focus(window, cx),
        }
        true
    }

    /// Whether it shows its other side since the last image.
    pub(super) fn has_turned(&mut self) -> bool {
        let is_script = self.is_script_side();
        mem::replace(&mut self.panel.was_script, is_script) != is_script
    }

    /// From the parts to the script, or back.
    pub fn turn_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.scripting.has_script() {
            self.close_limits(cx);
            let is_there = self.has_panel() && self.is_script_side();
            self.turn_side(!is_there, true, window, cx);
        }
    }

    /// Shows the script, or the parts. Nothing of the other side is lost, nor moves in the picture.
    /// The keyboard follows when it `takes_keys`, or when it was on the side that goes.
    pub(super) fn turn_side(
        &mut self,
        to_script: bool,
        takes_keys: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        self.scripting.is_on = to_script;
        if !to_script {
            let takes_keys = takes_keys || self.scripting.has_keys(window, cx);
            self.scripting.wants_keys = false;
            self.scripting.goes_nowhere();
            if self.shown.is_some() {
                if self.panel.is_wanted {
                    self.panel.open();
                }
                if takes_keys {
                    self.panel.focus(window, cx);
                }
            }
            return;
        }
        let was_there = self.has_parts_keys(window, cx);
        self.forget_put_list();
        self.shut_textures(cx);
        self.choosing.leave();
        self.changing.pointed = None;
        self.panel.is_wanted = true;
        if was_there {
            window.focus(&self.focus, cx);
        }
        self.scripting.wants_keys = takes_keys || was_there;
        if !self.is_script_side() {
            cx.emit(NeedsRoom);
        }
    }

    /// The choice changed: a model that the hand put under the panel comes out of it.
    pub(super) fn chose(&mut self, cx: &mut Context<Self>) {
        if self.parts.on().is_some() {
            self.pose.look_again(moment(cx));
        }
        self.show_choice(cx);
    }

    fn show_choice(&mut self, cx: &mut Context<Self>) {
        self.fixings.let_go();
        if self.parts.on().is_some() {
            self.outlined.0 = self.parts.pieces();
            self.changing.is_judged = false;
        }
        self.stack_of_another();
        self.textures_of_another(cx);
        cx.notify();
    }

    /// The same, from the picture or the list: the text follows when it is there.
    pub(super) fn chose_by_hand(&mut self, cx: &mut Context<Self>) {
        if self.parts.on().is_some() {
            self.pose.look_again(moment(cx));
        }
        self.chose_in_sight(cx);
    }

    /// The same, for what is seen where it is: the picture stays there.
    pub(super) fn chose_in_sight(&mut self, cx: &mut Context<Self>) {
        self.knowing.let_go();
        self.show_choice(cx);
        if self.has_panel() && self.is_script_side() {
            self.goes_to_part();
        }
    }

    pub(super) fn choose_part(&mut self, part: usize, how: How, cx: &mut Context<Self>) {
        self.parts.choose(part, how);
        self.chose_by_hand(cx);
    }

    /// A click on the mark of a point: its row comes in sight, as for a click on the model.
    pub(super) fn choose_mark(&mut self, row: usize, how: How, cx: &mut Context<Self>) {
        self.parts.choose(row, how);
        self.parts.reveal();
        self.chose_by_hand(cx);
    }

    /// A row is clicked: it takes what a part that is gone had, when that is to be given.
    fn click_part(&mut self, part: usize, how: How, cx: &mut Context<Self>) {
        match self.giving.is_taking() {
            true => self.give_to_row(part, cx),
            false => self.choose_part(part, how, cx),
        }
    }

    /// By the hand: it stays so, from a model to the next and at the next start.
    pub fn turn_panel(&mut self, is_open: bool, cx: &mut Context<Self>) {
        if is_open {
            self.panel.open();
        } else {
            self.panel.close();
            self.forget_put_list();
            // What would bring it back.
            self.parts.clear();
            self.choosing.leave();
            self.keeping.give_up();
            self.close_limits(cx);
        }
        cx.notify();
    }

    /// Whether the key was one of the panel, there or not.
    pub(super) fn panel_key(
        &mut self,
        pressed: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.is_choosing_a_zone() {
            return self.zone_key(pressed, window, cx);
        }
        if !self.is_typed(window, cx) && self.look_key(pressed, window, cx) {
            return true;
        }
        let shift = Modifiers::shift();
        if pressed.modifiers.modified() && pressed.modifiers != shift {
            return false;
        }
        let is_shift = pressed.modifiers.shift;
        let is_escape = pressed.key == "escape" && !is_shift;
        if self.panel.is_typed(window, cx) || self.by_hand.is_typed(window, cx) {
            // The field keeps the first one, as long as it holds something, or as a number is typed.
            if is_escape {
                window.focus(&self.panel.focus, cx);
            }
            return is_escape;
        }
        if self.texturing.is_open() && is_escape {
            self.close_textures(window, cx);
            return true;
        }
        // From the search too, which has no use for it.
        if self.texturing.is_open()
            && pressed.key == "f2"
            && !is_shift
            && let Some(file) = self.hot_look()
        {
            self.name_look(Some(file), cx);
            return true;
        }
        if self.is_typed(window, cx) {
            return false;
        }
        if is_shift {
            let is_all = pressed.key == "h" && self.trials.hidden_count() > 0;
            if is_all {
                self.show_all(cx);
            }
            return is_all;
        }
        // What these do is on the side of the parts.
        let is_of_parts = matches!(pressed.key.as_str(), "n" | "t" | "f2");
        // The look of the whole model is there when nothing is chosen.
        if is_of_parts && self.is_script_side() {
            self.turn_side(false, false, window, cx);
        }
        match pressed.key.as_str() {
            "enter" if self.giving.is_taking() => match self.parts.on() {
                Some(part) => self.give_to_row(part, cx),
                None => return false,
            },
            "enter" if self.texturing.is_in_list(window) => self.take_hot(window, cx),
            "delete" if self.texturing.is_in_list(window) => match self.hot_look() {
                Some(file) => self.delete_look(file, cx),
                None => return false,
            },
            "escape" if self.leave_layer(window, cx) => {}
            "escape" if self.changing.has_keys(window, cx) => self.panel.focus(window, cx),
            "escape" if self.deciding.has_keys(window, cx) => self.panel.focus(window, cx),
            "escape" if self.by_hand.has_keys(window, cx) => self.panel.focus(window, cx),
            "escape" if self.lonely.is_on() => self.leave_alone(cx),
            "escape" if self.parts.on().is_some() => {
                self.parts.clear();
                self.knowing.let_go();
                cx.notify();
            }
            "escape" if self.knowing.has_keys(window, cx) => {
                self.knowing.let_go();
                window.focus(&self.focus, cx);
                cx.notify();
            }
            // It closes nothing: pressed once too many, it would for good.
            "escape" if self.has_parts_keys(window, cx) => window.focus(&self.focus, cx),
            "p" => {
                let is_open = !self.has_panel();
                self.turn_panel(is_open, cx);
                // The text would keep the key that closes it again.
                if is_open && !self.is_script_side() {
                    self.panel.focus(window, cx);
                }
            }
            "u" if self.parts.holder().is_some() => self.widen(cx),
            "n" if self.can_look_here() => {
                self.unfold_look();
                self.add_layer(window, cx);
            }
            "f2" if self.name_chosen(window, cx) || self.name_zone(window, cx) => {}
            "delete" if self.panel.is_moved_in(window) && self.remove_zone(cx) => {}
            "z" if self.choose_zone(window, cx) => {}
            "t" if self.can_look_here() => {
                self.unfold_look();
                self.open_textures(window, cx);
            }
            "h" if self.can_hide() => self.turn_chosen(cx),
            "m" if self.parts.reach().is_some() => {
                self.parts.choose_reached();
                self.chose_by_hand(cx);
            }
            "m" if self
                .parts
                .said()
                .is_some_and(|said| said.everywhere.is_some()) =>
            {
                self.choose_material(cx);
            }
            "a" if self.has_same() => self.choose_same(cx),
            "o" if self.turn_alone(cx) => {}
            _ => return false,
        }
        true
    }

    fn widen(&mut self, cx: &mut Context<Self>) {
        self.parts.widen();
        self.chose_by_hand(cx);
    }

    /// Whether others are known to be the same as what is chosen.
    fn has_same(&self) -> bool {
        let same = self.parts.said().and_then(|said| said.same);
        same.is_some_and(|same| same.are_known)
    }

    fn choose_same(&mut self, cx: &mut Context<Self>) {
        self.parts.choose_same();
        self.chose_by_hand(cx);
    }

    /// Compares the objects of the model that is shown, once for each model and when one of them is
    /// first chosen: a model that is only looked at costs nothing.
    fn look_for_same(&mut self, cx: &mut Context<Self>) {
        let Some(model) = self.shown.as_ref().filter(|_| self.parts.wants_same()) else {
            return;
        };
        // As it was read: an object is the same as another one whatever zones it has.
        let ready: Ready = match &model.read {
            Some(read) => Arc::new(read.clone()),
            None => model.ready.clone(),
        };
        if let Some(same) = (*ready).as_ref().known_same() {
            return self.parts.knows_same(same);
        }
        // One at a time, and none for the models that come and go under a hand.
        if self.panel.is_comparing || self.is_setting_moved() {
            return;
        }
        self.panel.is_comparing = true;
        let compared = cx.background_spawn(async move {
            (*ready).as_ref().same();
        });
        cx.spawn(async move |view, cx| {
            compared.await;
            let _ = view.update(cx, |view, cx| {
                view.panel.is_comparing = false;
                cx.notify();
            });
        })
        .detach();
    }

    /// Whether the keys of the look have something to change: what is chosen, or the whole model
    /// while the panel shows it.
    fn can_look_here(&self) -> bool {
        let is_seen = self.parts.on().is_some() || self.has_panel();
        is_seen && !self.parts.looked().pieces.is_empty()
    }

    /// What a key of the look does is seen.
    fn unfold_look(&mut self) {
        let is_whole = self.panel.said().of.is_some();
        self.sections.unfold(Section::Look, is_whole);
    }

    pub(super) fn choose_material(&mut self, cx: &mut Context<Self>) {
        self.parts.choose_material();
        self.chose_by_hand(cx);
    }

    /// None when it is away, and how much of the picture it covers in this image.
    pub(super) fn panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Option<AnyElement>, f32) {
        self.settle_script(window, cx);
        let is_there = self.has_panel();
        // The keyboard does not go away with it.
        let has_keys = self.has_parts_keys(window, cx) || self.knowing.has_keys(window, cx);
        if !is_there && has_keys {
            window.focus(&self.focus, cx);
        }
        // The page may be about a layer that is not there any more.
        let is_lost = self.hold_stack(cx);
        if self.texturing.is_open() && (is_lost || !is_there) {
            if is_there && self.texturing.has_keys(window, cx) {
                self.panel.focus(window, cx);
            }
            self.shut_textures(cx);
        }
        if !is_there {
            self.choosing.leave();
        }
        let share = fade("parts-there", is_there, PANEL, window, cx);
        // Over all of it, which is not drawn once the page is whole. Without a model nothing is under it.
        let (covered, limits) = self.limits_page(window, cx);
        let has_side = self.shown.is_some() || self.is_script_side();
        let is_seen = covered <= 0.0 || covered < 1.0 && has_side;
        self.begin_pictures();
        if !is_there && share <= 0.0 {
            self.end_pictures(window);
            return (None, 0.0);
        }
        // A part that is chosen in the view without being found, or another model, empties it.
        let input = self.panel.input.clone();
        if *input.read(cx).value() != *self.parts.words() {
            let words = self.parts.words().to_owned();
            input.update(cx, |input, cx| input.set_value(words, window, cx));
        }
        let is_script = self.is_script_side();
        // A panel that comes has its width from the start.
        let script = fade("script-side", is_script, PANEL, window, cx);
        let wide = Self::script_width(window);
        let width = WIDTH + (wide - WIDTH) * script;
        let colors = palette(cx);
        let parts = (is_seen && script < 1.0).then(|| {
            let parts = self.parts_side(window, cx);
            let place = div().absolute().top_0().bottom_0().right_0().w(px(WIDTH));
            place.opacity(1.0 - script).child(parts)
        });
        if parts.is_none() {
            self.end_pictures(window);
        }
        let text = (is_seen && script > 0.0).then(|| {
            let place = div().absolute().top_0().bottom_0().left_0().w(px(wide));
            // The other one is under it, and goes away.
            let place = place.when(is_script, InteractiveElement::occlude);
            place.opacity(script).child(self.script_side(window, cx))
        });
        // Over both sides: it is still there on the way from a part to its line.
        let to_know = is_seen.then(|| self.things_to_know(window, cx));
        let head = is_seen.then(|| self.panel_head(script, cx));
        let panel = div()
            .id("parts-panel")
            .absolute()
            .top_0()
            .bottom_0()
            .right(px((share - 1.0) * width))
            .w(px(width))
            // What is done on it is not done on the picture.
            .occlude()
            .flex()
            .flex_col()
            .bg(colors.side)
            .border_l_1()
            .border_color(colors.line)
            .children(head)
            .children(to_know)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .children(parts)
                    .children(text),
            )
            .children(limits)
            .test_support();
        (Some(panel.into_any_element()), share * width)
    }

    /// The parts, what is chosen of them, and what can be done of it all.
    fn parts_side(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.look_for_same(cx);
        // What is under a hand never moves: a click in the picture while a setting plays chooses a
        // part, which is said once the hand is off.
        let is_whole = self.panel.said.of.is_some();
        self.panel.is_held = is_whole && self.is_setting_held(window, cx);
        if !self.panel.is_held {
            self.panel.said = self.parts.said().unwrap_or_else(|| self.parts.whole());
        }
        self.hold_values();
        self.panel.keep_in_sight(self.parts.rows().on);
        // It takes the place of all that is between the head and the foot, which goes on behind it
        // until it is whole.
        let (covered, page) = self.texture_page(window, cx);
        let (chosen, zone_page) = self.zone_page(window, cx);
        let parts = (covered.max(chosen) < 1.0).then(|| {
            let list = self.list_height(window, cx);
            let chosen = self.chosen_part(window, cx);
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .h(px(list))
                        .child(div().size_full().p(px(6.0)).child(self.parts_list(cx)))
                        .children(self.no_part_found(cx)),
                )
                .child(chosen)
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .children(parts)
                    .children(page)
                    .children(zone_page),
            )
            .child(self.panel_foot(window, cx))
            .child(self.pictures_end(cx))
            .child(div().absolute().children(self.looking.menu.clone()))
    }

    /// Whether a setting is moved, played or typed.
    fn is_setting_held(&self, window: &Window, cx: &App) -> bool {
        self.is_setting_moved() || self.deciding.is_typed(window, cx)
    }

    /// For the whole model, the list keeps a share of the panel, or all of its rows when they are
    /// fewer. For a part, it has what the look leaves, down to three rows: the look is at the foot
    /// and scrolls under it. A search that is typed gives it the share of the whole model, with what it
    /// finds, and the look its room again once it is empty. The colour that is unfolded takes its room
    /// from the look, which scrolls.
    fn list_height(&mut self, window: &mut Window, cx: &App) -> f32 {
        let height = f32::from(self.hand.picture.size.height) - self.knowing.height();
        let room = height - HEAD - FOOT;
        let rows = self.parts.rows().all.len() as f32 * ROW + 12.0;
        let share = rows.min((room * LIST_SHARE).max(LIST_LEAST));
        if self.panel.said.of.is_some() {
            return share;
        }
        let left = room - self.changing.head() - self.sections.height();
        let under = left.max(LIST_LEAST.min(rows));
        // It comes and goes with the words, as the panel's other heights do.
        let at = moment(cx);
        let wanted = f32::from(self.parts.found().is_some());
        if self.panel.searched.target() != wanted {
            (self.panel.searched).animate(wanted, PANEL, at.now, at.is_calm);
        }
        if self.panel.searched.is_running(at.now) {
            window.request_animation_frame();
        }
        let searched = self.panel.searched.value(at.now);
        under + (under.max(share) - under) * searched
    }

    /// `script` is how much of the script is there, in the place of the parts.
    fn panel_head(&self, script: f32, cx: &mut Context<Self>) -> Div {
        let colors = palette(cx);
        let count = match (self.parts.found(), self.parts.tree().objects()) {
            (Some(found), _) => format!("{} found", grouped(found as u64)),
            (None, 1) => "1 part".to_owned(),
            (None, many) => format!("{} parts", grouped(many as u64)),
        };
        let has_script = self.scripting.has_script();
        let search = (self.parts.is_many() && script < 1.0).then(|| {
            let field = SearchField::new("parts-search", &self.panel.input, "Search the parts");
            let field = field.placeholder("Search").moves(&self.panel.keys);
            // What says the side is never cut.
            let place = match has_script {
                true => div().flex_1().min_w_0().max_w(px(150.0)),
                false => div().flex_none().w(px(150.0)),
            };
            place.opacity(1.0 - script).child(field)
        });
        // The room of the count is for the two sides.
        let title = match has_script {
            true => div().flex_1().flex().child(self.sides(cx)),
            false => {
                let count = div()
                    .id("parts-count")
                    .role(Role::Label)
                    .aria_label(count.clone())
                    .whitespace_nowrap()
                    .ui_text()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text)
                    .child(count)
                    .test_support();
                div().flex_1().min_w_0().child(count)
            }
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.0))
            .h(px(HEAD))
            .pl(px(if has_script { 9.0 } else { 14.0 }))
            .pr(px(9.0))
            .border_b_1()
            .border_color(colors.line)
            .child(title)
            .children(search)
    }

    /// `Parts | Script`.
    fn sides(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        let at = usize::from(self.is_script_side());
        let options = [("parts", "Parts"), ("script", "Script")];
        let sides = Segmented::new("panel-side", "Side of the panel", options, at);
        let is_tried = self.trials.history().is_unkept;
        let sides = match is_tried {
            true => sides.unkept(0, NOT_KEPT),
            false => sides,
        };
        let sides = match self.has_unsaved(cx) {
            true => sides.unkept(1, NOT_SAVED),
            false => sides,
        };
        let sides = match self.shown {
            Some(_) => sides,
            None => sides.unavailable(0),
        };
        let sides = sides.on_choose(move |at, window, cx| {
            // It is what is drawn: it is there.
            let _ = view.update(cx, |view, cx| view.turn_side(at == 1, false, window, cx));
        });
        div()
            .id("panel-sides")
            .flex_none()
            .tooltip(|_, cx| Tooltip::view("Parts or script (Ctrl E)".into(), cx))
            .child(sides)
    }

    fn no_part_found(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.parts.found().filter(|found| *found == 0)?;
        let model = self.shown.as_ref()?.name.as_ref();
        let words = quoted_title(self.parts.words());
        let title = format!("“{words}” is not in {}", quoted_title(model));
        let title = SharedString::from(title);
        let said = div()
            .w_full()
            .ui_text()
            .text_size(px(13.0))
            .line_height(px(19.0))
            .text_color(palette(cx).mute)
            .child(title.clone());
        let nothing = div()
            .id("no-part-found")
            .role(Role::Status)
            .aria_label(title)
            .absolute()
            .inset_0()
            .overflow_hidden()
            .pt(px(40.0))
            .px(px(16.0))
            .text_center()
            .child(enter("no-part-said", 0, said));
        Some(nothing.test_support().into_any_element())
    }

    /// The tree of the parts, or those that are found, without what holds them.
    fn parts_list(&self, cx: &mut Context<Self>) -> KeyList {
        let tree = self.parts.tree().clone();
        // The rows that leave are drawn by what was given before: all of it is in these.
        let rows = self.parts.rows().clone();
        let (is_found, on) = (rows.is_found, rows.on);
        let hidden = self.trials.hidden();
        let is_away = self.rows_away();
        let unkept = self.trials.unkept();
        let (signs, holds) = self.knowing.signs();
        let faint = palette(cx).faint;

        let (view, there) = (cx.weak_entity(), rows.clone());
        let on_choose = move |at: usize, held: Modifiers, _: &mut Window, cx: &mut App| {
            // Of those held, only Shift chooses by the keys.
            if !held.control {
                // It is what is drawn: it is there.
                let _ = view.update(cx, |view, cx| {
                    view.choose_part(there.all[at].part, How::held(held), cx);
                });
            }
        };
        let (view, there) = (cx.weak_entity(), rows.clone());
        let row = move |at: usize, window: &mut Window, cx: &mut App| {
            let listed = there.all[at];
            let part = listed.part;
            // What holds a changed part says so once the part is not seen under it, and so does what holds
            // one that is wrong.
            let is_shut = there.is_shut(listed);
            let shown = tree.get(part);
            let name = shown.map(Part::read);
            let has_label = shown.is_some_and(|it| it.label.is_some());
            let is_hidden = hidden.contains(&part);
            let name = name.unwrap_or_default();
            let source = tree.source_of(part);
            // The first one is seen as the whole model, with its name beside.
            let (name, of, most) = match part {
                0 => (WHOLE.into(), Some(name), MODEL_NAME),
                // The sign says the source too: its name leaves the room to a label and its key.
                _ => {
                    let source = source.filter(|_| !has_label);
                    (name, source.map(|it| it.short.clone()), SOURCE_NAME)
                }
            };
            let mut row = TreeRow::new(("part", part), name)
                .cut_middle()
                .selected(there.chosen.contains(&part))
                .faint(is_hidden || is_away(part))
                .on_click({
                    let view = view.clone();
                    move |event, _, cx| {
                        let how = How::held(event.modifiers());
                        let _ = view.update(cx, |view, cx| view.click_part(part, how, cx));
                    }
                });
            if let Some(source) = source {
                row = row.leading(sign_of_source(part, source, cx));
            }
            let field = view.update(cx, |view, cx| view.zone_field(part, cx));
            if let Some(field) = field.ok().flatten() {
                row = row.rename(field);
            }
            let is_changed = unkept.rows.contains(&part);
            let is_holding = is_shut && unkept.holding.contains(&part);
            let dot = dot(part, is_changed, is_holding, window, cx);
            let of = of.map(|of| {
                div()
                    .max_w(px(most))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(12.0))
                    .text_color(faint)
                    .child(of)
            });
            let is_wrong = signs.get(&part).copied();
            let is_seeking = is_shut && holds.contains(&part);
            let sign = sign(part, is_wrong, is_seeking, window, cx);
            if of.is_some() || dot.is_some() || sign.is_some() {
                let trailing = div().flex().items_center().gap(px(6.0));
                row = row.trailing(trailing.children(of).children(sign).children(dot));
            }
            // The whole model is never hidden.
            if part > 0 {
                let view = view.clone();
                let eye = eye(("part-eye", part), is_hidden, "").on_click(move |_, _, cx| {
                    let _ = view.update(cx, |view, cx| view.turn_part(part, cx));
                });
                row = row.actions(eye, is_hidden);
            }
            let (view, asked) = (view.clone(), view.clone());
            div()
                .id(("part-around", part))
                .w_full()
                .on_mouse_down(
                    MouseButton::Right,
                    move |event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        let _ = asked.update(cx, |view, cx| {
                            view.open_part_menu(part, event.position, window, cx);
                        });
                    },
                )
                .on_hover(move |is_there, _, cx| {
                    let _ = view.update(cx, |view, cx| view.point_at(part, *is_there, cx));
                })
                .child(row)
        };
        let there = rows.clone();
        // Another list for what is found: the rows of the tree do not fold into it.
        let id = if is_found { "parts-found" } else { "parts" };
        let list = KeyList::new(id, "Parts", &self.panel.scroll, None)
            .track_focus(&self.panel.focus)
            .moved_by(&self.panel.keys)
            .chosen(on)
            .on_choose_with(on_choose)
            .uniform_rows(
                rows.all.len(),
                px(ROW),
                move |at| there.all[at].part.into(),
                row,
            );
        if is_found {
            return list;
        }
        let (view, there) = (cx.weak_entity(), rows.clone());
        list.tree(
            move |at| node(rows.all[at]),
            move |at, unfolds, _, cx| {
                let _ = view.update(cx, |view, cx| {
                    view.parts.fold(there.all[at].part, unfolds);
                    cx.notify();
                });
            },
        )
    }

    /// How many times it is there, which chooses them all. It is counted in the background: it fades
    /// in on the line of the name, without making it taller, for nothing to move under a hand. It
    /// goes at once, as the name does.
    fn same_count(
        &self,
        same: Option<Twins>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let shown = fade("part-same-there", same.is_some(), HOVER, window, cx);
        let Twins {
            count, mirrored, ..
        } = same?;
        let what = match mirrored {
            0 => format!("All {} that are the same (A)", grouped(count as u64)),
            some => format!(
                "All {} that are the same, {} mirrored (A)",
                grouped(count as u64),
                grouped(some as u64)
            ),
        };
        let button = Button::quiet("part-same", format!("×{}", grouped(count as u64)))
            .tooltip(what)
            .on_click(cx.listener(|view, _, _, cx| view.choose_same(cx)));
        let line = div().flex_none().flex().items_center().h(px(NAME));
        Some(line.opacity(shown).child(button))
    }

    /// What is chosen: its name and where it is, then what it is made of and what changes it.
    fn chosen_part(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colors = palette(cx);
        let said = self.panel.said.clone();
        let is_whole = said.of.is_some();
        let line = |text: Div| {
            text.text_size(px(12.0))
                .line_height(px(17.0))
                .text_color(colors.mute)
        };
        // All of the script makes the whole model.
        let lines = match said.of {
            Some(_) => None,
            None => self.lines_button(cx),
        };
        let holder = said.holder.map(|name| {
            let what = format!("What contains it: {name} (U)");
            Button::icon("part-holder", Icon::Lucide("corner-left-up"), what)
                .on_click(cx.listener(|view, _, _, cx| view.widen(cx)))
        });
        let name = div()
            .min_w_0()
            .text_size(px(13.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text);
        // The name of the model takes what `Whole model` leaves, which is never cut.
        let name = match said.of {
            Some(_) => name.flex_none().child(said.name),
            None => name.flex_1().child(CutText::new("part-name", said.name)),
        };
        let of = said.of.map(|of| {
            line(div())
                .flex_1()
                .min_w_0()
                .ml(px(4.0))
                .child(CutText::new("part-model", of))
        });
        let key = said.key;
        let place = said.place.map(|place| {
            let place = CutText::new("part-place", place);
            // The changes hold on to it: it is the last thing to be cut.
            let place = match key {
                Some(key) => place.keep(key.to_string()),
                None => place,
            };
            line(div()).child(place)
        });
        let same = self.same_count(said.same, window, cx);
        // An occurrence has it beside `Open`.
        let alone = (said.occurrence.is_none() && self.can_be_alone()).then(|| {
            let what = match self.parts.chosen().len() {
                1 => "Only it in the picture (O)",
                _ => "Only them in the picture (O)",
            };
            Button::icon("part-alone", Icon::Lucide("scan-eye"), what)
                .on_click(cx.listener(|view, _, _, cx| view.see_alone(cx)))
        });
        let around = self.around_line(window, cx);
        let occurrence = self.occurrence_lines(cx);
        let head = div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .pl(px(14.0))
            .pr(px(9.0))
            .pt(px(9.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .min_h(px(NAME))
                    .child(name)
                    .children(of)
                    .children(same)
                    .children(alone)
                    .children(holder)
                    .children(lines)
                    .children(self.zone_button(cx))
                    .children(self.hide_button(cx)),
            )
            .children(place)
            .child(around)
            .child(occurrence)
            .child(self.measure_part());
        let drawn = self.drawn_sections(is_whole, window, cx);
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(colors.line)
            .ui_text()
            .child(head.flex_none())
            .child({
                let p1 = std::time::Instant::now();
                let it = self.sections(drawn, (is_whole, self.panel.is_held), window, cx);
                eprintln!("PROF sections {:?}", p1.elapsed());
                it
            })
    }

    /// Those of the whole model, its settings first; for a part, the settings it was placed with, what it
    /// breaks into, what holds it, what it is when it only pulls, then its look.
    fn drawn_sections(
        &mut self,
        is_whole: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Drawn> {
        let mut drawn = Vec::new();
        if is_whole {
            let p1 = std::time::Instant::now();
            drawn.extend(self.settings_section(window, cx));
            eprintln!("PROF self.settings_section {:?}", p1.elapsed());
            let p1 = std::time::Instant::now();
            drawn.extend(self.motions_section(window, cx));
            eprintln!("PROF self.motions_section {:?}", p1.elapsed());
            let p1 = std::time::Instant::now();
            drawn.extend(self.by_hand_section(cx));
            eprintln!("PROF self.by_hand_section {:?}", p1.elapsed());
        } else {
            let p1 = std::time::Instant::now();
            drawn.extend(self.place_section(window, cx));
            eprintln!("PROF self.place_section {:?}", p1.elapsed());
            let p1 = std::time::Instant::now();
            drawn.extend(self.repeat_section(cx));
            eprintln!("PROF self.repeat_section {:?}", p1.elapsed());
            if let Some(placed) = self.panel.said.placed.clone() {
                let p1 = std::time::Instant::now();
                drawn.extend(self.placed_section(&placed, window, cx));
                eprintln!("PROF self.placed_section {:?}", p1.elapsed());
            }
        }
        let p1 = std::time::Instant::now();
        drawn.extend(self.pieces_section(is_whole, window, cx));
        eprintln!("PROF self.pieces_section {:?}", p1.elapsed());
        let p1 = std::time::Instant::now();
        drawn.extend(self.fixings_section(is_whole, window, cx));
        eprintln!("PROF self.fixings_section {:?}", p1.elapsed());
        if !is_whole {
            let p1 = std::time::Instant::now();
            drawn.extend(self.rope_section(window, cx));
            eprintln!("PROF self.rope_section {:?}", p1.elapsed());
        }
        let p1 = std::time::Instant::now();
        drawn.push(self.look_section(is_whole, window, cx));
        eprintln!("PROF self.look_section {:?}", p1.elapsed());
        if !is_whole {
            return drawn;
        }
        let has_sources = !self.parts.tree().sources().is_empty();
        // Without sources, the models that place it are under its numbers.
        let p1 = std::time::Instant::now();
        let numbers = self.numbers(window, cx);
        eprintln!("PROF numbers {:?}", p1.elapsed());
        if let Some(numbers) = numbers {
            let under = if has_sources {
                None
            } else {
                self.used_by(window, cx)
            };
            let body = div()
                .flex()
                .flex_col()
                .pt(px(4.0))
                .child(numbers)
                .children(under);
            drawn.push(Drawn {
                section: Section::Numbers,
                note: None,
                label: None,
                dot: 0.0,
                beside: None,
                focus: self.sections.title(Section::Numbers, cx),
                body: body.into_any_element(),
            });
        }
        let p1 = std::time::Instant::now();
        let made_of = self.made_of(window, cx);
        eprintln!("PROF made_of {:?}", p1.elapsed());
        if let Some(made_of) = made_of {
            let under = self.used_by(window, cx);
            let body = div()
                .flex()
                .flex_col()
                .pt(px(4.0))
                .child(made_of)
                .children(under);
            drawn.push(Drawn {
                section: Section::MadeOf,
                note: None,
                label: None,
                dot: 0.0,
                beside: None,
                focus: self.sections.title(Section::MadeOf, cx),
                body: body.into_any_element(),
            });
        }
        drawn
    }
}

fn node(row: Row) -> TreeNode {
    match row.unfolded {
        Some(is_unfolded) => TreeNode::branch(row.level, is_unfolded),
        None => TreeNode::leaf(row.level),
    }
}

/// The dot of a row that is not kept, as the tab has it, or fainter for one that only holds such a
/// part. Each comes and goes by itself.
fn dot(
    part: usize,
    is_changed: bool,
    is_holding: bool,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let changed = fade(("part-dot-changed", part), is_changed, HOVER, window, cx);
    let holding = fade(("part-dot-holding", part), is_holding, HOVER, window, cx);
    let shown = changed.max(holding * HELD_DOT);
    if shown <= 0.0 {
        return None;
    }
    let what = match is_holding {
        true => "Holds a changed part",
        false => "Changed, not kept",
    };
    let dot = div()
        .id(("part-dot", part))
        .role(Role::Image)
        .aria_label(what)
        .tooltip(move |_, cx| Tooltip::view(what.into(), cx))
        .flex_none()
        .size(px(6.0))
        .rounded_full()
        .bg(palette(cx).text)
        .opacity(shown)
        .test_support();
    Some(dot.into_any_element())
}
