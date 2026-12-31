use super::*;
use crate::by_hand::sliding::tests::{Yard, as_made, assert_near, at};
use crate::solids::{Axis, Place};

/// Eight pixels, for a camera that is near.
const WITHIN: f64 = 0.05;

/// With a slab that the script draws, and a crate to move.
fn yard(crate_at: Place) -> Yard {
    let mut yard = Yard::new();
    yard.stands.iter_mut().for_each(|it| it.given = None);
    yard.put("crate", Some(0), crate_at, Some([1.0; 3]));
    yard
}

fn line_up(yard: &Yard, at: [f64; 3]) -> LinedUp {
    near(yard, "yard/crate").line_up(at, WITHIN)
}

fn near(yard: &Yard, key: &str) -> Near {
    let trees = Trees::new(Arc::new(yard.model.clone()));
    let (placer, worlds) = (yard.placer(), as_made(&trees));
    let said: (&[Piece], &Worlds) = (&[], &worlds);
    let (_, near) = Near::with_load(&trees, &placer, said, key).expect("a piece");
    near.expect("it shows something")
}

#[track_caller]
fn assert_line(line: Option<&Line>, key: &str, from: [f64; 3], to: [f64; 3], far: f64) {
    let line = line.expect("a line");
    assert_eq!(line.key, key);
    assert_near(line.from.to_array(), from, 1e-3);
    assert_near(line.to.to_array(), to, 1e-3);
    assert!((line.far - far).abs() < 1e-3, "{line:?}");
}

#[test]
fn a_piece_lines_up_with_the_side_of_the_next() {
    let mut yard = yard(Place::HERE);
    yard.put("next", Some(0), at([0.03, 0.0, 2.0]), Some([1.0, 0.8, 1.0]));
    // Its side goes on the other side, and the way that is left is said. The slab, whose middle is as
    // near, holds the piece.
    let lined = line_up(&yard, [0.0, 0.0, 0.3]);
    assert_eq!(lined.at, [0.03, 0.0, 0.3]);
    let [Some(line), None] = &lined.lines else {
        panic!("{lined:?}");
    };
    let (from, to) = ([-0.47, 0.0, 0.8], [-0.47, 0.0, 1.5]);
    assert_line(Some(line), "yard/next", from, to, 0.7);

    // Two sides that touch are at 0.
    let lined = line_up(&yard, [0.0, 0.0, 0.96]);
    assert_eq!(lined.at, [0.03, 0.0, 1.0]);
    let [along, across] = &lined.lines;
    let corner = [-0.47, 0.0, 1.5];
    assert_line(along.as_ref(), "yard/next", corner, corner, 0.0);
    let other = [0.53, 0.0, 1.5];
    assert_line(across.as_ref(), "yard/next", corner, other, 0.0);

    // Farther than what is asked for, it stays where the hand is.
    let there = [-0.03, 0.0, 0.3];
    let lined = line_up(&yard, there);
    assert_eq!((lined.at, lined.lines), (there, [None, None]));
}

#[test]
fn the_middle_of_a_wider_piece_is_a_line_too() {
    let mut yard = yard(Place::HERE);
    yard.put("wide", Some(0), at([0.0, 0.0, -2.0]), Some([3.0, 1.0, 1.0]));
    let lined = line_up(&yard, [0.02, 0.0, 0.0]);
    assert_eq!(lined.at, [0.0, 0.0, 0.0]);
    let (from, to) = ([0.0, 0.0, -0.5], [0.0, 0.0, -1.5]);
    assert_line(lined.lines[0].as_ref(), "yard/wide", from, to, 1.0);
}

