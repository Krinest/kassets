//! The textures worn by the parts of a model, on small models and on the demo chair.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use glam::{Mat4, Vec2, Vec3};
use kassets_core::changes::{
    Changes, Length, Places, Said, Settings, Target, TextureFile, Tint, Worn,
};
use kassets_core::model::{Channel, Material, Surface, TextureSource, Transparency};
use kassets_core::{Folder, Limits, Model, Role};
use kassets_render::{Background, Dressed, Picture, Prepared, Request, Wardrobe};
use tempfile::TempDir;

use crate::compare::{self, Difference};
use crate::model::{
    chair_and_model, draw, grey, in_front, largest_difference, pixel, three_quarters,
};
use crate::parts::with;
use crate::shapes::{block, map, model, prepare, quad, texture};

type Pixel = fn(u32, u32) -> [u8; 4];

/// The bytes of a picture of 64 pixels.
fn png(pixel: Pixel) -> Vec<u8> {
    match texture(64, pixel).source {
        TextureSource::Embedded(bytes) => bytes,
        _ => unreachable!("it is made in memory"),
    }
}

/// An opened folder of textures.
struct Closet {
    home: TempDir,
    folder: Folder,
}

impl Closet {
    fn new<const N: usize>(files: [(&str, Pixel); N]) -> Self {
        let home = tempfile::tempdir().unwrap();
        for (name, pixel) in files {
            fs::write(home.path().join(name), png(pixel)).unwrap();
        }
        let folder = Folder::open(home.path()).unwrap();
        Self { home, folder }
    }

    /// The picture of a model with changes, once its textures are there.
    fn draw(
        &self,
        (made, prepared): (&Model, &Prepared),
        changes: &Changes,
        request: &Request,
    ) -> (Picture, Dressed) {
        let looks = Places::of(made).looks(changes);
        with(prepared, |renderer, scene| {
            let wardrobe = wardrobe(renderer, Limits::default());
            let dressed = wardrobe.dress_whole(scene, &self.folder, &looks);
            (renderer.picture(scene, request).unwrap(), dressed)
        })
    }

    /// The same, for a model whose textures all have to be there.
    fn worn(&self, made: &Model, changes: &Changes, request: &Request) -> Picture {
        let (picture, dressed) = self.draw((made, &prepare(made)), changes, request);
        assert_eq!(dressed.wrong, []);
        picture
    }
}

fn wardrobe(renderer: &kassets_render::Renderer, limits: Limits) -> Wardrobe {
    Wardrobe::new(&renderer.uploader(), limits, 0, || {}).unwrap()
}

fn texture_of<const N: usize>(files: [(Role, &str); N]) -> Settings {
    let files = files.map(|(role, file)| (role, TextureFile::inside(Path::new(file)).unwrap()));
    Settings {
        texture: Some(Said::To(Worn::new(BTreeMap::from(files)).unwrap())),
        ..Settings::default()
    }
}

fn pattern(metres: f32) -> Option<Said<Length>> {
    Some(Said::To(Length::new(metres).unwrap()))
}

/// Changes of the first part.
fn first(settings: Settings) -> Changes {
    of("thing", settings)
}

fn of(path: &str, settings: Settings) -> Changes {
    let mut changes = Changes::default();
    changes.put(Target::Object(path.to_owned()), settings);
    changes
}

/// Another colour in each corner, so that a picture turned or mirrored is seen.
fn corners(x: u32, y: u32) -> [u8; 4] {
    match (x < 32, y < 32) {
        (true, true) => [200, 60, 40, 255],
        (false, true) => [60, 170, 60, 255],
        (true, false) => [60, 80, 190, 255],
        (false, false) => [210, 200, 90, 255],
    }
}

/// Bumps that lean more to one side than to the other, and more to the top than to the bottom.
fn bumps(x: u32, y: u32) -> [u8; 4] {
    let wave = |at: u32, turns: f32| (at as f32 / 64.0 * std::f32::consts::TAU * turns).sin();
    let lean = |value: f32| (128.0 + value) as u8;
    [
        lean(35.0 + 40.0 * wave(x, 1.0)),
        lean(25.0 + 40.0 * wave(y, 1.0)),
        230,
        255,
    ]
}

/// Occlusion, roughness and metal, none of them flat.
fn packed(x: u32, y: u32) -> [u8; 4] {
    [
        120 + (x * 2) as u8,
        60 + (y * 2) as u8,
        if x < 32 { 0 } else { 255 },
        255,
    ]
}

