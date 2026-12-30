//! Textures that a model does not name rightly, found beside it. The same cases are asked of FBX
//! and of GLB: one search serves both.

use std::fs;
use std::path::PathBuf;

use kassets_core::glam::Vec3;
use kassets_core::model::{Channel, Found, Map, Material, TextureSource, Transparency};
use kassets_core::{FindingKind, Folder, Limits, Reading, read_model};
use serde_json::{Value, json};
use tempfile::TempDir;

const FORMATS: [Format; 2] = [Format::Fbx, Format::Glb];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Format {
    Fbx,
    Glb,
}

/// A material: its name, and the path of the picture of its colour when the model names one.
type Painted<'a> = (&'a str, Option<&'a str>);

/// A model of materials, with the grey a tool writes by default.
fn model(format: Format, materials: &[Painted]) -> Vec<u8> {
    match format {
        Format::Fbx => fbx(materials),
        Format::Glb => glb(materials),
    }
}

fn fbx(materials: &[Painted]) -> Vec<u8> {
    let (mut objects, mut links) = (String::new(), String::new());
    for (index, (name, picture)) in materials.iter().enumerate() {
        let (material, texture) = (100 + index, 200 + index);
        objects += &format!(
            "\tMaterial: {material}, \"Material::{name}\", \"\" {{\n\t\tShadingModel: \"phong\"\n\
             \t\tProperties70:  {{\nP: \"DiffuseColor\", \"Vector3D\", \"Vector\", \"A\",0.2,0.2,0.2\n\
             \t\t}}\n\t}}\n"
        );
        if let Some(path) = picture {
            objects += &format!(
                "\tTexture: {texture}, \"Texture::picture{index}\", \"\" {{\n\
                 \t\tFileName: \"{path}\"\n\t\tRelativeFilename: \"{path}\"\n\t}}\n"
            );
            links += &format!("\tC: \"OP\",{texture},{material}, \"DiffuseColor\"\n");
        }
    }
    format!(
        "; FBX 7.4.0 project file\n\
         FBXHeaderExtension:  {{\n\tFBXHeaderVersion: 1003\n\tFBXVersion: 7400\n\
         \tCreator: \"Kassets tests\"\n}}\n\
         Objects:  {{\n{objects}}}\nConnections:  {{\n{links}}}\n"
    )
    .into_bytes()
}

fn glb(materials: &[Painted]) -> Vec<u8> {
    let mut images = Vec::new();
    let materials: Vec<Value> = materials
        .iter()
        .map(|(name, picture)| {
            let mut pbr = json!({ "baseColorFactor": [0.2, 0.2, 0.2, 1.0] });
            if let Some(path) = picture {
                pbr["baseColorTexture"] = json!({ "index": images.len() });
                images.push(json!({ "uri": path }));
            }
            json!({ "name": name, "pbrMetallicRoughness": pbr })
        })
        .collect();
    let textures: Vec<Value> = (0..images.len()).map(|i| json!({ "source": i })).collect();
    let document = json!({
        "asset": { "version": "2.0" },
        "materials": materials,
        "textures": textures,
        "images": images,
    });
    let mut text = document.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let word = |value: usize| u32::try_from(value).unwrap().to_le_bytes();
    let mut bytes = b"glTF".to_vec();
    bytes.extend(word(2));
    bytes.extend(word(20 + text.len()));
    bytes.extend(word(text.len()));
    bytes.extend(b"JSON");
    bytes.extend(text);
    bytes
}

struct Bench {
    around: TempDir,
    folder: Folder,
}

