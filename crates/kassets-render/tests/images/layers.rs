//! The layers over the material of a part, on small models and on the demo chair.

use std::time::Instant;

use glam::{Mat4, Vec3};
use kassets_core::Model;
use kassets_core::changes::{
    Changes, Layer, LayerId, Layers, Mask, Places, Said, Settings, Share, Target, Tint,
};
use kassets_core::masks::{self, Masks};
use kassets_core::model::{Channel, Material, Surface, Transparency};
use kassets_core::{Limits, Role};
use kassets_render::{Background, Camera, Picture, Request};

use crate::compare::{self, Difference};
use crate::model::{
    chair_and_model, draw, grey, in_front, largest_difference, pixel, three_quarters,
};
use crate::parts::with;
use crate::shapes::{block, map, model, prepare, quad, sphere, texture};
use crate::worn::{
    Closet, Pixel, bumps, corners, first, packed, pattern, texture_of, wardrobe, wood,
};

fn tint(color: [u8; 3]) -> Settings {
    Settings {
        tint: Some(Said::To(Tint(color))),
        ..Settings::default()
    }
}

fn share(value: f32) -> Share {
    Share::new(value).unwrap()
}

/// Layers from the lowest to the highest, numbered from this one.
fn layers(number: u64, said: impl IntoIterator<Item = (Mask, f32, Settings)>) -> Layers {
    let layer = |(index, (mask, strength, settings))| Layer {
        id: LayerId::new(index).unwrap(),
        name: "made".into(),
        strength: share(strength),
        mask,
        settings,
    };
    Layers {
        list: (number..).zip(said).map(layer).collect(),
        ..Layers::default()
    }
}

/// Layers over the whole model.
pub fn over(said: impl IntoIterator<Item = (Mask, f32, Settings)>) -> Changes {
    let mut changes = Changes::default();
    changes.put_layers(Target::Model, layers(1, said));
    changes
}

/// What is seen in the middle of a pixel.
pub struct Hit {
    /// The part, and the rank of the triangle among its own.
    face: (usize, usize),
    depth: f32,
    place: Vec3,
    pub normal: Vec3,
    weights: [f32; 3],
}

/// What each pixel of a square picture shows, without the card.
pub fn seen(made: &Model, camera: &Camera, side: u32) -> Vec<Option<Hit>> {
    let mut hits: Vec<Option<Hit>> = (0..side * side).map(|_| None).collect();
    let (eye, [right, up, back]) = (camera.eye(), camera.axes());
    let high = (camera.field_of_view.to_radians() / 2.0).tan();
    for (index, part) in made.parts.iter().enumerate() {
        let surface = &made.meshes[part.mesh.unwrap()].surfaces[0];
        let normals = part.world.inverse().transpose();
        for (rank, triangle) in surface.triangles.iter().enumerate() {
            let place = |at: u32| part.world.transform_point3(surface.positions[at as usize]);
            let places = triangle.map(place);
            let out = (places[1] - places[0]).cross(places[2] - places[0]);
            let on_picture = places.map(|place| {
                let from = place - eye;
                let away = -from.dot(back) * high;
                [from.dot(right) / away, -from.dot(up) / away].map(|at| (at + 1.0) / 2.0)
            });
            let range = |axis: usize| {
                let ends = on_picture.map(|at| at[axis] * side as f32);
                let low = ends.iter().copied().fold(f32::INFINITY, f32::min);
                let high = ends.iter().copied().fold(0.0, f32::max);
                low.max(0.0) as u32..(high as u32 + 1).min(side)
            };
            for (x, y) in range(1).flat_map(|y| range(0).map(move |x| (x, y))) {
                let at = |pixel: u32| ((pixel as f32 + 0.5) / side as f32 * 2.0 - 1.0) * high;
                let ray = right * at(x) - up * at(y) - back;
                let depth = (places[0] - eye).dot(out) / ray.dot(out);
                let place = eye + ray * depth;
                let weight = |a: usize, b: usize| {
                    let own = (places[a] - place).cross(places[b] - place);
                    own.dot(out) / out.length_squared()
                };
                let weights = [weight(1, 2), weight(2, 0), weight(0, 1)];
                let slot = &mut hits[(y * side + x) as usize];
                let is_nearer = slot.as_ref().is_none_or(|hit| depth < hit.depth);
                if !(depth > 0.0 && is_nearer && weights.iter().all(|it| *it >= 0.0)) {
                    continue;
                }
                let own = triangle.map(|at| surface.normals[at as usize]);
                let normal = own[0] * weights[0] + own[1] * weights[1] + own[2] * weights[2];
                *slot = Some(Hit {
                    face: (index, rank),
                    depth,
                    place,
                    normal: normals.transform_vector3(normal).normalize(),
                    weights,
                });
            }
        }
    }
    hits
}

