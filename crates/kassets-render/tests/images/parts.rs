//! What is under a point of a picture, and the outlines, on small models and on the demo chair.

use std::sync::PoisonError;

use glam::{Mat4, Vec3};
use kassets_core::Model;
use kassets_core::model::{Channel, Material, Transparency};
use kassets_render::{
    Answer, Background, Beside, COLOR_FORMAT, Camera, Marked, Outline, Picture, PieceKey, Prepared,
    Renderer, Request, Scene,
};

use crate::compare;
use crate::model::{
    GPU, SHARED, chair_and_model, grey, in_front, largest_difference, pixel, three_quarters,
};
use crate::shapes::{block, map, model, prepare, quad, texture};

/// Does something with a model on the card.
pub fn with<T>(prepared: &Prepared, work: impl FnOnce(&mut Renderer, &mut Scene) -> T) -> T {
    let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    let mut scene = shared.upload(prepared).unwrap();
    assert_eq!(scene.findings, []);
    work(&mut shared, &mut scene)
}

/// The models of the tests have a part for each material.
pub fn piece(index: usize) -> PieceKey {
    PieceKey {
        part: index,
        material: Some(index),
    }
}

pub fn ask(
    renderer: &Renderer,
    scene: &Scene,
    request: &Request,
    at: [f32; 2],
) -> Option<PieceKey> {
    let question = renderer.ask(scene, request, at).unwrap();
    loop {
        if let Some(answer) = question.answer() {
            let answer: Answer = answer.unwrap();
            assert_eq!((answer.model, answer.at), (scene.id, at));
            assert_eq!(answer.request, *request);
            return answer.piece;
        }
        std::thread::yield_now();
    }
}

/// The image a window shows.
pub fn image(
    renderer: &mut Renderer,
    scene: &Scene,
    request: &Request,
    outline: &Outline,
) -> Picture {
    let texture = GPU.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: request.width,
            height: request.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: COLOR_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&Default::default());
    while !renderer.follow(scene, request, outline, &view).unwrap() {}
    Picture::read(&GPU.device, &GPU.queue, &texture).unwrap()
}

fn marked(pieces: impl IntoIterator<Item = PieceKey>) -> Marked {
    Marked {
        pieces: pieces.into_iter().collect(),
        ..Marked::default()
    }
}

pub fn chosen(pieces: impl IntoIterator<Item = PieceKey>) -> Outline {
    Outline {
        chosen: marked(pieces),
        ..Outline::default()
    }
}

/// How much of the way to white each pixel of a row went.
fn whiter(before: &Picture, after: &Picture, row: u32) -> Vec<f32> {
    let share = |x| {
        let [from, to] = [before, after].map(|picture| f32::from(pixel(picture, x, row)[1]));
        (to - from) / (255.0 - from).max(1.0)
    };
    (0..before.width).map(share).collect()
}

/// The first row that is not the same and the last one.
fn changed_rows(before: &Picture, after: &Picture) -> [u32; 2] {
    let row = |picture: &Picture, y: u32| {
        let long = picture.width as usize * 4;
        picture.rgba[y as usize * long..][..long].to_vec()
    };
    let mut rows = (0..before.height).filter(|&y| row(before, y) != row(after, y));
    let first = rows.next().expect("nothing changed");
    [first, rows.next_back().unwrap_or(first)]
}

/// Red, green or blue, by its own light.
fn glowing(channel: usize) -> Material {
    Material {
        emissive: Vec3::AXES[channel],
        roughness: 1.0,
        ..grey(0.0)
    }
}

/// Which of them a pixel shows.
fn glow([r, g, b, _]: [u8; 4]) -> Option<usize> {
    let all = [r, g, b];
    let brightest = (0..3).max_by_key(|&at| all[at]).unwrap();
    let is_it = |at: usize| at == brightest || all[at].saturating_add(60) < all[brightest];
    (0..3).all(is_it).then_some(brightest)
}