#[test]
fn the_lines_go_down_with_the_piece() {
    // In a group that is laid down, the text says the height along another axis.
    let laid = Place::HERE.turned(Axis::X, 90.0).unwrap();
    for (group, on_lid) in [(Place::HERE, [0.02, 0.8, 0.0]), (laid, [0.02, 0.0, -0.8])] {
        let mut yard = Yard::new();
        yard.stands.iter_mut().for_each(|it| it.given = None);
        let row = yard.put("row", Some(0), group, None);
        yard.put("crate", Some(row), Place::HERE, Some([1.0; 3]));
        yard.put("next", Some(0), at([0.0, 0.0, 2.5]), Some([1.0, 3.0, 1.0]));
        let near = near(&yard, "yard/row/crate");
        let lined = near.line_up(on_lid, WITHIN);
        let before = lined.lines[0].clone().expect("a line");
        assert_eq!(lined.at[0], 0.0);
        let rested = near.rested(lined, [0.0; 3]);
        assert_eq!(rested.at, [0.0; 3]);
        let [from, to] = [before.from, before.to].map(|end| (end - DVec3::Y * 0.8).to_array());
        assert_line(rested.lines[0].as_ref(), "yard/next", from, to, before.far);
    }
}

#[test]
fn what_is_3_metres_away_is_not_near() {
    for (far, expected) in [(2.9, 0.0), (3.1, 0.02)] {
        let mut yard = yard(Place::HERE);
        let next = at([0.0, 0.0, 1.0 + far]);
        yard.put("next", Some(0), next, Some([1.0; 3]));
        let lined = line_up(&yard, [0.02, 0.0, 0.0]);
        assert_eq!(lined.at, [expected, 0.0, 0.0], "{far} m");
    }
}

#[test]
fn what_goes_with_a_piece_is_not_what_it_lines_up_with() {
    let mut yard = yard(Place::HERE);
    yard.put("lid", Some(0), at([0.02, 1.0, 0.0]), Some([1.0, 0.1, 1.0]));
    let there = [0.01, 0.0, 0.0];
    let lined = line_up(&yard, there);
    assert_eq!((lined.at, lined.lines), (there, [None, None]));
}

#[test]
fn what_a_piece_is_sunk_in_gives_no_line() {
    let mut yard = yard(at([0.0, -0.4, 0.0]));
    // The slab, whose middle is as near, is over the foot of the piece.
    let there = [0.02, -0.4, 0.0];
    let lined = near(&yard, "yard/crate").sunk(0.4).line_up(there, WITHIN);
    assert_eq!((lined.at, lined.lines), (there, [None, None]));
    // The line to another one is over the slab.
    yard.put("next", Some(0), at([0.0, 0.0, 2.5]), Some([1.0; 3]));
    let lined = near(&yard, "yard/crate").sunk(0.4).line_up(there, WITHIN);
    assert_eq!(lined.at, [0.0, -0.4, 0.0]);
    let line = lined.lines[0].as_ref().expect("a line");
    assert!(line.from.y.abs() < 1e-6, "{line:?}");
}

#[test]
fn a_shed_on_the_same_floor_gives_no_line() {
    // Heights that 32 bits make higher, or lower, than they are.
    for height in [0.0, 0.1, 0.3, 0.7, 0.9] {
        let mut yard = yard(at([0.0, height, 0.0]));
        let shed = at([0.02, height, 0.0]);
        yard.put("shed", Some(0), shed, Some([3.0, 2.0, 3.0]));
        let there = [0.0, height, 0.0];
        let lined = line_up(&yard, there);
        assert_eq!((lined.at, lined.lines), (there, [None, None]));
    }
}

