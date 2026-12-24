//! The changes of a model, on small models and on the demo chair.

use std::io::{self, Write};

use glam::Vec3;
use kassets_core::Model;
use kassets_core::changes::{Changes, Places, Said, Settings, Share, Target, Tint};
use kassets_core::model::{Channel, Material, Transparency};
use kassets_render::{Camera, Outline, Picture, Prepared, Request, View};

use crate::compare::{self, Difference};
use crate::model::{chair_and_model, draw, grey, in_front, largest_difference, pixel};
use crate::model::{materials, three_quarters};
use crate::parts::{ask, chosen, image, piece, with};
use crate::shapes::{block, map, model, prepare, quad, texture};

fn tint(color: [u8; 3]) -> Settings {
    Settings {
        tint: Some(Said::To(Tint(color))),
        ..Settings::default()
    }
}

fn share(value: f32) -> Option<Said<Share>> {
    Some(Said::To(Share::new(value).unwrap()))
}

fn hidden() -> Settings {
    Settings {
        hidden: true,
        ..Settings::default()
    }
}

/// Changes of some objects, by their paths.
fn changes<'a>(said: impl IntoIterator<Item = (&'a str, Settings)>) -> Changes {
    let mut changes = Changes::default();
    for (path, settings) in said {
        changes.put(Target::Object(path.to_owned()), settings);
    }
    changes
}

/// The picture of a model with its changes, as `ka render` makes it.
fn drawn(model: &Model, prepared: &Prepared, changes: &Changes, request: &Request) -> Picture {
    let looks = Places::of(model).looks(changes);
    assert_eq!(looks.waiting(), []);
    with(prepared, |renderer, scene| {
        scene.wear(&looks);
        renderer.picture(scene, request).unwrap()
    })
}

#[test]
fn a_part_changes_and_nothing_else_does() {
    // A square of 80 cm before a wall, on a floor, and another one partly before it.
    let square = |x: f32, z| quad(Vec3::new(x, 0.5, z), Vec3::X * 0.4, Vec3::Y * 0.4);
    let made = model([
        (square(0.0, 0.0), grey(0.5)),
        (square(0.6, 0.2), grey(0.5)),
        (
            block(Vec3::new(-2.0, -0.1, -1.0), Vec3::new(2.0, 0.0, 1.0)),
            grey(0.5),
        ),
        (
            block(Vec3::new(-2.0, 0.0, -1.0), Vec3::new(2.0, 2.0, -0.9)),
            grey(0.5),
        ),
    ]);
    let prepared = prepare(&made);
    let side = 200;
    let camera = in_front(Vec3::new(0.0, 0.5, 0.0), 4.0);
    let request = Request::new(camera, side, side);
    let before = draw(&prepared, &request);
    // Where a place at this height or on this side is in the picture, `away` from the camera.
    let at = |place: f32, away: f32| {
        let high = away * 15_f32.to_radians().tan();
        (place / high * 0.5 + 0.5) * side as f32
    };
    let [left, right] = [at(-0.4, 4.0), at(0.2, 3.8)];
    let [top, bottom] = [at(-0.4, 4.0), at(0.4, 4.0)];
    for settings in [
        tint([30, 60, 200]),
        Settings {
            roughness: share(0.05),
            ..Settings::default()
        },
        Settings {
            metallic: share(1.0),
            ..Settings::default()
        },
    ] {
        let after = drawn(
            &made,
            &prepared,
            &changes([("thing", settings.clone())]),
            &request,
        );
        let (mut inside, mut moved) = (0, 0);
        for (x, y) in (0..side).flat_map(|y| (0..side).map(move |x| (x, y))) {
            let (a, b) = (x as f32, y as f32);
            let is_out = a + 1.0 < left || a > right || b + 1.0 < top || b > bottom;
            let is_same = pixel(&before, x, y) == pixel(&after, x, y);
            assert!(!is_out || is_same, "{settings:?} at {x} {y}");
            // Not on its edges.
            let is_in = a > left + 1.0 && a + 2.0 < right && b > top + 1.0 && b + 2.0 < bottom;
            inside += usize::from(is_in);
            moved += usize::from(is_in && !is_same);
        }
        // Two looks may cross, and be the same somewhere.
        assert!(inside > 1000 && moved * 2 > inside, "{moved} of {inside}");
    }
}

/// The colour of a plate in full light, at each of these shares of its width.
fn plate<const N: usize>(material: Material, pixels: [[u8; 4]; 2], at: [f32; N]) -> [[u8; 3]; N] {
    let plate = block(Vec3::new(-0.5, 0.0, -0.5), Vec3::new(0.5, 0.02, 0.5));
    let mut made = model([(plate, material)]);
    // One half of one colour, the other of the other.
    made.textures = vec![texture(64, |x, _| pixels[usize::from(x >= 32)])];
    let prepared = prepare(&made);
    let camera = Camera::named(View::Top, &prepared.bounds.unwrap(), 1.0);
    let changed = changes([("thing", tint(TINT))]);
    let picture = drawn(&made, &prepared, &changed, &Request::new(camera, 64, 64));
    at.map(|share| {
        let [r, g, b, _] = pixel(&picture, (share * 64.0) as u32, 32);
        [r, g, b]
    })
}