/// A box whose sides have many small triangles.
fn fine_block(low: Vec3, high: Vec3, count: u32) -> Surface {
    let coarse = block(low, high);
    let mut fine = Surface::default();
    for side in 0..6 {
        let corner = |index: usize| coarse.positions[side * 4 + index];
        let (origin, right, up) = (corner(0), corner(1) - corner(0), corner(3) - corner(0));
        let first = fine.positions.len() as u32;
        for (y, x) in (0..=count).flat_map(|y| (0..=count).map(move |x| (y, x))) {
            let [x, y] = [x, y].map(|at| at as f32 / count as f32);
            fine.positions.push(origin + right * x + up * y);
            fine.normals.push(coarse.normals[side * 4]);
        }
        for (y, x) in (0..count).flat_map(|y| (0..count).map(move |x| (y, x))) {
            let at = first + y * (count + 1) + x;
            fine.triangles.push([at, at + 1, at + count + 2]);
            fine.triangles.push([at, at + count + 2, at + count + 1]);
        }
    }
    fine
}

/// Things on a floor: large triangles and small ones, a part that is stretched and turned over, and
/// a round one.
fn things() -> Model {
    let floor = block(Vec3::new(-0.9, -0.1, -0.7), Vec3::new(0.9, 0.0, 0.7));
    let small = fine_block(Vec3::new(-0.6, 0.0, -0.2), Vec3::new(-0.2, 0.4, 0.2), 40);
    let large = block(Vec3::new(-0.2, 0.0, -0.1), Vec3::new(0.2, 0.3, 0.1));
    let round = sphere(Vec3::new(0.62, 0.18, 0.2), 0.2);
    let dark = Material {
        roughness: 1.0,
        ..grey(0.03)
    };
    let mut made = model([floor, small, large, round].map(|surface| (surface, dark.clone())));
    made.parts[2].world = Mat4::from_translation(Vec3::new(0.15, 0.0, -0.2))
        * Mat4::from_rotation_y(0.4)
        * Mat4::from_scale(Vec3::new(-0.8, 1.6, 1.2));
    made
}

