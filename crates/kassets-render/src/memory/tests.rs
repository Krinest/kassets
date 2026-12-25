//! What is said without a card is what lavapipe is given.

use std::time::Instant;

use kassets_core::glam::{Affine2, Vec2, Vec3};
use kassets_core::model::{Channel, Map, Material, Mesh, Surface, Texture, Wrap};
use kassets_core::read_model;

use super::*;
use crate::prepared::Prepared;
use crate::{COLOR_FORMAT, Driver, Gpu, Renderer};

/// The pictures that every scene has, first in its list.
const USUAL: usize = 3;

fn held(prepared: &Prepared) -> Memory {
    let pictures = prepared.pictures[USUAL..].iter();
    let levels = pictures.flat_map(|pixels| &pixels.levels);
    Memory {
        shapes: prepared.shapes.iter().map(Shape::bytes).sum(),
        textures: levels.map(|level| level.len() as u64).sum(),
    }
}

#[test]
fn the_memory_of_a_model_is_known_without_a_card() {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo");
    let folder = Folder::open(&demo).unwrap();
    let limits = Limits::default();
    let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
    let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    // With tangents made and pictures inside, with files beside it, and with one picture in two roles.
    for file in [
        "chair.glb",
        "chair.fbx",
        "chair_simple.glb",
        "chair_simple.fbx",
    ] {
        let model = read_model(&folder, &folder.root().join(file), &limits)
            .unwrap()
            .model;
        let said = memory(&folder, &model, &limits);
        println!("{file}: {said:?}");
        assert!(said.shapes > 0 && said.textures > 0);
        let prepared = Prepared::new(&folder, &model, &limits);
        assert_eq!(said, held(&prepared), "{file}");

        let scene = renderer.upload(&prepared).unwrap();
        let shapes = scene.shapes.iter().flatten();
        let shapes = shapes.map(|shape| shape.vertices.size() + shape.triangles.size());
        let pictures = scene.pictures[USUAL..].iter();
        let on_card = Memory {
            shapes: shapes.sum(),
            textures: pictures.map(|picture| picture.memory).sum(),
        };
        assert_eq!(said, on_card, "{file}");
    }
}

#[test]
fn what_is_not_shown_takes_no_memory() {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    std::fs::write(home.path().join("bad.png"), "not a picture").unwrap();
    let sources = [
        TextureSource::Missing("gone.png".to_owned()),
        TextureSource::File(folder.root().join("bad.png")),
        TextureSource::File(folder.root().join("gone.png")),
        TextureSource::Embedded(b"nothing".to_vec()),
    ];
    let model = Model {
        materials: (0..sources.len())
            .map(|texture| Material {
                base_color_map: Some(map(texture)),
                ..Material::default()
            })
            .collect(),
        textures: sources
            .into_iter()
            .map(|source| Texture {
                name: String::new(),
                found: None,
                source,
            })
            .collect(),
        ..Model::default()
    };
    let limits = Limits::default();
    let said = memory(&folder, &model, &limits);
    assert_eq!(said, Memory::default());
    assert_eq!(said, held(&Prepared::new(&folder, &model, &limits)));
}

fn map(texture: usize) -> Map {
    Map {
        texture,
        channel: Channel::Rgb,
        uv_set: 0,
        uv_transform: Affine2::IDENTITY,
        wrap: [Wrap::Repeat; 2],
    }
}

/// The time is written for whoever reads the log.
#[test]
fn the_memory_of_a_million_triangles_is_known_in_one_pass() {
    let side = 1000_u32;
    let across = || (0..=side).flat_map(|y| (0..=side).map(move |x| Vec2::new(x as f32, y as f32)));
    let square = |at: u32| {
        let corner = at / side * (side + 1) + at % side;
        let above = corner + side + 1;
        [[corner, corner + 1, above + 1], [corner, above + 1, above]]
    };
    let count = (side + 1) * (side + 1);
    let surface = Surface {
        material: Some(0),
        positions: across().map(|at| Vec3::new(at.x, at.y, 0.0)).collect(),
        normals: vec![Vec3::Z; count as usize],
        uv_sets: vec![across().map(|at| at / 1000.0).collect()],
        triangles: (0..side * side / 2).flat_map(square).collect(),
        ..Surface::default()
    };
    assert_eq!(surface.triangles.len(), 1_000_000);
    let mut model = Model {
        meshes: vec![Mesh {
            name: String::new(),
            surfaces: vec![surface],
        }],
        materials: vec![Material::default()],
        ..Model::default()
    };
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    for kind in ["without a normal map", "with tangents to make"] {
        let start = Instant::now();
        let said = memory(&folder, &model, &Limits::default());
        println!(
            "a million triangles {kind}: {:?}, {said:?}",
            start.elapsed()
        );
        assert!(said.shapes > 12_000_000);
        assert!(start.elapsed().as_secs() < 20);
        model.materials[0].normal_map = Some(map(0));
        model.textures = vec![Texture {
            name: String::new(),
            found: None,
            source: TextureSource::Missing(String::new()),
        }];
    }
}
