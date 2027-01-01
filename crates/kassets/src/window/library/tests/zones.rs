//! A zone chosen on the picture, on a chair that is one mesh with one material: its seat is a part like the
//! others once it is taken. The model is really read, and the card really draws.

use std::collections::HashSet;

use kassets_core::changes::{Changes, LayerChange, Said, Setting, Settings, Target, Tint};
use kassets_core::read_model;
use kassets_core::variants::Variants;
use kassets_core::zones::{self, Step, Steps, Worked};

use super::kept::dressed;
use super::*;
use crate::window::trials::Change;

const CHAIR: &str = "chair_simple";
/// The row of the only zone: after the whole model, and the material that it is over.
const ZONE: usize = 2;
const GREEN: Tint = Tint([20, 200, 20]);
/// The triangles of the pad of the seat, which the file does not tell from the others.
const PAD: usize = 220;

fn zone(name: &str) -> Target {
    Target::Zone {
        object: CHAIR.to_owned(),
        zone: name.to_owned(),
    }
}

/// A click on the seat, or far from everything, in green.
fn green(at: Vec3) -> Changes {
    let mut changes = Changes::default();
    let steps = Steps::new(vec![Step::Region { at, reach: None }]).unwrap();
    changes.put_zone(zone("Seat"), Some(steps));
    let settings = Settings {
        tint: Some(Said::To(GREEN)),
        ..Settings::default()
    };
    changes.put(zone("Seat"), settings);
    changes
}

const ON_THE_SEAT: Vec3 = Vec3::new(0.0, 0.474, 0.05);

/// The simplified chair of the demo in a tab, seen from above, with these variants.
fn above(variants: &[(&str, &Changes)], cx: &mut TestAppContext) -> (Bench, PathBuf) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("opened/chair.glb");
    let folder = file.parent().unwrap().to_owned();
    fs::create_dir_all(&folder).unwrap();
    fs::copy(demo().join("chair_simple.glb"), &file).unwrap();
    let project = Variants::of(&Folder::open(&folder).unwrap()).unwrap();
    for (name, changes) in variants {
        project.keep(&file, name, changes).unwrap();
    }
    let mut bench = Bench::starts(home, &folder, cx);
    bench.resize(1280.0, 800.0);
    bench.press("enter");
    bench.press("6");
    (bench, file)
}

impl Bench {
    /// Where the camera looks: the seat, from above.
    fn on_the_seat(&self) -> Point<Pixels> {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            let now = cx.background_executor().now();
            let (picture, across) = (view.picture(), view.pose.seen(now).1);
            picture.center() + point(picture.size.height * across, px(0.0))
        })
    }

    fn opens_the_page(&mut self) {
        self.press("z");
        assert!(self.sees("zone-page"), "there is no page to choose a zone");
    }

    fn clicks_the_seat(&mut self) {
        let at = self.on_the_seat();
        self.cx.simulate_click(at, Modifiers::none());
        self.settle();
    }

    /// A stroke of the brush across the seat.
    fn paints(&mut self) {
        let (from, none) = (self.on_the_seat(), Modifiers::none());
        let along = |far: f32| from + point(px(far), px(0.0));
        self.cx.simulate_mouse_move(along(0.0), None, none);
        self.settle();
        let left = MouseButton::Left;
        self.cx.simulate_mouse_down(along(0.0), left, none);
        for far in [8.0, 16.0, 24.0] {
            self.cx.simulate_mouse_move(along(far), left, none);
        }
        self.cx.simulate_mouse_up(along(24.0), left, none);
        self.settle();
    }

    /// The zones that are tried, with what makes them.
    fn zones(&self) -> Vec<(Target, Vec<Step>)> {
        let tried = self.tried();
        let zones = tried.zones();
        zones
            .map(|(zone, steps)| (zone.clone(), steps.list().to_vec()))
            .collect()
    }

    fn in_view<R>(&self, read: impl FnOnce(&ModelView) -> R) -> R {
        let view = |library: &Library, cx: &App| read(library.view.read(cx));
        self.library.read_with(&self.cx, view)
    }

    /// The names of the rows of the list.
    fn listed(&self) -> Vec<String> {
        self.in_view(|view| {
            let rows = view.parts.rows().all.iter();
            rows.filter_map(|row| view.parts.tree().get(row.part))
                .map(|part| part.name.to_string())
                .collect()
        })
    }

    fn targets(&self) -> Vec<Target> {
        self.in_view(|view| view.parts.targets())
    }

    /// A hand is done with the tint of what is chosen.
    fn tints(&mut self) {
        let change = |library: &mut Library, cx: &mut Context<Library>| {
            library.view.update(cx, |view, cx| {
                let targets = view.parts.targets();
                let tint = LayerChange::Setting(Setting::Tint(Said::To(GREEN)));
                view.trials.change(Change::Done(tint), None, || targets);
                cx.notify();
            });
        };
        self.library.update(&mut self.cx, change);
        self.settle();
    }

    /// The pixels of the picture that are green.
    fn greens(&mut self) -> usize {
        self.draw_whole();
        self.settle();
        dressed(self);
        let picture = self.screen.picture();
        let pixels = picture.rgba.as_chunks::<4>().0.iter();
        let is_green =
            |[one, green, other, _]: &&[u8; 4]| u32::from(*green) > u32::from(*one.max(other)) + 40;
        pixels.filter(is_green).count()
    }

    pub(super) fn can_undo(&self) -> bool {
        self.in_view(|view| view.trials.history().can_undo)
    }

    fn chooses_the_zone(&mut self) {
        self.cx
            .update(|window, cx| window.click(("part", ZONE), cx));
        self.settle();
    }
}