#[test]
fn two_that_are_turned_alike_line_up_by_their_own_axes() {
    // Around the origin: it moves along the axes that are turned.
    let turned = |place: [f64; 3]| at(place).turned(Axis::Y, 30.0).unwrap();
    // The same box, turned by a quarter more.
    for more in [0.0, 90.0, -90.0] {
        let mut yard = yard(turned([0.0; 3]));
        let next = turned([0.03, 0.0, 2.0]).at();
        let next = Place::HERE.put(next, 30.0 + more).unwrap();
        yard.put("next", Some(0), next, Some([1.0; 3]));
        let lined = line_up(&yard, [0.0, 0.0, 0.0]);
        // 3 cm along its own X.
        assert_near(lined.at, [0.026, 0.0, -0.015], 1e-9);
        let [Some(line), None] = &lined.lines else {
            panic!("{lined:?}");
        };
        assert!((line.far - 1.0).abs() < 1e-3, "{line:?}");
        let way = line.to - line.from;
        assert_near(way.to_array(), [0.5, 0.0, 0.866], 1e-3);
    }

    // By the box around one that is turned in another way: half its diagonal is 707 mm.
    let mut yard = yard(Place::HERE);
    let next = Place::HERE.put([1.24, 0.0, 0.3], 45.0).unwrap();
    yard.put("next", Some(0), next, Some([1.0; 3]));
    let lined = line_up(&yard, [0.0, 0.0, 0.0]);
    assert_eq!(lined.at, [0.033, 0.0, 0.0]);
    assert_eq!(lined.lines[1], None);
}

#[test]
fn several_line_up_by_the_box_around_them_all() {
    let mut yard = yard(Place::HERE);
    yard.put("other", Some(0), at([1.5, 0.0, 0.0]), Some([1.0; 3]));
    // Its far side is 3 cm past that of the other one, and nothing of the crate is near a side of it.
    yard.put("next", Some(0), at([1.53, 0.0, 2.5]), Some([1.0; 3]));
    let trees = Trees::new(Arc::new(yard.model.clone()));
    let (placer, worlds) = (yard.placer(), as_made(&trees));
    let said: (&[Piece], &Worlds) = (&[], &worlds);
    let taken = Taken {
        key: "yard/crate",
        others: &["yard/other".to_owned()],
    };
    let (_, near) = Near::with_load(&trees, &placer, said, taken).expect("a piece");
    let lined = near.expect("it shows something").line_up([0.0; 3], WITHIN);
    assert_eq!(lined.at, [0.03, 0.0, 0.0]);
    let line = lined.lines[0].as_ref().expect("a line");
    assert_eq!(line.key, "yard/next");
    // Alone, it has the other one beside it, and not the next.
    let lined = line_up(&yard, [0.0; 3]);
    assert!(lined.lines[0].is_none(), "{lined:?}");
}

/// What the first crate lines up with where it is, when another one is chosen with it.
fn line_up_both(yard: &Yard) -> LinedUp {
    let trees = Trees::new(Arc::new(yard.model.clone()));
    let (placer, worlds) = (yard.placer(), as_made(&trees));
    let said: (&[Piece], &Worlds) = (&[], &worlds);
    let taken = Taken {
        key: "yard/crate",
        others: &["yard/other".to_owned()],
    };
    let (_, near) = Near::with_load(&trees, &placer, said, taken).expect("a piece");
    let near = near.expect("it shows something");
    let (_, at) = placer.at("yard/crate", &[]).expect("a piece");
    near.line_up(at, WITHIN)
}

#[test]
fn what_is_between_several_is_a_line_too() {
    let mut yard = yard(Place::HERE);
    yard.put("other", Some(0), at([3.0, 0.0, 0.0]), Some([1.0; 3]));
    yard.put("between", Some(0), at([1.53, 0.0, 0.0]), Some([1.0; 3]));
    // Their middle goes on its middle.
    let lined = line_up_both(&yard);
    assert_eq!(lined.at, [0.03, 0.0, 0.0]);
    assert_eq!(lined.lines[0].as_ref().expect("a line").key, "yard/between");
}

#[test]
fn what_holds_the_one_that_leads_gives_no_line() {
    let mut yard = yard(at([0.0, 0.1, 0.0]));
    yard.put("other", Some(0), at([3.0, 0.0, 0.0]), Some([1.0; 3]));
    // A side of it is 2 cm from a side of the crate, and the middle of the two is beside it.
    let pallet = Some([1.0, 0.1, 1.0]);
    yard.put("pallet", Some(0), at([0.02, 0.0, 0.0]), pallet);
    let lined = line_up_both(&yard);
    assert_eq!((lined.at, lined.lines), ([0.0, 0.1, 0.0], [None, None]));
}
