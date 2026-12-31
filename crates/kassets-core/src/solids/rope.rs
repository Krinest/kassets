//! A rope: a round tube along a line that hangs through its points, and the line itself, for a game to bend.
//! `docs/ropes.md` says it for whoever writes one.
//!
//! A line that hangs by its own weight is a catenary. Between two points, the one of a given length is found step
//! by step, then cut in even steps of its length: so the metres before each point are those of the true curve. Its
//! sines are those of `libm`, as for the other shapes: the same bits on every machine.

use std::sync::Arc;

use glam::DVec3;

use super::lines::steps;
use super::place::sin_cos;
use super::skin::Skin;
use super::{Budget, Detail, Open, Refusal, Said, Solid, number, size};

/// A length that is as long as the way, to this, is a taut rope.
const TAUT: f64 = 1e-5;
/// The least distance between two points of a rope, in metres.
const SHORTEST: f64 = 1e-3;
/// How many steps a stretch has, at least and at most.
const LEAST_STEPS: usize = 16;
const MOST_STEPS: usize = 256;

/// What `ka.rope` makes a rope from.
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    pub points: &'a [[f64; 3]],
    /// Across it.
    pub width: f64,
    /// Empty for a taut rope, one for the whole, or one from each point to the next.
    pub lengths: &'a [f64],
}

/// The line of a rope, where its shape is.
#[derive(Clone, Debug, PartialEq)]
pub struct Rope {
    /// Across it, in metres.
    pub width: f64,
    /// `x`, `y`, `z`, then how many metres of rope there are before the point.
    pub line: Vec<[f64; 4]>,
}

/// What a shape keeps of the rope it is, in its own space.
#[derive(Clone, Debug)]
pub(super) struct Line {
    pub width: f64,
    pub points: Vec<DVec3>,
    pub metres: Vec<f64>,
}

/// A stretch from one point to the next, once its length is known.
struct Stretch {
    from: DVec3,
    to: DVec3,
    length: f64,
    /// Of the catenary, None for a taut one.
    hangs: Option<Hanging>,
    steps: usize,
}

/// A catenary from the start of a stretch, in the plane of its two points: `x` across, `y` up.
#[derive(Clone, Copy)]
struct Hanging {
    a: f64,
    /// The slope of the curve at the start, as `sinh`.
    start: f64,
}

