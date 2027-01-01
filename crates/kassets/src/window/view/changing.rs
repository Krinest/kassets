//! What changes the parts that are chosen: their look, which says first what it changes, the
//! controls in it, and what is hidden.

use std::cell::Cell;
use std::rc::Rc;
use std::slice;

use gpui_design_system::motion::{HOVER, PANEL};
use gpui_design_system::{
    Button, ColourChange, ColourRow, Icon, NumberChange, Select, SelectOption, Slider, fade, look,
    palette, presence, space,
};
use gpui_kit::{
    AnyElement, App, Bounds, Context, Div, ElementId, FocusHandle, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Pixels, Rgba, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, canvas, div, px, rgb,
};
use kassets_core::changes::{LayerChange, Length, Mask, Said, Setting, Share, Target, Tint};
use kassets_core::solids::grouped;

use super::ModelView;
use super::look_kept::Coloured;
use super::sections::{self, Drawn, Section};
use crate::window::said::floating;
use crate::window::trials::{
    Change, LayerValues, Shown, Spread, Values, hundredths, of_hundredths,
};

/// The key of the reach of a look that has all its materials, and that of a surface without one.
const ALL_MATERIALS: &str = "all-materials";
const NO_MATERIAL: &str = "no-material";
/// Under the last control of a look.
pub const LOOK_END: f32 = 10.0;
/// The height of a control, and the width of its name.
const LINE: f32 = 34.0;
const LABEL: f32 = 68.0;
/// The width of the menu of the masks.
const MASK: f32 = 128.0;

/// The lengths of a pattern that the line goes over, in metres, and its step: an arrow makes it
/// longer by 6 %. Its decimals keep the three digits of a length that is typed.
const PATTERN: (f64, f64) = (0.01, 10.0);
const PATTERN_STEP: f64 = 0.0251;

pub struct Changing {
    /// Around the controls.
    focus: FocusHandle,
    /// The colour is unfolded.
    is_picking: bool,
    /// The height of what says what is chosen, over its sections.
    head: Rc<Cell<f32>>,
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
            is_picking: false,
            head: Rc::default(),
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

    /// The height of what says what is chosen, as it was last drawn.
    pub fn head(&self) -> f32 {
        self.head.get()
    }

