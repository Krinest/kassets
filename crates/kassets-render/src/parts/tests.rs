//! On lavapipe. What a question asks of the card is counted, never timed.

use kassets_core::glam::Vec2;
use kassets_core::model::{Mesh, Part, Surface};
use kassets_core::{Folder, Limits, Model};

use super::*;
use crate::{COLOR_FORMAT, Camera, Driver, Gpu, Prepared, View};

/// The parts along a side of the wall, and the squares along a side of each.
const PARTS: usize = 32;
const SQUARES: u32 = 64;

/// A wall of more than eight million triangles, whose parts share one mesh and do not touch.
fn wall() -> Model {
    let mut tile = Surface::default();
    let line = 0..=SQUARES;
    for (x, y) in line.clone().flat_map(|y| line.clone().map(move |x| (x, y))) {
        let at = Vec2::new(x as f32, y as f32) / SQUARES as f32 - 0.5;
        tile.positions.push((at * 0.8).extend(0.0));
        tile.normals.push(Vec3::Z);
        if x < SQUARES && y < SQUARES {
            let low = y * (SQUARES + 1) + x;
            let high = low + SQUARES + 1;
            tile.triangles.push([low, low + 1, high + 1]);
            tile.triangles.push([low, high + 1, high]);
        }
    }
    let part = |index: usize| {
        let place = Vec3::new((index % PARTS) as f32, (index / PARTS) as f32, 0.0);
        let world = Mat4::from_translation(place);
        Part {
            name: "tile".to_owned(),
            rank: index + 1,
            parent: None,
            local: world,
            world,
            mesh: Some(0),
            volume: None,
        }
    };
    Model {
        parts: (0..PARTS * PARTS).map(part).collect(),
        meshes: vec![Mesh {
            name: String::new(),
            surfaces: vec![tile],
        }],
        ..Model::default()
    }
}

#[test]
fn a_point_of_a_very_large_model_is_answered_without_waiting() {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let prepared = Prepared::new(&folder, &wall(), &Limits::default());
    let all = prepared.triangles_drawn();
    assert!(all > 8_000_000, "{all}");
    let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
    let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    // Not lit: a question needs no light.
    let scene = renderer.upload(&prepared).unwrap();
    let camera = Camera::named(View::Front, &prepared.bounds.unwrap(), 1.0);
    let request = Request::new(camera, 1000, 1000);
    let view = view_projection(&request, &scene, None);
    // From the middle of a part, by a share of what is between two of them.
    let at = |part: usize, aside: f32| {
        let center = scene.pieces[part].center + Vec3::X * aside;
        let seen = view.project_point3(center);
        [(seen.x + 1.0) * 500.0, (1.0 - seen.y) * 500.0]
    };
    for part in [0, 17, PARTS * 15 + 20, PARTS * PARTS - 1] {
        let at = at(part, 0.0);
        let question = renderer.ask(&scene, &request, at).unwrap();
        // It came back before anything was read, and only the part that is there was drawn.
        let reading = question.reading.as_ref().unwrap();
        assert!(matches!(reading.told.try_recv(), Err(TryRecvError::Empty)));
        assert_eq!(question.triangles, all / (PARTS * PARTS));
        let answer = loop {
            match question.answer() {
                Some(answer) => break answer.unwrap(),
                None => std::thread::yield_now(),
            }
        };
        let piece = Some(PieceKey {
            part,
            material: None,
        });
        let expected = Answer {
            model: prepared.id,
            request,
            at,
            piece,
            broken: None,
        };
        assert_eq!(answer, expected);
    }
    // Between two of them the card is not even asked.
    let nothing = renderer.ask(&scene, &request, at(5, 0.5)).unwrap();
    assert!(nothing.reading.is_none());
    assert_eq!(nothing.answer().unwrap().unwrap().piece, None);
}

#[test]
fn a_pixel_is_its_middle_then_what_takes_the_most_of_it() {
    let mut pixel = [0; FINER * FINER];
    assert_eq!(seen(&pixel), None);
    pixel[3] = 7;
    pixel[4] = 2;
    pixel[9] = 2;
    assert_eq!(seen(&pixel), Some(2));
    pixel[FINER * FINER / 2] = 7;
    assert_eq!(seen(&pixel), Some(7));
}

#[test]
fn a_box_around_the_eye_is_never_left_out() {
    let camera = Camera {
        target: Vec3::ZERO,
        yaw: 0.0,
        pitch: 0.0,
        distance: 5.0,
        field_of_view: 30.0,
    };
    let view = around_pixel([50.0, 50.0], [101.0, 101.0]) * camera.view_projection(1.0, 0.01);
    let away = |center: Vec3, half: Vec3| {
        let side = |index: usize, axis: usize| if index >> axis & 1 == 0 { -1.0 } else { 1.0 };
        let corner = |index| Vec3::new(side(index, 0), side(index, 1), side(index, 2));
        is_away(
            &std::array::from_fn(|index| center + corner(index) * half),
            &view,
            WIDER,
        )
    };
    assert!(!away(Vec3::ZERO, Vec3::splat(0.1)));
    assert!(away(Vec3::X, Vec3::splat(0.1)));
    assert!(away(Vec3::Y, Vec3::splat(0.1)));
    // Behind the eye, around it, and a box that has no thickness.
    assert!(away(Vec3::Z * 9.0, Vec3::splat(0.1)));
    assert!(!away(Vec3::Z * 5.0, Vec3::splat(3.0)));
    assert!(!away(Vec3::ZERO, Vec3::new(2.0, 2.0, 0.0)));
}
