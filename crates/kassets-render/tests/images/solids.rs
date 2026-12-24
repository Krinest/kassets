//! The shapes of a script, looked at: one of each, then the seat and the star of the demo chair with
//! the numbers of `docs/scripts/chair.luau`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use glam::{Affine2, Vec2, Vec3};
use kassets_core::model::{Bounds, Channel, Map, Material, Surface, Texture, TextureSource};
use kassets_core::solids::{
    Axis, Bar, Budget, Detail, Open, Outline, Refusal, Solid, cuboid, extruded, ring, skin, swept,
    turned,
};
use kassets_core::{Folder, Limits, Model};
use kassets_render::{Camera, Prepared, Request};

use crate::compare;
use crate::model::{draw, grey};
use crate::shapes::{map, model, prepare, texture};

const FINE: Detail = Detail::Fine;

fn laid(solid: &Solid, pattern: f64) -> Surface {
    solid
        .surface(Some(pattern), &mut Budget::default())
        .unwrap()
}

/// What a material asks for, from a picture in metres.
fn repeated(texture: usize, channel: Channel, pattern: f64) -> Map {
    Map {
        uv_transform: Affine2::from_scale(Vec2::splat(1.0 / pattern as f32)),
        ..map(texture, channel)
    }
}

/// One of each, on the ground in two rows.
fn six(detail: Detail) -> Vec<Solid> {
    let budget = &mut Budget::default();
    let vase = [
        [0.0, 0.0, 0.0],
        [0.06, 0.0, 0.01],
        [0.10, 0.10, 0.06],
        [0.035, 0.20, 0.03],
        [0.055, 0.25, 0.0],
        [0.047, 0.25, 0.0],
        [0.03, 0.20, 0.03],
        [0.0, 0.16, 0.0],
    ];
    let pipe = Bar {
        line: &[
            [-0.10, 0.012, 0.0, 0.0],
            [0.08, 0.012, 0.0, 0.05],
            [0.08, 0.20, 0.0, 0.04],
            [-0.04, 0.20, 0.0, 0.0],
        ],
        side: [0.0, 0.0, 1.0],
        widths: &[0.08, 0.05, 0.03],
        heights: &[0.024],
        round: 0.008,
        ends: 0.008,
    };
    // An angle, with one of its sides cut round.
    let mut angle = vec![[-0.10, 0.0, -0.10], [0.10, 0.0, -0.10], [0.10, 0.0, -0.03]];
    angle.extend((0..=12).map(|step| {
        let (s, c) = (f64::from(step) * 7.5).to_radians().sin_cos();
        [0.10 - 0.13 * s, 0.0, 0.10 - 0.13 * c]
    }));
    angle.push([-0.10, 0.0, 0.10]);
    let soft = Outline {
        soft: 4.0,
        ..Outline::default()
    };
    let pad = [
        (0.03, 0.0),
        (0.0, 0.02),
        (0.0, 0.05),
        (0.008, 0.066),
        (0.03, 0.076),
        (0.06, 0.08),
    ]
    .map(|(inset, y)| ring(0.22 - 2.0 * inset, 0.18 - 2.0 * inset, y, soft, detail).unwrap());
    let nut = [
        [0.05, 0.0, 0.0],
        [0.10, 0.0, 0.006],
        [0.10, 0.07, 0.006],
        [0.05, 0.07, 0.0],
        [0.05, 0.0, 0.0],
    ];
    let shapes = [
        cuboid([0.18, 0.14, 0.14], 0.015, detail, budget).and_then(|s| s.moved([0.0, 0.07, 0.0])),
        turned(&vase, None, detail, budget),
        swept(&pipe, detail, budget),
        extruded(&angle, 0.08, 0.008, detail, budget),
        skin(&pad, Open::None, budget),
        turned(&nut, Some(6.0), detail, budget),
    ];
    let placed = shapes.into_iter().enumerate().map(|(index, solid)| {
        let (column, row) = ((index % 3) as f64, (index / 3) as f64);
        let at = [0.27 * (column - 1.0), 0.0, 0.30 * row];
        solid.unwrap().moved(at).unwrap()
    });
    placed.collect()
}

/// As near as they can be seen whole.
fn near(bounds: Option<Bounds>, yaw: f32, pitch: f32, nearer: f32, side: u32) -> Request {
    let mut camera = Camera::framing(&bounds.unwrap(), yaw, pitch, 1.0);
    camera.distance *= nearer;
    Request::new(camera, side, side)
}

