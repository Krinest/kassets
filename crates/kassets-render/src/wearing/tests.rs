//! On lavapipe. What a change sends to the card is counted, never timed.

use kassets_core::changes::{Changes, Places, Said, Settings, Share, Target, Tint};
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::model::{Mesh, Part, Surface};
use kassets_core::{Folder, Limits, Model};

use super::*;
use crate::{COLOR_FORMAT, Camera, Driver, Gpu, Prepared, Renderer, Request, View};

/// A wall of squares that do not touch, so many along a side, all with one mesh.
fn wall(parts: usize) -> Model {
    let square = Surface {
        positions: [(-0.4, -0.4), (0.4, -0.4), (0.4, 0.4), (-0.4, 0.4)]
            .map(|(x, y)| Vec3::new(x, y, 0.0))
            .to_vec(),
        normals: vec![Vec3::Z; 4],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        ..Surface::default()
    };
    let part = |index: usize| {
        let place = Vec3::new((index % parts) as f32, (index / parts) as f32, 0.0);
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
        parts: (0..parts * parts).map(part).collect(),
        meshes: vec![Mesh {
            name: String::new(),
            surfaces: vec![square],
        }],
        ..Model::default()
    }
}

fn tinted(tint: [u8; 3]) -> Settings {
    Settings {
        tint: Some(Said::To(Tint(tint))),
        ..Settings::default()
    }
}

#[test]
fn a_change_is_seen_at_the_next_image() {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let model = wall(10);
    let prepared = Prepared::new(&folder, &model, &Limits::default());
    let places = Places::of(&model);
    let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    let mut scene = renderer.upload(&prepared).unwrap();
    let camera = Camera::named(View::Front, &prepared.bounds.unwrap(), 1.0);
    let request = Request::new(camera, 140, 140);
    let opened = renderer.picture(&scene, &request).unwrap();

    let one = size_of::<Change>();
    assert_eq!(one, 32);
    let mut changes = Changes::default();
    // What a change sends, and the picture that comes next.
    let mut after = |changes: &Changes| {
        scene.changed.sent = 0;
        scene.lighting.forget_asked();
        let is_changed = scene.wear(&places.looks(changes));
        let picture = renderer.picture(&scene, &request).unwrap();
        // The light did not have to be looked for again.
        assert_eq!(scene.lighting.forget_asked(), 0);
        (is_changed, scene.changed.sent, picture)
    };
    let part = |index| Target::Object(model.part_path(index));

    changes.put(part(34), tinted([200, 30, 30]));
    let (is_changed, sent, red) = after(&changes);
    assert!(is_changed && red != opened);
    assert_eq!(sent, one);
    // The same again sends nothing.
    assert_eq!(after(&changes), (false, 0, red.clone()));

    changes.put(Target::Model, tinted([30, 30, 200]));
    let (is_changed, sent, last) = after(&changes);
    assert!(is_changed && last != red);
    assert_eq!(sent, one * 100);
    // It is the picture of the same changes on a model that was just sent.
    let mut other = renderer.upload(&prepared).unwrap();
    other.wear(&places.looks(&changes));
    assert!(renderer.picture(&other, &request).unwrap() == last);
    assert!(other.wear(&places.looks(&Changes::default())));
    assert!(renderer.picture(&other, &request).unwrap() == opened);

    // A drag on a model of thousands of pieces: on one of them, then on all.
    let model = wall(70);
    let places = Places::of(&model);
    let prepared = Prepared::new(&folder, &model, &Limits::default());
    let mut scene = renderer.upload(&prepared).unwrap();
    for (target, count) in [
        (Target::Object(model.part_path(1234)), 1),
        (Target::Model, 4900),
    ] {
        for step in 1..=5 {
            let share = Share::new(step as f32 / 10.0).unwrap();
            let settings = Settings {
                roughness: Some(Said::To(share)),
                ..Settings::default()
            };
            let mut changes = Changes::default();
            changes.put(target.clone(), settings);
            scene.changed.sent = 0;
            assert!(scene.wear(&places.looks(&changes)));
            assert_eq!(scene.changed.sent, one * count);
        }
    }
}
