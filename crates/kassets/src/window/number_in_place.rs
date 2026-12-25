//! A number shown at a point of the page, which becomes its field where it is. The kit has no such
//! thing: it is made here of its pieces, and knows nothing of what the number is.
//!
//! The owner puts it where it has to be, on every image, and says what is typed: nothing is read here.
//! A press leaves the keyboard where it was, and the field is put by its owner under the keys.

use std::rc::Rc;

use gpui_design_system::color::mix;
use gpui_design_system::motion::HOVER;
use gpui_design_system::theme::radius;
use gpui_design_system::{
    Button, Icon, Tooltip, Type, enter, fade, hoverable, palette, text_input,
};
use gpui_kit::base::input::{Input, InputState};
use gpui_kit::{
    AnyElement, App, Entity, FocusHandle, InteractiveElement, IntoElement, KeyBinding,
    KeyDownEvent, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled,
    TestSupportExt, Window, actions, div, px,
};

actions!(number_in_place, [NextNumber, PreviousNumber]);

/// Where the keys go from a field to the next one.
const CONTEXT: &str = "NumberInPlace";

/// The width of a figure of the field, and the room of its caret.
const FIGURE: f32 = 7.3;
const CARET: f32 = 4.0;
/// The figures that the field has room for: the least, and the most.
const FIGURES: [usize; 2] = [4, 14];
/// What is said under the field is not wider.
const SAID: f32 = 230.0;

/// Something done to the number, by its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// It becomes a field.
    Type,
    /// The field goes, and nothing is kept.
    GiveUp,
    /// The keys go to the field of the next one, or of the one before.
    Next,
    Previous,
    /// What was set is taken away.
    Clear,
}

pub type OnAsked = Rc<dyn Fn(Asked, &mut Window, &mut App)>;

pub struct NumberInPlace<'a> {
    pub id: &'static str,
    /// What it is the number of.
    pub name: SharedString,
    pub text: SharedString,
    /// Beside it, less than it is.
    pub aside: Option<SharedString>,
    pub tooltip: SharedString,
    pub focus: &'a FocusHandle,
    /// It is not one that can be typed: the tooltip says why.
    pub is_closed: bool,
    /// It follows another one that is being typed.
    pub is_following: bool,
    pub on_asked: OnAsked,
}

/// The field that takes its place.
pub struct NumberField<'a> {
    pub id: &'static str,
    pub name: SharedString,
    pub input: &'a Entity<InputState>,
    /// The one of a number that is typed without any. None when it is in the text.
    pub unit: Option<&'static str>,
    /// Beside the field.
    pub said: Option<SharedString>,
    /// Why it cannot be this number.
    pub refused: Option<&'static str>,
    /// What takes away the number that was set, in words. None when none was.
    pub clears: Option<SharedString>,
    pub on_asked: OnAsked,
}

/// Tab goes from a field to the next one: said for this window.
pub fn keys() -> [KeyBinding; 2] {
    [
        KeyBinding::new("tab", NextNumber, Some(CONTEXT)),
        KeyBinding::new("shift-tab", PreviousNumber, Some(CONTEXT)),
    ]
}

impl NumberInPlace<'_> {
    pub fn element(self, cx: &mut App) -> AnyElement {
        let colors = palette(cx);
        let ink = match self.is_following {
            true => colors.mute,
            false => colors.text,
        };
        let said = match &self.aside {
            Some(aside) => format!("{}: {}, {aside}", self.name, self.text),
            None => format!("{}: {}", self.name, self.text),
        };
        let (text, aside, tooltip) = (self.text, self.aside, self.tooltip);
        let label = div()
            .id(self.id)
            .aria_label(said)
            .tooltip(move |_, cx| Tooltip::view(tooltip.clone(), cx))
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(7.0))
            .py(px(1.0))
            .rounded(radius::PILL)
            .border_1()
            .mono(11.5)
            .whitespace_nowrap()
            .text_color(ink)
            .child(text)
            .children(aside.map(|aside| div().text_color(colors.mute).child(aside)));
        if self.is_closed {
            let label = label
                .role(Role::Label)
                .bg(colors.card)
                .border_color(colors.line2);
            return div()
                .occlude()
                .child(label.test_support())
                .into_any_element();
        }
        let asked = self.on_asked;
        let label = label
            .role(Role::Button)
            .track_focus(&self.focus.clone().tab_stop(true))
            .cursor_text()
            .focus_visible(|label| label.border_color(colors.text).bg(colors.field))
            .on_click(move |_, window, cx| asked(Asked::Type, window, cx));
        let label = hoverable(label, move |label, hover| {
            label
                .bg(mix(colors.card, colors.field, hover))
                .border_color(mix(colors.line2, colors.text, hover))
        });
        div()
            // What is done on it is not done on what is under it.
            .occlude()
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .child(label)
            .into_any_element()
    }
}

