//! Another model beside the one that is worked on. Both are read for real, and the pictures are
//! those of the window.

use gpui_design_system::seen::seen;
use gpui_kit::{Modifiers, MouseButton};
use kassets_core::changes::Changes;

use super::again::{paint, saved};
use super::keeping::variants;
use super::kept::SEAT;
use super::scripts::{ENDLESS, a_box, trusted};
use super::settings::{STOOL, stool};
use super::variants::{seats, those_of, tile};
use super::*;
use crate::window::tests::difference;

impl Bench {
    /// The width of the guest that is in the picture.
    pub(super) fn guest_width(&self) -> Option<f32> {
        self.library.read_with(&self.cx, |library, cx| {
            let model = library.view.read(cx).guesting.guest()?.model()?;
            Some((*model.ready).as_ref().bounds.unwrap().size().x)
        })
    }

    fn guest_changes(&self) -> Changes {
        self.library.read_with(&self.cx, |library, cx| {
            let guest = library.view.read(cx).guesting.guest();
            Changes::clone(&guest.expect("a guest").changes)
        })
    }

    fn wait_for_guest(&mut self, width: f32) {
        let start = Instant::now();
        self.wait("the guest", |bench| {
            let guest = bench.guest_width();
            let is_late = start.elapsed() > Duration::from_secs(50);
            assert!(!is_late, "{guest:?} and not {width}: {:?}", bench.toasts());
            guest.is_some_and(|guest| (guest - width).abs() < 1e-4)
        });
        self.settle();
    }

    /// Opens the list by the key, and chooses in it. Of a model, `variant` is empty.
    pub(super) fn compares(&mut self, file: &str, variant: &str) {
        self.press("x");
        self.click(&format!("compare-with-{file}#{variant}#"));
    }

    /// Opens the list by the key, and chooses the model as it is now.
    fn freezes(&mut self, file: &str) {
        self.press("x");
        self.click(&format!("compare-with-{file}##now"));
    }

    /// The number of the reading of the guest that is in the picture.
    fn guest_reading(&self) -> Option<u64> {
        self.library.read_with(&self.cx, |library, cx| {
            let model = library.view.read(cx).guesting.guest()?.model()?;
            Some(model.id())
        })
    }

    /// Where the middle of the model is in the window, or that of the guest.
    fn middle_of(&self, is_guest: bool) -> Point<Pixels> {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            let (picture, cut) = (view.picture(), view.cut().expect("two models"));
            let across = view.pose.across(cx.background_executor().now());
            let aside = across + if is_guest { cut.guest } else { cut.host };
            picture.center() + point(picture.size.height * aside, px(0.0))
        })
    }

    /// Clicks around the middle of one of the two, until another part is chosen.
    fn clicks_on(&mut self, is_guest: bool) {
        let before = self.chosen_pieces();
        for down in [0.0, 20.0, -20.0, 40.0, -40.0, 80.0] {
            let at = self.middle_of(is_guest) + point(px(0.0), px(down));
            self.cx.simulate_click(at, Modifiers::none());
            self.settle();
            if self.chosen_pieces() != before {
                return;
            }
        }
    }

    /// Where the line is, as a share of the width of the picture.
    fn line_at(&self) -> f32 {
        let cut = |library: &Library, cx: &App| library.view.read(cx).cut();
        self.library
            .read_with(&self.cx, cut)
            .expect("two models")
            .line
    }

    /// What is on the left of the line, and on its right.
    fn halves(&self) -> [kassets_render::Picture; 2] {
        let (picture, line) = (self.screen.picture(), self.line_at());
        let line = (picture.width as f32 * line).round() as u32;
        // The line itself is of none.
        [(0, line - 2), (line + 2, picture.width)].map(|(from, to)| {
            let rows = picture.rgba.chunks_exact(4 * picture.width as usize);
            let part = rows.flat_map(|row| &row[4 * from as usize..4 * to as usize]);
            kassets_render::Picture {
                width: to - from,
                height: picture.height,
                rgba: part.copied().collect(),
            }
        })
    }
}

/// Three scripts, of three widths. The first one is in the picture.
fn three(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let texts = ["1", "2", "3"].map(a_box);
    let names = ["a.kasset", "b.kasset", "c.kasset"];
    let files: Vec<_> = names
        .into_iter()
        .zip(texts.iter().map(String::as_str))
        .collect();
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    assert_eq!(bench.width(), 1.0);
    (bench, folder)
}

