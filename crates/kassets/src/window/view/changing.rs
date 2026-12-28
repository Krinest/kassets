//! What changes the parts that are chosen: the controls under their names, and what is hidden.

use std::cell::Cell;
use std::rc::Rc;
use std::slice;

use gpui_design_system::motion::{HOVER, PANEL};
use gpui_design_system::{
    Button, ColourChange, ColourRow, FollowFocus, Icon, NumberChange, ScrollArea, Select,
    SelectOption, Slider, fade, look, palette, presence, space,
};
use gpui_kit::{
    AnyElement, App, Bounds, Context, Div, ElementId, FocusHandle, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Pixels, Rgba, ScrollHandle, Stateful,
    StatefulInteractiveElement, Styled, Window, canvas, div, px, rgb,
};
use kassets_core::changes::{LayerChange, Length, Mask, Said, Setting, Share, Target, Tint};

use super::ModelView;
use super::history::FOOT;
use super::made_of::{AROUND, OCCURRENCE};
use super::panel::{HEAD, ROW};
use crate::window::said::floating;
use crate::window::trials::{Change, LayerValues, Shown, Values, hundredths, of_hundredths};

/// The rows that the list of the parts keeps when the controls take all they can, and its edges.
const LIST: f32 = 4.0 * ROW + 12.0;
/// The lines that say what is chosen.
const SAID: f32 = 60.0;
/// The least the controls take: those of a material are all there when none is unfolded.
const LEAST: f32 = 126.0 + super::texturing::ROW + super::stacking::LEAST;
/// What is chosen is never lower: the line of its name, then its controls.
pub const SHORTEST: f32 = 36.0 + LEAST;
/// The least its controls scroll in, under settings that a hand unfolded.
const SQUEEZED: f32 = 2.0 * LINE;
/// The height of a control, and the width of its name.
const LINE: f32 = 34.0;
const LABEL: f32 = 68.0;
/// The width of the menu of the masks.
const MASK: f32 = 128.0;

/// The lengths of a pattern that the line goes over, in metres, and its step: an arrow makes it
/// longer by 6 %. Its decimals keep the three digits of a length that is typed.
const PATTERN: (f64, f64) = (0.01, 10.0);
const PATTERN_STEP: f64 = 0.0251;

/// The heights of what is chosen in the panel, with what is scrolled away.
#[derive(Clone, Copy, Default, PartialEq)]
struct Tall {
    /// The part they are of.
    of: Option<usize>,
    head: f32,
    controls: f32,
}

