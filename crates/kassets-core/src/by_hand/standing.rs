//! The places of a text put on a model that a script made already, without running it: only places
//! change, and they are those that a run would give, to the last bit.
//!
//! A run places each part in 64 bits from the root on, and a model holds what that rounds to: a place that
//! is counted from the model is another one in its last bits. So a run keeps where its parts
//! [stand](Stands), and both count with the functions that are here.

use std::collections::HashMap;
use std::mem;
use std::sync::Arc;

use glam::{DMat3, DVec3, Mat4};

use super::writing::{Gesture, to_millimetre};
use super::{Added, Does, Moved, Piece};
use crate::Model;
use crate::changes::PieceTried;
use crate::model::key;
use crate::solids::{Axis, Place, Refusal};

/// Where a part is, as a run counts it.
#[derive(Clone, Debug, PartialEq)]
pub struct Stand {
    /// In what holds it, and in the model: neither is a mirror.
    pub local: Place,
    pub world: Place,
    /// Whether its shapes, and all that it holds, are mirrored across X instead.
    pub mirrored: bool,
    /// Of a piece that a hand can move. None for any other part.
    pub given: Option<Box<Given>>,
}

/// Where a piece was before a hand put it anywhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Before {
    pub place: Place,
    /// A hand put it down: its place is the one that its model leaves it at.
    pub is_added: bool,
}

/// What the place of a piece is counted from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Given {
    pub before: Before,
    /// Where its model leaves its part: what the script does with it since is the rest of its place.
    pub left: Place,
    /// When something is tried on it, which comes over the hand: where its part was made, and where the
    /// one in its place is. See [`Place::instead`].
    pub remade: Option<[Place; 2]>,
}

/// Where all the parts of a model stand, and the text that they were placed with.
#[derive(Clone, Debug, Default)]
pub struct Stands {
    /// In the order of the model.
    pub parts: Vec<Stand>,
    pub pieces: Arc<[Piece]>,
    /// For each part, in the same order, whether it draws a rope.
    pub ropes: Vec<bool>,
}

impl Stand {
    /// That of a part whose script puts it at `place` in its holder.
    ///
    /// No part of a model is itself mirrored: many tools turn such an object inside out, and its
    /// picture would be reversed. The mirror goes down into the shapes.
    pub fn of(place: &Place, holder: Option<&Self>) -> Self {
        let local = match holder.is_some_and(|holder| holder.mirrored) {
            true => place.mirrored(Axis::X),
            false => *place,
        };
        let mirrored = local.is_mirrored();
        let local = match mirrored {
            true => Place::HERE.mirrored(Axis::X).inside(&local),
            false => local,
        };
        let stand = Self {
            local,
            world: local,
            mirrored,
            given: None,
        };
        match holder {
            Some(holder) => stand.held_by(holder),
            None => stand,
        }
    }

    /// The same part, in the same place of a holder that is there.
    fn held_by(self, holder: &Self) -> Self {
        Self {
            world: self.local.inside(&holder.world),
            ..self
        }
    }
}

/// Where a table of a text puts a piece that is at `given` without it. Without `at`, its pivot does not
/// move.
pub fn put_by_hand(given: &Place, at: Option<[f64; 3]>, turn: f64) -> Result<Place, Refusal> {
    given.put(at.unwrap_or(given.at()), turn)
}

/// Why the places of a text are not put on a model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotPut {
    /// It says more than places: a piece that is not in the model, or that is made with other settings. The
    /// script has to run.
    Runs,
    /// A place is out of reach.
    Refused(Refusal),
}

/// What a text changes in a model as it was made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Puts {
    /// The parts that are elsewhere, with all that they hold, in the order of the model.
    pub moved: Vec<Put>,
    /// Those that are not there any more, with all that they held, in the same order. They stay in the
    /// model, for the others to keep their indices: whoever shows it hides them.
    pub gone: Vec<usize>,
}