/// Each pixel says how much of the layer it has, against pictures where the whole has as much of it.
/// The core says how much it should have.
#[test]
fn a_layer_covers_only_what_its_mask_says() {
    const STEPS: usize = 10;
    let made = things();
    let prepared = prepare(&made);
    let side = 300;
    let mut request = three_quarters(prepared.bounds, side, side);
    request.shadow = false;
    // Near enough for a fade to be several pixels wide.
    request.camera.target = Vec3::new(-0.05, 0.12, 0.0);
    request.camera.distance *= 0.5;
    let closet = Closet::new([]);
    let white = |mask, strength| over([(mask, strength, tint([255; 3]))]);
    let drawn = |changes: &Changes| closet.draw((&made, &prepared), changes, &request);
    let mut whole = vec![draw(&prepared, &request)];
    whole.extend((1..=STEPS).map(|step| {
        let strength = step as f32 / STEPS as f32;
        drawn(&white(Mask::Everywhere, strength)).0
    }));

    let masks = Masks::new(&made, &|| true).unwrap();
    let hits = seen(&made, &request.camera, side);
    let mut far = Vec::new();
    for mask in Mask::ALL {
        let (picture, dressed) = drawn(&white(mask, 1.0));
        assert_eq!((dressed.wrong.len(), dressed.missing.len()), (0, 0));
        let (mut covered, mut bare, mut wrong, mut worst) = (0, 0, 0, 0.0_f32);
        for (x, y) in (1..side - 1).flat_map(|y| (1..side - 1).map(move |x| (x, y))) {
            let at = |x: u32, y: u32| hits[(y * side + x) as usize].as_ref();
            let Some(hit) = at(x, y) else { continue };
            // Not on the side of a face, where a pixel is made of two of them.
            let beside = [at(x - 1, y), at(x + 1, y), at(x, y - 1), at(x, y + 1)];
            let is_near = |other: Option<&Hit>| {
                other.is_some_and(|other| {
                    other.face.0 == hit.face.0 && other.normal.dot(hit.normal) > 0.95
                })
            };
            let value = |picture: &Picture| f32::from(pixel(picture, x, y)[1]);
            let values: Vec<f32> = whole.iter().map(value).collect();
            if !beside.into_iter().all(is_near) || values[STEPS] - values[0] < 80.0 {
                continue;
            }
            let own = value(&picture);
            let above = values.iter().position(|value| *value >= own);
            let above = above.unwrap_or(STEPS).max(1);
            let part = (own - values[above - 1]) / (values[above] - values[above - 1]);
            let found = (above as f32 - 1.0 + part) / STEPS as f32;

            let face = masks.first_face(hit.face.0, 0).unwrap() + hit.face.1;
            let near = || masks.at(face, hit.place, hit.weights, masks.length());
            let wanted = match mask {
                Mask::Everywhere => 1.0,
                Mask::Edges => near().edge,
                Mask::Hollows => near().hollow,
                Mask::FromAbove => masks::from_above(hit.normal),
                Mask::Patches => masks::patches(hit.place, masks.reach()),
                Mask::NotKnown => unreachable!("it cannot be chosen"),
            };
            covered += usize::from(wanted > 0.6);
            bare += usize::from(wanted < 0.1);
            worst = worst.max((found - wanted).abs());
            wrong += usize::from((found - wanted).abs() > 0.05);
        }
        let said = format!(
            "{mask:?}: {covered} covered, {bare} bare, {wrong} wrong, {worst} from the core at most"
        );
        println!("{said}");
        let is_told = covered > 150 && (bare > 1000 || mask == Mask::Everywhere);
        // Where two small triangles share a pixel, it is a mean of them.
        let is_right = wrong * 1000 <= covered + bare && worst < 0.2;
        if !(is_told && is_right) {
            far.push(said);
        }
    }
    assert!(far.is_empty(), "{far:#?}");
}

#[test]
fn the_order_of_the_layers_is_seen() {
    let made = model([(block(Vec3::splat(-0.3), Vec3::splat(0.3)), grey(0.5))]);
    let prepared = prepare(&made);
    let request = three_quarters(prepared.bounds, 128, 128);
    let closet = Closet::new([]);
    let draw = |changes: &Changes| closet.draw((&made, &prepared), changes, &request).0;
    let (red, blue) = (tint([200, 30, 30]), tint([30, 30, 200]));
    let all = |settings: &Settings| (Mask::Everywhere, 1.0, settings.clone());
    let alone = [&red, &blue].map(|settings| draw(&first(settings.clone())));
    // The highest one hides the others, and is the colour of the part.
    let far = largest_difference(&draw(&over([all(&red), all(&blue)])), &alone[1]);
    assert!(far <= 1, "{far}");
    let far = largest_difference(&draw(&over([all(&blue), all(&red)])), &alone[0]);
    assert!(far <= 1, "{far}");
    // Half through, the lower one is seen too, and what it says alone stays.
    let half = |settings: &Settings| (Mask::Everywhere, 0.5, settings.clone());
    let polished = Settings {
        roughness: Some(Said::To(share(0.1))),
        ..Settings::default()
    };
    let one = draw(&over([all(&polished), half(&red), half(&blue)]));
    let other = draw(&over([all(&polished), half(&blue), half(&red)]));
    let middle = |picture: &Picture| pixel(picture, 64, 40);
    let ([r, _, b, _], [other_r, _, other_b, _]) = (middle(&one), middle(&other));
    assert!(b > r + 20 && other_r > other_b + 20, "{r} {b}");
    let rough = draw(&over([half(&red), half(&blue)]));
    assert!(largest_difference(&one, &rough) > 10);
    // One that is hidden is not there.
    let hidden = Settings {
        hidden: true,
        ..blue.clone()
    };
    assert!(draw(&over([all(&red), all(&hidden)])) == draw(&over([all(&red)])));
}

