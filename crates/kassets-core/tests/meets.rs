//! What a piece that a hand put meets, by its triangles: `crates/kassets/tests/meets.rs` says it of the
//! scripts.

use std::collections::HashSet;
use std::f32::consts::{FRAC_PI_4, PI, TAU};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use kassets_core::by_hand::ground::Ground;
use kassets_core::by_hand::standing::{self, Puts, Stand, put_by_hand};
use kassets_core::engine::{Moves, Moving};
use kassets_core::facts::Facts;
use kassets_core::glam::{Mat4, Quat, Vec3};
use kassets_core::meets::{self, Looked, Moved, Put, once_put};
use kassets_core::model::{Mesh, Model, Part, Surface};
use kassets_core::motions::{self, Noted, Track};
use kassets_core::solids::{Axis, Place};
use kassets_core::{FindingKind, Folder, Reading};

use FindingKind::{GoesThrough, InTheWay, NotTried, TouchesNothing};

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

/// A part that draws nothing, at this rank, and the one that it holds, which draws the first mesh.
fn holding(rank: usize, name: &str, held: &str, world: Mat4) -> [Part; 2] {
    let holder = Part {
        mesh: None,
        ..part(name, 0, world)
    };
    let held = Part {
        parent: Some(rank),
        local: Mat4::IDENTITY,
        ..part(held, 0, world)
    };
    [holder, held]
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
        is_added: false,
    });
    let put: Vec<Put> = put.collect();
    let start = Instant::now();
    let ground = Ground::default();
    let findings = meets::of(&reading.model, &facts, &put, None, ground, moved);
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
    let turned = at(0.0, 0.0, 0.2633) * Mat4::from_rotation_y(FRAC_PI_4);
    let parts = vec![
        ("wall", vec![wall()], Mat4::IDENTITY),
        ("crate", vec![around(0.25)], turned),
    ];
    // The half of its diagonal is 353.6 mm.
    let expected = through("crate goes through \"wall\" by 90 mm");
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
    // Half in its floor, whose outside is farther than its hollow.
    let sunk = with_crate(hollow, -0.8);
    assert_eq!(sunk, through("crate goes through \"rock\" by 250 mm"));
    // Without its front, nothing tells its inside.
    let mut open = around(1.0);
    open.triangles.truncate(10);
    let over = nothing("crate touches nothing: 500 mm over \"rock\"");
    assert_eq!(with_crate(vec![open], -0.25), over);
}

#[test]
fn a_lamp_in_one_of_the_walls_of_a_yard_is_as_deep_as_in_that_wall() {
    // Three walls of 100 mm that are one part.
    let walls = vec![
        block([-2.0, 0.0, -2.0], [-1.9, 2.0, 2.0]),
        block([1.9, 0.0, -2.0], [2.0, 2.0, 2.0]),
        block([-2.0, 0.0, -2.0], [2.0, 2.0, -1.9]),
    ];
    let with_lamp = |x: f32, z: f32| {
        let parts = vec![
            ("walls", walls.clone(), Mat4::IDENTITY),
            ("lamp", vec![around(0.1)], at(x, 1.0, z)),
        ];
        said(model(parts), &["lamp"])
    };
    let by = |deep: &str| through(&format!("lamp goes through \"walls\" by {deep} mm"));
    assert_eq!(with_lamp(1.84, 0.0), by("40"));
    assert_eq!(with_lamp(0.0, -1.84), by("40"));
    // In a corner, it comes out of both: 40 mm one way and 30 mm the other.
    assert_eq!(with_lamp(1.84, -1.83), by("50"));
    assert_eq!(with_lamp(-1.84, -1.83), by("50"));
    assert_eq!(with_lamp(1.83, -1.84), by("50"));
}

#[test]
fn a_post_beside_its_hole_is_as_deep_as_in_the_edge_of_the_hole() {
    // A slab of 2 m, with a hole of 300 mm in its middle.
    let slab = vec![
        block([-1.0, 0.0, -1.0], [-0.15, 0.1, 1.0]),
        block([0.15, 0.0, -1.0], [1.0, 0.1, 1.0]),
        block([-0.15, 0.0, -1.0], [0.15, 0.1, -0.15]),
        block([-0.15, 0.0, 0.15], [0.15, 0.1, 1.0]),
    ];
    let with_post = |x: f32| {
        let post = block([-0.1, -1.0, -0.1], [0.1, 1.0, 0.1]);
        let parts = vec![
            ("slab", slab.clone(), Mat4::IDENTITY),
            ("post", vec![post], at(x, 0.0, 0.0)),
        ];
        said(model(parts), &["post"])
    };
    // 2 mm in it.
    assert_eq!(with_post(0.052), []);
    let expected = through("post goes through \"slab\" by 30 mm");
    assert_eq!(with_post(0.08), expected);
}

