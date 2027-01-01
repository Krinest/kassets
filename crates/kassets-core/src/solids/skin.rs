//! A skin over rings of as many points: its triangles, its outside, its normals, and its place on
//! the picture.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::f64::consts::TAU;
use std::iter;
use std::ops::Range;

use glam::{DVec2, DVec3};
use sha2::{Digest, Sha256};

use super::caps::{self, End};
use super::mesh::Mesh;
use super::{NEAR, Open, Refusal};

/// The cosine of 40 degrees: two faces that turn by less are smooth where they meet.
const SMOOTH: f64 = 0.766_044_443_118_978;
/// The sine of 50 degrees. Where a skin closes in by more, it is looked at from its end. At 45, the
/// middle of a round edge would be on either side by chance.
const FLAT: f64 = 0.766_044_443_118_978;
/// In how many places a function is looked at, to know whether it mirrors.
const PLACES: usize = 8;

/// The rings, and what is known of them that their points do not say.
#[derive(Clone, Debug)]
pub(super) struct Skin {
    /// The points of the first ring, then those of the second…
    grid: Vec<DVec3>,
    /// Whether the skin is known to be round where it goes over each ring, and over the line of the
    /// first points, of the second… Elsewhere the angle tells.
    round_rings: Vec<bool>,
    round_sides: Vec<bool>,
    /// Where each loop of a ring ends: the outline, then its holes. Each one goes round by itself.
    loops: Vec<usize>,
    ends: [End; 2],
    /// Whether an end is a hole. Otherwise the volume says which side is the outside.
    is_open: bool,
    /// As [`Skin::outside`] gives it, once it is known.
    outside: Option<f64>,
    /// Whether its author said to take the other side than the one its volume says. None when nobody
    /// said.
    flipped: Option<bool>,
}

/// A shape as it is drawn, and what it comes from.
#[derive(Debug)]
pub(super) struct Geometry {
    pub source: Source,
    pub vertices: Vec<Vertex>,
    pub triangles: Vec<[u32; 3]>,
    /// The mark of each triangle, as its face has it. Empty when all are 0.
    pub marks: Vec<u32>,
}

/// What a shape is made from: rings, or the plain triangles that are left of a cut.
#[derive(Debug)]
pub(super) enum Source {
    Skin(Skin),
    Mesh(Mesh),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Vertex {
    pub place: DVec3,
    pub normal: DVec3,
    /// In metres.
    pub uv: DVec2,
    /// How long the picture is until it meets itself. 0 when it does not go round.
    pub around: f64,
    /// Which piece of the picture it is on.
    pub piece: u32,
}

#[derive(Clone, Debug)]
pub(super) struct Face {
    pub points: [u32; 3],
    pub spots: [u32; 3],
    /// Whether each side, from its corner to the next, is known to be round.
    pub round: [bool; 3],
    /// Along its normal, as long as its area. That of the whole quad, for both its halves.
    pub area: DVec3,
    /// The second half of the quad of the face before.
    pub is_half: bool,
    /// 0 on the skin, and the number of the cut that made it: two faces of two of them meet by an edge.
    pub cut: u32,
    /// What the caller gave the cut that made it: 0 on the skin.
    pub mark: u32,
}

/// The points of a skin, its spots and its faces.
type Faced = (Vec<DVec3>, Vec<Spot>, Vec<Face>);

/// A place on the picture, and the length of what goes round there.
#[derive(Clone, Copy, Debug)]
pub(super) struct Spot {
    pub uv: DVec2,
    pub around: f64,
    /// The number of what is laid together there: the first of its spots, or what a cut gave.
    pub piece: u32,
}

/// Rings that follow each other and are laid on the picture in one piece.
struct Run {
    first: usize,
    last: usize,
    /// None when the picture goes round. Otherwise it is laid flat, and this is whether the rings
    /// grow.
    grows: Option<bool>,
    /// The spot of its first point.
    base: usize,
    /// The points of the loop it goes round, in each ring.
    sides: Range<usize>,
}

/// Things that are found to be one, each named by the first of them.
pub(super) struct Sets(Vec<u32>);

impl Sets {
    pub fn new(count: usize) -> Self {
        Self((0..count as u32).collect())
    }

    pub fn find(&mut self, mut at: u32) -> u32 {
        while self.0[at as usize] != at {
            let above = self.0[self.0[at as usize] as usize];
            self.0[at as usize] = above;
            at = above;
        }
        at
    }

    pub fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.find(a), self.find(b));
        self.0[a.max(b) as usize] = a.min(b);
    }
}