/// A rope, along the line that its points and lengths give.
pub fn rope(asked: &Asked, detail: Detail, budget: &mut Budget) -> Result<Solid, Refusal> {
    let count = asked.points.len();
    if count < 2 {
        return Err(Refusal::new(format!(
            "at least 2 points are asked for, and here are {count}"
        )));
    }
    let width = size(format_args!("the width"), asked.width)?;
    let stretches = count - 1;
    let lengths = asked.lengths;
    if lengths.len() > 1 && lengths.len() != stretches {
        let said = lengths.len();
        return Err(Refusal::new(format!(
            "it has {count} points and {said} lengths: give one for the whole, or {stretches}, one from each point to the next"
        )));
    }
    let sides = steps(detail, width / 2.0, std::f64::consts::TAU)
        .max(8)
        .next_multiple_of(4);
    // A million points is refused before any is looked at.
    budget
        .clone()
        .take_skin(stretches.saturating_mul(LEAST_STEPS) + 1, sides)?;
    let mut points = Vec::with_capacity(count);
    for (index, &[x, y, z]) in asked.points.iter().enumerate() {
        let n = index + 1;
        let place = |v| number(format_args!("a number of point {n}"), v);
        points.push(DVec3::new(place(x)?, place(y)?, place(z)?));
    }
    let apart: Vec<f64> = points.windows(2).map(|it| it[0].distance(it[1])).collect();
    if let Some(at) = apart.iter().position(|far| *far < SHORTEST) {
        let (one, other, far) = (at + 1, at + 2, Said(apart[at]));
        return Err(Refusal::new(format!(
            "points {one} and {other} are {far} m apart: a rope goes from one place to another, 1 mm at least"
        )));
    }
    let way: f64 = apart.iter().sum();
    let lengths: Vec<f64> = match lengths {
        [] => apart.clone(),
        [whole] => {
            let whole = size(format_args!("the length"), *whole)?;
            if whole < way - TAUT {
                let (whole, way) = (Said(whole), Said(way));
                return Err(Refusal::new(format!(
                    "it is {whole} m long, and its points are {way} m apart: a rope only pulls, and is never shorter than its way"
                )));
            }
            apart.iter().map(|far| whole * far / way).collect()
        }
        each => {
            let mut lengths = Vec::with_capacity(each.len());
            for (at, (length, far)) in each.iter().zip(&apart).enumerate() {
                let (one, other) = (at + 1, at + 2);
                let what = format!("the length from point {one} to point {other}");
                let length = size(format_args!("{what}"), *length)?;
                if length < far - TAUT {
                    let (length, far) = (Said(length), Said(*far));
                    return Err(Refusal::new(format!(
                        "it is {length} m long from point {one} to point {other}, which are {far} m apart: a rope only pulls, and is never shorter than its way"
                    )));
                }
                lengths.push(length);
            }
            lengths
        }
    };
    let mut made = Vec::with_capacity(stretches);
    for (at, pair) in points.windows(2).enumerate() {
        let (from, to, length) = (pair[0], pair[1], lengths[at]);
        let hangs = match length - apart[at] > TAUT {
            true => Some(hanging(from, to, length, width, at)?),
            false => None,
        };
        let steps = match hangs {
            // The sag of a chord of the curve is its length squared, over eight times the radius, which is `a` at
            // the bottom, where it bends the most.
            Some(hangs) => {
                let longest = (8.0 * detail.tolerance() * hangs.a).sqrt();
                let wanted = (length / longest).ceil();
                (wanted as usize).clamp(LEAST_STEPS, MOST_STEPS)
            }
            None => LEAST_STEPS,
        };
        made.push(Stretch {
            from,
            to,
            length,
            hangs,
            steps,
        });
    }
    let rings: usize = 1 + made.iter().map(|it| it.steps).sum::<usize>();
    budget.take_skin(rings, sides)?;
    let line = line_of(&made, width);
    let grid = tube(&line.points, width, sides);
    let skin = Skin::new(grid, vec![true; rings], vec![true; sides], Open::None)?;
    let mut solid = Solid::new(skin)?;
    solid.made.rope = Some(Arc::new(line));
    Ok(solid)
}

/// The catenary of a stretch that hangs. `at` is its rank, from 0.
fn hanging(from: DVec3, to: DVec3, length: f64, width: f64, at: usize) -> Result<Hanging, Refusal> {
    let step = to - from;
    let across = (step.x * step.x + step.z * step.z).sqrt();
    if across < width {
        let (one, other) = (at + 1, at + 2);
        return Err(Refusal::new(format!(
            "from point {one} to point {other} it hangs in a fold narrower than itself: put them farther apart across, or say a point at the bottom"
        )));
    }
    let up = step.y;
    // The curve is `a cosh(x / a)`, moved: its half-width `b = across / 2a` is such that `sinh(b) / b` is the
    // length of the rope over the way, once what goes up is taken off.
    let over = (length * length - up * up).sqrt() / across;
    let goal = libm::log(over);
    let (mut low, mut high) = (0.0_f64, 64.0_f64);
    for _ in 0..200 {
        let middle = (low + high) / 2.0;
        if log_sinh_over(middle) < goal {
            low = middle;
        } else {
            high = middle;
        }
    }
    let b = (low + high) / 2.0;
    let a = across / (2.0 * b);
    // Where the bottom is, from the start: `m` in `a cosh((x - m) / a)`.
    let bottom = across / 2.0 - a * libm::asinh(up / (2.0 * a * libm::sinh(b)));
    Ok(Hanging {
        a,
        start: libm::sinh(-bottom / a),
    })
}

