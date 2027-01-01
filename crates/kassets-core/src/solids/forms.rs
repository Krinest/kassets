//! What a script asks for, made into rings.

use std::f64::consts::TAU;

use glam::{DVec2, DVec3};

use super::lines::{corners, steps};
use super::place::sin_cos;
use super::skin::Skin;
use super::{
    Budget, Detail, NEAR, Refusal, SMALLEST, Said, Solid, grouped, not_negative, number, size,
};
use super::{caps, holes};

/// The most sides of something round, when the script says how many.
const MOST_SIDES: f64 = 10_000.0;

/// Which ends of a skin are left open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Open {
    #[default]
    None,
    Start,
    End,
    Both,
}

/// A box around its middle. `round` is the radius of all its edges.
pub fn cuboid(
    [width, height, depth]: [f64; 3],
    round: f64,
    detail: Detail,
    budget: &mut Budget,
) -> Result<Solid, Refusal> {
    let width = size(format_args!("the width"), width)?;
    let height = size(format_args!("the height"), height)?;
    let depth = size(format_args!("the depth"), depth)?;
    let round = rounding(round, width.min(height).min(depth) / 2.0)?;
    let section = Section::new(round, detail);
    let ring = |inset: f64, y: f64| {
        section
            .ring(width, depth, inset)
            .map(move |at| DVec3::new(at.x, y, at.y))
    };
    let rims = rims(round, detail);
    budget.take_skin(rims.len() * 2, section.sides())?;
    let low = rims.iter();
    let low = low.flat_map(|rim| ring(rim.inset, rim.height - height / 2.0));
    let high = rims.iter().rev();
    let high = high.flat_map(|rim| ring(rim.inset, height / 2.0 - rim.height));
    let grid = low.chain(high).collect();
    let is_round = round > 0.0;
    let round_rings = vec![is_round; rims.len() * 2];
    Solid::new(Skin::new(
        grid,
        round_rings,
        vec![is_round; section.sides()],
        Open::None,
    )?)
}

/// A line of `[radius, height, round]` turned around Y, `round` being the radius of the corner
/// there. It is closed flat at both ends. `sides` is found from the detail when it is not given.
pub fn turned(
    line: &[[f64; 3]],
    sides: Option<f64>,
    detail: Detail,
    budget: &mut Budget,
) -> Result<Solid, Refusal> {
    at_least(2, line.len(), "points")?;
    let mut points = Vec::with_capacity(line.len());
    for (index, &[radius, height, round]) in line.iter().enumerate() {
        let n = index + 1;
        let radius = not_negative(
            format_args!("the distance to the axis of point {n}"),
            radius,
        )?;
        let height = number(format_args!("the height of point {n}"), height)?;
        let round = not_negative(format_args!("the radius of point {n}"), round)?;
        points.push((DVec3::new(radius, height, 0.0), round));
    }
    let widest = points.iter().map(|(at, _)| at.x).fold(0.0, f64::max);
    if widest < SMALLEST {
        return Err(Refusal::new("the line is all on the axis"));
    }
    let corners = corners(&points, detail, 180.0)?;
    let count = match sides {
        Some(sides) => whole_sides(sides)?,
        // By fours, so that it is as wide as it says along both axes.
        None => steps(detail, widest, TAU).max(8).next_multiple_of(4),
    };
    let rings: usize = corners.iter().map(|corner| corner.count()).sum();
    budget.take_skin(rings, count)?;
    let circle: Vec<_> = (0..count)
        .map(|side| sin_cos(360.0 * side as f64 / count as f64))
        .collect();
    let mut grid = Vec::with_capacity(rings * count);
    let mut round_rings = Vec::with_capacity(rings);
    for (at, is_round) in corners.iter().flat_map(|corner| corner.points()) {
        let around = |&(s, c): &(f64, f64)| DVec3::new(at.x * c, at.y, at.x * s);
        grid.extend(circle.iter().map(around));
        round_rings.push(is_round);
    }
    // Who says how many sides may want them seen: six of them are a nut.
    let round_sides = vec![sides.is_none(); count];
    let mut solid = Solid::new(Skin::new(grid, round_rings, round_sides, Open::None)?)?;
    solid.made.turned = Some(count);
    Ok(solid)
}