impl Skin {
    /// `round_rings` has one for each ring and `round_sides` one for each point of a ring.
    pub fn new(
        grid: Vec<DVec3>,
        round_rings: Vec<bool>,
        round_sides: Vec<bool>,
        open: Open,
    ) -> Result<Self, Refusal> {
        let loops = vec![round_sides.len()];
        let mut skin = Self {
            grid,
            round_rings,
            round_sides,
            loops,
            ends: [End::Open, End::Open],
            is_open: false,
            outside: None,
            flipped: None,
        };
        let last = skin.rings() - 1;
        let mut pairs = skin.ring(0).iter().zip(skin.ring(last));
        // A tube that comes back to where it starts has no end.
        let is_loop = last > 1 && pairs.all(|(a, b)| a.distance(*b) < NEAR);
        if !is_loop {
            if !matches!(open, Open::Start | Open::Both) {
                skin.ends[0] = caps::close(skin.ring(0))?;
            } else if caps::rim(skin.ring(0)).is_some() {
                skin.is_open = true;
            }
            if !matches!(open, Open::End | Open::Both) {
                skin.ends[1] = caps::close(skin.ring(last))?;
            } else if caps::rim(skin.ring(last)).is_some() {
                skin.is_open = true;
            }
        }
        Ok(skin)
    }

    /// The same, when each ring is an outline then its holes, all flat, and the last ring is the first
    /// one moved: its end is cut once. `loops` says where each of them ends in a ring.
    pub fn holed(
        grid: Vec<DVec3>,
        round_rings: Vec<bool>,
        round_sides: Vec<bool>,
        loops: Vec<usize>,
    ) -> Result<Self, Refusal> {
        let end = caps::close_holed(&grid[..round_sides.len()], &loops)?;
        Ok(Self {
            grid,
            round_rings,
            round_sides,
            loops,
            ends: [end.clone(), end],
            is_open: false,
            outside: None,
            flipped: None,
        })
    }

    pub fn rings(&self) -> usize {
        self.round_rings.len()
    }

    pub fn sides(&self) -> usize {
        self.round_sides.len()
    }

    fn ring(&self, ring: usize) -> &[DVec3] {
        let sides = self.sides();
        &self.grid[ring * sides..][..sides]
    }

