//! The masks of a layer, told from the shape of a model.

#[allow(dead_code)]
mod shapes;

use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, PI};
use std::fmt::Write as _;
use std::path::Path;

use kassets_core::glam::{Mat4, Vec2, Vec3, Vec3Swizzles};
use kassets_core::masks::{Amounts, Kind, Masks, NoMasks, amounts, from_above, patches, reach_of};
use kassets_core::model::{Mesh, Model, Part, Surface};
use kassets_core::{Folder, Limits, read_model};

/// A model of one part for each surface.
fn model(surfaces: impl IntoIterator<Item = Surface>) -> Model {
    placed(surfaces, Mat4::IDENTITY)
}

fn placed(surfaces: impl IntoIterator<Item = Surface>, world: Mat4) -> Model {
    let mut model = Model::default();
    for surface in surfaces {
        model.parts.push(Part {
            name: String::new(),
            rank: model.parts.len() + 1,
            parent: None,
            local: world,
            world,
            mesh: Some(model.meshes.len()),
        });
        model.meshes.push(Mesh {
            name: String::new(),
            surfaces: vec![surface],
        });
    }
    model
}

fn masks(model: &Model) -> Masks {
    Masks::new(model, &|| true).unwrap()
}

/// Some places of each face: the middle, near the corners, and on the sides.
const WEIGHTS: [[f32; 3]; 10] = [
    [1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0],
    [0.96, 0.02, 0.02],
    [0.02, 0.96, 0.02],
    [0.02, 0.02, 0.96],
    [0.5, 0.5, 0.0],
    [0.0, 0.5, 0.5],
    [0.5, 0.0, 0.5],
    [0.8, 0.1, 0.1],
    [0.1, 0.8, 0.1],
    [0.1, 0.1, 0.8],
];

struct Place {
    face: usize,
    weights: [f32; 3],
    at: Vec3,
    /// By the way the corners of the triangle turn.
    normal: Vec3,
}

/// Places all over a model, in the order of its triangles.
fn places(model: &Model) -> Vec<Place> {
    let mut places = Vec::new();
    let mut face = 0;
    for part in &model.parts {
        for surface in &model.meshes[part.mesh.unwrap()].surfaces {
            for triangle in &surface.triangles {
                let corners = triangle.map(|i| surface.positions[i as usize]);
                let [a, b, c] = corners.map(|corner| part.world.transform_point3(corner));
                let normal = (b - a).cross(c - a).normalize_or_zero();
                places.extend(WEIGHTS.map(|weights| Place {
                    face,
                    weights,
                    at: a * weights[0] + b * weights[1] + c * weights[2],
                    normal,
                }));
                face += 1;
            }
        }
    }
    places
}

fn away(masks: &Masks, place: &Place) -> [f32; 2] {
    masks.away(place.face, place.at, place.weights)
}

fn at(masks: &Masks, place: &Place) -> Amounts {
    masks.at(place.face, place.at, place.weights, masks.length())
}

/// `count` equal cells from one place to another.
fn cuts(from: f32, to: f32, count: u16) -> Vec<f32> {
    let share = |i| f32::from(i) / f32::from(count);
    (0..=count).map(|i| from + (to - from) * share(i)).collect()
}

fn block(min: Vec3, max: Vec3, cells: [u16; 3], other_way: bool) -> Surface {
    let [x, y, z] = [0, 1, 2].map(|axis| cuts(min[axis], max[axis], cells[axis]));
    shapes::blocks([&x, &y, &z], other_way, |_, _, _| Some(0)).surface
}

/// How far a place on a block is from the nearest of its twelve edges.
fn to_edge(place: Vec3, min: Vec3, max: Vec3) -> f32 {
    let mut away = (place - min).abs().min((place - max).abs()).to_array();
    away.sort_by(f32::total_cmp);
    away[0].hypot(away[1])
}

// ---------------------------------------------------------------- edges

#[test]
fn the_edges_of_a_box_are_thin_lines() {
    let (min, max) = (Vec3::new(-0.5, 0.0, -0.3), Vec3::new(0.5, 0.4, 0.3));
    // Twelve triangles, then a thousand.
    for cells in [1, 13] {
        for other_way in [false, true] {
            let model = model([block(min, max, [cells; 3], other_way)]);
            let masks = masks(&model);
            for place in places(&model) {
                let [edge, hollow] = away(&masks, &place);
                let truth = to_edge(place.at, min, max).min(masks.reach());
                assert!((edge - truth).abs() < 1e-4, "{edge} for {truth}");
                assert!((hollow - masks.reach()).abs() < 1e-6, "{hollow}");
            }
        }
    }
    // Faces smaller than the fade, which only have a distance for each corner.
    let max = Vec3::new(1.0, 0.12, 0.12);
    let model = model([block(Vec3::ZERO, max, [189, 23, 23], false)]);
    let masks = masks(&model);
    assert!(masks.of_faces().is_empty());
    for place in places(&model) {
        let truth = to_edge(place.at, Vec3::ZERO, max).min(masks.reach());
        let edge = away(&masks, &place)[0];
        assert!((edge - truth).abs() < 0.005, "{edge} for {truth}");
    }
}