/// What [`swept`] makes a bar from.
#[derive(Clone, Copy, Debug)]
pub struct Bar<'a> {
    /// `[x, y, z, round]`, `round` being the radius of the corner there.
    pub line: &'a [[f64; 4]],
    /// The way its width goes.
    pub side: [f64; 3],
    /// At regular places along the line, from its start to its end. One of them is for all of it.
    pub widths: &'a [f64],
    pub heights: &'a [f64],
    /// The radius of its edges.
    pub round: f64,
    /// How far its rounded ends go past the line.
    pub ends: f64,
}

/// A bar along a line.
pub fn swept(bar: &Bar, detail: Detail, budget: &mut Budget) -> Result<Solid, Refusal> {
    at_least(2, bar.line.len(), "points")?;
    let mut points = Vec::with_capacity(bar.line.len());
    for (index, &[x, y, z, round]) in bar.line.iter().enumerate() {
        let n = index + 1;
        let place = |v| number(format_args!("a number of point {n}"), v);
        let at = DVec3::new(place(x)?, place(y)?, place(z)?);
        let round = not_negative(format_args!("the radius of point {n}"), round)?;
        points.push((at, round));
    }
    let [x, y, z] = bar.side;
    let place = |v| number(format_args!("a number of the side"), v);
    let side = DVec3::new(place(x)?, place(y)?, place(z)?);
    let Some(side) = side.try_normalize() else {
        return Err(Refusal::new(
            "the side goes nowhere: its three numbers are 0",
        ));
    };
    let least = sizes("width", bar.widths)?.min(sizes("height", bar.heights)?);
    let round = rounding(bar.round, least / 2.0)?;
    let ends = not_negative(format_args!("the rounding of the ends"), bar.ends)?;
    let ends = if ends < SMALLEST { 0.0 } else { ends };
    let of_ends = [bar.widths, bar.heights]
        .into_iter()
        .flat_map(|sizes| [sizes[0], sizes[sizes.len() - 1]]);
    let room = of_ends.fold(f64::MAX, f64::min) / 2.0;
    if ends > room + 1e-9 {
        let (ends, room) = (Said(ends), Said(room));
        return Err(Refusal::new(format!(
            "the rounding of the ends is {ends}, and there is room for {room}"
        )));
    }

    let corners = corners(&points, detail, 150.0)?;
    let section = Section::new(round, detail);
    let rims = rims(ends, detail);
    // Those of an end that is not round are the end itself.
    let past = rims.len() - 1;
    let on_line: usize = corners.iter().map(|corner| corner.count()).sum();
    let between = bar.widths.len().saturating_add(bar.heights.len());
    let most = on_line.saturating_add(between).saturating_add(past * 2);
    budget.take_skin(most, section.sides())?;

    let mut line: Vec<_> = corners.iter().flat_map(|corner| corner.points()).collect();
    // An arc may end where the next one starts.
    line.dedup_by(|b, a| b.0.distance(a.0) < NEAR);
    if line.len() < 2 {
        return Err(Refusal::new("the line is too short"));
    }
    let line = with_sizes(&line, bar);
    let last = line.len() - 1;
    let mut grid = Vec::with_capacity(most * section.sides());
    let mut round_rings = Vec::with_capacity(most);
    for (index, stop) in line.iter().enumerate() {
        let way = |from: usize| (line[from + 1].at - line[from].at).normalize();
        let before = Frame::new(way(index.saturating_sub(1)), side)?;
        let after = Frame::new(way(index.min(last - 1)), side)?;
        let sharing = (before.along + after.along).normalize();
        let ring = |inset: f64, past: f64| {
            section.ring(stop.width, stop.height, inset).map(move |at| {
                // Where both bars meet, their edges meet too.
                let one = before.cut(at, sharing);
                let other = after.cut(at, sharing);
                stop.at + (one + other) / 2.0 + sharing * past
            })
        };
        let is_end = index == 0 || index == last;
        if index == 0 {
            for rim in &rims[..past] {
                grid.extend(ring(rim.inset, rim.height - ends));
            }
        }
        grid.extend(ring(0.0, 0.0));
        if index == last {
            for rim in rims[..past].iter().rev() {
                grid.extend(ring(rim.inset, ends - rim.height));
            }
        }
        if is_end {
            round_rings.extend(vec![true; past]);
        }
        round_rings.push(stop.is_round || (is_end && past > 0));
    }
    let round_sides = vec![round > 0.0; section.sides()];
    Solid::new(Skin::new(grid, round_rings, round_sides, Open::None)?)
}

