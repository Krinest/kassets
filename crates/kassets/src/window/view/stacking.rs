//! The stack of what is chosen: the layers from the highest to the lowest, and the material under
//! them. What is chosen in it is what the controls change, with the same rows and the same keys.

use std::collections::HashSet;
use std::mem;

use gpui_design_system::motion::{HOVER, PANEL};
use gpui_design_system::theme::radius;
use gpui_design_system::{
    Button, CutText, Icon, Item, Listing, Placement, ProgressRing, Rename, Reorderable, RowMove,
    TreeRow, fade, palette,
};
use gpui_kit::{
    AnyElement, App, Context, DispatchPhase, Div, ElementId, FocusHandle, InteractiveElement,
    IntoElement, KeyDownEvent, Modifiers, MouseButton, MouseUpEvent, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Task, Window, canvas, div, px,
};
use kassets_core::changes::{LayerId, MOST_LAYERS, Target};

use super::changing::{colour_of, eye};
use super::texturing::Trouble;
use super::{LATE, ModelView, moment};
use crate::output::shown;
use crate::window::trials::{Row, Stack, Swatch, hundredths};

/// The height of the row that adds a layer, and the one of the stack when it has none.
const ADD: f32 = 30.0;
pub const LEAST: f32 = ADD + super::panel::ROW + 8.0;
/// The space under each layer.
const GAP: f32 = 2.0;
/// The side of what stands for a layer.
const SWATCH: f32 = 16.0;
/// The width of what comes under the pointer, as the kit gives it to the eye.
const ACTION: f32 = 24.0;

pub struct Stacking {
    /// The layer that the controls change. None for the material.
    on: Option<LayerId>,
    /// The places the stack was last read from.
    of: Vec<Target>,
    /// Around the rows.
    focus: FocusHandle,
    /// The layer whose name is typed.
    naming: Option<LayerId>,
    /// What is drawn. It stays while the panel folds away.
    held: Stack,
    /// The rows of the layers, in the order of their numbers: those that move slide by themselves,
    /// and this one makes them come and go.
    lines: Listing<Line>,
    /// The layer under the pointer.
    hovered: Option<LayerId>,
    /// A row may be dragged: the keyboard is given back to the stack once it is let go.
    is_pressed: bool,
    /// What is said beside the button that adds a layer. It stays while it fades out.
    note: SharedString,
    waits: Option<Waits>,
    /// What was already said not to be drawn, and of which file.
    said: HashSet<(SharedString, String)>,
}

/// A layer, and its rank in the stack.
#[derive(Clone)]
struct Line {
    rank: usize,
    row: Row,
}

/// Something of the layers is made in the background.
struct Waits {
    /// It is said.
    is_late: bool,
    _timer: Task<()>,
}

impl Stacking {
    pub fn new(cx: &mut Context<ModelView>) -> Self {
        Self {
            on: None,
            of: Vec::new(),
            focus: cx.focus_handle().tab_stop(true),
            naming: None,
            held: Stack::default(),
            lines: Listing::default().at_rest(),
            hovered: None,
            is_pressed: false,
            note: SharedString::default(),
            waits: None,
            said: HashSet::new(),
        }
    }

    /// The layer that the controls change. None for the material.
    pub fn on(&self) -> Option<LayerId> {
        self.on
    }

    /// Another model is shown, or something else is chosen: the controls are those of its material.
    pub fn leave(&mut self) {
        self.on = None;
        self.of.clear();
        self.naming = None;
        self.hovered = None;
    }

    /// The layers in the order they are drawn in, and whether each is on its way out.
    fn drawn(&self) -> Vec<(Line, Placement)> {
        let all = self.lines.rows().map(|it| (it.value.clone(), it.placement));
        let (gone, mut drawn): (Vec<_>, Vec<_>) = all.partition(|(_, it)| it.is_gone());
        drawn.sort_by_key(|(line, _)| line.rank);
        for line in gone {
            drawn.insert(line.0.rank.min(drawn.len()), line);
        }
        drawn
    }

    /// What the arrows go over, from the highest layer to the material.
    fn places(&self) -> Vec<Option<LayerId>> {
        let layers = self.held.rows.iter().map(|row| Some(row.id));
        layers.chain([None]).collect()
    }

