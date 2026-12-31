//! What a piece that a hand put meets, by its triangles: `crates/kassets/tests/meets.rs` says it of the
//! scripts.

use std::f32::consts::{FRAC_PI_4, PI, TAU};
use std::path::Path;
use std::time::Instant;

use kassets_core::engine::{Moves, Moving};
use kassets_core::facts::Facts;
use kassets_core::glam::{Mat4, Quat, Vec3};
use kassets_core::meets::{self, Moved, Put};
use kassets_core::model::{Mesh, Model, Part, Surface};
use kassets_core::motions::{Noted, Track};
use kassets_core::{FindingKind, Folder, Reading};

use FindingKind::{GoesThrough, InTheWay, TouchesNothing};

/// A box between two corners, its eight corners shared by its twelve triangles.
fn block(min: [f32; 3], max: [f32; 3]) -> Surface {
    let corner = |at: usize| {
        let side = |axis: usize| match at >> axis & 1 {
            0 => min[axis],
            _ => max[axis],
        };
        Vec3::new(side(0), side(1), side(2))
    };
    let positions: Vec<Vec3> = (0..8).map(corner).collect();
    let middle = (Vec3::from(min) + Vec3::from(max)) / 2.0;
    let normals = positions.iter().map(|at| (*at - middle).normalize());
    Surface {
        normals: normals.collect(),
        positions,
        triangles: vec![
            [0, 4, 6],
            [0, 6, 2],
            [1, 3, 7],
            [1, 7, 5],
            [0, 1, 5],
            [0, 5, 4],
            [2, 6, 7],
            [2, 7, 3],
            [0, 2, 3],
            [0, 3, 1],
            [4, 5, 7],
            [4, 7, 6],
        ],
        ..Surface::default()
    }
}

/// A box of this half size, around the origin.
fn around(half: f32) -> Surface {
    block([-half; 3], [half; 3])
}

/// The same, that looks inside.
fn turned(mut surface: Surface) -> Surface {
    surface.triangles.iter_mut().for_each(|it| it.swap(1, 2));
    surface.normals.iter_mut().for_each(|it| *it = -*it);
    surface
}

/// A ball around the origin, of so many sides around and half as many from a pole to the other.
fn ball(radius: f32, sides: u32) -> Surface {
    let rings = sides / 2;
    let at = |ring: u32, side: u32| {
        let (down, round) = (
            PI * ring as f32 / rings as f32,
            TAU * side as f32 / sides as f32,
        );
        Vec3::new(
            down.sin() * round.cos(),
            down.cos(),
            down.sin() * round.sin(),
        )
    };
    let normals: Vec<Vec3> = (0..=rings)
        .flat_map(|ring| (0..sides).map(move |side| at(ring, side)))
        .collect();
    let corner = |ring: u32, side: u32| ring * sides + side % sides;
    let triangles = (0..rings).flat_map(|ring| {
        (0..sides).flat_map(move |side| {
            let [a, b] = [side, side + 1].map(|side| corner(ring, side));
            let [c, d] = [side, side + 1].map(|side| corner(ring + 1, side));
            [[a, b, c], [b, d, c]]
        })
    });
    Surface {
        positions: normals.iter().map(|at| *at * radius).collect(),
        triangles: triangles.collect(),
        normals,
        ..Surface::default()
    }
}

fn at(x: f32, y: f32, z: f32) -> Mat4 {
    Mat4::from_translation(Vec3::new(x, y, z))
}

/// A part for each name, with a mesh of its own.
fn model(parts: Vec<(&str, Vec<Surface>, Mat4)>) -> Model {
    let mut model = Model::default();
    for (name, surfaces, world) in parts {
        model.parts.push(part(name, model.meshes.len(), world));
        model.meshes.push(Mesh {
            name: String::new(),
            surfaces,
        });
    }
    model
}

fn part(name: &str, mesh: usize, world: Mat4) -> Part {
    Part {
        name: name.into(),
        rank: 1,
        parent: None,
        local: world,
        world,
        mesh: Some(mesh),
        volume: None,
    }
}

/// What is said when a hand put these.
fn said(model: Model, by_hand: &[&str]) -> Vec<(FindingKind, String)> {
    said_with(model, by_hand, &[])
}