/// A flat outline of `[x, y, z]`, made thick upwards from its own height, with holes of the same kind
/// through it. `round` is the radius of its edges, below and above, and of the rims of its holes.
pub fn extruded(
    outline: &[[f64; 3]],
    holes: &[Vec<[f64; 3]>],
    height: f64,
    round: f64,
    detail: Detail,
    budget: &mut Budget,
) -> Result<Solid, Refusal> {
    at_least(3, outline.len(), "points")?;
    let height = size(format_args!("the height"), height)?;
    let round = rounding(round, height / 2.0)?;
    let rims = rims(round, detail);
    let points = outline.len() + holes.iter().map(Vec::len).sum::<usize>();
    budget.take_skin(rims.len() * 2, points)?;
    let points = places(outline)?;
    let floor = points[0].y;
    if let Some(index) = points.iter().position(|p| (p.y - floor).abs() > NEAR) {
        let (n, y, floor) = (index + 1, Said(points[index].y), Said(floor));
        return Err(Refusal::new(format!(
            "the outline is not flat: point 1 is at the height {floor} and point {n} at {y}"
        )));
    }
    let flat = apart(&points);
    if flat.len() < 3 {
        return Err(Refusal::new("the outline has no area"));
    }
    let turns = area(&flat);
    let mut rings = vec![flat];
    for (index, hole) in holes.iter().enumerate() {
        let n = index + 1;
        let in_hole = |refusal: Refusal| Refusal {
            what: format!("in hole {n}, {}", refusal.what),
            ..refusal
        };
        at_least(3, hole.len(), "points").map_err(in_hole)?;
        let points = places(hole).map_err(in_hole)?;
        if let Some(index) = points.iter().position(|p| (p.y - floor).abs() > NEAR) {
            let (at, y, floor) = (index + 1, Said(points[index].y), Said(floor));
            return Err(Refusal::new(format!(
                "hole {n} is not in the plane of the outline: point 1 of the outline is at the height {floor} and point {at} of the hole at {y}"
            )));
        }
        let mut flat = apart(&points);
        let area = area(&flat);
        if flat.len() < 3 || area.abs() < NEAR * NEAR {
            return Err(Refusal::new(format!("hole {n} has no area")));
        }
        // The other way from the outline: its faces look into it.
        if (area > 0.0) == (turns > 0.0) {
            flat.reverse();
        }
        rings.push(flat);
    }
    if !holes.is_empty() {
        caps::at_most_with_holes(rings.iter().map(Vec::len).sum())?;
    }
    let mut ways = Vec::with_capacity(rings.len());
    for (index, ring) in rings.iter().enumerate() {
        ways.push(match (round > 0.0, index) {
            (false, _) => vec![DVec2::ZERO; ring.len()],
            (true, 0) => inwards(ring, round, "the outline", 1.0)?,
            // Into what is around it: it is wider at its ends.
            (true, _) => inwards(ring, round, &format!("hole {index}"), -1.0)?,
        });
    }
    let ring = |inset: f64, y: f64| {
        let points = rings.iter().zip(&ways);
        let points = points.flat_map(|(ring, ways)| ring.iter().zip(ways));
        points.map(move |(&(_, at), &inwards)| {
            let at = at + inwards * inset;
            DVec3::new(at.x, y, at.y)
        })
    };
    if !holes.is_empty() {
        let flat = |inset: f64| -> Vec<Vec<DVec2>> {
            let ring = |(ring, ways): (&Vec<(usize, DVec2)>, &Vec<DVec2>)| -> Vec<DVec2> {
                let points = ring.iter().zip(ways);
                points.map(|(&(_, at), &way)| at + way * inset).collect()
            };
            rings.iter().zip(&ways).map(ring).collect()
        };
        if let Some(wrong) = holes::wrong(&flat(0.0)) {
            return Err(Refusal::new(wrong));
        }
        if round > 0.0
            && let Some(wrong) = holes::wrong(&flat(round))
        {
            let round = Said(round);
            return Err(Refusal::new(format!(
                "\"round\" is {round}, and with it {wrong} at the ends"
            )));
        }
    }
    let low = rims.iter();
    let low = low.flat_map(|rim| ring(rim.inset, floor + rim.height));
    let high = rims.iter().rev();
    let high = high.flat_map(|rim| ring(rim.inset, floor + height - rim.height));
    let grid: Vec<_> = low.chain(high).collect();
    let round_rings = vec![round > 0.0; rims.len() * 2];
    let sides = rings.iter().map(Vec::len).sum();
    let round_sides = vec![false; sides];
    if holes.is_empty() {
        return Solid::new(Skin::new(grid, round_rings, round_sides, Open::None)?);
    }
    let loops = rings.iter().scan(0, |end, ring| {
        *end += ring.len();
        Some(*end)
    });
    let loops = loops.collect();
    Solid::new(Skin::holed(grid, round_rings, round_sides, loops)?)
}

