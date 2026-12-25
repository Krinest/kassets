//! The zones of a part, drawn over it with their soft edge.

use std::sync::PoisonError;

use glam::{Mat4, Vec3};
use kassets_core::Model;
use kassets_core::changes::{
    Changes, Layer, LayerId, Layers, Mask, Said, Settings, Share, Target, Tint,
};
use kassets_core::model::{Material, Surface, Transparency};
use kassets_core::zones::{self, Step, Steps, Worked};
use kassets_render::{Picture, Request};

use crate::model::{SHARED, draw, grey, in_front, largest_difference, pixel};
use crate::shapes::{block, model, prepare};
use crate::worn::{Closet, Pixel};

/// A sheet of two metres that faces the camera, in small squares.
fn sheet() -> Surface {
    const COUNT: u32 = 40;
    let mut sheet = Surface::default();
    for (y, x) in (0..=COUNT).flat_map(|y| (0..=COUNT).map(move |x| (y, x))) {
        let [x, y] = [x, y].map(|at| at as f32 / COUNT as f32 * 2.0 - 1.0);
        sheet.positions.push(Vec3::new(x, y, 0.0));
        sheet.normals.push(Vec3::Z);
    }
    for (y, x) in (0..COUNT).flat_map(|y| (0..COUNT).map(move |x| (y, x))) {
        let at = y * (COUNT + 1) + x;
        let above = at + COUNT + 1;
        sheet
            .triangles
            .extend([[at, at + 1, above + 1], [at, above + 1, above]]);
    }
    sheet
}

fn target(zone: &str) -> Target {
    Target::Zone {
        object: "thing".to_owned(),
        zone: zone.to_owned(),
    }
}

/// A ball of the brush in the middle, soft from a quarter of a metre to a half.
fn middle() -> Steps {
    let places = vec![Vec3::ZERO];
    let radius = 0.5;
    Steps::new(vec![Step::Paint { places, radius }]).unwrap()
}

fn tint(color: [u8; 3]) -> Settings {
    Settings {
        tint: Some(Said::To(Tint(color))),
        ..Settings::default()
    }
}

fn zone(name: &str, steps: Steps, settings: Settings) -> Changes {
    let mut changes = Changes::default();
    changes.put_zone(target(name), Some(steps));
    changes.put(target(name), settings);
    changes
}

/// The picture of a model with its changes and its zones, all of which have to be there.
fn drawn(made: &Model, changes: &Changes, request: &Request) -> Picture {
    let mut made = made.clone();
    let unfound = zones::put(&mut made, changes, &mut Worked::default(), &|| true);
    assert_eq!(unfound, Some(Vec::new()));
    let none: [(&str, Pixel); 0] = [];
    let prepared = prepare(&made);
    let (picture, dressed) = Closet::new(none).draw((&made, &prepared), changes, request);
    assert_eq!((dressed.wrong.len(), dressed.missing.len()), (0, 0));
    picture
}

fn request() -> Request {
    Request::new(in_front(Vec3::ZERO, 4.0), 128, 128)
}

/// From the middle of the picture to its right.
fn blue_to_the_right(picture: &Picture) -> Vec<i32> {
    let blue = |x: u32| {
        let [red, _, blue, _] = pixel(picture, x, 64);
        i32::from(blue) - i32::from(red)
    };
    (64..120).map(blue).collect()
}

#[test]
fn a_zone_has_a_soft_edge() {
    let made = model([(sheet(), grey(0.5))]);
    let changes = zone("Middle", middle(), tint([0, 0, 220]));
    let blues = blue_to_the_right(&drawn(&made, &changes, &request()));
    println!("{blues:?}");
    assert!(blues[0] > 100 && *blues.last().unwrap() < 10);
    // It goes down from one to the other, and never by a step.
    let mut steps = blues.windows(2).map(|two| two[0] - two[1]);
    assert!(steps.all(|step| (-3..60).contains(&step)));
}

#[test]
fn a_zone_that_says_nothing_changes_no_pixel() {
    let made = model([(sheet(), grey(0.5))]);
    let plain = draw(&prepare(&made), &request());
    let changes = zone("Middle", middle(), Settings::default());
    let picture = drawn(&made, &changes, &request());
    assert!(largest_difference(&plain, &picture) <= 1);
    // Nor does one that is hidden, whatever it says.
    let settings = Settings {
        hidden: true,
        ..tint([0, 0, 220])
    };
    let picture = drawn(&made, &zone("Middle", middle(), settings), &request());
    assert_eq!(largest_difference(&plain, &picture), 0);
}

