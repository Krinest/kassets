//! What the panel has of the places given by hand: the numbers of the piece that is chosen, or of the one
//! that leads several, those that were taken away, and what saves them all or gives them up.

use std::collections::BTreeSet;

use gpui_design_system::motion::HOVER;
use gpui_design_system::{
    Button, Icon, NumberChange, NumberField, Toast, Type, fade, palette, space, toast,
};
use gpui_kit::{
    App, Context, Div, FocusHandle, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};
use kassets_core::by_hand::carrying::around;
use kassets_core::by_hand::standing::Placer;
use kassets_core::by_hand::writing::to_millimetre;
use kassets_core::by_hand::{Does, Piece};
use kassets_core::solids::{FARTHEST, grouped};

use super::super::ModelView;
use super::super::script::{NOT_SAVED, Save};
use super::super::sections::{Drawn, Section};
use super::super::setting::{LABEL, SIDE};
use super::{ByHand, Stood, does, name_of, stood};
use crate::window::parts::last_step;
use crate::window::said::MOST_LINES;

/// The height of a line of the panel.
const LINE: f32 = 32.0;

/// What a number of a piece is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
    Turn,
}

const AXES: [(Axis, &str); 4] = [
    (Axis::X, "X"),
    (Axis::Y, "Y"),
    (Axis::Z, "Z"),
    (Axis::Turn, "Turn"),
];

impl Axis {
    /// The key of its field.
    fn id(self) -> &'static str {
        match self {
            Self::X => "place-x",
            Self::Y => "place-y",
            Self::Z => "place-z",
            Self::Turn => "place-turn",
        }
    }

    fn of(self, (at, turn): Stood) -> f64 {
        match self {
            Self::X => at[0],
            Self::Y => at[1],
            Self::Z => at[2],
            Self::Turn => turn,
        }
    }
}

impl ByHand {
    pub fn has_keys(&self, window: &Window, cx: &App) -> bool {
        let mut focuses = self.focuses.iter().chain(self.buttons.values());
        focuses.any(|focus| focus.contains_focused(window, cx))
    }

    /// Whether the keyboard writes in one of the numbers.
    pub fn is_typed(&self, window: &Window, cx: &App) -> bool {
        // The context of every field of GPUI Kit.
        let is_field = || window.context_stack().iter().any(|it| it.contains("Input"));
        self.has_keys(window, cx) && is_field()
    }
}

/// How many pieces two texts do not say the same of.
fn differing(one: &[Piece], other: &[Piece]) -> usize {
    let keys = one.iter().chain(other).map(|piece| &*piece.key);
    let keys: BTreeSet<&str> = keys.collect();
    let said = |pieces: &[Piece], key: &str| {
        let piece = pieces.iter().find(|it| it.key == key);
        piece.map(|it| (it.does.clone(), it.meant.clone()))
    };
    let is_other = |key: &&str| said(one, key) != said(other, key);
    keys.into_iter().filter(is_other).count()
}

fn pieces(count: usize) -> String {
    match count {
        1 => "1 piece".to_owned(),
        many => format!("{} pieces", grouped(many as u64)),
    }
}

/// What is known of a piece, or of all of them, over what can be done.
fn note(id: &'static str, words: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    let words = words.into();
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(words.clone())
        .px(px(SIDE))
        .pb(px(6.0))
        .text_size(px(11.5))
        .line_height(px(16.0))
        .text_color(palette(cx).mute)
        .child(words)
        .test_support()
}