/// A bar along Z, by the outline of its end, which turns counter-clockwise.
fn bar(outline: &[Vec2], from: f32, to: f32) -> Surface {
    let count = outline.len() as u32;
    let mut surface = Surface::default();
    for z in [from, to] {
        let ring = outline.iter().map(|point| point.extend(z));
        surface.positions.extend(ring);
    }
    for i in 0..count {
        let next = (i + 1) % count;
        let sides = [[i, next, next + count], [i, next + count, i + count]];
        surface.triangles.extend(sides);
        if i > 1 {
            let ends = [[0, i, i - 1], [count, count + i - 1, count + i]];
            surface.triangles.extend(ends);
        }
    }
    surface
}

/// A square of a side of 0.6 whose corners are round, in some steps.
fn round_square(radius: f32, steps: u8) -> Vec<Vec2> {
    let mut outline = Vec::new();
    for (turn, corner) in [
        (0_u8, (1.0, 1.0)),
        (1, (-1.0, 1.0)),
        (2, (-1.0, -1.0)),
        (3, (1.0, -1.0)),
    ] {
        for step in 0..=steps {
            let share = f32::from(turn) + f32::from(step) / f32::from(steps);
            let towards = Vec2::from_angle(share * std::f32::consts::FRAC_PI_2);
            outline.push(Vec2::from(corner) * (0.3 - radius) + towards * radius);
        }
    }
    outline
}

#[test]
fn a_round_edge_is_an_edge() {
    let radius = 0.005;
    for steps in [1, 2, 3, 8, 24] {
        let model = model([bar(&round_square(radius, steps), 0.0, 1.0)]);
        let masks = masks(&model);
        let (mut on_round, mut on_flat) = (0, 0);
        for place in places(&model) {
            if place.at.z < 0.1 || place.at.z > 0.9 {
                continue;
            }
            // One edge all over the round, and nothing in the middle of the sides.
            let edge = at(&masks, &place).edge;
            let side = place.at.truncate().abs();
            if side.min_element() > 0.3 - radius {
                assert!(edge > 0.8, "{edge} in {steps} steps, at {side}");
                on_round += 1;
            } else if side.min_element() < 0.3 - radius - masks.length() {
                assert_eq!(edge, 0.0, "in {steps} steps, at {side}");
                on_flat += 1;
            }
        }
        assert!(on_round > 0 && on_flat > 0, "{on_round} and {on_flat}");
    }

    // A wide cylinder is round and has no edge but those of its ends.
    let ring = |i: u8| Vec2::from_angle(f32::from(i) / 48.0 * std::f32::consts::TAU) * 0.3;
    let cylinder = model([bar(&(0..48).map(ring).collect::<Vec<_>>(), 0.0, 1.0)]);
    let masks_of_it = masks(&cylinder);
    for line in masks_of_it.lines() {
        assert!(
            line.kind == Kind::Edge && line.from.z == line.to.z,
            "{line:?}"
        );
    }
    // Neither has a gentle wave, nor the border of a sheet.
    let mut wave = Surface::default();
    for z in 0..=40_u16 {
        for x in 0..=40_u16 {
            let (x, z) = (f32::from(x) / 40.0, f32::from(z) / 40.0);
            let height = 0.03 * (x * 6.0).sin() * (z * 6.0).cos();
            wave.positions.push(Vec3::new(x, height, z));
        }
    }
    for z in 0..40 {
        for x in 0..40 {
            let a = z * 41 + x;
            wave.triangles
                .extend([[a, a + 41, a + 42], [a, a + 42, a + 1]]);
        }
    }
    let wave = masks(&model([wave]));
    assert!(wave.lines().is_empty());
    assert!(
        wave.corners()
            .iter()
            .flatten()
            .all(|corner| *corner == [255; 2])
    );
}

// ---------------------------------------------------------------- gentle rounds

/// A length of an outline: straight, or a round of this radius. It turns by its angle, to the left
/// when positive.
#[derive(Clone, Copy)]
enum Run {
    Straight(f32),
    Round { radius: f32, turn: f32 },
}

impl Run {
    fn long(self) -> f32 {
        match self {
            Self::Straight(long) => long,
            Self::Round { radius, turn } => radius * turn.abs(),
        }
    }

    /// Where it is at this share of its length, and which way it goes there.
    fn at(self, (from, way): (Vec2, f32), share: f32) -> (Vec2, f32) {
        match self {
            Self::Straight(long) => (from + Vec2::from_angle(way) * long * share, way),
            Self::Round { radius, turn } => {
                let out = Vec2::from_angle(way).perp() * radius * turn.signum();
                let turned = Vec2::from_angle(turn * share).rotate(-out);
                (from + out + turned, way + turn * share)
            }
        }
    }
}

const ROWS: u16 = 16;

