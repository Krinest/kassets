//! A model in one picture and one material: its three sets of coordinates, and its pictures painted
//! from its materials at their metres. See docs/one-picture.md.

use std::collections::{BTreeMap, HashSet};
use std::io::Cursor;

use kassets_core::distances::Distances;
use kassets_core::export::one::{self, Drawn, SETS};
use kassets_core::export::painting::{self, Painted, Run};
use kassets_core::glam::{Affine2, DVec2, Mat4, Vec2, Vec3};
use kassets_core::layout::{Asked, Island, Layout, Picture, Signed, Signs, Texels};
use kassets_core::model::{
    Channel, Map, Material, Mesh, Part, Surface, Texture, TextureSource, Transparency, Wrap,
};
use kassets_core::{Limits, Model};

/// A square of `side` metres flat on the ground, laid in metres from `from` as a script lays it.
fn square(from: Vec2, side: f32, material: Option<usize>) -> Surface {
    let corners = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y].map(|it| from + it * side);
    Surface {
        material,
        positions: corners.map(|it| it.extend(0.0)).to_vec(),
        normals: vec![Vec3::Z; 4],
        uv_sets: vec![corners.to_vec()],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        ..Surface::default()
    }
}

fn model(surfaces: Vec<Surface>, materials: Vec<Material>, textures: Vec<Texture>) -> Model {
    Model {
        parts: vec![Part {
            name: "part".into(),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(0),
            volume: None,
        }],
        meshes: vec![Mesh {
            name: String::new(),
            surfaces,
        }],
        materials,
        textures,
        ..Model::default()
    }
}

/// A material whose colour is the picture `texture`, which goes once every `pattern` metres.
fn textured(name: &str, texture: usize, pattern: f32) -> Material {
    Material {
        name: name.into(),
        base_color: Vec3::ONE,
        base_color_map: Some(Map {
            texture,
            channel: Channel::Rgb,
            uv_set: 0,
            uv_transform: Affine2::from_scale(Vec2::splat(1.0 / pattern)),
            wrap: [Wrap::Repeat; 2],
        }),
        ..Material::default()
    }
}

fn plain(name: &str, colour: Vec3) -> Material {
    Material {
        name: name.into(),
        base_color: colour,
        ..Material::default()
    }
}

fn picture(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 3]) -> Texture {
    let made = image::RgbImage::from_fn(width, height, |x, y| image::Rgb(pixel(x, y)));
    embedded(image::DynamicImage::from(made))
}