/// Where a part is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Put {
    pub part: usize,
    /// As [`Part::local`](crate::model::Part::local).
    pub local: Mat4,
    /// As [`Part::world`](crate::model::Part::world).
    pub world: Mat4,
}

impl Puts {
    /// Puts its places on the model, which is as it was made, and takes those that were there: a second
    /// time, the model is as it was, to the last bit.
    pub fn swap(&mut self, model: &mut Model) {
        for put in &mut self.moved {
            if let Some(part) = model.parts.get_mut(put.part) {
                mem::swap(&mut part.local, &mut put.local);
                mem::swap(&mut part.world, &mut put.world);
            }
        }
    }
}

/// Puts the places of a text on a model, as many times as a hand moves. It is made once for a model.
pub struct Placer {
    stands: Arc<Stands>,
    parents: Vec<Option<usize>>,
    /// What each part holds, in order.
    held: Vec<Vec<usize>>,
    /// By what holds each part and the step of its path there.
    steps: HashMap<(Option<usize>, String), usize>,
}

impl Placer {
    /// `stands` are those of the run that made the model. It may have its zones since.
    pub fn new(model: &Model, stands: Arc<Stands>) -> Self {
        let mut held = vec![Vec::new(); model.parts.len()];
        let mut steps = HashMap::new();
        for (at, part) in model.parts.iter().enumerate() {
            if let Some(parent) = part.parent {
                held[parent].push(at);
            }
            // The first one, as `Model::part_at`.
            let step = (part.parent, key(&part.name, part.rank));
            steps.entry(step).or_insert(at);
        }
        Self {
            stands,
            parents: model.parts.iter().map(|part| part.parent).collect(),
            held,
            steps,
        }
    }

    /// What a text changes in the model as it was made: `pieces` are all those that it says.
    pub fn put(&self, pieces: &[Piece]) -> Result<Puts, NotPut> {
        let was = by_key(&self.stands.pieces);
        let now = by_key(pieces);
        // One that is not there cannot come back.
        let is_gone = |does: Option<&&Does>| matches!(does, Some(Does::TakesAway { .. }));
        let mut all = was.iter();
        if all.any(|(key, does)| is_gone(Some(does)) && !is_gone(now.get(key))) {
            return Err(NotPut::Runs);
        }
        // Those that were put down are in the order of the text, after the others.
        let mut made = self.stands.pieces.iter();
        for piece in pieces {
            if let Does::Adds(added) = &piece.does
                && !made.any(|it| it.key == piece.key && is_made_as(&it.does, added))
            {
                return Err(NotPut::Runs);
            }
        }

        let mut puts = Puts::default();
        let away = was.keys().filter(|key| !now.contains_key(*key));
        for key in now.keys().chain(away) {
            let does = now.get(key).copied();
            if does == was.get(key).copied() {
                continue;
            }
            // One that is not there waits, and what is no piece stays: as in a run.
            let Some((part, stand, given)) = self.piece(key) else {
                continue;
            };
            // Of one that is not there any more, nothing is made.
            let is_away = matches!(does, Some(Does::TakesAway { .. }));
            if !is_away && made_with(does) != made_with(was.get(key).copied()) {
                return Err(NotPut::Runs);
            }
            let Before { place, is_added } = given.before;
            let place = match (does, is_added) {
                (Some(Does::Adds(added)), true) => put_by_hand(&place, added.at, added.turn),
                (Some(Does::Moves(moved)), false) => put_by_hand(&place, moved.at, moved.turn),
                (Some(Does::TakesAway { .. }), false) | (_, true) => {
                    self.each(part, |part| puts.gone.push(part));
                    continue;
                }
                (None | Some(Does::Adds(_)), false) => Ok(place),
            };
            let place = place.map_err(NotPut::Refused)?;
            let place = match &given.remade {
                Some([from, by]) => place.instead(from, by).ok_or(NotPut::Runs)?,
                None => place,
            };
            let new = Stand::of(&place, self.holder(part));
            // What no turn does, but to a piece that is flat: its shapes are others.
            if new.mirrored != stand.mirrored {
                return Err(NotPut::Runs);
            }
            self.follow(part, new, &mut puts.moved);
        }
        puts.moved.sort_unstable_by_key(|put| put.part);
        puts.gone.sort_unstable();
        Ok(puts)
    }