    /// Why some layers of a model are not drawn, what was not said yet.
    pub fn troubles(&mut self, file: &SharedString, missing: Vec<String>) -> Vec<Trouble> {
        let new = missing.into_iter();
        let new = new.filter(|why| self.said.insert((file.clone(), why.clone())));
        let troubles = new.map(|why| Trouble {
            title: "Some layers are not drawn".into(),
            why: shown(&why).into(),
        });
        troubles.collect()
    }

    /// Another folder is opened.
    pub fn forget(&mut self) {
        self.leave();
        self.said.clear();
    }
}

impl ModelView {
    /// Reads the layers of what is chosen. Whether the one that the controls changed is not there
    /// any more.
    pub(super) fn hold_stack(&mut self, cx: &mut Context<Self>) -> bool {
        if self.parts.on().is_none() {
            return false;
        }
        self.stack_of_another();
        let pieces = self.parts.pieces();
        let stacking = &mut self.stacking;
        let stack = self.trials.stack(&stacking.of, &pieces);
        let is_there = |id: &LayerId| stack.rows.iter().any(|row| row.id == *id);
        let is_lost = stacking.on.is_some_and(|id| !is_there(&id));
        stacking.on = stacking.on.filter(is_there);
        stacking.naming = stacking.naming.filter(is_there);
        let rows = stack.rows.iter().cloned().enumerate();
        let mut lines: Vec<Line> = rows.map(|(rank, row)| Line { rank, row }).collect();
        lines.sort_by_key(|line| line.row.id);
        let lines = lines.into_iter().map(|line| (key_of(line.row.id), line));
        let now = moment(cx);
        stacking.lines.sync(lines, now.now, now.is_calm);
        stacking.held = stack;
        is_lost
    }

    /// Something else may be chosen: a layer is one of what it was chosen on.
    pub(super) fn stack_of_another(&mut self) {
        let targets = self.parts.targets();
        if self.stacking.of != targets {
            self.stacking.leave();
            self.stacking.of = targets;
            self.stacking.lines = Listing::default().at_rest();
        }
    }

    /// Chooses what the controls change.
    fn choose_layer(&mut self, on: Option<LayerId>, cx: &mut Context<Self>) {
        if self.stacking.on != on {
            self.stacking.on = on;
            self.changing.fold();
        }
        cx.notify();
    }

