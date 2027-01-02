//! What a picture draws of a model: the pieces that are in sight, and those of one mesh and one look
//! together.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use kassets_core::glam::{Mat4, Vec3};

use crate::Prepared;
use crate::broken::Through;
use crate::parts::is_away;
use crate::prepared::{Look, LookKind};
use crate::scene::{Piece, Scene};

/// How much wider than the picture the pieces are looked for in: see [`is_away`].
const WIDER: f32 = 1.1;

/// Pieces that are drawn at once.
pub(crate) struct Run<'a> {
    /// The first of them: the others have its mesh, its material and its faces, or its material, its faces
    /// and its room.
    pub piece: &'a Piece,
    /// Their places among the numbers that are written for the picture.
    pub numbers: Range<u32>,
    /// For those that are each the only piece of their shape, one after the other in their room, their
    /// indexes there: they are drawn once, and their number says where the piece of each vertex is. None
    /// for those of one mesh, one for each number.
    pub indexes: Option<Range<u32>>,
}

/// Pieces drawn at once with those of other shapes are looked for in sight by groups of so many at most.
const GROUP: usize = 32;
/// Pieces out of sight between two of one group, or of two that follow each other, are drawn with them when
/// they have so many triangles at most: the card draws them in less time than another draw takes the processor.
const GAP: usize = 4096;

/// What a picture draws of the pieces that are solid or cut out, but for what is out of sight: it is the
/// same as long as nothing but the camera changes.
pub(crate) struct Groups {
    all: Vec<Group>,
}

/// Pieces that are looked for in sight at once.
struct Group {
    /// The first of them.
    piece: u32,
    /// Those of pieces that are drawn by their vertices: see [`Run::indexes`]. None for one piece alone.
    indexes: Option<Range<u32>>,
    /// Whether it follows the one before in its room, and may be drawn with it.
    follows: bool,
    /// Around where they are drawn.
    corners: [Vec3; 8],
}

/// The order that a picture draws the pieces of a model in, once for all: those of one material follow each
/// other, from the place of the first of them in the model, and among them those that can be drawn together,
/// the same way; the zones come last, over the others. Their shapes are sent in that order.
///
/// It says which is seen where two faces share a plane. Of what is solid, it is the one that comes last in
/// this order; of what is cut out, the one that comes first, but for a zone, which is over what it was taken
/// from; and what is solid is over what is cut out. A click follows it: see
/// [`Renderer::ask`](crate::Renderer::ask). It only depends on the model, never on what a piece wears, on where
/// the camera is nor on what is in sight: a texture that is tried on a piece does not change which face is seen
/// elsewhere.
pub(crate) fn order(prepared: &Prepared) -> Vec<u32> {
    // Only asked for what is in it: it gives no order.
    let (mut firsts, mut looks) = (HashMap::new(), HashMap::new());
    let keys = (0_u32..).zip(&prepared.pieces).map(|(index, piece)| {
        let look = &prepared.materials[piece.material];
        let mirrored = prepared.places[piece.key.part][15] < 0.0;
        let kind = kind(
            piece.over.is_some(),
            look,
            piece.material,
            piece.shape,
            mirrored,
        );
        let (look, first) = match kind {
            Some(kind @ (material, _, is_turned)) => (
                *looks.entry((material, is_turned)).or_insert(index),
                *firsts.entry(kind).or_insert(index),
            ),
            None => (index, index),
        };
        (piece.over.is_some(), look, first, index)
    });
    let mut keys: Vec<_> = keys.collect();
    keys.sort_unstable();
    keys.into_iter().map(|(.., index)| index).collect()
}

/// What pieces that follow each other have in common: see [`Scene::kind_of`].
fn kind(
    is_zone: bool,
    look: &Look,
    material: usize,
    shape: usize,
    mirrored: bool,
) -> Option<(usize, usize, bool)> {
    let is_alone = is_zone || look.kind == LookKind::Clear;
    let is_turned = mirrored && !look.double_sided;
    (!is_alone).then_some((material, shape, is_turned))
}

impl Scene {
    /// The pieces that are shown, in that order.
    pub(crate) fn in_order(&self) -> impl Iterator<Item = &Piece> {
        let pieces = self.order.iter().map(|index| &self.pieces[*index as usize]);
        pieces.filter(|piece| self.is_shown(piece))
    }