pub struct Changing {
    /// Around the controls.
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// The colour is unfolded.
    is_picking: bool,
    tall: Rc<Cell<Tall>>,
    /// The most the controls took under open settings. It stays while those fold away.
    beside: f32,
    /// What the controls show, and whether what is chosen can be hidden. It stays while they fold
    /// away.
    held: Option<(Values, bool)>,
    /// How long the pattern is, said while its line goes away.
    pattern: Option<Shown<Length>>,
    /// What only a layer has, said while its lines go away.
    layer: Option<LayerValues>,
    /// Of the menu of the masks.
    mask: FocusHandle,
    /// The line of the pattern is dragged, or a key is held on it.
    is_measuring: bool,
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
            tall: Rc::default(),
            beside: 0.0,
            held: None,
            pattern: None,
            layer: None,
            mask: cx.focus_handle().tab_stop(true),
            is_measuring: false,
            is_judged: false,
            pointed: None,
            hidden: 0,
        }
    }

    /// The height of what is chosen, once it was drawn for this part.
    pub fn measured(&self, part: usize) -> Option<f32> {
        let is_known = self.tall.get().of == Some(part);
        is_known.then(|| self.tall())
    }

    /// The same, or that of the part before.
    pub fn tall(&self) -> f32 {
        let Tall { head, controls, .. } = self.tall.get();
        (head + controls).max(SHORTEST)
    }

    /// What is unfolded folds: the controls are of something else.
    pub fn fold(&mut self) {
        self.is_picking = false;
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
pub fn colour_of(tint: Tint) -> Hsla {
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
            let on = self.stacking.on();
            let values = self.trials.values(&self.parts.pieces(), on);
            self.changing.held = values.map(|values| (values, self.can_hide()));
            let pattern = values.and_then(|values| values.pattern);
            self.changing.pattern = pattern.or(self.changing.pattern);
            let layer = values.and_then(|values| values.layer);
            self.changing.layer = layer.or(self.changing.layer);
            self.hold_texture();
        }
    }

    /// What a control says is on the model at the next image.
    pub(super) fn tell_change(&mut self, change: Change, cx: &mut Context<Self>) {
        self.changing.is_judged = true;
        let parts = &self.parts;
        let on = self.stacking.on();
        self.trials.change(change, on, || parts.targets());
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

    /// The part that a button would give to, while that is pointed at. Whether there is one.
    pub(super) fn point_taker(&mut self) -> bool {
        let hot = self.giving.hot();
        if hot.is_empty() {
            return false;
        }
        self.pointed.0 = hot.to_vec();
        true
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

    /// Measures the head of what is chosen, or its controls: the next image shares the panel by it.
    pub(super) fn measure_part(&self, is_head: bool) -> impl IntoElement + use<> {
        let (tall, on) = (self.changing.tall.clone(), self.parts.on());
        let measure = move |bounds: Bounds<Pixels>, window: &mut Window, _: &mut App| {
            let height = f32::from(bounds.size.height);
            let before = tall.get();
            let mut now = before;
            match is_head {
                true => now.head = height,
                // They are the last of the two.
                false => (now.controls, now.of) = (height, on),
            }
            if now != before {
                tall.set(now);
                window.request_animation_frame();
            }
        };
        canvas(measure, |_, (), _, _| {}).absolute().size_full()
    }

    /// The same for every part of any model. They scroll when the panel is low.
    pub(super) fn part_controls(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (values, _) = self.changing.held?;
        let height = f32::from(self.hand.picture.size.height) - self.knowing.height();
        let is_occurrence = self.panel.said().occurrence.is_some();
        let there = fade("part-occurrence", is_occurrence, PANEL, window, cx);
        let is_around = self.panel.said().around.is_some();
        let around = fade("part-around", is_around, PANEL, window, cx);
        let said = SAID + OCCURRENCE * there + AROUND * around;
        let most = (height - HEAD - LIST - said - FOOT).max(LEAST);
        let beside = self.beside_settings(self.changing.tall.get().head);
        let squeezed = fade("part-squeezed", beside.is_some(), PANEL, window, cx);
        if let Some(beside) = beside {
            self.changing.beside = beside.max(SQUEEZED).min(most);
        }
        let most = px(most + (self.changing.beside - most) * squeezed);
        let as_opened = Said::AsOpened;
        let is_dressed = self.texturing.wearing.as_ref();
        let is_dressed = is_dressed.is_some_and(|wearing| wearing.is_changed);
        let texture_back = self.back_slot(
            ("part-texture-back", "Texture"),
            is_dressed,
            Setting::Texture(Said::AsOpened),
            window,
            cx,
        );
        let said = self.panel.said();
        let everywhere = said.everywhere.map(|count| {
            Button::quiet("part-everywhere", format!("×{count}"))
                .tooltip(format!("All {count} that have this material (M)"))
                .on_click(cx.listener(|view, _, _, cx| view.choose_material(cx)))
        });
        let stack = self.stack(said.what, everywhere, window, cx);
        let layer = self.layer_lines(cx);
        let texture = self.texture_row(window, cx);
        let pattern = self.pattern_line(window, cx);
        let is_laid = values.pattern.is_some();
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
            .relative()
            .flex_none()
            .flex()
            .flex_col()
            .px(px(6.0))
            .pt(px(4.0))
            .pb(px(10.0))
            .child(stack)
            .child(presence("part-layer-there", values.layer.is_some(), layer))
            .child(
                self.put_back_by_key("part-texture-line", Setting::Texture(Said::AsOpened), cx)
                    .flex()
                    .items_center()
                    .gap(space::SM)
                    .h(px(super::texturing::ROW))
                    .pr(space::SM)
                    .children(texture)
                    .child(texture_back),
            )
            .child(presence("part-pattern-there", is_laid, pattern))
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
                        |share| LayerChange::Setting(Setting::Roughness(Said::To(share))),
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
                            |share| LayerChange::Setting(Setting::Metallic(Said::To(share))),
                            cx,
                        )
                        .child(metal_back),
                    ),
            )
            .child(self.measure_part(false));
        let scroll = &self.changing.scroll;
        let area = ScrollArea::new("part-controls", scroll, most).fading(palette(cx).side);
        // The numbers scroll with the controls: in a low panel, they take nothing from them. They
        // are not measured with them either, or the settings would fold for numbers.
        let inside = div()
            .flex()
            .flex_col()
            .child(controls)
            .children(self.numbers(cx))
            .children(self.made_of(cx))
            .children(self.used_by(cx));
        let area = FollowFocus::new("part-controls", scroll, area.child(inside));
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

    /// What only a layer has: its strength, and where it is on the shape.
    fn layer_lines(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(LayerValues { strength, mask }) = self.changing.layer else {
            return div().into_any_element();
        };
        // The place of the arrows of the lines under them.
        let end = || div().flex_none().size(look().sizes.icon_button);
        let strength = share_row(
            "part-strength",
            "Strength",
            strength,
            LayerChange::Strength,
            cx,
        );
        let options = Mask::ALL.map(|mask| {
            let (key, title) = mask_words(mask);
            SelectOption::new(key, title)
        });
        let at = mask.and_then(|mask| Mask::ALL.iter().position(|it| *it == mask));
        let view = cx.weak_entity();
        let mut menu = Select::new("part-mask", options, at.unwrap_or_default())
            .compact()
            .width(px(MASK))
            .track_focus(&self.changing.mask)
            .on_choose(move |at, _, cx| {
                let mask = LayerChange::Mask(Mask::ALL[at]);
                // The view may be closed.
                let _ = view.update(cx, |view, cx| view.tell_change(Change::Done(mask), cx));
            });
        if at.is_none() {
            menu = menu.mixed(mask.map_or("mixed", |mask| mask_words(mask).1));
        }
        div()
            .flex()
            .flex_col()
            .child(strength.child(end()))
            .child(control_line("Mask", false, menu, cx).child(end()))
            .into_any_element()
    }

    /// How long the pattern of the texture is, in metres. Its line goes by ratios: a pattern is made
    /// twice as long as easily whatever its length.
    fn pattern_line(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(pattern) = self.changing.pattern else {
            return div().into_any_element();
        };
        let back = self.back_slot(
            ("part-pattern-back", "Pattern"),
            pattern.is_changed,
            Setting::Pattern(Said::AsOpened),
            window,
            cx,
        );
        let view = cx.weak_entity();
        let (shortest, longest) = PATTERN;
        let range = line_of(shortest)..=line_of(longest);
        let mut slider = Slider::new(
            "part-pattern",
            "Pattern",
            line_of(metres(pattern.value)),
            range,
        )
        .step(PATTERN_STEP)
        .written(
            |at| metres_said(length_at(at, 3)),
            |text| {
                let typed = text.trim().trim_end_matches('m').trim();
                let metres: f64 = typed.parse().ok()?;
                (metres > 0.0).then(|| line_of(metres))
            },
        )
        .on_change(move |change, _, cx| {
            // The view may be closed.
            let _ = view.update(cx, |view, cx| view.measure_pattern(change, cx));
        });
        if let Some(word) = pattern.word {
            slider = slider.mixed(word);
        }
        self.put_back_by_key("part-pattern-line", Setting::Pattern(Said::AsOpened), cx)
            .child(control_line("Pattern", pattern.is_changed, slider, cx).child(back))
            .into_any_element()
    }

    /// A hand goes by round numbers. What is typed is kept as it is.
    fn measure_pattern(&mut self, change: NumberChange, cx: &mut Context<Self>) {
        let is_dragged = matches!(change, NumberChange::Changing(_));
        let was_dragged = std::mem::replace(&mut self.changing.is_measuring, is_dragged);
        let digits = if is_dragged || was_dragged { 2 } else { 3 };
        let said = Setting::Pattern(Said::To(length_at(change.value(), digits)));
        let said = LayerChange::Setting(said);
        let change = match is_dragged {
            true => Change::Going(said),
            false => Change::Done(said),
        };
        self.tell_change(change, cx);
    }

    /// Puts a setting of what is chosen back as the model says it, in one step. The one of a layer
    /// is left to what is under it.
    fn put_back(&mut self, setting: Setting, cx: &mut Context<Self>) {
        self.changing.is_judged = true;
        let on = self.stacking.on();
        self.trials.put_back(&self.parts.targets(), on, setting);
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
            // The picture of a layer is laid as the one of the model.
            let is_below = self.stacking.on().is_some() && !matches!(setting, Setting::Pattern(_));
            let before = if is_below { "below" } else { "opened" };
            let what = format!("{name} as {before} (Delete)");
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
                let said = |colour| LayerChange::Setting(Setting::Tint(Said::To(tint_of(colour))));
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
pub fn ink(is_changed: bool, cx: &App) -> Hsla {
    match is_changed {
        true => palette(cx).text,
        false => palette(cx).mute,
    }
}

/// What tells a mask from the others, and its name.
fn mask_words(mask: Mask) -> (&'static str, &'static str) {
    match mask {
        Mask::Everywhere => ("everywhere", "Everywhere"),
        Mask::Edges => ("edges", "Edges"),
        Mask::Hollows => ("hollows", "Hollows"),
        Mask::FromAbove => ("from-above", "From above"),
        Mask::Patches => ("patches", "Patches"),
        Mask::NotKnown => ("not-known", "Not known"),
    }
}

/// A number of a material or of a layer, from 0 to 100 %, with a notch where the model was.
fn share_row(
    id: &'static str,
    label: &'static str,
    share: Shown<Share>,
    said: fn(Share) -> LayerChange,
    cx: &mut Context<ModelView>,
) -> Div {
    let view = cx.weak_entity();
    let mut slider = Slider::new(id, label, hundredths(share.value), 0.0..=100.0)
        .written(
            |value| format!("{value:.0} %"),
            |text| text.trim().trim_end_matches('%').trim().parse().ok(),
        )
        .on_change(move |change, _, cx| {
            let said = said(of_hundredths(change.value()));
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
    control_line(label, share.is_changed, slider, cx)
}

/// The name of a setting, then what changes it.
pub fn control_line(
    label: &'static str,
    is_changed: bool,
    control: impl IntoElement,
    cx: &App,
) -> Div {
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
                .text_color(ink(is_changed, cx))
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(control))
}

fn metres(length: Length) -> f64 {
    // To the millimetre: it is held as a whole number of them.
    (f64::from(length.get()) * 1000.0).round() / 1000.0
}

/// Where a length in metres is on the line of the pattern.
fn line_of(metres: f64) -> f64 {
    metres.log10()
}

/// The length at a place of that line, with so many digits.
fn length_at(at: f64, digits: i32) -> Length {
    let exact = 10_f64.powf(at);
    let unit = 10_f64.powi(at.floor() as i32 + 1 - digits);
    let (shortest, longest) = PATTERN;
    let round = ((exact / unit).round() * unit).clamp(shortest, longest);
    Length::new(round as f32).expect("the line is within the lengths there are")
}

/// `0.30 m`, or `0.255 m` when it is not a whole number of centimetres.
fn metres_said(length: Length) -> String {
    let metres = metres(length);
    let is_round = ((metres * 100.0).round() - metres * 100.0).abs() < 0.01;
    match is_round {
        true => format!("{metres:.2} m"),
        false => format!("{metres:.3} m"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_is_written_as_it_was_typed() {
        for typed in [0.01, 0.25, 0.255, 0.3, 1.0, 1.25, 9.99, 10.0] {
            // As the slider holds it: with the decimals of its step.
            let held = (line_of(typed) * 10_000.0).round() / 10_000.0;
            assert_eq!(metres(length_at(held, 3)), typed);
        }
        let said = [0.3, 0.255, 1.0].map(|it| metres_said(Length::new(it).unwrap()));
        assert_eq!(said, ["0.30 m", "0.255 m", "1.00 m"]);
    }

    #[test]
    fn each_step_of_the_pattern_is_another_length() {
        let (shortest, longest) = PATTERN;
        for by in [PATTERN_STEP, -PATTERN_STEP] {
            let mut at = if by > 0.0 { shortest } else { longest };
            for _ in 0..200 {
                let next = (line_of(at) + by).clamp(line_of(shortest), line_of(longest));
                let next = metres(length_at(next, 2));
                let is_end = next == shortest || next == longest;
                assert!(is_end || next != at, "it stays at {at} m");
                at = next;
            }
            assert_eq!(at, if by > 0.0 { longest } else { shortest });
        }
    }

    #[test]
    fn a_colour_is_the_same_on_both_sides() {
        for value in 0..=255 {
            for tint in [[value, 90, 41], [12, value, 200], [value; 3]].map(Tint) {
                assert_eq!(tint_of(colour_of(tint)), tint);
            }
        }
    }
}