#[test]
fn the_piece_under_a_point_is_the_one_that_is_seen() {
    let mut made = model([
        // It goes past the edges of the picture.
        (
            block(Vec3::new(-0.3, 0.0, 0.0), Vec3::new(3.0, 0.4, 0.3)),
            glowing(0),
        ),
        (
            block(Vec3::new(-0.6, 0.0, -0.6), Vec3::new(0.2, 1.0, -0.3)),
            glowing(1),
        ),
        // Placed by a mirror.
        (
            block(Vec3::new(-0.6, 0.0, -0.2), Vec3::new(-0.35, 0.8, 0.1)),
            glowing(2),
        ),
        // In front of all of them, and seen from its back: it is not there.
        (
            quad(Vec3::new(0.0, 0.5, 1.0), Vec3::NEG_X, Vec3::Y),
            grey(0.5),
        ),
    ]);
    made.parts[2].world = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let prepared = prepare(&made);
    let mut request = Request::new(in_front(Vec3::new(0.0, 0.5, 0.0), 3.0), 96, 72);
    (request.camera.yaw, request.camera.pitch) = (15.0, 20.0);
    with(&prepared, |renderer, scene| {
        let check = |renderer: &mut Renderer, request: &Request| {
            let picture = renderer.picture(scene, request).unwrap();
            let color = |x: u32, y: u32| pixel(&picture, x, y);
            let is_near = |a: [u8; 4], b: [u8; 4]| (0..3).all(|at| a[at].abs_diff(b[at]) <= 12);
            let mut found = [0; 4];
            for (x, y) in (0..72)
                .step_by(3)
                .flat_map(|y| (0..96).map(move |x| (x, y)))
            {
                let near = |at: u32, size: u32| at.saturating_sub(1)..=(at + 1).min(size - 1);
                let mut around = near(y, 72).flat_map(|y| near(x, 96).map(move |x| (x, y)));
                // Not on the edge of a shape nor in a narrow gap, where a pixel mixes several.
                if around.any(|(a, b)| !is_near(color(a, b), color(x, y))) {
                    continue;
                }
                let at = [x as f32 + 0.3, y as f32 + 0.8];
                let expected = glow(color(x, y));
                assert_eq!(
                    ask(renderer, scene, request, at),
                    expected.map(piece),
                    "at {x} {y}"
                );
                found[expected.unwrap_or(3)] += 1;
            }
            assert!(found.iter().all(|count| *count > 20), "{found:?}");
        };
        check(renderer, &request);
        // Slid beside something.
        let aside = -0.1;
        check(renderer, &Request { aside, ..request });
        // The four corners of the picture, and past its edges.
        assert_eq!(ask(renderer, scene, &request, [0.0, 0.0]), None);
        let mut close = request;
        close.camera = in_front(Vec3::new(1.0, 0.2, 0.3), 0.3);
        for x in [0.0, 95.99] {
            for y in [0.0, 71.99] {
                assert_eq!(ask(renderer, scene, &close, [x, y]), Some(piece(0)));
            }
        }
        for at in [[-0.1, 9.0], [96.0, 9.0], [9.0, 72.0], [f32::INFINITY, 9.0]] {
            assert_eq!(ask(renderer, scene, &close, at), None);
        }
        // What is beside the model hides it and is no part of it.
        let mut place = Beside::of(&prepared.bounds.unwrap());
        place.place = Vec3::new(-0.2, 0.0, 0.6);
        request.beside = Some(place);
        check(renderer, &request);
    });
}

#[test]
fn a_wire_thinner_than_a_pixel_is_found() {
    let wire = block(Vec3::new(0.002, 0.0, -0.001), Vec3::new(0.004, 1.0, 0.001));
    let prepared = prepare(&model([(wire, grey(0.5))]));
    let camera = in_front(Vec3::new(0.0, 0.5, 0.0), 3.0);
    // A pixel is 8 mm wide there, and the wire is not in the middle of it.
    let request = Request::new(camera, 201, 201);
    with(&prepared, |renderer, scene| {
        let found = (90..110).filter(|x| {
            let at = [*x as f32, 100.0];
            ask(renderer, scene, &request, at) == Some(piece(0))
        });
        assert_eq!(found.collect::<Vec<i32>>(), [100]);
    });
}

#[test]
fn a_hole_of_a_texture_gives_what_is_behind_it() {
    // Its middle is a hole.
    let holes = |transparency| Material {
        opacity_map: Some(map(0, Channel::Alpha)),
        transparency,
        double_sided: true,
        ..grey(0.5)
    };
    let glass = Material {
        transmission: 1.0,
        ..grey(0.9)
    };
    let card = || quad(Vec3::new(0.0, 0.5, 0.5), Vec3::X * 0.5, Vec3::Y * 0.5);
    let behind = || block(Vec3::new(-0.5, 0.0, -0.5), Vec3::new(0.5, 1.0, 0.0));
    let camera = in_front(Vec3::new(0.0, 0.5, 0.0), 3.0);
    for (front, through) in [
        (holes(Transparency::Cutout(0.5)), Some(piece(1))),
        (holes(Transparency::Blend), Some(piece(1))),
        // Glass is taken itself.
        (glass, Some(piece(0))),
    ] {
        let mut made = model([(card(), front), (behind(), grey(0.5))]);
        made.textures = vec![texture(64, |x, y| {
            let away = (x as f32 - 31.5).hypot(y as f32 - 31.5);
            [255, 255, 255, if away < 16.0 { 0 } else { 255 }]
        })];
        with(&prepare(&made), |renderer, scene| {
            // From close, then where the texture is much finer than the picture.
            for side in [200, 24] {
                let request = Request::new(camera, side, side);
                let at = |x: f32| {
                    let place = [side as f32 * x, side as f32 * 0.5];
                    ask(renderer, scene, &request, place)
                };
                assert_eq!(at(0.5), through, "{side}");
                assert_eq!(at(0.2), Some(piece(0)), "{side}");
                assert_eq!(at(0.02), None, "{side}");
            }
        });
    }
}

