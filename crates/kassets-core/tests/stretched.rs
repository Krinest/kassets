//! How the pictures of a model lie on its surface: what is said, and what is left alone. A false alarm
//! is worse than nothing said.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use kassets_core::facts::{Facts, Memory};
use kassets_core::glam::{Affine2, Mat4, Vec2, Vec3};
use kassets_core::limits::{Allowed, Kind, Measures, ProjectLimits, has};
use kassets_core::model::{
    Channel, Map, Material, Mesh, Model, Part, Surface, Texture, TextureSource, Wrap,
};
use kassets_core::project;
use kassets_core::solids::{Budget, Detail, cuboid};
use kassets_core::{Finding, Folder, Reading};
use serde_json::{Value, json};
use tempfile::TempDir;

const SQUARE: (u32, u32) = (64, 64);

fn png((width, height): (u32, u32)) -> Vec<u8> {
    let pixels = vec![120; (width * height * 3) as usize];
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(&pixels, width, height, ExtendedColorType::Rgb8)
        .unwrap();
    bytes
}

/// A flat board of this size in metres, over which the picture goes so many times each way.
fn board(size: Vec2, times: Vec2) -> Surface {
    let corners = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
    Surface {
        material: Some(0),
        positions: corners.map(|at| (at * size).extend(0.0)).to_vec(),
        normals: vec![Vec3::Z; 4],
        uv_sets: vec![corners.map(|at| at * times).to_vec()],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        ..Surface::default()
    }
}

/// A square board of one metre whose picture is this many times too narrow.
fn narrow(times: f32) -> Surface {
    board(Vec2::ONE, Vec2::new(times, 1.0))
}

/// A box of one metre with the picture laid from its top: its four sides are lines of it.
fn laid_from_the_top() -> Surface {
    let budget = &mut Budget::default();
    let solid = cuboid([1.0; 3], 0.0, Detail::Fine, budget).unwrap();
    let mut surface = solid.surface(None, budget).unwrap();
    let seen = surface.positions.iter().map(|at| Vec2::new(at.x, at.z));
    surface.uv_sets = vec![seen.collect()];
    surface.material = Some(0);
    surface
}

/// The part `stool` of the material `wood`, whose picture has this size.
fn stool(surfaces: Vec<Surface>, picture: (u32, u32)) -> Model {
    let map = Map {
        texture: 0,
        channel: Channel::Rgb,
        uv_set: 0,
        uv_transform: Affine2::IDENTITY,
        wrap: [Wrap::Repeat; 2],
    };
    Model {
        parts: vec![Part {
            name: "stool".into(),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(0),
        }],
        meshes: vec![Mesh {
            name: String::new(),
            surfaces,
        }],
        materials: vec![Material {
            name: "wood".into(),
            base_color_map: Some(map),
            ..Material::default()
        }],
        textures: vec![Texture {
            name: "wood".into(),
            source: TextureSource::Embedded(png(picture)),
            found: None,
        }],
        ..Model::default()
    }
}

fn placed(mut model: Model, world: Mat4) -> Model {
    model.parts[0].local = world;
    model.parts[0].world = world;
    model
}

/// A project whose `kassets.toml` says this.
fn project(toml: &str) -> TempDir {
    let project = tempfile::tempdir().unwrap();
    fs::write(project.path().join("kassets.toml"), toml).unwrap();
    project
}

fn reading(model: Model) -> Reading {
    Reading {
        model,
        findings: Vec::new(),
    }
}

/// Its kind, as a script reads it.
fn kind(finding: &Finding) -> Value {
    serde_json::to_value(finding.kind).unwrap()
}

/// What is said of the pictures of a model of this project, whatever else is said of it.
fn said_in(project: &TempDir, model: Model) -> Vec<Finding> {
    let folder = Folder::open(project.path()).unwrap();
    let facts = Facts::of(Path::new("stool.glb"), &reading(model), &folder).unwrap();
    let mut findings = facts.findings;
    findings.retain(|it| {
        ["stretched", "flat_uvs", "not_left_out"]
            .iter()
            .any(|of| kind(it) == *of)
    });
    for finding in &findings {
        assert!(!finding.kind.is_error(), "{finding:?}");
    }
    findings
}

fn said(model: Model) -> Vec<Finding> {
    said_in(&project(""), model)
}