    fn is_holed(&self) -> bool {
        self.loops.len() > 1
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Whether a function that gave this skin from the one before turned its outside to the other side of
    /// its rings. Both are dressed.
    pub fn mirrors(&self, before: &Self) -> bool {
        self.outside != before.outside
    }

    /// Its side, as its author said it: the other one than its volume says when `flip`.
    pub fn flip(&mut self, flip: bool) {
        self.flipped = Some(flip);
    }

    /// Whether the side its volume says is sure: not when the skin goes through a flat piece that
    /// closes one of its holes, and nobody said its side.
    pub fn is_side_sure(&self) -> bool {
        self.flipped.is_some() || !self.crosses_its_holes()
    }

    /// Whether the skin goes through one of the flat pieces that close its holes for its volume to be
    /// read. What only touches them, as the skin does along its rim, does not.
    fn crosses_its_holes(&self) -> bool {
        if !self.is_open {
            return false;
        }
        let one = self.welded();
        let (rings, sides) = (self.rings(), self.sides());
        let mut points = self.grid.clone();
        let mut drawn = Vec::with_capacity(self.grid.len() * 2);
        for ring in 0..rings - 1 {
            for side in 0..sides {
                let [a, b] = [side, self.next(side)].map(|side| ring * sides + side);
                let quad = [a, b, b + sides, a + sides];
                for triangle in split(quad.map(|at| self.grid[at])) {
                    drawn.push(triangle.map(|corner| one[quad[corner]]));
                }
            }
        }
        let mut pieces = Vec::new();
        for (end, ring) in [(0, 0), (1, rings - 1)] {
            let (middle, triangles, _) = self.end(end);
            let centre = points.len() as u32;
            points.push(middle);
            let corner = |side: usize| match side == sides {
                true => centre,
                false => one[ring * sides + side],
            };
            let list = match self.ends[end] {
                End::Open => &mut pieces,
                _ => &mut drawn,
            };
            list.extend(triangles.into_iter().map(|triangle| triangle.map(corner)));
        }
        // Those whose corners became one are no triangles.
        let real = |[a, b, c]: &[u32; 3]| a != b && b != c && c != a;
        drawn.retain(real);
        pieces.retain(real);
        let boxes = Boxes::new(&points, &pieces);
        let mut stack = Vec::new();
        drawn.iter().any(|&triangle| {
            let corners = triangle.map(|at| points[at as usize]);
            boxes.any(corners, &mut stack, |piece| {
                crosses(&points, triangle, piece)
            })
        })
    }

    /// The points of each loop, by their place in a ring.
    fn loops(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        let starts = iter::once(0).chain(self.loops.iter().copied());
        starts
            .zip(self.loops.iter().copied())
            .map(|(start, end)| start..end)
    }

    /// The point after this one in its loop.
    fn next(&self, side: usize) -> usize {
        let at = self.loops.partition_point(|&end| end <= side);
        let start = at.checked_sub(1).map_or(0, |before| self.loops[before]);
        if side + 1 == self.loops[at] {
            start
        } else {
            side + 1
        }
    }

    /// The same with its points elsewhere. Those that are one are asked for once.
    pub fn warped<E>(
        &self,
        mut function: impl FnMut(DVec3) -> Result<DVec3, E>,
    ) -> Result<Self, E> {
        let one = self.welded();
        let mut grid = Vec::with_capacity(self.grid.len());
        for (index, &at) in self.grid.iter().enumerate() {
            let first = one[index] as usize;
            // The first of them came before.
            grid.push(if first < index {
                grid[first]
            } else {
                function(at)?
            });
        }
        let mut ends = self.ends.clone();
        for end in &mut ends {
            if let End::Fan(centre) = end {
                *centre = function(*centre)?;
            }
        }
        let outside = self.outside.filter(|_| self.is_open);
        let outside = outside.and_then(|outside| self.outside_after(outside, &grid, function));
        Ok(Self {
            grid,
            ends,
            is_open: self.is_open,
            outside,
            flipped: self.flipped,
            round_rings: self.round_rings.clone(),
            round_sides: self.round_sides.clone(),
            loops: self.loops.clone(),
        })
    }

    /// The outside of an open skin once a function gave `grid`: that of before, or the other side when
    /// the function mirrors. The points of the skin cannot tell: a dome that is bent into a bowl has
    /// those of the dome in a mirror. So the function is asked for a point beside the skin, here and
    /// there. None when it mirrors in one place and not in another, or when nothing tells: it flattens,
    /// or fails beside the skin, which is no error as nobody asked for that point.
    fn outside_after<E>(
        &self,
        outside: f64,
        grid: &[DVec3],
        mut function: impl FnMut(DVec3) -> Result<DVec3, E>,
    ) -> Option<f64> {
        let (rings, sides) = (self.rings(), self.sides());
        let mut known = None;
        for place in 0..PLACES {
            // All along it, and all around by steps of three eighths.
            let ring = (2 * place + 1) * (rings - 1) / (2 * PLACES);
            let side = place * 3 % PLACES * sides / PLACES;
            let next = (side + 1) % sides;
            let [a, b] = [side, next].map(|side| ring * sides + side);
            let [c, d] = [b + sides, a + sides];
            let area = |grid: &[DVec3]| (grid[c] - grid[a]).cross(grid[d] - grid[b]);
            let before = area(&self.grid);
            if before.length() < NEAR * NEAR {
                continue;
            }
            // Less than the quad is wide, or a bend would not be seen as one. Out of the shape first.
            let out = before.normalize() * (outside * before.length().sqrt() / 4.0);
            let asked = [(1.0, out), (-1.0, -out)]
                .into_iter()
                .find_map(|(way, step)| {
                    let to = function(self.grid[a] + step).ok()?;
                    Some((to - grid[a]) * way)
                });
            let Some(out) = asked else {
                continue;
            };
            let after = area(grid);
            let kept = after.dot(out) * outside;
            let size = out.length().max(after.length().sqrt());
            // A shape that is so flat has no side left.
            if kept.abs() <= 1e-6 * after.length() * size {
                continue;
            }
            let now = outside * kept.signum();
            if *known.get_or_insert(now) != now {
                return None;
            }
        }
        known
    }

    /// For each point, the first of those that are in the same place, around it or on the next ring.
    fn welded(&self) -> Vec<u32> {
        let (rings, sides) = (self.rings(), self.sides());
        let mut sets = Sets::new(self.grid.len());
        let mut join = |a: usize, b: usize| {
            let (a, b) = (sets.find(a as u32), sets.find(b as u32));
            // Between those that name them: a long row of near points is not one point.
            if self.grid[a as usize].distance(self.grid[b as usize]) < NEAR {
                sets.join(a, b);
            }
        };
        for ring in 0..rings {
            for side in 0..sides {
                join(ring * sides + side, ring * sides + self.next(side));
            }
        }
        for ring in 0..rings {
            for side in 0..sides {
                join(ring * sides + side, (ring + 1) % rings * sides + side);
            }
        }
        (0..self.grid.len() as u32)
            .map(|at| sets.find(at))
            .collect()
    }

    /// The triangles of an end, turned as those of the rings are: their corners are sides of its
    /// ring, and the number after the last one is the point given with them, which whether they go
    /// around says. Where nothing is closed, they are the flat piece that the volume is read with.
    /// It holds nothing when the ring is closed by itself.
    fn end(&self, end: usize) -> (DVec3, Vec<[usize; 3]>, bool) {
        let sides = self.sides();
        let ring = self.ring(end * (self.rings() - 1));
        // The first end is seen from the other side.
        let turned = |[a, b, c]: [usize; 3]| if end == 0 { [b, a, c] } else { [a, b, c] };
        let fan = || (0..sides).map(|side| turned([side, (side + 1) % sides, sides]));
        let middle = || caps::middle(ring.iter().copied());
        match &self.ends[end] {
            End::Fan(centre) => (*centre, fan().collect(), true),
            End::Cut(triangles) => {
                let named = |triangle: &[u32; 3]| turned(triangle.map(|side| side as usize));
                (middle(), triangles.iter().map(named).collect(), false)
            }
            End::Open => (middle(), fan().collect(), false),
        }
    }

    /// 1 when the outside is where the rings turn anticlockwise seen from the last one, -1 when it
    /// is the other side. The sign is that of the volume of the triangles that are drawn, between
    /// the points that `one` says, with its holes closed flat. Nothing is read when it was said before.
    fn outside(&self, one: &[u32]) -> Result<f64, Refusal> {
        if let Some(outside) = self.outside {
            return Ok(outside);
        }
        let (rings, sides) = (self.rings(), self.sides());
        let centre = caps::middle(self.grid.iter().copied());
        let (mut volume, mut area) = (0.0, 0.0);
        let mut add = |corners: [DVec3; 3]| {
            let [a, b, c] = corners.map(|corner| corner - centre);
            volume += a.dot(b.cross(c));
            area += (b - a).cross(c - a).length();
        };
        let drawn = |at: usize| self.grid[one[at] as usize];
        for ring in 0..rings - 1 {
            for side in 0..sides {
                let next = self.next(side);
                let [a, b] = [side, next].map(|side| ring * sides + side);
                let quad = [a, b, b + sides, a + sides];
                for triangle in split(quad.map(|at| self.grid[at])) {
                    add(triangle.map(|corner| drawn(quad[corner])));
                }
            }
        }
        for (end, ring) in [(0, 0), (1, rings - 1)] {
            let (middle, triangles, _) = self.end(end);
            let corner = |side: usize| match side == sides {
                true => middle,
                false => drawn(ring * sides + side),
            };
            for triangle in triangles {
                add(triangle.map(corner));
            }
        }
        let far = self.grid.iter().map(|p| p.distance(centre));
        let far = far.fold(0.0, f64::max);
        if volume.abs() <= 1e-9 * area * far {
            return Err(Refusal::new(
                "it has no thickness, so nothing says which side is its outside",
            ));
        }
        let found = volume.signum();
        Ok(if self.flipped == Some(true) {
            -found
        } else {
            found
        })
    }

    /// Its points, as many as there are in its rings and the middles of its ends, its spots and its
    /// faces, turned out.
    fn faced(&mut self) -> Result<Faced, Refusal> {
        let one = self.welded();
        let outside = self.outside(&one)?;
        self.outside = Some(outside);
        let mut dressing = Dressing {
            points: self.grid.clone(),
            one,
            outside,
            spots: Vec::new(),
            faces: Vec::with_capacity(self.grid.len() * 2),
            skin: self,
        };
        dressing.make_faces();
        if dressing.faces.is_empty() {
            return Err(Refusal::new("its points are too near to each other"));
        }
        let Dressing {
            points,
            spots,
            faces,
            ..
        } = dressing;
        Ok((points, spots, faces))
    }

    pub fn dress(mut self) -> Result<Geometry, Refusal> {
        let (points, spots, faces) = self.faced()?;
        let (vertices, triangles) = finish(&points, &spots, &faces);
        Ok(Geometry {
            source: Source::Skin(self),
            vertices,
            triangles,
            marks: Vec::new(),
        })
    }

    /// The same as plain triangles, with their picture and their normals.
    pub fn faces(&self) -> Result<Mesh, Refusal> {
        #[cfg(test)]
        FACES_MADE.with(|made| made.set(made.get() + 1));
        let (points, spots, mut faces) = self.clone().faced()?;
        let (vertices, triangles) = finish(&points, &spots, &faces);
        for (face, vertices) in faces.iter_mut().zip(triangles) {
            face.spots = vertices;
        }
        Ok(Mesh::new(&points, &vertices, faces, self.is_open))
    }

    /// Gives `hash` all that it is, each number to the bit: what [`Self::faces`] makes of it, and so what a
    /// shape is broken from, is the same for two that give the same.
    pub fn hash_into(&self, hash: &mut Sha256) {
        // Whole: a field that is added is not left out of it.
        let Self {
            grid,
            round_rings,
            round_sides,
            loops,
            ends,
            is_open,
            outside,
            flipped,
        } = self;
        hash.update((grid.len() as u64).to_le_bytes());
        for number in grid.iter().flat_map(|point| point.to_array()) {
            hash.update(number.to_bits().to_le_bytes());
        }
        for round in [round_rings, round_sides] {
            hash.update((round.len() as u64).to_le_bytes());
            hash.update(round.iter().map(|&it| u8::from(it)).collect::<Vec<u8>>());
        }
        hash.update((loops.len() as u64).to_le_bytes());
        for &end in loops {
            hash.update((end as u64).to_le_bytes());
        }
        // A few numbers, or the triangles of a cap: Rust writes each number to the bit, -0 too.
        let outside = outside.map(f64::to_bits);
        let rest = format!("{ends:?} {is_open} {outside:?} {flipped:?}");
        hash.update(rest.as_bytes());
    }
}

#[cfg(test)]
thread_local! {
    /// How many times the faces of a skin were made on this thread: what is refused before them does
    /// not change it.
    pub(super) static FACES_MADE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A plane that a picture is laid on.
pub(super) struct Plane {
    right: DVec3,
    down: DVec3,
}

impl Plane {
    /// Seen from where `normal` points to. The right of the picture is as near as it can be to +X, or
    /// to the right of who looks at that side.
    pub fn facing(normal: DVec3) -> Self {
        let normal = normal.normalize_or(DVec3::Y);
        let wanted = if normal.x.abs() < 0.9 {
            DVec3::X
        } else {
            DVec3::NEG_Z * normal.x.signum()
        };
        let right = (wanted - normal * wanted.dot(normal)).normalize();
        Self {
            right,
            down: right.cross(normal),
        }
    }

    /// Where it is seen from.
    pub fn normal(&self) -> DVec3 {
        self.down.cross(self.right)
    }

    pub fn lay(&self, step: DVec3) -> DVec2 {
        DVec2::new(step.dot(self.right), step.dot(self.down))
    }

    /// The same, as long on the picture as it is on the shape.
    fn unroll(&self, step: DVec3) -> DVec2 {
        let (laid, length) = (self.lay(step), step.length());
        if laid.length() > 0.3 * length {
            laid * (length / laid.length())
        } else {
            laid
        }
    }
}

struct Dressing<'a> {
    skin: &'a Skin,
    /// Those of the rings, then the middles of the ends.
    points: Vec<DVec3>,
    one: Vec<u32>,
    outside: f64,
    spots: Vec<Spot>,
    faces: Vec<Face>,
}

/// A corner of a face: its point and its spot.
type Corner = (usize, usize);

impl Dressing<'_> {
    fn at(&self, ring: usize, side: usize) -> usize {
        let sides = self.skin.sides();
        ring * sides + side % sides
    }