const TINT: [u8; 3] = [170, 60, 40];

fn light(value: u8) -> f32 {
    Tint([value; 3]).linear().x
}

#[test]
fn a_tint_keeps_the_pattern() {
    let near = |seen: [u8; 3], wanted: [f32; 3], what: &str| {
        let wanted = Tint::of_linear(Vec3::from(wanted).min(Vec3::ONE))
            .unwrap()
            .0;
        let is_near = (0..3).all(|at| seen[at].abs_diff(wanted[at]) <= 8);
        assert!(is_near, "{what}: {seen:?}, not {wanted:?}");
    };
    let rough = |material| Material {
        roughness: 0.9,
        ..material
    };
    let wanted = TINT.map(light);
    // A plain colour becomes the tint, even a black one.
    for color in [Vec3::new(0.1, 0.4, 0.05), Vec3::ZERO, Vec3::ONE] {
        let plain = Material {
            base_color: color,
            ..Material::default()
        };
        let [seen] = plate(rough(plain), [[0; 4]; 2], [0.5]);
        near(seen, wanted, "plain");
    }
    // Two greens: a red one, as light and as dark as they are against each other. What the
    // material multiplies its picture by is a part of the colour, and leaves with it.
    let (dark, bright) = ([40, 100, 50, 255], [80, 150, 90, 255]);
    let lightness =
        |[r, g, b, _]: [u8; 4]| light(r) * 0.2126 + light(g) * 0.7152 + light(b) * 0.0722;
    let mean = (lightness(dark) + lightness(bright)) / 2.0;
    for factor in [Vec3::ONE, Vec3::new(0.2, 0.9, 0.3)] {
        let wood = Material {
            base_color: factor,
            base_color_map: Some(map(0, Channel::Rgb)),
            ..Material::default()
        };
        let seen = plate(rough(wood), [dark, bright], [0.25, 0.75]);
        for (seen, own) in seen.into_iter().zip([dark, bright]) {
            let share = lightness(own) / mean;
            near(seen, wanted.map(|light| light * share), "wood");
        }
        assert!(seen[1][0] > seen[0][0] + 30, "no pattern is left: {seen:?}");
    }
    // A black picture has no pattern.
    let black = Material {
        base_color_map: Some(map(0, Channel::Rgb)),
        ..Material::default()
    };
    let [seen] = plate(rough(black), [[0, 0, 0, 255]; 2], [0.5]);
    near(seen, wanted, "black");
}

#[test]
fn a_number_wins_over_its_picture() {
    let ball = |roughness, metallic| {
        let shape = block(Vec3::new(-0.3, 0.0, -0.3), Vec3::new(0.3, 0.6, 0.3));
        (
            shape,
            Material {
                roughness,
                metallic,
                ..grey(0.5)
            },
        )
    };
    let (shape, material) = ball(1.0, 1.0);
    let of_pictures = Material {
        roughness_map: Some(map(0, Channel::Green)),
        metallic_map: Some(map(0, Channel::Blue)),
        ..material
    };
    let mut made = model([(shape, of_pictures)]);
    made.textures = vec![texture(64, |x, y| [0, (x * 4) as u8, (y * 4) as u8, 255])];
    let prepared = prepare(&made);
    let request = three_quarters(prepared.bounds, 128, 128);
    let plain = draw(&prepare(&model([ball(0.3, 0.8)])), &request);
    assert!(largest_difference(&draw(&prepared, &request), &plain) > 20);
    let numbers = Settings {
        roughness: share(0.3),
        metallic: share(0.8),
        ..Settings::default()
    };
    let changed = drawn(&made, &prepared, &changes([("thing", numbers)]), &request);
    assert!(largest_difference(&changed, &plain) <= 1);
}