/// The points of a flat ring that are apart from the one before, with their numbers from 1, on the
/// ground.
fn apart(points: &[DVec3]) -> Vec<(usize, DVec2)> {
    let mut flat: Vec<(usize, DVec2)> = Vec::with_capacity(points.len());
    for (index, at) in points.iter().enumerate() {
        let at = DVec2::new(at.x, at.z);
        if flat
            .last()
            .is_none_or(|(_, last)| last.distance(at) >= NEAR)
        {
            flat.push((index + 1, at));
        }
    }
    while flat.len() > 1 && flat[flat.len() - 1].1.distance(flat[0].1) < NEAR {
        flat.pop();
    }
    flat
}

/// Twice the area of a flat ring, more than 0 when it turns one way.
fn area(ring: &[(usize, DVec2)]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).map(|(p, q)| p.1.perp_dot(q.1)).sum()
}

/// A skin over rings of as many points, closed flat where it is not left open.
pub fn skin(rings: &[Vec<[f64; 3]>], open: Open, budget: &mut Budget) -> Result<Solid, Refusal> {
    Solid::new(skin_of(rings, open, budget)?)
}

/// The same, with the side its author said: the other one than its volume says when `flip`. Only a
/// skin that is left open is asked.
pub fn flipped_skin(
    rings: &[Vec<[f64; 3]>],
    open: Open,
    flip: bool,
    budget: &mut Budget,
) -> Result<Solid, Refusal> {
    let mut skin = skin_of(rings, open, budget)?;
    if !skin.is_open() {
        return Err(Refusal::new(
            "\"flip\" is only for a skin that is left open: the outside of a closed one is that of its volume",
        ));
    }
    skin.flip(flip);
    Solid::new(skin)
}

fn skin_of(rings: &[Vec<[f64; 3]>], open: Open, budget: &mut Budget) -> Result<Skin, Refusal> {
    at_least(2, rings.len(), "rings")?;
    let sides = rings[0].len();
    at_least(3, sides, "points in a ring")?;
    if let Some(index) = rings.iter().position(|ring| ring.len() != sides) {
        let (n, other) = (index + 1, rings[index].len());
        return Err(Refusal::new(format!(
            "the rings have as many points as each other: the first has {}, and ring {n} has {}",
            grouped(sides as u64),
            grouped(other as u64)
        )));
    }
    budget.take_skin(rings.len(), sides)?;
    let mut grid = Vec::with_capacity(rings.len() * sides);
    for (index, ring) in rings.iter().enumerate() {
        let of_ring = |refusal: Refusal| Refusal {
            what: format!("in ring {}, {}", index + 1, refusal.what),
            ..refusal
        };
        grid.extend(places(ring).map_err(of_ring)?);
    }
    let round_rings = vec![false; rings.len()];
    Skin::new(grid, round_rings, vec![false; sides], open)
}

/// How [`ring`] goes around.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outline {
    /// 2 for an ellipse. Above, nearer and nearer to a rectangle whose corners are round.
    pub soft: f64,
    /// The share by which it is wider in front, and narrower behind.
    pub taper: f64,
    /// Found from the detail when it is not given.
    pub sides: Option<f64>,
}

impl Default for Outline {
    fn default() -> Self {
        Self {
            soft: 2.0,
            taper: 0.0,
            sides: None,
        }
    }
}

