//! A model on the card that takes the places of a moment of a movement, without its script: the
//! places of the pieces that move, and of all that they hold, are written over those of the model,
//! and nothing else is sent. How the places are noted is in `docs/movements.md`. Those that a hand
//! gives are shown in the same way.

mod by_hand;

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use kassets_core::glam::{Mat4, Vec3, Vec4};
use kassets_core::model::Bounds;
use kassets_core::motions::Noted;

use crate::near::Geometry;
use crate::prepared::{FIRST_FACE, LENGTH, PLACE_FLOATS, boxed, place_of, told};
use crate::scene::{Piece, Scene, ball};

/// Where the time of an image of a movement went, without its script: the line that `KASSETS_TIMES`
/// writes for it. See [`Renderer::light_took`](crate::Renderer::light_took).
#[derive(Clone, Copy, Debug, Default)]
pub struct Posing {
    /// To write the places of what moves.
    pub places: Duration,
    pub light: Duration,
    /// The rest of the picture, until it is given to the card.
    pub picture: Duration,
}

impl fmt::Display for Posing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ms = |time: Duration| time.as_secs_f64() * 1e3;
        let all = self.places + self.light + self.picture;
        write!(
            f,
            "places {:.2}, light {:.2}, picture {:.2}, in all {:.2} ms",
            ms(self.places),
            ms(self.light),
            ms(self.picture),
            ms(all)
        )
    }
}

/// A moment of a movement that a scene showed: the movement, by a number of its own, and the time. The
/// places that a hand gives have a number each time.
pub(crate) type Moment = (u64, u32);

/// What a scene keeps of the movement it shows, or of what a hand moved.
pub(crate) struct Posed {
    /// None for a hand.
    noted: Option<Arc<Noted>>,
    /// Never the same for two of them.
    id: u64,
    seconds: f32,
    /// The parts whose places follow it, each after the one that holds it.
    parts: Vec<usize>,
    above: Vec<Above>,
    /// Where each of them is relative to the one that holds it: those that move, at the last moment.
    locals: Vec<Mat4>,
    /// And in the model.
    worlds: Vec<Mat4>,
    /// The place among `parts` of the part of each track, or of each one that a hand moved.
    tracks: Vec<Option<usize>>,
    /// Their pieces, in the order of the scene.
    pieces: Vec<Moved>,
    /// Where each of them is, as it is written for the card.
    written: Vec<[f32; PLACE_FLOATS]>,
    /// The box around all that the movement reaches, so far: the ground and the light of the scene
    /// stand on it, and do not move with each moment.
    bounds: Option<Bounds>,
    /// The bytes written to the card since it was made.
    #[cfg(test)]
    pub written_bytes: usize,
}

/// What holds a part that follows a movement.
enum Above {
    Nothing,
    /// A part that does not move, there.
    Still(Mat4),
    /// One that moves, by its place among those that do.
    Moves(usize),
}

/// A piece that follows a movement, and what it was at rest.
struct Moved {
    piece: usize,
    /// Its part, by its place among those that follow.
    part: usize,
    corners: [Vec3; 8],
    center: Vec3,
    mirrored: bool,
}

