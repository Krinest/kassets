use std::sync::Arc;

use glam::Vec3;

use super::*;
use crate::by_hand::read;
use crate::by_hand::sliding::tests::{Yard, as_made, assert_near, at, cuboid};
use crate::by_hand::writing::written_all;
use crate::solids::{Axis, Place};

/// With a slab that the script draws.
fn yard() -> Yard {
    let mut yard = Yard::new();
    yard.stands.iter_mut().for_each(|it| it.given = None);
    yard
}

/// Puts a crate of a metre.
fn put(yard: &mut Yard, name: &str, place: [f64; 3]) -> usize {
    yard.put(name, Some(0), at(place), Some([1.0; 3]))
}

fn load(yard: &Yard, key: &str) -> Load {
    let trees = Trees::new(Arc::new(yard.model.clone()));
    Load::new(&trees, &yard.placer(), (&[], &as_made(&trees)), key).expect("a piece")
}

#[track_caller]
fn assert_carries(yard: &Yard, key: &str, expected: &[&str]) {
    let load = load(yard, key);
    let keys: Vec<&str> = load.keys().collect();
    assert_eq!(keys, expected, "on {key}");
}

fn moves(at: [f64; 3], turn: Option<f64>, was: [f64; 3]) -> Gesture {
    Gesture::Moves {
        at: Some(at),
        turn,
        was: Some(was),
    }
}

#[test]
fn what_stands_on_a_piece_goes_with_it() {
    let mut yard = yard();
    put(&mut yard, "low", [0.0, 0.0, 0.0]);
    put(&mut yard, "middle", [0.0, 1.0, 0.0]);
    put(&mut yard, "high", [0.2, 2.0, 0.1]);
    // Against the lowest one: its lid is as high as the foot of what is on that one.
    put(&mut yard, "beside", [1.0, 0.0, 0.0]);

    let load = load(&yard, "yard/low");
    let was = [[0.0, 1.0, 0.0], [0.2, 2.0, 0.1]];
    let keys = ["yard/middle", "yard/high"].map(str::to_owned);
    let both = |at: [[f64; 3]; 2], turn: Option<f64>| {
        let all = keys.iter().cloned().zip(at).zip(was);
        let all = all.map(|((key, at), was)| (key, moves(at, turn, was)));
        all.collect::<Vec<_>>()
    };
    let moved = load.follow([3.0, 0.0, 1.0], 0.0);
    assert_eq!(moved, both([[3.0, 1.0, 1.0], [3.2, 2.0, 1.1]], None));
    // Around the pivot of the one that is held: what was at its +X goes to its -Z.
    let turned = load.follow([3.0, 0.0, 1.0], 90.0);
    let expected = both([[3.0, 1.0, 1.0], [3.1, 2.0, 0.8]], Some(90.0));
    assert_eq!(turned, expected);
    assert!(load.follow([0.0, 0.0, 0.0], 0.0).is_empty());

    assert_carries(&yard, "yard/middle", &["yard/high"]);
    assert_carries(&yard, "yard/high", &[]);
    assert_carries(&yard, "yard/beside", &[]);
}

#[test]
fn what_stands_on_something_else_too_stays() {
    let mut yard = yard();
    put(&mut yard, "left", [0.0, 0.0, 0.0]);
    let plank = Some([3.0, 0.1, 0.4]);
    yard.put("plank", Some(0), at([1.0, 1.0, 0.0]), plank);
    // On this one alone, it goes with it.
    assert_carries(&yard, "yard/left", &["yard/plank"]);
    put(&mut yard, "right", [2.0, 0.0, 0.0]);
    put(&mut yard, "on_plank", [1.0, 1.1, 0.0]);
    put(&mut yard, "on_left", [0.0, 1.1, 0.0]);
    assert_carries(&yard, "yard/left", &[]);
    assert_carries(&yard, "yard/plank", &["yard/on_plank", "yard/on_left"]);

    // Once one piece holds both ends, all of it goes.
    let mut yard = self::yard();
    yard.put("pallet", Some(0), Place::HERE, Some([4.0, 0.1, 1.0]));
    put(&mut yard, "left", [-1.0, 0.1, 0.0]);
    put(&mut yard, "right", [1.0, 0.1, 0.0]);
    yard.put("plank", Some(0), at([0.0, 1.1, 0.0]), plank);
    let all = ["yard/left", "yard/right", "yard/plank"];
    assert_carries(&yard, "yard/pallet", &all);

    // The ground holds too, where there is no slab: a post that leans on a crate.
    let mut yard = self::yard();
    put(&mut yard, "crate", [6.0, -0.1, 0.0]);
    let post = at([0.0, 0.0, 0.0]).turned(Axis::Z, 30.0).unwrap();
    let post = post.moved([7.118, -0.075, 0.0]).unwrap();
    yard.put("post", Some(0), post, Some([0.1, 2.0, 0.1]));
    assert_carries(&yard, "yard/crate", &[]);
    // Once the ground is lower, the crate alone holds it.
    put(&mut yard, "deep", [-6.0, -1.1, 0.0]);
    assert_carries(&yard, "yard/crate", &["yard/post"]);
}