    /// What a text changes in the model as it was made, but for the pieces that it moves: they are where the
    /// script puts them, made with what the text keeps of their settings and their variant. None when the script
    /// has to run for the rest of it.
    pub fn by_script(&self, pieces: &[Piece]) -> Option<Puts> {
        // What is kept is in the model as it was made: without it, the script would have to run again.
        let home = |piece: &Piece| match &piece.does {
            Does::Moves(moved) if moved.with.is_empty() => None,
            Does::Moves(moved) => Some(Piece {
                does: Does::Moves(Moved {
                    at: None,
                    turn: 0.0,
                    ..moved.clone()
                }),
                ..piece.clone()
            }),
            Does::TakesAway { .. } | Does::Adds(_) => Some(piece.clone()),
        };
        let rest: Vec<Piece> = pieces.iter().filter_map(home).collect();
        self.put(&rest).ok()
    }

    /// The part of a piece that a hand can move, and where a text puts its pivot in what holds it, as `at`
    /// says it. None for what is not there, or is no such piece.
    pub fn at(&self, key: &str, pieces: &[Piece]) -> Option<(usize, [f64; 3])> {
        let (part, _, given) = self.piece(key)?;
        let does = pieces.iter().find(|it| it.key == key).map(|it| &it.does);
        let at = match does {
            Some(Does::Moves(moved)) => moved.at,
            Some(Does::Adds(added)) => added.at,
            Some(Does::TakesAway { .. }) | None => None,
        };
        Some((part, at.unwrap_or(given.before.place.at())))
    }

    /// What the text has to say of a piece for it to stay where it is seen, once what is tried on it is kept: a
    /// trial comes after the hand, and what is kept before it. `pieces` are those of the text without it. None
    /// when the piece stays there by itself.
    pub fn stays(&self, key: &str, pieces: &[Piece]) -> Option<Gesture> {
        let (_, _, given) = self.piece(key)?;
        let Before { place, is_added } = given.before;
        let [from, by] = given.remade.as_ref().filter(|[from, by]| from != by)?;
        let (at, turn, was) = match &pieces.iter().find(|it| it.key == key)?.does {
            Does::Moves(moved) => (moved.at, moved.turn, moved.was),
            Does::Adds(added) => (added.at, added.turn, None),
            Does::TakesAway { .. } => return None,
        };
        let seen = put_by_hand(&place, at, turn).ok()?.instead(from, by)?;
        let given = place.instead(from, by)?;
        let kept = put_by_hand(&given, at, turn).ok()?;
        let [before, seen, given, kept] =
            [place, seen, given, kept].map(|it| to_millimetre(it.at()));
        // One that the script moved since is still said to be.
        let is_followed = match was.map(to_millimetre) {
            Some(was) => was == before,
            None => at.is_none(),
        };
        let is_moved = seen != kept;
        // One that is only turned stays by itself as its root goes up, and its `was` is another one all the same.
        // That of a piece without a place comes with what is kept.
        let has_was = was.is_some() && (at.is_some() || turn != 0.0) && before != given;
        let was = (is_followed && !is_added && (is_moved || has_was)).then_some(given);
        (is_moved || was.is_some()).then(|| Gesture::Moves {
            at: is_moved.then_some(seen),
            turn: None,
            was,
        })
    }

    /// Where the script puts a piece with what is tried on it. None for what is not there, or is no piece of
    /// the script.
    pub fn given_with(&self, key: &str) -> Option<[f64; 3]> {
        let (_, _, given) = self.piece(key)?;
        let Before { place, is_added } = given.before;
        let place = match &given.remade {
            Some([from, by]) => place.instead(from, by)?,
            None => place,
        };
        (!is_added).then(|| to_millimetre(place.at()))
    }