    /// What the pieces that follow each other have in common: their material, their mesh, and whether a
    /// mirror turns the faces that are left out. None for one that is always drawn alone: it is a zone, or
    /// something is seen through it.
    fn kind_of(&self, piece: &Piece) -> Option<(usize, usize, bool)> {
        let look = &self.materials[piece.material].look;
        let is_zone = piece.over.is_some();
        kind(is_zone, look, piece.material, piece.shape, piece.mirrored)
    }

    /// The same for those that are drawn at once: one that has a texture or layers of its own is drawn alone,
    /// between those before it and those after it.
    fn kind_at_once(&self, piece: &Piece) -> Option<(usize, usize, bool)> {
        if piece.worn.is_some() || piece.layered.is_some() {
            return None;
        }
        self.kind_of(piece)
    }

    /// The same for those that are drawn by their vertices, whose meshes differ: their material, their
    /// faces, their room and where the corners of their pieces are. None for one that is not.
    fn kind_by_vertex(&self, piece: &Piece) -> Option<(usize, bool, usize, usize)> {
        self.by_vertex[piece.index as usize]?;
        let (material, _, is_turned) = self.kind_at_once(piece)?;
        let room = Arc::as_ptr(&self.shapes[piece.shape].as_ref()?.room) as usize;
        let list = self
            .apart
            .as_ref()
            .map_or(0, |own| own.corners_of(piece.shape).0);
        Some((material, is_turned, room, list))
    }

    /// Forgets what a picture draws at once: something else than the camera changed what is drawn, or where.
    pub(crate) fn forget_groups(&self) {
        self.groups.take();
    }

    /// What is solid or cut out in the picture, without the zones, in groups.
    fn grouped(&self) -> Groups {
        #[cfg(test)]
        self.sorted.set(self.sorted.get() + 1);
        let mut all: Vec<Group> = Vec::new();
        // Of the last one, how many pieces it has, and what they have in common.
        let mut last = (0, None);
        let pieces = self.in_order().filter(|piece| {
            piece.over.is_none()
                && self.materials[piece.material].kind != LookKind::Clear
                && self.triangles(piece) > 0
        });
        for piece in pieces {
            let kind = self.kind_by_vertex(piece);
            let shape = self.shapes[piece.shape].as_ref();
            let indexes = shape
                .map(|shape| shape.indexes())
                .filter(|_| kind.is_some());
            let corners = self.corners(piece);
            let follows = kind.is_some()
                && last.1 == kind
                && all
                    .last()
                    .and_then(|it| it.indexes.as_ref())
                    .map(|it| it.end)
                    == indexes.as_ref().map(|it| it.start);
            match all.last_mut() {
                Some(group) if follows && last.0 < GROUP => {
                    let indexes = indexes.expect("it is drawn by its vertices");
                    group.indexes = group.indexes.as_ref().map(|it| it.start..indexes.end);
                    group.corners = around(group.corners.iter().chain(&corners));
                    last.0 += 1;
                }
                _ => {
                    all.push(Group {
                        piece: piece.index,
                        corners: match indexes {
                            Some(_) => around(corners.iter()),
                            None => corners,
                        },
                        indexes,
                        follows,
                    });
                    last = (1, kind);
                }
            }
        }
        Groups { all }
    }