    fn make_faces(&mut self) {
        let skin = self.skin;
        let rings = skin.rings();
        let mut ends_of_runs = [None, None];
        for sides in skin.loops() {
            for run in self.runs(sides, self.spots.len()) {
                let end = self.lay(&run);
                if let Some(end) = end {
                    let ring = if end == 0 { run.first } else { run.last };
                    ends_of_runs[end] = Some(self.spot(&run, ring, 0));
                }
                for ring in run.first..run.last {
                    for side in run.sides.clone() {
                        let next = skin.next(side);
                        // Its place in the loop, on the picture.
                        let at = side - run.sides.start;
                        let corner = |ring: usize, side: usize, at: usize| {
                            (self.at(ring, side), self.spot(&run, ring, at))
                        };
                        let quad = [
                            corner(ring, side, at),
                            corner(ring, next, at + 1),
                            corner(ring + 1, next, at + 1),
                            corner(ring + 1, side, at),
                        ];
                        let round = [
                            skin.round_rings[ring],
                            skin.round_sides[next],
                            skin.round_rings[ring + 1],
                            skin.round_sides[side],
                        ];
                        self.add_quad(quad, round);
                    }
                }
            }
        }
        for (end, ring) in [(0, 0), (1, rings - 1)] {
            self.add_end(end, ring, ends_of_runs[end]);
        }
    }

