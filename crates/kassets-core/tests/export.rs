//! A model with its changes, written as a GLB and read again.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use image::codecs::png::PngEncoder;
use image::{DynamicImage, ExtendedColorType, ImageEncoder, ImageFormat};
use kassets_core::changes::{
    Changes, Layer, LayerId, Layers, Length, Mask, Places, Said, Settings, Share, Target,
    TextureFile, Tint, Worn,
};
use kassets_core::export::{Seen, as_seen};
use kassets_core::glam::{Affine2, Mat3, Mat4, Vec2, Vec3, Vec4};
use kassets_core::glb::{self, Options};
use kassets_core::model::{
    Channel, Map, Material, Mesh, Part, Surface, Texture, TextureSource, Transparency, Wrap,
};
use kassets_core::solids::{Budget, Detail, cuboid};
use kassets_core::{Folder, Limits, Model, Role, fbx, read_model};
use tempfile::TempDir;

// ---------------------------------------------------------------- what is made by hand

fn png(width: u32, height: u32, color: ExtendedColorType, pixels: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(pixels, width, height, color)
        .unwrap();
    bytes
}

/// 16 x 16 pixels.
fn picture(pixel: impl Fn(u8, u8) -> [u8; 4]) -> Vec<u8> {
    let pixels: Vec<u8> = (0..=255).flat_map(|at| pixel(at % 16, at / 16)).collect();
    png(16, 16, ExtendedColorType::Rgba8, &pixels)
}

fn wood(x: u8, y: u8) -> [u8; 4] {
    [90 + x * 8, 60 + x * 5, 30 + y * 3, 255]
}

fn green(x: u8, y: u8) -> [u8; 4] {
    [20 + x, 90 + y * 9, 40 + x * 2, 255]
}

fn packed(x: u8, y: u8) -> [u8; 4] {
    [200, 80 + x * 4, y * 16, 255]
}

/// The head of a PNG of this side, with almost nothing behind it.
fn huge(side: u32) -> Vec<u8> {
    let mut bytes = png(1, 1, ExtendedColorType::Rgb8, &[0; 3]);
    bytes[16..20].copy_from_slice(&side.to_be_bytes());
    bytes[20..24].copy_from_slice(&side.to_be_bytes());
    let mut sum = !0_u32;
    for byte in &bytes[12..29] {
        sum ^= u32::from(*byte);
        for _ in 0..8 {
            sum = (sum >> 1) ^ (0xEDB8_8320 & (0_u32.wrapping_sub(sum & 1)));
        }
    }
    bytes[29..33].copy_from_slice(&(!sum).to_be_bytes());
    bytes
}

fn texture(name: &str, bytes: Vec<u8>) -> Texture {
    Texture {
        name: name.to_owned(),
        source: TextureSource::Embedded(bytes.into()),
        found: None,
    }
}

fn map(texture: usize, channel: Channel) -> Option<Map> {
    Some(Map {
        texture,
        channel,
        uv_set: 0,
        uv_transform: Affine2::IDENTITY,
        wrap: [Wrap::Repeat; 2],
    })
}

/// A square of a metre whose picture is upright on it.
fn square(material: Option<usize>) -> Surface {
    let corners = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
    Surface {
        material,
        positions: corners.map(|corner| corner.extend(0.0)).to_vec(),
        normals: vec![Vec3::Z; 4],
        tangents: Vec::new(),
        uv_sets: vec![corners.map(|c| Vec2::new(c.x, 1.0 - c.y)).to_vec()],
        colours: Vec::new(),
        triangles: vec![[0, 1, 2], [0, 2, 3]],
    }
}

/// Of the meshes of [`chair`].
const WOODEN: usize = 0;
const BOTH: usize = 1;

/// `chair` (nothing) holds `seat` (wood) and `frame` (wood and metal), which holds two `leg`
/// (wood). The wood has a green picture, and a picture for its roughness and its metal.
fn chair() -> Model {
    let mut model = Model {
        meshes: vec![
            Mesh {
                name: "wooden".into(),
                surfaces: vec![square(Some(0))],
            },
            Mesh {
                name: "both".into(),
                surfaces: vec![square(Some(0)), square(Some(1))],
            },
        ],
        materials: vec![
            Material {
                name: "Wood".into(),
                base_color: Vec3::ONE,
                base_color_map: map(0, Channel::Rgb),
                roughness: 0.9,
                roughness_map: map(1, Channel::Green),
                metallic: 1.0,
                metallic_map: map(1, Channel::Blue),
                ..Material::default()
            },
            Material {
                name: "Metal".into(),
                metallic: 1.0,
                ..Material::default()
            },
        ],
        textures: vec![
            texture("green", picture(green)),
            texture("packed", picture(packed)),
        ],
        ..Model::default()
    };
    for (name, rank, parent, mesh) in [
        ("chair", 1, None, None),
        ("seat", 1, Some(0), Some(WOODEN)),
        ("frame", 1, Some(0), Some(BOTH)),
        ("leg", 1, Some(2), Some(WOODEN)),
        ("leg", 2, Some(2), Some(WOODEN)),
    ] {
        add(&mut model, name, rank, parent, mesh);
    }
    model
}