#[test]
fn what_is_sunk_in_a_piece_goes_with_it() {
    // A plant 5 cm deep in its pot, a candle 6 mm deep in its holder, a post in its deck.
    for (holder, height, thin) in [
        ([0.4, 0.5, 0.4], 0.45, 0.1),
        ([0.1, 0.05, 0.1], 0.044, 0.02),
        ([3.0, 0.1, 3.0], 0.05, 0.1),
    ] {
        let mut yard = yard();
        yard.put("holder", Some(0), Place::HERE, Some(holder));
        let sunk = at([0.01, height, 0.02]);
        yard.put("sunk", Some(0), sunk, Some([thin, 0.6, thin]));
        assert_carries(&yard, "yard/holder", &["yard/sunk"]);
        assert_carries(&yard, "yard/sunk", &[]);
    }
}

#[test]
fn two_shapes_of_a_part_that_go_into_each_other_have_an_inside() {
    let mut yard = yard();
    let pot = yard.put("pot", Some(0), Place::HERE, Some([0.4, 0.5, 0.4]));
    let mesh = yard.model.parts[pot].mesh.expect("a mesh");
    let earth = cuboid([0.3, 0.48, 0.3]);
    yard.model.meshes[mesh].surfaces.push(earth);
    yard.put(
        "plant",
        Some(0),
        at([0.01, 0.45, 0.02]),
        Some([0.1, 0.6, 0.1]),
    );
    assert_carries(&yard, "yard/pot", &["yard/plant"]);
}

#[test]
fn nothing_is_sunk_in_a_shape_that_is_open() {
    for is_open in [false, true] {
        let mut yard = yard();
        let mut pot = cuboid([0.4, 0.5, 0.4]);
        if is_open {
            pot.triangles
                .retain(|face| face.iter().any(|at| pot.positions[*at as usize].y < 0.25));
        }
        let pot = yard.mesh(pot);
        yard.part("pot", Some(0), Place::HERE, Some(pot));
        yard.put(
            "plant",
            Some(0),
            at([0.01, 0.25, 0.02]),
            Some([0.1, 0.6, 0.1]),
        );
        let expected: &[&str] = if is_open { &[] } else { &["yard/plant"] };
        assert_carries(&yard, "yard/pot", expected);
    }
}

#[test]
fn what_is_sunk_in_the_slab_stays() {
    // It leans on a crate: 5 cm deep in the slab, or just over it.
    for (deep, expected) in [(0.05, None), (-0.02, Some("yard/post"))] {
        let mut yard = yard();
        put(&mut yard, "crate", [0.0, 0.0, 0.0]);
        let along = deep / 30.0_f64.to_radians().cos();
        let post = at([0.0, -along, 0.0]).turned(Axis::Z, 30.0).unwrap();
        let post = post.moved([1.118, 0.025, 0.0]).unwrap();
        yard.put("post", Some(0), post, Some([0.1, 2.0, 0.1]));
        assert_carries(&yard, "yard/crate", expected.as_slice());
    }
}

