//! What changes the parts that are chosen: the controls under their names, and what is hidden.

use std::slice;

use gpui_design_system::motion::{HOVER, PANEL};
use gpui_design_system::{
    Button, ColourChange, ColourRow, FollowFocus, Icon, NumberChange, ScrollArea, Slider, fade,
    look, palette, space,
};
use gpui_kit::{
    AnyElement, App, Context, Div, ElementId, FocusHandle, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Rgba, ScrollHandle, Stateful, StatefulInteractiveElement, Styled,
    Window, div, px, rgb,
};
use kassets_core::changes::{Said, Setting, Share, Target, Tint};

use super::ModelView;
use super::history::FOOT;
use super::panel::{HEAD, ROW};
use crate::window::said::floating;
use crate::window::trials::{Change, Shown, Values, hundredths, of_hundredths};

/// The rows that the list of the parts keeps when the controls take all they can, and its edges.
const LIST: f32 = 4.0 * ROW + 12.0;
/// The lines that say what is chosen.
const SAID: f32 = 88.0;
/// The least the controls take: they are all there when none is unfolded.
const LEAST: f32 = 126.0;
/// The height of a control, and the width of its name.
const LINE: f32 = 34.0;
const LABEL: f32 = 68.0;

pub struct Changing {
    /// Around the controls.
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// The colour is unfolded.
    is_picking: bool,
    /// What the controls show, and whether what is chosen can be hidden. It stays while they fold
    /// away.
    held: Option<(Values, bool)>,
    /// A hand is on a control: nothing is drawn around what it changes.
    pub is_judged: bool,
    /// The row of the list under the pointer.
    pub pointed: Option<usize>,
    /// How many pieces are hidden, said while it goes away.
    hidden: usize,
}

impl Changing {
    pub fn new(cx: &mut Context<ModelView>) -> Self {
        Self {
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            is_picking: false,
            held: None,
            is_judged: false,
            pointed: None,
            hidden: 0,
        }
    }

    pub fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
    }

    /// Whether the keyboard writes in one of them. On a slider or a colour, the keys that it has no
    /// use for are still those of the view.
    pub fn is_typed(&self, window: &Window, cx: &App) -> bool {
        // The context of every field of GPUI Kit.
        let is_field = || window.context_stack().iter().any(|it| it.contains("Input"));
        self.has_keys(window, cx) && is_field()
    }
}

/// The eye that hides something, struck when it is hidden, with the key that does the same.
pub fn eye(id: impl Into<ElementId>, is_hidden: bool, key: &str) -> Button {
    let (glyph, what) = match is_hidden {
        true => ("eye-off", "Show"),
        false => ("eye", "Hide"),
    };
    Button::icon(id, Icon::Lucide(glyph), format!("{what}{key}"))
}

/// Both are colours as they are seen.
fn colour_of(tint: Tint) -> Hsla {
    let [red, green, blue] = tint.0;
    rgb(u32::from_be_bytes([0, red, green, blue])).into()
}

fn tint_of(colour: Hsla) -> Tint {
    let Rgba { r, g, b, .. } = colour.into();
    Tint([r, g, b].map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8))
}

impl ModelView {
    /// Reads what the controls have to show, as long as something is chosen.
    pub(super) fn hold_values(&mut self) {
        if self.parts.on().is_some() {
            let values = self.trials.values(&self.parts.pieces());
            self.changing.held = values.map(|values| (values, self.can_hide()));
        }
    }

    /// What a control says is on the model at the next image.
    fn tell_change(&mut self, change: Change, cx: &mut Context<Self>) {
        self.changing.is_judged = true;
        let parts = &self.parts;
        self.trials.change(change, || parts.targets());
        cx.notify();
    }

    /// The pointer is in the view again: what is chosen has its outline back.
    pub(super) fn look_again(&mut self, cx: &mut Context<Self>) {
        let was_pointed = self.changing.pointed.take().is_some();
        if self.changing.is_judged || was_pointed {
            self.changing.is_judged = false;
            cx.notify();
        }
    }

    pub(super) fn point_at(&mut self, row: usize, is_there: bool, cx: &mut Context<Self>) {
        let before = self.changing.pointed;
        if is_there {
            self.changing.pointed = Some(row);
        } else if before == Some(row) {
            self.changing.pointed = None;
        }
        let hidden = self.trials.hidden();
        let is_hidden = |row: Option<usize>| row.is_some_and(|row| hidden.contains(&row));
        if is_hidden(before) || is_hidden(self.changing.pointed) {
            cx.notify();
        }
    }

    /// Finds the hidden part whose row the pointer, or the keyboard, is on. Whether there is one.
    pub(super) fn point(&mut self, window: &Window) -> bool {
        let row = match self.panel.is_moved_in(window) {
            true => self.parts.on(),
            false => self.changing.pointed,
        };
        let hidden = self.trials.hidden();
        let Some(row) = row.filter(|row| hidden.contains(row)) else {
            return false;
        };
        self.pointed.0 = self.parts.tree().pieces(row).collect();
        true
    }

