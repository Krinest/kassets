use std::sync::Arc;

use kassets_core::read_model;

use super::*;
use crate::{Driver, Gpu};

/// What the renderer that is kept was made with, and its device.
fn kept(renderer: &Mutex<Option<Renderer>>) -> (*const crate::renderer::Common, wgpu::Device) {
    let kept = renderer.lock().unwrap();
    let common = &kept.as_ref().expect("it is kept").common;
    (Arc::as_ptr(common), common.device.clone())
}

#[test]
fn the_portraits_of_one_artist_are_drawn_by_one_renderer() {
    let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo");
    let folder = Folder::open(&demo).unwrap();
    let limits = Limits::default();
    let reading = read_model(&folder, &demo.join("chair_simple.glb"), &limits).unwrap();
    let prepared = Prepared::new(&folder, &reading.model, &limits);
    let looks = Places::of(&reading.model).looks(&Changes::default());
    let renderer = Mutex::new(None);
    let portrait = Portrait {
        device: &gpu.device,
        queue: &gpu.queue,
        folder: &folder,
        limits,
        filter: Filter::default(),
        shadows: Shadows::COARSE,
        renderer: &renderer,
    };
    let first = portrait.draw(&prepared, &looks).unwrap();
    let made = kept(&renderer);
    let second = portrait.draw(&prepared, &looks).unwrap();
    assert_eq!(kept(&renderer).0, made.0);
    assert_eq!(first, second);

    // Another device has its own.
    let other = Gpu::open(Driver::Software).unwrap();
    let portrait = Portrait {
        device: &other.device,
        queue: &other.queue,
        ..portrait
    };
    portrait.draw(&prepared, &looks).unwrap();
    assert!(kept(&renderer).1 == other.device);
}