/// `ln(sinh(b) / b)`, which neither overflows nor loses its digits near 0.
fn log_sinh_over(b: f64) -> f64 {
    if b < 1e-4 {
        return b * b / 6.0;
    }
    if b > 20.0 {
        return b + libm::log((1.0 - libm::exp(-2.0 * b)) / (2.0 * b));
    }
    libm::log(libm::sinh(b) / b)
}

/// The points of all the stretches, each once, with the metres before them.
fn line_of(stretches: &[Stretch], width: f64) -> Line {
    let mut points = vec![stretches[0].from];
    let mut metres = vec![0.0];
    let mut before = 0.0;
    for stretch in stretches {
        let step = stretch.to - stretch.from;
        let across = DVec3::new(step.x, 0.0, step.z);
        let way = across.try_normalize().unwrap_or(DVec3::X);
        for at in 1..=stretch.steps {
            let along = stretch.length * at as f64 / stretch.steps as f64;
            let point = match (at == stretch.steps, stretch.hangs) {
                // Through each point, to the last bit.
                (true, _) => stretch.to,
                (false, None) => stretch.from + step * (at as f64 / stretch.steps as f64),
                (false, Some(Hanging { a, start })) => {
                    let slope = along / a + start;
                    let x = a * (libm::asinh(slope) - libm::asinh(start));
                    // `a (cosh(x1) - cosh(x0))`, without losing what is left of two large numbers.
                    let rise = |s: f64| (1.0 + s * s).sqrt();
                    let y = along * (slope + start) / (rise(slope) + rise(start));
                    stretch.from + way * x + DVec3::Y * y
                }
            };
            points.push(point);
            metres.push(before + along);
        }
        before += stretch.length;
    }
    Line {
        width,
        points,
        metres,
    }
}

/// A ring on each point, turned as little as can be from the one before: nobody says a side.
fn tube(line: &[DVec3], width: f64, sides: usize) -> Vec<DVec3> {
    let last = line.len() - 1;
    let way = |at: usize| (line[at + 1] - line[at]).normalize_or_zero();
    let around: Vec<(f64, f64)> = (0..sides)
        .map(|side| sin_cos(360.0 * side as f64 / sides as f64))
        .collect();
    let mut grid = Vec::with_capacity(line.len() * sides);
    let mut normal: Option<DVec3> = None;
    for (at, point) in line.iter().enumerate() {
        let before = way(at.saturating_sub(1));
        let after = way(at.min(last - 1));
        let along = (before + after).try_normalize().unwrap_or(after);
        let kept = normal.map(|it| it - along * it.dot(along));
        let across = kept.and_then(DVec3::try_normalize);
        let across = across.unwrap_or_else(|| across_of(along));
        normal = Some(across);
        let other = along.cross(across);
        let radius = width / 2.0;
        grid.extend(
            around
                .iter()
                .map(|&(s, c)| *point + (across * c + other * s) * radius),
        );
    }
    grid
}

/// A way across another one, the same for the same way.
fn across_of(along: DVec3) -> DVec3 {
    let from = match along.y.abs() < 0.9 {
        true => DVec3::Y,
        false => DVec3::X,
    };
    from.cross(along).normalize()
}

impl Solid {
    /// The line of the rope that the shape is, where the shape is now, to a thousandth of a millimetre. None for
    /// another shape.
    pub fn rope(&self) -> Option<Rope> {
        let line = self.made.rope.as_ref()?;
        let points = line.points.iter().zip(&line.metres);
        let point = |(at, metres): (&DVec3, &f64)| {
            let at = self.place.point(*at);
            let [x, y, z] = ((at * 1e6).round() / 1e6 + DVec3::ZERO).to_array();
            [x, y, z, *metres]
        };
        Some(Rope {
            width: line.width,
            line: points.map(point).collect(),
        })
    }

    /// Whether it is a rope.
    pub fn is_rope(&self) -> bool {
        self.made.rope.is_some()
    }
}