/// The points of a ring around Y, closer to each other in its corners. The first one is on the side
/// of +X.
pub fn ring(
    width: f64,
    depth: f64,
    y: f64,
    outline: Outline,
    detail: Detail,
) -> Result<Vec<[f64; 3]>, Refusal> {
    let a = size(format_args!("the width"), width)? / 2.0;
    let b = size(format_args!("the depth"), depth)? / 2.0;
    let y = number(format_args!("the height"), y)?;
    let Outline { soft, taper, sides } = outline;
    let soft = number(format_args!("\"soft\""), soft)?;
    if !(1.0..=100.0).contains(&soft) {
        let soft = Said(soft);
        return Err(Refusal::new(format!("\"soft\" is {soft}: from 1 to 100")));
    }
    let taper = number(format_args!("\"taper\""), taper)?;
    if taper.abs() >= 1.0 {
        let taper = Said(taper);
        return Err(Refusal::new(format!(
            "\"taper\" is {taper}: it is between -1 and 1"
        )));
    }
    let count = match (sides, detail) {
        (Some(sides), _) => whole_sides(sides)?,
        (None, Detail::Fine) => 64,
        (None, Detail::Light) => 20,
    };

    // A quarter of it, and how far along each of its points is: by the way, and by the turn.
    const SAMPLES: usize = 256;
    const TURN: f64 = 1.6;
    let quarter: Vec<DVec2> = (0..=SAMPLES)
        .map(|sample| {
            let (s, c) = sin_cos(90.0 * sample as f64 / SAMPLES as f64);
            DVec2::new(a * libm::pow(c, 2.0 / soft), b * libm::pow(s, 2.0 / soft))
        })
        .collect();
    let steps: Vec<DVec2> = quarter.windows(2).map(|pair| pair[1] - pair[0]).collect();
    let whole: f64 = steps.iter().map(|step| step.length()).sum::<f64>() * 4.0;
    let mut angles = vec![TAU / 4.0];
    for step in &steps {
        let last = angles[angles.len() - 1];
        let is_seen = step.length() > 1e-15;
        angles.push(if is_seen {
            libm::atan2(step.y, step.x)
        } else {
            last
        });
    }
    angles.push(TAU / 2.0);
    let turns: Vec<f64> = angles
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .collect();
    let mut shares = vec![0.0];
    for (index, step) in steps.iter().enumerate() {
        // Half of what it turns at each of its points. The first and the last turn of a quarter are
        // already halves: the next quarter has the other one.
        let half = |turn: usize| {
            let is_shared = turn > 0 && turn < SAMPLES;
            turns[turn] * if is_shared { 0.5 } else { 1.0 }
        };
        let turn = half(index) + half(index + 1);
        shares.push(shares[index] + step.length() / whole + turn / TAU * TURN);
    }
    let points = (0..count).map(|side| {
        let at = 4.0 * side as f64 / count as f64;
        let (which, share) = (at as usize, at.fract());
        // Every other quarter is gone through from its end.
        let share = if which % 2 == 1 { 1.0 - share } else { share };
        let share = share * shares[SAMPLES];
        let next = shares.partition_point(|&s| s <= share).clamp(1, SAMPLES);
        let (low, high) = (shares[next - 1], shares[next]);
        let along = if high > low {
            (share - low) / (high - low)
        } else {
            0.0
        };
        let point = quarter[next - 1] + steps[next - 1] * along;
        let x = if matches!(which, 1 | 2) {
            -point.x
        } else {
            point.x
        };
        let z = if which >= 2 { -point.y } else { point.y };
        [x * (1.0 + taper * z / b), y, z]
    });
    Ok(points.collect())
}

fn at_least(least: usize, count: usize, what: &str) -> Result<(), Refusal> {
    if count < least {
        return Err(Refusal::new(format!(
            "at least {least} {what} are asked for, and here are {count}"
        )));
    }
    Ok(())
}

fn whole_sides(sides: f64) -> Result<usize, Refusal> {
    if sides.fract() == 0.0 && (3.0..=MOST_SIDES).contains(&sides) {
        return Ok(sides as usize);
    }
    let most = grouped(MOST_SIDES as u64);
    let said = if sides.is_finite() {
        Said(sides).to_string()
    } else {
        "not a number that can be counted".to_owned()
    };
    Err(Refusal::new(format!(
        "\"sides\" is {said}: a whole number from 3 to {most}"
    )))
}