/// The same, with an alpha.
fn see_through(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Texture {
    let made = image::RgbaImage::from_fn(width, height, |x, y| image::Rgba(pixel(x, y)));
    embedded(image::DynamicImage::from(made))
}

fn embedded(made: image::DynamicImage) -> Texture {
    let mut bytes = Vec::new();
    made.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap();
    Texture {
        name: "picture".into(),
        source: TextureSource::Embedded(bytes.into()),
        found: None,
    }
}

fn asked(density: u32) -> Asked {
    Asked {
        density,
        distances: None,
    }
}

fn paint(model: &Model, density: u32, numbers: &BTreeMap<String, f32>) -> (Picture, Painted) {
    let picture = Picture::of(model, asked(density), &Signs::new());
    let runs = [Run {
        model,
        islands: 0..picture.islands.len(),
        numbers,
        signs: &Signs::new(),
    }];
    let painted = painting::paint(&runs, &picture, &Limits::default(), &|| true);
    (picture, painted.unwrap_or_else(|why| panic!("{why}")))
}

/// The colour of a texel, without its opacity.
fn rgb([red, green, blue, _]: [u8; 4]) -> [u8; 3] {
    [red, green, blue]
}

fn layout(picture: &Picture) -> &Layout {
    picture
        .layout
        .as_ref()
        .unwrap_or_else(|why| panic!("{why}"))
}

/// Each texel of the rectangle where an island lies, with its middle in texels of its metres.
fn texels_of(layout: &Layout, island: usize) -> Vec<(usize, DVec2)> {
    let place = &layout.places[island];
    let mut found = Vec::new();
    for y in place.at[1]..place.at[1] + place.size[1] {
        for x in place.at[0]..place.at[0] + place.size[0] {
            let moved = DVec2::new(place.moved[0] as f64, place.moved[1] as f64);
            let metres = DVec2::new(f64::from(x) + 0.5, f64::from(y) + 0.5) - moved;
            found.push((y as usize * layout.width as usize + x as usize, metres));
        }
    }
    found
}

#[test]
fn the_sets_are_the_picture_the_distances_the_metres() {
    // Two squares that share a side, the second folded up on it, its metres going back over the
    // first: the distances cut them apart, and the two corners of the fold are written twice.
    let side = 0.5;
    let mut surface = square(Vec2::ZERO, side, Some(0));
    surface
        .positions
        .extend([Vec3::new(side, 0.0, side), Vec3::new(side, side, side)]);
    surface.normals.extend([Vec3::NEG_X; 2]);
    surface.uv_sets[0].extend([Vec2::new(0.0, 0.0), Vec2::new(0.0, side)]);
    surface.triangles.extend([[1, 4, 5], [1, 5, 2]]);
    let model = model(vec![surface], vec![plain("paint", Vec3::ONE)], Vec::new());
    let picture = Picture::of(&model, asked(64), &Signs::new());
    let laid = layout(&picture);
    let distances = Distances::of(&[&model], asked(64), &|| true).unwrap();
    let setting = &distances.settings[0];
    let written = one::in_picture(&model, &picture, laid, setting);

    assert_eq!(written.parts[0].mesh, setting.parts[0]);
    assert_eq!(written.meshes.len(), setting.meshes.len());
    let source = &model.meshes[0].surfaces[0];
    let made = &written.meshes[0].surfaces[0];
    assert_eq!(made.uv_sets.len(), SETS);
    for set in &made.uv_sets {
        assert_eq!(set.len(), made.positions.len());
    }
    let size = DVec2::new(laid.width.into(), laid.height.into());
    let place = &laid.places[0];
    let corners = &setting.meshes[0].corners[0];
    let mut points = HashSet::new();
    for (t, (before, after)) in source.triangles.iter().zip(&made.triangles).enumerate() {
        for rank in 0..3 {
            let (old, new) = (before[rank] as usize, after[rank] as usize);
            let metres = source.uv_sets[0][old];
            assert_eq!(made.positions[new], source.positions[old]);
            assert_eq!(made.uv_sets[0][new], (place.of(metres) / size).as_vec2());
            assert_eq!(made.uv_sets[1][new], corners[t].unwrap()[rank]);
            assert_eq!(made.uv_sets[2][new], metres);
            points.insert((old, made.uv_sets[1][new].to_array().map(f32::to_bits)));
        }
    }
    // A point for each place a corner has in the distances, and no more.
    assert_eq!(made.positions.len(), points.len());
    assert_eq!(made.positions.len(), source.positions.len() + 2);
}

#[test]
fn a_picture_is_read_at_the_level_of_its_texels() {
    // 4096 pixels by metre: at 256 texels by metre, each texel holds 16 x 16 of them, and is their
    // mean, as light. A white square of 4 x 4 at the corner of each 16 x 16: a sixteenth of the light,
    // where the four pixels around the middle of a texel, read alone, are black.
    let dots = picture(256, 256, |x, y| {
        [if x % 16 < 4 && y % 16 < 4 { 255 } else { 0 }; 3]
    });
    let model = model(
        vec![square(Vec2::ZERO, 1.0, Some(0))],
        vec![textured("dots", 0, 256.0 / 4096.0)],
        vec![dots],
    );
    let (picture, painted) = paint(&model, 256, &BTreeMap::new());
    for (at, metres) in texels_of(layout(&picture), 0) {
        let colour = rgb(painted.colour[at]);
        assert!(
            colour.iter().all(|&it| it.abs_diff(71) <= 1),
            "{colour:?} at {metres:?}"
        );
    }
}

#[test]
fn a_plain_material_stays_itself_from_afar() {
    let red = Vec3::new(0.8, 0.05, 0.05);
    let stripes = picture(16, 16, |x, _| [0, 0, if x < 8 { 40 } else { 220 }]);
    let model = model(
        vec![
            square(Vec2::ZERO, 2.0, Some(0)),
            square(Vec2::new(5.0, 5.0), 0.3, Some(1)),
        ],
        vec![textured("blue", 0, 0.25), plain("red", red)],
        vec![stripes],
    );
    let (picture, painted) = paint(&model, 32, &BTreeMap::new());
    let laid = layout(&picture);
    let place = &laid.places[1];
    // Its block and its margin are its colour, on blocks of four: a card that reads a texel for each
    // four on a side reads its colour alone there.
    assert_eq!(place.size, [12, 12]);
    assert_eq!(place.at.map(|it| it % 4), [0, 0]);
    let colour = rgb(painted.colour[texels_of(laid, 1)[0].0]);
    assert!(colour[0] > 200 && colour[2] < 80, "{colour:?}");
    for (at, _) in texels_of(laid, 1) {
        assert_eq!(rgb(painted.colour[at]), colour);
    }
    // Its triangles lie in the middle block of the four.
    let surface = &model.meshes[0].surfaces[1];
    for metres in &surface.uv_sets[0] {
        let texel = place.of(*metres);
        for axis in 0..2 {
            let low = f64::from(place.at[axis] + 4);
            assert!(
                (low..=low + 4.0).contains(&texel[axis]),
                "{texel:?} in {place:?}"
            );
        }
    }
}

/// The alpha of the picture at a level, as a card makes it: each texel the mean of those under it.
/// Its width, and its texels.
fn alpha_at_level(painted: &Painted, level: u32) -> (usize, Vec<f64>) {
    let side = 1_usize << level;
    let (width, height) = (painted.width as usize, painted.height as usize);
    assert!(width >= side && height >= side);
    let (wide, tall) = (width / side, height / side);
    let mut found = vec![0.0; wide * tall];
    for y in 0..tall {
        for x in 0..wide {
            let mut sum = 0.0;
            for dy in 0..side {
                for dx in 0..side {
                    let at = (y * side + dy) * width + x * side + dx;
                    sum += f64::from(painted.colour[at][3]);
                }
            }
            found[y * wide + x] = sum / (side * side) as f64;
        }
    }
    (wide, found)
}

/// What a card reads at a level, between the four nearest texels, at a place in texels of the picture.
fn read_at_level(level: (usize, &[f64]), texel: DVec2, at_level: u32) -> f64 {
    let (wide, texels) = level;
    let tall = texels.len() / wide;
    let place = texel / f64::from(1_u32 << at_level) - DVec2::splat(0.5);
    let (left, top) = (place.x.floor(), place.y.floor());
    let (across, down) = (place.x - left, place.y - top);
    let at = |x: f64, y: f64| {
        let x = (x as i64).clamp(0, wide as i64 - 1) as usize;
        let y = (y as i64).clamp(0, tall as i64 - 1) as usize;
        texels[y * wide + x]
    };
    let upper = at(left, top) * (1.0 - across) + at(left + 1.0, top) * across;
    let lower = at(left, top + 1.0) * (1.0 - across) + at(left + 1.0, top + 1.0) * across;
    upper * (1.0 - down) + lower * down
}

#[test]
fn a_plain_material_and_glass_keep_their_alpha_from_afar() {
    // A blue with a picture, a plain red, and glass whose colour is a picture, a quarter opaque. Each
    // keeps its own alpha on its texels and its margin, where a card reads it from afar, and in what is
    // filled near it: a plain one is not seen through, and glass is not made whole.
    let stripes = picture(16, 16, |x, _| [0, 0, if x < 8 { 40 } else { 220 }]);
    let glass = Material {
        transparency: Transparency::Blend,
        opacity: 0.25,
        ..textured("glass", 0, 0.25)
    };
    let red = plain("red", Vec3::new(0.8, 0.05, 0.05));
    let model = model(
        vec![
            square(Vec2::ZERO, 2.0, Some(0)),
            square(Vec2::new(5.0, 5.0), 0.3, Some(1)),
            square(Vec2::new(9.0, 0.0), 1.0, Some(2)),
        ],
        vec![textured("blue", 0, 0.25), red, glass],
        vec![stripes],
    );
    let (picture, painted) = paint(&model, 16, &BTreeMap::new());
    assert!(painted.has_alpha);
    assert_eq!(painted.drawn, [Drawn::Opaque, Drawn::SeenThrough]);
    let laid = layout(&picture);
    let alphas = [255, 255, 64];
    let islands: Vec<Vec<usize>> = (0..3)
        .map(|island| {
            texels_of(laid, island)
                .into_iter()
                .map(|(at, _)| at)
                .collect()
        })
        .collect();
    for (island, alpha) in islands.iter().zip(alphas) {
        for &at in island {
            assert_eq!(painted.colour[at][3], alpha, "{:?}", painted.colour[at]);
        }
    }
    // A card that reads a texel for each two or four on a side reads its alpha alone at its corners.
    for level in 1..=2 {
        let (wide, texels) = alpha_at_level(&painted, level);
        for (island, alpha) in alphas.iter().enumerate() {
            let place = &laid.places[island];
            for metres in &model.meshes[0].surfaces[island].uv_sets[0] {
                let read = read_at_level((wide, texels.as_slice()), place.of(*metres), level);
                assert!(
                    (read - f64::from(*alpha)).abs() < 0.5,
                    "island {island} at level {level}: {read}"
                );
            }
        }
    }
    // What is much nearer one island than the others is filled with its alpha.
    let width = laid.width as usize;
    let painted_at: HashSet<usize> = islands.iter().flatten().copied().collect();
    let nearest = |at: usize, island: &[usize]| {
        let (x, y) = ((at % width) as f64, (at / width) as f64);
        let far = island.iter().map(|&it| {
            let (to_x, to_y) = ((it % width) as f64, (it / width) as f64);
            (to_x - x).hypot(to_y - y)
        });
        far.fold(f64::INFINITY, f64::min)
    };
    let mut found = [[0_usize; 2]; 3];
    for at in (0..painted.colour.len()).filter(|at| !painted_at.contains(at)) {
        let far: Vec<f64> = islands.iter().map(|it| nearest(at, it)).collect();
        let near =
            (0..3).find(|&one| (0..3).all(|other| other == one || far[other] > 3.0 * far[one]));
        let Some(near) = near else {
            continue;
        };
        found[near][0] += usize::from(painted.colour[at][3] == alphas[near]);
        found[near][1] += 1;
    }
    // The plain block may lie with little around it: the glass, and one of the others, have some.
    assert!(
        found[2][1] > 0 && found[0][1] + found[1][1] > 0,
        "{found:?}"
    );
    for [same, near] in found {
        assert!(same * 10 >= near * 9, "{found:?}");
    }
}

#[test]
fn a_cut_out_keeps_its_threshold_from_afar() {
    // A leaf of 8 x 8 pixels, laid pixel for pixel, its alpha a ramp: what a card reads of it from
    // afar is cut out where its own picture, read so, would be.
    let leaf = see_through(8, 8, |x, y| [40, 160, 40, (x * 32 + y * 4) as u8]);
    let mut material = textured("leaf", 0, 0.125);
    material.transparency = Transparency::Cutout(0.5);
    material.opacity_map = material.base_color_map.clone().map(|map| Map {
        channel: Channel::Alpha,
        ..map
    });
    let model = model(
        vec![square(Vec2::ZERO, 1.0, Some(0))],
        vec![material],
        vec![leaf],
    );
    let (picture, painted) = paint(&model, 64, &BTreeMap::new());
    assert!(painted.has_alpha);
    assert_eq!(painted.drawn, [Drawn::CutOut(0.5)]);
    let laid = layout(&picture);
    let place = &laid.places[0];
    // Its texels and its margin are the pixels of their metres.
    for (at, metres) in texels_of(laid, 0) {
        let [x, y] = [metres.x, metres.y].map(|it| it.floor().rem_euclid(8.0) as u32);
        assert_eq!(
            painted.colour[at][3],
            (x * 32 + y * 4) as u8,
            "at {metres:?}"
        );
    }
    // At each level, the share of what is kept is that of the picture of the leaf.
    let alpha: Vec<f64> = (0..64)
        .map(|at| f64::from((at % 8) * 32 + (at / 8) * 4))
        .collect();
    let kept = |texels: &mut dyn Iterator<Item = f64>| {
        let (mut kept, mut all) = (0, 0);
        for texel in texels {
            kept += usize::from(texel >= 127.5);
            all += 1;
        }
        kept as f64 / all as f64
    };
    for level in 1..=3_u32 {
        let side = 1_usize << level;
        let of_leaf = (0..8 / side).flat_map(|y| (0..8 / side).map(move |x| (x, y)));
        let mut of_leaf = of_leaf.map(|(x, y)| {
            let under = (0..side).flat_map(|dy| (0..side).map(move |dx| (dx, dy)));
            let sum: f64 = under
                .map(|(dx, dy)| alpha[(y * side + dy) * 8 + x * side + dx])
                .sum();
            sum / (side * side) as f64
        });
        let (wide, texels) = alpha_at_level(&painted, level);
        let [x0, y0] = place.at.map(|it| (it as usize).div_ceil(side));
        let [x1, y1] = [0, 1].map(|axis| (place.at[axis] + place.size[axis]) as usize / side);
        let inside = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y)));
        let mut of_picture = inside.map(|(x, y)| texels[y * wide + x]);
        assert_eq!(kept(&mut of_picture), kept(&mut of_leaf), "level {level}");
    }
}