#[test]
fn a_crate_on_a_shelf_is_as_deep_as_in_its_board() {
    // Two boards and two sides. 20 mm are free over a crate that stands on the first board.
    let shelf = vec![
        block([-0.5, 0.0, -0.25], [0.5, 0.02, 0.25]),
        block([-0.5, 0.52, -0.25], [0.5, 0.54, 0.25]),
        block([-0.52, 0.0, -0.25], [-0.5, 1.0, 0.25]),
        block([0.5, 0.0, -0.25], [0.52, 1.0, 0.25]),
    ];
    let with_crate = |y: f32| {
        let parts = vec![
            ("shelf", shelf.clone(), Mat4::IDENTITY),
            ("crate", vec![around(0.24)], at(0.0, y, 0.0)),
        ];
        said(model(parts), &["crate"])
    };
    assert_eq!(with_crate(0.26), []);
    let expected = through("crate goes through \"shelf\" by 15 mm");
    assert_eq!(with_crate(0.245), expected);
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
    let mut yard = Model::default();
    for surface in [leaf, ball(0.2, 32)] {
        yard.meshes.push(Mesh {
            name: String::new(),
            surfaces: vec![surface],
        });
    }
    for gate in 0..100 {
        let name = format!("gate_{gate}");
        let place = at(5.0 * gate as f32, 0.0, 0.0);
        yard.parts.extend(holding(2 * gate, &name, "leaf", place));
    }
    let names: Vec<String> = (0..40).map(|at| format!("ball_{at}")).collect();
    for (gate, name) in names.iter().enumerate() {
        let place = at(5.0 * gate as f32 + 1.0, 0.5, 1.0);
        yard.parts.push(part(name, 1, place));
    }
    let shares = [0.0_f32, 0.25, 0.5, 0.75, 1.0];
    let turned = shares.map(|share| Quat::from_rotation_y(-share * PI / 2.0));
    let moves = Moves {
        rest: holding(0, "gate", "leaf", Mat4::IDENTITY).to_vec(),
        movements: vec![Moving {
            name: "open".to_owned(),
            seconds: 1.0,
            noted: Noted {
                times: shares.to_vec(),
                values: shares.map(|share| f64::from(share) * 90.0).to_vec(),
                tracks: vec![Track {
                    part: 1,
                    translations: vec![Vec3::ZERO; 5],
                    rotations: turned.to_vec(),
                    scales: vec![Vec3::ONE],
                }],
                stays: Vec::new(),
            },
            is_kept: false,
        }],
    };
    let moved = (0..100).map(|gate| Moved {
        part: 2 * gate,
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
            let what = format!("ball_{at} is in the way of \"gate_{at}/leaf\", from 0.4 s of open");
            (InTheWay, what)
        })
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn four_quays_of_two_gates_are_followed_in_time() {
    // A quay of 8 m with two gates, of a leaf of 2 m that opens towards +Z in a second: the same model at
    // eight places. The last quay is put by hand 1 m higher, in front of the first one, whose leaves come into
    // its deck.
    let deck = block([0.0, 0.0, -2.0], [8.0, 0.5, 0.0]);
    let leaf = block([0.0, 0.0, -0.05], [2.0, 1.0, 0.05]);
    let mut yard = Model::default();
    for surface in [deck, leaf] {
        yard.meshes.push(Mesh {
            name: String::new(),
            surfaces: vec![surface],
        });
    }
    let mut gates = Vec::new();
    for quay in 0..4 {
        let place = match quay {
            3 => at(0.0, 1.0, 3.0),
            _ => at(10.0 * quay as f32, 0.0, 0.0),
        };
        let rank = yard.parts.len();
        yard.parts.push(part(&format!("quay_{quay}"), 0, place));
        for (name, x) in [("gate_a", 1.0), ("gate_b", 5.0)] {
            let world = place * at(x, 0.5, 0.0);
            gates.push(yard.parts.len());
            yard.parts.push(Part {
                parent: Some(rank),
                local: at(x, 0.5, 0.0),
                mesh: None,
                ..part(name, 0, world)
            });
            yard.parts.push(Part {
                parent: Some(yard.parts.len() - 1),
                local: Mat4::IDENTITY,
                ..part("leaf", 1, world)
            });
        }
    }
    let shares = [0.0_f32, 0.25, 0.5, 0.75, 1.0];
    let turned = shares.map(|share| Quat::from_rotation_y(-share * PI / 2.0));
    let moves = Moves {
        rest: holding(0, "gate", "leaf", Mat4::IDENTITY).to_vec(),
        movements: vec![Moving {
            name: "open".to_owned(),
            seconds: 1.0,
            noted: Noted {
                times: shares.to_vec(),
                values: shares.map(|share| f64::from(share) * 90.0).to_vec(),
                tracks: vec![Track {
                    part: 1,
                    translations: vec![Vec3::ZERO; 5],
                    rotations: turned.to_vec(),
                    scales: vec![Vec3::ONE],
                }],
                stays: Vec::new(),
            },
            is_kept: false,
        }],
    };
    let moved = gates.iter().map(|&part| Moved {
        part,
        is_mirrored: false,
        moves: Some(&moves),
    });
    let moved: Vec<Moved> = moved.collect();
    // It hangs there too. At 29 degrees of 90.
    let found = said_of_moves(yard, &["quay_3"], &moved);
    let expected = ["gate_a", "gate_b"].map(|gate| {
        let what = format!("quay_3 is in the way of \"quay_0/{gate}/leaf\", from 0.3 s of open");
        (InTheWay, what)
    });
    assert_eq!(found, expected);
}

/// A movement of a second, from the first place of a part to the second one.
fn slid(rest: Vec<Part>, part: usize, places: [Vec3; 2], scales: Vec<Vec3>) -> Moves {
    Moves {
        rest,
        movements: vec![Moving {
            name: "slide".to_owned(),
            seconds: 1.0,
            noted: Noted {
                times: vec![0.0, 1.0],
                values: vec![0.0, 1.0],
                tracks: vec![Track {
                    part,
                    translations: places.to_vec(),
                    rotations: vec![Quat::IDENTITY; 2],
                    scales,
                }],
                stays: Vec::new(),
            },
            is_kept: false,
        }],
    }
}

/// What is said of the movements, where nothing touches anything at rest.
fn said_of_moves(model: Model, by_hand: &[&str], moved: &[Moved]) -> Vec<(FindingKind, String)> {
    let mut found = said_with(model, by_hand, moved);
    found.retain(|(kind, _)| *kind != TouchesNothing);
    found
}

fn itself(moves: &Moves) -> Moved<'_> {
    Moved {
        part: 0,
        is_mirrored: false,
        moves: Some(moves),
    }
}

