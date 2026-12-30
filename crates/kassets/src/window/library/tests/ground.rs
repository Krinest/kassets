//! The ground of a model that is looked at: at the lowest point it had since it was opened, so that a
//! part that goes up does not take the ground with it.

use kassets_render::Picture;

use super::keeping::{the_only, variants};
use super::scripts::trusted;
use super::*;
use crate::window::tests::difference;

/// A bar, and an arm that hangs from its middle down to -1 and goes up under it as it is raised: the
/// whole lamp stays in a picture that frames the first one. The arm is beside its joint, on the side
/// that goes up: no corner of it goes under -1 on the way.
const LAMP: &str = "return ka.model({ version = 1,\n\
    settings = { ka.angle('raise', 0, { min = 0, max = 80 }) },\n\
    make = function(s)\n\
    local arm = ka.part('arm', { ka.box(0.1, 1, 0.1):move(0.05, -0.5, 0) })\n\
    return ka.part('lamp', { ka.part('bar', { ka.box(2, 0.3, 0.3) }), arm:turn('z', s.raise) })\n\
    end })";

/// The arm of `a.kasset` is down, the one of `b.kasset` is up.
fn lamps(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let up = LAMP.replace("'raise', 0,", "'raise', 80,");
    let (mut bench, folder) = trusted(&[("a.kasset", LAMP), ("b.kasset", up.as_str())], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("p");
    bench.draw_whole();
    (bench, folder)
}

impl Bench {
    /// The ground of the picture, and the lowest point of the model in it.
    fn grounds(&self) -> (f32, f32) {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            let model = view.shown().expect("a model");
            let lowest = (*model.ready).as_ref().bounds.unwrap().min.y;
            (view.pose.ground(), lowest)
        })
    }
}

/// The upper corners of a picture, where the ground is far from the model.
fn far(picture: &Picture) -> Picture {
    let (wide, high) = (picture.width / 8, picture.height / 16);
    let row = |y: u32| {
        let at = |x: u32| ((y * picture.width + x) * 4) as usize;
        let left = &picture.rgba[at(0)..at(wide)];
        let right = &picture.rgba[at(picture.width - wide)..at(picture.width)];
        left.iter().chain(right).copied().collect::<Vec<u8>>()
    };
    Picture {
        width: wide * 2,
        height: high,
        rgba: (0..high).flat_map(row).collect(),
    }
}

#[gpui_kit::test]
fn the_ground_stays_while_a_part_goes_up(cx: &mut TestAppContext) {
    let (mut bench, _) = lamps(cx);
    let (ground, lowest) = bench.grounds();
    assert_eq!(ground, lowest);
    let (camera, before) = (bench.looks(), bench.screen.picture());
    bench.drags("raise", &[0.5, 0.98]);
    let (after, lowest) = bench.grounds();
    assert!(lowest > ground + 0.5, "{lowest}");
    assert_eq!(after, ground);
    assert_eq!(bench.looks(), camera);
    // The shadow goes with the arm, and the ground stays where it is.
    let picture = bench.screen.picture();
    assert!(difference(&before, &picture) > 0.0);
    assert_eq!(difference(&far(&before), &far(&picture)), 0.0);
}

#[gpui_kit::test]
fn the_ground_goes_down_once_for_a_lower_pose(cx: &mut TestAppContext) {
    let (mut bench, folder) = lamps(cx);
    // Opened up: the arm does not go through the ground.
    bench.goes_to(&folder, "b.kasset");
    let (ground, high) = bench.grounds();
    assert_eq!(ground, high);
    bench.drags("raise", &[0.5, 0.02]);
    let (lower, lowest) = bench.grounds();
    assert!(lowest < high - 0.5, "{lowest}");
    assert_eq!(lower, lowest);
    // Up again, it stays down.
    bench.drags("raise", &[0.5, 0.98]);
    let (ground, lowest) = bench.grounds();
    assert!(lowest > lower + 0.5, "{lowest}");
    assert_eq!(ground, lower);
}

#[gpui_kit::test]
fn a_played_setting_moves_the_model_and_not_its_ground(cx: &mut TestAppContext) {
    let (mut bench, _) = lamps(cx);
    let (ground, _) = bench.grounds();
    bench.plays("raise");
    bench.made();
    let mut pictures = Vec::new();
    // Up, down, then up again: a way and a half.
    for _ in 0..3 {
        bench.plays_on(2000);
        assert_eq!(bench.grounds().0, ground);
        pictures.push(bench.screen.picture());
    }
    assert!(bench.grounds().1 > ground + 0.5);
    let [up, down, again] = &pictures[..] else {
        unreachable!()
    };
    assert!(difference(up, down) > 0.0);
    for picture in [down, again] {
        assert_eq!(difference(&far(up), &far(picture)), 0.0);
    }
}

#[gpui_kit::test]
fn another_model_has_a_ground_of_its_own(cx: &mut TestAppContext) {
    let (mut bench, folder) = lamps(cx);
    let file = folder.join("a.kasset");
    let (down, _) = bench.grounds();
    bench.drags("raise", &[0.5, 0.98]);
    let (held, up) = bench.grounds();
    assert_eq!(held, down);
    let (camera, before) = (bench.looks(), bench.screen.picture());

    // The script is saved: its shadow comes up to the arm, and the camera stays.
    let first = bench.reading();
    bench.save(
        &file,
        &LAMP.replace("make = function(s)\n", "make = function(s)\n-- saved\n"),
    );
    bench.wait_for_another(first);
    assert_eq!(bench.grounds(), (up, up));
    assert_eq!(bench.looks(), camera);
    let after = bench.screen.picture();
    assert!(difference(&before, &after) > 0.0);
    assert_eq!(difference(&far(&before), &far(&after)), 0.0);

    // Another variant.
    bench.keeps("part-keep", "Up");
    let kept = the_only(&file);
    bench.wears(None);
    bench.rests();
    assert_eq!(bench.grounds(), (down, down));
    bench.wears(Some(&kept));
    bench.rests();
    assert_eq!(bench.grounds(), (up, up));
    assert_eq!(variants(&file).len(), 1);

    // Another model, whose arm is up.
    bench.wears(None);
    bench.rests();
    assert_eq!(bench.grounds(), (down, down));
    bench.goes_to(&folder, "b.kasset");
    let (ground, lowest) = bench.grounds();
    assert!(lowest > down + 0.5, "{lowest}");
    assert_eq!(ground, lowest);
}
