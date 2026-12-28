//! A setting of a script that is played: from its least to its most and back, looked at and never
//! kept. The time of the window is given by the test; the script is run for real, and only its answer
//! is waited for.

use std::collections::BTreeSet;

use super::kept::files;
use super::settings::{STOOL, stool};
use super::*;

const NO_WIDER: &str = "make = function(s)\nassert(s.width < 2, 'too wide')\n";

impl Bench {
    /// The button on the line of a setting: no time goes by.
    pub(super) fn plays(&mut self, setting: &str) {
        let id = SharedString::from(format!("setting-{setting}-play"));
        self.cx.update(|window, cx| window.click(id, cx));
        self.cx.run_until_parked();
    }

    fn is_played(&mut self, setting: &str) -> bool {
        let id = format!("setting-{setting}-play");
        assert!(self.sees(&id), "no button plays {setting}");
        self.label(&id).starts_with("Stop")
    }

    /// So long goes by, and the model of then is there.
    pub(super) fn plays_on(&mut self, milliseconds: u64) {
        self.pass(milliseconds);
        self.made();
    }

    /// Until the model that was asked for last is there. No time of the window goes by.
    pub(super) fn made(&mut self) {
        self.wait("the model of now", |bench| {
            bench.read(|library| !library.is_awaiting() && !library.loader.is_awaited())
        });
    }
}

fn near(width: f32, of: f32) -> bool {
    (width - of).abs() < 1e-4
}

/// Where it is played to: a tick of the window may come a little before the time that is given,
/// which is little at the ends and more in the middle.
fn played_at(width: f32, of: f32) -> bool {
    let slack = if of == 1.75 { 0.1 } else { 0.01 };
    (width - of).abs() < slack
}

#[gpui_kit::test]
fn a_setting_is_played_from_one_end_to_the_other_and_back(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    let (camera, before) = (bench.looks(), content(&folder));
    assert!(!bench.is_played("width"));
    bench.plays("width");
    assert!(bench.is_played("width"));
    // From its least, slow at the ends and quick in the middle.
    bench.made();
    assert!(near(bench.width(), 0.5), "{}", bench.width());
    bench.plays_on(1000);
    assert!(played_at(bench.width(), 1.75), "{}", bench.width());
    bench.plays_on(1000);
    assert!(played_at(bench.width(), 3.0), "{}", bench.width());
    bench.plays_on(2000);
    assert!(played_at(bench.width(), 0.5), "{}", bench.width());
    // And again.
    bench.plays_on(2000);
    assert!(played_at(bench.width(), 3.0), "{}", bench.width());
    assert!(bench.is_played("width"));
    // Far out of the picture, the eyes stay where they are.
    assert_eq!(bench.looks(), camera);
    assert_eq!(content(&folder), before);
    assert_eq!((bench.told(), bench.wrong()), (None, None));
}

#[gpui_kit::test]
fn what_is_played_is_neither_tried_nor_kept(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    let before = content(&folder);
    bench.plays("width");
    bench.plays_on(2000);
    assert!(played_at(bench.width(), 3.0), "{}", bench.width());
    // No trial: nothing to undo, no dot on the tab, nothing to keep, no arrow to give it back.
    assert!(bench.choices().is_empty());
    assert!(!bench.can_undo());
    assert!(!bench.is_dotted(&folder.join("a.luau")));
    assert!(!bench.sees("part-unkept") && !bench.sees("part-keep"));
    assert!(!bench.sees("setting-width-back"));
    // Nothing of it is written for the next opening, nor in the project.
    bench
        .library
        .update(&mut bench.cx, |library, cx| library.give_trials(cx));
    bench.cx.run_until_parked();
    assert_eq!(files(&bench.home), 0);
    assert_eq!(content(&folder), before);
    assert!(bench.is_played("width"));
}

#[gpui_kit::test]
fn it_goes_back_where_it_was(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    bench.drags("width", &[0.6]);
    let (width, tried, camera) = (bench.width(), bench.choices(), bench.looks());
    bench.plays("width");
    // Far out of the picture.
    bench.plays_on(2000);
    assert!(played_at(bench.width(), 3.0), "{}", bench.width());
    // The same button stops it.
    bench.plays("width");
    assert!(!bench.is_played("width"));
    bench.made();
    assert!(near(bench.width(), width), "{}", bench.width());
    assert_eq!(bench.choices(), tried);
    // The eyes did not step back for a model that was only on its way.
    bench.settle();
    assert_eq!(bench.looks(), camera);
    // It stays there.
    bench.plays_on(1000);
    assert!(near(bench.width(), width), "{}", bench.width());
    assert_eq!(bench.choices(), tried);
}

#[gpui_kit::test]
fn a_hand_on_the_slider_stops_it(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    bench.plays("width");
    bench.plays_on(500);
    bench.takes("width", 0.8);
    assert!(!bench.is_played("width"));
    bench.lets_go("width", 0.8);
    bench.rests();
    // What the hand says is tried, as always.
    let width = bench.number("width");
    assert!(width > 2.0, "{width}");
    assert!(near(bench.width(), width as f32), "{}", bench.width());
    assert!(bench.can_undo());
}

#[gpui_kit::test]
fn a_slow_script_gives_fewer_steps(cx: &mut TestAppContext) {
    let work = "make = function(s)\nlocal sum = 0\nfor i = 1, 20000000 do sum += i end\n";
    let (mut bench, _) = stool(&STOOL.replace("make = function(s)\n", work), cx);
    bench.plays("width");
    // One way, an image at a time: the script runs once at a time, with the value of then.
    let images = 125;
    let mut models = BTreeSet::new();
    for _ in 0..images {
        bench.pass(16);
        bench.library.update(&mut bench.cx, Library::woken);
        bench.cx.run_until_parked();
        models.insert(bench.reading());
    }
    assert!(models.len() < images / 2, "{} models", models.len());
    // The movement is not longer: what comes last is the end of the way.
    bench.made();
    assert!((bench.width() - 3.0).abs() < 0.01, "{}", bench.width());
    assert!(bench.is_played("width"));
}

#[gpui_kit::test]
fn a_value_that_is_refused_stops_it(cx: &mut TestAppContext) {
    let text = STOOL.replace("make = function(s)\n", NO_WIDER);
    let (mut bench, _) = stool(&text, cx);
    bench.plays("width");
    bench.plays_on(2000);
    assert!(!bench.is_played("width"));
    // Where it was, with what is wrong over it, as when a hand goes there.
    assert!(near(bench.width(), 1.0), "{}", bench.width());
    let (_, what) = bench.wrong().expect("an error");
    assert!(what.contains("Too wide"), "{what}");
    assert!(bench.choices().is_empty());
    assert_eq!(bench.told(), None);
    // Nothing plays any more.
    bench.plays_on(1000);
    assert!(near(bench.width(), 1.0), "{}", bench.width());
}
