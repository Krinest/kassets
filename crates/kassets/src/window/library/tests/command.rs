//! The command of what is seen, copied from the menu at the end of the bar, for a model of a real folder:
//! what is tried on it, its variant, a moment of its movement, and where it is in the folder.

use clap::Parser;

use super::keeping::{path_of, the_only};
use super::kept::{BACK, SEAT, chair, on_disk};
use super::motions::door;
use super::*;
use crate::Cli;
use crate::window::tests::words_of;

impl Bench {
    /// Copies the command of the picture, and gives the words that a shell gives it.
    fn copies_the_command(&mut self) -> Vec<String> {
        self.click("bar-more");
        self.click("bar-more-copy-command");
        let copied = self.cx.read_from_clipboard().and_then(|item| item.text());
        let words = words_of(&copied.expect("a line is copied"));
        assert!(Cli::try_parse_from(&words).is_ok(), "{words:?}");
        words
    }
}

fn has(words: &[String], option: &str) -> bool {
    words.iter().any(|it| it == option)
}

fn value_of<'a>(words: &'a [String], option: &str) -> Option<&'a str> {
    let at = words.iter().position(|it| it == option)?;
    Some(words[at + 1].as_str())
}

#[gpui_kit::test]
fn a_trial_is_copied_as_trial(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    assert!(!has(&bench.copies_the_command(), "--trial"));
    bench.tries(SEAT, 0.5);
    bench.pass(250);
    let words = bench.copies_the_command();
    assert!(
        has(&words, "--trial") && !has(&words, "--variant"),
        "{words:?}"
    );
    // What the command reads is what is seen.
    assert_eq!(on_disk(&bench.home, &file), bench.tried());
}

#[gpui_kit::test]
fn a_variant_is_copied_by_its_file(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.press("p");
    bench.tries(SEAT, 0.5);
    bench.keeps("part-keep", "Blue seat");
    let kept = the_only(&file);
    assert!(path_of(&file, &kept).is_file());
    let given = format!("{}.toml", kept.file);
    let words = bench.copies_the_command();
    assert_eq!(value_of(&words, "--variant"), Some(given.as_str()));
    assert!(!has(&words, "--trial"), "{words:?}");
    // What is tried on it is its own trial.
    bench.tries(BACK, 0.25);
    let words = bench.copies_the_command();
    assert_eq!(value_of(&words, "--variant"), Some(given.as_str()));
    assert!(has(&words, "--trial"), "{words:?}");
}

#[gpui_kit::test]
fn a_moment_of_a_movement_is_copied(cx: &mut TestAppContext) {
    let (mut bench, _) = door(cx);
    assert!(!has(&bench.copies_the_command(), "--motion"));
    bench.presses("motion-open-line");
    bench.settle();
    bench.slides("motion-open-time", &[0.5, 0.25]);
    let words = bench.copies_the_command();
    assert_eq!(value_of(&words, "--motion"), Some("open"));
    // A quarter of the second that the door takes to open.
    let at: f32 = value_of(&words, "--at").expect("a time").parse().unwrap();
    assert!((at - 0.25).abs() < 0.05, "{at}");
}

#[gpui_kit::test]
fn a_path_is_from_the_opened_folder(cx: &mut TestAppContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("yard");
    let (deep, top) = (
        folder.join("props/the yard's crate.glb"),
        folder.join("lamp.glb"),
    );
    for file in [&deep, &top] {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::copy(demo().join("chair.glb"), file).unwrap();
    }
    let mut bench = Bench::starts(home, &folder, cx);

    // Its textures, its project and its trial are found from the opened folder.
    bench.click_with(&deep, Modifiers::none());
    bench.wait("the crate", |bench| {
        bench.shown().is_some_and(|it| it.contains("crate"))
    });
    bench.settle();
    let words = bench.copies_the_command();
    assert_eq!(
        words[..5],
        [
            "ka",
            "render",
            "props/the yard's crate.glb",
            "--folder",
            "."
        ]
    );
    assert!(folder.join(&words[2]).is_file());

    bench.click_with(&top, Modifiers::none());
    bench.wait("the lamp", |bench| {
        bench.shown().is_some_and(|it| it.contains("lamp"))
    });
    bench.settle();
    let words = bench.copies_the_command();
    assert_eq!(words[..3], ["ka", "render", "lamp.glb"]);
    assert!(!has(&words, "--folder"), "{words:?}");
}