#[test]
fn the_margin_is_the_material_at_its_metres() {
    // One pixel for each texel, each another: a texel of the margin is the one of its metres.
    let ramp = picture(64, 64, |x, y| [x as u8 * 4, y as u8 * 4, 100]);
    let model = model(
        vec![square(Vec2::splat(0.25), 0.5, Some(0))],
        vec![textured("ramp", 0, 1.0)],
        vec![ramp],
    );
    let (picture, painted) = paint(&model, 64, &BTreeMap::new());
    let laid = layout(&picture);
    let (mut margin, mut inside) = (0, 0);
    for (at, metres) in texels_of(laid, 0) {
        let [x, y] = [metres.x, metres.y].map(|it| it.floor() as i64);
        let is_margin = !(16..48).contains(&x) || !(16..48).contains(&y);
        let wanted = [x, y].map(|it| (it.rem_euclid(64) * 4) as u8);
        let colour = rgb(painted.colour[at]);
        assert!(
            colour[0].abs_diff(wanted[0]) <= 1,
            "{colour:?} at {metres:?}"
        );
        assert!(
            colour[1].abs_diff(wanted[1]) <= 1,
            "{colour:?} at {metres:?}"
        );
        if is_margin {
            margin += 1;
        } else {
            inside += 1;
        }
    }
    assert_eq!(inside, 32 * 32);
    assert!(margin >= 4 * 4 * 32, "{margin}");
}