#[gpui_kit::test]
fn a_zone_is_chosen_from_the_picture(cx: &mut TestAppContext) {
    let (mut bench, file) = above(&[], cx);
    assert_eq!(bench.listed(), ["chair", CHAIR]);
    bench.opens_the_page();
    bench.clicks_the_seat();
    // Nothing is in the changes until it is taken.
    assert!(bench.tried().is_empty() && !bench.can_undo());
    bench.press("[");
    bench.click("zone-done");
    assert!(!bench.sees("zone-page"));

    let found = bench.zones();
    let [(made, steps)] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!(*made, zone("Zone 1"));
    let [Step::Region { at, reach }] = &steps[..] else {
        panic!("{steps:?}");
    };
    // The pad has no hollow: it was whole, before the key.
    let reach = reach.expect("a key says it");
    assert!((reach - 0.98).abs() < 1e-3, "{reach}");
    assert!(at.x.abs() < 0.02 && (0.44..0.49).contains(&at.y), "{at}");
    let folder = Folder::open(file.parent().unwrap()).unwrap();
    let mut model = read_model(&folder, &file, &Limits::default())
        .unwrap()
        .model;
    zones::put(&mut model, &bench.tried(), &mut Worked::default(), &|| true).unwrap();
    let covers = &model.zones.as_ref().unwrap()[0].covers;
    let taken: HashSet<u32> = covers[0].triangles.iter().copied().collect();
    assert!(
        taken.len() <= PAD && taken.len() > PAD / 2,
        "{}",
        taken.len()
    );

    // A part like the others: under its object, chosen, and it takes a tint.
    assert_eq!(bench.listed(), ["chair", CHAIR, "Zone 1"]);
    assert_eq!(bench.targets(), [zone("Zone 1")]);
    assert_eq!(bench.greens(), 0);
    bench.tints();
    assert_eq!(
        bench.tried().get(&zone("Zone 1")).tint,
        Some(Said::To(GREEN))
    );
    assert!(bench.greens() > 500);
}

#[gpui_kit::test]
fn giving_a_zone_up_leaves_nothing(cx: &mut TestAppContext) {
    let (mut bench, file) = above(&[], cx);
    for away in ["escape", "zone-back", "zone-cancel"] {
        bench.opens_the_page();
        bench.clicks_the_seat();
        match away {
            "escape" => bench.press(away),
            button => bench.click(button),
        }
        assert!(!bench.sees("zone-page"), "{away}");
        assert!(bench.tried().is_empty() && !bench.can_undo(), "{away}");
        assert!(!bench.is_dotted(&file), "{away}");
        assert_eq!(bench.listed(), ["chair", CHAIR], "{away}");
    }
}

#[gpui_kit::test]
fn a_zone_is_undone_in_one_step(cx: &mut TestAppContext) {
    let (mut bench, _) = above(&[], cx);
    bench.opens_the_page();
    bench.clicks_the_seat();
    bench.press("[");
    bench.press("b");
    bench.paints();
    bench.press("-");
    bench.paints();
    // In the page, it goes by strokes and leaves what was done before alone.
    bench.press("ctrl-z");
    assert!(bench.sees("zone-page") && bench.tried().is_empty());
    bench.press("ctrl-shift-z");
    bench.press("enter");
    let made = bench.zones();
    let steps = &made[0].1;
    let kinds = [
        matches!(steps[0], Step::Region { reach: Some(_), .. }),
        matches!(&steps[1], Step::Paint { places, .. } if places.len() > 1),
        matches!(&steps[2], Step::Erase { places, .. } if places.len() > 1),
    ];
    assert_eq!((steps.len(), kinds), (3, [true; 3]), "{steps:?}");

    // Once it is taken, all of it is one step.
    bench.press("ctrl-z");
    assert!(bench.tried().is_empty() && !bench.can_undo());
    assert_eq!(bench.listed(), ["chair", CHAIR]);
    bench.press("ctrl-shift-z");
    assert_eq!(bench.zones(), made);
    assert_eq!(bench.listed(), ["chair", CHAIR, "Zone 1"]);
}