    /// The rings of a loop, cut where the picture has to be laid otherwise. Their spots start at
    /// `base`.
    fn runs(&self, sides: Range<usize>, mut base: usize) -> Vec<Run> {
        let rings = self.skin.rings();
        let perimeter = |ring: usize| -> f64 {
            let ring = &self.skin.ring(ring)[sides.clone()];
            let next = ring.iter().cycle().skip(1);
            ring.iter().zip(next).map(|(p, q)| p.distance(*q)).sum()
        };
        let perimeters: Vec<f64> = (0..rings).map(perimeter).collect();
        let mut runs: Vec<Run> = Vec::new();
        for ring in 0..rings - 1 {
            // Around a circle that closes in by 1, the way round loses 2 pi.
            let more = perimeters[ring + 1] - perimeters[ring];
            let is_flat = more.abs() > TAU * FLAT * self.length(ring, &sides);
            let grows = is_flat.then_some(more > 0.0);
            match runs.last_mut() {
                Some(run) if run.grows == grows => run.last = ring + 1,
                _ => runs.push(Run {
                    first: ring,
                    last: ring + 1,
                    grows,
                    base: 0,
                    sides: sides.clone(),
                }),
            }
        }
        for run in &mut runs {
            run.base = base;
            base += (run.last - run.first + 1) * (sides.len() + 1);
        }
        runs
    }

    /// The mean way from a ring to the next, along the points of a loop.
    fn length(&self, ring: usize, sides: &Range<usize>) -> f64 {
        let [from, to] = [ring, ring + 1].map(|ring| &self.skin.ring(ring)[sides.clone()]);
        let pairs = from.iter().zip(to);
        pairs.map(|(p, q)| p.distance(*q)).sum::<f64>() / sides.len() as f64
    }

    /// `side` is the place of the point in the loop of the run, and may be one more.
    fn spot(&self, run: &Run, ring: usize, side: usize) -> usize {
        let sides = run.sides.len();
        // Laid flat, the last point is the first one. Round the shape, it is a whole turn further.
        let side = if run.grows.is_some() {
            side % sides
        } else {
            side
        };
        run.base + (ring - run.first) * (sides + 1) + side
    }