#[gpui_kit::test]
fn the_guest_stays_while_the_list_is_walked(cx: &mut TestAppContext) {
    let (mut bench, folder) = three(cx);
    bench.compares("b.kasset", "");
    bench.wait_for_guest(2.0);
    assert_eq!(bench.width(), 1.0);
    assert_eq!(bench.label("guest-pill"), "Compared with b");
    for (file, width) in [("c.kasset", 3.0), ("b.kasset", 2.0), ("a.kasset", 1.0)] {
        bench.click_with(&folder.join(file), Modifiers::none());
        bench.wait_for_width(width);
        assert_eq!(bench.guest_width(), Some(2.0), "beside {file}");
        assert!(bench.sees("guest-line") && bench.sees("guest-name"));
    }
    // Another guest takes its place, which is never empty meanwhile.
    bench.click("guest-pill");
    bench.click("guest-list-c.kasset##");
    bench.wait("the other guest", |bench| {
        let guest = bench.guest_width();
        assert!(guest.is_some());
        guest == Some(3.0)
    });
    // It is of no use for another folder.
    let other = bench.folder("other", &[]);
    bench.open(&other);
    assert_eq!(bench.guest_width(), None);
}

#[gpui_kit::test]
fn a_guest_that_is_awaited_is_said(cx: &mut TestAppContext) {
    let texts = ["1", "2"].map(a_box);
    let files = [
        ("a.kasset", &*texts[0]),
        ("b.kasset", &*texts[1]),
        ("c.kasset", ENDLESS),
    ];
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.compares("b.kasset", "");
    assert!(bench.sees("guest-ring"));
    bench.wait_for_guest(2.0);
    assert!(!bench.sees("guest-ring"));

    // Saved again, it is read again in silence.
    bench.save(&folder.join("b.kasset"), &a_box("3"));
    bench.settle();
    assert!(!bench.sees("guest-ring"));
    bench.wait_for_guest(3.0);

    // One that gives nothing: why is said, and nothing is on its way any more.
    bench.click("guest-pill");
    bench.click("guest-list-c.kasset##");
    assert!(bench.sees("guest-ring"));
    bench.wait("the end", |bench| !bench.toasts().is_empty());
    bench.settle();
    assert!(!bench.sees("guest-ring"));
}

#[gpui_kit::test]
fn the_guest_is_never_changed(cx: &mut TestAppContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("opened");
    fs::create_dir_all(&folder).unwrap();
    for name in ["chair.glb", "other.glb"] {
        fs::copy(demo().join("chair.glb"), folder.join(name)).unwrap();
    }
    let mut bench = Bench::starts(home, &folder, cx);
    let before = content(&folder);
    bench.draw_whole();
    bench.compares("other.glb", "");
    bench.wait("the guest", |bench| bench.guest_width().is_some());
    bench.settle();

    // What is tried is on one of them only.
    let [host, guest] = bench.halves();
    bench.tries(SEAT, 0.5);
    bench.settle();
    let [tried, after] = bench.halves();
    assert!(difference(&host, &tried) > 0.0);
    assert_eq!(difference(&guest, &after), 0.0);
    assert_eq!(bench.guest_changes(), Changes::default());

    // A click takes the parts of one of them only.
    bench.clicks_on(true);
    assert!(bench.chosen_pieces().is_empty());
    bench.clicks_on(false);
    let chosen = bench.chosen_pieces();
    assert!(!chosen.is_empty());
    bench.clicks_on(true);
    assert_eq!(bench.chosen_pieces(), chosen);
    // So do the keys of a part.
    bench.press("h");
    assert_eq!(bench.guest_changes(), Changes::default());
    assert_eq!(content(&folder), before);
}

#[gpui_kit::test]
fn two_variants_of_two_shapes_are_compared(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    let file = folder.join("a.kasset");
    bench.drags("width", &[0.4]);
    let wide = bench.width();
    bench.keeps("part-keep", "Wide");
    bench.drags("width", &[0.8]);
    let widest = bench.width();
    bench.keeps("part-as-new", "Widest");
    assert!(1.0 < wide && wide < widest);
    let kept = variants(&file);
    let of_wide = kept.iter().find(|variant| variant.name == "Wide").unwrap();

    // What was kept is said over the end of the bar, for a while.
    bench.pass(5_000);
    bench.settle();
    // Each one is made with its own settings.
    bench.compares("a.kasset", &of_wide.file);
    bench.wait_for_guest(wide);
    assert_eq!(bench.width(), widest);
    assert_eq!(bench.label("guest-pill"), "Compared with Wide");
    // The one that is worked on goes on changing under the hand.
    bench.drags("width", &[0.2]);
    assert!(bench.width() < widest);
    assert_eq!(bench.guest_width(), Some(wide));

    // A variant and its model.
    bench.click("guest-pill");
    bench.click("guest-list-a.kasset##");
    bench.wait_for_guest(1.0);
    assert_eq!(bench.label("guest-pill"), "Compared with As written");
}