#[test]
fn a_hidden_part_leaves_nothing() {
    let holes = Material {
        opacity_map: Some(map(0, Channel::Alpha)),
        transparency: Transparency::Cutout(0.5),
        double_sided: true,
        ..grey(0.05)
    };
    let glass = Material {
        transmission: 1.0,
        roughness: 0.1,
        base_color: Vec3::new(0.1, 0.8, 0.2),
        ..Material::default()
    };
    // The floor and the wall are the box of the model, with the others or without them.
    let floor = || {
        (
            block(Vec3::new(-0.8, 0.0, -0.8), Vec3::new(0.8, 0.05, 0.8)),
            grey(0.5),
        )
    };
    let wall = || {
        (
            block(Vec3::new(-0.8, 0.05, -0.8), Vec3::new(0.8, 1.0, -0.7)),
            grey(0.3),
        )
    };
    for material in [grey(0.2), holes, glass] {
        let thing = block(Vec3::new(-0.2, 0.05, -0.2), Vec3::new(0.2, 0.6, 0.2));
        let mut made = model([floor(), (thing, material), wall()]);
        let card = |x: u32, _| [255, 255, 255, if x % 16 < 8 { 0 } else { 255 }];
        made.textures = vec![texture(64, card)];
        let mut without = model([floor(), wall()]);
        without.textures = made.textures.clone();
        let request = three_quarters(prepare(&made).bounds, 128, 128);
        let without = draw(&prepare(&without), &request);
        let places = Places::of(&made);
        let hides = places.looks(&changes([("thing#2", hidden())]));
        let as_opened = places.looks(&Changes::default());
        with(&prepare(&made), |renderer, scene| {
            let opened = renderer.picture(scene, &request).unwrap();
            let seen = largest_difference(&opened, &without);
            assert!(seen > 20, "{seen}");
            assert!(scene.wear(&hides));
            // Neither itself nor its shadow, to the byte.
            assert!(renderer.picture(scene, &request).unwrap() == without);
            for x in (0..128).step_by(8) {
                for y in (0..128).step_by(8) {
                    let there = ask(renderer, scene, &request, [x as f32, y as f32]);
                    assert_ne!(there, Some(piece(1)), "at {x} {y}");
                }
            }
            assert!(ask(renderer, scene, &request, [64.0, 66.0]).is_some());
            assert!(image(renderer, scene, &request, &chosen([piece(1)])) == without);
            // But for the outline of where it was, when it is pointed at.
            let pointed = Outline {
                pointed: chosen([piece(1)]).chosen,
                ..Outline::default()
            };
            assert!(image(renderer, scene, &request, &pointed) != without);
            // Then it is there again, as it was.
            assert!(scene.wear(&as_opened));
            assert!(image(renderer, scene, &request, &Outline::default()) == opened);
            let mut points = (0..128 * 128).step_by(37).map(|at| (at % 128, at / 128));
            assert!(points.any(|(x, y)| {
                ask(renderer, scene, &request, [x as f32, y as f32]) == Some(piece(1))
            }));
        });
    }
}

#[test]
fn without_changes_the_picture_is_the_same_as_before() {
    let made = materials();
    let (chair, chair_model) = chair_and_model();
    let balls = prepare(&made);
    // As the test that keeps it.
    let mut of_balls = three_quarters(balls.bounds, 384, 256);
    (of_balls.camera.yaw, of_balls.camera.pitch) = (0.0, 32.0);
    let of_chair = three_quarters(chair.bounds, 384, 384);
    for (name, prepared, model, request) in [
        ("chair", &chair, &chair_model, of_chair),
        ("materials", &balls, &made, of_balls),
    ] {
        let places = Places::of(model);
        let nothing = places.looks(&Changes::default());
        let mut all = Changes::default();
        let settings = Settings {
            roughness: share(0.2),
            metallic: share(0.9),
            ..tint([20, 120, 220])
        };
        all.put(Target::Model, settings);
        all.put(
            Target::Object(model.part_path(model.parts.len() - 1)),
            hidden(),
        );
        with(prepared, |renderer, scene| {
            let before = renderer.picture(scene, &request).unwrap();
            assert!(!scene.wear(&nothing));
            assert!(renderer.picture(scene, &request).unwrap() == before);
            assert!(scene.wear(&places.looks(&all)));
            let changed = renderer.picture(scene, &request).unwrap();
            assert!(largest_difference(&changed, &before) > 20);
            assert!(scene.wear(&nothing));
            assert!(renderer.picture(scene, &request).unwrap() == before);
            // Other tests refuse it. Here it is said how near it is: a test that passes keeps what it
            // prints for itself, but not this way.
            let against = Difference::between(&compare::kept(name).unwrap(), &before).unwrap();
            let _ = writeln!(io::stderr(), "{name}, against the kept picture: {against}");
        });
    }
}

#[test]
fn the_changed_chair_looks_like_the_kept_picture() {
    let (prepared, model) = chair_and_model();
    let mut changes = changes([
        ("chair/frame/seat", tint([176, 58, 46])),
        ("chair/frame/back", tint([46, 94, 140])),
        ("chair/frame/armrest_left", hidden()),
    ]);
    let metal = Settings {
        roughness: share(0.15),
        metallic: share(1.0),
        ..tint([214, 170, 90])
    };
    changes.put(Target::Material("painted_metal".to_owned()), metal);
    let request = three_quarters(prepared.bounds, 384, 384);
    let picture = drawn(&model, &prepared, &changes, &request);
    compare::assert_looks_like_the_kept("changed", &picture);
}