#[test]
fn what_is_under_a_thin_one_does_not_hold_what_is_on_it() {
    // Tiles of 4 mm on the slab: each goes with those over it, and with none under it.
    let mut yard = yard();
    let tile = Some([0.3, 0.004, 0.3]);
    for (rank, name) in ["one", "two", "three"].into_iter().enumerate() {
        let height = 0.004 * rank as f64;
        yard.put(name, Some(0), at([0.0, height, 0.0]), tile);
    }
    assert_carries(&yard, "yard/one", &["yard/two", "yard/three"]);
    assert_carries(&yard, "yard/two", &["yard/three"]);
    assert_carries(&yard, "yard/three", &[]);

    // A crate on a mat, on the slab, then on the ground, where there is no slab.
    for place in [[0.0, 0.0, 0.0], [6.0, -0.1, 0.0]] {
        let mut yard = self::yard();
        let [x, y, z] = place;
        yard.put("mat", Some(0), at(place), Some([2.0, 0.004, 2.0]));
        put(&mut yard, "crate", [x, y + 0.004, z]);
        assert_carries(&yard, "yard/mat", &["yard/crate"]);
        assert_carries(&yard, "yard/crate", &[]);
    }
}

#[test]
fn a_turn_is_written_the_shorter_way_around() {
    let all = [0.0, 15.0, 180.0, -180.0, 195.0, -195.0, 360.0, 12.34, -0.0];
    let expected = [0.0, 15.0, 180.0, 180.0, -165.0, 165.0, 0.0, 12.3, 0.0];
    assert_eq!(all.map(around), expected);
    assert!(around(-0.0).is_sign_positive());
    // What is just past half a turn is half a turn, and twice is once.
    for near in [-179.97, 180.03, -180.04, 179.96] {
        assert_eq!(around(near), 180.0, "{near}");
        assert_eq!(around(around(near)), 180.0, "{near}");
    }
}

#[test]
fn a_turn_stays_the_shorter_way_around() {
    let mut yard = yard();
    put(&mut yard, "low", [0.0, 0.0, 0.0]);
    put(&mut yard, "high", [0.0, 1.0, 0.0]);
    let pieces = ["yard/low", "yard/high"].map(|key| Piece {
        line: 1,
        key: key.to_owned(),
        does: Does::Moves(Moved {
            turn: 270.0,
            ..Moved::default()
        }),
        meant: Arc::default(),
    });
    let placer = yard.placer();
    let puts = placer.put(&pieces).unwrap();
    let trees = Trees::new(Arc::new(yard.model.clone()));
    let worlds = trees.worlds(&puts).unwrap();
    let load = Load::new(&trees, &placer, (&pieces, &worlds), "yard/low").expect("a piece");
    // Four quarters: it is as it was.
    let (at, was) = ([0.0, 1.0, 0.0], [0.0, 1.0, 0.0]);
    let expected = |turn: f64| vec![("yard/high".to_owned(), moves(at, Some(turn), was))];
    assert_eq!(load.follow([0.0; 3], 0.0), expected(0.0));
    assert_eq!(load.follow([0.0; 3], 180.0), expected(180.0));
}

#[test]
fn the_pieces_of_a_move_are_those_that_its_text_would_say() {
    let mut yard = yard();
    put(&mut yard, "low", [0.0, 0.0, 0.0]);
    put(&mut yard, "middle", [0.0, 1.0, 0.0]);
    put(&mut yard, "high", [0.0, 2.0, 0.0]);
    put(&mut yard, "beside", [3.0, 0.0, 0.0]);
    let said = [
        ("yard/beside", moves([3.0, 0.0, 1.0], None, [3.0, 0.0, 0.0])),
        (
            "yard/high",
            moves([0.2, 2.0, 0.1], Some(15.0), [0.0, 2.0, 0.0]),
        ),
    ];
    let said = said.map(|(key, gesture)| (key.to_owned(), gesture));
    let text = written_all("", &said).unwrap();
    let pieces = read(&text).unwrap().pieces;
    let placer = yard.placer();
    let puts = placer.put(&pieces).unwrap();
    let trees = Trees::new(Arc::new(yard.model.clone()));
    let worlds = trees.worlds(&puts).unwrap();
    let load = Load::new(&trees, &placer, (&pieces, &worlds), "yard/low").expect("a piece");
    for (at, turn) in [([2.0, 0.0, -1.0], 0.0), ([2.0, 0.0, -1.0], 30.0)] {
        let text = written_all(&text, &load.follow(at, turn)).unwrap();
        let by_key = |mut pieces: Vec<Piece>| {
            pieces.sort_by(|one, two| one.key.cmp(&two.key));
            let all = pieces.into_iter().map(|it| (it.key, it.does));
            all.collect::<Vec<_>>()
        };
        let found = by_key(load.pieces(at, turn, &pieces));
        assert_eq!(found.len(), 3);
        assert_eq!(found, by_key(read(&text).unwrap().pieces));
    }
    // Back where it was, all is as it was.
    assert_eq!(load.pieces([0.0; 3], 0.0, &pieces), pieces);
}

