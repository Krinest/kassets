//! A script that no stop reaches. In a file of its own: what it leaves behind lasts as long as the
//! program of its tests.

mod common;

use std::time::{Duration, Instant};

use common::Project;
use kassets_script::ScriptErrorKind;

/// A line that calls nothing and goes round nothing is not a place where a script stops, and one can
/// be made to last: whoever asked is answered all the same.
#[test]
fn a_script_that_cannot_be_stopped_is_left_to_itself() {
    let mut script = String::from("local s = string.rep('a', 3e7)\nlocal t\n");
    script.push_str(&"t=s..s\n".repeat(20_000));
    let mut project = Project::new(&[("main.luau", &script), ("quick.luau", "return 1")]);
    project.limits.time = Duration::from_millis(500);
    for _ in 0..2 {
        let start = Instant::now();
        let error = project.run("main.luau").unwrap_err();
        println!("answered after {:?}: {error}", start.elapsed());
        assert_eq!(error.kind, ScriptErrorKind::TooLong, "{error}");
        assert!(start.elapsed() < Duration::from_secs(4));
    }
    // Not one more for each time it is run.
    let error = project.run("quick.luau").unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::NotRun, "{error}");

    // The places are given back when they end.
    let start = Instant::now();
    while project.run("quick.luau").is_err() {
        assert!(start.elapsed() < Duration::from_secs(600));
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("they ended after {:?} more", start.elapsed());
}