/// A skin one metre long along Z over an outline that goes to the right. Its rounds are cut in some
/// pieces, not of the same width: they get wider and narrower along the skin, by a share of
/// `uneven`. Also gives, for each corner, the run it is in and where: 0.5 is its middle.
fn skin(runs: &[Run], pieces: u16, uneven: f32) -> (Surface, Vec<f32>) {
    let mut surface = Surface::default();
    let mut along = Vec::new();
    for row in 0..=ROWS {
        let far = f32::from(row) / f32::from(ROWS);
        let mut from = (Vec2::ZERO, 0.0);
        for (rank, &run) in (0_u8..).zip(runs) {
            let round = matches!(run, Run::Round { .. });
            let cells = if round { pieces } else { 2 };
            let last = u16::from(usize::from(rank) + 1 == runs.len());
            for cell in 0..cells + last {
                let mut share = f32::from(cell) / f32::from(cells);
                if round {
                    let wave = (share * 2.0 * PI).sin() * (far * 2.0 * PI).sin();
                    share += uneven * wave / (2.0 * PI);
                }
                surface.positions.push(run.at(from, share).0.extend(far));
                along.push(f32::from(rank) + share);
            }
            from = run.at(from, 1.0);
        }
    }
    let columns = along.len() as u32 / (u32::from(ROWS) + 1);
    for row in 0..u32::from(ROWS) {
        for column in 0..columns - 1 {
            let a = row * columns + column;
            let [b, c, d] = [a + 1, a + columns, a + columns + 1];
            surface.triangles.extend(if (row + column) % 2 == 1 {
                [[a, c, d], [a, d, b]]
            } else {
                [[a, c, b], [b, c, d]]
            });
        }
    }
    (surface, along)
}

/// Places spread evenly over a triangle, by the weights of its corners.
fn spread() -> impl Iterator<Item = [f32; 3]> {
    (0_u8..6).flat_map(|a| {
        (0..6 - a).map(move |b| {
            let [a, b] = [a, b].map(|at| (f32::from(at) + 1.0 / 3.0) / 6.0);
            [a, b, 1.0 - a - b]
        })
    })
}

fn mixed(weights: [f32; 3], corners: [Vec3; 3]) -> Vec3 {
    corners[0] * weights[0] + corners[1] * weights[1] + corners[2] * weights[2]
}

/// The mean of some values, each with its weight.
#[derive(Clone, Copy, Default)]
struct Mean {
    sum: f32,
    weight: f32,
}

impl Mean {
    fn add(&mut self, value: f32, weight: f32) {
        self.sum += value * weight;
        self.weight += weight;
    }

    fn value(self) -> f32 {
        assert!(self.weight > 0.0, "nothing is there");
        self.sum / self.weight
    }
}