fn wood(x: u32, _: u32) -> [u8; 4] {
    let line = [0, 26, 14, 40, 8, 30, 20, 4][x as usize / 4 % 8];
    [130 + line, 80 + line, 40 + line / 2, 255]
}

#[test]
fn a_part_wears_a_texture_and_nothing_else_does() {
    let closet = Closet::new([("corners.png", corners), ("bumps.png", bumps)]);
    let square = |x: f32| quad(Vec3::new(x, 0.5, 0.0), Vec3::X * 0.4, Vec3::Y * 0.4);
    let floor = block(Vec3::new(-2.0, -0.1, -1.0), Vec3::new(2.0, 0.0, 1.0));
    let made = model([
        (square(0.0), grey(0.5)),
        (square(0.9), grey(0.5)),
        (floor, grey(0.5)),
    ]);
    let side = 200;
    let request = Request::new(in_front(Vec3::new(0.0, 0.5, 0.0), 4.0), side, side);
    let prepared = prepare(&made);
    let before = draw(&prepared, &request);
    let changes = first(texture_of([
        (Role::Colour, "corners.png"),
        (Role::Normal, "bumps.png"),
    ]));
    let after = closet.worn(&made, &changes, &request);
    shown("square", &after);
    // The edges of the square, which is as high as it is wide.
    let half = 0.4 / (4.0 * 15_f32.to_radians().tan()) * 100.0;
    let (mut inside, mut moved) = (0, 0);
    for (x, y) in (0..side).flat_map(|y| (0..side).map(move |x| (x, y))) {
        let away = |at: u32| (at as f32 + 0.5 - 100.0).abs();
        let far = away(x).max(away(y));
        let is_same = pixel(&before, x, y) == pixel(&after, x, y);
        assert!(far < half + 1.0 || is_same, "at {x} {y}");
        inside += usize::from(far < half - 1.0);
        moved += usize::from(far < half - 1.0 && !is_same);
    }
    assert!(
        inside > 1000 && moved * 10 > inside * 9,
        "{moved} of {inside}"
    );
}

/// The mean distance between two places where a row of numbers goes from dark to light.
fn period(row: &[f32]) -> f32 {
    let low = row.iter().copied().fold(f32::INFINITY, f32::min);
    let high = row.iter().copied().fold(0.0, f32::max);
    let middle = (low + high) / 2.0;
    let crossing = |(at, pair): (usize, &[f32])| {
        let is_one = pair[0] < middle && pair[1] >= middle;
        is_one.then(|| at as f32 + (middle - pair[0]) / (pair[1] - pair[0]))
    };
    let places: Vec<f32> = row.windows(2).enumerate().filter_map(crossing).collect();
    let steps = places.len().checked_sub(1).filter(|steps| *steps > 0);
    let steps = steps.unwrap_or_else(|| panic!("no pattern: {places:?} in {row:?}"));
    (places[steps] - places[0]) / steps as f32
}