impl ModelView {
    /// `Place`, for what is chosen: where the piece is, and how it is turned. Of several, these are the numbers
    /// of the one that leads, and what is written there moves them all. It is there in the mode, and for a
    /// piece that a hand placed already.
    pub(in crate::window::view) fn place_section(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Drawn> {
        if !self.can_place() {
            return None;
        }
        let there = self.by_hand.there.clone()?;
        // A piece that no hand placed has nothing here, and what places it is not to be made to know it: a hand
        // on a setting makes many models.
        if !self.by_hand.is_on && there.is_empty() {
            return None;
        }
        let chosen = self.chosen_to_place()?;
        if !(self.by_hand.is_on || chosen.is_by_hand) {
            return None;
        }
        let (part, key) = self.chosen_piece()?;
        let placer = self.placer()?;
        let is_added = placer.before(part)?.is_added;
        let origin = match chosen.pieces.len() {
            0 | 1 => self.said_of(part, is_added),
            2 => format!("{} and 1 other.", last_step(&key)),
            many => format!(
                "{} and {} others.",
                last_step(&key),
                grouped(many as u64 - 1)
            ),
        };
        let mut body = div()
            .track_focus(&self.by_hand.focuses[0])
            .flex()
            .flex_col()
            .pb(px(6.0));
        match self.stood_now(&placer, &key) {
            Some(stood) => {
                body = body.child(note("place-origin", origin, cx));
                for axis in AXES {
                    body = body.child(self.place_field(axis, &key, stood, cx));
                }
                // One that only has settings of its own did not move.
                let is_moved = |key: &String| {
                    let does = does(&chosen.there, key);
                    matches!(does, Some(Does::Moves(it)) if it.at.is_some() || it.turn != 0.0)
                };
                if chosen.of_script.iter().any(is_moved) {
                    let script = self.script_name();
                    let what = match chosen.pieces.len() {
                        1 => "piece",
                        _ => "pieces",
                    };
                    let what = format!("Only the {what} moved: {script} does not follow.");
                    body = body.child(div().pt(px(4.0)).child(note("place-alone", what, cx)));
                }
                let away = Button::secondary("place-away", "Take away")
                    .tooltip(match chosen.pieces.len() {
                        1 => "It is not there any more (Delete)",
                        _ => "They are not there any more (Delete)",
                    })
                    .on_click(cx.listener(|view, _, _, cx| view.take_chosen_away(cx)));
                body = body.child(acts(away));
            }
            None => {
                let what = match chosen.gone.len() {
                    1 => "Taken away by hand. The script still gives it.",
                    _ => "Taken away by hand. The script still gives them.",
                };
                let gone = chosen.gone.iter().map(|(_, key)| key.clone());
                let stop = self.by_hand.button("place-back", cx);
                let back = put_back("place-back".into(), gone.collect(), &stop, cx);
                body = body.child(note("place-gone", what, cx)).child(acts(back));
            }
        }
        let dot = fade("place-dot-there", chosen.is_by_hand, HOVER, window, cx);
        let stop = self.by_hand.button("place-as-script", cx);
        let as_script = (!chosen.of_script.is_empty()).then(|| {
            let button = Button::icon(
                "place-as-script",
                Icon::Lucide("undo-2"),
                "As the script says",
            );
            let button = button.track_focus(&stop);
            let button = button.on_click(cx.listener(move |view, _, window, cx| {
                view.leave_pieces(&chosen.of_script, cx);
                // The button goes away: the keys are for the picture again.
                window.focus(&view.focus, cx);
            }));
            div().flex_none().child(button).into_any_element()
        });
        Some(Drawn {
            section: Section::Place,
            note: None,
            label: None,
            dot,
            beside: as_script,
            focus: self.sections.title(Section::Place, cx),
            body: body.into_any_element(),
        })
    }

    /// Where a piece is to be, whatever moves meanwhile: a hand that holds it is followed.
    fn stood_now(&self, placer: &Placer, key: &str) -> Option<Stood> {
        let held = self.by_hand.held.as_ref().map(|held| &held.pieces);
        stood(placer, held.or(self.by_hand.there.as_ref())?, key)
    }

    /// Where a piece comes from. One of a loop stays alone when it is moved.
    fn said_of(&self, part: usize, is_added: bool) -> String {
        let script = self.script_name();
        let Some(shown) = self.shown.as_ref().filter(|_| !is_added) else {
            return "Put down by hand.".to_owned();
        };
        let calls = shown.lines.of_part(part);
        // The first script that ran is the one of the model.
        let line = calls
            .flat_map(|calls| calls.iter())
            .find(|line| line.script == 0);
        let Some(line) = line.copied() else {
            return format!("Placed by {script}.");
        };
        let place = format!("{script}:{}", line.line);
        match shown.parts.placed_by(line, &shown.lines) {
            0 | 1 => format!("Placed by {place}."),
            many => format!(
                "One of {} that {place} places. The others stay.",
                grouped(many as u64)
            ),
        }
    }

    fn place_field(
        &self,
        (axis, name): (Axis, &'static str),
        key: &str,
        stood: Stood,
        cx: &mut Context<Self>,
    ) -> Div {
        let (view, key) = (cx.weak_entity(), key.to_owned());
        let is_turn = axis == Axis::Turn;
        let (most, step, decimals) = match is_turn {
            true => (180.0, 5.0, 1),
            false => (FARTHEST, 0.01, 3),
        };
        let field = NumberField::new(axis.id(), name, axis.of(stood))
            .min(-most)
            .max(most)
            .step(step)
            .decimals(decimals)
            .unit(if is_turn { "°" } else { "m" })
            .on_change(move |change, _, cx| {
                // The view may be closed.
                let _ = view.update(cx, |view, cx| view.number_says(&key, axis, change, cx));
            });
        named(axis.id(), name, field, cx)
    }

    /// A number of a piece is typed, or stepped through: all of that is one step of the history.
    fn number_says(&mut self, key: &str, axis: Axis, to: NumberChange, cx: &mut Context<Self>) {
        // The field may be of the piece before.
        let piece = self.chosen_piece().filter(|(_, chosen)| chosen == key);
        let stood = self
            .placer()
            .and_then(|placer| self.stood_now(&placer, key));
        let (Some((part, _)), Some((mut at, _))) = (piece, stood) else {
            return;
        };
        if !self.by_hand.is_on {
            self.turn_place(cx);
        }
        self.stop_playing(cx);
        self.stop_motion(cx);
        let goes_on = self.by_hand.stepped == Some(axis);
        self.by_hand.stepped = matches!(to, NumberChange::Changing(_)).then_some(axis);
        let to = to.value();
        let to = match axis {
            Axis::Turn => (None, Some(around(to))),
            _ => {
                at[axis as usize] = to;
                (Some(to_millimetre(at)), None)
            }
        };
        self.place_piece((part, key), to, (goes_on, false), cx);
    }

    /// `X` of a piece is stepped through, and the hand is still on it.
    #[cfg(test)]
    pub fn steps_x(&mut self, key: &str, to: f64, cx: &mut Context<Self>) {
        self.number_says(key, Axis::X, NumberChange::Changing(to), cx);
    }

    /// `Placed by hand`, for the whole model: how many pieces, and those that were taken away, which may have
    /// no row any more.
    pub(in crate::window::view) fn by_hand_section(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Option<Drawn> {
        let there = self.by_hand.there.clone()?;
        let has_some = !there.is_empty();
        if !(self.can_place() && (self.by_hand.is_on || has_some)) {
            return None;
        }
        let file = self.places_file().map(|file| name_of(&file));
        let what = match (there.len(), file) {
            (0, _) => "Nothing. Drag a piece, with Place on.".to_owned(),
            (count, Some(file)) => format!("{}, in {file}.", pieces(count)),
            (count, None) => format!("{}.", pieces(count)),
        };
        let gone = there
            .iter()
            .filter(|piece| matches!(piece.does, Does::TakesAway { .. }))
            .take(MOST_LINES)
            .enumerate();
        let gone = gone.map(|(rank, piece)| {
            let id = SharedString::from(format!("by-hand-back-{rank}"));
            let words = format!("{} taken away", last_step(&piece.key));
            let stop = self.by_hand.button(&id, cx);
            div()
                .flex()
                .items_center()
                .gap(space::SM)
                .min_h(px(LINE))
                .px(px(SIDE))
                .text_size(px(12.0))
                .child(div().flex_1().min_w_0().truncate().child(words))
                .child(put_back(id, vec![piece.key.clone()], &stop, cx))
        });
        let gone: Vec<Div> = gone.collect();
        let body = div()
            .flex()
            .flex_col()
            .pb(px(6.0))
            .child(note("by-hand-note", what, cx))
            .children(gone)
            .child(acts(self.put_here(cx)));
        Some(Drawn {
            section: Section::ByHand,
            note: None,
            label: None,
            dot: 0.0,
            beside: None,
            focus: self.sections.title(Section::ByHand, cx),
            body: body.into_any_element(),
        })
    }

    /// At the foot of the panel, while the places are not saved: how many pieces are not, and what saves them
    /// or gives them up. What there is to keep comes back after.
    pub(in crate::window::view) fn places_foot(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let file = self.places_file();
        let draft = file.as_ref().and_then(|file| self.draft_of(file));
        let is_there = draft.is_some();
        let is_disputed = draft.is_some_and(|draft| draft.is_disputed());
        let text = draft.map(|draft| draft.text.clone());
        let disk = file
            .as_ref()
            .and_then(|file| self.text_on_disk(file).cloned());
        if let (Some(text), Some(disk)) = (text, disk) {
            let both = (self.pieces_said(&text, 0), self.pieces_said(&disk, 1));
            if let (Some(now), Some(before)) = both {
                self.by_hand.unsaved = differing(&now, &before);
            }
        }
        let there = fade("places-unsaved-there", is_there, HOVER, window, cx);
        if there <= 0.0 {
            return None;
        }
        let count = pieces(self.by_hand.unsaved);
        let name = file.map(|file| name_of(&file)).unwrap_or_default();
        let line = || div().whitespace_nowrap().overflow_hidden().text_ellipsis();
        let said = div()
            .id("places-unsaved")
            .role(Role::Status)
            .aria_label(SharedString::from(format!("{NOT_SAVED}, {count}")))
            .flex_1()
            .min_w_0()
            .ml(px(2.0))
            .flex()
            .flex_col()
            .ui_text()
            .line_height(px(14.0))
            .child(line().text_size(px(12.0)).child(NOT_SAVED))
            .child(
                line()
                    .text_size(px(11.0))
                    .text_color(palette(cx).mute)
                    .child(count),
            )
            .test_support();
        let stop = self.by_hand.button("places-give-up", cx);
        let give_up = Button::secondary("places-give-up", "Give up")
            .track_focus(&stop)
            .tooltip("The places as they were saved. Ctrl Z takes it back")
            .disabled(!is_there)
            .on_click(cx.listener(|view, _, window, cx| {
                let file = view.places_file();
                if file.is_some_and(|file| view.give_up_places(&file, cx)) {
                    let said = Toast::notice("The places are those that were saved");
                    toast(said.detail("Ctrl Z takes it back."), cx);
                    window.focus(&view.focus, cx);
                }
            }));
        let what = match is_disputed {
            true => "Choose first which places stay".to_owned(),
            false => format!("Save {name} (Ctrl S)"),
        };
        let save = Button::primary("places-save", "Save")
            .tooltip(what)
            .disabled(!is_there || is_disputed)
            .on_click(cx.listener(|view, _, _, cx| {
                view.save_places(cx);
            }));
        // At the width of the panel by default, its words are whole only so near the buttons.
        let buttons = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(give_up)
            .child(save);
        let foot = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(2.0))
            .opacity(there)
            .child(said)
            .child(buttons);
        Some(foot)
    }

    /// `Save`, for the places of the model that is shown. Whether some are not saved.
    pub(in crate::window::view) fn save_places(&mut self, cx: &mut Context<Self>) -> bool {
        self.let_piece_go(cx);
        // What another tool wrote may have waited for that.
        self.join_places(cx);
        let Some(file) = self.places_file() else {
            return false;
        };
        let Some(draft) = self.draft_of(&file) else {
            return false;
        };
        // Which places stay is asked over the picture.
        if !draft.is_disputed() {
            cx.emit(Save(file));
        }
        true
    }
}

/// A field after its name, alone on its line: two of them would cut a number as `-12.345`.
pub(super) fn named(id: &str, name: &'static str, field: NumberField, cx: &App) -> Div {
    let room = div()
        .id(SharedString::from(format!("{id}-room")))
        .flex_1()
        .min_w_0()
        .child(field);
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(LINE))
        .px(px(SIDE))
        .child(
            div()
                .flex_none()
                .w(px(LABEL))
                .text_size(px(12.0))
                .text_color(palette(cx).mute)
                .child(name),
        )
        .child(room.test_support())
}

fn acts(button: impl IntoElement) -> Div {
    div()
        .flex()
        .px(px(SIDE))
        .pt(px(4.0))
        .pb(px(4.0))
        .child(button)
}

/// Gives pieces that were taken away back to their script.
fn put_back(
    id: SharedString,
    keys: Vec<String>,
    stop: &FocusHandle,
    cx: &mut Context<ModelView>,
) -> Button {
    let what = match keys.len() {
        1 => "Put it back",
        _ => "Put them back",
    };
    let button = Button::secondary(id, what).track_focus(stop);
    button.on_click(cx.listener(move |view, _, window, cx| {
        view.leave_pieces(&keys, cx);
        // The button goes away: the keys are for the picture again.
        window.focus(&view.focus, cx);
    }))
}