#[test]
fn what_no_island_has_is_filled_from_the_nearest() {
    // Two islands of one colour each, far apart: what is near one of them, and much farther from the
    // other, is its colour, and not a colour of the whole picture.
    let (red, blue) = ([220, 30, 30], [30, 30, 220]);
    let model = model(
        vec![
            square(Vec2::ZERO, 0.5, Some(0)),
            square(Vec2::new(3.0, 0.0), 0.5, Some(1)),
        ],
        vec![textured("red", 0, 1.0), textured("blue", 1, 1.0)],
        vec![picture(1, 1, |_, _| red), picture(1, 1, |_, _| blue)],
    );
    let (picture, painted) = paint(&model, 64, &BTreeMap::new());
    let laid = layout(&picture);
    let width = laid.width as usize;
    let islands: [Vec<usize>; 2] = [0, 1].map(|island| {
        let texels = texels_of(laid, island).into_iter();
        texels.map(|(at, _)| at).collect()
    });
    for (island, colour) in islands.iter().zip([red, blue]) {
        assert!(island.iter().all(|&at| rgb(painted.colour[at]) == colour));
    }
    let painted_at: HashSet<usize> = islands.iter().flatten().copied().collect();
    let all = painted.colour.len();
    assert!(painted_at.len() < all, "nothing is left to fill");
    let nearest = |at: usize, island: &[usize]| {
        let (x, y) = ((at % width) as f64, (at / width) as f64);
        let far = island.iter().map(|&it| {
            let (to_x, to_y) = ((it % width) as f64, (it / width) as f64);
            (to_x - x).hypot(to_y - y)
        });
        far.fold(f64::INFINITY, f64::min)
    };
    // Of the texels much nearer one island than the other, those of its colour, and all of them.
    let mut found = [[0_usize; 2]; 2];
    for at in (0..all).filter(|at| !painted_at.contains(at)) {
        let [to_red, to_blue] =
            [&islands[0], &islands[1]].map(|island| nearest(at, island.as_slice()));
        let (near, colour) = if to_blue > 3.0 * to_red {
            (0, red)
        } else if to_red > 3.0 * to_blue {
            (1, blue)
        } else {
            continue;
        };
        found[near][0] += usize::from(rgb(painted.colour[at]) == colour);
        found[near][1] += 1;
        assert_eq!(painted.normals[at], [128, 128, 255]);
    }
    for [same, near] in found {
        assert!(near > 0 && same * 10 >= near * 9, "{found:?}");
    }
}