/// The same, with what moves.
fn said_with(model: Model, by_hand: &[&str], moved: &[Moved]) -> Vec<(FindingKind, String)> {
    let reading = Reading {
        model,
        findings: Vec::new(),
    };
    let folder = Folder::open(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let facts = Facts::of(Path::new("yard.glb"), &reading, &folder).unwrap();
    let put = by_hand.iter().map(|&key| Put {
        key,
        place: "yard.placed.toml:3".to_owned(),
        meant: &[],
    });
    let put: Vec<Put> = put.collect();
    let start = Instant::now();
    let findings = meets::of(&reading.model, &facts, &put, moved);
    eprintln!("{} pieces judged in {:?}", put.len(), start.elapsed());
    findings.into_iter().map(|it| (it.kind, it.what)).collect()
}

fn through(what: &str) -> Vec<(FindingKind, String)> {
    vec![(GoesThrough, what.to_owned())]
}

fn nothing(what: &str) -> Vec<(FindingKind, String)> {
    vec![(TouchesNothing, what.to_owned())]
}

/// Its front is at 0 along Z.
fn wall() -> Surface {
    block([-1.0, -1.0, -0.2], [1.0, 1.0, 0.0])
}

#[test]
fn a_round_piece_goes_through_whatever_the_size_of_its_triangles() {
    // Its sides are under 5 mm.
    let with_ball = |z: f32| {
        let parts = vec![
            ("wall", vec![wall()], Mat4::IDENTITY),
            ("ball", vec![ball(0.05, 64)], at(0.0, 0.0, z)),
        ];
        said(model(parts), &["ball"])
    };
    assert_eq!(
        with_ball(0.03),
        through("ball goes through \"wall\" by 20 mm")
    );
    assert_eq!(with_ball(0.047), []);
    assert_eq!(with_ball(0.05), []);
}

#[test]
fn how_deep_a_turned_piece_is_follows_the_wall() {
    let turned = at(0.0, 0.0, 0.25) * Mat4::from_rotation_y(FRAC_PI_4);
    let parts = vec![
        ("wall", vec![wall()], Mat4::IDENTITY),
        ("crate", vec![around(0.25)], turned),
    ];
    // The half of its diagonal is 353.6 mm.
    let expected = through("crate goes through \"wall\" by 104 mm");
    assert_eq!(said(model(parts), &["crate"]), expected);
}

#[test]
fn a_piece_whole_in_a_shape_is_said_when_that_shape_is_closed() {
    let with_crate = |rock: Vec<Surface>, y: f32| {
        let parts = vec![
            ("rock", rock, Mat4::IDENTITY),
            ("crate", vec![around(0.25)], at(0.0, y, 0.0)),
        ];
        said(model(parts), &["crate"])
    };
    let full = with_crate(vec![around(1.0)], 0.0);
    assert_eq!(full, through("crate goes through \"rock\" by 1,250 mm"));
    // On the floor of its hollow.
    let hollow = vec![around(1.0), turned(around(0.8))];
    assert_eq!(with_crate(hollow.clone(), -0.55), []);
    // Half in its floor.
    let sunk = with_crate(hollow, -0.8);
    assert_eq!(sunk, through("crate goes through \"rock\" by 450 mm"));
    // Without its front, nothing tells its inside.
    let mut open = around(1.0);
    open.triangles.truncate(10);
    let over = nothing("crate touches nothing: 500 mm over \"rock\"");
    assert_eq!(with_crate(vec![open], -0.25), over);
}

#[test]
fn a_piece_in_the_place_of_another_goes_through_it() {
    let parts = |x: f32| {
        vec![
            ("crate_1", vec![around(0.25)], Mat4::IDENTITY),
            ("crate_2", vec![around(0.25)], at(x, 0.0, 0.0)),
        ]
    };
    // No triangle crosses another: their faces are in the same planes.
    let same = through("crate_2 goes through \"crate_1\" by 500 mm");
    assert_eq!(said(model(parts(0.0)), &["crate_2"]), same);
    let half = through("crate_2 goes through \"crate_1\" by 250 mm");
    assert_eq!(said(model(parts(0.25)), &["crate_2"]), half);
    // Both by a hand: once.
    let once = through("crate_1 goes through \"crate_2\" by 250 mm");
    assert_eq!(said(model(parts(0.25)), &["crate_1", "crate_2"]), once);
}

#[test]
fn the_way_to_the_nearest_is_said() {
    let with_lamp = |x: f32, y: f32| {
        let parts = vec![
            ("post", vec![around(0.5)], Mat4::IDENTITY),
            ("lamp", vec![around(0.1)], at(x, y, 0.0)),
        ];
        said(model(parts), &["lamp"])
    };
    let expected = |way: &str| nothing(&format!("lamp touches nothing: {way} \"post\""));
    assert_eq!(with_lamp(0.0, 0.9), expected("300 mm over"));
    assert_eq!(with_lamp(0.0, -0.9), expected("300 mm under"));
    assert_eq!(with_lamp(0.9, 0.0), expected("300 mm beside"));
    assert_eq!(with_lamp(0.0, 0.6064), expected("6.4 mm over"));
    assert_eq!(with_lamp(0.0, 0.604), []);
}

#[test]
fn three_hundred_pieces_are_judged_in_time() {
    let ground = block([-10.0, -0.5, -10.0], [10.0, 0.0, 10.0]);
    let mut yard = model(vec![("ground", vec![ground], Mat4::IDENTITY)]);
    yard.meshes.push(Mesh {
        name: String::new(),
        surfaces: vec![ball(0.2, 32)],
    });
    // In rows of twenty that touch each other, every other one sunk by 100 mm.
    let names: Vec<String> = (0..300).map(|at| format!("ball_{at}")).collect();
    for (rank, name) in names.iter().enumerate() {
        let (row, column) = (rank / 20, rank % 20);
        let y = if rank % 2 == 0 { 0.1 } else { 0.2 };
        let place = at(0.4 * column as f32 - 4.0, y, 0.6 * row as f32 - 4.0);
        yard.parts.push(part(name, 1, place));
    }
    let by_hand: Vec<&str> = names.iter().take(40).map(String::as_str).collect();
    let found = said(yard, &by_hand);
    // The limit of the work is the same on any machine: over it, a sentence says so.
    let expected: Vec<(FindingKind, String)> = (0..40)
        .step_by(2)
        .map(|at| {
            let what = format!("ball_{at} goes through \"ground\" by 100 mm");
            (GoesThrough, what)
        })
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn a_hundred_gates_are_followed_in_time() {
    // A leaf of 2 m along X, that opens towards +Z in a second, and a ball in front of forty of them.
    let leaf = block([0.0, 0.0, -0.05], [2.0, 1.0, 0.05]);
    let mut yard = model(vec![("gate_0", vec![leaf], Mat4::IDENTITY)]);
    for gate in 1..100 {
        let name = format!("gate_{gate}");
        yard.parts
            .push(part(&name, 0, at(5.0 * gate as f32, 0.0, 0.0)));
    }
    yard.meshes.push(Mesh {
        name: String::new(),
        surfaces: vec![ball(0.2, 32)],
    });
    let names: Vec<String> = (0..40).map(|at| format!("ball_{at}")).collect();
    for (gate, name) in names.iter().enumerate() {
        let place = at(5.0 * gate as f32 + 1.0, 0.5, 1.0);
        yard.parts.push(part(name, 1, place));
    }
    let shares = [0.0_f32, 0.25, 0.5, 0.75, 1.0];
    let turned = shares.map(|share| Quat::from_rotation_y(-share * PI / 2.0));
    let moves = Moves {
        rest: vec![part("gate", 0, Mat4::IDENTITY)],
        movements: vec![Moving {
            name: "open".to_owned(),
            seconds: 1.0,
            noted: Noted {
                times: shares.to_vec(),
                values: shares.map(|share| f64::from(share) * 90.0).to_vec(),
                tracks: vec![Track {
                    part: 0,
                    translations: vec![Vec3::ZERO; 5],
                    rotations: turned.to_vec(),
                    scales: vec![Vec3::ONE],
                }],
            },
        }],
    };
    let moved = (0..100).map(|part| Moved {
        part,
        is_mirrored: false,
        moves: Some(&moves),
    });
    let moved: Vec<Moved> = moved.collect();
    let by_hand: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut found = said_with(yard, &by_hand, &moved);
    // They hang there too.
    found.retain(|(kind, _)| *kind != TouchesNothing);
    // At 35 degrees of 90.
    let expected: Vec<(FindingKind, String)> = (0..40)
        .map(|at| {
            let what = format!("ball_{at} is in the way of \"gate_{at}\", from 0.4 s of open");
            (InTheWay, what)
        })
        .collect();
    assert_eq!(found, expected);
}
