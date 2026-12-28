//! A model in one picture and one material: its three sets of coordinates, and its pictures painted
//! from its materials at their metres. See docs/one-picture.md.

use std::collections::{BTreeMap, HashSet};
use std::io::Cursor;

use kassets_core::distances::Distances;
use kassets_core::export::one::{self, SETS};
use kassets_core::export::painting::{self, Painted, Run};
use kassets_core::glam::{Affine2, DVec2, Mat4, Vec2, Vec3};
use kassets_core::layout::{Asked, Layout, Picture};
use kassets_core::model::{
    Channel, Map, Material, Mesh, Part, Surface, Texture, TextureSource, Wrap,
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
    let mut bytes = Vec::new();
    made.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap();
    Texture {
        name: "picture".into(),
        source: TextureSource::Embedded(bytes),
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
    let picture = Picture::of(model, asked(density));
    let runs = [Run {
        model,
        islands: 0..picture.islands.len(),
    }];
    let painted = painting::paint(&runs, &picture, numbers, &Limits::default(), &|| true);
    (picture, painted.unwrap_or_else(|why| panic!("{why}")))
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
    let picture = Picture::of(&model, asked(64));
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
    // Squares of one pixel, black and white, 4096 of them by metre: at 256 texels by metre, each
    // texel holds 16 x 16 of them, and is their mean, as light.
    let checks = picture(256, 256, |x, y| [if (x + y) % 2 == 0 { 0 } else { 255 }; 3]);
    let model = model(
        vec![square(Vec2::ZERO, 1.0, Some(0))],
        vec![textured("checks", 0, 256.0 / 4096.0)],
        vec![checks],
    );
    let (picture, painted) = paint(&model, 256, &BTreeMap::new());
    let grey = painted.colour[texels_of(layout(&picture), 0)[0].0];
    for (at, _) in texels_of(layout(&picture), 0) {
        let colour = painted.colour[at];
        assert!(
            colour.iter().all(|&it| it.abs_diff(188) <= 1),
            "{colour:?}, {grey:?}"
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
    let colour = painted.colour[texels_of(laid, 1)[0].0];
    assert!(colour[0] > 200 && colour[2] < 80, "{colour:?}");
    for (at, _) in texels_of(laid, 1) {
        assert_eq!(painted.colour[at], colour);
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
        let colour = painted.colour[at];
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
    let model = model(
        vec![
            square(Vec2::ZERO, 0.1, Some(0)),
            square(Vec2::new(3.0, 0.0), 0.1, Some(1)),
        ],
        vec![
            plain("red", Vec3::new(0.9, 0.1, 0.1)),
            plain("blue", Vec3::new(0.1, 0.1, 0.9)),
        ],
        Vec::new(),
    );
    let (picture, painted) = paint(&model, 64, &BTreeMap::new());
    let laid = layout(&picture);
    let painted_at: HashSet<usize> = (0..2)
        .flat_map(|island| texels_of(laid, island))
        .map(|(at, _)| at)
        .collect();
    let all = painted.colour.len();
    assert!(painted_at.len() < all, "nothing is left to fill");
    let (mut low, mut high) = ([255_u8; 3], [0_u8; 3]);
    for &at in &painted_at {
        for channel in 0..3 {
            low[channel] = low[channel].min(painted.colour[at][channel]);
            high[channel] = high[channel].max(painted.colour[at][channel]);
        }
    }
    for at in (0..all).filter(|at| !painted_at.contains(at)) {
        let colour = painted.colour[at];
        for channel in 0..3 {
            assert!(
                (low[channel]..=high[channel]).contains(&colour[channel]),
                "{colour:?}"
            );
        }
        assert_eq!(painted.normals[at], [128, 128, 255]);
        assert_eq!(
            painted.orm[at],
            painted.orm[*painted_at.iter().next().unwrap()]
        );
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
    let picture = Picture::of(&model, asked(512));
    assert_eq!(picture.asked.density, 256);
    assert_eq!(picture.halved_from, Some(512));
    assert!(layout(&picture).width <= 8192);
    assert_eq!(
        picture.halved("board").as_deref(),
        Some("board: painted at 256 texels by metre, not 512: 8192 is the most on a side")
    );
    let fits = Picture::of(&model, asked(256));
    assert_eq!(fits.halved_from, None);
    assert_eq!(fits.halved("board"), None);
    assert_eq!(fits.layout, picture.layout);
}