#[test]
fn a_chosen_piece_is_outlined_even_behind_another() {
    let made = model([
        (
            block(Vec3::new(-0.3, 0.0, -1.0), Vec3::new(0.3, 1.0, -0.8)),
            grey(0.1),
        ),
        (
            block(Vec3::new(-0.7, 0.0, 0.0), Vec3::new(0.7, 0.5, 0.2)),
            grey(0.1),
        ),
    ]);
    let request = Request::new(in_front(Vec3::new(0.0, 0.5, 0.0), 4.0), 240, 180);
    with(&prepare(&made), |renderer, scene| {
        let before = image(renderer, scene, &request, &Outline::default());
        let after = image(renderer, scene, &request, &chosen([piece(0)]));
        let [first, last] = changed_rows(&before, &after);
        let strongest = |share: f32| {
            let row = first + ((last - first) as f32 * share) as u32;
            let row = whiter(&before, &after, row);
            row.into_iter().fold(0.0, f32::max)
        };
        // Its top is seen, and its bottom is behind the other.
        let (seen, hidden) = (strongest(0.25), strongest(0.8));
        assert!(seen > 0.95, "{seen}");
        assert!((0.3..0.5).contains(&hidden), "{hidden}");
        // The one that hides it is whole: only the outline is on it.
        let row = whiter(&before, &after, first + (last - first) * 4 / 5);
        let on = row.iter().filter(|share| share.abs() > 0.05).count();
        assert!((4..=12).contains(&on), "{on} pixels of a row");
    });
}

#[test]
fn several_chosen_pieces_have_one_outline() {
    let made = model([
        (
            block(Vec3::new(-0.4, 0.0, 0.0), Vec3::new(0.0, 0.8, 0.2)),
            grey(0.3),
        ),
        (
            block(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.4, 0.8, 0.2)),
            grey(0.3),
        ),
    ]);
    let request = Request::new(in_front(Vec3::new(0.0, 0.4, 0.0), 3.0), 201, 201);
    with(&prepare(&made), |renderer, scene| {
        let before = image(renderer, scene, &request, &Outline::default());
        let mut changed = |outline: &Outline| {
            let after = image(renderer, scene, &request, outline);
            let row = whiter(&before, &after, 100);
            // Around where they touch, then in the whole row.
            let count = |row: &[f32]| row.iter().filter(|share| share.abs() > 0.02).count();
            (count(&row[90..111]), count(&row))
        };
        let (between, one) = changed(&chosen([piece(0)]));
        assert!(between >= 3, "{between}");
        let (between, both) = changed(&chosen([piece(0), piece(1)]));
        assert_eq!(between, 0);
        assert!(both.abs_diff(one) <= 2, "{both} and {one}");
        // One of the two under the pointer has its own, inside.
        let pointed = Outline {
            pointed: marked([piece(1)]),
            ..chosen([piece(0), piece(1)])
        };
        assert!(changed(&pointed).0 >= 2);
    });
}

