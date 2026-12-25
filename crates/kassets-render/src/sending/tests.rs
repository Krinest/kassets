//! On lavapipe, as a card would do it.

use std::cell::Cell;
use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use std::{io, thread};

use kassets_core::{Folder, Limits, Model};

use super::*;
use crate::packed::Packed;
use crate::pixels::{Kind, Pixels};
use crate::{COLOR_FORMAT, Driver, Gpu, Light, Picture, Prepared, Renderer};

fn gpu() -> Gpu {
    Gpu::open(Driver::Software).expect("the tests need lavapipe")
}

/// Bytes that are not the same from a row, or from a step, to the next.
fn noise(length: usize) -> Vec<u8> {
    (0..length)
        .map(|at| (at ^ (at >> 7) ^ (at >> 16)) as u8)
        .collect()
}

fn texture(gpu: &Gpu, width: u32, height: u32) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: extent(width, height),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: COLOR_FORMAT,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

#[test]
fn what_is_sent_in_steps_arrives_whole() {
    let gpu = gpu();
    // Larger than a step, with rows that do not fill theirs, and a small one after it.
    let sizes = [(3001, 1500), (5, 3)];
    let pixels = sizes.map(|(width, height)| noise(width as usize * height as usize * 4));
    let textures = sizes.map(|(width, height)| texture(&gpu, width, height));
    let bytes = noise(2 * STEP + 1236);
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: bytes.len() as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let back = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: bytes.len() as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let asked = Cell::new(0);
    let wanted = || {
        asked.set(asked.get() + 1);
        true
    };
    let mut steps = Steps::new(&gpu.device, &gpu.queue, &wanted).unwrap();
    let mut send = || {
        for ((texture, size), pixels) in textures.iter().zip(sizes).zip(&pixels) {
            steps.level(texture, (0, 0), size, pixels)?;
        }
        steps.buffer(&buffer, &bytes)?;
        steps.go()
    };
    assert!(send().is_ok());
    let all = pixels[0].len() + pixels[1].len() + bytes.len();
    assert!(asked.get() > all / STEP, "{} steps", asked.get());

    for (texture, pixels) in textures.iter().zip(&pixels) {
        let picture = Picture::read(&gpu.device, &gpu.queue, texture).unwrap();
        assert!(picture.rgba == *pixels, "a picture is not the same");
    }
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(&buffer, 0, &back, 0, bytes.len() as u64);
    let step = gpu.queue.submit([encoder.finish()]);
    back.map_async(wgpu::MapMode::Read, .., |mapped| mapped.unwrap());
    wait(&gpu.device, step);
    let there = back.get_mapped_range(..).unwrap();
    assert!(there[..] == bytes[..], "a buffer is not the same");
}

/// A model that shows nothing, with a picture of this side.
fn prepared(side: u32) -> Prepared {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let mut prepared = Prepared::new(&folder, &Model::default(), &Limits::default());
    prepared.pictures.push(Arc::new(Packed::made(Pixels {
        width: side,
        height: side,
        kind: Kind::Color,
        levels: vec![noise(side as usize * side as usize * 4)],
    })));
    prepared
}

#[test]
fn a_model_no_longer_wanted_is_given_up_half_way() {
    let gpu = gpu();
    let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    // Eight steps.
    let prepared = prepared(4096);
    let asked = Cell::new(0);
    let wanted = || {
        asked.set(asked.get() + 1);
        asked.get() < 3
    };
    let sent = renderer.uploader();
    let sent = sent.upload(&prepared, Light::default(), &wanted);
    assert!(sent.is_none());
    assert_eq!(asked.get(), 3);
}

/// The longest time the window stops while `send` runs in another thread. As it does for each image,
/// it gives some work to the card, then takes for itself the lock of all that is on the device.
fn longest_stop(gpu: &Gpu, send: impl FnOnce() + Send) -> Duration {
    let is_over = AtomicBool::new(false);
    thread::scope(|threads| {
        threads.spawn(|| {
            send();
            is_over.store(true, Ordering::Relaxed);
        });
        let mut longest = Duration::ZERO;
        while !is_over.load(Ordering::Relaxed) {
            let shown = texture(gpu, 1, 1);
            let start = Instant::now();
            let encoder = gpu.device.create_command_encoder(&Default::default());
            gpu.queue.submit([encoder.finish()]);
            shown.destroy();
            longest = longest.max(start.elapsed());
            thread::sleep(Duration::from_millis(1));
        }
        longest
    })
}

/// Written in the log and not judged: a machine of the CI has its own stops.
#[test]
fn the_window_does_not_wait_behind_a_large_picture() {
    let gpu = gpu();
    let (side, layout) = (
        4096,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4096 * 4),
            rows_per_image: None,
        },
    );
    let pixels = noise(4096 * 4096 * 4);
    let texture = texture(&gpu, side, side);
    let steps = longest_stop(&gpu, || {
        let mut steps = Steps::new(&gpu.device, &gpu.queue, &|| true).unwrap();
        assert!(steps.level(&texture, (0, 0), (side, side), &pixels).is_ok());
        assert!(steps.go().is_ok());
    });
    let whole = longest_stop(&gpu, || {
        let size = extent(side, side);
        (gpu.queue).write_texture(texture.as_image_copy(), &pixels, layout, size);
        let step = gpu.queue.submit([]);
        let _ = gpu.device.poll(wgpu::PollType::Wait {
            submission_index: step,
            timeout: None,
        });
    });
    // Not `eprintln!`, which a test that passes keeps for itself.
    let _ = writeln!(
        io::stderr(),
        "a picture of 4096 x 4096: the window stops for {steps:.1?} in steps, {whole:.1?} at once"
    );
}