#[test]
fn a_layer_of_no_strength_changes_nothing() {
    let made = things();
    let prepared = prepare(&made);
    let request = three_quarters(prepared.bounds, 128, 128);
    let closet = Closet::new([]);
    let nothing = Mask::ALL.map(|mask| (mask, 0.0, tint([250, 10, 10])));
    let (picture, _) = closet.draw((&made, &prepared), &over(nothing), &request);
    assert!(picture == draw(&prepared, &request));
}

/// On every shape a texture that is worn is tried on, in place of the texture of the part.
#[test]
fn a_layer_has_a_texture_like_a_part_has() {
    // Of numbers that a layer keeps as they are: see `Pixels::into_colors`.
    const KEPT: [u8; 21] = [
        54, 57, 70, 80, 86, 91, 96, 108, 112, 115, 136, 144, 149, 154, 159, 166, 175, 190, 194,
        214, 235,
    ];
    let kept_bumps: Pixel = |x, y| {
        let near = |byte: u8| *KEPT.iter().min_by_key(|kept| kept.abs_diff(byte)).unwrap();
        let [r, g, b, _] = bumps(x, y);
        [near(r), near(g), near(b), 255]
    };
    let closet = Closet::new([
        ("corners.png", corners),
        ("bumps.png", kept_bumps),
        ("packed.png", packed),
    ]);
    let all = |length: Option<f32>| Settings {
        pattern: length.and_then(pattern),
        ..texture_of([
            (Role::Colour, "corners.png"),
            (Role::Normal, "bumps.png"),
            (Role::Packed, "packed.png"),
        ])
    };
    let with_uvs = || block(Vec3::new(-0.2, 0.0, -0.3), Vec3::new(0.4, 0.5, 0.3));
    let without = || {
        let mut shape = with_uvs();
        shape.uv_sets.clear();
        shape
    };
    let mirrored = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let turned = Mat4::from_rotation_y(0.5) * Mat4::from_scale(Vec3::new(1.4, 0.8, 1.0));
    // The card does not mix the normals of the two with the same precision, and it shows on half a
    // mirror. The smaller levels of the bumps, which a small pattern is read from, are not made of
    // the numbers that are kept. At most 483 pixels are above 4 with lavapipe, and 41 above 8.
    let is_near = |found: &Difference| found.above[2] <= 600 && found.above[3] <= 60;
    let mut far = Vec::new();
    for (name, shape, world, length) in [
        ("as it is", with_uvs(), Mat4::IDENTITY, None),
        ("with a length", with_uvs(), Mat4::IDENTITY, Some(0.8)),
        ("without coordinates", without(), Mat4::IDENTITY, Some(0.8)),
        ("without any length", without(), Mat4::IDENTITY, None),
        ("small", with_uvs(), Mat4::IDENTITY, Some(0.1)),
        ("mirrored", with_uvs(), mirrored, Some(0.8)),
        (
            "mirrored without coordinates",
            without(),
            mirrored,
            Some(0.8),
        ),
        ("stretched", with_uvs(), turned, Some(0.8)),
        (
            "stretched without coordinates",
            without(),
            turned,
            Some(0.8),
        ),
        (
            "round, without coordinates",
            Surface {
                uv_sets: Vec::new(),
                ..sphere(Vec3::Y * 0.3, 0.3)
            },
            Mat4::IDENTITY,
            Some(0.8),
        ),
    ] {
        let mut made = model([(shape, grey(0.4))]);
        made.parts[0].world = world;
        let request = three_quarters(prepare(&made).bounds, 320, 320);
        let worn = closet.worn(&made, &first(all(length)), &request);
        let plain = draw(&prepare(&made), &request);
        assert!(largest_difference(&worn, &plain) > 40, "{name}");
        let whole = (Mask::Everywhere, 1.0, all(length));
        // Hardly seen, but what is on the edges is drawn another way.
        let edges = (Mask::Edges, 0.001, tint([120; 3]));
        for (way, layers) in [
            ("alone", vec![whole.clone()]),
            ("with edges", vec![whole, edges]),
        ] {
            let layered = closet.worn(&made, &over(layers), &request);
            let difference = Difference::between(&layered, &worn).unwrap();
            println!("{name}, {way}: {difference}");
            if !is_near(&difference) {
                far.push(format!("{name}, {way}: {difference}"));
            }
        }
        // It would see a pattern that is laid a little otherwise.
        if let Some(length) = length {
            let longer = (Mask::Everywhere, 1.0, all(Some(length * 1.05)));
            let layered = closet.worn(&made, &over([longer]), &request);
            let difference = Difference::between(&layered, &worn).unwrap();
            println!("{name}, longer: {difference}");
            assert!(!is_near(&difference), "{name}: {difference}");
        }
    }
    assert!(far.is_empty(), "{far:#?}");
}