#[test]
fn an_outline_keeps_its_width() {
    let made = model([(
        block(Vec3::new(-0.3, 0.0, -0.01), Vec3::new(0.3, 0.6, 0.01)),
        grey(0.2),
    )]);
    with(&prepare(&made), |renderer, scene| {
        for (distance, scale) in [(1.5, 1.0), (6.0, 1.0), (1.5, 2.0), (6.0, 2.0), (3.0, 1.5)] {
            let camera = in_front(Vec3::new(0.0, 0.3, 0.0), distance);
            let mut request = Request::new(camera, 300, 300);
            request.shadow = false;
            // On nothing, so that the white is read alone: the dark line only adds opacity.
            request.background = Background::Transparent;
            let before = image(renderer, scene, &request, &Outline::default());
            let mut line = |outline: Outline| {
                let after = image(renderer, scene, &request, &Outline { scale, ..outline });
                // On its left side alone.
                let added = |x| {
                    let [before, after] = [&before, &after].map(|picture| {
                        let [_, value, _, alpha] = pixel(picture, x, 150);
                        (f32::from(alpha), f32::from(value) * f32::from(alpha))
                    });
                    let white = (after.1 - before.1) / 255.0 / 255.0;
                    (white, f32::from(u8::from(after.0 - before.0 > 4.0)))
                };
                (0..150)
                    .map(added)
                    .fold((0.0, 0.0), |sum, it| (sum.0 + it.0, sum.1 + it.1))
            };
            let what = format!("at {distance} m, at a scale of {scale}");
            let (white, all) = line(chosen([piece(0)]));
            println!("{what}: {white} pixels of white, {all} in all");
            assert!((white - 2.0 * scale).abs() < 0.4, "{what}: {white}");
            assert!((all - 3.0 * scale).abs() <= 1.0, "{what}: {all}");
            let (thin, _) = line(Outline {
                pointed: marked([piece(0)]),
                ..Outline::default()
            });
            assert!((thin - scale).abs() < 0.4, "{what}: {thin}");
        }
    });
}

#[test]
fn nothing_chosen_changes_nothing() {
    let (prepared, _) = chair_and_model();
    let request = three_quarters(prepared.bounds, 160, 160);
    let of = |part| {
        (0..9).map(move |material| PieceKey {
            part,
            material: Some(material),
        })
    };
    let all = || (0..99).flat_map(of);
    let unknown = PieceKey {
        part: 9999,
        material: None,
    };
    let gone = Marked {
        shown: 0.0,
        ..marked(all())
    };
    with(&prepared, |renderer, scene| {
        let picture = renderer.picture(scene, &request).unwrap();
        for outline in [
            Outline::default(),
            chosen([unknown]),
            Outline {
                chosen: gone.clone(),
                pointed: gone,
                scale: 2.0,
            },
        ] {
            assert!(image(renderer, scene, &request, &outline) == picture);
        }
        // Then with one, then without it.
        let outlined = image(renderer, scene, &request, &chosen(all()));
        assert!(largest_difference(&picture, &outlined) > 50);
        assert!(image(renderer, scene, &request, &Outline::default()) == picture);
        assert!(renderer.picture(scene, &request).unwrap() == picture);
    });
}

/// The pieces of the parts that have one of these names, with one material or with all of them.
fn named(model: &Model, names: &[&str], material: Option<&str>) -> Vec<PieceKey> {
    let mut pieces = Vec::new();
    for (index, part) in model.parts.iter().enumerate() {
        let Some(mesh) = part.mesh.filter(|_| names.contains(&&*part.name)) else {
            continue;
        };
        let materials = model.meshes[mesh].surfaces.iter().map(|it| it.material);
        let wanted = materials.filter(|it| {
            material.is_none_or(|name| it.is_some_and(|it| model.materials[it].name == name))
        });
        pieces.extend(wanted.map(|material| PieceKey {
            part: index,
            material,
        }));
    }
    assert!(!pieces.is_empty());
    pieces
}

#[test]
fn the_outlines_of_the_chair_look_like_the_kept_pictures() {
    let (prepared, model) = chair_and_model();
    let mut request = three_quarters(prepared.bounds, 384, 384);
    with(&prepared, |renderer, scene| {
        // The seat, with an armrest in front of it, and the other one under the pointer.
        let seat = Outline {
            pointed: marked(named(&model, &["armrest_right"], None)),
            ..chosen(named(&model, &["seat"], None))
        };
        let seat = image(renderer, scene, &request, &seat);
        // What is light, and what is dark in front of it, from closer and at a scale of 2.
        request.camera = Camera {
            target: request.camera.target - Vec3::Y * 0.25,
            distance: request.camera.distance * 0.5,
            ..request.camera
        };
        let base = Outline {
            scale: 2.0,
            pointed: marked(named(&model, &["caster_1"], None)),
            ..chosen(named(&model, &["frame"], Some("painted_metal")))
        };
        let base = image(renderer, scene, &request, &base);
        // Both are seen when both are refused.
        let kept = |name: &str, picture: &Picture| {
            let look = || compare::assert_looks_like_the_kept(name, picture);
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(look)).is_ok()
        };
        let looks = [kept("chosen", &seat), kept("chosen-base", &base)];
        assert_eq!(looks, [true, true]);
    });
}
