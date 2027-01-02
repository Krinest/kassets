//! The pieces that are chosen, which a gesture of the mode `Place` takes together. The last one leads: the
//! keys, the ring and the numbers of the panel are of it, and the others go with it.

use std::collections::HashSet;
use std::sync::Arc;

use gpui_kit::Context;
use kassets_core::by_hand::{Does, Piece};
use kassets_core::solids::grouped;

use super::super::ModelView;
use super::{does, stood};
use crate::window::choice::How;

/// What is chosen, for a hand. It is found once for the same rows, in the same places.
pub struct Chosen {
    /// The reading that the parts are of, by its number.
    pub(super) read: u64,
    rows: Vec<usize>,
    pub(super) there: Arc<[Piece]>,
    /// The parts that a hand can move, with their keys, the one that leads first. None is inside another.
    pub(super) pieces: Vec<(usize, String)>,
    /// Those of them that are not there: a hand took them away.
    pub(super) gone: Vec<(usize, String)>,
    /// The parts that a hand cannot move, and that are inside none of these.
    fixed: Vec<usize>,
    /// The text says something of one of them.
    pub(super) is_by_hand: bool,
    /// The keys of those of the script that the text says something of.
    pub(super) of_script: Vec<String>,
}

impl Chosen {
    pub(super) fn has(&self, key: &str) -> bool {
        self.pieces.iter().any(|(_, it)| it == key)
    }

    /// The keys of those that go with this one.
    pub(super) fn beside(&self, key: &str) -> Vec<String> {
        let keys = self.pieces.iter().map(|(_, it)| it);
        keys.filter(|it| *it != key).cloned().collect()
    }
}

impl ModelView {
    /// What is chosen, for a hand. None while the places are not known.
    pub(super) fn chosen_to_place(&mut self) -> Option<Arc<Chosen>> {
        let read = self.shown.as_ref()?.read_id();
        let there = self.by_hand.there.clone()?;
        let known = self.by_hand.chosen.as_ref().filter(|known| {
            let is_there = Arc::ptr_eq(&known.there, &there);
            known.read == read && is_there && known.rows == self.parts.chosen()
        });
        if let Some(known) = known {
            return Some(known.clone());
        }
        let placer = self.placer()?;
        let model = &self.shown.as_ref()?.read.as_ref()?.model;
        let rows = self.parts.chosen().to_vec();
        let mut seen = HashSet::new();
        // The last one leads. A part and its material are one.
        let parts = rows.iter().rev();
        let parts = parts.filter_map(|row| self.parts.tree().object_of(*row));
        let parts = parts.filter(|part| seen.insert(*part));
        let (all, fixed): (Vec<usize>, Vec<usize>) =
            parts.partition(|part| placer.before(*part).is_some());
        let movable: HashSet<usize> = all.iter().copied().collect();
        // It goes with what it is inside of.
        let is_apart = |part: &usize| {
            let holder = |part: usize| model.parts.get(part).and_then(|it| it.parent);
            let mut holders = std::iter::successors(holder(*part), |part| holder(*part));
            !holders.any(|holder| movable.contains(&holder))
        };
        let pieces = all.into_iter().filter(is_apart);
        let pieces = pieces.map(|part| (part, model.part_path(part)));
        let is_there = |(_, key): &(usize, String)| stood(&placer, &there, key).is_some();
        let (pieces, gone): (Vec<_>, Vec<_>) = pieces.partition(is_there);
        let by_hand = pieces.iter().chain(&gone);
        let by_hand = by_hand.filter(|(_, key)| does(&there, key).is_some());
        let by_hand: Vec<&(usize, String)> = by_hand.collect();
        let of_script = by_hand.iter().filter(|(part, _)| {
            let before = placer.before(*part);
            before.is_some_and(|before| !before.is_added)
        });
        let chosen = Arc::new(Chosen {
            read,
            rows,
            is_by_hand: !by_hand.is_empty(),
            of_script: of_script.map(|(_, key)| key.clone()).collect(),
            fixed: fixed.into_iter().filter(is_apart).collect(),
            there,
            pieces,
            gone,
        });
        self.by_hand.chosen = Some(chosen.clone());
        Some(chosen)
    }

    /// The pieces that a hand put down, and that the places do not have any more, are not chosen: nothing gives
    /// them, though the model has them until the script runs again. They are those that the text `from` adds.
    pub(super) fn let_go_of_unplaced(
        &mut self,
        from: &[Piece],
        to: &[Piece],
        cx: &mut Context<Self>,
    ) {
        let Some(read) = self.shown.as_ref().and_then(|shown| shown.read.as_ref()) else {
            return;
        };
        let tree = self.parts.tree();
        let rows = self.parts.chosen().iter().copied();
        let unplaced = rows.filter(|row| {
            let Some(part) = tree.object_of(*row) else {
                return false;
            };
            let key = read.model.part_path(part);
            let is_added = matches!(does(from, &key), Some(Does::Adds(_)));
            is_added && does(to, &key).is_none()
        });
        let unplaced: Vec<usize> = unplaced.collect();
        if unplaced.is_empty() {
            return;
        }
        for row in unplaced {
            self.parts.choose(row, How::Also);
        }
        self.chose(cx);
    }

    /// Whether a part is chosen, that a hand can move or not.
    pub(super) fn has_part_chosen(&self) -> bool {
        let tree = self.parts.tree();
        let mut rows = self.parts.chosen().iter();
        rows.any(|row| tree.object_of(*row).is_some())
    }

    /// The piece that leads those that are chosen, with its key. One that was taken away when none of them is
    /// there.
    pub(super) fn chosen_piece(&mut self) -> Option<(usize, String)> {
        let chosen = self.chosen_to_place()?;
        chosen.pieces.first().or(chosen.gone.first()).cloned()
    }

    /// Why what is chosen stays where it is, for one of the parts that a hand cannot move, and how many others
    /// do. None when there is no such part.
    pub(super) fn why_stays(&mut self) -> Option<String> {
        let (chosen, placer) = (self.chosen_to_place()?, self.placer()?);
        let (first, others) = chosen.fixed.split_first()?;
        let why = self.why_fixed(&placer, *first);
        Some(match others.len() {
            0 => why,
            1 => format!("{why}. Another one stays too"),
            many => format!("{why}. {} others stay too", grouped(many as u64)),
        })
    }

    /// Ctrl and a click on a piece: it is chosen with the others, or no longer.
    pub(super) fn choose_piece_also(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(row) = self.parts.tree().piece(key) {
            self.parts.choose(row, How::Also);
            self.parts.reveal();
            self.chose_by_hand(cx);
        }
    }

    /// Chooses these pieces, the first of which leads. Whether they are all in the model.
    pub(super) fn choose_these(&mut self, keys: &[String], cx: &mut Context<Self>) -> bool {
        let tree = self.parts.tree();
        let rows = keys.iter().map(|key| tree.piece(key));
        let Some(rows) = rows.collect::<Option<Vec<usize>>>() else {
            return false;
        };
        match keys {
            [key] => self.choose_piece(key, cx),
            _ => {
                self.parts.choose_all(&rows);
                self.chose_by_hand(cx);
            }
        }
        true
    }
}