    /// The whole model is never hidden.
    pub(super) fn can_hide(&self) -> bool {
        let targets = self.parts.targets();
        !self.parts.pieces().is_empty() && !targets.contains(&Target::Model)
    }

    /// Hides what is chosen, or shows it.
    pub(super) fn turn_chosen(&mut self, cx: &mut Context<Self>) {
        self.trials
            .turn(&self.parts.targets(), &self.parts.pieces());
        cx.notify();
    }

    /// The same for one row of the list.
    pub(super) fn turn_part(&mut self, row: usize, cx: &mut Context<Self>) {
        let tree = self.parts.tree();
        // The list may have been drawn for the model before.
        if let Some(part) = tree.get(row) {
            let pieces: Vec<_> = tree.pieces(row).collect();
            self.trials.turn(slice::from_ref(&part.target), &pieces);
            cx.notify();
        }
    }

    pub(super) fn show_all(&mut self, cx: &mut Context<Self>) {
        self.trials.show_all();
        cx.notify();
    }

    pub(super) fn hide_button(&self, cx: &mut Context<Self>) -> Option<Button> {
        let (values, _) = self.changing.held.filter(|(_, can_hide)| *can_hide)?;
        let button = eye("part-hide", values.is_hidden, " (H)");
        Some(button.on_click(cx.listener(|view, _, _, cx| view.turn_chosen(cx))))
    }

    /// Says over the picture how many parts are hidden, and shows them all.
    pub(super) fn all_hidden(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let count = self.trials.hidden_count();
        let shown = fade("hidden-there", count > 0, HOVER, window, cx);
        if shown <= 0.0 {
            return None;
        }
        if count > 0 {
            self.changing.hidden = count;
        }
        let button = Button::quiet("show-hidden", format!("{} hidden", self.changing.hidden))
            .leading(Icon::Lucide("eye-off"))
            .tooltip("Show all (Shift H)")
            .on_click(cx.listener(|view, _, _, cx| view.show_all(cx)));
        // What is done on it is not done on the picture.
        let card = floating(cx).p(px(3.0)).occlude().child(button);
        let corner = div().absolute().bottom(space::MD).left(space::MD);
        Some(corner.opacity(shown).child(card))
    }

    /// The same for every part of any model. They scroll when the panel is low.
    pub(super) fn part_controls(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (values, _) = self.changing.held?;
        let height = f32::from(self.hand.picture.size.height);
        let most = px((height - HEAD - LIST - SAID - FOOT).max(LEAST));
        let as_opened = Said::AsOpened;
        let tint_back = self.back_slot(
            ("part-tint-back", "Tint"),
            values.tint.is_changed,
            Setting::Tint(as_opened),
            window,
            cx,
        );
        let roughness_back = self.back_slot(
            ("part-roughness-back", "Roughness"),
            values.roughness.is_changed,
            Setting::Roughness(Said::AsOpened),
            window,
            cx,
        );
        let metal_back = self.back_slot(
            ("part-metal-back", "Metal"),
            values.metallic.is_changed,
            Setting::Metallic(Said::AsOpened),
            window,
            cx,
        );
        let controls = div()
            .flex_none()
            .flex()
            .flex_col()
            .px(px(6.0))
            .pt(px(4.0))
            .pb(px(10.0))
            .child(
                self.put_back_by_key("part-tint-line", Setting::Tint(as_opened), cx)
                    .flex()
                    .items_start()
                    .gap(space::SM)
                    .py(px(2.0))
                    .pr(space::SM)
                    // The name of the colour takes the ink that is around it.
                    .text_color(ink(values.tint.is_changed, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.tint_row(values.tint, cx)),
                    )
                    // Beside its first line, whatever is unfolded under it.
                    .child(tint_back.mt(px(3.0))),
            )
            .child(
                self.put_back_by_key(
                    "part-roughness-line",
                    Setting::Roughness(Said::AsOpened),
                    cx,
                )
                .child(
                    share_row(
                        "part-roughness",
                        "Roughness",
                        values.roughness,
                        Setting::Roughness,
                        cx,
                    )
                    .child(roughness_back),
                ),
            )
            .child(
                self.put_back_by_key("part-metal-line", Setting::Metallic(Said::AsOpened), cx)
                    .child(
                        share_row(
                            "part-metal",
                            "Metal",
                            values.metallic,
                            Setting::Metallic,
                            cx,
                        )
                        .child(metal_back),
                    ),
            );
        let scroll = &self.changing.scroll;
        let area = ScrollArea::new("part-controls", scroll, most).fading(palette(cx).side);
        let area = FollowFocus::new("part-controls", scroll, area.child(controls));
        let around = div()
            .id("part-controls-around")
            .track_focus(&self.changing.focus)
            .on_hover(cx.listener(|view, is_there, _, cx| {
                if *is_there && !view.changing.is_judged {
                    view.changing.is_judged = true;
                    cx.notify();
                }
            }))
            .child(area);
        Some(around.into_any_element())
    }