#[test]
fn a_picture_too_large_halves_its_density() {
    // A board of 20 metres: 10,240 texels at 512 by metre, 5,120 at 256.
    let mut board = square(Vec2::ZERO, 1.0, Some(0));
    for spot in &mut board.uv_sets[0] {
        spot.x *= 20.0;
    }
    let stripes = picture(4, 4, |x, _| [x as u8 * 60; 3]);
    let model = model(vec![board], vec![textured("oak", 0, 1.0)], vec![stripes]);
    let picture = Picture::of(&model, asked(512), &Signs::new());
    assert_eq!(picture.asked.density, 256);
    assert_eq!(picture.halved_from, Some(512));
    assert!(layout(&picture).width <= 8192);
    assert_eq!(
        picture.halved("board").as_deref(),
        Some("board: painted at 256 texels by metre, not 512: 8,192 is the most on a side")
    );
    let fits = Picture::of(&model, asked(256), &Signs::new());
    assert_eq!(fits.halved_from, None);
    assert_eq!(fits.halved("board"), None);
    assert_eq!(fits.layout, picture.layout);
}

/// The same within these limits, whatever it gives.
fn paint_within(
    model: &Model,
    density: u32,
    limits: &Limits,
) -> (Picture, Result<Painted, String>) {
    let picture = Picture::of(model, asked(density), &Signs::new());
    let numbers = BTreeMap::new();
    let runs = [Run {
        model,
        islands: 0..picture.islands.len(),
        numbers: &numbers,
        signs: &Signs::new(),
    }];
    let painted = painting::paint(&runs, &picture, limits, &|| true);
    (picture, painted)
}

