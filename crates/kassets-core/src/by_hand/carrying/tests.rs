use std::sync::Arc;

use glam::Vec3;

use super::*;
use crate::by_hand::Moved;
use crate::by_hand::sliding::tests::{Yard, assert_near, at};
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
    Load::new(&trees, &yard.placer(), (&[], &Puts::default()), key).expect("a piece")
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
    put(&mut yard, "right", [2.0, 0.0, 0.0]);
    let plank = Some([3.0, 0.1, 0.4]);
    yard.put("plank", Some(0), at([1.0, 1.0, 0.0]), plank);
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
        let puts = Puts::default();
        let load = Load::within(looks, &trees, &placer, (&[], &puts), "yard/low");
        let load = load.expect("a piece");
        assert_eq!(load.is_cut(), is_cut);
        assert_eq!(load.keys().count(), usize::from(!is_cut));
    }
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
                does: Does::Moves(Moved { at, turn, was }),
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