/// The radius of an edge: nothing, when nobody would see it.
fn rounding(round: f64, room: f64) -> Result<f64, Refusal> {
    let round = not_negative(format_args!("\"round\""), round)?;
    if round > room + 1e-9 {
        let (round, room) = (Said(round), Said(room));
        return Err(Refusal::new(format!(
            "\"round\" is {round}, and there is room for {room}"
        )));
    }
    Ok(if round < SMALLEST {
        0.0
    } else {
        round.min(room)
    })
}

/// The smallest of the sizes along a line.
fn sizes(what: &str, sizes: &[f64]) -> Result<f64, Refusal> {
    if sizes.is_empty() {
        return Err(Refusal::new(format!("the list of the {what}s is empty")));
    }
    let mut least = f64::MAX;
    for (index, &v) in sizes.iter().enumerate() {
        least = least.min(if sizes.len() == 1 {
            size(format_args!("the {what}"), v)?
        } else {
            size(format_args!("{what} {} of the list", index + 1), v)?
        });
    }
    Ok(least)
}

fn places(points: &[[f64; 3]]) -> Result<Vec<DVec3>, Refusal> {
    let mut places = Vec::with_capacity(points.len());
    for (index, &[x, y, z]) in points.iter().enumerate() {
        let place = |v| number(format_args!("a number of point {}", index + 1), v);
        places.push(DVec3::new(place(x)?, place(y)?, place(z)?));
    }
    Ok(places)
}

/// A ring of a rounded edge: how far in it is, and how far from the end.
struct Rim {
    inset: f64,
    height: f64,
}

/// Those of an edge, from the end to where it is over. One when it is sharp.
fn rims(round: f64, detail: Detail) -> Vec<Rim> {
    if round == 0.0 {
        return vec![Rim {
            inset: 0.0,
            height: 0.0,
        }];
    }
    let count = steps(detail, round, TAU / 4.0);
    (0..=count)
        .map(|step| {
            let (s, c) = sin_cos(90.0 * step as f64 / count as f64);
            Rim {
                inset: round * (1.0 - s),
                height: round * (1.0 - c),
            }
        })
        .collect()
}

/// A rectangle with round corners.
struct Section {
    round: f64,
    /// Which corner each point is in, and where from its middle for a radius of 1.
    points: Vec<(DVec2, DVec2)>,
}

impl Section {
    fn new(round: f64, detail: Detail) -> Self {
        let corners = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
        let corners = corners.map(|(x, y)| DVec2::new(x, y));
        let count = if round > 0.0 {
            steps(detail, round, TAU / 4.0)
        } else {
            0
        };
        let mut points = Vec::with_capacity(4 * (count + 1));
        for (index, corner) in corners.into_iter().enumerate() {
            for step in 0..=count {
                let way = step as f64 / count.max(1) as f64;
                let (s, c) = sin_cos(90.0 * (index as f64 + way));
                points.push((corner, DVec2::new(c, s)));
            }
        }
        Self { round, points }
    }

    fn sides(&self) -> usize {
        self.points.len()
    }

    /// `inset`: how much smaller it is on each side, its corners included.
    fn ring(&self, width: f64, height: f64, inset: f64) -> impl Iterator<Item = DVec2> + '_ {
        let round = (self.round - inset).max(0.0);
        let half = DVec2::new(width, height) / 2.0 - inset - round;
        let half = half.max(DVec2::ZERO);
        let points = self.points.iter();
        points.map(move |&(corner, out)| corner * half + out * round)
    }
}

/// The section of a bar on one straight piece of its line.
#[derive(Clone, Copy)]
struct Frame {
    along: DVec3,
    side: DVec3,
    up: DVec3,
}

impl Frame {
    fn new(along: DVec3, side: DVec3) -> Result<Self, Refusal> {
        let side = side - along * side.dot(along);
        if side.length() < 0.05 {
            return Err(Refusal::new(
                "the line goes the way of its side: the side is the way the width goes, across the line",
            ));
        }
        let side = side.normalize();
        Ok(Self {
            along,
            side,
            up: along.cross(side),
        })
    }

    /// Where the edge of the bar that is at this place of its section meets a plane through the line.
    fn cut(&self, at: DVec2, plane: DVec3) -> DVec3 {
        let across = self.side * at.x + self.up * at.y;
        across - self.along * lean(across, self.along, plane)
    }
}