/// What a texture has no picture for stays what is under the layer: here its bumps and its metal.
#[test]
fn what_a_layer_does_not_say_is_what_is_under_it() {
    let closet = Closet::new([("wood.png", wood)]);
    let own = |color: Material| Material {
        normal_map: Some(map(0, Channel::Rgb)),
        roughness: 1.0,
        roughness_map: Some(map(1, Channel::Green)),
        metallic: 1.0,
        metallic_map: Some(map(1, Channel::Blue)),
        ..color
    };
    let made = |material: Material| {
        let mut made = model([(block(Vec3::splat(-0.3), Vec3::splat(0.3)), material)]);
        made.textures = vec![texture(64, bumps), texture(64, packed), texture(64, wood)];
        made
    };
    let wooden = own(Material {
        base_color: Vec3::ONE,
        base_color_map: Some(map(2, Channel::Rgb)),
        ..Material::default()
    });
    let under = made(own(grey(0.2)));
    let request = three_quarters(prepare(&under).bounds, 160, 160);
    let wanted = draw(&prepare(&made(wooden)), &request);
    let wood = texture_of([(Role::Colour, "wood.png")]);
    let layered = closet.worn(&under, &over([(Mask::Everywhere, 1.0, wood)]), &request);
    let far = Difference::between(&layered, &wanted).unwrap();
    assert!(far.largest <= 2, "{far}");
}

/// A layer covers what is there: it does not fill a hole. A glass takes its colour, as it takes the
/// one of a part, and light still goes through it.
#[test]
fn a_leaf_and_a_glass_stay_what_they_are_under_a_layer() {
    let closet = Closet::new([("wood.png", wood)]);
    let leaf = Material {
        base_color: Vec3::ONE,
        base_color_map: Some(map(0, Channel::Rgb)),
        opacity_map: Some(map(0, Channel::Alpha)),
        transparency: Transparency::Cutout(0.5),
        double_sided: true,
        ..Material::default()
    };
    let glass = Material {
        transmission: 0.9,
        roughness: 0.1,
        ..grey(0.8)
    };
    let pane = Material {
        opacity: 0.4,
        transparency: Transparency::Blend,
        double_sided: true,
        ..grey(0.6)
    };
    let shown = |material: Material| {
        let square = quad(Vec3::Y * 0.5, Vec3::X * 0.5, Vec3::Y * 0.5);
        let mut made = model([(square, material)]);
        made.textures = vec![texture(64, |x, y| {
            let (x, y) = (x as f32 - 31.5, y as f32 - 31.5);
            [40, 150, 50, if x.hypot(y) < 20.0 { 255 } else { 0 }]
        })];
        made
    };
    let mut request = Request::new(in_front(Vec3::Y * 0.5, 3.0), 128, 128);
    request.background = Background::Transparent;
    request.shadow = false;

    let made = shown(leaf);
    let before = draw(&prepare(&made), &request);
    for mask in Mask::ALL {
        let wooden = texture_of([(Role::Colour, "wood.png")]);
        let after = closet.worn(&made, &over([(mask, 1.0, wooden)]), &request);
        let mut moved = 0;
        let pixels = before.rgba.as_chunks::<4>().0.iter();
        for (a, b) in pixels.zip(after.rgba.as_chunks::<4>().0) {
            assert_eq!(a[3], b[3], "{mask:?}");
            moved += usize::from(a[3] == 255 && a[0].abs_diff(b[0]) > 20);
        }
        assert!(moved > 700 || mask != Mask::Everywhere, "{moved}");
    }
    let red = || tint([210, 60, 40]);
    for (name, material) in [("glass", glass), ("pane", pane)] {
        let made = shown(material);
        let layered = closet.worn(&made, &over([(Mask::Everywhere, 1.0, red())]), &request);
        let tinted = closet.worn(&made, &first(red()), &request);
        let far = largest_difference(&layered, &tinted);
        assert!(far <= 1, "{name}: {far}");
        let opacity = pixel(&layered, 64, 64)[3];
        assert!(opacity < 230, "{name}: {opacity}");
    }
}