/// The kind, the part, the material and the sentence of the only one.
#[track_caller]
fn only(findings: &[Finding]) -> (Value, &str, &str, &str) {
    let [finding] = findings else {
        panic!("{findings:?}")
    };
    let object = finding.object.as_deref().unwrap_or_default();
    let material = finding.material.as_deref().unwrap_or_default();
    (kind(finding), object, material, &finding.what)
}

fn stretched(times: &str, share: u32) -> String {
    format!(
        "the part \"stool\" has the picture of \"wood\" stretched {times} times on {share}% of its \
         surface: its texture coordinates do not follow its shape"
    )
}

#[test]
fn a_flat_shape_is_not_stretched() {
    assert_eq!(said(stool(vec![narrow(6.0)], SQUARE)).len(), 1);

    let size = Vec2::new(2.0, 0.5);
    for times in [size, size * 0.01, size * 30.0] {
        let flat = || stool(vec![board(size, times)], SQUARE);
        assert_eq!(said(flat()), []);
        // Leaning, far away, in a mirror, and of another size.
        let turned = Mat4::from_rotation_x(0.7) * Mat4::from_scale(Vec3::new(-3.0, 3.0, 3.0));
        let world = Mat4::from_translation(Vec3::splat(800.0)) * turned;
        assert_eq!(said(placed(flat(), world)), []);
    }
    // What a sphere or a thin bar does to its picture is no mistake.
    assert_eq!(said(stool(vec![narrow(3.5)], SQUARE)), []);
}

#[test]
fn a_picture_five_times_too_narrow_is_said_with_its_part() {
    let expected = |share| {
        let what = stretched("5", share);
        (json!("stretched"), "stool", "wood", what)
    };
    let is_said = |model: Model, share: u32| {
        let found = said(model);
        let (kind, object, material, what) = expected(share);
        assert_eq!(only(&found), (kind, object, material, what.as_str()));
        assert_eq!((found[0].place.as_str(), found[0].count), ("", 1));
    };
    is_said(stool(vec![narrow(5.0)], SQUARE), 100);
    // By the surface, and not by the triangles, whatever the surfaces it is cut in.
    let wide = board(Vec2::splat(2.0), Vec2::new(10.0, 2.0));
    is_said(stool(vec![narrow(1.0), wide], SQUARE), 80);

    // By the part that is made longer.
    let longer = Mat4::from_scale(Vec3::new(1.0, 5.0, 1.0));
    is_said(placed(stool(vec![narrow(1.0)], SQUARE), longer), 100);
    // By the repeat of the material, which may also put right what the coordinates do.
    let mut model = stool(vec![narrow(1.0)], SQUARE);
    let map = model.materials[0].base_color_map.as_mut().unwrap();
    map.uv_transform = Affine2::from_scale(Vec2::new(1.0, 5.0));
    is_said(model.clone(), 100);
    model.meshes[0].surfaces = vec![narrow(5.0)];
    assert_eq!(said(model), []);
}

#[test]
fn a_picture_that_is_not_square_is_judged_in_pixels() {
    // Ten times as wide as it is high: right on a plank, and wrong on a square.
    let long = (640, 64);
    let found = said(stool(vec![narrow(1.0)], long));
    assert_eq!(only(&found).3, stretched("10", 100));
    let plank = board(Vec2::new(10.0, 1.0), Vec2::ONE);
    assert_eq!(said(stool(vec![plank.clone()], long)), []);
    assert_eq!(
        only(&said(stool(vec![plank], SQUARE))).3,
        stretched("10", 100)
    );
}

#[test]
fn a_few_tiny_stretched_faces_say_nothing() {
    let tiny = || (0..50).map(|_| board(Vec2::splat(0.01), Vec2::new(5.0, 0.1)));
    // Alone they are all there is.
    assert_eq!(said(stool(tiny().collect(), SQUARE)).len(), 1);
    let with_a_seat = tiny().chain([narrow(1.0)]).collect();
    assert_eq!(said(stool(with_a_seat, SQUARE)), []);
}

