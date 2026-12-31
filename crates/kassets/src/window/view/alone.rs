//! What is chosen, seen alone: the rest of the model is not drawn, nor its points. It is a way of
//! looking, never a change: nothing is hidden in the trial, nothing is to be kept.

use std::collections::HashSet;
use std::sync::Arc;

use gpui_design_system::motion::HOVER;
use gpui_design_system::{Button, CutText, Toast, fade, palette, space, toast};
use gpui_kit::{
    Context, Div, InteractiveElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};
use kassets_core::changes::{Looks, Target};
use kassets_render::PieceKey;

use super::{ModelView, moment};
use crate::window::said::floating;

/// The longest a name is on the line over the picture.
const NAME: f32 = 220.0;

pub(super) struct Alone {
    /// What is seen, by the places of its rows: found again when the model is read again.
    targets: Vec<Target>,
    rows: Vec<usize>,
    /// What was chosen before.
    chosen: Vec<Target>,
    /// The looks of the model, and what is drawn of them.
    looks: Option<(Arc<Looks>, Arc<Looks>)>,
    /// What the line says, still read while it goes away.
    name: SharedString,
}

/// What is seen alone, while it is.
#[derive(Default)]
pub(super) struct Lonely {
    alone: Option<Alone>,
    name: SharedString,
}

impl Lonely {
    pub(super) fn is_on(&self) -> bool {
        self.alone.is_some()
    }

    /// Whether a row is seen: all are, but when something is alone.
    pub(super) fn sees(&self, row: usize, is_in: impl Fn(usize, usize) -> bool) -> bool {
        let Some(alone) = &self.alone else {
            return true;
        };
        alone.rows.iter().any(|of| is_in(row, *of))
    }

    /// For another model, or another tab: nothing is said.
    pub(super) fn leave(&mut self) {
        self.alone = None;
    }
}

impl ModelView {
    /// Whether what is chosen can be seen alone: anything but the whole model.
    pub(super) fn can_be_alone(&self) -> bool {
        let targets = self.parts.targets();
        self.shown.is_some()
            && !self.parts.chosen().is_empty()
            && !targets.contains(&Target::Model)
            && !self.guesting.is_on()
    }

    /// Whether what is chosen is what is alone already.
    fn is_alone_chosen(&self) -> bool {
        let alone = self.lonely.alone.as_ref();
        alone.is_some_and(|alone| alone.rows == self.parts.chosen())
    }

    /// The key: what is chosen alone, or back to the whole model when it is so already.
    pub(super) fn turn_alone(&mut self, cx: &mut Context<Self>) -> bool {
        match self.lonely.is_on() && (self.is_alone_chosen() || self.parts.chosen().is_empty()) {
            true => self.leave_alone(cx),
            false if self.can_be_alone() => self.see_alone(cx),
            false => return false,
        }
        true
    }

    /// Shows what is chosen and nothing else. The camera comes near enough for it, from the same
    /// side. What was chosen and where the camera was before are those that come back.
    pub(super) fn see_alone(&mut self, cx: &mut Context<Self>) {
        if !self.can_be_alone() {
            return;
        }
        let tree = self.parts.tree().clone();
        let rows = self.parts.chosen().to_vec();
        let targets: Vec<Target> = (rows.iter())
            .filter_map(|row| Some(tree.get(*row)?.target.clone()))
            .collect();
        let chosen = match &self.lonely.alone {
            Some(alone) => alone.chosen.clone(),
            None => targets.clone(),
        };
        let name = match &rows[..] {
            [one] => tree.get(*one).map(|part| part.name.clone()),
            _ => None,
        };
        let name = name.unwrap_or_else(|| format!("{} parts", rows.len()).into());
        self.lonely.alone = Some(Alone {
            targets,
            rows,
            chosen,
            looks: None,
            name,
        });
        let bounds = self.alone_bounds();
        self.pose.look_alone(bounds, moment(cx));
        cx.notify();
    }

    /// The whole model again, as it was looked at, with what was chosen then.
    pub(super) fn leave_alone(&mut self, cx: &mut Context<Self>) {
        let Some(alone) = self.lonely.alone.take() else {
            return;
        };
        let places = self.parts.tree().places();
        let mut seen = HashSet::new();
        let rows = alone.chosen.iter().filter_map(|target| places.get(target));
        let mut rows: Vec<usize> = rows.copied().filter(|row| seen.insert(*row)).collect();
        // They are chosen from the last one.
        rows.reverse();
        match rows.is_empty() {
            true => self.parts.clear(),
            false => self.parts.choose_all(&rows),
        }
        self.chose_by_hand(cx);
        self.pose.leave_alone(moment(cx));
        // The camera that comes back may have stepped back for pieces that are together since.
        self.frame_pieces(cx);
        cx.notify();
    }

