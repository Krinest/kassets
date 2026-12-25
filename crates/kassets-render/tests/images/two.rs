//! Two models in one picture, one on each side of a line.

use std::sync::PoisonError;

use glam::Vec3;
use kassets_render::{Background, Guest, Picture, Prepared, Request};

use crate::compare::Difference;
use crate::model::{SHARED, chair, grey, in_front, pixel, three_quarters};
use crate::shapes::{block, model, prepare};

const WIDTH: u32 = 400;
const HEIGHT: u32 = 300;

/// A block as high as that, away from where the models usually are.
fn standing(height: f32, at: Vec3) -> Prepared {
    let half = Vec3::new(0.15, 0.0, 0.1);
    let block = block(at - half, at + half + Vec3::Y * height);
    prepare(&model([(block, grey(0.5))]))
}

/// The picture of both, then the one of each alone, seen as it is on its side.
fn drawn(
    first: &Prepared,
    guest: &Prepared,
    request: &Request,
    from: f32,
    aside: f32,
) -> [Picture; 3] {
    let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    let (scene, other) = (shared.upload(first).unwrap(), shared.upload(guest).unwrap());
    let there = Guest {
        scene: &other,
        from,
        aside,
    };
    let both = shared.picture_with(&scene, request, &there).unwrap();
    let mut theirs = *request;
    theirs.aside = aside;
    // The middle of one, on the ground, is where the one of the other is.
    let on_ground = |prepared: &Prepared| {
        let bounds = prepared.bounds.unwrap();
        ((bounds.min + bounds.max) / 2.0).with_y(bounds.min.y)
    };
    theirs.camera.target += on_ground(guest) - on_ground(first);
    [
        both,
        shared.picture(&scene, request).unwrap(),
        shared.picture(&other, &theirs).unwrap(),
    ]
}

/// The largest difference of a channel in those columns, and how many pixels have one.
fn apart(a: &Picture, b: &Picture, columns: std::ops::Range<u32>) -> (u8, usize) {
    let mut largest = 0;
    let mut count = 0;
    for (x, y) in columns.flat_map(|x| (0..a.height).map(move |y| (x, y))) {
        let (a, b) = (pixel(a, x, y), pixel(b, x, y));
        let moved = (0..4).map(|at| a[at].abs_diff(b[at])).max().unwrap();
        largest = largest.max(moved);
        count += usize::from(moved > 0);
    }
    (largest, count)
}

/// How many pixels of a column are of a model, and the lowest of them.
fn seen(picture: &Picture, x: u32) -> (u32, u32) {
    let there = (0..picture.height).filter(|y| pixel(picture, x, *y)[3] > 127);
    let there: Vec<u32> = there.collect();
    (
        there.len() as u32,
        there.last().copied().unwrap_or_default(),
    )
}

#[test]
fn two_models_are_seen_at_the_same_scale() {
    let small = standing(0.4, Vec3::new(3.0, 1.0, -2.0));
    let large = standing(0.8, Vec3::new(-1.0, -5.0, 0.5));
    let camera = in_front(Vec3::new(3.0, 1.4, -2.0), 4.0);
    let mut request = Request::new(camera, WIDTH, HEIGHT);
    request.background = Background::Transparent;
    request.shadow = false;
    let quarter = request.width as f32 / request.height as f32 / 4.0;
    request.aside = -quarter;
    let [both, ..] = drawn(&small, &large, &request, 0.5, quarter);
    let ((low, foot), (high, other_foot)) = (seen(&both, WIDTH / 4), seen(&both, WIDTH * 3 / 4));
    // The front is 10 cm nearer than the middle, where the camera looks.
    let metre = HEIGHT as f32 / (2.0 * 3.9 * 15_f32.to_radians().tan());
    assert!(
        (low as f32 - 0.4 * metre).abs() < 1.5,
        "{low} for 40 cm of {metre}"
    );
    assert!(
        (high as f32 - 0.8 * metre).abs() < 1.5,
        "{high} for 80 cm of {metre}"
    );
    assert_eq!(foot, other_foot, "both stand on one ground");
}

#[test]
fn the_cameras_move_together() {
    let (chair, block) = (chair(), standing(0.7, Vec3::new(2.0, 0.3, 1.0)));
    let mut request = three_quarters(chair.bounds, WIDTH, HEIGHT);
    let mut before = None;
    for turned in [0.0, 70.0] {
        request.camera.yaw += turned;
        request.camera.distance *= 1.1;
        let [both, own, theirs] = drawn(&chair, &block, &request, 0.5, 0.2);
        assert_eq!(apart(&both, &own, 0..WIDTH / 2).0, 0);
        assert_eq!(apart(&both, &theirs, WIDTH / 2..WIDTH).0, 0);
        if let Some(before) = before.replace(both.clone()) {
            for side in [0..WIDTH / 2, WIDTH / 2..WIDTH] {
                assert!(
                    apart(&before, &both, side.clone()).1 > 1000,
                    "{side:?} did not move"
                );
            }
        }
    }
}

#[test]
fn the_curtain_cuts_the_picture_without_moving_it() {
    let (chair, block) = (chair(), standing(0.7, Vec3::new(2.0, 0.3, 1.0)));
    let request = three_quarters(chair.bounds, WIDTH, HEIGHT);
    for from in [0.0, 0.3, 0.71, 1.0] {
        let [both, own, theirs] = drawn(&chair, &block, &request, from, 0.0);
        let line = (from * WIDTH as f32).round() as u32;
        assert_eq!(apart(&both, &own, 0..line).0, 0, "the first one, at {from}");
        assert_eq!(
            apart(&both, &theirs, line..WIDTH).0,
            0,
            "the guest, at {from}"
        );
    }
}

/// Two looks of one model are two scenes of it.
#[test]
fn a_model_beside_itself_is_the_same_twice() {
    let chair = chair();
    let mut request = three_quarters(chair.bounds, WIDTH, HEIGHT);
    let [both, own, _] = drawn(&chair, &chair, &request, 0.4, 0.0);
    assert!(Difference::between(&own, &both).unwrap().is_tolerated());
    // On a ground of its own, nothing of the shadow of the other is cut.
    request.background = Background::Transparent;
    let [both, own, _] = drawn(&chair, &chair, &request, 0.4, 0.0);
    assert!(Difference::between(&own, &both).unwrap().is_tolerated());
}
