//! What the pieces of two parts rest on in a whole model, as it is placed: each occurrence of a model has its own. It
//! is found, and said, once for `ka inspect --pieces` and for the window. See `docs/pieces.md`.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use kassets_core::Model;
use kassets_core::made_of::MadeOf;
use kassets_core::model::Surface;
use kassets_core::solids::{Resting, Touch, Unrested, grouped, rests};

use crate::output::shown;

/// What the pieces of the parts that were given rest on.
pub struct Found {
    /// Each two pieces that touch: the ranks of their parts among those given, with their numbers there, the lower
    /// first. What they share is in the space of the model.
    pub touches: Vec<([(u32, u32); 2], Touch)>,
    /// For each two parts, by their ranks, how deep the deepest two of their pieces that go too deep to rest go.
    pub sunk: BTreeMap<[u32; 2], f64>,
    /// For each two parts that nearly touch and rest nowhere on each other, by their ranks, the gap of their nearest
    /// two pieces. A leaf is hung a few millimetres from its post: not those that a fixing holds together.
    pub nearly: BTreeMap<[u32; 2], f64>,
}

/// `broken` has the parts that have pieces, by their places in `model`, in their order, each with the envelopes of
/// its pieces. The ranks of what is found are their places there.
pub fn of(
    (model, made_of): (&Model, &MadeOf),
    broken: &[(usize, Vec<&Surface>)],
    go_on: &dyn Fn() -> bool,
) -> Result<Found, Unrested> {
    let (mut resting, mut of_piece) = (Vec::new(), Vec::new());
    for (rank, (part, envelopes)) in (0_u32..).zip(broken) {
        let into = model.parts[*part].world.as_dmat4();
        for (number, &envelope) in (0_u32..).zip(envelopes) {
            resting.push(Resting {
                envelope,
                into,
                part: rank,
                group: rank,
            });
            of_piece.push((rank, number));
        }
    }
    let found = rests(&resting, true, go_on)?;
    let joined = made_of.fixings.iter();
    let joined = joined.filter_map(|fixing| match fixing.ends.all() {
        [one, other] => Some([one.part.min(other.part), one.part.max(other.part)]),
        _ => None,
    });
    let joined: HashSet<[usize; 2]> = joined.collect();
    let mut nearly = found.nearly;
    nearly.retain(|two, _| {
        let [one, other] = two.map(|rank| broken[rank as usize].0);
        !joined.contains(&[one.min(other), one.max(other)])
    });
    let touches = found.touches.into_iter();
    let touches = touches.map(|touch| (touch.pieces.map(|it| of_piece[it as usize]), touch));
    Ok(Found {
        touches: touches.collect(),
        sunk: found.sunk,
        nearly,
    })
}

impl Found {
    /// How many two pieces rest on each other, and of how many two parts.
    pub fn counts(&self) -> (usize, usize) {
        let twos = self
            .touches
            .iter()
            .map(|([(one, _), (other, _)], _)| [*one, *other]);
        (self.touches.len(), twos.collect::<BTreeSet<_>>().len())
    }

    /// The two parts whose pieces go the deepest into each other, with how deep: the first of those that are as
    /// deep, in the order of the parts.
    pub fn deepest(&self) -> Option<([u32; 2], f64)> {
        let deepest = self.sunk.iter().fold(
            None,
            |best: Option<(&[u32; 2], f64)>, (two, &depth)| match best {
                Some((_, most)) if most >= depth => best,
                _ => Some((two, depth)),
            },
        );
        deepest.map(|(two, depth)| (*two, depth))
    }

    /// The two parts that are the nearest without touching, with their gap: the first of those that are as near, in
    /// the order of the parts.
    pub fn nearest(&self) -> Option<([u32; 2], f64)> {
        let nearest = self.nearly.iter().fold(
            None,
            |best: Option<(&[u32; 2], f64)>, (two, &gap)| match best {
                Some((_, least)) if least <= gap => best,
                _ => Some((two, gap)),
            },
        );
        nearest.map(|(two, gap)| (*two, gap))
    }
}

/// `40, between the pieces of 3 two parts`.
pub fn rests_said(rows: usize, twos: usize) -> String {
    format!(
        "{}, between the pieces of {} two parts",
        grouped(rows as u64),
        grouped(twos as u64)
    )
}

/// `2 two parts go too deep into each other to rest, the deepest house/wall and house/beam, 100 mm in`. `depth` is in
/// metres, said to a tenth of a millimetre from the micrometre.
pub fn sunk_said(count: usize, [one, other]: [&str; 2], depth: f64) -> String {
    let depth = (depth * 1e6).round() / 1e6;
    format!(
        "{} two parts go too deep into each other to rest, the deepest {} and {}, {} mm in",
        grouped(count as u64),
        shown(one),
        shown(other),
        (depth * 1e4).round() / 10.0
    )
}

/// `1 two parts nearly touch and rest on nothing, the nearest wall/course_0 and wall/course_1, 2 mm apart`. `gap` is
/// said as the depth of what is sunk.
pub fn near_said(count: usize, [one, other]: [&str; 2], gap: f64) -> String {
    let gap = (gap * 1e6).round() / 1e6;
    format!(
        "{} two parts nearly touch and rest on nothing, the nearest {} and {}, {} mm apart",
        grouped(count as u64),
        shown(one),
        shown(other),
        (gap * 1e4).round() / 10.0
    )
}
