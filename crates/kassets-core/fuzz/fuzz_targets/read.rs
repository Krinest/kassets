//! Reads the bytes as `ka inspect` does, then checks what the window relies on without looking.

use std::fs;
use std::sync::OnceLock;
use std::time::Duration;

use kassets_core::facts::Facts;
use kassets_core::glam::Vec3;
use kassets_core::model::{Model, Surface, Volume};
use kassets_core::{Folder, Limits, read_model};
use tempfile::TempDir;

static FOLDER: OnceLock<(TempDir, Folder)> = OnceLock::new();

pub fn check(name: &str, bytes: &[u8]) {
    let (_, folder) = FOLDER.get_or_init(|| {
        let around = tempfile::tempdir().unwrap();
        fs::write(around.path().join("data.bin"), [0; 4_096]).unwrap();
        let folder = Folder::open(around.path()).unwrap();
        (around, folder)
    });
    let path = folder.root().join(name);
    fs::write(&path, bytes).unwrap();
    // Much less than for a real model: what is not counted shows sooner.
    let limits = Limits {
        memory: 128 << 20,
        triangles: 1_000_000,
        time: Duration::from_secs(10),
        ..Limits::default()
    };
    match read_model(folder, &path, &limits) {
        Ok(reading) => {
            check_model(&reading.model);
            let _ = Facts::of(&path, &reading, folder);
        }
        Err(error) => assert!(!error.what.is_empty() && error.file == path),
    }
}

fn check_model(model: &Model) {
    for (index, part) in model.parts.iter().enumerate() {
        assert!(part.parent.is_none_or(|parent| parent < index));
        assert!(part.mesh.is_none_or(|mesh| mesh < model.meshes.len()));
        assert!(part.world.is_finite());
        // A volume is of a point: a box has a size on each axis, and another shape is a mesh as any.
        let is_box = |size: Vec3| size.is_finite() && size.min_element() > 0.0;
        match &part.volume {
            None => {}
            Some(Volume::Box(size)) => assert!(part.mesh.is_none() && is_box(*size)),
            Some(Volume::Shape(shape)) => {
                assert!(part.mesh.is_none());
                for surface in &shape.mesh.surfaces {
                    assert!(surface.material.is_none() && surface.uv_sets.is_empty());
                    check_surface(model, surface);
                }
                let ends = shape.outline.iter().flatten();
                assert!(ends.copied().all(Vec3::is_finite));
            }
        }
    }
    for surface in model.meshes.iter().flat_map(|mesh| &mesh.surfaces) {
        check_surface(model, surface);
    }
    for material in &model.materials {
        let maps = [
            &material.base_color_map,
            &material.opacity_map,
            &material.metallic_map,
            &material.roughness_map,
            &material.normal_map,
            &material.occlusion_map,
            &material.emissive_map,
        ];
        let used = maps.into_iter().flatten();
        assert!(
            used.into_iter()
                .all(|map| map.texture < model.textures.len())
        );
    }
}

fn check_surface(model: &Model, surface: &Surface) {
    let count = surface.positions.len();
    assert!(!surface.triangles.is_empty());
    assert!(
        surface
            .triangles
            .iter()
            .flatten()
            .all(|&at| (at as usize) < count)
    );
    assert!(
        surface
            .positions
            .iter()
            .all(|position| position.is_finite())
    );
    assert_eq!(surface.normals.len(), count);
    assert!(surface.tangents.is_empty() || surface.tangents.len() == count);
    assert!(surface.uv_sets.iter().all(|set| set.len() == count));
    assert!(surface.colours.is_empty() || surface.colours.len() == count);
    assert!(
        surface
            .colours
            .iter()
            .flat_map(|colour| colour.to_array())
            .all(|value| (0.0..=1.0).contains(&value))
    );
    assert!(
        surface
            .material
            .is_none_or(|material| material < model.materials.len())
    );
}
