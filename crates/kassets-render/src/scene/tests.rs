//! On lavapipe: what the shapes of a renderer keep of the card, by the room they are in.

use kassets_core::glam::{Mat4, Vec3};
use kassets_core::model::{Material, Mesh, Part, Surface};
use kassets_core::solids::{Budget, Detail, cuboid};
use kassets_core::{Folder, Limits, Model};

use super::*;
use crate::{COLOR_FORMAT, Driver, Gpu, Prepared, Renderer};

/// A part for each width of a block, each with a mesh of its own.
fn model(widths: &[f64]) -> Model {
    let mut model = Model {
        materials: vec![Material::default()],
        ..Model::default()
    };
    for (index, width) in widths.iter().enumerate() {
        let block = cuboid(
            [*width, 1.0, 1.0],
            0.0,
            Detail::Fine,
            &mut Budget::default(),
        );
        let surface = block.unwrap().surface(None, &mut Budget::default());
        let surface = Surface {
            material: Some(0),
            ..surface.unwrap()
        };
        model.meshes.push(Mesh {
            name: String::new(),
            surfaces: vec![surface],
        });
        let world = Mat4::from_translation(Vec3::X * 2.0 * index as f32);
        model.parts.push(Part {
            name: "thing".to_owned(),
            rank: index + 1,
            parent: None,
            local: world,
            world,
            mesh: Some(index),
            volume: None,
        });
    }
    model
}

fn prepare(model: &Model) -> Prepared {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    Prepared::new(&folder, model, &Limits::default())
}

/// A shape of so many corners, that is a single triangle: its corners are not drawn.
fn shape_of(corners: usize) -> Arc<prepared::Shape> {
    Arc::new(prepared::Shape {
        vertices: vec![[0.0; VERTEX_FLOATS]; corners],
        colours: Vec::new(),
        triangles: vec![[0, 1, 2]],
        around: [Vec3::ZERO; 2],
    })
}

/// When the shapes that fill a room go but one, which is small, the room is not kept for it.
#[test]
fn a_small_shape_does_not_keep_a_large_room() {
    let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
    let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    // 12 MB of corners, 1 MB of them, and a block.
    let mut large = prepare(&model(&[1.0, 2.0, 3.0]));
    assert_eq!(large.shapes.len(), 3);
    let shapes = Arc::make_mut(&mut large.shapes);
    (shapes[0], shapes[1]) = (shape_of(220_000), shape_of(20_000));
    let mut kept = prepare(&model(&[4.0]));
    Arc::make_mut(&mut kept.shapes)[0] = large.shapes[1].clone();
    let large = renderer.upload(&large).unwrap();
    let kept = renderer.upload(&kept).unwrap();
    // What is left of the large model is the small shape, that another model has.
    drop(large);
    let small = renderer.upload(&prepare(&model(&[5.0]))).unwrap();
    let room = &small.shapes[0].as_ref().unwrap().room;
    let beside = &kept.shapes[0].as_ref().unwrap().room;
    assert!(!Arc::ptr_eq(room, beside), "it is in the room of the other");
    assert!(
        room.vertices.size() < 1 << 20,
        "{} bytes",
        room.vertices.size()
    );
}

// Temporary: what rooms cost a picture of parts that are all different.
#[test]
fn measure_parts_that_are_all_different() {
    use crate::{Camera, Request, View};
    let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    let mut said = Vec::new();
    for (count, corners) in [(2000, 0), (2000, 500), (500, 500)] {
        let side = (count as f32).sqrt().ceil() as usize;
        let sizes: Vec<f64> = (0..count).map(|at| 2.0 + at as f64 * 1e-4).collect();
        let mut model = model(&sizes);
        for (at, part) in model.parts.iter_mut().enumerate() {
            let x = (at % side) as f32 * 2.5;
            let z = (at / side) as f32 * 0.5;
            part.world = Mat4::from_translation(Vec3::new(x, 0.75, z));
            part.local = part.world;
        }
        let mut prepared = prepare(&model);
        if corners > 0 {
            for shape in Arc::make_mut(&mut prepared.shapes) {
                Arc::make_mut(shape)
                    .vertices
                    .resize(corners, [0.0; VERTEX_FLOATS]);
            }
        }
        let scene = renderer.upload(&prepared).unwrap();
        let rooms: HashSet<_> = scene
            .shapes
            .iter()
            .flatten()
            .map(|shape| Arc::as_ptr(&shape.room))
            .collect();
        let bounds = prepared.bounds_apart(0.5).unwrap();
        let camera = Camera::named(View::Front, &bounds, 1.25);
        let mut request = Request::new(camera, 320, 240);
        renderer.picture(&scene, &request).unwrap();
        let mut best = (f64::MAX, f64::MAX, 0);
        for _ in 0..4 {
            request.camera.yaw += 1.0;
            renderer.picture(&scene, &request).unwrap();
            let took = renderer.took();
            best.0 = best.0.min(took.commands.as_secs_f64() * 1e3);
            best.1 = best.1.min(took.sent.as_secs_f64() * 1e3);
            best.2 = took.draws;
        }
        said.push(format!(
            "{count} parts, {corners} corners: {} rooms, {} MB, {} draws, commands {:.2} ms, sent {:.2} ms",
            rooms.len(),
            scene.memory >> 20,
            best.2,
            best.0,
            best.1
        ));
        scene.free();
    }
    panic!("MEASURED\n{}", said.join("\n"));
}

/// A card may let a shader read less of a buffer than a room holds: the layers read a room whole, so a room
/// that is past it holds the one shape that it is made for.
#[test]
fn a_shape_goes_in_no_room_past_a_binding() {
    const BINDING: u64 = 1 << 20;
    let gpu = Gpu::with_binding(Driver::Software, BINDING).expect("the tests need lavapipe");
    let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    // Four shapes of 0.4 MB of corners, and one of 1.7 MB.
    let mut prepared = prepare(&model(&[1.0, 2.0, 3.0, 4.0, 5.0]));
    assert_eq!(prepared.shapes.len(), 5);
    let shapes = Arc::make_mut(&mut prepared.shapes);
    for (at, corners) in [7_000, 7_000, 7_000, 7_000, 30_000].into_iter().enumerate() {
        shapes[at] = shape_of(corners);
    }
    let scene = renderer.upload(&prepared).unwrap();
    let mut rooms = HashSet::new();
    for shape in scene.shapes.iter().flatten() {
        let room = &shape.room;
        rooms.insert(Arc::as_ptr(room));
        let own = shape.first_vertex == 0
            && u64::from(shape.vertex_count) * VERTEX_BYTES == room.vertices.size();
        let size = room.vertices.size().max(room.triangles.size());
        assert!(size <= BINDING || own, "{size} bytes, with others");
    }
    // Those that fit do share.
    assert!(rooms.len() < scene.shapes.len(), "{} rooms", rooms.len());
}