/// Never the same.
fn next() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Posed {
    fn new(scene: &Scene, noted: Arc<Noted>) -> Self {
        let moving: Vec<usize> = noted.tracks.iter().map(|track| track.part).collect();
        let mut posed = Self::of(scene, &moving);
        // Once for all its moments, so that its ball does not change with each of them.
        for seconds in &noted.times {
            posed.follow(&noted, *seconds);
            posed.reach(&scene.pieces);
        }
        posed.noted = Some(noted);
        posed
    }

    /// With all that follows these parts, which are where the model has them.
    fn of(scene: &Scene, moving: &[usize]) -> Self {
        let tree = &scene.tree;
        let count = tree.parents.len();
        let mut moves = vec![false; count];
        for part in moving.iter().filter(|part| **part < count) {
            moves[*part] = true;
        }
        let mut children = vec![Vec::new(); count];
        for (part, parent) in tree.parents.iter().enumerate() {
            if let Some(parent) = parent.filter(|parent| *parent < count) {
                children[parent].push(part);
            }
        }
        // The first that moves on its way from the root: what is under it follows it.
        let is_first = |part: usize| {
            let mut above = tree.parents[part];
            for _ in 0..count {
                match above.filter(|above| *above < count) {
                    Some(it) if moves[it] => return false,
                    Some(it) => above = tree.parents[it],
                    None => return true,
                }
            }
            true
        };
        let mut place = vec![None; count];
        let (mut parts, mut above) = (Vec::new(), Vec::new());
        for first in (0..count).filter(|part| moves[*part] && is_first(*part)) {
            let mut stack = vec![first];
            while let Some(part) = stack.pop() {
                // A model where a part holds itself is broken: it is not followed twice.
                if place[part].is_some() {
                    continue;
                }
                place[part] = Some(parts.len());
                parts.push(part);
                let holder = tree.parents[part].filter(|parent| *parent < count);
                above.push(match holder {
                    None => Above::Nothing,
                    Some(parent) => match place[parent] {
                        Some(at) => Above::Moves(at),
                        None => Above::Still(world_of(&scene.rest[parent])),
                    },
                });
                stack.extend(children[part].iter().rev());
            }
        }
        let pieces = scene.pieces.iter().enumerate();
        let pieces = pieces.filter_map(|(index, piece): (usize, &Piece)| {
            Some(Moved {
                piece: index,
                part: (*place.get(piece.key.part)?)?,
                corners: piece.corners,
                center: piece.center,
                mirrored: piece.mirrored,
            })
        });
        let pieces: Vec<Moved> = pieces.collect();
        let tracks = moving.iter().map(|part| *place.get(*part)?);
        Self {
            id: next(),
            seconds: 0.0,
            locals: parts.iter().map(|part| tree.locals[*part]).collect(),
            worlds: vec![Mat4::IDENTITY; parts.len()],
            tracks: tracks.collect(),
            written: vec![[0.0; PLACE_FLOATS]; pieces.len()],
            pieces,
            parts,
            above,
            bounds: scene.bounds,
            noted: None,
            #[cfg(test)]
            written_bytes: 0,
        }
    }

    /// Where the parts are at a time.
    fn follow(&mut self, noted: &Noted, seconds: f32) {
        let at = noted.at(seconds);
        for (track, (_, local)) in self.tracks.iter().zip(at) {
            if let Some(track) = track {
                self.locals[*track] = local;
            }
        }
        self.settle(|_| None);
    }

    /// Finds where the parts are in the model, from what holds each of them, but for those that `given` says
    /// it of, by their places among them.
    fn settle(&mut self, given: impl Fn(usize) -> Option<Mat4>) {
        for (at, above) in self.above.iter().enumerate() {
            if let Some(world) = given(at) {
                self.worlds[at] = world;
                continue;
            }
            let above = match above {
                Above::Nothing => Mat4::IDENTITY,
                Above::Still(world) => *world,
                Above::Moves(holder) => self.worlds[*holder],
            };
            self.worlds[at] = above * self.locals[at];
        }
    }

    /// Takes in what the pieces reach where the parts are. Whether that grew.
    fn reach(&mut self, pieces: &[Piece]) -> bool {
        let mut low = Vec3::INFINITY;
        let mut high = Vec3::NEG_INFINITY;
        for moved in &self.pieces {
            let (corners, _) = boxed(pieces[moved.piece].around, &self.worlds[moved.part]);
            for corner in corners {
                low = low.min(corner);
                high = high.max(corner);
            }
        }
        if !low.is_finite() || !high.is_finite() {
            return false;
        }
        let reached = Bounds {
            min: low,
            max: high,
        };
        let is_in = |bounds: &Bounds| bounds.min.cmple(low).all() && high.cmple(bounds.max).all();
        if self.bounds.as_ref().is_some_and(is_in) {
            return false;
        }
        self.bounds = Some(match self.bounds {
            Some(bounds) => bounds.and(reached),
            None => reached,
        });
        true
    }

    /// The places of its pieces in the scene, in their order.
    pub(crate) fn moving(&self) -> Arc<[u32]> {
        let pieces = self.pieces.iter();
        pieces.map(|moved| moved.piece as u32).collect()
    }

    /// Writes the places of its pieces, those that follow each other at once.
    fn write(&mut self, queue: &wgpu::Queue, places: &wgpu::Buffer) {
        let stride = PLACE_FLOATS * size_of::<f32>();
        let mut start = 0;
        while start < self.pieces.len() {
            let mut end = start + 1;
            while end < self.pieces.len()
                && self.pieces[end].piece == self.pieces[end - 1].piece + 1
            {
                end += 1;
            }
            let bytes: &[u8] = bytemuck::cast_slice(&self.written[start..end]);
            let offset = (self.pieces[start].piece * stride) as u64;
            queue.write_buffer(places, offset, bytes);
            #[cfg(test)]
            {
                self.written_bytes += bytes.len();
            }
            start = end;
        }
    }
}

/// The place of a part in the model, from the one it has on the card.
fn world_of(place: &[f32; PLACE_FLOATS]) -> Mat4 {
    let row = |row: usize| Vec4::from_slice(&place[row * 4..]);
    Mat4::from_cols(row(0), row(1), row(2), Vec4::W).transpose()
}