    /// The colour is unfolded.
    pub fn is_picking(&self) -> bool {
        self.is_picking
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
    /// Reads what the controls have to show. Those of the whole model are only read while its look is
    /// open: a large model has many pieces.
    pub(super) fn hold_values(&mut self) {
        let is_whole = self.panel.said().of.is_some();
        let is_seen = !is_whole
            || self.sections.is_open(Section::Look, true)
            || self.texturing.is_open()
            || self.changing.held.is_none();
        if is_seen {
            let on = self.stacking.on();
            let (values, wearing) = self.look_kept.values((&self.parts, &self.trials), on);
            self.changing.held = values.map(|values| (values, self.can_hide()));
            let pattern = values.and_then(|values| values.pattern);
            self.changing.pattern = pattern.or(self.changing.pattern);
            let layer = values.and_then(|values| values.layer);
            self.changing.layer = layer.or(self.changing.layer);
            if let Some(wearing) = wearing {
                self.hold_texture(wearing);
            }
        } else {
            // The values wait for the look, but the whole model is never hidden.
            let can_hide = self.can_hide();
            if let Some((_, held)) = &mut self.changing.held {
                *held = can_hide;
            }
        }
    }

    /// How many times what the panel says of the look was found.
    #[cfg(test)]
    pub fn look_found(&self) -> usize {
        self.look_kept.found
    }

    /// What a control says is on the model at the next image.
    pub(super) fn tell_change(&mut self, change: Change, cx: &mut Context<Self>) {
        self.changing.is_judged = true;
        let parts = &self.parts;
        let on = self.stacking.on();
        self.trials.change(change, on, || parts.look_targets());
        cx.notify();
    }

    /// The pointer is in the view again: what is chosen has its outline back.
    pub(super) fn look_again(&mut self, cx: &mut Context<Self>) {
        let was_pointed = self.changing.pointed.take().is_some();
        let was_pointed = self.fixings.look_away() || was_pointed;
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
        !self.parts.targets().contains(&Target::Model) && !self.parts.pieces().is_empty()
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

    /// Measures what says what is chosen: the next image shares the panel by it.
    pub(super) fn measure_part(&self) -> impl IntoElement + use<> {
        let head = self.changing.head.clone();
        let measure = move |bounds: Bounds<Pixels>, window: &mut Window, _: &mut App| {
            let height = f32::from(bounds.size.height);
            if head.replace(height) != height {
                window.request_animation_frame();
            }
        };
        canvas(measure, |_, (), _, _| {}).absolute().size_full()
    }

    /// The look of what is chosen, or of the whole model: what it changes, then its controls.
    pub(super) fn look_section(
        &mut self,
        is_whole: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Drawn {
        // Folded, nothing of it is counted: it would be at each image, and a model may have many pieces.
        let is_open = self.sections.is_open(Section::Look, is_whole);
        let there = fade("look-there", is_open, PANEL, window, cx);
        let body = (is_open || there > 0.0).then(|| self.look_body(is_whole, window, cx));
        let body = body.flatten();
        // Folded, the look of the whole model still says how much it holds.
        let materials = self.parts.tree().materials();
        let note = (is_whole && materials > 1).then(|| {
            (
                format!("{} materials", grouped(materials as u64)).into(),
                1.0,
            )
        });
        Drawn {
            section: Section::Look,
            note,
            label: None,
            dot: 0.0,
            beside: None,
            focus: self.sections.title(Section::Look, cx),
            body: body.unwrap_or_else(|| div().into_any_element()),
        }
    }

    fn look_body(
        &mut self,
        is_whole: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (values, _) = self.changing.held?;
        let worn = self.look_kept.materials(&self.parts, &self.trials);
        let looked = self.parts.looked().clone();
        let parts = looked.parts;
        let reach = self.parts.reach().map(str::to_owned);
        let mut materials = worn.iter().map(|(material, _)| material);
        let reached = reach
            .as_ref()
            .and_then(|key| materials.find(|it| it.key == *key));
        let reach_line = self.reach_line(&worn, reach.as_deref(), cx);
        let reach_line = reach_line.map(|line| sections::holds("look-reach", line, window, cx));
        let said = match reached {
            _ if worn.len() < 2 => None,
            Some(material) => Some(format!(
                "Only {} is changed, on {}.",
                material.name,
                parts_said(parts)
            )),
            None => Some(format!(
                "What is changed here goes to all {} materials, on {}.",
                grouped(worn.len() as u64),
                parts_said(parts)
            )),
        };
        // Those that have it elsewhere are one click away.
        let elsewhere = looked.everywhere;
        let is_elsewhere = elsewhere > looked.pieces.len();
        let everywhere = (reached.is_some() && !is_whole && is_elsewhere).then(|| {
            Button::quiet(
                "look-reach-everywhere",
                format!("All {} that have it", grouped(elsewhere as u64)),
            )
            .tooltip("Choose them (M)")
            .on_click(cx.listener(|view, _, _, cx| {
                view.parts.choose_reached();
                view.chose_by_hand(cx);
            }))
        });
        let said = said.map(|said| {
            div()
                .flex()
                .flex_col()
                .items_start()
                .px(space::SM)
                .pb(px(4.0))
                .child(sentence("look-reach-said", said, cx))
                .children(everywhere)
        });
        // A value given goes to all that the look changes.
        let many = match reached.is_none() && worn.len() > 1 {
            true => worn.len(),
            false => parts,
        };
        let mixed = self
            .stacking
            .on()
            .is_none()
            .then(|| mixed_said(&values, many))
            .flatten()
            .map(|said| {
                let line = div().px(space::SM).pt(px(4.0));
                line.child(sentence("look-mixed-said", said, cx))
            });
        let controls = self.look_controls(values, window, cx);
        let around = div()
            .id("part-controls-around")
            .track_focus(&self.changing.focus)
            .flex()
            .flex_col()
            .px(px(6.0))
            .pt(px(4.0))
            .pb(px(LOOK_END))
            .on_hover(cx.listener(|view, is_there, _, cx| {
                if *is_there && !view.changing.is_judged {
                    view.changing.is_judged = true;
                    cx.notify();
                }
            }))
            .children(reach_line)
            .children(said)
            .child(controls)
            .children(mixed);
        Some(around.into_any_element())
    }

    /// What the look changes, when it has several materials: all of them, or one. A single one is said
    /// by the row of the stack, by its colour and its name.
    fn reach_line(
        &mut self,
        worn: &[Coloured],
        reach: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if worn.len() < 2 {
            return None;
        }
        let line = div()
            .flex()
            .items_center()
            .gap(space::SM)
            .min_h(px(LINE))
            .px(space::SM);
        let mut options = vec![SelectOption::new(
            ALL_MATERIALS,
            format!("All {} materials", grouped(worn.len() as u64)),
        )];
        for (material, tint) in worn {
            let option = SelectOption::new(option_key(&material.key), material.name.clone());
            options.push(match tint {
                Some(tint) => option.swatch(colour_of(*tint)),
                None => option,
            });
        }
        let at = reach.and_then(|key| worn.iter().position(|(it, _)| it.key == key));
        let keys: Vec<String> = worn.iter().map(|(it, _)| it.key.clone()).collect();
        let view = cx.weak_entity();
        let select = Select::new("look-reach", options, at.map_or(0, |at| at + 1)).on_choose(
            move |at, _, cx| {
                let key = at.checked_sub(1).and_then(|at| keys.get(at).cloned());
                // The view may be closed.
                let _ = view.update(cx, |view, cx| view.narrow_look(key, cx));
            },
        );
        Some(line.child(div().flex_1().min_w_0().child(select)))
    }

    /// The look changes one of its materials, or all of them again. What is chosen stays, and so does
    /// the camera.
    fn narrow_look(&mut self, key: Option<String>, cx: &mut Context<Self>) {
        self.parts.narrow(key);
        self.changing.fold();
        self.stack_of_another();
        self.textures_of_another(cx);
        cx.notify();
    }

    /// The layers, the texture and the numbers of a look.
    fn look_controls(
        &mut self,
        values: Values,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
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
            Button::quiet("part-everywhere", format!("×{}", grouped(count as u64)))
                .tooltip(format!(
                    "All {} that have this material (M)",
                    grouped(count as u64)
                ))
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
        let texture = self
            .put_back_by_key("part-texture-line", Setting::Texture(Said::AsOpened), cx)
            .flex()
            .items_center()
            .gap(space::SM)
            .h(px(super::texturing::ROW))
            .pr(space::SM)
            .children(texture)
            .child(texture_back);
        let tint = self
            .put_back_by_key("part-tint-line", Setting::Tint(as_opened), cx)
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
            .child(tint_back.mt(px(3.0)));
        let roughness = self
            .put_back_by_key(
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
            );
        let metal = self
            .put_back_by_key("part-metal-line", Setting::Metallic(Said::AsOpened), cx)
            .child(
                share_row(
                    "part-metal",
                    "Metal",
                    values.metallic,
                    |share| LayerChange::Setting(Setting::Metallic(Said::To(share))),
                    cx,
                )
                .child(metal_back),
            );
        // Their stops are the kit's, or Kassets' own that only draw their ring: each line says where it is.
        let lines = [
            sections::holds("part-stack", stack, window, cx),
            sections::holds(
                "part-layer",
                presence("part-layer-there", values.layer.is_some(), layer),
                window,
                cx,
            ),
            sections::holds("part-texture-line", texture, window, cx),
            sections::holds(
                "part-pattern",
                presence("part-pattern-there", is_laid, pattern),
                window,
                cx,
            ),
            sections::holds("part-tint-line", tint, window, cx),
            sections::holds("part-roughness-line", roughness, window, cx),
            sections::holds("part-metal-line", metal, window, cx),
        ];
        div()
            .relative()
            .flex_none()
            .flex()
            .flex_col()
            .children(lines)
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
        if let Some(word) = pattern_word(&pattern) {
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
        self.trials
            .put_back(&self.parts.look_targets(), on, setting);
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
        // Its colours are said by how many there are.
        let word = match tint.spread {
            Some(Spread { kinds, .. }) if kinds > 1 => {
                Some(format!("{} colours", grouped(kinds as u64)).into())
            }
            _ => tint.word.map(SharedString::from),
        };
        if let Some(word) = word {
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
    if let Some(word) = share_word(&share) {
        slider = slider.mixed(word);
    }
    control_line(label, share.is_changed, slider, cx)
}

/// What a slider says for a share: both its ends when its values are not alike, `0.35–0.95` read
/// as `35–95`.
fn share_word(share: &Shown<Share>) -> Option<SharedString> {
    fitting(share_ends(share), "100 %", share.word)
}

fn share_ends(share: &Shown<Share>) -> Option<[String; 2]> {
    match share.spread {
        Some(Spread { low, high, .. }) if low != high => {
            let ends = format!("{:.0}–{:.0}", hundredths(low), hundredths(high));
            Some([format!("{ends} %"), ends])
        }
        _ => None,
    }
}

/// The same for a pattern: `0.30–1.00 m`.
fn pattern_word(pattern: &Shown<Length>) -> Option<SharedString> {
    let longest = Length::new(PATTERN.1 as f32).expect("it is a length");
    fitting(pattern_ends(pattern), &metres_said(longest), pattern.word)
}

fn pattern_ends(pattern: &Shown<Length>) -> Option<[String; 2]> {
    match pattern.spread {
        Some(Spread { low, high, .. }) if low != high => {
            let low = metres_said(low);
            let high = metres_said(high);
            let ends = format!(
                "{}–{}",
                low.trim_end_matches(" m"),
                high.trim_end_matches(" m")
            );
            Some([format!("{ends} m"), ends])
        }
        _ => None,
    }
}

/// The ends of a slider's values, as long as they take no more room than its widest value: the line
/// gets longer when its word goes under the hand, which would then be on another value. Else
/// without their unit, else its word. The sentence under the controls says them whole.
fn fitting(
    ends: Option<[String; 2]>,
    widest: &str,
    word: Option<&'static str>,
) -> Option<SharedString> {
    let room = widest.chars().count();
    let fits = ends
        .into_iter()
        .flatten()
        .find(|it| it.chars().count() <= room);
    fits.map(SharedString::from)
        .or(word.map(SharedString::from))
}

/// What a number of the look that is mixed stands for, under the controls: the first of them that
/// is. `many` is how many things a value given goes to.
fn mixed_said(values: &Values, many: usize) -> Option<String> {
    // Only values that are not alike are said by their ends: a picture is no value.
    let pattern = values.pattern.as_ref();
    let pattern = pattern.filter(|it| it.spread.is_some_and(|it| it.low != it.high));
    let shares = [values.roughness, values.metallic];
    let share = shares
        .into_iter()
        .find(|it| it.spread.is_some_and(|it| it.low != it.high));
    let [word, _] = match pattern {
        Some(pattern) => pattern_ends(pattern),
        None => share.as_ref().and_then(share_ends),
    }?;
    Some(format!(
        "{word} says that they are not alike. A value given there goes to all {}.",
        grouped(many as u64)
    ))
}

/// `1 part`, `3 parts`.
fn parts_said(count: usize) -> String {
    match count {
        1 => "1 part".to_owned(),
        many => format!("{} parts", grouped(many as u64)),
    }
}

/// A faint line that says something of the look.
fn sentence(id: &'static str, said: String, cx: &App) -> impl IntoElement {
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(SharedString::from(said.clone()))
        .text_size(px(11.5))
        .line_height(px(16.0))
        .text_color(palette(cx).mute)
        .child(said)
        .test_support()
}

/// The key of a material among the options of the reach: one that is no material has a word.
fn option_key(key: &str) -> SharedString {
    match key {
        "" => NO_MATERIAL.into(),
        key => key.to_owned().into(),
    }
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

fn metres_said(length: Length) -> String {
    metres_read(metres(length))
}

/// `0.30 m`, or `0.255 m` when it is not a whole number of centimetres.
pub(super) fn metres_read(metres: f64) -> String {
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
    fn a_mixed_slider_says_no_more_than_its_values_take() {
        let share = |low: f32, high: f32| Shown {
            value: Share::new(low).unwrap(),
            word: Some("mixed"),
            opened: None,
            is_changed: false,
            spread: Some(Spread {
                low: Share::new(low).unwrap(),
                high: Share::new(high).unwrap(),
                kinds: 2,
            }),
        };
        let said = [(0.0, 0.5), (0.35, 0.95), (0.35, 1.0)];
        let said = said.map(|(low, high)| share_word(&share(low, high)).unwrap().to_string());
        assert_eq!(said, ["0–50", "35–95", "mixed"]);
        let pattern = |low: f32, high: f32| Shown {
            value: Length::new(low).unwrap(),
            word: Some("mixed"),
            opened: None,
            is_changed: false,
            spread: Some(Spread {
                low: Length::new(low).unwrap(),
                high: Length::new(high).unwrap(),
                kinds: 2,
            }),
        };
        assert_eq!(
            pattern_word(&pattern(0.3, 1.0)).unwrap().to_string(),
            "mixed"
        );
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