    /// Gives a run its place on the picture. The end that is laid with it, if any.
    fn lay(&mut self, run: &Run) -> Option<usize> {
        let Some(grows) = run.grows else {
            self.wrap(run);
            return None;
        };
        let skin = self.skin;
        let rings = skin.rings();
        let sides = run.sides.len();
        let of_loop = move |ring: usize| &skin.ring(ring)[run.sides.clone()];
        // From the smallest ring outwards. An end with holes has points of other loops: it is laid by
        // itself.
        let (inner, end) = if grows { (run.first, 0) } else { (run.last, 1) };
        let is_closed = !matches!(skin.ends[end], End::Open) && !skin.is_holed();
        let end = (inner == end * (rings - 1) && is_closed).then_some(end);

        let mut normal = DVec3::ZERO;
        for ring in run.first..run.last {
            let (low, high) = (of_loop(ring), of_loop(ring + 1));
            for side in 0..sides {
                let next = (side + 1) % sides;
                normal += (high[next] - low[side]).cross(high[side] - low[next]);
            }
        }
        normal *= self.outside;
        let seed = of_loop(inner);
        let mut middle = caps::middle(seed.iter().copied());
        let mut is_fan = false;
        if let Some(end) = end {
            normal += self.area_of_end(end);
            if let End::Fan(centre) = self.skin.ends[end] {
                (middle, is_fan) = (centre, true);
            }
        }
        let plane = Plane::facing(normal);
        let from_middle = |&p: &DVec3| match is_fan {
            true => plane.unroll(p - middle),
            false => plane.lay(p - middle),
        };
        let mut laid: Vec<DVec2> = seed.iter().map(from_middle).collect();
        let count = (run.last - run.first + 1) * (sides + 1);
        let nowhere = Spot {
            uv: DVec2::ZERO,
            around: 0.0,
            piece: run.base as u32,
        };
        self.spots.resize(run.base + count, nowhere);
        let mut before = inner;
        for step in 0..=run.last - run.first {
            let ring = if grows { inner + step } else { inner - step };
            let ways = of_loop(before).iter().zip(of_loop(ring));
            for (side, (uv, (from, to))) in laid.iter_mut().zip(ways).enumerate() {
                *uv += plane.unroll(*to - *from);
                let spot = self.spot(run, ring, side);
                self.spots[spot].uv = *uv;
            }
            before = ring;
        }
        end
    }

    /// Lays the picture round the shape, up along it.
    fn wrap(&mut self, run: &Run) {
        let sides = run.sides.len();
        let lengths: Vec<f64> = (run.first..run.last)
            .map(|r| self.length(r, &run.sides))
            .collect();
        // One place for each side on all the rings, or the picture would lean: the mean one.
        let mut ways = vec![0.0; sides];
        let mut weights = 0.0;
        for ring in run.first..=run.last {
            let at = ring - run.first;
            let before = at.checked_sub(1).map_or(0.0, |before| lengths[before]);
            let weight = before + lengths.get(at).copied().unwrap_or(0.0) + 1e-12;
            weights += weight;
            let ring = &self.skin.ring(ring)[run.sides.clone()];
            let next = ring.iter().cycle().skip(1);
            for (way, (p, q)) in ways.iter_mut().zip(ring.iter().zip(next)) {
                *way += weight * p.distance(*q);
            }
        }
        let around = ways.iter().sum::<f64>() / weights;
        let mut v = 0.0;
        for ring in run.first..=run.last {
            let mut u = 0.0;
            for side in 0..=sides {
                let uv = DVec2::new(u * self.outside, v);
                self.spots.push(Spot {
                    uv,
                    around,
                    piece: run.base as u32,
                });
                u += ways.get(side).copied().unwrap_or(0.0) / weights;
            }
            // V goes down.
            v -= lengths.get(ring - run.first).copied().unwrap_or(0.0);
        }
    }

    /// Out of the shape, as long as twice the area.
    fn area_of_end(&self, end: usize) -> DVec3 {
        let (ring, way) = if end == 0 {
            (0, -1.0)
        } else {
            (self.skin.rings() - 1, 1.0)
        };
        let ring = self.skin.ring(ring);
        let of_loop = |sides: Range<usize>| {
            let ring = &ring[sides];
            caps::area(ring, caps::middle(ring.iter().copied()))
        };
        // Those of the holes are against that of the outline.
        let area = self.skin.loops().map(of_loop).reduce(|a, b| a + b);
        area.unwrap_or_default() * way * self.outside
    }

    /// `laid` is the first spot of its ring when the rings beside it are laid with it.
    fn add_end(&mut self, end: usize, ring: usize, laid: Option<usize>) {
        let skin = self.skin;
        let sides = skin.sides();
        let closing = &skin.ends[end];
        if matches!(closing, End::Open) {
            return;
        }
        let points = skin.ring(ring);
        let (middle, triangles, is_fan) = skin.end(end);
        let first = laid.unwrap_or_else(|| {
            let plane = Plane::facing(self.area_of_end(end));
            let first = self.spots.len();
            for &p in points {
                let step = p - middle;
                let uv = if is_fan {
                    plane.unroll(step)
                } else {
                    plane.lay(step)
                };
                self.spots.push(Spot {
                    uv,
                    around: 0.0,
                    piece: first as u32,
                });
            }
            first
        });
        // The point of a fan is the one after those of the ring.
        let centre = (self.points.len(), self.spots.len());
        if is_fan {
            self.points.push(middle);
            self.one.push(centre.0 as u32);
            self.spots.push(Spot {
                uv: DVec2::ZERO,
                around: 0.0,
                piece: self.spots[first].piece,
            });
        }
        let round = skin.round_rings[ring];
        // A side between two points of the ring that are not beside each other is in a cut end,
        // which is flat.
        let round = if is_fan {
            [round, false, false]
        } else {
            [round; 3]
        };
        for triangle in triangles {
            let corner = |side: usize| match side == sides {
                true => centre,
                false => (self.at(ring, side), first + side),
            };
            self.add(triangle.map(corner), round);
        }
    }