#[test]
fn a_contact_is_within_5_millimetres() {
    for (height, is_carried) in [(1.0, true), (1.004, true), (0.996, true), (1.006, false)] {
        let mut yard = yard();
        put(&mut yard, "low", [0.0, 0.0, 0.0]);
        // Two planks that cross: no corner of one is over the other.
        yard.put(
            "across",
            Some(0),
            at([0.0, height, 0.0]),
            Some([3.0, 0.1, 0.2]),
        );
        let expected: &[&str] = if is_carried { &["yard/across"] } else { &[] };
        assert_carries(&yard, "yard/low", expected);
    }
}

#[test]
fn a_load_that_takes_too_long_to_find_says_so() {
    let mut yard = yard();
    put(&mut yard, "low", [0.0, 0.0, 0.0]);
    put(&mut yard, "high", [0.0, 1.0, 0.0]);
    let trees = Trees::new(Arc::new(yard.model.clone()));
    let placer = yard.placer();
    for (looks, is_cut) in [(1, true), (LOOKS, false)] {
        let worlds = as_made(&trees);
        let load = Load::within(looks, &trees, &placer, (&[], &worlds), "yard/low");
        let load = load.expect("a piece");
        assert_eq!(load.is_cut(), is_cut);
        assert_eq!(load.keys().count(), usize::from(!is_cut));
    }
}

#[test]
fn only_what_nothing_holds_up_hangs() {
    let mut yard = yard();
    put(&mut yard, "low", [0.0, 0.0, 0.0]);
    put(&mut yard, "high", [0.0, 1.0, 0.0]);
    put(&mut yard, "higher", [0.2, 2.0, 0.0]);
    let keys = ["yard/high", "yard/higher"].map(str::to_owned);
    let trees = Trees::new(Arc::new(yard.model.clone()));
    let placer = yard.placer();
    let hanging = |does: Does| {
        let pieces = [Piece {
            line: 1,
            key: "yard/low".to_owned(),
            does,
            meant: Arc::default(),
        }];
        let worlds = trees.worlds(&placer.put(&pieces).unwrap()).unwrap();
        over_nothing(&trees, &placer, (&pieces, &worlds), &keys).expect("little to look at")
    };
    let moved = |at: [f64; 3]| {
        hanging(Does::Moves(Moved {
            at: Some(at),
            ..Moved::default()
        }))
    };
    // Under a part of it, then beside it, and lower than it.
    assert!(moved([0.8, 0.0, 0.0]).is_empty());
    assert_eq!(moved([2.0, 0.0, 0.0]), keys);
    assert_eq!(moved([0.0, -0.1, 0.0]), keys);
    assert_eq!(hanging(Does::TakesAway { was: None }), keys);
}

#[test]
fn what_is_in_another_group_goes_the_same_way() {
    let group = at([1.0, 0.0, -0.5]).turned(Axis::Y, 37.0).unwrap();
    for group in [group, group.mirrored(Axis::X)] {
        let mut yard = yard();
        let row = yard.put("row", Some(0), group, None);
        yard.stands[row].given = None;
        let low = yard.put("low", Some(row), at([0.5, 0.0, 0.2]), Some([1.0; 3]));
        let pivot = yard.model.parts[low].pivot().as_dvec3();
        let high = pivot + DVec3::new(0.2, 1.0, 0.1);
        let high = put(&mut yard, "high", high.to_array());

        let load = load(&yard, "yard/row/low");
        let held = ([0.9, 0.0, -0.4], 30.0);
        let mut all = load.follow(held.0, held.1);
        assert_eq!(all.len(), 1);
        all.push((
            "yard/row/low".to_owned(),
            moves(held.0, Some(held.1), [0.0; 3]),
        ));
        let pieces = all.into_iter().map(|(key, gesture)| {
            let Gesture::Moves { at, turn, was } = gesture else {
                panic!("{gesture:?}");
            };
            let turn = turn.expect("a turn");
            Piece {
                line: 1,
                key,
                does: Does::Moves(Moved {
                    at,
                    turn,
                    was,
                    ..Moved::default()
                }),
                meant: Arc::default(),
            }
        });
        let pieces: Vec<Piece> = pieces.collect();
        let mut model = yard.model.clone();
        yard.placer().put(&pieces).unwrap().swap(&mut model);

        // Seen from the one that is held, the other did not move.
        let from = |model: &crate::Model| {
            let [low, high] = [low, high].map(|part| model.parts[part].world.as_dmat4());
            let seen = low.inverse() * high;
            [DVec3::ZERO, DVec3::X, DVec3::Z].map(|it| seen.transform_point3(it))
        };
        assert_ne!(model.parts[high].world, yard.model.parts[high].world);
        for (now, before) in from(&model).into_iter().zip(from(&yard.model)) {
            assert_near(now.to_array(), before.to_array(), 2e-3);
        }
    }
}

