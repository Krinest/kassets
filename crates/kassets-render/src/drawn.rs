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

/// Pieces drawn at once with those of other shapes are looked for in sight by groups of so many at most: a
/// group that is all in sight is drawn without looking at its pieces, and only one that is partly in sight has
/// each of them looked at.
const GROUP: usize = 32;
/// Pieces out of sight between two in sight, of one room and following each other, are drawn with them when
/// they have so many triangles at most: the card draws them in less time than another draw takes the processor.
const GAP: usize = 64;

/// What a picture draws of the pieces that are solid or cut out, but for what is out of sight: it is the
/// same as long as nothing but the camera changes.
pub(crate) struct Groups {
    all: Vec<Group>,
    /// The pieces of the groups that are drawn by their vertices, those of a group after the other.
    members: Vec<Member>,
}

/// Pieces that are looked for in sight at once.
struct Group {
    /// The first of them.
    piece: u32,
    /// Those of pieces that are drawn by their vertices: see [`Run::indexes`]. None for one piece alone.
    indexes: Option<Range<u32>>,
    /// Those pieces among the members.
    members: Range<usize>,
    /// Whether it follows the one before in its room, and may be drawn with it.
    follows: bool,
    /// Around where they are drawn.
    corners: [Vec3; 8],
}

/// A piece of a group that is drawn by its vertices.
struct Member {
    indexes: Range<u32>,
    corners: [Vec3; 8],
}

/// Runs of pieces that are drawn by their vertices, while they are found in sight or not: see [`GAP`].
#[derive(Default)]
struct Joining {
    /// The last run, while the next pieces may join it.
    open: Option<usize>,
    /// The triangles out of sight since.
    skipped: usize,
}

impl Joining {
    fn stop(&mut self) {
        *self = Self::default();
    }

    /// The next pieces, in sight or not, of this piece and with this number.
    fn add<'a>(
        &mut self,
        (runs, numbers): (&mut Vec<Run<'a>>, &mut Vec<u32>),
        (piece, number): (&'a Piece, u32),
        indexes: &Range<u32>,
        is_seen: bool,
    ) {
        if !is_seen {
            self.skipped += indexes.len() / 3;
            if self.skipped > GAP {
                self.open = None;
            }
            return;
        }
        self.skipped = 0;
        match self.open.and_then(|at| runs.get_mut(at)) {
            Some(Run {
                indexes: Some(run), ..
            }) => run.end = indexes.end,
            _ => {
                let at = numbers.len() as u32;
                numbers.push(number);
                self.open = Some(runs.len());
                runs.push(Run {
                    piece,
                    numbers: at..at + 1,
                    indexes: Some(indexes.clone()),
                });
            }
        }
    }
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
        let mut members = Vec::new();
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
                    group.members.end += 1;
                    members.push(Member { indexes, corners });
                    last.0 += 1;
                }
                _ => {
                    let at = members.len();
                    if let Some(indexes) = &indexes {
                        members.push(Member {
                            indexes: indexes.clone(),
                            corners,
                        });
                    }
                    all.push(Group {
                        piece: piece.index,
                        corners: match indexes {
                            Some(_) => around(corners.iter()),
                            None => corners,
                        },
                        indexes,
                        members: at..members.len(),
                        follows,
                    });
                    last = (1, kind);
                }
            }
        }
        Groups { all, members }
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
        let mut joining = Joining::default();
        for group in &groups.all {
            let piece = &self.pieces[group.piece as usize];
            let is_seen = self.sees(&group.corners, view);
            let Some(indexes) = &group.indexes else {
                joining.stop();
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
                joining.stop();
            }
            let number = self.by_vertex[piece.index as usize].expect("it has one");
            if !is_seen || is_within(&group.corners, view) {
                let lists = (&mut runs, &mut numbers);
                joining.add(lists, (piece, number), indexes, is_seen);
                continue;
            }
            for member in &groups.members[group.members.clone()] {
                let is_seen = self.sees(&member.corners, view);
                let lists = (&mut runs, &mut numbers);
                joining.add(lists, (piece, number), &member.indexes, is_seen);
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

/// Whether all of a box is in the picture of this view, as [`is_away`] sees it.
fn is_within(corners: &[Vec3; 8], view: &Mat4) -> bool {
    corners.iter().all(|corner| {
        let at = *view * corner.extend(1.0);
        let most = at.w * WIDER;
        at.w > 0.0 && at.x.abs() <= most && at.y.abs() <= most
    })
}

/// The corners of the box around these points. A point that is no number makes them so, and what is in the
/// box is then always looked for piece by piece: it would hide the points before it from the lowest and the
/// highest.
fn around<'a>(points: impl Iterator<Item = &'a Vec3>) -> [Vec3; 8] {
    let none = (Vec3::MAX, Vec3::MIN, true);
    let (low, high, is_finite) = points.fold(none, |(low, high, is_finite), point| {
        let is_finite = is_finite && point.is_finite();
        (low.min(*point), high.max(*point), is_finite)
    });
    if !is_finite {
        return [Vec3::NAN; 8];
    }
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