#[test]
fn a_pattern_of_a_metre_is_a_metre_long() {
    // Red says the left half, and green the upper one.
    let halves: Pixel = |x, y| {
        let half = |at| if at < 32 { 220 } else { 30 };
        [half(x), half(y), 30, 255]
    };
    let closet = Closet::new([("halves.png", halves)]);
    let square = |half: f32| quad(Vec3::ZERO, Vec3::X * half, Vec3::Y * half);
    let with_uvs = |change: fn(Vec2) -> Vec2| {
        let mut square = square(1.3);
        square.uv_sets[0] = square.uv_sets[0].iter().map(|uv| change(*uv)).collect();
        (square, 1.0)
    };
    let mut without = square(1.3);
    without.uv_sets.clear();
    // Two metres of the file are one of the model.
    let halved = (square(2.6), 0.5);
    let side = 300;
    let away = 5.5;
    let metre = side as f32 / 2.0 / (away * 15_f32.to_radians().tan());
    let mut far = Vec::new();
    for (name, (surface, size)) in [
        ("with coordinates", with_uvs(|uv| uv)),
        ("turned", with_uvs(|uv| Vec2::new(uv.y, -uv.x) * 3.0)),
        ("stretched", with_uvs(|uv| uv * Vec2::new(4.0, 1.0))),
        ("all at one point", with_uvs(|_| Vec2::splat(0.3))),
        ("without any", (without, 1.0)),
        ("made smaller", halved),
    ] {
        let mut made = model([(surface, grey(0.5))]);
        made.parts[0].world = Mat4::from_scale(Vec3::splat(size));
        let mut request = Request::new(in_front(Vec3::ZERO, away), side, side);
        request.shadow = false;
        for length in [1.0, 0.5] {
            let mut settings = texture_of([(Role::Colour, "halves.png")]);
            settings.pattern = pattern(length);
            let picture = closet.worn(&made, &first(settings), &request);
            // Within the square, whose edges are 1.3 m from the middle.
            let reach = (1.2 * metre) as u32;
            let seen = side / 2 - reach..side / 2 + reach;
            let (mut row, mut column) = (Vec::new(), Vec::new());
            for at in seen {
                row.push(pixel(&picture, at, side / 2 + 7));
                column.push(pixel(&picture, side / 2 + 7, at));
            }
            let across = if name == "turned" { [1, 0] } else { [0, 1] };
            for (line, channel) in [(row, across[0]), (column, across[1])] {
                let line: Vec<f32> = line.iter().map(|it| f32::from(it[channel])).collect();
                let (seen, wanted) = (period(&line), length * metre);
                if (seen - wanted).abs() >= 1.5 {
                    far.push(format!("{name}: {seen} pixels, not {wanted}"));
                }
            }
        }
    }
    assert!(far.is_empty(), "{far:#?}");
}

/// The same pictures as those of a material of its own, laid and lit the same way.
fn as_its_own(closet_files: [(&str, Pixel); 3], surface: Surface) -> Model {
    let own = Material {
        base_color: Vec3::ONE,
        base_color_map: Some(map(0, Channel::Rgb)),
        normal_map: Some(map(1, Channel::Rgb)),
        occlusion_map: Some(map(2, Channel::Red)),
        roughness: 1.0,
        roughness_map: Some(map(2, Channel::Green)),
        metallic: 1.0,
        metallic_map: Some(map(2, Channel::Blue)),
        ..Material::default()
    };
    let mut made = model([(surface, own)]);
    made.textures = closet_files.map(|(_, pixel)| texture(64, pixel)).into();
    made
}

/// A texture that is worn is seen as the one of a model is. That one is known to be right, bumps
/// included: so are those of a worn one, with the coordinates of the model or without them.
#[test]
fn a_worn_texture_is_seen_as_the_one_of_a_model() {
    let files: [(&str, Pixel); 3] = [
        ("corners.png", corners),
        ("bumps.png", bumps),
        ("packed.png", packed),
    ];
    let closet = Closet::new(files);
    let all = texture_of([
        (Role::Colour, "corners.png"),
        (Role::Normal, "bumps.png"),
        (Role::Packed, "packed.png"),
    ]);
    let (low, high) = (Vec3::new(-0.2, 0.0, -0.3), Vec3::new(0.4, 0.5, 0.3));
    // All are told at once: each run of these tests is long.
    let mut far = Vec::new();
    let mut near = |a: &Picture, b: &Picture, what: &str| {
        // Some pixels may be on the other side of an edge, or of a shadow.
        let difference = Difference::between(a, b).unwrap();
        if !difference.is_tolerated() {
            far.push(format!("{what}: {difference}"));
        }
    };

    let own = as_its_own(files, block(low, high));
    // From two corners, so that the six sides are seen but the lowest.
    let mut request = three_quarters(prepare(&own).bounds, 160, 160);
    for yaw in [request.camera.yaw, request.camera.yaw + 180.0] {
        request.camera.yaw = yaw;
        let wanted = draw(&prepare(&own), &request);
        let plain = model([(block(low, high), grey(0.4))]);
        assert!(largest_difference(&wanted, &draw(&prepare(&plain), &request)) > 40);
        let worn = closet.worn(&plain, &first(all.clone()), &request);
        near(&worn, &wanted, "with the coordinates of the model");

        // Without coordinates: what is seen on each side of a box, by hand, for a pattern of 25 cm.
        let mut laid = block(low, high);
        let sides = laid.positions.iter().zip(&laid.normals);
        let uvs = sides.map(|(at, out)| {
            let (right, up) = match out.round().to_array() {
                [1.0, _, _] => (Vec3::NEG_Z, Vec3::Y),
                [-1.0, _, _] => (Vec3::Z, Vec3::Y),
                [_, 1.0, _] => (Vec3::X, Vec3::NEG_Z),
                [_, -1.0, _] => (Vec3::X, Vec3::Z),
                [_, _, 1.0] => (Vec3::X, Vec3::Y),
                _ => (Vec3::NEG_X, Vec3::Y),
            };
            Vec2::new(at.dot(right), -at.dot(up)) / 0.25
        });
        laid.uv_sets = vec![uvs.collect()];
        let wanted = draw(&prepare(&as_its_own(files, laid)), &request);
        // The same box, by tools that have another height, another hand or another unit.
        let quarter = std::f32::consts::FRAC_PI_2;
        for (name, world) in [
            ("as it is", Mat4::IDENTITY),
            ("made with Z up", Mat4::from_rotation_x(-quarter)),
            ("made on its side", Mat4::from_rotation_z(quarter)),
            ("mirrored", Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0))),
            ("in centimetres", Mat4::from_scale(Vec3::splat(0.01))),
        ] {
            let back = world.inverse();
            let [a, b] = [low, high].map(|corner| back.transform_point3(corner));
            let mut shape = block(a.min(b), a.max(b));
            shape.uv_sets.clear();
            let mut plain = model([(shape, grey(0.4))]);
            plain.parts[0].world = world;
            let mut settings = all.clone();
            settings.pattern = pattern(0.25);
            let worn = closet.worn(&plain, &first(settings), &request);
            if name == "made with Z up" {
                let yaw = yaw as i32;
                shown(&format!("box-worn-{yaw}"), &worn);
                shown(&format!("box-wanted-{yaw}"), &wanted);
            }
            near(&worn, &wanted, name);
        }
    }
    assert!(far.is_empty(), "{far:#?}");
}