/// How much one run of such a skin is an edge, or a hollow, in each row but those near its ends.
fn worn(runs: &[Run], run: u8, kind: Kind, pieces: u16, uneven: f32) -> Vec<f32> {
    let (surface, along) = skin(runs, pieces, uneven);
    let model = model([surface]);
    let masks = masks(&model);
    let surface = &model.meshes[0].surfaces[0];
    let mut rows = vec![Mean::default(); usize::from(ROWS)];
    for (face, triangle) in surface.triangles.iter().enumerate() {
        let corners = triangle.map(|i| surface.positions[i as usize]);
        let area = (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .length();
        // The corner between two runs is the start of the second one: only faces of one run.
        let shares = triangle.map(|i| along[i as usize] - f32::from(run));
        if !shares.iter().all(|share| (0.0..=1.0).contains(share)) {
            continue;
        }
        for weights in spread() {
            let share: f32 = shares.iter().zip(weights).map(|(a, b)| a * b).sum();
            if (0.1..=0.9).contains(&share) {
                let place = mixed(weights, corners);
                let amounts = masks.at(face, place, weights, masks.length());
                let amount = [amounts.edge, amounts.hollow][kind as usize];
                rows[(place.z * f32::from(ROWS)) as usize].add(amount, area);
            }
        }
    }
    let inside = rows[2..usize::from(ROWS) - 2].iter();
    inside.map(|row| row.value()).collect()
}

/// A rim that goes down, or a groove between two flat sides, and where it is looked at. The radius
/// is a share of the diagonal, right to a few hundredths of it.
fn round(kind: Kind, share: f32) -> (Vec<Run>, u8) {
    let radius = share * [1.15, 1.38][kind as usize];
    let turned = |turn| Run::Round { radius, turn };
    let flat = Run::Straight(0.45);
    match kind {
        Kind::Edge => (vec![flat, turned(-FRAC_PI_2), flat], 1),
        Kind::Hollow => {
            let (side, bottom) = (turned(-FRAC_PI_3), turned(FRAC_PI_3 * 2.0));
            (vec![flat, side, bottom, side, flat], 2)
        }
    }
}

#[test]
fn a_gentle_round_is_worn_the_same_all_along() {
    let mean = |rows: &[f32]| rows.iter().sum::<f32>() / rows.len() as f32;
    let mut all = String::new();
    let mut wrong = 0;
    for kind in [Kind::Edge, Kind::Hollow] {
        for percent in [0.6, 1.0, 1.5, 2.0, 3.0, 4.0] {
            let (runs, run) = round(kind, percent / 100.0);
            let mut means = Vec::new();
            for pieces in [8, 12, 20, 40, 100] {
                let rows = worn(&runs, run, kind, pieces, 0.6);
                let least = rows.iter().copied().fold(f32::INFINITY, f32::min);
                let most = rows.iter().copied().fold(0.0, f32::max);
                means.push(mean(&rows));
                wrong += usize::from(most - least > 0.15);
                write!(all, "{:.2} [{least:.2} {most:.2}]  ", mean(&rows)).unwrap();
            }
            // Cut finer, it is nearly the same.
            let least = means.iter().copied().fold(f32::INFINITY, f32::min);
            let most = means.iter().copied().fold(0.0, f32::max);
            wrong += usize::from(most - least > 0.2);
            writeln!(all, "{kind:?}, radius {percent} %").unwrap();
        }
        // A little wider, it is nearly the same too.
        for pieces in [8, 20] {
            let radiuses = (4_u8..=50).map(|tenth| f32::from(tenth) / 1000.0);
            let means = radiuses.map(|share| {
                let (runs, run) = round(kind, share);
                mean(&worn(&runs, run, kind, pieces, 0.0))
            });
            let means: Vec<f32> = means.collect();
            let steps = means.windows(2).map(|two| (two[0] - two[1]).abs());
            let largest = steps.fold(0.0, f32::max);
            wrong += usize::from(largest > 0.22);
            writeln!(all, "{kind:?} in {pieces}, largest step {largest:.2}").unwrap();
            assert!(means[0] > 0.8, "{kind:?}: a small round is one in full");
        }
    }
    println!("{all}");
    assert!(wrong == 0, "{wrong} are not the same all along:\n{all}");
}

/// What hardly bends takes nothing from what is beside it.
#[test]
fn a_rough_flat_face_has_no_edge() {
    let mut surface = block(Vec3::ZERO, Vec3::new(1.0, 0.3, 1.0), [120, 1, 120], false);
    for (index, place) in (0_u32..).zip(&mut surface.positions) {
        let inside = |at: f32| at > 0.001 && at < 0.999;
        if place.y > 0.2 && inside(place.x) && inside(place.z) {
            // Some bends of a degree or so.
            place.y += (index * 37 % 101) as f32 / 101.0 * 1e-4;
        }
    }
    let model = model([surface]);
    let masks = masks(&model);
    for line in masks.lines() {
        let side = |at: Vec3| {
            let on = |at: f32| at < 0.001 || at > 0.999;
            u8::from(on(at.x)) + u8::from(at.y < 0.001 || at.y > 0.2999) + u8::from(on(at.z))
        };
        assert!(side(line.from) > 1 && side(line.to) > 1, "{line:?}");
    }
}

/// A pad of the demo chair, as `assets/demo/build.py` makes it: half its sides, how square it is, and
/// from a place of the model to one of its plane.
struct Pad {
    name: &'static str,
    half: [f32; 2],
    power: f32,
    flat: fn(Vec3) -> Vec2,
    /// Out of the pad, towards the person.
    up: Vec3,
}

impl Pad {
    /// How far inside its outline a place is.
    fn inset(&self, place: Vec2) -> f32 {
        let (mut low, mut high) = (0.0, 0.2);
        for _ in 0..20 {
            let middle = f32::midpoint(low, high);
            let [a, b] = self.half.map(|half| half - middle);
            let down = place.y / b;
            let across = place.x / (a * (1.0 - 0.05 * down.clamp(-1.0, 1.0)));
            let inside = across.abs().powf(self.power) + down.abs().powf(self.power) < 1.0;
            *(if inside { &mut low } else { &mut high }) = middle;
        }
        low
    }
}

const SECTORS: usize = 32;

#[test]
fn the_chair_has_no_broken_wear() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo");
    let opened = Folder::open(&folder).unwrap();
    let chair = read_model(&opened, &folder.join("chair.glb"), &Limits::default());
    let chair = chair.unwrap().model;
    let masks = masks(&chair);
    let pads = [
        Pad {
            name: "back",
            half: [0.220, 0.270],
            power: 4.4,
            flat: |at| {
                let (sin, cos) = 9.0_f32.to_radians().sin_cos();
                let up = (-at.z - 0.272) * sin + (at.y - 0.785) * cos;
                Vec2::new(at.x, up)
            },
            up: Vec3::Z,
        },
        Pad {
            name: "seat",
            half: [0.248, 0.238],
            power: 4.6,
            flat: |at| Vec2::new(at.x, -at.z),
            up: Vec3::Y,
        },
    ];
    for pad in pads {
        let part = chair
            .parts
            .iter()
            .position(|part| part.name == pad.name && part.mesh.is_some());
        let part = part.unwrap();
        let world = chair.parts[part].world;
        let surfaces = &chair.meshes[chair.parts[part].mesh.unwrap()].surfaces;
        // Around the pad: the wear along the groove, inside it, and the dirt in the middle.
        let mut lip = [Mean::default(); SECTORS];
        let mut middle = [Mean::default(); SECTORS];
        for (rank, surface) in surfaces.iter().enumerate() {
            let name = surface
                .material
                .map(|material| &chair.materials[material].name);
            if name.is_none_or(|name| name != "fabric") {
                continue;
            }
            let first = masks.first_face(part, rank).unwrap();
            for (face, triangle) in surface.triangles.iter().enumerate() {
                let corners = triangle.map(|i| surface.positions[i as usize]);
                let corners = corners.map(|corner| world.transform_point3(corner));
                let across = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
                if across.normalize_or_zero().dot(pad.up) < 0.3 {
                    continue;
                }
                for weights in spread() {
                    let place = mixed(weights, corners);
                    let amounts = masks.at(first + face, place, weights, masks.length());
                    let flat = (pad.flat)(place);
                    let turn = flat.y.atan2(flat.x) / (2.0 * PI) + 0.5;
                    let sector = (turn * SECTORS as f32) as usize % SECTORS;
                    // The groove is at 0.052.
                    let inset = pad.inset(flat);
                    if (0.054..0.078).contains(&inset) {
                        lip[sector].add(amounts.edge, across.length());
                    }
                    if (0.062..0.1).contains(&inset) {
                        middle[sector].add(amounts.hollow, across.length());
                    }
                }
            }
        }
        let [lip, middle] = [lip, middle].map(|all| all.map(Mean::value));
        println!("{}: wear {lip:.2?}\ndirt {middle:.2?}", pad.name);
        for sector in 0..SECTORS {
            let step = (lip[sector] - lip[(sector + 1) % SECTORS]).abs();
            assert!(lip[sector] > 0.04 && step < 0.3, "{}: {lip:.2?}", pad.name);
            assert!(middle[sector] < 0.02, "{}: {middle:.2?}", pad.name);
        }
    }
}