/// Each part is a metre beside the one that holds it.
fn add(model: &mut Model, name: &str, rank: usize, parent: Option<usize>, mesh: Option<usize>) {
    let local = Mat4::from_translation(Vec3::X);
    model.parts.push(Part {
        name: name.to_owned(),
        rank,
        parent,
        local,
        world: parent.map_or(local, |parent| model.parts[parent].world * local),
        mesh,
        volume: None,
    });
}

// ---------------------------------------------------------------- the changes

fn object(path: &str) -> Target {
    Target::Object(path.to_owned())
}

fn material(key: &str) -> Target {
    Target::Material(key.to_owned())
}

fn changes<const N: usize>(said: [(Target, Settings); N]) -> Changes {
    let mut changes = Changes::default();
    for (target, settings) in said {
        changes.put(target, settings);
    }
    changes
}

fn tint(color: [u8; 3]) -> Settings {
    Settings {
        tint: Some(Said::To(Tint(color))),
        ..Settings::default()
    }
}

fn hidden() -> Settings {
    Settings {
        hidden: true,
        ..Settings::default()
    }
}

fn share(value: f32) -> Option<Said<Share>> {
    Share::new(value).map(Said::To)
}

fn length(metres: f32) -> Option<Said<Length>> {
    Length::new(metres).map(Said::To)
}

fn worn<const N: usize>(files: [(Role, &str); N]) -> Settings {
    let files = files.map(|(role, file)| (role, TextureFile::inside(Path::new(file)).unwrap()));
    Settings {
        texture: Worn::new(BTreeMap::from(files)).map(Said::To),
        ..Settings::default()
    }
}

/// An opened folder of textures.
struct Closet {
    home: TempDir,
    folder: Folder,
}

impl Closet {
    fn new() -> Self {
        let home = TempDir::new().unwrap();
        fs::create_dir(home.path().join("textures")).unwrap();
        for (name, bytes) in [
            ("oak_color.png", picture(wood)),
            ("oak_arm.png", picture(packed)),
            ("oak_normal.png", picture(|x, _| [120 + x, 128, 250, 255])),
        ] {
            fs::write(home.path().join("textures").join(name), bytes).unwrap();
        }
        let folder = Folder::open(home.path()).unwrap();
        Self { home, folder }
    }

    fn seen(&self, model: &Model, changes: &Changes) -> Seen {
        let looks = Places::of(model).looks(changes);
        assert_eq!(looks.waiting(), []);
        as_seen(model, &looks, &self.folder, &Limits::default()).unwrap()
    }

    /// The model that is read from the file it is exported to, and the bytes of that file. Nothing
    /// may be lost.
    fn exported(&self, model: &Model, changes: &Changes) -> (Model, Vec<u8>) {
        let seen = self.seen(model, changes);
        assert_eq!(seen.lost, [] as [String; 0]);
        written(&seen.model)
    }
}

fn written(model: &Model) -> (Model, Vec<u8>) {
    let home = TempDir::new().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let path = folder.root().join("model.glb");
    let written = glb::write(model, &path, &Options::default()).unwrap();
    assert_eq!(written.lost, [] as [String; 0]);
    let reading = read_model(&folder, &path, &Limits::default()).unwrap();
    assert_eq!(reading.findings, []);
    (reading.model, fs::read(&path).unwrap())
}

// ---------------------------------------------------------------- what is looked at

fn paths(model: &Model) -> Vec<String> {
    (0..model.parts.len())
        .map(|part| model.part_path(part))
        .collect()
}

fn part(model: &Model, path: &str) -> Part {
    let part = model.part_at(path);
    let part = part.unwrap_or_else(|| panic!("no {path} in {:?}", paths(model)));
    model.parts[part].clone()
}

/// The surfaces of a part.
fn surfaces<'a>(model: &'a Model, path: &str) -> &'a [Surface] {
    &model.meshes[part(model, path).mesh.unwrap()].surfaces
}

/// The material of the first surface of a part.
fn first<'a>(model: &'a Model, path: &str) -> &'a Material {
    &model.materials[surfaces(model, path)[0].material.unwrap()]
}

fn pixels(model: &Model, map: &Option<Map>) -> DynamicImage {
    let texture = &model.textures[map.as_ref().expect("there is a picture").texture];
    let bytes = match &texture.source {
        TextureSource::Embedded(bytes) => bytes.to_vec(),
        TextureSource::File(path) => fs::read(path).unwrap(),
        TextureSource::Missing(name) => panic!("{name} is missing"),
    };
    image::load_from_memory(&bytes).unwrap()
}

/// Where the picture of the colour is read at each corner of a surface, with its place.
fn laid(model: &Model, surface: &Surface) -> Vec<(Vec3, Vec2)> {
    let own = &model.materials[surface.material.unwrap()];
    let map = own.base_color_map.as_ref().unwrap();
    let uvs = &surface.uv_sets[map.uv_set];
    let corners = surface.triangles.iter().flatten();
    let corner = |&index: &u32| {
        let at = index as usize;
        let uv = map.uv_transform.transform_point2(uvs[at]);
        (surface.positions[at], uv)
    };
    corners.map(corner).collect()
}

// ---------------------------------------------------------------- the scenarios