#[test]
fn the_picture_of_a_layer_that_cannot_be_read_is_said() {
    let closet = Closet::new([("wood.png", wood)]);
    let made = model([(block(Vec3::ZERO, Vec3::ONE), grey(0.3))]);
    let prepared = prepare(&made);
    let request = three_quarters(prepared.bounds, 96, 96);
    let blue = (Mask::Everywhere, 0.5, tint([30, 60, 200]));
    let gone = texture_of([(Role::Colour, "wood.png"), (Role::Normal, "gone.png")]);
    let both = over([blue.clone(), (Mask::Everywhere, 1.0, gone)]);
    let (picture, dressed) = closet.draw((&made, &prepared), &both, &request);
    let [wrong] = &dressed.wrong[..] else {
        panic!("{dressed:?}");
    };
    assert_eq!(wrong.file.path(), "gone.png");
    // The other one is drawn.
    let (wanted, _) = closet.draw((&made, &prepared), &over([blue]), &request);
    assert!(picture == wanted && picture != draw(&prepared, &request));
}

/// Wear on the edges of its metal, dirt in the hollows of its seat, dust from above on all of it.
#[test]
fn the_layered_chair_looks_like_the_kept_picture() {
    let closet = Closet::new([("wood.png", wood), ("bumps.png", bumps)]);
    let (prepared, chair) = chair_and_model();
    let bare = Settings {
        metallic: Some(Said::To(share(1.0))),
        roughness: Some(Said::To(share(0.3))),
        ..tint([190, 188, 180])
    };
    let rust = Settings {
        pattern: pattern(0.05),
        roughness: Some(Said::To(share(0.9))),
        ..texture_of([(Role::Colour, "wood.png"), (Role::Normal, "bumps.png")])
    };
    let dust = Settings {
        roughness: Some(Said::To(share(1.0))),
        ..tint([200, 190, 170])
    };
    let mut changes = over([
        (Mask::FromAbove, 0.4, dust),
        (Mask::Hollows, 0.8, tint([30, 24, 18])),
    ]);
    // Over those of the whole model.
    let metal = layers(3, [(Mask::Patches, 0.9, rust), (Mask::Edges, 1.0, bare)]);
    changes.put_layers(Target::Material("painted_metal".to_owned()), metal);
    let request = three_quarters(prepared.bounds, 384, 384);
    let (picture, dressed) = closet.draw((&chair, &prepared), &changes, &request);
    assert_eq!((dressed.wrong, dressed.missing), (Vec::new(), Vec::new()));
    compare::assert_looks_like_the_kept("layered", &picture);
}

/// Fails for none of them.
#[test]
fn how_long_an_image_with_layers_takes() {
    let closet = Closet::new([("wood.png", wood), ("bumps.png", bumps)]);
    let (prepared, chair) = chair_and_model();
    let mut request = three_quarters(prepared.bounds, 1280, 800);
    let texture = || Settings {
        pattern: pattern(0.05),
        ..texture_of([(Role::Colour, "wood.png"), (Role::Normal, "bumps.png")])
    };
    let one = [(Mask::Everywhere, 0.5, texture())];
    let five = Mask::ALL.map(|mask| (mask, 0.5, texture()));
    let places = Places::of(&chair);
    with(&prepared, |renderer, scene| {
        let wardrobe = wardrobe(renderer, Limits::default());
        renderer.picture(scene, &request).unwrap();
        for (name, changes) in [
            ("no layer", Changes::default()),
            ("a layer", over(one)),
            ("five layers", over(five)),
        ] {
            let start = Instant::now();
            wardrobe.dress_whole(scene, &closet.folder, &places.looks(&changes));
            println!("{name}: ready in {:?}", start.elapsed());
            for _ in 0..3 {
                request.camera.yaw += 3.0;
                let start = Instant::now();
                renderer.picture(scene, &request).unwrap();
                println!("{name}: an image at 1280 x 800 in {:?}", start.elapsed());
            }
        }
    });
}
