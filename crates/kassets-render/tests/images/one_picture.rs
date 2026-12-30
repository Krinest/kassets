//! A script in its one picture beside its model of today, each exported to a GLB and read again: see
//! docs/one-picture.md.

use std::path::Path;
use std::time::{Duration, Instant};

use kassets_core::changes::{Changes, Places};
use kassets_core::export::{as_seen, one};
use kassets_core::layout;
use kassets_core::solids::Detail;
use kassets_core::trust::Runnable;
use kassets_core::{Folder, Limits, Model, glb, read_model};
use kassets_render::{Background, Picture};
use kassets_script::{Asked, Files, Shared, Shown, Stop};

use crate::compare::Difference;
use crate::model::{draw, three_quarters};
use crate::shapes::prepare;

const DENSITY: u32 = 512;

/// A file written and read again: the model it holds, and its size.
fn again(model: &Model) -> (Model, usize) {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let path = folder.root().join("again.glb");
    glb::write(model, &path, &glb::Options::default()).unwrap();
    let size = std::fs::metadata(&path).unwrap().len() as usize;
    let reading = read_model(&folder, &path, &Limits::default()).unwrap();
    assert_eq!(reading.findings, []);
    (reading.model, size)
}

fn points(model: &Model) -> usize {
    let surfaces = model.meshes.iter().flat_map(|mesh| &mesh.surfaces);
    surfaces.map(|surface| surface.positions.len()).sum()
}

/// The model of a script of the demo as it is exported today, then in one picture.
fn today_and_in_one_picture(script: &str) -> [Model; 2] {
    let demo = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/demo");
    let folder = Folder::open(&demo).unwrap();
    let runnable = Runnable::named(&folder, &folder.root().join(script)).unwrap();
    // The corner takes some seconds without optimisation.
    let limits = kassets_script::Limits {
        time: Duration::from_secs(60),
        ..kassets_script::Limits::default()
    };
    let run = |asked: &Asked| {
        let mut files = Files::default();
        kassets_script::model(&runnable, asked, &limits, &Stop::default(), &mut files)
    };
    let made = run(&Asked::default()).unwrap_or_else(|error| panic!("{error}"));
    let model = &made.reading.model;
    let nothing = Changes::default();

    let start = Instant::now();
    let looks = Places::of(model).looks(&nothing);
    let today = as_seen(model, &looks, &folder, &Limits::default()).unwrap();
    let (today, today_size) = again(&today.model);
    let today_took = start.elapsed();

    let start = Instant::now();
    let asked = layout::Asked {
        density: DENSITY,
        distances: None,
    };
    let mut shared = Shared::with_models(asked, &[], Detail::Fine, run);
    let shown = Shown::from(&made);
    let laid = shared.in_picture(shown, "demo", &Limits::default(), &|| true);
    let laid = laid.unwrap_or_else(|why| panic!("{why}"));
    let looks = Places::of(&laid.model).looks(&nothing);
    let mut seen = as_seen(&laid.model, &looks, &folder, &Limits::default()).unwrap();
    let mut pictures = laid.pictures;
    let distances = std::mem::take(&mut pictures.distances);
    one::dress(&mut seen, "demo", pictures);
    let (one, one_size) = again(&seen.model);
    let one_took = start.elapsed();
    println!(
        "{script}: today {} points, {today_size} bytes, in {today_took:?}; in one picture {} points, \
         {one_size} bytes, in {one_took:?}, with {} bytes of distances beside. Said: {:?}",
        points(&today),
        points(&one),
        distances.len(),
        laid.said,
    );
    [today, one]
}

/// The first on the left, the others after it.
fn row(pictures: &[&Picture]) -> Picture {
    let long = |picture: &Picture| picture.width as usize * 4;
    let mut rgba = Vec::new();
    for y in 0..pictures[0].height as usize {
        for picture in pictures {
            rgba.extend_from_slice(&picture.rgba[y * long(picture)..(y + 1) * long(picture)]);
        }
    }
    Picture {
        width: pictures.iter().map(|it| it.width).sum(),
        height: pictures[0].height,
        rgba,
    }
}

/// Black where nothing moved, four times what moved.
fn moved(a: &Picture, b: &Picture) -> Picture {
    let pixels = a.rgba.chunks(4).zip(b.rgba.chunks(4));
    let grey = pixels.flat_map(|(a, b)| {
        let moved = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        let grey = moved.saturating_mul(4);
        [grey, grey, grey, 255]
    });
    Picture {
        rgba: grey.collect(),
        ..*a
    }
}

/// For whoever looks at it: a PNG, in base64, between two lines that say what it is.
fn say(name: &str, picture: &Picture) {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, picture.width, picture.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&picture.rgba).unwrap();
    writer.finish().unwrap();
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for three in png.chunks(3) {
        let bits = three
            .iter()
            .enumerate()
            .map(|(at, byte)| u32::from(*byte) << (16 - 8 * at));
        let bits: u32 = bits.sum();
        for at in 0..4 {
            text.push(match at <= three.len() {
                true => char::from(LETTERS[((bits >> (18 - 6 * at)) & 63) as usize]),
                false => '=',
            });
        }
    }
    println!("picture {name} begins\n{text}\npicture {name} ends");
}

/// Near, and from afar where a card reads the smaller levels of the pictures: today on the left, in
/// one picture in the middle, what moved on the right.
#[test]
fn an_exported_model_looks_like_the_model_of_today() {
    for (name, script) in [
        ("chair", "chair.kasset"),
        ("corner", "corner/corner.kasset"),
    ] {
        let [today, one] = today_and_in_one_picture(script);
        let (today, one) = (prepare(&today), prepare(&one));
        let near = three_quarters(today.bounds, 256, 256);
        let mut afar = near;
        afar.camera.distance *= 6.0;
        let mut rows = Vec::new();
        for (how, request) in [("near", near), ("afar", afar)] {
            let (wanted, found) = (draw(&today, &request), draw(&one, &request));
            let difference = Difference::between(&wanted, &found).unwrap();
            // The pixels of the model alone: from afar, it is a few of the picture.
            let mut alone = request;
            alone.background = Background::Transparent;
            alone.shadow = false;
            let alone = draw(&today, &alone);
            let pixels = alone.rgba.chunks(4).filter(|pixel| pixel[3] > 0).count();
            println!("{name}, {how}: {difference}, of {pixels} pixels of the model");
            rows.push(row(&[&wanted, &found, &moved(&wanted, &found)]));
            // Most of the model is the same: what moves is where a texel is wider than a pixel.
            assert!(pixels > 0, "{name}, {how}: the model is not seen");
            assert!(
                difference.above[3] * 10 <= pixels,
                "{name}, {how}: {difference}, of {pixels} pixels of the model"
            );
        }
        let both = Picture {
            width: rows[0].width,
            height: rows[0].height * 2,
            rgba: [rows[0].rgba.clone(), rows[1].rgba.clone()].concat(),
        };
        say(name, &both);
    }
}