#[test]
fn an_export_wears_the_textures_of_its_variant() {
    let closet = Closet::new();
    let chair = chair();
    let oak = worn([
        (Role::Colour, "textures/oak_color.png"),
        (Role::Normal, "textures/oak_normal.png"),
        (Role::Packed, "textures/oak_arm.png"),
    ]);
    let (again, bytes) = closet.exported(&chair, &changes([(object("chair/frame"), oak)]));
    assert_eq!(paths(&again), paths(&chair));

    let is = |map: &Option<Map>, wanted: fn(u8, u8) -> [u8; 4]| {
        let wanted = image::load_from_memory(&picture(wanted)).unwrap();
        assert_eq!(pixels(&again, map).to_rgba8(), wanted.to_rgba8());
    };
    for path in ["chair/frame", "chair/frame/leg", "chair/frame/leg#2"] {
        let own = first(&again, path);
        assert_eq!(own.base_color, Vec3::ONE);
        is(&own.base_color_map, wood);
        is(&own.normal_map, |x, _| [120 + x, 128, 250, 255]);
        is(&own.occlusion_map, packed);
        assert_eq!((own.roughness, own.metallic), (1.0, 1.0));
        assert_eq!(own.roughness_map.as_ref().unwrap().channel, Channel::Green);
        is(&own.roughness_map, packed);
        assert_eq!(own.metallic_map.as_ref().unwrap().channel, Channel::Blue);
        is(&own.metallic_map, packed);
    }
    let seat = first(&again, "chair/seat");
    is(&seat.base_color_map, green);
    assert_eq!((seat.roughness, &seat.normal_map), (0.9, &None));

    // Nothing says where the project is, nor what is in it.
    let said = String::from_utf8_lossy(&bytes);
    let home = closet.home.path().file_name().unwrap().to_str().unwrap();
    for private in [home, "textures/oak", ".png"] {
        assert!(!said.contains(private), "{private}");
    }
}