#[test]
fn what_a_texture_does_not_say_is_the_one_of_the_model() {
    let closet = Closet::new([("wood.png", wood), ("rough.png", packed)]);
    let shape = || block(Vec3::splat(-0.3), Vec3::splat(0.3));
    // Bumps leave with the colour they were made for. The roughness and the metal stay.
    let own = |color: Pixel, bumped: bool, rough: Channel| {
        let material = Material {
            base_color: Vec3::ONE,
            base_color_map: Some(map(0, Channel::Rgb)),
            normal_map: bumped.then(|| map(1, Channel::Rgb)),
            roughness: 1.0,
            roughness_map: Some(map(2, rough)),
            metallic: 0.8,
            metallic_map: Some(map(2, Channel::Blue)),
            ..Material::default()
        };
        let mut made = model([(shape(), material)]);
        made.textures = [color, bumps, packed]
            .map(|pixel| texture(64, pixel))
            .into();
        made
    };
    let made = own(corners, true, Channel::Green);
    let request = three_quarters(prepare(&made).bounds, 128, 128);
    let color = texture_of([(Role::Colour, "wood.png")]);
    let worn = closet.worn(&made, &first(color), &request);
    let wanted = draw(&prepare(&own(wood, false, Channel::Green)), &request);
    let far = Difference::between(&worn, &wanted).unwrap();
    assert!(far.largest <= 2, "{far}");
    // A picture of the roughness alone is read in its red.
    let both = texture_of([(Role::Colour, "wood.png"), (Role::Roughness, "rough.png")]);
    let worn = closet.worn(&made, &first(both), &request);
    let wanted = draw(&prepare(&own(wood, false, Channel::Red)), &request);
    let far = Difference::between(&worn, &wanted).unwrap();
    assert!(far.largest <= 2, "{far}");
}

#[test]
fn a_texture_given_back_leaves_nothing_behind() {
    let closet = Closet::new([("wood.png", wood), ("bumps.png", bumps)]);
    let (prepared, chair) = chair_and_model();
    let request = three_quarters(prepared.bounds, 200, 200);
    let places = Places::of(&chair);
    let mut settings = texture_of([(Role::Colour, "wood.png"), (Role::Normal, "bumps.png")]);
    settings.pattern = pattern(0.2);
    let mut changes = Changes::default();
    changes.put(Target::Model, settings);
    let (dressed, opened) = (places.looks(&changes), places.looks(&Changes::default()));
    with(&prepared, |renderer, scene| {
        let wardrobe = wardrobe(renderer, Limits::default());
        let folder = &closet.folder;
        let before = renderer.picture(scene, &request).unwrap();
        assert_eq!(wardrobe.dress(scene, folder, &opened), Dressed::default());
        assert!(renderer.picture(scene, &request).unwrap() == before);
        let mut worn = Vec::new();
        for _ in 0..2 {
            let done = wardrobe.dress_whole(scene, folder, &dressed);
            assert!(done.is_changed && done.wrong.is_empty(), "{done:?}");
            worn.push(renderer.picture(scene, &request).unwrap());
            // At once.
            let done = wardrobe.dress(scene, folder, &opened);
            assert!(done.is_changed && !done.is_waiting);
            assert!(renderer.picture(scene, &request).unwrap() == before);
        }
        assert!(largest_difference(&worn[0], &before) > 40);
        assert!(worn[0] == worn[1]);
    });
}