// ---------------------------------------------------------------- hollows

const LOW: [Vec3; 2] = [Vec3::new(-0.5, 0.0, -0.4), Vec3::new(0.5, 0.4, 0.4)];
/// Half of the side of the box that is over the other.
const HALF: f32 = 0.2;

fn over(from: f32) -> Surface {
    let (min, max) = (Vec3::new(-HALF, from, -HALF), Vec3::new(HALF, 0.8, HALF));
    block(min, max, [8; 3], false)
}

/// The two boxes in one mesh whose corners are shared.
fn melted() -> Surface {
    let (x, z) = ([-0.5, -HALF, 0.0, HALF, 0.5], [-0.4, -HALF, 0.0, HALF, 0.4]);
    let y = [0.0, 0.4, 0.8];
    let made = shapes::blocks([&x, &y, &z], false, |x, y, z| {
        let inside = |at: usize| at == 1 || at == 2;
        (y == 0 || (inside(x) && inside(z))).then_some(y)
    });
    made.surface
}

#[test]
fn the_hollow_between_two_boxes_is_one() {
    let low = || block(LOW[0], LOW[1], [1; 3], false);
    let mut one_mesh = model([low()]);
    one_mesh.meshes[0].surfaces.push(over(0.4));
    let cases = [
        ("melted together", model([melted()])),
        ("touch", model([low(), over(0.4)])),
        ("touch, in one mesh", one_mesh),
        (
            "a tenth of a millimetre apart",
            model([low(), over(0.4001)]),
        ),
        ("a millimetre inside", model([low(), over(0.399)])),
        ("far inside", model([low(), over(0.31)])),
    ];
    for (name, model) in cases {
        let masks = masks(&model);
        let mut seen = 0;
        for place in places(&model) {
            let out = place.at.xz().abs().max_element() - HALF;
            let on_low = (place.at.y - 0.4).abs() < 1e-5 && place.normal.y > 0.5;
            let on_over = place.at.y > 0.4002 && place.normal.y.abs() < 0.5;
            if !(on_low && out > 1e-4 || on_over) {
                continue;
            }
            // From the square where they meet.
            let past = (place.at.xz().abs() - Vec2::splat(HALF)).max(Vec2::ZERO);
            let truth = past.length().hypot(place.at.y - 0.4).min(masks.reach());
            let [_, hollow] = away(&masks, &place);
            assert!(
                (hollow - truth).abs() < 3e-4,
                "{name}: {hollow} for {truth}"
            );
            let amounts = at(&masks, &place);
            // Away from the upright edges, which end there.
            let along = place.at.xz().abs().min_element();
            if truth < 0.01 && along < HALF - masks.length() * 1.2 {
                assert!(
                    amounts.hollow > 0.55 && amounts.edge == 0.0,
                    "{name}: {amounts:?}"
                );
                seen += 1;
            }
        }
        assert!(seen > 0, "{name}");
    }
    // Five millimetres are between them.
    let apart = masks(&model([low(), over(0.405)]));
    assert!(apart.lines().iter().all(|line| line.kind == Kind::Edge));
}

