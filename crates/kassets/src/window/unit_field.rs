//! Numbers that are typed, one or two on a line, with their unit and a cross that empties them. The kit
//! has no such field: it is made here of its pieces, and knows nothing of what is typed.

use gpui_design_system::color::mix;
use gpui_design_system::motion::HOVER;
use gpui_design_system::{Icon, Tooltip, Type, fade, icon, palette, pressable, text_input};
use gpui_kit::base::input::{Input, InputState};
use gpui_kit::{
    App, Div, Entity, Focusable, InteractiveElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};

const HEIGHT: f32 = 27.0;
/// What the cross takes at the end, there or not: nothing moves when it comes.
const CROSS: f32 = 18.0;

pub struct UnitField<'a> {
    /// Each text is `<id>-<rank>`, and the cross `<id>-clear`.
    pub id: SharedString,
    /// One or two, each with its name.
    pub inputs: Vec<(&'a Entity<InputState>, SharedString)>,
    pub unit: &'static str,
    /// What the cross does.
    pub clears: &'static str,
    /// It has a value of its own, which can be taken away.
    pub is_set: bool,
    /// What is typed makes no sense.
    pub is_wrong: bool,
    /// Nothing can be typed.
    pub is_closed: bool,
}

impl UnitField<'_> {
    pub fn element(
        self,
        on_clear: impl Fn(&mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let colors = palette(cx);
        let id = self.id;
        let wrong = fade(format!("{id}-wrong"), self.is_wrong, HOVER, window, cx);
        let closed = fade(format!("{id}-closed"), self.is_closed, HOVER, window, cx);
        let mut texts = Vec::new();
        for (at, (input, name)) in self.inputs.into_iter().enumerate() {
            let id = SharedString::from(format!("{id}-{at}"));
            let has_keys = input.focus_handle(cx).is_focused(window);
            let lit = fade(format!("{id}-lit"), has_keys, HOVER, window, cx);
            let line = mix(colors.field_line, colors.focus_line, lit);
            let text = div().id(id).flex_1().min_w_0();
            let text = text_input(text, input, name, window, cx)
                .child(Input::new(input))
                .test_support();
            let around = div()
                .flex_1()
                .min_w_0()
                .h(px(HEIGHT))
                .px(px(6.0))
                .flex()
                .items_center()
                .rounded(px(7.0))
                .border_1()
                .bg(colors.field)
                .border_color(mix(line, colors.fail, wrong))
                .text_color(colors.text)
                .mono(11.5)
                .child(text);
            texts.push(around);
        }
        let unit = (!self.unit.is_empty()).then(|| {
            div()
                .flex_none()
                .text_size(px(11.0))
                .text_color(colors.mute)
                .child(self.unit)
        });
        let can_clear = self.is_set && !self.is_closed;
        let there = fade(format!("{id}-clear-there"), can_clear, HOVER, window, cx);
        let clears = self.clears;
        let cross = (there > 0.0).then(|| {
            let cross = div()
                .id(SharedString::from(format!("{id}-clear")))
                .role(Role::Button)
                .aria_label(clears)
                .tooltip(move |_, cx| Tooltip::view(clears.into(), cx))
                .size(px(CROSS))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(5.0))
                .cursor_pointer()
                .on_click(move |_, window, cx| on_clear(window, cx));
            pressable(cross, move |cross, hover, pressed| {
                let lit = hover.max(pressed);
                let glyph = icon(Icon::Close).size(px(11.0));
                cross
                    .bg(colors.hover.opacity(lit))
                    .child(glyph.text_color(mix(colors.mute, colors.text, lit)))
            })
        });
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .opacity(1.0 - 0.5 * closed)
            .children(texts)
            .children(unit)
            .child(
                div()
                    .flex_none()
                    .size(px(CROSS))
                    .opacity(there)
                    .children(cross),
            )
    }
}