    /// The model was read again: what is alone is found by its names. When none of it is there any
    /// more, the whole model comes back, and it is said.
    pub(super) fn follow_alone(&mut self, cx: &mut Context<Self>) {
        let Some(alone) = &mut self.lonely.alone else {
            return;
        };
        let tree = self.parts.tree();
        let places = tree.places();
        let found: Vec<(Target, usize)> = (alone.targets.iter())
            .filter_map(|target| {
                if let Some(row) = places.get(target) {
                    return Some((target.clone(), *row));
                }
                let row = tree.piece_of(target)?;
                Some((tree.get(row)?.target.clone(), row))
            })
            .collect();
        if found.is_empty() {
            let name = alone.name.clone();
            self.leave_alone(cx);
            let said = Toast::notice(format!("{name} is not there any more"));
            toast(said.detail("The whole model is seen again."), cx);
            return;
        }
        let (targets, rows): (Vec<Target>, Vec<usize>) = found.into_iter().unzip();
        (alone.targets, alone.rows) = (targets, rows);
        alone.looks = None;
        let bounds = self.alone_bounds();
        self.pose.alone_in(bounds);
    }

    /// The pieces that are seen: those of what is alone, with all it holds. A zone has its object.
    fn alone_pieces(&self) -> HashSet<PieceKey> {
        let Some(alone) = &self.lonely.alone else {
            return HashSet::new();
        };
        let tree = self.parts.tree();
        let pieces = alone.rows.iter().flat_map(|row| tree.pieces(*row));
        let pieces: HashSet<PieceKey> = pieces.collect();
        let under = pieces.iter().filter_map(|piece| tree.under_zone(*piece));
        let under: Vec<PieceKey> = under.collect();
        pieces.into_iter().chain(under).collect()
    }

    /// Where the picture shows it: a movement may have moved it, or its pieces are away from each other.
    pub(super) fn alone_bounds(&self) -> Option<kassets_core::model::Bounds> {
        if let Some((prepared, apart)) = self.pieces_framed() {
            return prepared.bounds_apart_of(&self.alone_pieces(), apart);
        }
        let shown = self.shown.as_ref()?;
        let moved =
            |part: usize| (self.card.as_ref()).and_then(|card| card.moved(shown.id(), part));
        (*shown.ready)
            .as_ref()
            .bounds_moved(&self.alone_pieces(), moved)
    }

    /// What is alone is framed where the picture shows it now, which a movement may change.
    pub(super) fn frame_alone_now(&mut self) {
        if self.lonely.is_on() {
            let bounds = self.alone_bounds();
            self.pose.alone_in(bounds);
        }
    }

    /// What is drawn of these looks: all of them, or what is alone. The same ones while nothing
    /// changes, for the card to dress the model once.
    pub(super) fn seen_alone(&mut self, looks: Arc<Looks>) -> Arc<Looks> {
        let is_made = (self.lonely.alone.as_ref())
            .and_then(|alone| alone.looks.as_ref())
            .filter(|(from, _)| Arc::ptr_eq(from, &looks))
            .map(|(_, made)| made.clone());
        if let Some(made) = is_made {
            return made;
        }
        if !self.lonely.is_on() {
            return looks;
        }
        let seen = self.alone_pieces();
        let all = self.parts.tree().pieces(0);
        let made = Arc::new(looks.only(all, |piece| seen.contains(&piece)));
        if let Some(alone) = &mut self.lonely.alone {
            alone.looks = Some((looks, made.clone()));
        }
        made
    }

    /// The line over the picture: what is alone, and the whole model to go back to.
    pub(super) fn alone_line(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let shown = fade("alone-there", self.lonely.is_on(), HOVER, window, cx);
        if shown <= 0.0 {
            return None;
        }
        if let Some(alone) = &self.lonely.alone {
            self.lonely.name = alone.name.clone();
        }
        let name = self.lonely.name.clone();
        let said = div()
            .id("alone-said")
            .role(Role::Label)
            .aria_label(format!("{name} alone"))
            .flex()
            .items_center()
            .min_w_0()
            .pl(px(8.0))
            .gap(px(4.0))
            .text_color(palette(cx).mute)
            .child(
                div()
                    .min_w_0()
                    .max_w(px(NAME))
                    .child(CutText::new("alone-name", name)),
            )
            .child(div().flex_none().child("alone"))
            .test_support();
        let back = Button::quiet("alone-back", "Whole model")
            .tooltip("Back to the whole model (Escape)")
            .on_click(cx.listener(|view, _, _, cx| view.leave_alone(cx)));
        // What is done on it is not done on the picture.
        let card = floating(cx)
            .p(px(3.0))
            .gap(px(4.0))
            .items_center()
            .occlude()
            .child(said)
            .child(back);
        let line = div()
            .absolute()
            .top(space::MD)
            .left(space::MD)
            .right(space::MD)
            .flex()
            .justify_center();
        Some(line.opacity(shown).child(card))
    }
}