    /// What is solid or cut out in the picture of this view, without the zones, and the numbers of all these
    /// pieces. A movement may have turned a piece over since they were put in order: it only makes more
    /// runs.
    pub(crate) fn at_once(&self, view: &Mat4) -> (Vec<Run<'_>>, Vec<u32>) {
        #[cfg(test)]
        if self.alone.get() {
            return self.each_alone();
        }
        let mut runs: Vec<Run> = Vec::new();
        let mut numbers = Vec::new();
        let mut groups = self.groups.borrow_mut();
        let groups = groups.get_or_insert_with(|| self.grouped());
        // The last run, while the next group may join it, and the triangles out of sight since.
        let mut open: Option<usize> = None;
        let mut skipped = 0;
        for group in &groups.all {
            let piece = &self.pieces[group.piece as usize];
            let is_seen = self.sees(&group.corners, view);
            let Some(indexes) = &group.indexes else {
                (open, skipped) = (None, 0);
                if !is_seen {
                    continue;
                }
                let at = numbers.len() as u32;
                numbers.push(piece.index);
                let kind = self.kind_at_once(piece);
                match runs.last_mut() {
                    Some(run)
                        if kind.is_some()
                            && run.indexes.is_none()
                            && self.kind_at_once(run.piece) == kind =>
                    {
                        run.numbers.end = at + 1;
                    }
                    _ => runs.push(Run {
                        piece,
                        numbers: at..at + 1,
                        indexes: None,
                    }),
                }
                continue;
            };
            if !group.follows {
                (open, skipped) = (None, 0);
            }
            if !is_seen {
                skipped += indexes.len() / 3;
                if skipped > GAP {
                    open = None;
                }
                continue;
            }
            skipped = 0;
            match open.and_then(|at| runs.get_mut(at)) {
                Some(Run {
                    indexes: Some(run), ..
                }) => run.end = indexes.end,
                _ => {
                    let at = numbers.len() as u32;
                    numbers.push(self.by_vertex[piece.index as usize].expect("it has one"));
                    open = Some(runs.len());
                    runs.push(Run {
                        piece,
                        numbers: at..at + 1,
                        indexes: Some(indexes.clone()),
                    });
                }
            }
        }
        (runs, numbers)
    }

    /// Each piece alone, in sight or not.
    #[cfg(test)]
    fn each_alone(&self) -> (Vec<Run<'_>>, Vec<u32>) {
        let pieces = self.in_order().filter(|piece| {
            piece.over.is_none()
                && self.materials[piece.material].kind != LookKind::Clear
                && self.triangles(piece) > 0
        });
        let runs = (0..).zip(pieces).map(|(at, piece)| Run {
            piece,
            numbers: at..at + 1,
            indexes: None,
        });
        let runs: Vec<_> = runs.collect();
        let numbers = runs.iter().map(|run| run.piece.index).collect();
        (runs, numbers)
    }

    /// Whether something of a piece may be in the picture of this view, by the box around where it is
    /// drawn: what a movement moves is where it moved it, and a broken piece where it went. What hides it
    /// is not looked at. Its shadow may be seen all the same, and its outline has its own list.
    pub(crate) fn is_in_sight(&self, piece: &Piece, view: &Mat4) -> bool {
        #[cfg(test)]
        if self.alone.get() {
            return true;
        }
        self.sees(&self.corners(piece), view)
    }

    /// The same for what is in a box.
    fn sees(&self, corners: &[Vec3; 8], view: &Mat4) -> bool {
        #[cfg(test)]
        self.looked.set(self.looked.get() + 1);
        !is_away(corners, view, WIDER)
    }

    /// What is seen through in the picture of this view, the farthest first from an eye that is towards
    /// `back`. What is out of sight is left out once all is sorted, so that the order is always the same.
    pub(crate) fn clear_in_sight(&self, view: &Mat4, back: Vec3) -> Vec<Through<'_>> {
        let pieces = self.pieces_shown().filter(|piece| {
            piece.over.is_none() && self.materials[piece.material].kind == LookKind::Clear
        });
        let mut clear = self.farthest_first(pieces, back);
        clear.retain(|seen| self.is_in_sight(seen.piece, view));
        clear
    }

    /// Counts a draw of so many triangles.
    pub(crate) fn asks(&self, triangles: usize) {
        let [draws, all] = self.asked.get();
        self.asked.set([draws + 1, all + triangles]);
    }
}

/// The corners of the box around these points.
fn around<'a>(points: impl Iterator<Item = &'a Vec3>) -> [Vec3; 8] {
    let (low, high) = points.fold((Vec3::MAX, Vec3::MIN), |(low, high), point| {
        (low.min(*point), high.max(*point))
    });
    std::array::from_fn(|corner| {
        let pick = |bit: usize, axis: usize| match corner >> bit & 1 {
            0 => low[axis],
            _ => high[axis],
        };
        Vec3::new(pick(0, 0), pick(1, 1), pick(2, 2))
    })
}

#[cfg(test)]
mod tests;