/// The formula of `docs/changes.md`, as it is written there.
fn formula(picture: &DynamicImage, tint: [u8; 3], with_opacity: bool) -> Vec<[f64; 3]> {
    let light = |byte: u8| {
        let value = f64::from(byte) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    let shown = |light: f64| {
        let value = if light <= 0.003_130_8 {
            light * 12.92
        } else {
            1.055 * light.powf(1.0 / 2.4) - 0.055
        };
        value * 255.0
    };
    let picture = picture.to_rgba8();
    let lights: Vec<(f64, f64)> = picture
        .pixels()
        .map(|pixel| {
            let [r, g, b, a] = pixel.0;
            let there = if with_opacity { f64::from(a) } else { 1.0 };
            let light = 0.2126 * light(r) + 0.7152 * light(g) + 0.0722 * light(b);
            (light, there)
        })
        .collect();
    let whole: f64 = lights.iter().map(|(_, there)| there).sum();
    let mean = lights
        .iter()
        .map(|(light, there)| light * there)
        .sum::<f64>()
        / whole;
    let tinted = |(own, _): &(f64, f64)| tint.map(|c| shown((light(c) * own / mean).min(1.0)));
    lights.iter().map(tinted).collect()
}

#[track_caller]
fn same_as_the_formula(found: &DynamicImage, wanted: &[[f64; 3]]) {
    let found = found.to_rgba8();
    assert_eq!(found.pixels().len(), wanted.len());
    for (at, (pixel, wanted)) in found.pixels().zip(wanted).enumerate() {
        for (channel, wanted) in wanted.iter().enumerate() {
            let far = (f64::from(pixel.0[channel]) - wanted).abs();
            assert!(far <= 1.0, "pixel {at}: {pixel:?}, not {wanted:?}");
        }
    }
}

#[test]
fn a_tint_over_a_picture_is_a_new_picture() {
    let closet = Closet::new();
    let mut chair = chair();
    // What the material multiplied its picture by is gone.
    chair.materials[0].base_color = Vec3::new(0.2, 0.4, 0.1);
    let opened = image::load_from_memory(&picture(green)).unwrap();
    // The second is light enough to be cut at white.
    for color in [[150, 40, 30], [250, 240, 200]] {
        let changes = changes([(material("Wood"), tint(color))]);
        let (again, _) = closet.exported(&chair, &changes);
        let own = first(&again, "chair/seat");
        assert_eq!(own.base_color, Vec3::ONE);
        let found = pixels(&again, &own.base_color_map);
        same_as_the_formula(&found, &formula(&opened, color, false));
        // It is made once for all who wear it, and the one of before is not there any more.
        assert_eq!(again.textures.len(), 2);
        assert_eq!(again.materials.len(), 2);
    }

    // Under a texture, the picture is the one of that texture.
    let settings = Settings {
        texture: worn([(Role::Colour, "textures/oak_color.png")]).texture,
        ..tint([40, 70, 160])
    };
    let (again, _) = closet.exported(&chair, &changes([(object("chair/seat"), settings)]));
    let oak = image::load_from_memory(&picture(wood)).unwrap();
    let found = pixels(&again, &first(&again, "chair/seat").base_color_map);
    same_as_the_formula(&found, &formula(&oak, [40, 70, 160], false));

    // Without a picture, the tint is the colour.
    let changes = changes([(material("Metal"), tint([40, 70, 160]))]);
    let (again, _) = closet.exported(&chair, &changes);
    let metal = surfaces(&again, "chair/frame")[1].material.unwrap();
    let metal = &again.materials[metal];
    assert_eq!(metal.base_color_map, None);
    let wanted = Tint([40, 70, 160]).linear();
    assert!(metal.base_color.abs_diff_eq(wanted, 1e-6));
}

#[test]
fn a_tint_leaves_the_holes_of_a_picture() {
    let closet = Closet::new();
    let mut leaf = chair();
    let holed = |x: u8, y: u8| {
        let [r, g, b, _] = green(x, y);
        // What is not there is white, and does not count.
        if x < 6 {
            [255, 255, 255, 0]
        } else {
            [r, g, b, 255]
        }
    };
    leaf.textures[0] = texture("leaf", picture(holed));
    leaf.materials[0].opacity_map = map(0, Channel::Alpha);
    leaf.materials[0].transparency = Transparency::Cutout(0.5);
    let changes = changes([(material("Wood"), tint([150, 40, 30]))]);
    let (again, _) = closet.exported(&leaf, &changes);
    let own = first(&again, "chair/seat");
    assert_eq!(own.transparency, Transparency::Cutout(0.5));
    let opened = image::load_from_memory(&picture(holed)).unwrap();
    let found = pixels(&again, &own.base_color_map);
    same_as_the_formula(&found, &formula(&opened, [150, 40, 30], true));
    let holes = |picture: DynamicImage| -> Vec<u8> {
        picture
            .to_rgba8()
            .pixels()
            .map(|pixel| pixel.0[3])
            .collect()
    };
    assert_eq!(holes(found), holes(opened));
}

/// Where the opacity of a leaf is cannot be said apart from its colour: its shape comes first.
#[test]
fn a_leaf_keeps_its_shape_in_an_export() {
    let closet = Closet::new();
    let mut leaf = chair();
    let holed = |x: u8, y: u8| [40, 150, 50, if x + y < 12 { 255 } else { 0 }];
    leaf.textures[0] = texture("leaf", picture(holed));
    leaf.materials[0].opacity_map = map(0, Channel::Alpha);
    leaf.materials[0].transparency = Transparency::Cutout(0.5);
    let mut oak = worn([(Role::Colour, "textures/oak_color.png")]);
    let shape = |model: &Model| {
        let own = first(model, "chair/seat");
        let found = pixels(model, &own.opacity_map).to_rgba8();
        assert!(own.opacity_map.as_ref().unwrap().uv_set == 0);
        for (x, y, pixel) in found.enumerate_pixels() {
            let [r, g, b, _] = wood(x as u8, y as u8);
            assert_eq!(pixel.0, [r, g, b, holed(x as u8, y as u8)[3]]);
        }
    };
    let (again, _) = closet.exported(&leaf, &changes([(object("chair/seat"), oak.clone())]));
    shape(&again);
    // With a length of its own, the texture follows the holes, and it is said.
    oak.pattern = length(0.1);
    let seen = closet.seen(&leaf, &changes([(object("chair/seat"), oak)]));
    let [said] = &seen.lost[..] else {
        panic!("{:?}", seen.lost);
    };
    assert!(
        said.contains("\"Wood\"") && said.contains("holes"),
        "{said}"
    );
    shape(&written(&seen.model).0);
}

#[test]
fn a_hidden_part_is_not_exported() {
    let closet = Closet::new();
    let chair = chair();
    let (again, _) = closet.exported(&chair, &changes([(object("chair/frame"), hidden())]));
    assert_eq!(paths(&again), ["chair", "chair/seat"]);
    // Its material was worn by nothing else.
    assert_eq!(again.materials.len(), 1);

    let (again, _) = closet.exported(&chair, &changes([(object("chair/frame/leg"), hidden())]));
    // The other one is the first of its name now.
    let left = ["chair", "chair/seat", "chair/frame", "chair/frame/leg"];
    assert_eq!(paths(&again), left);

    // A part whose materials are hidden still holds what is under it, in its place.
    let of_frame = |material: &str| Target::MaterialOf {
        object: "chair/frame".into(),
        material: material.into(),
    };
    let only = changes([(of_frame("Wood"), hidden())]);
    let (again, _) = closet.exported(&chair, &only);
    assert_eq!(surfaces(&again, "chair/frame").len(), 1);
    let both = changes([(of_frame("Wood"), hidden()), (of_frame("Metal"), hidden())]);
    let (again, _) = closet.exported(&chair, &both);
    assert_eq!(paths(&again), paths(&chair));
    assert_eq!(part(&again, "chair/frame").mesh, None);
    let leg = part(&again, "chair/frame/leg").world;
    assert_eq!(leg, part(&chair, "chair/frame/leg").world);

    // With nothing left in it, it goes away, and so does what held only that.
    let all = changes([(material("Wood"), hidden()), (material("Metal"), hidden())]);
    assert_eq!(closet.seen(&chair, &all).model.parts.len(), 0);
}

#[test]
fn layers_are_said_and_not_written() {
    let closet = Closet::new();
    let chair = chair();
    let layer = |id, name: &str, settings| Layer {
        id: LayerId::new(id).unwrap(),
        name: name.into(),
        strength: Share::new(0.5).unwrap(),
        mask: Mask::Everywhere,
        settings,
    };
    let mut dusty = Changes::default();
    let list = vec![
        layer(1, "Dust", tint([200, 200, 190])),
        // It changes nothing.
        layer(2, "Nothing", Settings::default()),
        layer(3, "Off", hidden()),
    ];
    let layers = Layers {
        list,
        ..Layers::default()
    };
    dusty.put_layers(object("chair/frame"), layers);
    let seen = closet.seen(&chair, &dusty);
    let [said] = &seen.lost[..] else {
        panic!("{:?}", seen.lost);
    };
    assert!(
        said.contains("\"Dust\"") && said.contains("3 parts"),
        "{said}"
    );
    let (again, bytes) = written(&seen.model);
    let (plain, without) = closet.exported(&chair, &Changes::default());
    assert_eq!(paths(&again), paths(&plain));
    assert_eq!(bytes, without);

    // One on a part that is hidden is not missed.
    dusty.put(object("chair/frame"), hidden());
    assert_eq!(closet.seen(&chair, &dusty).lost, [] as [String; 0]);
}

#[test]
fn an_empty_point_is_in_the_file() {
    let closet = Closet::new();
    let mut chair = chair();
    add(&mut chair, "hand", 1, Some(1), None);
    let (again, bytes) = closet.exported(&chair, &Changes::default());
    let hand = part(&again, "chair/seat/hand");
    assert_eq!(hand.mesh, None);
    assert_eq!(hand.world, Mat4::from_translation(Vec3::X * 3.0));

    // It is hidden with what holds it.
    let (again, _) = closet.exported(&chair, &changes([(object("chair/seat"), hidden())]));
    assert_eq!(again.part_at("chair/seat"), None);

    // In a file of another tool, such an object may be a bone or a camera: it is no part.
    let at = bytes.windows(7).position(|it| it == b"Kassets").unwrap();
    let mut other = bytes;
    other[at..at + 7].copy_from_slice(b"Another");
    let path = closet.folder.root().join("other.glb");
    fs::write(&path, other).unwrap();
    let reading = read_model(&closet.folder, &path, &Limits::default()).unwrap();
    assert_eq!(reading.model.part_at("chair/seat/hand"), None);
    assert!(reading.model.part_at("chair/seat").is_some());
}

// ---------------------------------------------------------------- the materials

#[test]
fn a_material_worn_in_two_ways_is_two_materials() {
    let closet = Closet::new();
    let chair = chair();
    let names = |changes: &Changes| -> BTreeMap<String, String> {
        let (again, bytes) = closet.exported(&chair, changes);
        assert!(closet.exported(&chair, changes).1 == bytes);
        let worn: BTreeSet<_> = (0..again.materials.len())
            .map(|at| again.material_key(at))
            .collect();
        assert_eq!(worn.len(), again.materials.len());
        let wooden = [
            "chair/seat",
            "chair/frame",
            "chair/frame/leg",
            "chair/frame/leg#2",
        ];
        let name = |path: &str| (path.to_owned(), first(&again, path).name.clone());
        wooden.map(name).into()
    };
    let is = |found: BTreeMap<String, String>, wanted: [&str; 4]| {
        let paths = [
            "chair/seat",
            "chair/frame",
            "chair/frame/leg",
            "chair/frame/leg#2",
        ];
        for (path, wanted) in paths.into_iter().zip(wanted) {
            assert_eq!(found[path], wanted, "{path}");
        }
    };
    let red = || tint([160, 30, 30]);
    let blue = || tint([30, 30, 160]);
    // One look is one material, which keeps its name.
    is(names(&changes([(material("Wood"), red())])), ["Wood"; 4]);
    // The part that stands out says it, and equal ones stay one.
    let one = changes([(object("chair/seat"), red())]);
    is(names(&one), ["Wood - seat", "Wood", "Wood", "Wood"]);
    let legs = changes([
        (object("chair/frame/leg"), red()),
        (object("chair/frame/leg#2"), red()),
    ]);
    is(names(&legs), ["Wood", "Wood", "Wood - leg", "Wood - leg"]);
    let apart = changes([
        (material("Wood"), blue()),
        (object("chair/frame/leg"), red()),
        (object("chair/frame/leg#2"), tint([30, 160, 30])),
    ]);
    is(
        names(&apart),
        ["Wood", "Wood", "Wood - leg", "Wood - leg 2"],
    );
    // Another colour gives the same names.
    let other = changes([(object("chair/seat"), blue())]);
    is(names(&other), ["Wood - seat", "Wood", "Wood", "Wood"]);
}

#[test]
fn a_number_takes_the_place_of_its_picture() {
    let closet = Closet::new();
    let chair = chair();
    let rough = Settings {
        roughness: share(0.25),
        ..Settings::default()
    };
    let (again, _) = closet.exported(&chair, &changes([(material("Wood"), rough.clone())]));
    let own = first(&again, "chair/seat");
    let roughness = pixels(&again, &own.roughness_map).to_rgb8();
    assert_eq!(own.roughness, 0.25);
    assert!(roughness.pixels().all(|pixel| pixel.0[1] == 255));
    let metal = pixels(&again, &own.metallic_map).to_rgb8();
    assert!(
        metal
            .enumerate_pixels()
            .all(|(_, y, pixel)| u32::from(pixel.0[2]) == y * 16)
    );

    let both = Settings {
        metallic: share(0.0),
        ..rough
    };
    let (again, _) = closet.exported(&chair, &changes([(material("Wood"), both)]));
    let own = first(&again, "chair/seat");
    assert_eq!((own.roughness, own.metallic), (0.25, 0.0));
    assert_eq!((&own.roughness_map, &own.metallic_map), (&None, &None));
}

/// Roughness and metal are one picture in a file: a metal that is laid another way than the new
/// roughness is one number.
#[test]
fn a_metal_laid_another_way_is_its_mean() {
    let closet = Closet::new();
    let mut rough = worn([(Role::Roughness, "textures/oak_arm.png")]);
    rough.pattern = length(0.5);
    let seen = closet.seen(&chair(), &changes([(material("Wood"), rough)]));
    let own = first(&seen.model, "chair/seat");
    assert_eq!(own.metallic_map, None);
    // From 0 to 240 by 16.
    assert!(
        (own.metallic - 120.0 / 255.0).abs() < 1e-3,
        "{}",
        own.metallic
    );
    let [said] = &seen.lost[..] else {
        panic!("{:?}", seen.lost);
    };
    assert!(
        said.contains("metal") && said.contains("\"Wood\""),
        "{said}"
    );
}

#[test]
fn a_glass_stays_a_glass() {
    let closet = Closet::new();
    let mut chair = chair();
    chair.materials[1].metallic = 0.0;
    chair.materials[1].transmission = 0.9;
    let metal = Settings {
        metallic: share(1.0),
        ..tint([90, 160, 90])
    };
    let seen = closet.seen(&chair, &changes([(material("Metal"), metal)]));
    let own = seen.model.materials.iter().find(|it| it.name == "Metal");
    let own = own.unwrap();
    assert_eq!((own.metallic, own.transmission), (0.0, 0.9));
    assert_eq!(own.base_color, Tint([90, 160, 90]).linear());
    assert_eq!(seen.lost.len(), 1, "{:?}", seen.lost);
}

// ---------------------------------------------------------------- the pattern

#[test]
fn a_pattern_is_in_the_coordinates() {
    let closet = Closet::new();
    let chair = chair();
    let oak = |metres| Settings {
        pattern: length(metres),
        ..worn([(Role::Colour, "textures/oak_color.png")])
    };
    // The two share their corners in the model.
    let changes = changes([
        (object("chair/seat"), oak(0.5)),
        (object("chair/frame/leg"), oak(0.25)),
    ]);
    let (again, _) = closet.exported(&chair, &changes);
    for (path, times) in [("chair/seat", 2.0), ("chair/frame/leg", 4.0)] {
        for (at, uv) in laid(&again, &surfaces(&again, path)[0]) {
            let wanted = Vec2::new(at.x, 1.0 - at.y) * times;
            assert!(uv.abs_diff_eq(wanted, 1e-3), "{path}: {uv}, not {wanted}");
        }
    }
    // They wear one material all the same, and nobody else's coordinates have moved.
    let materials = |path| surfaces(&again, path)[0].material;
    assert_eq!(materials("chair/seat"), materials("chair/frame/leg"));
    let other = surfaces(&again, "chair/frame/leg#2");
    assert_eq!(other[0].uv_sets, chair.meshes[WOODEN].surfaces[0].uv_sets);
}

/// The three faces of a corner that `:lay` names start there, whatever length a variant gives. The picture is
/// drawn by the same coordinates, and the build for an engine is made from the same model.
#[test]
fn a_start_stays_whatever_the_length_of_the_pattern() {
    let closet = Closet::new();
    let corner = [0.5, 0.2, 0.35];
    let budget = &mut Budget::default();
    let solid = cuboid([1.0, 0.4, 0.7], 0.0, Detail::Fine, budget).unwrap();
    let solid = solid.laid(Some(corner), 0.0, budget).unwrap();
    let surface = solid.surface(Some(0.4), budget).unwrap();
    let model = Model {
        parts: vec![Part {
            name: "crate".into(),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(0),
            volume: None,
        }],
        meshes: vec![Mesh {
            name: "crate".into(),
            surfaces: vec![Surface {
                material: Some(0),
                ..surface
            }],
        }],
        materials: vec![Material {
            name: "oak".into(),
            base_color_map: Some(Map {
                uv_transform: Affine2::from_scale(Vec2::splat(2.5)),
                ..map(0, Channel::Rgb).unwrap()
            }),
            ..Material::default()
        }],
        textures: vec![texture("oak", picture(green))],
        ..Model::default()
    };
    let starts = |name: &str, model: &Model| {
        let at = Vec3::from(corner.map(|it| it as f32));
        let drawn = laid(model, &surfaces(model, "crate")[0]);
        let there: Vec<Vec2> = drawn
            .into_iter()
            .filter(|(place, _)| place.distance(at) < 1e-4)
            .map(|(_, uv)| uv)
            .collect();
        assert!(there.len() >= 3, "{name}: {there:?}");
        let is_start = |uv: &Vec2| uv.distance(uv.round()) < 1e-3;
        assert!(there.iter().all(is_start), "{name}: {there:?}");
    };
    starts("as it is", &model);
    for metres in [0.5, 0.3, 0.8] {
        let oak = Settings {
            pattern: length(metres),
            ..worn([(Role::Colour, "textures/oak_color.png")])
        };
        let seen = closet.seen(&model, &changes([(Target::Model, oak)])).model;
        starts(&format!("{metres} m"), &seen);
        starts(&format!("{metres} m, a GLB"), &written(&seen).0);
        let path = closet.folder.root().join("crate.fbx");
        fbx::write(&seen, &path, false).unwrap();
        let read = read_model(&closet.folder, &path, &Limits::default()).unwrap();
        starts(&format!("{metres} m, an FBX"), &read.model);
    }
}

/// The coordinates that the material still reads stay beside those of the texture.
#[test]
fn a_picture_that_stays_keeps_its_coordinates() {
    let closet = Closet::new();
    let mut chair = chair();
    chair.materials[0].emissive = Vec3::ONE;
    chair.materials[0].emissive_map = map(0, Channel::Rgb);
    chair.materials[0].roughness_map = None;
    chair.materials[0].metallic_map = None;
    let mut oak = worn([(Role::Colour, "textures/oak_color.png")]);
    oak.pattern = length(0.5);
    let (again, _) = closet.exported(&chair, &changes([(object("chair/seat"), oak)]));
    let own = first(&again, "chair/seat");
    let sets = [&own.emissive_map, &own.base_color_map].map(|map| map.as_ref().unwrap().uv_set);
    assert_eq!(sets, [0, 1]);
    let surface = &surfaces(&again, "chair/seat")[0];
    assert_eq!(
        surface.uv_sets[0],
        chair.meshes[WOODEN].surfaces[0].uv_sets[0]
    );
    for (one, two) in surface.uv_sets[0].iter().zip(&surface.uv_sets[1]) {
        assert!((*one * 2.0).abs_diff_eq(*two, 1e-3));
    }
}

#[test]
fn another_colour_takes_the_place_of_those_of_the_corners() {
    let closet = Closet::new();
    let mut chair = chair();
    let corner = |at: u8| Vec4::new(0.2, 0.4, 0.6, if at == 0 { 0.5 } else { 1.0 });
    let colours: Vec<Vec4> = (0..4).map(corner).collect();
    chair.meshes[WOODEN].surfaces[0].colours = colours.clone();
    // A texture that is laid along the axes, and that has no colour, cuts the corners apart.
    let mut bumps = worn([(Role::Normal, "textures/oak_normal.png")]);
    bumps.pattern = length(0.5);
    chair.meshes[WOODEN].surfaces[0].uv_sets.clear();
    let said = changes([
        (object("chair/seat"), tint([200, 30, 30])),
        (object("chair/frame/leg"), bumps),
    ]);
    let seen = closet.seen(&chair, &said).model;
    let of = |path| surfaces(&seen, path)[0].colours.clone();
    // Their opacity stays, as that of the material does.
    let white: Vec<Vec4> = colours.iter().map(|it| Vec3::ONE.extend(it.w)).collect();
    assert_eq!(of("chair/seat"), white);
    assert_eq!(of("chair/frame/leg"), colours);
    assert_eq!(of("chair/frame/leg#2"), colours);

    // Without an opacity, nothing is left of them.
    let whole = colours.iter().map(|it| it.with_w(1.0));
    chair.meshes[WOODEN].surfaces[0].colours = whole.collect();
    let seen = closet.seen(&chair, &said).model;
    assert!(surfaces(&seen, "chair/seat")[0].colours.is_empty());
}

/// A box without coordinates, whose sides share their corners.
#[test]
fn a_texture_without_coordinates_is_laid_along_the_axes() {
    let closet = Closet::new();
    let corner = |at: u32| Vec3::new((at & 1) as f32, (at >> 1 & 1) as f32, (at >> 2) as f32);
    let sides = [
        [1, 3, 7, 5], // +X
        [0, 4, 6, 2],
        [2, 6, 7, 3], // +Y
        [0, 1, 5, 4],
        [4, 5, 7, 6], // +Z
        [0, 2, 3, 1],
    ];
    let mut model = chair();
    model.meshes[WOODEN].surfaces[0] = Surface {
        material: Some(0),
        positions: (0..8).map(corner).collect(),
        normals: (0..8)
            .map(|at| (corner(at) * 2.0 - Vec3::ONE).normalize())
            .collect(),
        triangles: sides
            .iter()
            .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
            .collect(),
        ..Surface::default()
    };
    // Made with Z up, and in centimetres.
    let turned = Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    let world =
        Mat4::from_translation(Vec3::X * 3.0) * turned * Mat4::from_scale(Vec3::splat(0.01));
    let mut oak = worn([(Role::Colour, "textures/oak_color.png")]);
    oak.pattern = length(0.002);
    for world in [Mat4::IDENTITY, world] {
        model.parts[1].world = world;
        let seen = closet.seen(&model, &changes([(object("chair/seat"), oak.clone())]));
        assert_eq!(seen.lost, [] as [String; 0]);
        let surface = &surfaces(&seen.model, "chair/seat")[0];
        let places: Vec<(Vec3, Vec2)> = laid(&seen.model, surface);
        assert_eq!(places.len(), 36);
        let linear = Mat3::from_mat4(world);
        for [(a, p), (b, q), (c, r)] in places.as_chunks::<3>().0 {
            let [e, f] = [linear * (*b - *a), linear * (*c - *a)];
            let out = e.cross(f).normalize().round();
            // The right and the top of the picture for who looks at this side.
            let (right, up) = match out.to_array() {
                [x, 0.0, 0.0] => (Vec3::NEG_Z * x, Vec3::Y),
                [0.0, y, 0.0] => (Vec3::X, Vec3::NEG_Z * y),
                [_, _, z] => (Vec3::X * z, Vec3::Y),
            };
            for (along, uv) in [(e, *q - *p), (f, *r - *p)] {
                let wanted = Vec2::new(along.dot(right), -along.dot(up)) / 0.002;
                assert!(uv.abs_diff_eq(wanted, 0.05), "{out}: {uv}, not {wanted}");
            }
        }
    }
}

// ---------------------------------------------------------------- what cannot be

#[test]
fn a_texture_that_cannot_be_read_is_not_exported() {
    let closet = Closet::new();
    let place = |name: &str| closet.home.path().join(name);
    let whole = picture(wood);
    fs::write(place("cut.png"), &whole[..whole.len() / 2]).unwrap();
    fs::write(place("huge.png"), huge(30_000)).unwrap();
    for (name, why) in [
        ("gone.png", ""),
        ("cut.png", ""),
        ("huge.png", "30,000 x 30,000 pixels"),
    ] {
        let oak = worn([
            (Role::Colour, "textures/oak_color.png"),
            (Role::Normal, name),
        ]);
        let seen = closet.seen(&chair(), &changes([(material("Wood"), oak)]));
        let [said] = &seen.lost[..] else {
            panic!("{name}: {:?}", seen.lost);
        };
        assert!(said.contains(name) && said.contains(why), "{said}");
        // The part is as it was opened.
        let (again, _) = written(&seen.model);
        let own = first(&again, "chair/seat");
        let opened = image::load_from_memory(&picture(green)).unwrap();
        assert_eq!(
            pixels(&again, &own.base_color_map).to_rgba8(),
            opened.to_rgba8()
        );
        assert_eq!(own.normal_map, None);
    }
}

#[test]
fn a_huge_picture_is_not_tinted() {
    let closet = Closet::new();
    let mut chair = chair();
    chair.textures[0] = texture("huge", huge(30_000));
    let seen = closet.seen(&chair, &changes([(material("Wood"), tint([90, 40, 30]))]));
    let [said] = &seen.lost[..] else {
        panic!("{:?}", seen.lost);
    };
    assert!(
        said.contains("\"huge\"") && said.contains("30,000 x 30,000 pixels"),
        "{said}"
    );
    let own = first(&seen.model, "chair/seat");
    assert_eq!(own.base_color_map, None);
    assert_eq!(own.base_color, Tint([90, 40, 30]).linear());

    // The memory is counted for all the pictures together.
    let limits = Limits {
        memory: 2_000,
        ..Limits::default()
    };
    let chair = self::chair();
    let changes = changes([(material("Wood"), tint([90, 40, 30]))]);
    let looks = Places::of(&chair).looks(&changes);
    let seen = as_seen(&chair, &looks, &closet.folder, &limits).unwrap();
    assert!(
        seen.lost[0].contains("more than the memory allowed"),
        "{:?}",
        seen.lost
    );
}

#[test]
fn a_model_without_changes_is_the_same() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo");
    let folder = Folder::open(&folder).unwrap();
    let chair = folder.root().join("chair.glb");
    let chair = read_model(&folder, &chair, &Limits::default())
        .unwrap()
        .model;
    let looks = Places::of(&chair).looks(&Changes::default());
    let seen = as_seen(&chair, &looks, &folder, &Limits::default()).unwrap();
    assert_eq!(seen.lost, [] as [String; 0]);
    assert!(written(&seen.model).1 == written(&chair).1);
}