#[test]
fn an_edge_and_a_hollow_are_never_the_same_place() {
    let low = block(LOW[0], LOW[1], [1; 3], false);
    for model in [
        model([shapes::cushion_on_frame().mesh(40).surface]),
        model([low, over(0.35)]),
        model([melted()]),
    ] {
        let masks = masks(&model);
        let (mut edges, mut hollows) = (0, 0);
        for place in places(&model) {
            let amounts = at(&masks, &place);
            let both = [amounts.edge, amounts.hollow];
            assert!(both.iter().all(|amount| (0.0..=1.0).contains(amount)));
            assert!(both.contains(&0.0), "{amounts:?} at {}", place.at);
            edges += usize::from(amounts.edge > 0.5);
            hollows += usize::from(amounts.hollow > 0.5);
        }
        assert!(edges > 0 && hollows > 0, "{edges} and {hollows}");
    }
    let of = |edge, hollow| amounts([edge, hollow], 0.02);
    let mask = |edge, hollow| Amounts { edge, hollow };
    assert_eq!(of(0.0, 1.0), mask(1.0, 0.0));
    assert_eq!(of(1.0, 0.0), mask(0.0, 1.0));
    assert_eq!(of(0.01, 0.01), mask(0.0, 0.0));
    assert_eq!(of(0.0, 0.0), mask(0.0, 0.0));
    assert_eq!(of(0.01, 1.0), mask(0.5, 0.0));
}

// ---------------------------------------------------------------- the same shape, told otherwise

#[test]
fn the_masks_do_not_depend_on_how_the_mesh_is_cut() {
    let two = |world| {
        let low = block(LOW[0], LOW[1], [3; 3], false);
        placed([low, over(0.37)], world)
    };
    let chair = |world| placed([shapes::armchair().mesh(25).surface], world);
    // By quarters: the lengths follow the box around the model, which is another one when it is
    // turned by less.
    let quarter = std::f32::consts::FRAC_PI_2;
    let turned = Mat4::from_rotation_y(quarter) * Mat4::from_rotation_x(quarter);
    let moved = Mat4::from_translation(Vec3::new(3.0, 1.0, -2.0));
    let worlds = [
        ("in centimetres", Mat4::from_scale(Vec3::splat(0.01))),
        ("large", Mat4::from_scale(Vec3::splat(100.0))),
        ("in a mirror", Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0))),
        ("turned and moved", moved * turned),
    ];
    for (still, others) in [
        (
            two(Mat4::IDENTITY),
            worlds.map(|(name, world)| (name, two(world))),
        ),
        (
            chair(Mat4::IDENTITY),
            worlds.map(|(name, world)| (name, chair(world))),
        ),
    ] {
        let known: Vec<_> = {
            let masks = masks(&still);
            let places = places(&still);
            places.iter().map(|place| at(&masks, place)).collect()
        };
        let same = |name: &str, other: &Model, own: &dyn Fn(usize) -> usize| {
            let masks = masks(other);
            let mut different = 0;
            for (rank, place) in places(other).iter().enumerate() {
                let (one, two) = (known[own(rank)], at(&masks, place));
                let most = (one.edge - two.edge)
                    .abs()
                    .max((one.hollow - two.hollow).abs());
                different += usize::from(most > 0.02);
            }
            let count = known.len();
            assert!(different * 200 < count, "{name}: {different} of {count}");
        };
        for (name, other) in &others {
            same(name, other, &|rank| rank);
        }

        // The faces of each part in another order, each with its own corners.
        let mut shuffled = still.clone();
        let mut order = Vec::new();
        for mesh in &mut shuffled.meshes {
            let surface = &mut mesh.surfaces[0];
            let count = surface.triangles.len();
            let step = [7919, 7927]
                .into_iter()
                .find(|step| !count.is_multiple_of(*step));
            let first = order.len();
            let own: Vec<usize> = (0..count).map(|i| i * step.unwrap() % count).collect();
            let corners = own.iter().flat_map(|&face| surface.triangles[face]);
            surface.positions = corners.map(|i| surface.positions[i as usize]).collect();
            let corners = (0..count as u32).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]);
            surface.triangles = corners.collect();
            order.extend(own.iter().map(|face| first + face));
        }
        let places = WEIGHTS.len();
        same("in another order", &shuffled, &|rank| {
            order[rank / places] * places + rank % places
        });

        // One face in thirty turns its back.
        let mut turned = still.clone();
        for mesh in &mut turned.meshes {
            for triangle in mesh.surfaces[0].triangles.iter_mut().skip(7).step_by(30) {
                triangle.swap(1, 2);
            }
        }
        let faces: Vec<_> = still
            .meshes
            .iter()
            .map(|mesh| mesh.surfaces[0].triangles.len())
            .collect();
        same("turned over", &turned, &|rank| {
            let (mut face, place) = (rank / places, rank % places);
            for &count in &faces {
                if face < count {
                    break;
                }
                face -= count;
            }
            // The places of such a face, with two of its corners exchanged.
            let exchanged = [0, 1, 3, 2, 6, 5, 4, 7, 9, 8];
            if face % 30 == 7 {
                rank - place + exchanged[place]
            } else {
                rank
            }
        });
    }
}

// ---------------------------------------------------------------- what the document says

