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