    /// Puts a setting of what is chosen back as the model says it, in one step.
    fn put_back(&mut self, setting: Setting, cx: &mut Context<Self>) {
        self.changing.is_judged = true;
        self.trials.put_back(&self.parts.targets(), setting);
        cx.notify();
    }

    /// The line of a setting, where Delete does what its arrow does.
    fn put_back_by_key(
        &self,
        id: &'static str,
        setting: Setting,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                let pressed = &event.keystroke;
                // In a field it takes a letter away.
                if pressed.key == "delete"
                    && !pressed.modifiers.modified()
                    && !view.changing.is_typed(window, cx)
                {
                    cx.stop_propagation();
                    view.put_back(setting.clone(), cx);
                }
            }))
    }

    /// The arrow at the end of a line, there once the setting is not as the model says. Its place
    /// is kept without it: nothing moves when it comes.
    fn back_slot(
        &self,
        (id, name): (&'static str, &str),
        is_changed: bool,
        setting: Setting,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let there = ElementId::Name(format!("{id}-there").into());
        let shown = fade(there, is_changed, PANEL, window, cx);
        let button = (shown > 0.0).then(|| {
            let what = format!("{name} as opened (Delete)");
            let button = Button::icon(id, Icon::Lucide("rotate-ccw"), what)
                .disabled(!is_changed)
                .on_click(cx.listener(move |view, _, _, cx| view.put_back(setting.clone(), cx)));
            div().opacity(shown).child(button)
        });
        div()
            .flex_none()
            .size(look().sizes.icon_button)
            .children(button)
    }

    fn tint_row(&self, tint: Shown<Tint>, cx: &mut Context<Self>) -> ColourRow {
        let (view, told) = (cx.weak_entity(), cx.weak_entity());
        let colour = colour_of(tint.value);
        let mut row = ColourRow::new("part-tint", "Tint", colour, self.changing.is_picking)
            .on_toggle(move |is_open, _, cx| {
                // The view may be closed.
                let _ = view.update(cx, |view, cx| {
                    view.changing.is_picking = is_open;
                    cx.notify();
                });
            })
            .on_change(move |change, _, cx| {
                let said = |colour| Setting::Tint(Said::To(tint_of(colour)));
                let change = match change {
                    ColourChange::Changing(colour) => Change::Going(said(colour)),
                    ColourChange::Done(colour) => Change::Done(said(colour)),
                    ColourChange::Cancelled(_) => Change::GivenUp,
                };
                let _ = told.update(cx, |view, cx| view.tell_change(change, cx));
            });
        if let Some(word) = tint.word {
            row = row.mixed(word);
        }
        row
    }
}

/// The name of a setting stands out once it is not as the model says.
fn ink(is_changed: bool, cx: &App) -> Hsla {
    match is_changed {
        true => palette(cx).text,
        false => palette(cx).mute,
    }
}

/// A number of a material, from 0 to 100 %, with a notch where the model was.
fn share_row(
    id: &'static str,
    label: &'static str,
    share: Shown<Share>,
    setting: fn(Said<Share>) -> Setting,
    cx: &mut Context<ModelView>,
) -> Div {
    let view = cx.weak_entity();
    let mut slider = Slider::new(id, label, hundredths(share.value), 0.0..=100.0)
        .written(
            |value| format!("{value:.0} %"),
            |text| text.trim().trim_end_matches('%').trim().parse().ok(),
        )
        .on_change(move |change, _, cx| {
            let said = setting(Said::To(of_hundredths(change.value())));
            let change = match change {
                NumberChange::Changing(_) => Change::Going(said),
                NumberChange::Done(_) => Change::Done(said),
            };
            // The view may be closed.
            let _ = view.update(cx, |view, cx| view.tell_change(change, cx));
        });
    if let Some(opened) = share.opened {
        slider = slider.mark(hundredths(opened));
    }
    if let Some(word) = share.word {
        slider = slider.mixed(word);
    }
    div()
        .flex()
        .items_center()
        .gap(space::SM)
        .h(px(LINE))
        .px(space::SM)
        .child(
            div()
                .flex_none()
                .w(px(LABEL))
                .whitespace_nowrap()
                .text_size(px(12.5))
                .text_color(ink(share.is_changed, cx))
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(slider))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_the_same_on_both_sides() {
        for value in 0..=255 {
            for tint in [[value, 90, 41], [12, value, 200], [value; 3]].map(Tint) {
                assert_eq!(tint_of(colour_of(tint)), tint);
            }
        }
    }
}