/// The shape, the cells along its longest side, the share of its area that is more than half an
/// edge, the same for a hollow, in hundredths, and the lines of a face, in the mean.
const MEASURED: [(&str, u32, [f64; 3]); 18] = [
    ("armchair", 70, [2.1, 4.3, 2.8]),
    ("armchair", 40, [2.3, 2.8, 2.7]),
    ("armchair", 25, [2.3, 2.1, 3.3]),
    ("box on box", 70, [1.6, 2.1, 2.5]),
    ("box on box", 40, [3.1, 1.8, 2.0]),
    ("box on box", 25, [2.2, 0.1, 1.8]),
    ("grooved cylinder", 70, [2.3, 0.6, 1.5]),
    ("grooved cylinder", 40, [0.2, 0.0, 0.8]),
    ("grooved cylinder", 25, [1.2, 0.0, 2.2]),
    ("cushion on frame", 70, [2.3, 7.7, 4.0]),
    ("cushion on frame", 40, [2.2, 4.7, 3.1]),
    ("cushion on frame", 25, [0.9, 0.5, 2.0]),
    ("mug", 70, [1.7, 2.8, 2.5]),
    ("mug", 40, [4.5, 3.7, 4.1]),
    ("mug", 25, [14.4, 1.5, 6.4]),
    ("lamp", 70, [5.2, 1.3, 2.4]),
    ("lamp", 40, [7.7, 0.3, 2.4]),
    ("lamp", 25, [5.7, 0.1, 2.7]),
];

#[test]
fn the_masks_are_what_the_document_says() {
    let shapes = [
        shapes::armchair(),
        shapes::box_on_box(),
        shapes::grooved_cylinder(),
        shapes::cushion_on_frame(),
        shapes::mug(),
        shapes::lamp(),
    ];
    let mut all = String::new();
    let mut wrong = 0;
    for (name, cells, expected) in MEASURED {
        let shape = shapes.iter().find(|shape| shape.name == name).unwrap();
        let model = model([shape.mesh(cells).surface]);
        let masks = masks(&model);
        let surface = &model.meshes[0].surfaces[0];
        let (mut edges, mut hollows, mut whole) = (0.0, 0.0, 0.0);
        for (face, triangle) in surface.triangles.iter().enumerate() {
            let [a, b, c] = triangle.map(|i| surface.positions[i as usize]);
            let area = f64::from((b - a).cross(c - a).length());
            let (far, near) = (2.0 / 3.0, 1.0 / 6.0);
            for weights in [
                [1.0 / 3.0; 3],
                [far, near, near],
                [near, far, near],
                [near, near, far],
            ] {
                let at = a * weights[0] + b * weights[1] + c * weights[2];
                let amounts = masks.at(face, at, weights, masks.length());
                edges += area * f64::from(u8::from(amounts.edge > 0.5));
                hollows += area * f64::from(u8::from(amounts.hollow > 0.5));
                whole += area;
            }
        }
        let faces = surface.triangles.len();
        let lines = masks.of_faces().len() as f64 / faces as f64;
        let found = [edges / whole * 100.0, hollows / whole * 100.0, lines];
        let same = found
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 0.15);
        wrong += usize::from(!same);
        writeln!(all, "{same} {name} {cells} ({faces} faces): {found:.1?}").unwrap();
    }
    assert!(wrong == 0, "{wrong} are not as written:\n{all}");
}

// ---------------------------------------------------------------- damaged and hostile models

#[test]
fn a_damaged_mesh_has_masks() {
    let mut surface = shapes::armchair().mesh(25).surface;
    let not_a_number = surface.positions.len() as u32;
    surface.positions.push(Vec3::new(0.0, f32::NAN, 0.0));
    surface.positions.push(Vec3::splat(f32::INFINITY));
    let [a, b, c] = surface.triangles[0];
    surface.triangles.extend([
        [a, a, b],
        [a, b, not_a_number],
        [a, b, not_a_number + 1],
        // The third face of an edge, and the same face twice.
        [a, b, not_a_number - 1],
        [a, b, c],
    ]);
    // Hundreds of faces around one edge.
    let fan = surface.positions.len() as u32;
    for i in 0..600_u16 {
        let (sin, cos) = (f32::from(i) / 100.0).sin_cos();
        surface
            .positions
            .push(Vec3::new(cos * 0.4, 0.4 + sin * 0.4, 0.0));
        surface.triangles.push([a, b, fan + u32::from(i)]);
    }
    let model_of_it = model([surface]);
    let masks_of_it = masks(&model_of_it);
    let (mut edges, mut hollows) = (0, 0);
    for place in places(&model_of_it) {
        let amounts = at(&masks_of_it, &place);
        edges += usize::from(amounts.edge > 0.5);
        hollows += usize::from(amounts.hollow > 0.5);
        if place.at.is_finite() {
            let both = [amounts.edge, amounts.hollow];
            assert!(both.iter().all(|amount| (0.0..=1.0).contains(amount)));
        }
    }
    assert!(edges > 0 && hollows > 0);

    // Nothing whole at all.
    let one = |positions: [Vec3; 3]| Surface {
        positions: positions.to_vec(),
        triangles: vec![[0, 1, 2]],
        ..Surface::default()
    };
    let good = [Vec3::ZERO, Vec3::Z, Vec3::X];
    for model in [
        Model::default(),
        model([Surface::default()]),
        model([one([Vec3::ONE; 3])]),
        model([one([Vec3::NAN; 3])]),
        model([one(good)]),
        placed([one(good)], Mat4::from_scale(Vec3::NAN)),
        placed([one(good)], Mat4::from_scale(Vec3::ZERO)),
    ] {
        let masks = masks(&model);
        assert!(masks.lines().is_empty());
        assert_eq!(masks.corners().len(), model.triangle_count());
        assert!(
            masks
                .corners()
                .iter()
                .flatten()
                .all(|corner| *corner == [255; 2])
        );
    }
}

