//! Pictures drawn without a window and compared (see docs/image-tests.md).

mod changes;
mod clear;
mod colours;
mod compare;
mod export;
mod glow;
mod layers;
mod model;
mod older;
mod one_picture;
mod parts;
mod scene;
mod scripts;
mod shapes;
mod solids;
mod specks;
mod thumbnail;
mod two;
mod worn;
mod zones;

use std::time::Instant;

use compare::Difference;
use kassets_render::{Driver, Error, Gpu, Offscreen};
use scene::{Defect, Scene};

const SIZE: u32 = 256;

/// Lavapipe unless a card is asked for. A test never passes because there is nothing to draw with.
fn gpu() -> Gpu {
    let driver = match std::env::var("KASSETS_TEST_DRIVER").as_deref() {
        Err(_) | Ok("software") => Driver::Software,
        Ok("card") => Driver::Card,
        Ok(other) => panic!("KASSETS_TEST_DRIVER is software or card, not {other}"),
    };
    Gpu::open(driver).unwrap_or_else(|error| {
        panic!("{error}. The image tests need lavapipe: the package mesa-vulkan-drivers, or vulkan-swrast")
    })
}

#[test]
fn the_same_scene_gives_the_same_picture_ten_times() {
    let mut first = None;
    for _ in 0..2 {
        let start = Instant::now();
        let gpu = gpu();
        let opened = start.elapsed();
        let scene = Scene::new(&gpu, Defect::None);
        println!(
            "{} ({} {}): opened in {opened:?}, scene ready after {:?}",
            gpu.adapter.name,
            gpu.adapter.driver,
            gpu.adapter.driver_info,
            start.elapsed()
        );
        for _ in 0..5 {
            let start = Instant::now();
            let picture = scene.draw(&gpu, SIZE).unwrap();
            println!("a picture in {:?}", start.elapsed());
            let first = first.get_or_insert_with(|| picture.clone());
            let difference = Difference::between(first, &picture).unwrap();
            assert_eq!(difference.largest, 0, "{difference}");
        }
    }
}

#[test]
fn the_scene_looks_like_the_kept_picture() {
    let gpu = gpu();
    let picture = Scene::new(&gpu, Defect::None).draw(&gpu, SIZE).unwrap();
    compare::assert_looks_like_the_kept("scene", &picture);
}

#[test]
fn a_small_true_change_is_refused() {
    let gpu = gpu();
    let kept = compare::kept("scene").unwrap();
    let mut accepted = Vec::new();
    for defect in [
        Defect::LightTurned { degrees: 2.0 },
        Defect::NormalMapInverted,
        Defect::CubeSideMissing,
        Defect::SphereTriangleMissing,
    ] {
        let picture = Scene::new(&gpu, defect).draw(&gpu, SIZE).unwrap();
        let difference = Difference::between(&kept, &picture).unwrap();
        println!("{defect:?}: {difference}");
        if difference.is_tolerated() {
            accepted.push(defect);
        }
    }
    assert!(accepted.is_empty(), "not noticed: {accepted:?}");
}

/// Rows are padded when they are copied: 100 pixels are 400 bytes, copied as 512.
#[test]
fn a_picture_of_any_width_is_read_whole() {
    let gpu = gpu();
    let target = Offscreen::new(&gpu, 100, 30).unwrap();
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    drop(target.pass(&mut encoder, wgpu::Color::RED));
    gpu.queue.submit([encoder.finish()]);
    let picture = target.read(&gpu).unwrap();
    assert_eq!((picture.width, picture.height), (100, 30));
    assert_eq!(picture.rgba, [255, 0, 0, 255].repeat(100 * 30));
}

#[test]
fn a_size_the_device_cannot_draw_is_refused() {
    let gpu = gpu();
    for (width, height) in [(0, 10), (10, 0), (u32::MAX, 10), (10, u32::MAX)] {
        let refused = Offscreen::new(&gpu, width, height);
        assert!(matches!(refused, Err(Error::Size { .. })));
    }
}