    /// Its corners in order, and whether the side from each to the next is round.
    fn add_quad(&mut self, [a, b, c, d]: [Corner; 4], [ab, bc, cd, da]: [bool; 4]) {
        let corners = [a, b, c, d];
        let first = self.faces.len();
        let triangles = split(corners.map(|(point, _)| self.points[point]));
        // The side across is inside the quad.
        let sides = [ab, bc, cd, da];
        for triangle in triangles {
            let round = [0, 1, 2].map(|side| {
                let (from, to) = (triangle[side], triangle[(side + 1) % 3]);
                to == (from + 1) % 4 && sides[from]
            });
            self.add(triangle.map(|corner| corners[corner]), round);
        }
        if let [one, other] = &mut self.faces[first..]
            && is_smooth(one.area, other.area)
        {
            // Whatever the way across, each corner weighs the same.
            let whole = one.area + other.area;
            (one.area, other.area) = (whole, whole);
            other.is_half = true;
        }
    }

    fn add(&mut self, corners: [Corner; 3], round: [bool; 3]) {
        let points = corners.map(|(point, _)| self.one[point]);
        if points[0] == points[1] || points[1] == points[2] || points[2] == points[0] {
            return;
        }
        let [a, b, c] = points.map(|point| self.points[point as usize]);
        let mut face = Face {
            points,
            spots: corners.map(|(_, spot)| spot as u32),
            round,
            area: (b - a).cross(c - a) * self.outside,
            is_half: false,
            cut: 0,
            mark: 0,
        };
        if self.outside < 0.0 {
            face.points.swap(1, 2);
            face.spots.swap(1, 2);
            face.round.swap(0, 2);
        }
        self.faces.push(face);
    }
}

/// The normals, then one vertex for each point that differs by its normal or its spot.
pub(super) fn finish(
    points: &[DVec3],
    spots: &[Spot],
    faces: &[Face],
) -> (Vec<Vertex>, Vec<[u32; 3]>) {
    let groups = smooth_corners(faces);
    let mut normals = vec![DVec3::ZERO; groups.len()];
    for (index, face) in faces.iter().enumerate() {
        for corner in 0..3 {
            let group = groups[index * 3 + corner];
            // Both halves of a quad say the same.
            let is_told =
                face.is_half && (0..3).any(|corner| groups[(index - 1) * 3 + corner] == group);
            if !is_told {
                normals[group as usize] += face.area;
            }
        }
    }
    let mut vertices = Vec::new();
    let mut known: HashMap<(u32, u32), u32> = HashMap::with_capacity(points.len());
    let mut triangles = Vec::with_capacity(faces.len());
    for (index, face) in faces.iter().enumerate() {
        triangles.push([0, 1, 2].map(|corner| {
            let (group, spot) = (groups[index * 3 + corner], face.spots[corner]);
            match known.entry((group, spot)) {
                Entry::Occupied(known) => *known.get(),
                Entry::Vacant(new) => {
                    let Spot { uv, around, piece } = spots[spot as usize];
                    vertices.push(Vertex {
                        place: points[face.points[corner] as usize],
                        normal: normals[group as usize].normalize_or(DVec3::Y),
                        uv,
                        around,
                        piece,
                    });
                    *new.insert(vertices.len() as u32 - 1)
                }
            }
        }));
    }
    // It may be kept for the next run: what it grew by is not held with it.
    vertices.shrink_to_fit();
    (vertices, triangles)
}

/// For each corner of each face, the first of those that share its normal: they are around one
/// point, and one goes from a face to the next without an edge.
fn smooth_corners(faces: &[Face]) -> Vec<u32> {
    let mut sides: Vec<(u32, u32, u32)> = Vec::with_capacity(faces.len() * 3);
    for (index, face) in (0_u32..).zip(faces) {
        for side in 0..3 {
            let (p, q) = (face.points[side], face.points[(side + 1) % 3]);
            sides.push((p.min(q), p.max(q), index * 3 + side as u32));
        }
    }
    sides.sort_unstable();
    let mut sets = Sets::new(faces.len() * 3);
    for pair in sides.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
        // Where more than two faces meet, nothing says which one goes on.
        let &[(p, q, one), (_, _, other)] = pair else {
            continue;
        };
        let [a, b] = [one, other].map(|side| &faces[side as usize / 3]);
        if a.cut != b.cut {
            continue;
        }
        let round = a.round[one as usize % 3] || b.round[other as usize % 3];
        if !round && !is_smooth(a.area, b.area) {
            continue;
        }
        for point in [p, q] {
            let corner = |face: u32| {
                let points = &faces[face as usize].points;
                let corner = points.iter().position(|&other| other == point);
                face * 3 + corner.unwrap_or(0) as u32
            };
            sets.join(corner(one / 3), corner(other / 3));
        }
    }
    let count = faces.len() as u32 * 3;
    (0..count).map(|corner| sets.find(corner)).collect()
}