    /// From a way in the model to the same one in `at` of a piece. None in a holder that is flat.
    pub fn way_back(&self, piece: usize) -> Option<DMat3> {
        let Some(holder) = self.holder(piece) else {
            return Some(DMat3::IDENTITY);
        };
        let back = holder.world.turn_back()?;
        // The text says it before the mirror goes down.
        let flip = match holder.mirrored {
            true => DVec3::new(-1.0, 1.0, 1.0),
            false => DVec3::ONE,
        };
        Some(DMat3::from_diagonal(flip) * back)
    }

    /// Where the pivot of a piece is in the model, when `at` says it so in the text.
    pub(super) fn pivot(&self, piece: usize, at: [f64; 3]) -> DVec3 {
        let [x, y, z] = at;
        match self.holder(piece) {
            None => DVec3::from_array(at),
            Some(holder) if holder.mirrored => holder.world.point(DVec3::new(-x, y, z)),
            Some(holder) => holder.world.point(DVec3::new(x, y, z)),
        }
    }

    /// What the place of a part is counted from. None for what is no piece that a hand can move.
    pub(super) fn given(&self, part: usize) -> Option<&Given> {
        self.stands.parts.get(part)?.given.as_deref()
    }

    /// A part and all that it holds.
    pub(super) fn each(&self, first: usize, mut see: impl FnMut(usize)) {
        let mut next = vec![first];
        while let Some(part) = next.pop() {
            see(part);
            next.extend(&self.held[part]);
        }
    }

    /// Where a piece that a hand can move was before a hand put it anywhere. None for any other part.
    pub fn before(&self, part: usize) -> Option<Before> {
        let given = self.stands.parts.get(part)?.given.as_deref()?;
        Some(given.before)
    }

    /// Whether a part draws a rope, which hangs.
    pub fn is_rope(&self, part: usize) -> bool {
        self.stands.ropes.get(part).copied().unwrap_or(false)
    }

    fn piece(&self, key: &str) -> Option<(usize, &Stand, &Given)> {
        let mut at = None;
        for step in key.split('/') {
            at = Some(*self.steps.get(&(at, step.to_owned()))?);
        }
        let part = at?;
        let stand = self.stands.parts.get(part)?;
        Some((part, stand, stand.given.as_deref()?))
    }

    fn holder(&self, part: usize) -> Option<&Stand> {
        self.stands.parts.get(self.parents[part]?)
    }

    /// Notes where a part is, and all that it holds with it.
    fn follow(&self, first: usize, stand: Stand, moved: &mut Vec<Put>) {
        let mut next = vec![(first, stand)];
        while let Some((part, stand)) = next.pop() {
            moved.push(Put {
                part,
                local: stand.local.matrix(),
                world: stand.world.matrix(),
            });
            next.extend(self.held[part].iter().map(|&inside| {
                let stand = match self.stands.parts.get(inside) {
                    Some(was) => was.clone().held_by(&stand),
                    // A zone, which came after the run: it is where the part that it is on is.
                    None => Stand {
                        local: Place::HERE,
                        ..stand.clone()
                    },
                };
                (inside, stand)
            }));
        }
    }
}

fn by_key(pieces: &[Piece]) -> HashMap<&str, &Does> {
    pieces.iter().map(|it| (&*it.key, &it.does)).collect()
}

/// What a text makes a piece of the script with. None when it leaves that to the script.
fn made_with(does: Option<&Does>) -> Option<&PieceTried> {
    match does {
        Some(Does::Moves(moved)) if !moved.with.is_empty() => Some(&moved.with),
        _ => None,
    }
}

/// Whether one more piece is there as it is asked for, but for its place.
fn is_made_as(was: &Does, now: &Added) -> bool {
    let Does::Adds(was) = was else {
        return false;
    };
    // Whole: a field that is added has to be judged to compile.
    let Added {
        model,
        at: _,
        turn: _,
        settings,
        variant,
        label,
        id,
    } = now;
    was.model == *model
        && was.settings == *settings
        && was.variant == *variant
        && was.label == *label
        && was.id == *id
}