#[test]
fn coordinates_without_a_surface_are_said() {
    let found = said(stool(vec![laid_from_the_top()], SQUARE));
    let what = "the part \"stool\" has texture coordinates without a surface on 67% of its surface, \
                under the picture of \"wood\": the picture is drawn there as lines";
    assert_eq!(only(&found), (json!("flat_uvs"), "stool", "wood", what));

    // One colour of a palette for each face, and a gradient along the others.
    let colour = |at: f32| board(Vec2::ONE, Vec2::ZERO).at(Vec2::splat(at));
    let gradient = |at: f32| board(Vec2::ONE, Vec2::new(0.0, 0.5)).at(Vec2::splat(at));
    let palette = vec![colour(0.1), colour(0.6), gradient(0.2), gradient(0.3)];
    assert_eq!(said(stool(palette.clone(), SQUARE)), []);
    // Some faces keep a little of what they had before they were put on their colour.
    let small = || board(Vec2::ONE, Vec2::splat(0.02));
    let palette = [palette, vec![small(), small()]].concat();
    assert_eq!(said(stool(palette, SQUARE)), []);
    // A few pixels are colours, however they are laid.
    for picture in [(1, 1), (8, 8), (256, 1)] {
        let model = stool(vec![laid_from_the_top(), narrow(9.0)], picture);
        assert_eq!(said(model), [], "{picture:?}");
    }

    // Nothing is known of these, and no sentence holds a number that is not one.
    for wrong in [f32::NAN, f32::INFINITY, 1e30] {
        let mut lost = narrow(5.0);
        lost.uv_sets[0][1].x = wrong;
        lost.uv_sets[0][3].y = wrong;
        assert_eq!(said(stool(vec![lost], SQUARE)), [], "{wrong}");
    }
    let nowhere = board(Vec2::new(1.0, 0.0), Vec2::ONE);
    assert_eq!(said(stool(vec![nowhere], SQUARE)), []);
    // Nor of a picture that is not there: it has a warning of its own.
    let mut model = stool(vec![narrow(5.0)], SQUARE);
    model.textures[0].source = TextureSource::Missing("wood.png".into());
    assert_eq!(said(model), []);
}

trait Moved {
    fn at(self, place: Vec2) -> Self;
}

impl Moved for Surface {
    /// The same, elsewhere on the picture.
    fn at(mut self, place: Vec2) -> Self {
        self.uv_sets[0].iter_mut().for_each(|it| *it += place);
        self
    }
}

#[test]
fn a_material_left_out_says_nothing() {
    let wrong = || stool(vec![narrow(5.0)], SQUARE);
    // The name is compared exactly.
    let others = project("[checks]\nleave_out = [\"Wood\", \"woo\"]\n");
    assert_eq!(only(&said_in(&others, wrong())).3, stretched("5", 100));
    let left_out = project("[checks]\nleave_out = [\"Labels\", \"wood\"]\n");
    assert_eq!(said_in(&left_out, wrong()), []);
    // Two materials of one name are left out together.
    let mut second = wrong();
    second.materials[0].rank = 2;
    assert_eq!(said_in(&left_out, second), []);

    // One that is not understood leaves nothing out, and is said where it matters.
    let damaged = project("\n[checks]\nleave_out = \"wood\"\n");
    let found = said_in(&damaged, wrong());
    let kinds: Vec<_> = found.iter().map(kind).collect();
    assert_eq!(kinds, ["stretched", "not_left_out"]);
    assert!(found[1].what.contains("line 3"), "{}", found[1].what);
    assert_eq!(said_in(&damaged, stool(vec![narrow(1.0)], SQUARE)), []);
}