#[test]
fn a_leaf_keeps_its_shape_under_a_texture() {
    let closet = Closet::new([("wood.png", wood)]);
    let mut leaf = quad(Vec3::Y * 0.5, Vec3::X * 0.5, Vec3::Y * 0.5);
    // Bent up, as those of leaves are.
    leaf.normals = vec![Vec3::new(0.0, 0.9, 0.436).normalize(); 4];
    let green = Material {
        base_color: Vec3::ONE,
        base_color_map: Some(map(0, Channel::Rgb)),
        opacity_map: Some(map(0, Channel::Alpha)),
        transparency: Transparency::Cutout(0.5),
        double_sided: true,
        ..Material::default()
    };
    let mut made = model([(leaf, green)]);
    made.textures = vec![texture(64, |x, y| {
        let (x, y) = (x as f32 - 31.5, y as f32 - 31.5);
        let is_there = x.hypot(y * 0.6) < 18.0;
        [40, 150, 50, if is_there { 255 } else { 0 }]
    })];
    let mut request = three_quarters(prepare(&made).bounds, 160, 160);
    // Then the opacity of the picture is the leaf, and its shadow.
    request.background = Background::Transparent;
    let before = draw(&prepare(&made), &request);
    for length in [None, pattern(0.1), pattern(3.0)] {
        let mut settings = texture_of([(Role::Colour, "wood.png")]);
        settings.pattern = length;
        let after = closet.worn(&made, &first(settings), &request);
        shown(&format!("leaf-{}", length.is_some()), &after);
        let pairs = before.rgba.as_chunks::<4>().0.iter();
        let pairs = pairs.zip(after.rgba.as_chunks::<4>().0);
        let mut moved = 0;
        for (a, b) in pairs {
            assert_eq!(a[3], b[3]);
            moved += usize::from(a[3] == 255 && a[0].abs_diff(b[0]) > 20);
        }
        assert!(moved > 500, "{moved}");
    }
}

#[test]
fn a_texture_that_cannot_be_read_is_said() {
    let closet = Closet::new([("wood.png", wood)]);
    let place = |name: &str| closet.home.path().join(name);
    let whole = png(bumps);
    fs::write(place("cut.png"), &whole[..whole.len() / 2]).unwrap();
    fs::write(place("text.png"), "not a picture").unwrap();
    // The head of a PNG, with almost nothing behind it.
    let mut huge = Vec::new();
    let encoder = png::Encoder::new(&mut huge, 30_000, 30_000);
    let mut writer = encoder.write_header().unwrap();
    writer.write_chunk(png::chunk::IDAT, &[0; 8]).unwrap();
    drop(writer);
    fs::write(place("huge.png"), huge).unwrap();
    std::os::unix::fs::symlink("/dev/null", place("device.png")).unwrap();

    let made = model([(block(Vec3::ZERO, Vec3::ONE), grey(0.3))]);
    let prepared = prepare(&made);
    let request = three_quarters(prepared.bounds, 96, 96);
    let opened = draw(&prepared, &request);
    for (name, why) in [
        ("gone.png", "not found"),
        ("cut.png", ""),
        ("text.png", "it is not a PNG"),
        ("huge.png", "its 30000 x 30000 pixels are more than"),
        ("device.png", "outside the opened folder"),
    ] {
        // One that is right does not come without the other.
        let changes = first(texture_of([
            (Role::Colour, "wood.png"),
            (Role::Normal, name),
        ]));
        let (picture, dressed) = closet.draw((&made, &prepared), &changes, &request);
        let [wrong] = &dressed.wrong[..] else {
            panic!("{name}: {dressed:?}");
        };
        assert_eq!(wrong.file.path(), name);
        assert!(wrong.why.contains(why), "{name}: {}", wrong.why);
        assert!(picture == opened, "{name}");
    }

    let looks = |name| Places::of(&made).looks(&first(texture_of([(Role::Colour, name)])));
    with(&prepared, |renderer, scene| {
        // A file larger than what is allowed.
        let limits = Limits {
            file: 10,
            ..Limits::default()
        };
        let strict = wardrobe(renderer, limits);
        let dressed = strict.dress_whole(scene, &closet.folder, &looks("wood.png"));
        assert!(dressed.wrong[0].why.contains("more than the 10 allowed"));

        // One that has come since is worn, once the wardrobe is told to look.
        let wardrobe = wardrobe(renderer, Limits::default());
        let folder = &closet.folder;
        let late = looks("late.png");
        assert_eq!(wardrobe.dress_whole(scene, folder, &late).wrong.len(), 1);
        fs::write(place("late.png"), png(corners)).unwrap();
        assert_eq!(wardrobe.dress_whole(scene, folder, &late).wrong.len(), 1);
        wardrobe.look_again();
        let dressed = wardrobe.dress_whole(scene, folder, &late);
        assert!(dressed.is_changed && dressed.wrong.is_empty());
        let there = renderer.picture(scene, &request).unwrap();
        assert!(largest_difference(&there, &opened) > 40);
    });
}