/// Every face goes through every other one.
#[test]
fn faces_that_all_cross_do_not_take_the_square_of_their_number() {
    let mut surface = Surface::default();
    for i in 0..800_u16 {
        let turn = Mat4::from_rotation_y(f32::from(i) * 2.4) * Mat4::from_rotation_x(f32::from(i));
        let corners = [
            Vec3::X,
            Vec3::new(-0.5, 0.0, 0.8),
            Vec3::new(-0.5, 0.0, -0.8),
        ];
        let first = surface.positions.len() as u32;
        surface
            .positions
            .extend(corners.map(|corner| turn.transform_point3(corner)));
        surface.triangles.push([first, first + 1, first + 2]);
    }
    let masks = masks(&model([surface]));
    assert!(masks.lines().len() < 800 * 40, "{}", masks.lines().len());
    assert!(masks.of_faces().len() <= 800 * 256);
}

#[test]
fn masks_that_are_not_wanted_any_more_are_given_up() {
    let chair = model([shapes::armchair().mesh(25).surface]);
    assert_eq!(
        Masks::new(&chair, &|| false).unwrap_err(),
        NoMasks::NotWanted
    );
    // It is asked while they are made too.
    let asked = std::cell::Cell::new(0);
    let few = || {
        asked.set(asked.get() + 1);
        asked.get() < 3
    };
    assert_eq!(Masks::new(&chair, &few).unwrap_err(), NoMasks::NotWanted);
    assert_eq!(asked.get(), 3);

    // The same mesh shown a thousand times.
    let mut many = model([shapes::armchair().mesh(25).surface]);
    many.parts = vec![many.parts[0].clone(); 1_000];
    assert_eq!(Masks::new(&many, &|| true).unwrap_err(), NoMasks::TooLarge);
}

#[test]
fn the_faces_are_those_of_each_part() {
    let thing = || block(LOW[0], LOW[1], [1; 3], false);
    let mut model = model([thing(), thing()]);
    model.meshes[0].surfaces.push(Surface::default());
    model.meshes[0].surfaces.push(thing());
    // The third part shows the first mesh again.
    model.parts.push(model.parts[0].clone());
    let masks = masks(&model);
    let first = |part, surface| masks.first_face(part, surface);
    assert_eq!(
        [first(0, 0), first(0, 1), first(0, 2)],
        [Some(0), None, Some(12)]
    );
    assert_eq!(
        [first(1, 0), first(2, 0), first(2, 2)],
        [Some(24), Some(36), Some(48)]
    );
    assert_eq!(first(3, 0), None);
    assert_eq!(masks.corners().len(), 60);
    assert_eq!(masks.starts().len(), 61);
}

// ---------------------------------------------------------------- the two that need no computing

#[test]
fn what_looks_up_is_told_by_the_direction() {
    assert_eq!(from_above(Vec3::Y), 1.0);
    assert_eq!(from_above(Vec3::X), 0.0);
    assert_eq!(from_above(Vec3::NEG_Y), 0.0);
    let slope = from_above(Vec3::new(0.6, 0.8, 0.0));
    assert!((slope - 0.844).abs() < 0.001, "{slope}");
}

/// The numbers of `docs/masks.md`: a shader has to find the same.
#[test]
fn the_patches_are_the_same_each_time() {
    for (place, expected) in [
        ([0.1, 0.2, 0.3], 1.0),
        ([-0.4, 0.7, 0.05], 0.3684),
        ([0.33, -0.21, 1.4], 0.0),
        ([2.5, 0.4, -0.9], 1.0),
        ([-1.1, 0.0, 0.7], 0.0724),
    ] {
        let found = patches(Vec3::from(place), 0.04);
        assert!((found - expected).abs() < 1e-3, "{found} at {place:?}");
    }
    // They follow the size of the model, and cover about half of it.
    let reach = reach_of(2.0);
    let (mut covered, mut bare) = (0, 0);
    for x in 0..60_u8 {
        for y in 0..60_u8 {
            let place = Vec3::new(f32::from(x), f32::from(y), 7.0) * 0.03;
            let own = patches(place, reach);
            assert!((patches(place * 8.0, reach * 8.0) - own).abs() < 1e-3);
            covered += usize::from(own > 0.9);
            bare += usize::from(own < 0.1);
        }
    }
    assert!(covered > 400 && bare > 400, "{covered} and {bare}");
    // A place that is no number, or out of reach, is still an answer.
    let far = patches(Vec3::splat(1e30), reach);
    assert!((0.0..=1.0).contains(&far), "{far}");
}