#[test]
fn a_piece_that_was_put_down_has_no_place_of_the_script() {
    let mut yard = yard();
    put(&mut yard, "low", [0.0, 0.0, 0.0]);
    let high = put(&mut yard, "high", [0.0, 1.0, 0.0]);
    let given = yard.stands[high].given.as_mut().unwrap();
    given.before.is_added = true;
    let found = load(&yard, "yard/low").follow([1.0, 0.0, 0.0], 0.0);
    let Gesture::Moves { at, was, .. } = &found[0].1 else {
        panic!("{found:?}");
    };
    assert_eq!((*at, *was), (Some([1.0, 1.0, 0.0]), None));
    let pivot = yard.model.parts[high].pivot();
    assert_eq!(pivot, Vec3::Y);
}

/// What goes with the first of these pieces when the others are chosen with it.
fn load_of(yard: &Yard, key: &str, others: &[&str]) -> Load {
    let others: Vec<String> = others.iter().map(|key| (*key).to_owned()).collect();
    let trees = Trees::new(Arc::new(yard.model.clone()));
    let said: (&[Piece], &Worlds) = (&[], &as_made(&trees));
    let taken = Taken {
        key,
        others: &others,
    };
    Load::new(&trees, &yard.placer(), said, taken).expect("a piece")
}

/// Two crates with a plank on both.
fn bridge() -> Yard {
    let mut yard = yard();
    put(&mut yard, "left", [0.0, 0.0, 0.0]);
    put(&mut yard, "right", [2.0, 0.0, 0.0]);
    let plank = Some([3.0, 0.1, 0.4]);
    yard.put("plank", Some(0), at([1.0, 1.0, 0.0]), plank);
    yard
}

#[test]
fn what_stands_on_two_that_are_chosen_goes_once() {
    let yard = bridge();
    assert_carries(&yard, "yard/left", &[]);
    let load = load_of(&yard, "yard/left", &["yard/right"]);
    assert_eq!(load.keys().collect::<Vec<_>>(), ["yard/plank"]);
    let right = moves([2.0, 0.0, 1.0], None, [2.0, 0.0, 0.0]);
    let right = ("yard/right".to_owned(), right);
    let plank = moves([1.0, 1.0, 1.0], None, [1.0, 1.0, 0.0]);
    let plank = ("yard/plank".to_owned(), plank);
    let there = [0.0, 0.0, 1.0];
    assert_eq!(load.follow(there, 0.0), [right.clone(), plank]);
    // Without what stands on them.
    let load = load.alone().expect("another one goes");
    assert_eq!(load.follow(there, 0.0), [right]);
    assert!(load_of(&yard, "yard/left", &[]).alone().is_none());
}

#[test]
fn several_turn_around_the_mean_of_their_pivots() {
    let yard = bridge();
    let load = load_of(&yard, "yard/left", &["yard/right"]);
    assert_eq!(load.turned(0.0), [0.0; 3]);
    // What was at the -X of the middle goes to its +Z.
    let there = load.turned(90.0);
    assert_eq!(there, [1.0, 0.0, 1.0]);
    let all = load.follow(there, 90.0);
    let right = moves([1.0, 0.0, -1.0], Some(90.0), [2.0, 0.0, 0.0]);
    let plank = moves([1.0, 1.0, 0.0], Some(90.0), [1.0, 1.0, 0.0]);
    let expected = [("yard/right", right), ("yard/plank", plank)];
    assert_eq!(
        all,
        expected.map(|(key, gesture)| (key.to_owned(), gesture))
    );
    // One alone turns around its pivot.
    assert_eq!(load_of(&yard, "yard/left", &[]).turned(90.0), [0.0; 3]);
}