/// A lamp of a hundred thousand triangles, each time in another colour: it cannot share its points.
#[test]
fn occurrences_that_are_changed_are_counted_before_they_are_written_again() {
    let surface = Surface {
        triangles: vec![[0, 1, 2]; 100_000],
        ..square(Some(1))
    };
    let closet = Closet::new();
    let lamps = |count: usize| {
        let mut model = Model {
            meshes: vec![Mesh {
                name: "lamp".into(),
                surfaces: vec![surface.clone()],
            }],
            ..chair()
        };
        model.parts.clear();
        let mut colours = Changes::default();
        for at in 0..count {
            let name = format!("lamp_{at}");
            add(&mut model, &name, 1, None, Some(0));
            colours.put(object(&name), tint([at as u8, 0, 0]));
        }
        let looks = Places::of(&model).looks(&colours);
        as_seen(&model, &looks, &closet.folder, &Limits::default())
    };
    // The first one has the points of the model.
    let most = 1 + Budget::default().triangles as usize / 100_000;
    assert_eq!(lamps(most).unwrap().model.meshes.len(), most);
    let refused = lamps(most + 1).unwrap_err().to_string();
    assert!(refused.contains("triangles again"), "{refused}");
}

/// The sources are read and never written.
#[test]
fn an_export_leaves_the_sources() {
    let closet = Closet::new();
    let files = || -> BTreeMap<PathBuf, Vec<u8>> {
        let textures = closet.home.path().join("textures");
        let files = fs::read_dir(textures).unwrap();
        let files = files.map(|file| file.unwrap().path());
        files
            .map(|path| (path.clone(), fs::read(path).unwrap()))
            .collect()
    };
    let before = files();
    let settings = Settings {
        texture: worn([(Role::Colour, "textures/oak_color.png")]).texture,
        ..tint([40, 70, 160])
    };
    let (_, bytes) = closet.exported(&chair(), &changes([(Target::Model, settings)]));
    assert!(files() == before);
    assert_eq!(
        image::guess_format(&before.values().next().unwrap()[..]).unwrap(),
        ImageFormat::Png
    );
    assert!(bytes.starts_with(b"glTF"));
}