#[test]
fn the_layers_of_a_zone_go_by_the_edges_of_its_object() {
    let made = model([(
        block(Vec3::new(-0.6, -0.6, -0.6), Vec3::splat(0.6)),
        grey(0.5),
    )]);
    let layers = Layers {
        list: vec![Layer {
            id: LayerId::new(1).unwrap(),
            name: "Wear".into(),
            strength: Share::new(1.0).unwrap(),
            mask: Mask::Edges,
            settings: tint([0, 0, 220]),
        }],
        ..Layers::default()
    };
    let all = Step::Region {
        at: Vec3::new(0.1, 0.2, 0.6),
        reach: Some(1.0),
    };
    let steps = Steps::new(vec![all]).unwrap();
    let mut on_zone = zone("All", steps, Settings::default());
    on_zone.put_layers(target("All"), layers.clone());
    let mut on_part = Changes::default();
    on_part.put_layers(Target::Object("thing".to_owned()), layers);
    let mut request = request();
    request.camera.yaw = 30.0;
    request.camera.pitch = 20.0;
    let [zone, part] = [&on_zone, &on_part].map(|it| drawn(&made, it, &request));
    let plain = draw(&prepare(&made), &request);
    assert!(largest_difference(&part, &plain) > 60);
    assert!(largest_difference(&zone, &part) <= 1);
}

/// There is nothing to put it over: each triangle is of the zone or of the object, and none of both.
#[test]
fn a_zone_on_what_is_seen_through_is_drawn_once() {
    let clear = Material {
        transparency: Transparency::Blend,
        opacity: 0.5,
        ..grey(0.5)
    };
    let mut made = model([(sheet(), clear)]);
    // In a part that is turned: the places are those of the part.
    made.parts[0].world = Mat4::from_rotation_z(0.7);
    made.parts[0].local = made.parts[0].world;
    let plain = draw(&prepare(&made), &request());
    let same = zone("Middle", middle(), Settings::default());
    assert!(largest_difference(&plain, &drawn(&made, &same, &request())) <= 1);
    let blue = zone("Middle", middle(), tint([0, 0, 220]));
    let picture = drawn(&made, &blue, &request());
    let blues = blue_to_the_right(&picture);
    assert!(blues[0] > 40 && *blues.last().unwrap() < 10, "{blues:?}");
    let beside = [&picture, &plain].map(|picture| pixel(picture, 120, 64));
    assert!((0..4).all(|at| beside[0][at].abs_diff(beside[1][at]) <= 1));
}

/// The zones of a model come without laying it out again: over it, and where something is seen through.
#[test]
fn a_model_takes_its_zones_as_if_it_had_them() {
    let clear = Material {
        transparency: Transparency::Blend,
        opacity: 0.5,
        ..grey(0.5)
    };
    for material in [grey(0.5), clear] {
        let made = model([(sheet(), material)]);
        let changes = zone("Middle", middle(), tint([0, 0, 220]));
        let mut zoned = made.clone();
        zones::put(&mut zoned, &changes, &mut Worked::default(), &|| true).unwrap();
        let plain = prepare(&made);
        let picture = |changes: &Changes| {
            let none: [(&str, Pixel); 0] = [];
            let prepared = plain.with_zones(&zoned);
            Closet::new(none)
                .draw((&zoned, &prepared), changes, &request())
                .0
        };
        let drawn = drawn(&made, &changes, &request());
        assert_eq!(largest_difference(&drawn, &picture(&changes)), 0);

        // Hidden once it is there: what is under it is seen, without a hole.
        let mut hidden = changes.clone();
        let settings = Settings {
            hidden: true,
            ..tint([0, 0, 220])
        };
        hidden.put(target("Middle"), settings);
        let under = draw(&plain, &request());
        assert!(largest_difference(&under, &picture(&hidden)) <= 1);
    }
}

#[test]
fn a_draft_is_over_what_is_taken_and_nowhere_else() {
    let made = model([(sheet(), grey(0.5))]);
    let steps = middle();
    let covers = Worked::default().draft(&made, 0, steps.list(), &|| true);
    let covers = covers.unwrap().unwrap();
    let mut renderer = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    let mut scene = renderer.upload(&prepare(&made)).unwrap();
    let plain = renderer.picture(&scene, &request()).unwrap();
    let draft = renderer.uploader().draft(&made, 0, &covers).unwrap();
    scene.put_draft(Some(draft));
    let marked = renderer.picture(&scene, &request()).unwrap();
    let moved = |x: u32| {
        let [before, now] = [&plain, &marked].map(|picture| pixel(picture, x, 64)[0]);
        before.abs_diff(now)
    };
    assert!(
        (60..68).any(|x| moved(x) > 30),
        "nothing says what is taken"
    );
    assert!((110..128).all(|x| moved(x) == 0));
    let none = renderer.uploader().draft(&made, 0, &[]).unwrap();
    scene.put_draft(Some(none));
    assert!(scene.has_draft());
    let again = renderer.picture(&scene, &request()).unwrap();
    assert_eq!(largest_difference(&plain, &again), 0);
}