    /// Goes from the layer to the material under it. Whether one was chosen.
    pub(super) fn leave_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let is_left = self.stacking.on.is_some();
        if is_left {
            self.choose_layer(None, cx);
            // It may be on a control that goes away.
            if self.changing.has_keys(window, cx) {
                window.focus(&self.stacking.focus, cx);
            }
        }
        is_left
    }

    /// Puts a layer over what is chosen, and asks for its name.
    pub(super) fn add_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.texturing.is_open() {
            return;
        }
        self.stack_of_another();
        let (targets, pieces) = (self.parts.targets(), self.parts.pieces());
        let Some(id) = self.trials.add_layer(&targets, &pieces) else {
            return;
        };
        self.choose_layer(Some(id), cx);
        self.name_layer(id, window, cx);
    }

    fn name_layer(&mut self, id: LayerId, window: &mut Window, cx: &mut Context<Self>) {
        // What the field gives the keyboard back to.
        window.focus(&self.stacking.focus, cx);
        self.stacking.naming = Some(id);
        cx.notify();
    }

    /// Asks for the name of the layer that is chosen. Whether there is one.
    pub(super) fn name_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let id = self.stacking.on;
        if let Some(id) = id {
            self.name_layer(id, window, cx);
        }
        id.is_some()
    }

    fn named(&mut self, id: LayerId, name: &str, cx: &mut Context<Self>) {
        // It is called what it was.
        if !name.is_empty() {
            self.trials.rename_layer(id, name);
            cx.notify();
        }
    }

    fn remove_layer(&mut self, id: LayerId, cx: &mut Context<Self>) {
        self.changing.is_judged = true;
        self.trials.remove_layer(&self.parts.targets(), id);
        if self.stacking.on == Some(id) {
            self.choose_layer(None, cx);
        }
        cx.notify();
    }

    fn turn_layer(&mut self, id: LayerId, cx: &mut Context<Self>) {
        let rows = &self.stacking.held.rows;
        if let Some(row) = rows.iter().find(|row| row.id == id) {
            self.changing.is_judged = true;
            let targets = self.parts.targets();
            self.trials.hide_layer(&targets, id, !row.is_hidden);
            cx.notify();
        }
    }

    /// Puts a layer at a place among the others, counted from the highest once it has left its own.
    fn put_layer(&mut self, id: LayerId, at: usize, cx: &mut Context<Self>) {
        let rows = self.stacking.held.rows.iter().map(|row| row.id);
        let others: Vec<LayerId> = rows.filter(|other| *other != id).collect();
        self.changing.is_judged = true;
        let over = others.get(at).copied();
        self.trials.move_layer(&self.parts.targets(), id, over);
        cx.notify();
    }

    /// A layer was dropped. Those that are on their way out are still in the list.
    fn drop_layer(&mut self, to: &RowMove, window: &mut Window, cx: &mut Context<Self>) {
        let drawn = self.stacking.drawn();
        let Some((held, _)) = drawn.iter().find(|(it, _)| key_of(it.row.id) == *to.row) else {
            return;
        };
        let id = held.row.id;
        let others = drawn.iter().filter(|(line, _)| line.row.id != id);
        let above = others.take(to.index).filter(|(_, it)| !it.is_gone());
        let at = above.count();
        self.put_layer(id, at, cx);
        window.focus(&self.stacking.focus, cx);
    }

    fn stack_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let pressed = &event.keystroke;
        let held = pressed.modifiers;
        if self.changing.is_typed(window, cx) {
            return;
        }
        let is_alt = held == Modifiers::alt();
        if held.modified() && !is_alt {
            return;
        }
        let on = self.stacking.on;
        let places = self.stacking.places();
        let at = places.iter().position(|place| *place == on);
        let at = at.unwrap_or_default();
        match (pressed.key.as_str(), on) {
            ("up" | "down", _) if is_alt => {
                let to = match pressed.key.as_str() {
                    "up" => at.checked_sub(1),
                    // The material is the last one.
                    _ => Some(at + 1).filter(|to| to + 1 < places.len()),
                };
                if let Some((id, to)) = on.zip(to) {
                    self.put_layer(id, to, cx);
                }
            }
            _ if is_alt => return,
            ("up", _) => self.choose_layer(places[at.saturating_sub(1)], cx),
            ("down", _) => self.choose_layer(places[(at + 1).min(places.len() - 1)], cx),
            ("delete", Some(id)) => self.remove_layer(id, cx),
            // On the material, it is for the part.
            ("h", Some(id)) => self.turn_layer(id, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Looks whether something of the layers is still on its way, once they were put on the model.
    pub(super) fn wait_for_layers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_waiting = self.card.as_ref().is_some_and(|card| card.is_waiting());
        if !is_waiting {
            if self.stacking.waits.take().is_some_and(|it| it.is_late) {
                cx.on_next_frame(window, |_, _, cx| cx.notify());
            }
        } else if self.stacking.waits.is_none() {
            let timer = cx.spawn(async move |view, cx| {
                cx.background_executor().timer(LATE).await;
                // The view may be closed.
                let _ = view.update(cx, |view, cx| {
                    if let Some(waits) = &mut view.stacking.waits {
                        waits.is_late = true;
                        cx.notify();
                    }
                });
            });
            self.stacking.waits = Some(Waits {
                is_late: false,
                _timer: timer,
            });
        }
    }

    /// The layers of what is chosen, then its material, which is called `what`. `beside` stands at
    /// the end of the row of the material.
    pub(super) fn stack(
        &mut self,
        what: SharedString,
        beside: Option<Button>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let has_keys = self.stacking.focus.is_focused(window) && window.last_input_was_keyboard();
        let moved = cx.weak_entity();
        let mut layers = Reorderable::new("layers").on_move_row(move |to, window, cx| {
            // The view may be closed.
            let _ = moved.update(cx, |view, cx| view.drop_layer(to, window, cx));
        });
        for (line, placement) in self.stacking.drawn() {
            let id = line.row.id;
            let row = self.layer_row(&line.row, placement.is_gone(), has_keys, window, cx);
            let row = div().w_full().pb(px(GAP)).child(row);
            let item = Item::new(("layer-item", id.get()), placement, row);
            layers = layers.row(key_of(id), item);
        }
        let is_on = self.stacking.on.is_none();
        let under = self.stacking.held.under.clone();
        let mark = self.swatch("layer-material", &under, window, cx);
        let mut material = TreeRow::new("layer-material", what)
            .leading(mark)
            .selected(is_on)
            .on_click(cx.listener(|view, _, _, cx| view.choose_layer(None, cx)));
        if let Some(beside) = beside {
            material = material.trailing(apart("layer-everywhere", beside));
        }
        let material = ringed("material-ring", is_on && has_keys, material, window, cx);
        let rows = div()
            .id("layer-stack")
            .track_focus(&self.stacking.focus)
            .flex()
            .flex_col()
            .on_key_down(cx.listener(Self::stack_key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, _, _, _| view.stacking.is_pressed = true),
            )
            .child(layers)
            .child(material);
        div()
            .relative()
            .flex()
            .flex_col()
            .pb(px(8.0))
            .child(self.stack_head(window, cx))
            .child(rows)
            .child(end_of_drag(cx))
    }

    /// What adds a layer, and what the rows do not say.
    fn stack_head(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let stack = &self.stacking.held;
        let tip = match stack.is_full {
            true => format!("{MOST_LAYERS} layers at most on a part"),
            false => "Add a layer (N)".to_owned(),
        };
        let add = Button::quiet("layer-add", "Layer")
            .leading(Icon::Plus)
            .disabled(stack.is_full)
            .tooltip(tip)
            .on_click(cx.listener(|view, _, window, cx| view.add_layer(window, cx)));
        let note = match (stack.left_out, stack.others) {
            (0, 0) => None,
            (0, others) => Some(format!("{others} more on some parts")),
            (1, _) => Some("The lowest is not drawn".to_owned()),
            (many, _) => Some(format!("The {many} lowest are not drawn")),
        };
        let is_noted = note.is_some();
        if let Some(note) = note {
            self.stacking.note = note.into();
        }
        let noted = fade("layer-note-there", is_noted, HOVER, window, cx);
        let note = (noted > 0.0).then(|| {
            div()
                .flex_1()
                .min_w_0()
                .pr(px(8.0))
                .opacity(noted)
                .text_size(px(11.5))
                .text_color(palette(cx).mute)
                .child(CutText::new("layer-note", self.stacking.note.clone()))
        });
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(ADD))
            .child(add)
            .children(note)
    }

    fn layer_row(
        &mut self,
        row: &Row,
        is_gone: bool,
        has_keys: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = palette(cx);
        let id = row.id;
        let number = id.get();
        let is_on = self.stacking.on == Some(id) && !is_gone;
        let is_near = is_on || self.stacking.hovered == Some(id);
        let is_named = self.stacking.naming == Some(id) && !is_gone;
        let mark = self.swatch(&format!("layer-{number}"), &row.swatch, window, cx);

        // What is only pointed at in the textures is waited for on the layer that tries it.
        let is_late = self.stacking.waits.as_ref().is_some_and(|it| it.is_late);
        let is_waited = is_late && row.is_slow && (is_on || !self.trials.is_trying());
        let waits = fade(("layer-waits", number), is_waited, PANEL, window, cx);
        let waits = (waits > 0.0).then(|| {
            let ring = ProgressRing::unknown(("layer-ring", number)).size(px(11.0));
            div()
                .flex_none()
                .opacity(waits)
                .child(ring.label("Getting the layer ready"))
        });
        let strength = row.strength.map(|strength| {
            div()
                .flex_none()
                .whitespace_nowrap()
                .text_size(px(11.5))
                .text_color(colors.mute)
                .child(format!("{:.0}%", hundredths(strength)))
        });
        let near = fade(("layer-near", number), is_near, HOVER, window, cx);
        let remove = (near > 0.0).then(|| {
            let button = Button::icon(("layer-remove", number), Icon::Close, "Remove (Delete)")
                .on_click(cx.listener(move |view, _, _, cx| view.remove_layer(id, cx)));
            div()
                .flex_none()
                .w(px(ACTION * near))
                .opacity(near)
                .flex()
                .items_center()
                .justify_center()
                .child(button)
        });
        let trailing = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .children(waits)
            .children(strength)
            .children(remove);
        let see = eye(("layer-eye", number), row.is_hidden, " (H)")
            .on_click(cx.listener(move |view, _, _, cx| view.turn_layer(id, cx)));

        let (naming, keeping) = (cx.weak_entity(), cx.weak_entity());
        let rename = Rename::new(
            is_named,
            move |is_typed, window, cx| {
                // The view may be closed.
                let _ = naming.update(cx, |view, cx| match is_typed {
                    true => {
                        view.choose_layer(Some(id), cx);
                        view.name_layer(id, window, cx);
                    }
                    false => {
                        view.stacking.naming.take_if(|it| *it == id);
                        cx.notify();
                    }
                });
            },
            move |name, _, cx| {
                let _ = keeping.update(cx, |view, cx| view.named(id, &name, cx));
                Ok(())
            },
        );
        let line = TreeRow::new(("layer", number), row.name.clone())
            .leading(mark)
            .selected(is_on)
            .faint(row.is_hidden)
            .trailing(apart(("layer-does", number), trailing))
            .actions(apart(("layer-sees", number), see), true)
            .rename(rename)
            .on_click(cx.listener(move |view, _, _, cx| view.choose_layer(Some(id), cx)));
        let ring = ("layer-focus", number);
        let line = ringed(ring, is_on && has_keys && !is_named, line, window, cx);
        div()
            .id(("layer-around", number))
            .w_full()
            .on_hover(cx.listener(move |view, is_there, _, cx| {
                let hovered = &mut view.stacking.hovered;
                if *is_there {
                    *hovered = Some(id);
                } else {
                    hovered.take_if(|it| *it == id);
                }
                cx.notify();
            }))
            .child(line)
            .into_any_element()
    }

    /// The colour or the texture that stands for a layer, or the place of one.
    fn swatch(
        &mut self,
        id: &str,
        swatch: &Swatch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = palette(cx);
        let colour = match (swatch.tint, &swatch.texture) {
            (Some(tint), _) => colour_of(tint),
            (None, Some(texture)) => return self.little(id, texture, SWATCH, window, cx),
            (None, None) => colors.card2,
        };
        div()
            .flex_none()
            .size(px(SWATCH))
            .rounded(px(4.0))
            .bg(colour)
            .border_1()
            .border_color(colors.line2)
            .into_any_element()
    }

    /// The button came up, wherever it did: the list keeps the keyboard of a drag for itself.
    fn let_go_of_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !mem::take(&mut self.stacking.is_pressed) {
            return;
        }
        let view = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let _ = view.update(cx, |view, cx| {
                // Two clicks ask for a name, whose field has it.
                if view.stacking.naming.is_none() {
                    window.focus(&view.stacking.focus, cx);
                }
            });
        });
    }
}

/// What tells a layer from the others in the list.
fn key_of(id: LayerId) -> String {
    id.get().to_string()
}

/// What is done on it is not done on its row: it is neither chosen nor dragged.
fn apart(id: impl Into<ElementId>, content: impl IntoElement) -> impl IntoElement {
    div()
        .id(id)
        .flex_none()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(content)
}

/// A row, with a frame while the keys are on it.
fn ringed(
    id: impl Into<ElementId>,
    is_on: bool,
    row: TreeRow,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let ring = fade(id, is_on, HOVER, window, cx);
    let colors = palette(cx);
    div()
        .relative()
        .w_full()
        .child(row)
        .children((ring > 0.0).then(|| {
            let frame = div().absolute().inset_0().rounded(radius::ROW);
            frame.border_2().border_color(colors.text.opacity(ring))
        }))
}

/// Hears the button that comes up anywhere, over what a drag puts on the window too.
fn end_of_drag(cx: &Context<ModelView>) -> impl IntoElement + use<> {
    let view = cx.weak_entity();
    let end = canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    // The view may be closed.
                    let _ = view.update(cx, |view, cx| view.let_go_of_layer(window, cx));
                }
            });
        },
    );
    end.absolute().size_0()
}