impl Scene {
    /// Shows the moment of a movement that is so many seconds from its start: the parts that it moves
    /// are where it noted them, with all that they hold, and the others where the model has them.
    /// `noted` has to be one of the model of this scene. Only their places are written for the card,
    /// and the light is drawn again: from fewer directions while the scene is [held](Self::hold), as
    /// under a hand, and then the exact one.
    ///
    /// The ball around the model and its lowest point are those of all that the movement reaches,
    /// from its first moment: the light and the ground do not move with each image.
    ///
    /// A model in its pieces does not move: the way they go is from where the model is made.
    pub fn pose(&mut self, noted: &Arc<Noted>, seconds: f32) {
        if self.apart.is_some() {
            return;
        }
        let is_it = |posed: &Posed| {
            let shown = posed.noted.as_ref();
            shown.is_some_and(|shown| Arc::ptr_eq(shown, noted))
        };
        if self.posed.as_ref().is_some_and(|posed| !is_it(posed)) {
            self.rest();
        }
        let was_current = self.has_masks_of_now();
        let mut posed = match self.posed.take() {
            Some(posed) => posed,
            None => Posed::new(self, noted.clone()),
        };
        posed.seconds = seconds;
        posed.follow(noted, seconds);
        self.show(posed, was_current);
    }

    /// Shows the parts where they are now.
    fn show(&mut self, mut posed: Posed, was_current: bool) {
        for (moved, written) in posed.pieces.iter().zip(&mut posed.written) {
            let world = &posed.worlds[moved.part];
            let piece = &mut self.pieces[moved.piece];
            let mut place = place_of(world);
            place[LENGTH] = told(piece.coordinates);
            place[FIRST_FACE] = piece.first_face;
            (piece.corners, piece.center) = boxed(piece.around, world);
            piece.mirrored = place[15] < 0.0;
            *written = place;
        }
        posed.write(&self.queue, &self.places);
        // What is between two moments may reach a little further than they do.
        posed.reach(&self.pieces);
        (self.center, self.radius, self.ground) = ball(posed.bounds.as_ref());
        self.posed = Some(posed);
        self.has_moved(was_current);
    }

    /// Puts back the parts where the model has them, as they were before the first moment.
    pub fn rest(&mut self) {
        let was_current = self.has_masks_of_now();
        let Some(mut posed) = self.posed.take() else {
            return;
        };
        for (moved, written) in posed.pieces.iter().zip(&mut posed.written) {
            let piece = &mut self.pieces[moved.piece];
            let mut place = self.rest[piece.key.part];
            place[LENGTH] = told(piece.coordinates);
            place[FIRST_FACE] = piece.first_face;
            piece.corners = moved.corners;
            piece.center = moved.center;
            piece.mirrored = moved.mirrored;
            *written = place;
        }
        self.pieces.iter_mut().for_each(|it| it.is_gone = false);
        posed.write(&self.queue, &self.places);
        (self.center, self.radius, self.ground) = ball(self.bounds.as_ref());
        self.has_moved(was_current);
    }

    /// Whether it shows a moment of a movement, or what a hand moved, and not the model as it is made.
    pub fn is_posed(&self) -> bool {
        self.posed.is_some()
    }

    /// Where a part is in the model at the moment it shows, when a movement or a hand moved it: the
    /// points and the pivot over the picture follow it. None when it is where the model has it.
    pub fn moved(&self, part: usize) -> Option<Mat4> {
        let posed = self.posed.as_ref()?;
        let at = posed.parts.iter().position(|it| *it == part)?;
        Some(posed.worlds[at])
    }

    /// The moment it shows. None at rest.
    pub(crate) fn moment(&self) -> Option<Moment> {
        let posed = self.posed.as_ref()?;
        Some((posed.id, posed.seconds.to_bits()))
    }

    /// The bytes that its movements wrote for the card, since the last one began.
    #[cfg(test)]
    pub(crate) fn written(&self) -> usize {
        self.posed.as_ref().map_or(0, |posed| posed.written_bytes)
    }

    /// Whether the masks of its edges, if any, are those of where its parts are now.
    fn has_masks_of_now(&self) -> bool {
        self.masks_at == self.moment()
    }

    /// Its parts moved: its light is drawn again, and the masks of its layers, which only wait for
    /// the hand to rest, are drawn again or not.
    fn has_moved(&mut self, was_current: bool) {
        self.lighting.was_posed();
        self.forget_groups();
        if self.near.is_some() && was_current != self.has_masks_of_now() {
            self.dressed = None;
        }
    }

    /// Its triangles where its parts are now, for the masks of its edges and of its hollows.
    pub(crate) fn geometry(&self) -> Option<Geometry> {
        let Some(posed) = &self.posed else {
            return self.geometry.get();
        };
        let mut places = (*self.rest).clone();
        for (part, world) in posed.parts.iter().zip(&posed.worlds) {
            places[*part] = place_of(world);
        }
        self.geometry.at(places)
    }
}

#[cfg(test)]
mod tests;