#[gpui_kit::test]
fn two_models_that_are_chosen_are_compared_by_the_key(cx: &mut TestAppContext) {
    let (mut bench, folder) = three(cx);
    bench.click_with(&folder.join("c.kasset"), Modifiers::none());
    bench.click_with(&folder.join("b.kasset"), Modifiers::control());
    bench.press("x");
    // As they are in the list, whichever was chosen first.
    bench.wait_for_guest(3.0);
    bench.wait_for_width(2.0);
}

#[gpui_kit::test]
fn two_chosen_models_are_compared_from_their_menu(cx: &mut TestAppContext) {
    let (mut bench, folder) = three(cx);
    bench.click_with(&folder.join("c.kasset"), Modifiers::none());
    bench.click_with(&folder.join("b.kasset"), Modifiers::control());
    // The right button on one of them keeps both.
    bench.right_click(&format!("model-{}", folder.join("b.kasset").display()));
    bench.click("model-compare");
    bench.wait_for_guest(3.0);
    bench.wait_for_width(2.0);
}

#[gpui_kit::test]
fn two_variants_of_the_library_are_compared(cx: &mut TestAppContext) {
    let (mut bench, files) = seats(cx);
    let mut reds = those_of(&files[0]).into_iter();
    let red = reds.find(|it| it.name == "Red").unwrap();
    let blue = those_of(&files[1]).remove(0);
    bench.click("column-variants");
    // The model of the second one was never looked at: its variant is read for it.
    bench.click(&tile(&files[0], &red));
    let second = SharedString::from(tile(&files[1], &blue));
    let held = Modifiers::control();
    let click = |window: &mut Window, cx: &mut App| window.click_with_modifiers(second, held, cx);
    bench.cx.update(click);
    bench.settle();
    bench.press("x");
    bench.wait("the guest", |bench| bench.guest_width().is_some());
    bench.settle();
    assert_eq!(bench.guest_changes(), blue.changes);
    assert_eq!(bench.label("guest-pill"), "Compared with bench · Blue");
    bench.wait("the first one", |bench| {
        bench.shown().as_deref() == Some("armchair")
    });
    bench.settle();
    assert_eq!(bench.tried(), red.changes);
}

#[gpui_kit::test]
fn the_comparison_ends_by_the_keys_and_by_the_cross(cx: &mut TestAppContext) {
    let (mut bench, _) = three(cx);
    let alone = bench.looks();
    for end in ["x", "escape", "compare-end", "compare"] {
        bench.compares("c.kasset", "");
        bench.wait_for_guest(3.0);
        assert!(bench.sees("compare-way"));
        assert_ne!(bench.looks(), alone);
        match end {
            "x" | "escape" => bench.press(end),
            _ => bench.click(end),
        }
        assert_eq!(bench.guest_width(), None, "{end}");
        assert!(!bench.sees("guest-line"));
        assert_eq!(bench.looks(), alone);
        assert_eq!(bench.width(), 1.0);
    }
}

#[gpui_kit::test]
fn the_curtain_is_dragged_and_moved_by_the_keys(cx: &mut TestAppContext) {
    let (mut bench, _) = three(cx);
    bench.compares("b.kasset", "");
    bench.wait_for_guest(2.0);
    assert!(!bench.sees("curtain-handle"));
    bench.click("compare-way-curtain");
    let (first, looks) = (bench.line_at(), bench.looks());
    let handle = SharedString::from("curtain-handle");
    let bounds = |window: &mut Window, _: &mut App| window.find(handle).bounds();
    let from = bench.cx.update(bounds).center();
    let to = from - point(px(60.0), px(0.0));
    let (button, none) = (MouseButton::Left, Modifiers::none());
    bench.cx.simulate_mouse_move(from, None, none);
    bench.cx.simulate_mouse_down(from, button, none);
    bench.cx.simulate_mouse_move(to, button, none);
    bench.cx.simulate_mouse_up(to, button, none);
    bench.settle();
    let dragged = bench.line_at();
    assert!(dragged < first - 0.02, "{dragged} after {first}");
    // By the keys, once Tab is on it.
    let is_on_line = (0..60).any(|_| {
        bench.press("tab");
        seen("curtain-focus-ring") == Some(1.0)
    });
    assert!(is_on_line, "Tab never goes to the line");
    bench.press("right");
    let pushed = bench.line_at();
    assert!(dragged < pushed && pushed < first, "{pushed}");
    // The camera is where it was: only the line moved.
    assert_eq!(bench.looks(), looks);
}