/// From elsewhere on the disk too.
#[test]
fn a_tint_goes_over_the_texture() {
    let closet = Closet::new([]);
    let away = Closet::new([("wood.png", wood)]);
    let shape = || block(Vec3::splat(-0.3), Vec3::splat(0.3));
    let own = Material {
        base_color: Vec3::ONE,
        base_color_map: Some(map(0, Channel::Rgb)),
        ..Material::default()
    };
    let mut wooden = model([(shape(), own.clone())]);
    wooden.textures = vec![texture(64, wood)];
    // What it had before has another lightness.
    let mut dark = model([(shape(), own)]);
    dark.textures = vec![texture(64, |x, _| [10 + (x / 4) as u8, 12, 9, 255])];
    let tint = Settings {
        tint: Some(Said::To(Tint([170, 60, 40]))),
        ..Settings::default()
    };
    let request = three_quarters(prepare(&dark).bounds, 128, 128);
    let wanted = closet.worn(&wooden, &first(tint.clone()), &request);
    let file = fs::canonicalize(away.home.path().join("wood.png")).unwrap();
    let file = TextureFile::elsewhere(&file).unwrap();
    let both = Settings {
        texture: Worn::new([(Role::Colour, file)].into()).map(Said::To),
        ..tint
    };
    let worn = closet.worn(&dark, &first(both), &request);
    let far = Difference::between(&worn, &wanted).unwrap();
    assert!(far.largest <= 1, "{far}");
    assert!(largest_difference(&worn, &draw(&prepare(&wooden), &request)) > 20);
}

/// The wood goes along the legs, whichever way they go.
#[test]
fn the_dressed_chair_looks_like_the_kept_picture() {
    let closet = Closet::new([("wood.png", wood), ("bumps.png", bumps)]);
    let (prepared, chair) = chair_and_model();
    let mut wooden = texture_of([(Role::Colour, "wood.png")]);
    wooden.pattern = pattern(0.1);
    let mut changes = Changes::default();
    changes.put(Target::Material("painted_metal".to_owned()), wooden);
    let mut padded = texture_of([(Role::Normal, "bumps.png")]);
    padded.pattern = pattern(0.05);
    padded.tint = Some(Said::To(Tint([46, 94, 140])));
    changes.put(Target::Object("chair/frame/seat".to_owned()), padded);
    let request = three_quarters(prepared.bounds, 384, 384);
    let (picture, dressed) = closet.draw((&chair, &prepared), &changes, &request);
    assert_eq!(dressed.wrong, []);
    shown("dressed", &picture);
    compare::assert_looks_like_the_kept("dressed", &picture);
}

/// For one run only: the picture in the log.
fn shown(name: &str, picture: &Picture) {
    use std::io::Write;
    let hex: String = picture
        .png()
        .unwrap()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let mut text = String::new();
    for (index, line) in hex.as_bytes().chunks(8000).enumerate() {
        text += &format!(
            "PICTURE {name} {index} {}\n",
            std::str::from_utf8(line).unwrap()
        );
    }
    std::io::stderr().lock().write_all(text.as_bytes()).unwrap();
}