#[gpui_kit::test]
fn a_zone_is_corrected_later(cx: &mut TestAppContext) {
    let (mut bench, _) = above(&[], cx);
    bench.opens_the_page();
    // The keyboard alone does it: the region in the middle, then what is there.
    bench.press("space");
    bench.press("enter");
    bench.tints();
    let first = bench.zones();
    assert_eq!(first[0].1.len(), 1);

    bench.press("escape");
    assert!(bench.targets().is_empty());
    bench.chooses_the_zone();
    bench.opens_the_page();
    for key in ["b", "-", "space", "enter"] {
        bench.press(key);
    }
    let now = bench.zones();
    assert_eq!((now.len(), &now[0].0), (1, &first[0].0));
    assert_eq!(now[0].1[..1], first[0].1[..]);
    assert!(matches!(&now[0].1[1..], [Step::Erase { places, .. }] if places.len() == 1));
    // What was set on it is as it was, and it is one more step.
    let zone = zone("Zone 1");
    assert_eq!(bench.tried().get(&zone).tint, Some(Said::To(GREEN)));
    assert_eq!(bench.targets(), [zone]);
    bench.press("ctrl-z");
    assert_eq!(bench.zones(), first);
}

#[gpui_kit::test]
fn a_zone_is_renamed_and_removed(cx: &mut TestAppContext) {
    let (mut bench, _) = above(&[], cx);
    bench.opens_the_page();
    bench.clicks_the_seat();
    bench.press("enter");
    bench.tints();
    let made = bench.zones();
    bench.chooses_the_zone();
    bench.press("f2");
    bench.write("Seat");
    bench.press("enter");
    let renamed = bench.zones();
    assert_eq!((renamed.len(), &renamed[0].0), (1, &zone("Seat")));
    assert_eq!(renamed[0].1, made[0].1);
    assert_eq!(bench.tried().get(&zone("Seat")).tint, Some(Said::To(GREEN)));
    assert_eq!(bench.listed(), ["chair", CHAIR, "Seat"]);
    assert_eq!(bench.targets(), [zone("Seat")]);

    // It goes with all that was set on it, and comes back with it.
    bench.press("delete");
    assert!(bench.tried().is_empty());
    assert_eq!(bench.listed(), ["chair", CHAIR]);
    bench.press("ctrl-z");
    assert_eq!(bench.zones(), renamed);
    assert_eq!(bench.tried().get(&zone("Seat")).tint, Some(Said::To(GREEN)));
}

#[gpui_kit::test]
fn a_model_comes_with_the_zones_of_what_it_wears(cx: &mut TestAppContext) {
    let kept = green(ON_THE_SEAT);
    let (mut bench, file) = above(&[("Green", &kept)], cx);
    let green = super::keeping::the_only(&file);
    assert_eq!(bench.greens(), 0);
    bench.wears(Some(&green));
    assert!(bench.greens() > 500, "the zone is not drawn");
    assert_eq!(bench.listed(), ["chair", CHAIR, "Seat"]);
    bench.wears(None);
    assert_eq!(bench.greens(), 0);
    assert_eq!(bench.listed(), ["chair", CHAIR]);

    // One that is tried is there from the first picture at the next start.
    bench.opens_the_page();
    bench.clicks_the_seat();
    bench.press("enter");
    bench.tints();
    bench.rest();
    let folder = file.parent().unwrap().to_owned();
    let mut bench = Bench::starts(bench.close(), &folder, cx);
    assert_eq!(bench.listed(), ["chair", CHAIR, "Zone 1"]);
    bench.resize(1280.0, 800.0);
    assert!(
        bench.greens() > 500,
        "the zone is not drawn when the model opens"
    );
}

#[gpui_kit::test]
fn a_zone_that_finds_nothing_is_said(cx: &mut TestAppContext) {
    let far = green(Vec3::new(0.0, 9.0, 0.0));
    let (mut bench, file) = above(&[("Far", &far)], cx);
    assert!(!bench.sees("waits"));
    bench.wears(Some(&super::keeping::the_only(&file)));
    assert!(
        bench.sees("waits"),
        "nothing says that the zone is not there"
    );
    assert_eq!(bench.listed(), ["chair", CHAIR]);
}

#[gpui_kit::test]
fn the_page_of_a_zone_goes_with_its_model(cx: &mut TestAppContext) {
    let (mut bench, file) = above(&[], cx);
    bench.opens_the_page();
    bench.clicks_the_seat();
    // Another tool writes the file: it is another model.
    let before = bench.reading();
    fs::copy(demo().join("chair.glb"), &file).unwrap();
    bench.changed(&super::again::saved(&file));
    bench.wait("the new model", |bench| bench.reading() != before);
    bench.settle();
    assert!(!bench.sees("zone-page"));
    assert!(bench.tried().is_empty() && !bench.can_undo());
}