/// The two triangles of a quad, by its corners in order: across the shortest way, and the same one
/// when both are as long.
pub(super) fn split([a, b, c, d]: [DVec3; 4]) -> [[usize; 3]; 2] {
    if b.distance(d) < a.distance(c) - 1e-9 {
        [[0, 1, 3], [1, 2, 3]]
    } else {
        [[0, 1, 2], [0, 2, 3]]
    }
}

/// Boxes around triangles, by halves of their list: the whole list, then each half, and so on. Those
/// that follow each other around a hole are near each other.
struct Boxes<'a> {
    points: &'a [DVec3],
    triangles: &'a [[u32; 3]],
    /// The whole list first.
    nodes: Vec<Node>,
}

/// Some triangles that follow each other, and the box around them.
struct Node {
    around: [DVec3; 2],
    triangles: Range<usize>,
    /// The places of the nodes of its halves. None when it is not cut in two.
    halves: Option<[usize; 2]>,
}

impl<'a> Boxes<'a> {
    fn new(points: &'a [DVec3], triangles: &'a [[u32; 3]]) -> Self {
        let mut boxes = Self {
            points,
            triangles,
            nodes: Vec::new(),
        };
        if !triangles.is_empty() {
            boxes.add(0..triangles.len());
        }
        boxes
    }

    fn add(&mut self, range: Range<usize>) -> usize {
        let at = self.nodes.len();
        let corners = self.triangles[range.clone()].iter().flatten();
        let corners = corners.map(|&corner| self.points[corner as usize]);
        let around = [DVec3::INFINITY, DVec3::NEG_INFINITY];
        let around = corners.fold(around, |[low, high], p| [low.min(p), high.max(p)]);
        self.nodes.push(Node {
            around,
            triangles: range.clone(),
            halves: None,
        });
        if range.len() > 4 {
            let middle = range.start + range.len() / 2;
            let first = self.add(range.start..middle);
            let second = self.add(middle..range.end);
            self.nodes[at].halves = Some([first, second]);
        }
        at
    }

    /// Whether one of the triangles whose box meets that of `corners` is such. `stack` is only lent.
    fn any(
        &self,
        corners: [DVec3; 3],
        stack: &mut Vec<usize>,
        such: impl Fn([u32; 3]) -> bool,
    ) -> bool {
        let [a, b, c] = corners;
        let (low, high) = (a.min(b).min(c), a.max(b).max(c));
        stack.clear();
        if !self.nodes.is_empty() {
            stack.push(0);
        }
        while let Some(at) = stack.pop() {
            let node = &self.nodes[at];
            let [from, to] = node.around;
            if from.cmpgt(high).any() || to.cmplt(low).any() {
                continue;
            }
            match node.halves {
                Some(halves) => stack.extend(halves),
                None => {
                    if self.triangles[node.triangles.clone()]
                        .iter()
                        .any(|&it| such(it))
                    {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// Whether two triangles go through each other: a side of one through the inside of the other. What
/// only touches, by a corner they share or in a plane, does not.
fn crosses(points: &[DVec3], one: [u32; 3], other: [u32; 3]) -> bool {
    let through = |a: [u32; 3], b: [u32; 3]| {
        let triangle = b.map(|at| points[at as usize]);
        (0..3).any(|side| {
            let ends = [a[side], a[(side + 1) % 3]];
            !ends.iter().any(|end| b.contains(end))
                && pierces(ends.map(|at| points[at as usize]), triangle)
        })
    };
    through(one, other) || through(other, one)
}

/// Whether a segment goes through the inside of a triangle, from one side of its plane to the other.
fn pierces([p, q]: [DVec3; 2], [a, b, c]: [DVec3; 3]) -> bool {
    let side = |[w, x, y, z]: [DVec3; 4]| -> i8 {
        let (u, v, t) = (x - w, y - w, z - w);
        let volume = u.cross(v).dot(t);
        // What rounding leaves of a point that is in the plane is no side.
        if volume.abs() <= 1e-10 * u.length() * v.length() * t.length() {
            0
        } else if volume > 0.0 {
            1
        } else {
            -1
        }
    };
    if side([a, b, c, p]) * side([a, b, c, q]) >= 0 {
        return false;
    }
    let around = [side([p, q, a, b]), side([p, q, b, c]), side([p, q, c, a])];
    around[0] != 0 && around.iter().all(|&it| it == around[0])
}

/// Whether two faces turn by less than 40 degrees. Not when one has no area: it has no direction.
fn is_smooth(a: DVec3, b: DVec3) -> bool {
    a.normalize_or_zero().dot(b.normalize_or_zero()) > SMOOTH
}