/// Squares of a tenth of a metre side by side, each of its own material, whose colour is its picture,
/// once every `pattern` metres.
fn side_by_side(textures: Vec<Texture>, pattern: f32) -> Model {
    let surfaces = (0..textures.len()).map(|at| square(Vec2::new(at as f32, 0.0), 0.1, Some(at)));
    let materials = (0..textures.len()).map(|at| textured(&format!("m{at}"), at, pattern));
    model(surfaces.collect(), materials.collect(), textures)
}

#[test]
fn pictures_read_at_their_first_level_are_painted_within_the_memory() {
    // Read pixel for pixel: 1024 pixels for 2 metres, at 512 texels by metre. Five of them hold 20 MiB
    // as they are decoded, which the memory allows.
    let colours = [
        [200, 40, 40],
        [40, 200, 40],
        [40, 40, 200],
        [200, 200, 40],
        [40, 200, 200],
    ];
    let textures = colours.map(|colour| picture(1024, 1024, |_, _| colour));
    let model = side_by_side(Vec::from(textures), 2.0);
    let limits = Limits {
        memory: 100 << 20,
        ..Limits::default()
    };
    let (picture, painted) = paint_within(&model, 512, &limits);
    let painted = painted.unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(painted.lost, Vec::<String>::new());
    for (island, colour) in colours.iter().enumerate() {
        for (at, _) in texels_of(layout(&picture), island) {
            assert_eq!(rgb(painted.colour[at]), *colour, "island {island}");
        }
    }
}

#[test]
fn a_picture_of_8192_pixels_is_painted() {
    let grey = image::GrayImage::from_pixel(8192, 8192, image::Luma([90]));
    let mut bytes = Vec::new();
    grey.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap();
    let texture = Texture {
        name: "large.png".into(),
        source: TextureSource::Embedded(bytes.into()),
        found: None,
    };
    let model = side_by_side(vec![texture], 16.0);
    let (picture, painted) = paint_within(&model, 512, &Limits::default());
    let painted = painted.unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(painted.lost, Vec::<String>::new());
    for (at, _) in texels_of(layout(&picture), 0) {
        assert_eq!(rgb(painted.colour[at]), [90; 3]);
    }
}

#[test]
fn a_picture_that_does_not_fit_refuses_the_export() {
    let mut large = picture(2048, 2048, |x, _| [x as u8, 100, 100]);
    large.name = "large.png".into();
    let model = side_by_side(vec![large], 4.0);
    let limits = Limits {
        memory: 8 << 20,
        ..Limits::default()
    };
    let (_, painted) = paint_within(&model, 512, &limits);
    let why = painted.expect_err("it is refused");
    assert!(why.contains("\"large.png\""), "{why}");

    // One that is missing is said, and the rest is painted.
    let missing = Texture {
        name: "gone.png".into(),
        source: TextureSource::Missing("gone.png".into()),
        found: None,
    };
    let model = side_by_side(vec![missing], 4.0);
    let (_, painted) = paint_within(&model, 512, &limits);
    let painted = painted.unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(painted.lost.len(), 1, "{:?}", painted.lost);
    assert!(
        painted.lost[0].contains("\"gone.png\""),
        "{:?}",
        painted.lost
    );
}