#[test]
fn a_turn_that_is_turned_back_brings_several_back() {
    let crates = [
        ("one", [0.0, 0.0, 0.0]),
        ("two", [4.0, 0.0, 0.0]),
        ("three", [0.0, 0.0, 2.0]),
    ];
    for degrees in [15.0, 45.0, 90.0] {
        // Each time from the text alone, as a command does.
        let mut there = crates.map(|(_, at)| at);
        let mut turn = 0.0;
        for to in [degrees, 0.0] {
            let mut yard = yard();
            let pieces: Vec<Piece> = crates
                .iter()
                .zip(there)
                .map(|((name, was), at)| {
                    put(&mut yard, name, *was);
                    Piece {
                        line: 1,
                        key: format!("yard/{name}"),
                        does: Does::Moves(Moved {
                            at: Some(at),
                            turn,
                            was: Some(*was),
                            ..Moved::default()
                        }),
                        meant: Arc::default(),
                    }
                })
                .collect();
            let trees = Trees::new(Arc::new(yard.model.clone()));
            let others = ["yard/one", "yard/two"].map(str::to_owned);
            let taken = Taken {
                key: "yard/three",
                others: &others,
            };
            let said: (&[Piece], &Worlds) = (&pieces, &as_made(&trees));
            let load = Load::new(&trees, &yard.placer(), said, taken).expect("a piece");
            there[2] = load.turned(to);
            for (rank, (_, gesture)) in load.follow(there[2], to).into_iter().enumerate() {
                let Gesture::Moves { at: Some(at), .. } = gesture else {
                    panic!("{gesture:?}");
                };
                there[rank] = at;
            }
            turn = to;
        }
        for (now, (name, before)) in there.into_iter().zip(crates) {
            assert_eq!(now, before, "{name}, by {degrees} degrees");
        }
    }
}

#[test]
fn a_look_that_is_cut_leaves_all_that_stands_on_them() {
    let yard = bridge();
    let trees = Trees::new(Arc::new(yard.model.clone()));
    let (placer, worlds) = (yard.placer(), as_made(&trees));
    let taken = Taken {
        key: "yard/left",
        others: &["yard/right".to_owned()],
    };
    // Wherever it ends, as after the riders are known and before what is under the piece is.
    for looks in 0..LOOKS {
        let said: (&[Piece], &Worlds) = (&[], &worlds);
        let load = Load::within(looks, &trees, &placer, said, taken).expect("a piece");
        let keys: Vec<&str> = load.keys().collect();
        if !load.is_cut() {
            assert_eq!(keys, ["yard/plank"]);
            assert!(looks > 0);
            return;
        }
        assert!(keys.is_empty(), "{keys:?}, after {looks} looks");
        let all = load.follow([0.0, 0.0, 1.0], 0.0);
        assert!(all.len() == 1 && all[0].0 == "yard/right", "{all:?}");
    }
    panic!("it never ends");
}

#[test]
fn only_what_is_near_counts_as_looked_at() {
    // 200 crates with one on each, among 10,000 things.
    let mut yard = yard();
    let mut others = Vec::new();
    for rank in 0..9_800_i32 {
        let (x, z) = (f64::from(rank % 100) * 2.0, f64::from(rank / 100) * 2.0);
        put(&mut yard, &format!("crate_{rank}"), [x, 0.0, z]);
        if rank < 200 {
            put(&mut yard, &format!("on_{rank}"), [x, 1.0, z]);
            others.push(format!("yard/crate_{rank}"));
        }
    }
    let key = others.remove(0);
    let trees = Trees::new(Arc::new(yard.model.clone()));
    let (placer, worlds) = (yard.placer(), as_made(&trees));
    let taken = Taken {
        key: &key,
        others: &others,
    };
    // Each of the pairs would be 6 millions.
    let said: (&[Piece], &Worlds) = (&[], &worlds);
    let load = Load::within(LOOKS / 10, &trees, &placer, said, taken).expect("a piece");
    assert!(!load.is_cut());
    assert_eq!(load.keys().count(), 200);
}