#[test]
fn the_density_is_judged_only_with_a_target() {
    let over = |toml: &str, surfaces: Vec<Surface>| {
        let project = project(toml);
        let folder = Folder::open(project.path()).unwrap();
        let reading = reading(stool(surfaces, SQUARE));
        let file = Path::new("stool.glb");
        let facts = Facts::of(file, &reading, &folder).unwrap();
        let limits = project::limits(&folder).unwrap().of(None);
        limits.judge(file, &facts, &reading.model, &folder, Memory::default)
    };
    // 64 pixels over one metre, then over ten.
    let near = || narrow(1.0);
    let far = |side: f32| board(Vec2::splat(side), Vec2::splat(side / 10.0));
    assert_eq!(over("", vec![far(10.0)]), []);
    assert_eq!(over("[limits]\nparts = 1\n", vec![far(10.0)]), []);

    let target = "[limits]\ndensity = [50, 64]\n";
    // The two are included, and a small face is not the part.
    assert_eq!(over(target, vec![near()]), []);
    assert_eq!(over(target, vec![near(), far(0.4)]), []);
    // A colour of a palette has none.
    let colour = board(Vec2::splat(3.0), Vec2::ZERO);
    assert_eq!(over(target, vec![near(), colour]), []);
    let found = over(target, vec![near(), far(2.0)]);
    let what = "the part \"stool\" has 6.4 pixels by metre of the picture of \"wood\" on 80% of its \
                surface, 50 to 64 pixels by metre";
    assert_eq!(only(&found), (json!("over_limit"), "stool", "wood", what));
    let limit = serde_json::to_value(&found[0].limit).unwrap();
    assert_eq!(limit["name"], "density");
    assert_eq!(limit["value"], json!([50.0, 64.0]));
    assert!((limit["has"].as_f64().unwrap() - 6.4).abs() < 1e-3);
    // Too many of them too.
    let found = over("[limits]\ndensity = [5, 10]\n", vec![near()]);
    assert_eq!(limit_words(&found), "64 pixels by metre");

    let left_out = format!("{target}\n[checks]\nleave_out = [\"wood\"]\n");
    assert_eq!(over(&left_out, vec![far(10.0)]), []);
}

/// The window judges a model again without its shape: it says what the command line says.
#[test]
fn the_density_is_judged_again_without_the_shape() {
    let near = narrow(1.0);
    let far = board(Vec2::splat(2.0), Vec2::splat(0.2));
    let project = project("");
    let folder = Folder::open(project.path()).unwrap();
    let reading = reading(stool(vec![near, far], SQUARE));
    let file = Path::new("stool.glb");
    let facts = Facts::of(file, &reading, &folder).unwrap();
    let measures = Measures::of(&reading.model, &folder, Memory::default());
    for target in [[50.0, 64.0], [5.0, 10.0], [6.0, 64.0], [0.0, 1.0]] {
        let allowed = Allowed::Between(target[0], target[1]);
        let changes = BTreeMap::from([(Kind::Density, Some(allowed))]);
        let limits = ProjectLimits::default().with(None, &changes).of(None);
        let once = limits.judge(file, &facts, &reading.model, &folder, Memory::default);
        assert_eq!(limits.judge_measured(file, &facts, &measures), once);
        assert_eq!(
            once.is_empty(),
            target == [6.0, 64.0] || target == [5.0, 10.0]
        );
    }
    let has = &has(&facts, &measures)[&Kind::Density];
    // One part of one material: its surface has 6.4 on 4 square metres, and 64 on 1.
    let has = has.as_array().unwrap();
    assert_eq!(has[0], has[1]);
    assert!((has[0].as_f64().unwrap() - 10.14).abs() < 0.01, "{has:?}");
}

/// What the part has, in the sentence of the only one.
#[track_caller]
fn limit_words(findings: &[Finding]) -> &str {
    let what = only(findings).3;
    let has = what.split(" has ").nth(1).unwrap_or_default();
    has.split(" of the picture").next().unwrap_or_default()
}

/// The time is written for whoever reads the log. The limit only stops what grows with the square.
#[test]
fn the_pictures_of_a_million_triangles_are_measured_in_one_pass() {
    let (along, across) = (1000, 500);
    let mut surface = Surface {
        material: Some(0),
        uv_sets: vec![Vec::new()],
        ..Surface::default()
    };
    for y in 0..=across {
        for x in 0..=along {
            let at = Vec2::new(x as f32, y as f32) / 100.0;
            surface.positions.push(at.extend(0.0));
            surface.normals.push(Vec3::Z);
            surface.uv_sets[0].push(at * Vec2::new(5.0, 1.0));
        }
    }
    for y in 0..across {
        for x in 0..along {
            let at = |x: u32, y: u32| y * (along + 1) + x;
            let [a, b, c, d] = [at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1)];
            surface.triangles.extend([[a, b, c], [a, c, d]]);
        }
    }
    assert_eq!(surface.triangles.len(), 1_000_000);
    let model = stool(vec![surface], SQUARE);
    let start = Instant::now();
    assert_eq!(only(&said(model)).3, stretched("5", 100));
    println!(
        "a million triangles, with the other checks: {:?}",
        start.elapsed()
    );
    assert!(start.elapsed().as_secs() < 20);
}