/// The light of a byte of a colour.
fn light(byte: u8) -> f64 {
    let value = f64::from(byte) / 255.0;
    match value {
        value if value <= 0.04045 => value / 12.92,
        value => ((value + 0.055) / 1.055).powf(2.4),
    }
}

/// The byte of a light.
fn srgb(light: f64) -> u8 {
    let value = match light {
        light if light <= 0.003_130_8 => light * 12.92,
        light => 1.055 * light.powf(1.0 / 2.4) - 0.055,
    };
    (value * 255.0).round() as u8
}

/// A sign in a picture halved to fit: each texel is the mean, in light, of the pixels it holds, each
/// over what is under it. An image taller than wide is read no coarser, and what is clear in it gives
/// nothing of the colour it hides.
#[test]
fn a_halved_sign_is_the_mean_of_its_pixels() {
    // A board of 1,000 metres: 16,000 texels at 16 by metre, 8,000 at 8.
    let mut board = square(Vec2::ZERO, 1.0, Some(0));
    for spot in &mut board.uv_sets[0] {
        spot.x *= 1000.0;
    }
    let mut sign = square(Vec2::new(0.0, 2.0), 0.1, Some(2));
    sign.uv_sets
        .push([Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y].to_vec());
    // Each pixel of its own colour, and in the lower half every other one clear, hiding green.
    let [wide, high] = [8, 16];
    let pixel = |x: u32, y: u32| match (y >= 8, x % 2) {
        (true, 1) => [0, 255, 0, 0],
        _ => [(x * 30 + 10) as u8, (y * 15 + 5) as u8, 100, 255],
    };
    let stripes = picture(4, 4, |x, _| [x as u8 * 60; 3]);
    let number = Material {
        name: "number".into(),
        base_color: Vec3::ONE,
        base_color_map: Some(Map {
            texture: 1,
            channel: Channel::Rgb,
            uv_set: 1,
            uv_transform: Affine2::IDENTITY,
            wrap: [Wrap::Clamp; 2],
        }),
        ..Material::default()
    };
    let materials = vec![
        textured("oak", 0, 1.0),
        plain("pine", Vec3::splat(0.5)),
        number,
    ];
    let model = model(
        vec![board, sign],
        materials,
        vec![stripes, see_through(wide, high, pixel)],
    );
    let signed = Signed {
        image: "number.png".into(),
        pixels: [wide, high],
        under: Some(1),
    };
    let signs = Signs::from([(2, signed)]);
    let picture = Picture::of(&model, asked(16), &signs);
    assert_eq!(picture.halved_from, Some(16));
    let numbers = BTreeMap::new();
    let runs = [Run {
        model: &model,
        islands: 0..picture.islands.len(),
        numbers: &numbers,
        signs: &signs,
    }];
    let painted = painting::paint(&runs, &picture, &Limits::default(), &|| true);
    let painted = painted.unwrap_or_else(|why| panic!("{why}"));
    let laid = layout(&picture);
    let is_signed = |it: &Island| matches!(it.texels, Texels::ByPixel(_));
    let at = picture.islands.iter().position(is_signed);
    let moved = laid.places[at.unwrap()].moved;
    // The pine, as it is painted.
    let under = light(srgb(0.5));
    for y in 0..high / 2 {
        for x in 0..wide / 2 {
            let mut sum = [0.0; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let [red, green, blue, alpha] = pixel(x * 2 + dx, y * 2 + dy);
                let alpha = f64::from(alpha) / 255.0;
                for (sum, byte) in sum.iter_mut().zip([red, green, blue]) {
                    *sum += light(byte) * alpha + under * (1.0 - alpha);
                }
            }
            let wanted = sum.map(|it| srgb(it / 4.0));
            let row = (moved[1] + i64::from(y)) as usize;
            let texel = row * laid.width as usize + (moved[0] + i64::from(x)) as usize;
            let colour = rgb(painted.colour[texel]);
            for (has, wants) in colour.iter().zip(wanted) {
                assert!(
                    has.abs_diff(wants) <= 1,
                    "{x}, {y}: {colour:?}, not {wanted:?}"
                );
            }
        }
    }
}