#[test]
fn the_shapes_of_a_script_look_like_the_kept_picture() {
    const PATTERN: f64 = 0.05;
    let things = six(FINE).into_iter().map(|solid| {
        let material = Material {
            base_color: Vec3::ONE,
            base_color_map: Some(repeated(0, Channel::Rgb, PATTERN)),
            roughness: 0.35,
            ..Material::default()
        };
        (laid(&solid, PATTERN), material)
    });
    let mut made = model(things);
    // Four squares, and a mark that says where the right and the top of the picture are.
    made.textures = vec![texture(64, |x, y| {
        let is_mark = (36..60).contains(&x) && (4..10).contains(&y)
            || (54..60).contains(&x) && (4..22).contains(&y);
        match (is_mark, (x / 32 + y / 32) % 2) {
            (true, _) => [190, 70, 40, 255],
            (_, 0) => [150, 158, 166, 255],
            _ => [196, 202, 208, 255],
        }
    })];
    let prepared = prepare(&made);
    look("solids", &prepared, 25.0, 32.0, 0.55);
    for (name, detail) in [("fine", FINE), ("light", Detail::Light)] {
        let shiny = Material {
            roughness: 0.2,
            metallic: 0.6,
            ..grey(0.5)
        };
        let things = six(detail)
            .into_iter()
            .map(|solid| (laid(&solid, 1.0), shiny.clone()));
        let prepared = prepare(&model(things));
        look(&format!("grey-{name}"), &prepared, 25.0, 32.0, 0.55);
        look(&format!("grey-{name}-low"), &prepared, -140.0, -25.0, 0.55);
    }
    let picture = draw(&prepared, &near(prepared.bounds, 25.0, 32.0, 0.66, 384));
    compare::assert_looks_like_the_kept("solids", &picture);
}

/// A model of the demo folder, whose materials are named after its pictures.
fn dressed(things: Vec<(Solid, &str, f64)>) -> Prepared {
    let root = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/demo");
    let folder = Folder::open(&root).unwrap();
    let file = |name: &str, role: &str| -> PathBuf {
        let path = folder.root().join(format!("textures/{name}_{role}.png"));
        path.canonicalize().unwrap()
    };
    let mut textures = Vec::new();
    let mut surfaces = Vec::new();
    for (solid, name, pattern) in things {
        let first = textures.len();
        for role in ["basecolor", "normal", "roughness"] {
            textures.push(Texture {
                name: role.to_owned(),
                source: TextureSource::File(file(name, role)),
                found: None,
            });
        }
        let map = |index: usize, channel| Some(repeated(first + index, channel, pattern));
        let material = Material {
            base_color_map: map(0, Channel::Rgb),
            normal_map: map(1, Channel::Rgb),
            roughness_map: map(2, Channel::Green),
            roughness: 1.0,
            ..grey(1.0)
        };
        surfaces.push((laid(&solid, pattern), material));
    }
    let made = Model {
        textures,
        ..model(surfaces)
    };
    println!("{} triangles", made.triangle_count());
    let prepared = Prepared::new(&folder, &made, &Limits::default());
    assert_eq!(prepared.findings, []);
    prepared
}

/// The seat of the chair, as its script says it.
fn seat(detail: Detail, budget: &mut Budget) -> Vec<(Solid, &'static str, f64)> {
    let (width, depth, thick, lip, under) = (0.50, 0.476, 0.042, 0.006, 0.017);
    let fine = detail == Detail::Fine;
    let at = |inside: f64, y: f64| {
        let outline = Outline {
            soft: 4.6,
            taper: 0.05,
            sides: None,
        };
        ring(
            width - 2.0 * inside,
            depth - 2.0 * inside,
            y,
            outline,
            detail,
        )
        .unwrap()
    };
    let insides: &[f64] = if fine {
        &[
            0.0, 0.0015, 0.004, 0.009, 0.018, 0.031, 0.043, 0.048, 0.050, 0.052, 0.054, 0.056,
            0.060, 0.067, 0.078, 0.110, 0.150, 0.190,
        ]
    } else {
        &[0.0, 0.012, 0.052, 0.110, 0.180]
    };
    let panel = insides.iter().map(|&inside| {
        let near = |width: f64| (-((inside - 0.052) / width).powi(2)).exp();
        let mut y = thick + 0.020 * (1.0 - (-(inside / 0.017).powf(0.8)).exp());
        if fine {
            y -= 0.0085 * near(0.0032) + 0.0035 * near(0.012);
        }
        at(inside, y)
    });
    let band = (0..=5).map(|step| {
        let t = f64::from(step) / 5.0;
        let out = (std::f64::consts::PI * t).sin();
        at(0.004 * (1.0 - t) - 0.0055 * out, thick * t)
    });
    let shell = [
        (0.075, -under),
        (0.040, -under),
        (0.020, -0.93 * under),
        (0.008, -0.72 * under),
        (0.0005, -0.36 * under),
        (-0.0015, 0.8 * lip),
        (0.006, lip),
    ]
    .map(|(inside, y)| at(inside, y));
    let mut shapes = vec![
        (panel.collect::<Vec<_>>(), Open::Start, "fabric", 0.128),
        (band.collect(), Open::Both, "fabric", 0.128),
        (shell.to_vec(), Open::End, "plastic", 0.06),
    ];
    if fine {
        let piping = (0..=6).map(|step| {
            let (s, c) = (f64::from(60 * step)).to_radians().sin_cos();
            at(0.0034 * (c - 0.35), thick - 0.0034 * s)
        });
        shapes.push((piping.collect(), Open::Both, "fabric", 0.128));
    }
    let (wide, deep) = (width / 2.0, depth / 2.0);
    let bend = |[x, y, z]: [f64; 3]| {
        let front = (z / deep - 0.3).max(0.0) / 0.7;
        let rear = (-z / deep).max(0.0);
        let sat = (-(x / (0.6 * wide)).powi(2) - ((z + 0.05) / 0.13).powi(2)).exp();
        let soft = (y / 0.04).clamp(0.0, 1.0);
        let hollow = soft * (0.010 * (x.abs() / wide).powi(3) - 0.011 * sat);
        let y = y + 0.012 * rear.powi(3) - 0.034 * front.powi(2) + hollow;
        Ok::<_, Refusal>([x, y, z])
    };
    let made = shapes.into_iter().map(|(rings, open, name, pattern)| {
        let flat = skin(&rings, open, budget).unwrap();
        (flat.warped(budget, bend).unwrap(), name, pattern)
    });
    made.collect()
}

