//! Which faces that share a plane are said, and which are not, through the real binary, on scripts
//! written here.

// The models written by hand are of no use here: a script makes them.
#[allow(dead_code)]
mod common;

use std::fs;

use serde_json::{Value, json};
use tempfile::TempDir;

use common::{document, run, text};

/// What `ka validate` finds in a model whose `make` is written, from the line 6 on. Two materials without
/// a picture are there: `red` and `blue`.
#[track_caller]
fn findings(make: &str) -> Vec<Value> {
    let script = format!(
        "local red = ka.material('red', {{ tint = '#a03028' }})\n\
         local blue = ka.material('blue', {{ tint = '#2840a0' }})\n\
         return ka.model({{\nversion = 1,\nmake = function()\n{make}\nend }})\n"
    );
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("thing.kasset"), script).unwrap();
    let output = run(folder.path(), &["validate", "thing.kasset", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let found = document(&output);
    println!("{found:#}");
    found["models"][0]["findings"].as_array().unwrap().clone()
}

/// The only finding, which is about faces that share a plane.
#[track_caller]
fn conflict(make: &str) -> Value {
    let found = findings(make);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0]["kind"], "faces_in_conflict");
    found[0].clone()
}

#[track_caller]
fn is_near(found: &Value, wanted: f64) {
    let number = found.as_f64().unwrap_or(f64::NAN);
    assert!((number - wanted).abs() < 2e-5, "{number} for {wanted}");
}

/// What a finding says of the two: the part and the material of each.
fn sides(finding: &Value) -> [&Value; 4] {
    let other = &finding["conflict"];
    [
        &finding["object"],
        &finding["material"],
        &other["object"],
        &other["material"],
    ]
}

#[test]
fn two_shapes_whose_faces_share_a_plane_are_a_warning() {
    let finding = conflict(
        "local tall = ka.box(0.376, 4.38, 0.75):paint(red)\n\
         local low = ka.box(0.376, 3.126, 0.375):paint(blue)\n\
         return ka.part('post', { tall, low })",
    );
    assert_eq!(sides(&finding), ["post", "red", "post", "blue"]);
    // The two sides.
    let conflict = &finding["conflict"];
    is_near(&conflict["area_m2"], 2.0 * 3.126 * 0.375);
    let at = [0_usize, 1, 2].map(|axis| conflict["at_m"][axis].as_f64().unwrap());
    assert!((at[0].abs() - 0.188).abs() < 1e-3, "{at:?}");
    assert!(at[1].abs() < 1.563 && at[2].abs() < 0.1875, "{at:?}");
    let lines = json!([
        [{"file": "thing.kasset", "line": 6}],
        [{"file": "thing.kasset", "line": 7}],
    ]);
    assert_eq!(conflict["lines"], lines);
    let message = finding["message"].as_str().unwrap();
    for word in ["\"post\"", "\"red\"", "\"blue\"", "2.34 m²"] {
        assert!(message.contains(word), "{word}: {message}");
    }
}

#[test]
fn a_single_end_in_the_same_plane_is_a_warning() {
    let finding = conflict(
        "return ka.part('post', {\n\
         ka.box(0.376, 4.38, 0.75):paint(red),\n\
         ka.box(1, 1, 0.375):move(0.312, 0, 0):paint(blue) })",
    );
    is_near(&finding["conflict"]["area_m2"], 0.375);
    is_near(&finding["conflict"]["at_m"][0], -0.188);
}

#[test]
fn two_shapes_in_the_same_place_are_a_warning() {
    let boxes = conflict(
        "local one = ka.box(1, 2, 3)\n\
         return ka.part('thing', { one:paint(red), one:paint(blue) })",
    );
    is_near(&boxes["conflict"]["area_m2"], 22.0);
    // What is round is made of flat faces.
    let rounds = conflict(
        "local one = ka.turned({ { 0.2, 0 }, { 0.2, 1 } }, { sides = 32 }):turn('x', 30)\n\
         return ka.part('thing', { one:paint(red), one:paint(blue) })",
    );
    let step = std::f64::consts::TAU / 32.0;
    let around = 32.0 * 2.0 * 0.2 * (step / 2.0).sin();
    let ends = 32.0 * 0.2 * 0.2 * step.sin();
    is_near(&rounds["conflict"]["area_m2"], around + ends);
}