impl NumberField<'_> {
    pub fn element(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let colors = palette(cx);
        let is_refused = self.refused.is_some();
        let wrong = fade(format!("{}-wrong", self.id), is_refused, HOVER, window, cx);
        let [least, most] = FIGURES;
        let figures = self.input.read(cx).value().chars().count();
        let width = figures.clamp(least, most) as f32 * FIGURE + CARET;
        let text = div()
            .id(SharedString::from(format!("{}-text", self.id)))
            .w(px(width));
        let text = text_input(text, self.input, self.name.clone(), window, cx)
            .child(Input::new(self.input))
            .test_support();
        let field = div()
            .flex_none()
            .h(px(24.0))
            .px(px(7.0))
            .flex()
            .items_center()
            .gap(px(5.0))
            .rounded(px(6.0))
            .border_1()
            .bg(colors.field)
            .border_color(mix(colors.focus_line, colors.fail, wrong))
            .mono(12.0)
            .text_color(colors.text)
            .child(text)
            .children(
                self.unit
                    .map(|unit| div().text_color(colors.mute).child(unit)),
            );
        let said = self.said.map(|said| {
            div()
                .id(SharedString::from(format!("{}-said", self.id)))
                .role(Role::Label)
                .aria_label(said.clone())
                .px(px(4.0))
                .mono(11.5)
                .whitespace_nowrap()
                .text_color(colors.mute)
                .child(said)
                .test_support()
        });
        let clear = self.clears.map(|clears| {
            let asked = self.on_asked.clone();
            let id = SharedString::from(format!("{}-clear", self.id));
            Button::icon(id, Icon::Lucide("rotate-ccw"), clears)
                .on_click(move |_, window, cx| asked(Asked::Clear, window, cx))
        });
        let refused = self.refused.map(|why| {
            div()
                .id(SharedString::from(format!("{}-refused", self.id)))
                .role(Role::Alert)
                .aria_label(why)
                .max_w(px(SAID))
                .px(px(4.0))
                .pb(px(3.0))
                .ui_text()
                .text_size(px(12.0))
                .line_height(px(16.0))
                .text_color(colors.fail)
                .child(why)
                .test_support()
        });
        let [next, previous, given_up] = [(); 3].map(|()| self.on_asked.clone());
        let card = div()
            .id(SharedString::from(format!("{}-field", self.id)))
            .key_context(CONTEXT)
            .on_action(move |_: &NextNumber, window, cx| next(Asked::Next, window, cx))
            .on_action(move |_: &PreviousNumber, window, cx| {
                previous(Asked::Previous, window, cx);
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    given_up(Asked::GiveUp, window, cx);
                }
            })
            // What is done on it is not done on what is under it.
            .occlude()
            .cursor_default()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .p(px(3.0))
            .rounded(px(9.0))
            .border_1()
            .border_color(colors.line2)
            .bg(colors.card)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(field)
                    .children(said)
                    .children(clear.map(|clear| {
                        div()
                            .flex_none()
                            // The keyboard stays in the field.
                            .capture_any_mouse_down(|_, window, _| window.prevent_default())
                            .child(clear)
                    })),
            )
            .children(refused);
        enter(format!("{}-there", self.id), 0, card).into_any_element()
    }
}