impl Bench {
    /// An opened folder with these files, its models in `models`.
    fn with(files: &[&str]) -> Self {
        let around = tempfile::tempdir().unwrap();
        let root = around.path().join("opened");
        fs::create_dir_all(root.join("models")).unwrap();
        let folder = Folder::open(&root).unwrap();
        let bench = Self { around, folder };
        for file in files {
            bench.write(file, b"a picture");
        }
        bench
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.folder.root().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    /// Reads `models/chair.fbx` or `.glb`.
    fn read(&self, format: Format, materials: &[Painted]) -> Reading {
        let name = match format {
            Format::Fbx => "models/chair.fbx",
            Format::Glb => "models/chair.glb",
        };
        let path = self.write(name, &model(format, materials));
        read_model(&self.folder, &path, &Limits::default()).unwrap()
    }

    /// The file of a picture of a material, from the opened folder, and how it was found.
    fn file(&self, reading: &Reading, map: &Option<Map>) -> Option<(String, Found)> {
        let texture = &reading.model.textures[map.as_ref()?.texture];
        let TextureSource::File(path) = &texture.source else {
            return None;
        };
        let inside = path.strip_prefix(self.folder.root()).unwrap();
        Some((
            inside.to_str().unwrap().replace('\\', "/"),
            texture.found.unwrap(),
        ))
    }

    fn colour(&self, reading: &Reading) -> Option<(String, Found)> {
        self.file(reading, &reading.model.materials[0].base_color_map)
    }
}

fn found(path: &str, how: Found) -> Option<(String, Found)> {
    Some((path.to_owned(), how))
}

fn kinds(reading: &Reading) -> Vec<FindingKind> {
    reading.findings.iter().map(|f| f.kind).collect()
}

// ---------------------------------------------------------------- the file a model names

#[test]
fn an_absolute_path_is_found_by_name() {
    for format in FORMATS {
        for written in ["C:/somebody/work/wood.png", "/srv/somebody/wood.png"] {
            let bench = Bench::with(&["models/wood.png"]);
            let reading = bench.read(format, &[("seat", Some(written))]);
            let wanted = found("models/wood.png", Found::Name);
            assert_eq!(bench.colour(&reading), wanted, "{format:?} {written}");
            // It is what happens to most models: nothing to warn about.
            assert_eq!(reading.findings, [], "{format:?} {written}");
        }
    }
    // FBX writes the separators of Windows.
    let bench = Bench::with(&["models/wood.png"]);
    let written = "D:\\somebody\\wood.png";
    let reading = bench.read(Format::Fbx, &[("seat", Some(written))]);
    assert_eq!(
        bench.colour(&reading),
        found("models/wood.png", Found::Name)
    );
}

#[test]
fn a_texture_where_the_model_says_is_found_by_its_path() {
    for format in FORMATS {
        let bench = Bench::with(&["models/wood.png", "other/wood.png"]);
        let reading = bench.read(format, &[("seat", Some("../other/wood.png"))]);
        let wanted = found("other/wood.png", Found::Path);
        assert_eq!(bench.colour(&reading), wanted, "{format:?}");
    }
}

#[test]
fn a_name_is_found_whatever_its_case() {
    for format in FORMATS {
        let bench = Bench::with(&["models/Wood_BC.PNG"]);
        let reading = bench.read(format, &[("seat", Some("gone/wood_bc.png"))]);
        let wanted = found("models/Wood_BC.PNG", Found::Name);
        assert_eq!(bench.colour(&reading), wanted, "{format:?}");
    }
}

#[test]
fn a_picture_of_another_extension_is_found() {
    for format in FORMATS {
        let bench = Bench::with(&["models/wood.png", "models/wood.txt"]);
        let reading = bench.read(format, &[("seat", Some("C:/somebody/wood.tga"))]);
        let wanted = found("models/wood.png", Found::Name);
        assert_eq!(bench.colour(&reading), wanted, "{format:?}");
    }
}

#[test]
fn a_picture_saved_from_an_editor_file_is_found() {
    for format in FORMATS {
        // The source file beside it is not a picture that is read: it is never chosen.
        for written in ["C:/somebody/Wood_01.psd", "gone/Wood_01"] {
            let bench = Bench::with(&["models/Wood_01.psd", "models/textures/wood_01.png"]);
            let reading = bench.read(format, &[("seat", Some(written))]);
            let wanted = found("models/textures/wood_01.png", Found::Name);
            assert_eq!(bench.colour(&reading), wanted, "{format:?} {written}");
        }
    }
}

#[test]
fn two_models_of_one_folder_get_the_same_answers_in_either_order() {
    let files = [
        "a/near.png",
        "a/textures/seat_normal.png",
        "b/seat_normal.png",
        "b/textures/near.png",
        "shared/far.png",
    ];
    let materials = [
        ("leg", Some("gone/near.png")),
        ("arm", Some("gone/far.png")),
        ("seat", None),
    ];
    let answers = |order: [&str; 2]| {
        let bench = Bench::with(&files);
        let mut answers = order.map(|folder| {
            let name = format!("{folder}/chair.glb");
            let path = bench.write(&name, &model(Format::Glb, &materials));
            let reading = read_model(&bench.folder, &path, &Limits::default()).unwrap();
            let root = bench.folder.root();
            let textures = reading.model.textures.iter().map(|texture| {
                let TextureSource::File(path) = &texture.source else {
                    panic!("{texture:?}");
                };
                path.strip_prefix(root).unwrap().to_owned()
            });
            (folder.to_owned(), textures.collect::<Vec<_>>())
        });
        answers.sort();
        answers
    };
    let first = answers(["a", "b"]);
    assert_eq!(first, answers(["b", "a"]));
    let paths = |names: [&str; 3]| names.map(PathBuf::from).to_vec();
    let of_a = paths(["a/near.png", "shared/far.png", "a/textures/seat_normal.png"]);
    let of_b = paths(["b/textures/near.png", "shared/far.png", "b/seat_normal.png"]);
    assert_eq!(first[0].1, of_a);
    assert_eq!(first[1].1, of_b);
}

#[test]
fn the_textures_folder_and_the_rest_of_the_folder_are_searched() {
    for format in FORMATS {
        for file in ["models/textures/wood.png", "shared/deep/wood.png"] {
            let bench = Bench::with(&[file]);
            let reading = bench.read(format, &[("seat", Some("C:/somebody/wood.png"))]);
            let wanted = found(file, Found::Name);
            assert_eq!(bench.colour(&reading), wanted, "{format:?} {file}");
        }
    }
}

#[test]
fn the_nearest_step_that_gives_one_file_wins() {
    // The same name, however far, comes before another extension, however near.
    let bench = Bench::with(&["models/wood.png", "far/wood.tga", "farther/wood.png"]);
    let reading = bench.read(Format::Glb, &[("seat", Some("gone/wood.tga"))]);
    assert_eq!(bench.colour(&reading), found("far/wood.tga", Found::Name));

    let bench = Bench::with(&["models/textures/wood.png", "a/wood.png", "b/wood.png"]);
    let reading = bench.read(Format::Glb, &[("seat", Some("gone/wood.png"))]);
    let wanted = found("models/textures/wood.png", Found::Name);
    assert_eq!(bench.colour(&reading), wanted);
}

#[test]
fn two_candidates_are_reported_and_none_is_chosen() {
    for format in FORMATS {
        let files = ["a/wood.png", "b/wood.png", "c/wood.png", "d/wood.png"];
        let bench = Bench::with(&files);
        let reading = bench.read(format, &[("seat", Some("C:/somebody/wood.png"))]);
        assert_eq!(bench.colour(&reading), None, "{format:?}");
        assert_eq!(kinds(&reading), [FindingKind::Ambiguous], "{format:?}");
        let what = &reading.findings[0].what;
        assert!(what.contains("4 files"), "{what}");
        assert!(
            what.contains("\"a/wood.png\", \"b/wood.png\", \"c/wood.png\", …"),
            "{what}"
        );
        assert!(!what.contains("somebody"), "{what}");
    }
}

#[test]
fn a_missing_texture_is_reported_and_the_model_is_shown() {
    for format in FORMATS {
        let bench = Bench::with(&["models/metal.png"]);
        let written = "C:/somebody/wood.png";
        let reading = bench.read(format, &[("seat", Some(written))]);
        let source = &reading.model.textures[0].source;
        assert_eq!(*source, TextureSource::Missing(written.to_owned()));
        assert_eq!(reading.model.textures[0].found, None);
        assert_eq!(kinds(&reading), [FindingKind::Outside], "{format:?}");
        assert!(!reading.findings[0].what.contains("somebody"));
        assert_eq!(reading.model.materials.len(), 1);
    }
}

#[test]
fn a_search_never_leaves_the_opened_folder() {
    for format in FORMATS {
        let bench = Bench::with(&[]);
        fs::write(bench.around.path().join("wood.png"), "secret").unwrap();
        fs::create_dir(bench.around.path().join("elsewhere")).unwrap();
        fs::write(bench.around.path().join("elsewhere/seat_basecolor.png"), "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let root = bench.folder.root();
            symlink("../../wood.png", root.join("models/wood.png")).unwrap();
            symlink(bench.around.path(), root.join("models/textures")).unwrap();
        }
        let materials = [("seat", None), ("leg", Some("../../wood.png"))];
        let reading = bench.read(format, &materials);
        assert_eq!(bench.colour(&reading), None, "{format:?}");
        let source = &reading.model.textures[0].source;
        assert!(matches!(source, TextureSource::Missing(_)), "{source:?}");
        assert_eq!(kinds(&reading), [FindingKind::Outside], "{format:?}");
    }
}

#[test]
fn a_hidden_folder_is_not_searched() {
    let bench = Bench::with(&["models/.old/wood.png"]);
    let reading = bench.read(Format::Glb, &[("seat", Some("gone/wood.png"))]);
    assert_eq!(bench.colour(&reading), None);
}

#[test]
fn a_file_that_is_not_named_as_a_picture_is_not_searched_for() {
    let bench = Bench::with(&["models/key.pem"]);
    let reading = bench.read(Format::Glb, &[("seat", Some("gone/key.pem"))]);
    assert_eq!(bench.colour(&reading), None);
    assert_eq!(kinds(&reading), [FindingKind::NotFound]);
}

#[test]
fn a_search_that_reaches_a_limit_says_so() {
    let materials = [("seat", Some("gone/wood.png"))];
    // Too deep.
    let bench = Bench::with(&["a/b/wood.png"]);
    let folder = bench.folder.clone().searching_at_most(1_000, 1);
    let path = bench.write("models/chair.glb", &model(Format::Glb, &materials));
    let reading = read_model(&folder, &path, &Limits::default()).unwrap();
    assert_eq!(bench.colour(&reading), None);
    let wanted = [FindingKind::NotFound, FindingKind::SearchStopped];
    assert_eq!(kinds(&reading), wanted);
    // Too many files.
    let bench = Bench::with(&["a/1.png", "a/2.png", "a/3.png", "a/wood.png"]);
    let folder = bench.folder.clone().searching_at_most(3, 16);
    let path = bench.write("models/chair.glb", &model(Format::Glb, &materials));
    let reading = read_model(&folder, &path, &Limits::default()).unwrap();
    assert_eq!(bench.colour(&reading), None);
    assert_eq!(kinds(&reading), wanted);
}

#[test]
fn many_materials_of_one_name_do_not_look_without_end() {
    let bench = Bench::with(&["models/wood_basecolor.png", "models/wood_normal.png"]);
    // Ten times as many pictures looked at as files seen.
    let folder = bench.folder.clone().searching_at_most(20, 16);
    let materials = vec![("wood", None); 150];
    let path = bench.write("models/chair.glb", &model(Format::Glb, &materials));
    let reading = read_model(&folder, &path, &Limits::default()).unwrap();
    assert_eq!(kinds(&reading), [FindingKind::SearchStopped]);
    assert!(reading.model.materials[0].base_color_map.is_some());
    assert!(reading.model.materials[149].base_color_map.is_none());
}

#[test]
fn the_same_folder_gives_the_same_result_twice() {
    let files = ["b/wood.png", "a/wood.png", "a/seat_normal.png"];
    let bench = Bench::with(&files);
    let materials = [("leg", Some("gone/wood.png")), ("seat", None)];
    let first = bench.read(Format::Fbx, &materials);
    let second = bench.read(Format::Fbx, &materials);
    let other = Folder::open(bench.folder.root()).unwrap();
    let path = bench.folder.root().join("models/chair.fbx");
    let third = read_model(&other, &path, &Limits::default()).unwrap();
    for reading in [second, third] {
        assert_eq!(reading.findings, first.findings);
        let sources = |r: &Reading| {
            let textures = r.model.textures.iter();
            textures.map(|t| t.source.clone()).collect::<Vec<_>>()
        };
        assert_eq!(sources(&reading), sources(&first));
    }
}

// ---------------------------------------------------------------- a material without a picture

/// The picture of each role, from the folder of the models.
fn roles(bench: &Bench, reading: &Reading) -> Vec<Option<String>> {
    let material = &reading.model.materials[0];
    [
        &material.base_color_map,
        &material.normal_map,
        &material.roughness_map,
        &material.metallic_map,
        &material.occlusion_map,
    ]
    .map(|map| bench.file(reading, map).map(|(path, _)| path))
    .to_vec()
}

#[test]
fn a_material_without_a_picture_takes_those_named_after_it() {
    for format in FORMATS {
        let bench = Bench::with(&[
            "models/textures/T_Chair_Wood_BaseColor.png",
            "models/textures/chair-wood_N.tga",
            "models/textures/chair_wood_Roughness.png",
            "models/textures/chair_wood_metallic.png",
            "models/textures/chair_wood_ambient_occlusion.png",
            "models/textures/chair_wood_old_color.png",
        ]);
        let reading = bench.read(format, &[("M_Chair Wood", None), ("cloth", None)]);
        let in_textures = |name: &str| Some(format!("models/textures/{name}"));
        let wanted = [
            "T_Chair_Wood_BaseColor.png",
            "chair-wood_N.tga",
            "chair_wood_Roughness.png",
            "chair_wood_metallic.png",
            "chair_wood_ambient_occlusion.png",
        ]
        .map(in_textures);
        assert_eq!(roles(&bench, &reading), wanted, "{format:?}");
        assert_eq!(reading.findings, [], "{format:?}");
        // The grey of the tool does not darken the picture.
        let material = &reading.model.materials[0];
        assert_eq!(material.base_color, Vec3::ONE);
        assert_eq!((material.roughness, material.metallic), (1.0, 1.0));
        let texture = &reading.model.textures[0];
        assert_eq!(texture.found, Some(Found::Role));
        assert_eq!(texture.name, "T_Chair_Wood_BaseColor");
    }
}

#[test]
fn a_single_material_takes_the_pictures_named_after_the_model() {
    for format in FORMATS {
        let bench = Bench::with(&["models/chair_albedo.png", "models/chair_emissive.png"]);
        let reading = bench.read(format, &[("Material.001", None)]);
        let wanted = found("models/chair_albedo.png", Found::Role);
        assert_eq!(bench.colour(&reading), wanted, "{format:?}");
        assert_eq!(reading.model.materials[0].emissive, Vec3::ONE);

        let reading = bench.read(format, &[("seat", None), ("leg", None)]);
        assert_eq!(bench.colour(&reading), None, "{format:?}");
    }
}

#[test]
fn a_picture_beside_another_model_is_not_taken() {
    for format in FORMATS {
        for (holder, text) in [
            ("other/lamp.glb", "a model"),
            ("other/LAMP.FBX", "a model"),
            ("other/lamp.kasset", "return ka.model({})"),
        ] {
            let bench = Bench::with(&["other/Material_basecolor.png", "other/Material_gloss.png"]);
            bench.write(holder, text.as_bytes());
            let reading = bench.read(format, &[("Material", None)]);
            assert_eq!(bench.colour(&reading), None, "{format:?} {holder}");
            assert_eq!(reading.findings, [], "{format:?} {holder}");
        }
    }
}

#[test]
fn a_picture_under_the_folder_of_another_model_is_not_taken() {
    for format in FORMATS {
        let bench = Bench::with(&["other/lamp.glb", "other/maps/2k/Material_basecolor.png"]);
        let reading = bench.read(format, &[("Material", None)]);
        assert_eq!(bench.colour(&reading), None, "{format:?}");
    }
}

#[test]
fn a_picture_in_a_shared_folder_is_taken() {
    for format in FORMATS {
        let shared = "textures/Material_basecolor.png";
        // The one of another model does not make two of them, and a script that only serves others
        // is no model.
        let bench = Bench::with(&[shared, "other/lamp.glb", "other/Material_basecolor.png"]);
        bench.write("textures/sizes.luau", b"return 5");
        let reading = bench.read(format, &[("Material", None)]);
        assert_eq!(bench.colour(&reading), found(shared, Found::Role));
        assert_eq!(reading.findings, [], "{format:?}");
    }
}

#[test]
fn a_picture_above_the_model_beside_other_models_is_taken() {
    for format in FORMATS {
        for picture in ["Material_basecolor.png", "maps/Material_basecolor.png"] {
            let bench = Bench::with(&["lamp.glb", picture]);
            let reading = bench.read(format, &[("Material", None)]);
            let wanted = found(picture, Found::Role);
            assert_eq!(bench.colour(&reading), wanted, "{format:?}");
        }
    }
}

#[test]
fn a_named_picture_is_still_found_beside_another_model() {
    for format in FORMATS {
        let bench = Bench::with(&["other/lamp.glb", "other/wood.png"]);
        let reading = bench.read(format, &[("Material", Some("C:/somebody/wood.png"))]);
        let wanted = found("other/wood.png", Found::Name);
        assert_eq!(bench.colour(&reading), wanted, "{format:?}");
    }
}

#[test]
fn a_search_that_is_cut_still_knows_whose_a_picture_is() {
    let bench = Bench::with(&[
        "other/lamp.glb",
        "other/maps/Material_basecolor.png",
        "other/maps/deep/chair.png",
    ]);
    let path = bench.write(
        "models/chair.glb",
        &model(Format::Glb, &[("Material", None)]),
    );
    let folder = bench.folder.clone().searching_at_most(1_000, 2);
    let reading = read_model(&folder, &path, &Limits::default()).unwrap();
    assert_eq!(bench.colour(&reading), None);
    assert_eq!(kinds(&reading), [FindingKind::SearchStopped]);
}

#[test]
fn a_packed_picture_gives_its_three_roles() {
    for (format, name) in FORMATS.into_iter().zip(["seat_ORM", "seat_arm"]) {
        let file = format!("models/{name}.png");
        let bench = Bench::with(&[&file]);
        let reading = bench.read(format, &[("seat", None)]);
        let material = &reading.model.materials[0];
        let channels = [
            &material.occlusion_map,
            &material.roughness_map,
            &material.metallic_map,
        ]
        .map(|map| map.as_ref().map(|map| map.channel));
        let wanted = [Channel::Red, Channel::Green, Channel::Blue].map(Some);
        assert_eq!(channels, wanted, "{name}");
        assert_eq!(reading.model.textures.len(), 1);
        assert_eq!((material.roughness, material.metallic), (1.0, 1.0));
    }
}

#[test]
fn an_opacity_picture_makes_the_material_seen_through() {
    let bench = Bench::with(&["models/glass_opacity.png"]);
    let reading = bench.read(Format::Glb, &[("glass", None)]);
    let material = &reading.model.materials[0];
    assert_eq!(material.transparency, Transparency::Blend);
    assert!(material.opacity_map.is_some());
}

#[test]
fn a_material_with_a_picture_of_its_own_is_left_alone() {
    for format in FORMATS {
        let bench = Bench::with(&["models/seat_normal.png", "models/seat_roughness.png"]);
        // Its picture is missing, and it is still the choice of its author.
        for written in ["gone/wood.png", "seat_normal.png"] {
            let reading = bench.read(format, &[("seat", Some(written))]);
            let material: &Material = &reading.model.materials[0];
            assert_eq!(material.normal_map, None, "{format:?} {written}");
            assert_eq!(material.roughness_map, None, "{format:?} {written}");
        }
    }
}

#[test]
fn two_pictures_for_a_role_are_reported_and_none_is_placed() {
    for format in FORMATS {
        let files = [
            "models/seat_albedo.png",
            "models/seat_color.png",
            "models/seat_normal.png",
        ];
        let bench = Bench::with(&files);
        let reading = bench.read(format, &[("seat", None)]);
        let material = &reading.model.materials[0];
        assert_eq!(material.base_color_map, None, "{format:?}");
        assert!(material.normal_map.is_some(), "{format:?}");
        assert_eq!(kinds(&reading), [FindingKind::Ambiguous], "{format:?}");
    }
}

#[test]
fn a_picture_a_material_cannot_hold_is_reported_and_not_placed() {
    for end in [
        "gloss",
        "Normal_DX",
        "smoothness",
        "MetallicSmoothness",
        "mask",
    ] {
        let file = format!("models/seat_{end}.png");
        let bench = Bench::with(&[&file]);
        let reading = bench.read(Format::Glb, &[("seat", None)]);
        assert!(reading.model.textures.is_empty(), "{end}");
        assert_eq!(kinds(&reading), [FindingKind::NotRead], "{end}");
    }
}