#[test]
fn two_parts_whose_faces_share_a_plane_are_named() {
    // The rail lies along the other axis in its own space: only where it is put counts.
    let finding = conflict(
        "local post = ka.part('post', { ka.box(0.2, 1, 0.2):paint(red) })\n\
         local rail = ka.part('rail', { ka.box(0.2, 0.1, 1):paint(blue) })\n\
         return ka.part('frame', { post, rail:turn('y', 90):move(0.4, 0, 0) }):turn('y', 25):move(3, 0, 0)",
    );
    let wanted = ["frame/post", "red", "frame/rail", "blue"];
    assert_eq!(sides(&finding), wanted);
    // Its two sides, where it goes through the post, and its end.
    is_near(&finding["conflict"]["area_m2"], 3.0 * 0.2 * 0.1);
    let message = finding["message"].as_str().unwrap();
    assert!(message.contains("\"frame/post\"") && message.contains("\"frame/rail\""));
}

#[test]
fn two_parts_of_one_mesh_each_say_their_own_lines() {
    let found = findings(
        "local one = ka.part('post', { ka.box(1, 1, 1):paint(red), ka.box(1, 1, 1):paint(blue) })\n\
         local two = ka.part('post', { ka.box(1, 1, 1):paint(red), ka.box(1, 1, 1):paint(blue) })\n\
         return ka.part('row', { one:named('left'), two:named('right'):move(3, 0, 0) })",
    );
    assert_eq!(found.len(), 2, "{found:?}");
    for (path, line) in [("row/left", 6), ("row/right", 7)] {
        let own = found.iter().find(|finding| finding["object"] == path);
        let own = own.unwrap_or_else(|| panic!("nothing is said of {path}"));
        assert_eq!(sides(own), [path, "red", path, "blue"]);
        is_near(&own["conflict"]["area_m2"], 6.0);
        let lines = json!([{"file": "thing.kasset", "line": line}]);
        assert_eq!(own["conflict"]["lines"], json!([lines, lines]));
    }
}

#[test]
fn boxes_that_touch_say_nothing() {
    // One on the other: their faces look at each other, and their sides only share an edge.
    let stacked = "local one = ka.box(1, 1, 1)\n\
                   return ka.part('thing', { one:paint(red), one:move(0, 1, 0):paint(blue) })";
    assert_eq!(findings(stacked), [] as [Value; 0]);
    // One beside the other, by an edge only.
    let beside = "local one = ka.box(1, 1, 1)\n\
                  return ka.part('thing', { one:paint(red), one:move(1, 1, 0):paint(blue) })";
    assert_eq!(findings(beside), [] as [Value; 0]);
}

#[test]
fn shapes_that_go_into_each_other_say_nothing() {
    let crossed = "return ka.part('thing', {\n\
                   ka.box(1, 0.2, 0.2):paint(red),\n\
                   ka.box(0.1, 1, 0.1):paint(blue),\n\
                   ka.box(0.5, 0.5, 0.5):turn('y', 45):paint(blue) })";
    assert_eq!(findings(crossed), [] as [Value; 0]);
}

#[test]
fn a_conflict_too_small_to_be_seen_says_nothing() {
    // A corner of the second one goes over the top of the first one, on 5 mm by so much.
    let corner = |over: f64| {
        let along = 0.1 - over;
        format!(
            "local one = ka.box(0.1, 0.1, 0.1)\n\
             return ka.part('thing', {{ one:paint(red), one:move(0.095, 0, {along}):paint(blue) }})"
        )
    };
    assert_eq!(findings(&corner(0.005)), [] as [Value; 0]);
    // The top and the bottom.
    let finding = conflict(&corner(0.02));
    is_near(&finding["conflict"]["area_m2"], 2.0 * 0.005 * 0.02);
}