#[test]
fn a_size_that_changes_on_the_way_is_followed() {
    // From 1 m to 2 m wide: it comes to the crate, 0.3 m away, at 0.6 of its way.
    let yard = model(vec![
        ("tent", vec![around(0.5)], Mat4::IDENTITY),
        ("crate", vec![around(0.25)], at(1.05, 0.0, 0.0)),
    ]);
    let rest = vec![yard.parts[0].clone()];
    let moves = slid(rest, 0, [Vec3::ZERO; 2], vec![Vec3::ONE, Vec3::splat(2.0)]);
    let found = said_of_moves(yard, &["crate"], &[itself(&moves)]);
    let what = "crate is in the way of \"tent\", from 0.6 s of slide";
    assert_eq!(found, [(InTheWay, what.to_owned())]);
}

#[test]
fn what_moves_the_root_of_a_placed_model_is_left_out() {
    let yard = || {
        let mut yard = model(vec![
            ("cart", vec![around(0.25)], Mat4::IDENTITY),
            ("crate", vec![around(0.25)], at(2.0, 0.0, 0.0)),
        ]);
        let [holder, held] = holding(0, "yard", "cart", Mat4::IDENTITY);
        let last = yard.parts.pop();
        yard.parts = [holder, held].into_iter().chain(last).collect();
        yard
    };
    let places = [Vec3::ZERO, Vec3::new(4.0, 0.0, 0.0)];
    // The yard moves its cart.
    let moves = slid(yard().parts, 1, places, vec![Vec3::ONE]);
    let found = said_of_moves(yard(), &["crate"], &[itself(&moves)]);
    let what = "crate is in the way of \"yard/cart\", from 0.4 s of slide";
    assert_eq!(found, [(InTheWay, what.to_owned())]);
    // The cart moves its own root, which is where the yard places it.
    let rest = vec![part("cart", 0, Mat4::IDENTITY)];
    let moves = slid(rest, 0, places, vec![Vec3::ONE]);
    let moved = Moved {
        part: 1,
        ..itself(&moves)
    };
    let found = said_of_moves(yard(), &["crate"], &[moved]);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_movement_that_cannot_be_followed_is_said() {
    let yard = || {
        model(vec![
            ("cart", vec![around(0.25)], Mat4::IDENTITY),
            ("crate", vec![around(0.25)], at(2.0, 0.0, 0.0)),
        ])
    };
    // Its way is longer than a number says.
    let places = [Vec3::ZERO, Vec3::new(f32::MAX, 0.0, 0.0)];
    let rest = vec![part("cart", 0, Mat4::IDENTITY)];
    let moves = slid(rest, 0, places, vec![Vec3::ONE]);
    let why = "not looked at: a place on the way has numbers that are too large, or is flat";
    let one = format!("the movement slide of \"cart\" is {why}");
    let found = said_of_moves(yard(), &["crate"], &[itself(&moves)]);
    assert_eq!(found, [(NotTried, one)]);
    let two = format!("2 movements, the first slide of \"cart\", are {why}");
    let found = said_of_moves(yard(), &["crate"], &[itself(&moves), itself(&moves)]);
    assert_eq!(found, [(NotTried, two)]);
}

/// A sheet of so many squares on each side. `at` gives the place of a point, from 0 to 1 along each.
fn sheet(squares: u32, at: impl Fn(f32, f32) -> Vec3) -> Surface {
    let share = |at: u32| at as f32 / squares as f32;
    let points = (0..=squares).flat_map(|row| (0..=squares).map(move |column| (column, row)));
    let positions: Vec<Vec3> = points
        .map(|(column, row)| at(share(column), share(row)))
        .collect();
    let next = squares + 1;
    let corners = (0..squares).flat_map(|row| (0..squares).map(move |it| row * next + it));
    let triangles =
        corners.flat_map(|it| [[it, it + next, it + 1], [it + 1, it + next, it + next + 1]]);
    Surface {
        normals: vec![Vec3::Y; positions.len()],
        triangles: triangles.collect(),
        positions,
        ..Surface::default()
    }
}

#[test]
fn a_heavy_piece_under_a_portal_is_followed_in_time() {
    // The portal slides 4 m along it, and nothing touches: the box of one is in that of the other for 3 m.
    let side = |x: f32| sheet(2, move |a, b| Vec3::new(x, a - 0.5, 0.2 * b - 0.1));
    let heavy = sheet(100, |a, b| Vec3::new(a - 0.5, 0.2 * a, 3.0 * b - 1.5));
    let start = Vec3::new(0.0, 0.0, -2.0);
    let yard = model(vec![
        (
            "portal",
            vec![side(-1.0), side(1.0)],
            Mat4::from_translation(start),
        ),
        ("cover", vec![heavy], Mat4::IDENTITY),
    ]);
    let rest = vec![yard.parts[0].clone()];
    let moves = slid(rest, 0, [start, -start], vec![Vec3::ONE]);
    let found = said_of_moves(yard, &["cover"], &[itself(&moves)]);
    // Over the work that is allowed, a sentence says so.
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn the_work_that_is_allowed_takes_a_few_seconds() {
    // Two heavy sheets 8 mm from each other, the one sliding all along the other: one of them is copied at
    // each moment, until the work that is allowed is over. Its time is printed.
    let heavy = || sheet(100, |a, b| Vec3::new(a - 0.5, 0.2 * a, 20.0 * b - 10.0));
    let under = Vec3::new(0.0, -0.008, 0.0);
    let yard = model(vec![
        ("plate", vec![heavy()], Mat4::from_translation(under)),
        ("cover", vec![heavy()], Mat4::IDENTITY),
    ]);
    let rest = vec![yard.parts[0].clone()];
    let places = [under - Vec3::Z * 10.0, under + Vec3::Z * 10.0];
    let moves = slid(rest, 0, places, vec![Vec3::ONE]);
    let found = said_of_moves(yard, &["cover"], &[itself(&moves)]);
    let what = "the piece put by hand was looked at where it is, and not on the way of what moves: \
                the model takes too long";
    assert_eq!(found, [(FindingKind::NotRead, what.to_owned())]);
}

/// Puts parts at these places of the model, as a hand does: none of them holds another.
fn puts(places: &[(usize, Mat4)]) -> Puts {
    let moved = places.iter().map(|&(part, world)| standing::Put {
        part,
        local: world,
        world,
    });
    Puts {
        moved: moved.collect(),
        gone: Vec::new(),
    }
}

#[test]
fn a_model_looked_at_again_is_said_as_the_first_time() {
    let yard = || {
        model(vec![
            ("wall", vec![wall()], Mat4::IDENTITY),
            ("ball", vec![ball(0.25, 32)], at(0.0, 0.0, 1.0)),
            ("lamp", vec![around(0.1)], at(0.5, 0.0, 0.1)),
        ])
    };
    let by_hand = ["ball", "lamp"];
    let reading = Reading {
        model: yard(),
        findings: Vec::new(),
    };
    let folder = Folder::open(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let facts = Facts::of(Path::new("yard.glb"), &reading, &folder).unwrap();
    let put = by_hand.map(|key| Put {
        key,
        place: "yard.placed.toml:3".to_owned(),
        meant: &[],
        is_added: false,
    });
    let mut looked = Looked::new(&reading.model);
    let mut look = |puts: &Puts, is_wanted: bool| {
        let wanted = Arc::new(AtomicBool::new(is_wanted));
        let found = looked.look(
            (puts, None, Ground::default()),
            (&facts, &put[..]),
            &[],
            &wanted,
        )?;
        let found = found.into_iter().map(|it| (it.kind, it.what));
        Some(found.collect::<Vec<_>>())
    };
    // Over the wall, in it, away from it, back in it, where the script has it, and gone with the wall.
    let places = [1.0, 0.1, 3.0, 0.1].map(|far| puts(&[(1, at(0.0, 0.0, far))]));
    let last = Puts {
        gone: vec![0],
        ..puts(&[(1, at(0.0, 0.0, 0.1))])
    };
    let mut seen = Vec::new();
    for puts in places.into_iter().chain([Puts::default(), last]) {
        // One that is stopped gives nothing, and leaves nothing behind.
        assert_eq!(look(&puts, false), None);
        let mut model = yard();
        puts.clone().swap(&mut model);
        for &part in &puts.gone {
            model.parts[part].mesh = None;
        }
        let expected = said(model, &by_hand);
        assert_eq!(look(&puts, true), Some(expected.clone()));
        seen.push(expected);
    }
    assert!(!seen[1].is_empty() && seen[1] != seen[0], "{seen:?}");
    assert_eq!(seen[1], seen[3]);
}

#[test]
fn a_moment_goes_on_from_where_a_hand_put_the_parts() {
    // A gate with its leaf, moved by 5 m, whose leaf slides by 1 m.
    let [root, gate] = holding(0, "yard", "gate", Mat4::IDENTITY);
    let leaf = Part {
        parent: Some(1),
        ..part("leaf", 0, Mat4::IDENTITY)
    };
    let yard = Model {
        parts: vec![root, gate, leaf],
        ..Model::default()
    };
    let rest = holding(0, "gate", "leaf", Mat4::IDENTITY).to_vec();
    let moves = slid(rest, 1, [Vec3::ZERO, Vec3::X], vec![Vec3::ONE]);
    let moved = Moved {
        part: 1,
        ..itself(&moves)
    };
    let there = at(0.0, 0.0, 5.0);
    let by_hand = Puts {
        moved: [(1, there), (2, Mat4::IDENTITY)]
            .map(|(part, local)| standing::Put {
                part,
                local,
                world: there,
            })
            .to_vec(),
        gone: Vec::new(),
    };
    let puts = moved.puts(&yard, &by_hand, "slide", 0.5).unwrap();
    let worlds: Vec<_> = puts.moved.iter().map(|put| (put.part, put.world)).collect();
    assert_eq!(worlds, [(1, there), (2, at(0.5, 0.0, 5.0))]);
    // Where the script has it, only the leaf is elsewhere.
    let puts = moved.puts(&yard, &Puts::default(), "slide", 1.0).unwrap();
    let worlds: Vec<_> = puts.moved.iter().map(|put| (put.part, put.world)).collect();
    assert_eq!(worlds, [(2, at(1.0, 0.0, 0.0))]);
    assert!(moved.puts(&yard, &by_hand, "open", 0.5).is_none());
}

#[test]
fn a_piece_that_its_own_script_moves_goes_as_a_run_has_it() {
    // A cart that its script turns by 30 degrees, then slides by 2 m along X, and turns on the way.
    let by_script = |share: f64| {
        let turned = Place::HERE.turned(Axis::Y, 30.0 + 40.0 * share).unwrap();
        turned.moved([2.0 * share, 0.0, 0.0]).unwrap()
    };
    let local = |place: &Place| Stand::of(place, None).local.matrix();
    let cart = |world: Mat4| {
        let [holder, held] = holding(0, "yard", "cart", Mat4::IDENTITY);
        let held = Part {
            local: world,
            world,
            ..held
        };
        vec![holder, held]
    };
    let noted = |places: Vec<Mat4>| {
        let places: Vec<_> = (places.iter())
            .map(|it| motions::Place::of(it).unwrap())
            .collect();
        Moves {
            rest: cart(local(&by_script(0.0))),
            movements: vec![Moving {
                name: "slide".to_owned(),
                seconds: 1.0,
                noted: Noted {
                    times: vec![0.0, 1.0],
                    values: vec![0.0, 1.0],
                    tracks: vec![Track {
                        part: 1,
                        translations: places.iter().map(|it| it.translation).collect(),
                        rotations: places.iter().map(|it| it.rotation).collect(),
                        scales: vec![Vec3::ONE],
                    }],
                    stays: Vec::new(),
                },
                is_kept: false,
            }],
        }
    };
    let at = Some([1.0, 0.0, 3.0]);
    for (at, turn) in [(at, 0.0), (at, 50.0), (None, 50.0)] {
        // A run puts the piece by hand at each value of the setting.
        let run = |share: f64| local(&put_by_hand(&by_script(share), at, turn).unwrap());
        let by_hand = puts(&[(1, run(0.0))]);
        let mut moves = noted([0.0, 1.0].map(|share| local(&by_script(share))).to_vec());
        let fixed: HashSet<usize> = at.map(|_| 1).into_iter().collect();
        once_put(&mut moves, &by_hand, &fixed);
        // It turns on the spot, and does not go along any more.
        let stays: Vec<usize> = at.map(|_| 1).into_iter().collect();
        assert_eq!(moves.movements[0].noted.stays, stays);
        let yard = Model {
            parts: cart(local(&by_script(0.0))),
            ..Model::default()
        };
        for share in [0.0, 1.0] {
            let seen = itself(&moves).puts(&yard, &by_hand, "slide", share as f32);
            let seen = seen.unwrap().moved[0].world;
            let ran = run(share);
            let what = format!("{at:?}, turned by {turn}, at {share}: {seen}, and not {ran}");
            assert!(seen.abs_diff_eq(ran, 1e-4), "{what}");
        }
    }
}

#[test]
fn a_piece_that_a_hand_put_is_not_slid_into_another() {
    let yard = |cart: Mat4| {
        let mut yard = model(vec![
            ("cart", vec![around(0.25)], Mat4::IDENTITY),
            ("crate", vec![around(0.25)], at(2.0, 0.0, 1.0)),
        ]);
        let [holder, mut held] = holding(0, "yard", "cart", Mat4::IDENTITY);
        (held.local, held.world) = (cart, cart);
        let last = yard.parts.pop();
        yard.parts = [holder, held].into_iter().chain(last).collect();
        yard
    };
    let there = at(0.0, 0.0, 1.0);
    let places = [Vec3::ZERO, Vec3::new(4.0, 0.0, 0.0)];
    let mut moves = slid(yard(Mat4::IDENTITY).parts, 1, places, vec![Vec3::ONE]);
    // As the script slides it, the crate would be in its way.
    let found = said_of_moves(yard(there), &["crate"], &[itself(&moves)]);
    assert_eq!(found.len(), 1);
    once_put(&mut moves, &puts(&[(1, there)]), &HashSet::from([1]));
    assert_eq!(moves.movements[0].noted.stays, [1]);
    let found = said_of_moves(yard(there), &["crate"], &[itself(&moves)]);
    assert!(found.is_empty(), "{found:?}");
    // Given back to its script, it follows it again.
    once_put(&mut moves, &Puts::default(), &HashSet::new());
    assert!(moves.movements[0].noted.stays.is_empty());
}

#[test]
fn the_way_of_a_part_goes_from_its_start_to_its_end() {
    let mut gate = model(vec![("leaf", vec![around(0.5)], Mat4::IDENTITY)]);
    gate.parts = holding(0, "gate", "leaf", at(0.0, 0.0, 5.0)).to_vec();
    let moves = slid(
        gate.parts.clone(),
        1,
        [Vec3::ZERO, Vec3::X],
        vec![Vec3::ONE],
    );
    let way = |part: usize| {
        let moved = itself(&moves);
        moved.sweeps(&gate, &Puts::default(), ("slide", part), 2)
    };
    let boxes = way(1).unwrap();
    let firsts: Vec<Vec3> = boxes.iter().map(|corners| corners[0]).collect();
    let first = Vec3::new(-0.5, -0.5, 4.5);
    assert_eq!(firsts, [0.0, 0.5, 1.0].map(|by| first + Vec3::X * by));
    assert_eq!(boxes[2][7], first + Vec3::new(2.0, 1.0, 1.0));
    // What the movement does not move has no way.
    assert!(way(0).is_none());
}

#[test]
fn the_way_of_a_part_is_that_of_what_a_hand_left_in_it() {
    // A gate that a hand moved and turned. Its leaf holds a bell, which the hand moved in it, and a flag, which
    // it took away.
    let mut gate = model(vec![("leaf", vec![around(0.5)], Mat4::IDENTITY)]);
    let [root, leaf] = holding(0, "gate", "leaf", Mat4::IDENTITY);
    let held = |name: &str, x: f32| Part {
        parent: Some(1),
        ..part(name, 0, at(x, 0.0, 0.0))
    };
    gate.parts = vec![root, leaf, held("bell", 3.0), held("flag", 9.0)];
    let there = at(0.0, 0.0, 5.0) * Mat4::from_rotation_y(FRAC_PI_4);
    let put = |part: usize, local: Mat4, world: Mat4| standing::Put { part, local, world };
    let bell = at(1.0, 0.0, 0.0);
    let by_hand = Puts {
        moved: vec![
            put(0, there, there),
            put(1, Mat4::IDENTITY, there),
            put(2, bell, there * bell),
        ],
        gone: vec![3],
    };
    let ends = [Vec3::ZERO, Vec3::X * 2.0];
    let moves = slid(gate.parts.clone(), 1, ends, vec![Vec3::ONE]);
    let moved = itself(&moves);
    let boxes = moved.sweeps(&gate, &by_hand, ("slide", 1), 2).unwrap();
    for (step, corners) in boxes.iter().enumerate() {
        // As the moment that is shown has it.
        let puts = moved.puts(&gate, &by_hand, "slide", step as f32 / 2.0);
        let puts = puts.unwrap().moved;
        let leaf = puts.iter().find(|put| put.part == 1).unwrap().world;
        // From its own side to the far one of the bell.
        for (corner, own) in [(0, Vec3::splat(-0.5)), (7, Vec3::new(1.5, 0.5, 0.5))] {
            let (found, expected) = (corners[corner], leaf.transform_point3(own));
            assert!(found.distance(expected) < 1e-4, "{found}, not {expected}");
        }
    }
}

#[test]
fn what_is_meant_for_nothing_is_left_to_the_check() {
    let reading = Reading {
        model: model(vec![
            ("wall", vec![wall()], Mat4::IDENTITY),
            ("ball", vec![ball(0.25, 32)], at(0.0, 0.0, 3.0)),
        ]),
        findings: Vec::new(),
    };
    let folder = Folder::open(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let facts = Facts::of(Path::new("yard.glb"), &reading, &folder).unwrap();
    let meant = ["wall".to_owned(), "air".to_owned()];
    let put = [Put {
        key: "ball",
        place: "yard.placed.toml:3".to_owned(),
        meant: &meant,
        is_added: false,
    }];
    let ground = Ground::default();
    let checked = meets::of(&reading.model, &facts, &put, None, ground, &[]);
    assert_eq!(checked.len(), 1, "{checked:?}");
    let mut looked = Looked::new(&reading.model);
    let wanted = Arc::new(AtomicBool::new(true));
    let puts = Puts::default();
    let found = looked.look((&puts, None, ground), (&facts, &put[..]), &[], &wanted);
    assert!(found.unwrap().is_empty());
}