#[test]
fn the_seat_of_the_chair_looks_like_the_kept_picture() {
    let start = Instant::now();
    let seat_of = |detail| seat(detail, &mut Budget::default());
    let fine = seat_of(FINE);
    println!("the seat is made in {:?}", start.elapsed());
    let count = |things: &[(Solid, &str, f64)]| -> usize {
        things
            .iter()
            .map(|(solid, ..)| solid.triangle_count())
            .sum()
    };
    println!(
        "{} triangles, {} in light",
        count(&fine),
        count(&seat_of(Detail::Light))
    );
    let prepared = dressed(fine);
    look("seat", &prepared, 40.0, 25.0, 0.3);
    look("seat-below", &prepared, 40.0, -30.0, 0.6);
    look("seat-top", &prepared, 0.0, 80.0, 0.7);
    look(
        "seat-light",
        &dressed(seat_of(Detail::Light)),
        40.0,
        25.0,
        0.6,
    );
    look("demo", &crate::model::chair(), 40.0, 25.0, 0.3);
    let picture = draw(&prepared, &near(prepared.bounds, 30.0, 25.0, 0.7, 384));
    compare::assert_looks_like_the_kept("seat", &picture);
}

#[test]
fn the_star_of_the_chair_looks_like_the_kept_picture() {
    const REACH: f64 = 0.305;
    let start = Instant::now();
    let budget = &mut Budget::default();
    let hub = [
        [0.030, 0.070, 0.0],
        [0.049, 0.070, 0.004],
        [0.052, 0.118, 0.012],
        [0.037, 0.141, 0.006],
        [0.0265, 0.141, 0.0],
    ];
    let path: Vec<_> = (0..=6)
        .map(|step| {
            let t = f64::from(step) / 6.0;
            [
                0.02 + (REACH - 0.022) * t,
                0.105 - 0.017 * t.powf(1.6),
                0.0,
                0.0,
            ]
        })
        .collect();
    let arm = Bar {
        line: &path,
        side: [0.0, 0.0, 1.0],
        widths: &[0.058, 0.047, 0.040, 0.036],
        heights: &[0.046, 0.038, 0.030, 0.023],
        round: 0.0095,
        ends: 0.009,
    };
    let cup = [
        [0.0125, 0.068, 0.0],
        [0.0185, 0.068, 0.002],
        [0.0185, 0.1035, 0.004],
        [0.008, 0.1035, 0.0],
    ];
    let hub = turned(&hub, None, FINE, budget).unwrap();
    let arm = swept(&arm, FINE, budget).unwrap();
    let cup = turned(&cup, None, FINE, budget).unwrap();
    let cup = cup.moved([REACH, 0.0, 0.0]).unwrap();
    println!("the star is made in {:?}", start.elapsed());
    let mut things = vec![(hub, "painted_metal", 0.12)];
    for foot in 0..5 {
        let around = 72.0 * f64::from(foot) - 90.0;
        for shape in [&arm, &cup] {
            things.push((
                shape.turned(Axis::Y, around).unwrap(),
                "painted_metal",
                0.12,
            ));
        }
    }
    let prepared = dressed(things);
    look("star", &prepared, 30.0, 25.0, 0.35);
    look("star-below", &prepared, 30.0, -25.0, 0.35);
    let picture = draw(&prepared, &near(prepared.bounds, 30.0, 25.0, 0.7, 384));
    compare::assert_looks_like_the_kept("star", &picture);
}

fn look(name: &str, prepared: &Prepared, yaw: f32, pitch: f32, nearer: f32) {
    let mut request = near(prepared.bounds, yaw, pitch, nearer, 1000);
    request.shadow = pitch > 0.0;
    let picture = draw(prepared, &request);
    let _ = std::panic::catch_unwind(|| {
        compare::assert_looks_like_the_kept(&format!("look-{name}"), &picture);
    });
}