#[gpui_kit::test]
fn a_guest_that_is_saved_again_is_seen_again(cx: &mut TestAppContext) {
    let (mut bench, folder) = three(cx);
    let file = folder.join("b.kasset");
    bench.compares("b.kasset", "");
    bench.wait_for_guest(2.0);
    bench.save(&file, &a_box("2.5"));
    bench.wait_for_guest(2.5);
    assert_eq!(bench.width(), 1.0);

    // Saved wrong, it is still seen as it was, and it is said.
    fs::write(&file, "return {").unwrap();
    thread::sleep(Duration::from_millis(50));
    bench.changed(&saved(&file));
    bench.wait("the trouble", |bench| {
        bench.library.read_with(&bench.cx, |library, cx| {
            library.view.read(cx).guesting.trouble().is_some()
        })
    });
    bench.settle();
    assert_eq!(bench.guest_width(), Some(2.5));
    assert!(bench.sees("guest-trouble"));
}

#[gpui_kit::test]
fn a_model_is_compared_with_what_it_was(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    bench.drags("width", &[0.4]);
    let (wide, tried) = (bench.width(), bench.tried());
    let before = content(&folder);
    bench.press("x");
    let first = bench.library.read_with(&bench.cx, |library, cx| {
        let offers = &library.view.read(cx).guesting.offers;
        offers.first().map(|offer| offer.name.to_string())
    });
    assert_eq!(first.as_deref(), Some("As it is now"));
    bench.click("compare-with-a.kasset##now");
    bench.wait_for_guest(wide);
    assert_eq!(
        bench.label("guest-pill"),
        "Compared with As it was just now"
    );
    assert_eq!(bench.guest_changes(), tried);
    assert_eq!((bench.width(), bench.tried()), (wide, tried));

    // It goes with the comparison, and nothing of it was written.
    bench.press("x");
    assert_eq!(bench.guest_width(), None);
    assert_eq!(content(&folder), before);
}

#[gpui_kit::test]
fn what_is_frozen_does_not_follow_its_script(cx: &mut TestAppContext) {
    let (mut bench, folder) = three(cx);
    bench.freezes("a.kasset");
    bench.wait_for_guest(1.0);
    let frozen = bench.guest_reading();
    bench.save(&folder.join("a.kasset"), &a_box("2"));
    bench.wait_for_width(2.0);
    bench.pass(1_000);
    bench.settle();
    assert_eq!(bench.guest_width(), Some(1.0));
    assert_eq!(bench.guest_reading(), frozen);
    assert!(!bench.sees("guest-ring") && !bench.sees("guest-trouble"));
}

#[gpui_kit::test]
fn what_is_frozen_does_not_follow_its_textures(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.draw_whole();
    bench.calm(true);
    let folder = plate(&bench);
    let texture = folder.join("maps/paint.png");
    paint(&texture, [250, 20, 20]);
    bench.open(&folder);
    bench.wait("the picture", |bench| bench.draws() > 0);
    bench.settle();
    bench.freezes("plate.gltf");
    bench.wait("the guest", |bench| bench.guest_width().is_some());
    bench.settle();
    let (frozen, reading) = (bench.guest_reading(), bench.reading());
    let [host, guest] = bench.halves();

    paint(&texture, [20, 20, 250]);
    bench.changed(&saved(&texture));
    bench.wait_for_another(reading);
    let [painted, after] = bench.halves();
    assert!(difference(&host, &painted) > 0.0);
    assert_eq!(difference(&guest, &after), 0.0);
    assert_eq!(bench.guest_reading(), frozen);
}

#[gpui_kit::test]
fn the_camera_and_the_trial_stay(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    bench.drags("width", &[0.4]);
    let (wide, tried) = (bench.width(), bench.tried());
    bench.freezes("a.kasset");
    bench.wait_for_guest(wide);
    let (looks, reading) = (bench.looks(), bench.reading());

    // Written again by another tool, the model follows it with its camera and what is tried on it.
    let other = STOOL.replace("ka.box(0.1, s.foot_height", "ka.box(0.2, s.foot_height");
    bench.save(&folder.join("a.kasset"), &other);
    bench.wait_for_another(reading);
    assert_eq!(bench.looks(), looks);
    assert_eq!((bench.width(), bench.tried()), (wide, tried.clone()));
    assert_eq!(bench.guest_width(), Some(wide));

    // What is tried since is on the first one only.
    bench.drags("width", &[0.8]);
    assert!(bench.width() > wide);
    assert_eq!(bench.guest_width(), Some(wide));
    assert_eq!(bench.guest_changes(), tried);
}