/// How far back along a line a plane through one of its points is, from a place across it.
pub(super) fn lean(across: DVec3, along: DVec3, plane: DVec3) -> f64 {
    across.dot(plane) / along.dot(plane)
}

/// A place along a bar.
struct Stop {
    at: DVec3,
    is_round: bool,
    width: f64,
    height: f64,
}

/// The points of a bar with its size at each. Where a size of a list falls between two points, there
/// is one more: a straight bar may be thinner in its middle.
fn with_sizes(line: &[(DVec3, bool)], bar: &Bar) -> Vec<Stop> {
    let mut ways = vec![0.0];
    for pair in line.windows(2) {
        ways.push(ways[ways.len() - 1] + pair[0].0.distance(pair[1].0));
    }
    let whole = ways[ways.len() - 1];
    let mut wanted = Vec::new();
    for sizes in [bar.widths, bar.heights] {
        let count = (sizes.len() - 1) as f64;
        for step in 1..sizes.len().max(1) - 1 {
            let share = step as f64 / count;
            let next = ways.partition_point(|&way| way < share * whole);
            let near = |at: usize| (ways[at] / whole - share).abs() < (0.25 / count).max(0.001);
            // The one that is there will do.
            if next > 0 && next < ways.len() && !near(next) && !near(next - 1) {
                wanted.push((share * whole, next));
            }
        }
    }
    wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
    wanted.dedup_by(|b, a| b.0 - a.0 < 0.001 * whole);

    let stop = |at: DVec3, way: f64, is_round: bool| Stop {
        at,
        is_round,
        width: along(bar.widths, way / whole),
        height: along(bar.heights, way / whole),
    };
    let mut stops = Vec::with_capacity(line.len() + wanted.len());
    let mut wanted = wanted.into_iter().peekable();
    for (index, &(at, is_round)) in line.iter().enumerate() {
        while let Some((way, _)) = wanted.next_if(|&(_, next)| next == index) {
            let (from, to) = (ways[index - 1], ways[index]);
            let before = line[index - 1].0;
            let place = before.lerp(at, (way - from) / (to - from));
            stops.push(stop(place, way, false));
        }
        stops.push(stop(at, ways[index], is_round));
    }
    stops
}

/// The size at a share of the line, between those of the list around it.
fn along(sizes: &[f64], share: f64) -> f64 {
    let place = share.clamp(0.0, 1.0) * (sizes.len() - 1) as f64;
    let before = (place as usize).min(sizes.len().max(2) - 2);
    match sizes.get(before + 1) {
        Some(next) => sizes[before] + (next - sizes[before]) * (place - before as f64),
        None => sizes[before],
    }
}

/// How each point of an outline moves when all its sides go in by 1, or why they cannot go in by
/// `round`. `way` is -1 for them to go out. `name` is that of the outline in a sentence.
fn inwards(
    outline: &[(usize, DVec2)],
    round: f64,
    name: &str,
    way: f64,
) -> Result<Vec<DVec2>, Refusal> {
    let count = outline.len();
    let at = |index: usize| outline[index % count].1;
    let sides = (0..count).map(|index| at(index + 1) - at(index));
    let sides: Vec<DVec2> = sides.collect();
    let area: f64 = (0..count)
        .map(|index| at(index).perp_dot(at(index + 1)))
        .sum();
    // To the left of who goes around it anticlockwise.
    let inside = |side: DVec2| side.normalize().perp() * area.signum() * way;
    let mut ways = Vec::with_capacity(count);
    for (index, &(number, _)) in outline.iter().enumerate() {
        let one = inside(sides[(index + count - 1) % count]);
        let other = inside(sides[index]);
        let shared = 1.0 + one.dot(other);
        if shared < 0.01 {
            return Err(Refusal::new(format!(
                "{name} goes back on itself at point {number}"
            )));
        }
        ways.push((one + other) / shared);
    }
    for (index, &(number, _)) in outline.iter().enumerate() {
        // How much shorter the side gets when it goes in by 1.
        let shorter = (ways[index] - ways[(index + 1) % count]).dot(sides[index].normalize());
        let length = sides[index].length();
        if shorter * round > length + 1e-9 {
            let (round, room) = (Said(round), Said(length / shorter));
            return Err(Refusal::new(format!(
                "\"round\" is {round}, and there is room for {room} at point {number} of {name}"
            )));
        }
    }
    Ok(ways)
}
