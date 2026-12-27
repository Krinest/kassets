//! What is wrong in a script, at the foot of its text: one line, always at the same place, which goes
//! to the line it is about.

use gpui_design_system::{Button, Icon, Type, hoverable, palette, presence, text_region};
use gpui_kit::base::SelectableText;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};

use super::super::ModelView;
use super::{Scripting, name_of, names};
use crate::window::said::{self, Wrong};

/// The height of the message, with its border.
const MESSAGE: f32 = 37.0;

/// Why the line that is wrong is gone to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Goes {
    /// It was not shown yet. Only in the text that is shown, and not under the hand of who types.
    New,
    /// It was asked for: in its own script, and the keyboard goes there too.
    Asked,
}

/// What is said to be wrong. A text in the making is often wrong: nothing comes while a hand types,
/// and what is said stays until the text is right, so that nothing blinks from a key to the next.
#[derive(Default)]
pub struct Told {
    /// It is still read while it goes away.
    wrong: Option<Wrong>,
    pub is_there: bool,
    is_whole: bool,
}

impl Told {
    pub fn settle(&mut self, now: Option<&Wrong>, is_typing: bool) {
        let Some(now) = now else {
            self.is_there = false;
            return;
        };
        if !self.is_there {
            if is_typing {
                return;
            }
            self.is_there = true;
            self.is_whole = false;
        }
        if self.wrong.as_ref() != Some(now) {
            self.wrong = Some(now.clone());
        }
    }

    /// The height of its line, once it is there.
    pub fn height(&self) -> f32 {
        if self.is_there { MESSAGE } else { 0.0 }
    }
}

impl Scripting {
    /// The name of the script that is wrong. None when it is the one that is shown.
    fn wrong_name(&self, wrong: &Wrong) -> Option<SharedString> {
        let Some(tab) = self.tab_of(&wrong.file) else {
            return Some(name_of(&wrong.file).into());
        };
        if self.path() == Some(tab) {
            return None;
        }
        let mut all = self.tabs.iter().zip(names(&self.tabs));
        all.find(|(path, _)| *path == tab).map(|(_, name)| name)
    }
}

impl ModelView {
    /// Shows the line that is wrong, in the tab of its script, with the keyboard.
    pub fn go_to_wrong(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !(self.has_panel() && self.is_script_side()) {
            self.turn_side(true, true, window, cx);
        }
        self.scripting.goes = Some(Goes::Asked);
        self.scripting.wants_keys = true;
        cx.notify();
    }

    /// The message, between the text and the foot of the panel.
    pub(super) fn wrong_foot(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let told = &self.scripting.told;
        let said = told.wrong.as_ref().map(|wrong| self.message(wrong, cx));
        presence("script-wrong-there", told.is_there, div().children(said))
    }

    fn message(&self, wrong: &Wrong, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let is_whole = self.scripting.told.is_whole;
        let name = self.scripting.wrong_name(wrong);
        let place: Option<SharedString> = match (&name, wrong.line) {
            _ if is_whole => Some(wrong.place.clone()),
            (Some(name), Some(line)) => Some(format!("{name} {line}").into()),
            (None, Some(line)) => Some(line.to_string().into()),
            (name, None) => name.clone(),
        };
        let what = &wrong.what;
        let label: SharedString = match (&name, wrong.line) {
            (Some(name), Some(line)) => format!("Line {line} of {name}: {what}").into(),
            (None, Some(line)) => format!("Line {line}: {what}").into(),
            (Some(name), None) => format!("{name}: {what}").into(),
            (None, None) => what.clone(),
        };
        let line = div()
            .id("script-wrong")
            .role(Role::Button)
            .aria_label(label)
            .tab_index(0)
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .gap(px(10.0))
            .pl(px(14.0))
            .pr(px(6.0))
            .cursor_pointer()
            .focus_visible(|line| line.bg(colors.hover))
            .on_click(cx.listener(|view, _, window, cx| view.go_to_wrong(window, cx)))
            .children(place.map(|place| {
                let place = div().mono(11.5).text_color(colors.fail).child(place);
                match is_whole {
                    true => place.min_w_0().overflow_hidden().text_ellipsis(),
                    false => place.flex_none(),
                }
            }))
            .when(!is_whole, |line| line.child(cut(what.clone())));
        let line = hoverable(line, move |line, hover| {
            line.bg(colors.hover.opacity(hover))
        });
        let (glyph, tip) = match is_whole {
            true => (Icon::Chevron, "On one line"),
            false => (Icon::ChevronUp, "The whole message"),
        };
        let whole = Button::icon("script-wrong-whole", glyph, tip)
            .expanded(is_whole)
            .on_click(cx.listener(|view, _, _, cx| {
                let told = &mut view.scripting.told;
                told.is_whole = !told.is_whole;
                cx.notify();
            }));
        let head = div()
            .id("script-wrong-line")
            .flex()
            .items_center()
            .h(px(MESSAGE - 1.0))
            // A press leaves the keyboard where it is.
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .child(line)
            .child(div().flex_none().px(px(9.0)).child(whole));
        div()
            .id("script-wrong-said")
            .role(Role::Alert)
            .aria_label(what.clone())
            .border_t_1()
            .border_color(colors.line)
            .ui_text()
            .text_size(px(12.5))
            .text_color(colors.text)
            .child(head)
            .child(presence(
                "script-wrong-open",
                is_whole,
                words(wrong, self.is_behind, cx),
            ))
    }
}

/// On one line, as much as there is room for.
fn cut(what: SharedString) -> impl IntoElement {
    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(what)
}

/// All of it, to be read and copied. Under it, that Kassets was updated under the window.
fn words(wrong: &Wrong, is_behind: bool, cx: &App) -> impl IntoElement + use<> {
    let what = SelectableText::new("script-wrong-what", wrong.what.clone());
    let what = what.selection_color(palette(cx).sel);
    div()
        .id("script-wrong-words")
        .px(px(14.0))
        .pb(px(10.0))
        .max_h(px(160.0))
        .overflow_y_scroll()
        .child(
            text_region("script-wrong-text")
                .line_height(px(18.0))
                .child(what),
        )
        .children(is_behind.then(|| said::behind("script-wrong-behind", cx)))
        .test_support()
}
