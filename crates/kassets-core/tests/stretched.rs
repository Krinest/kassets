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
use kassets_core::layout::{Signed, Signs};
use kassets_core::limits::{Allowed, Kind, Measures, ModelLimits, ProjectLimits, has};
use kassets_core::model::{
    Channel, Map, Material, Mesh, Model, Part, Surface, Texture, TextureSource, Wrap,
};
use kassets_core::project;
use kassets_core::solids::{Budget, Detail, cuboid};
use kassets_core::{Finding, Folder, Limits, Reading, read_model};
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
            volume: None,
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
            source: TextureSource::Embedded(png(picture).into()),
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

/// What goes over the limits of this project, and what the checks say that they do not judge.
fn judged(toml: &str, surfaces: Vec<Surface>) -> [Vec<Finding>; 2] {
    let project = project(toml);
    let folder = Folder::open(project.path()).unwrap();
    let limits = project::limits(&folder).unwrap().of(None);
    judged_by(
        &limits,
        &folder,
        "stool.glb",
        &reading(stool(surfaces, SQUARE)),
    )
}

fn judged_by(
    limits: &ModelLimits,
    folder: &Folder,
    file: &str,
    reading: &Reading,
) -> [Vec<Finding>; 2] {
    let file = Path::new(file);
    let facts = Facts::of(file, reading, folder).unwrap();
    let is_left = |finding: &&Finding| {
        let is_of_pictures = ["stretched", "flat_uvs"]
            .iter()
            .any(|of| kind(finding) == *of);
        is_of_pictures && !limits.replaces(finding)
    };
    let warnings = facts.findings.iter().filter(is_left).cloned().collect();
    let over = limits.judge(
        file,
        &facts,
        &reading.model,
        folder,
        &Signs::new(),
        Memory::default,
    );
    // The window judges what was measured before.
    let measures = Measures::of(&reading.model, folder, Memory::default());
    assert_eq!(limits.judge_measured(file, &facts, &measures), over);
    [over, warnings]
}

fn over(toml: &str, surfaces: Vec<Surface>) -> Vec<Finding> {
    let [over, _] = judged(toml, surfaces);
    over
}

#[test]
fn the_density_is_judged_only_with_a_target() {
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
        let once = limits.judge(
            file,
            &facts,
            &reading.model,
            &folder,
            &Signs::new(),
            Memory::default,
        );
        assert_eq!(limits.judge_measured(file, &facts, &measures), once);
        assert_eq!(
            once.is_empty(),
            target == [6.0, 64.0] || target == [5.0, 10.0]
        );
    }
    let has = &has(&ModelLimits::default(), &facts, &measures)[&Kind::Density];
    // One part of one material: its surface has 6.4 on 4 square metres, and 64 on 1.
    let has = has.as_array().unwrap();
    assert_eq!(has[0], has[1]);
    assert!((has[0].as_f64().unwrap() - 10.14).abs() < 0.01, "{has:?}");
}

/// The numbers of the limit that a finding is about, by the name of its line.
#[track_caller]
fn over_line(findings: &[Finding]) -> (&str, f64, f64) {
    let [finding] = findings else {
        panic!("{findings:?}")
    };
    let limit = finding.limit.as_ref().unwrap();
    let [value, has] = [&limit.value, &limit.has].map(|it| it.as_f64().unwrap());
    (limit.name, value, (has * 100.0).round() / 100.0)
}

#[test]
fn without_a_line_the_stretch_is_judged_as_before() {
    for toml in ["", "[limits]\nparts = 1\ndensity = [0, 1000]\n"] {
        let [over, warnings] = judged(toml, vec![narrow(5.0)]);
        assert_eq!(over, [], "{toml}");
        assert_eq!(only(&warnings).3, stretched("5", 100), "{toml}");
        assert_eq!(judged(toml, vec![narrow(3.5)]), [vec![], vec![]], "{toml}");
    }
}

#[test]
fn a_stricter_stretch_is_over_the_limit() {
    let strict = "[limits]\nstretch = 2\nstretch_share = 10\n";
    let found = over(
        strict,
        vec![narrow(3.0), board(Vec2::splat(2.0), Vec2::splat(2.0))],
    );
    let what = "the part \"stool\" has the picture of \"wood\" stretched 3 times on 20% of its \
                surface, 2 times on 10% at most";
    assert_eq!(only(&found), (json!("over_limit"), "stool", "wood", what));
    assert_eq!(over_line(&found), ("stretch", 2.0, 3.0));
    // What is allowed is right, to the rounding of the file, and so is what is on less of the surface.
    assert_eq!(over(strict, vec![narrow(2.0)]), []);
    let wide = board(Vec2::splat(4.0), Vec2::splat(4.0));
    assert_eq!(over(strict, vec![narrow(3.0), wide]), []);
    // Any of it, and all of it.
    let none = "[limits]\nstretch = 1\nstretch_share = 0\n";
    let wide = || board(Vec2::splat(9.0), Vec2::splat(9.0));
    assert_eq!(over(none, vec![narrow(1.5), wide()]).len(), 1);
    assert_eq!(over(none, vec![wide()]), []);
    let all = "[limits]\nstretch = 1\nstretch_share = 100\n";
    assert_eq!(over(all, vec![narrow(9.0)]), []);
}

#[test]
fn a_looser_stretch_silences_the_warning() {
    let loose = "[limits]\nstretch = 8\n";
    assert_eq!(judged(loose, vec![narrow(6.0)]), [vec![], vec![]]);
    let [found, warnings] = judged(loose, vec![narrow(9.0)]);
    assert_eq!(
        (over_line(&found), warnings),
        (("stretch", 8.0, 9.0), vec![])
    );
}

#[test]
fn one_line_alone_keeps_the_other_number() {
    // Three times on a fifth, then on half of the surface.
    let some = |side: f32| vec![narrow(3.0), board(Vec2::splat(side), Vec2::splat(side))];
    let times = "[limits]\nstretch = 2\n";
    assert_eq!(over(times, some(2.0)), []);
    let found = over(times, some(1.0));
    assert!(
        only(&found)
            .3
            .ends_with("on 50% of its surface, 2 times on 25% at most")
    );

    let share = "[limits]\nstretch_share = 10\n";
    assert_eq!(over(share, some(1.0)), []);
    let wide = board(Vec2::splat(2.0), Vec2::splat(2.0));
    let found = over(share, vec![narrow(5.0), wide]);
    assert!(
        only(&found)
            .3
            .ends_with("on 20% of its surface, 4 times on 10% at most")
    );
    assert_eq!(over_line(&found), ("stretch_share", 10.0, 20.0));
}

#[test]
fn a_category_has_its_own_stretch() {
    let project = project(
        "[limits]\nstretch = 2\nstretch_share = 10\n\n[limits.categories.\"Pipes\"]\nstretch = 3\n",
    );
    let folder = Folder::open(project.path()).unwrap();
    let limits = project::limits(&folder).unwrap();
    let over = |category: Option<&str>, times: f32| {
        let reading = reading(stool(vec![narrow(times)], SQUARE));
        let [over, _] = judged_by(&limits.of(category), &folder, "stool.glb", &reading);
        over
    };
    assert_eq!(over_line(&over(None, 2.5)), ("stretch", 2.0, 2.5));
    assert_eq!(over(Some("pipes"), 2.5), []);
    let found = over(Some("pipes"), 4.0);
    let limit = found[0].limit.as_ref().unwrap();
    assert_eq!((limit.category.as_deref(), limit.line), (Some("Pipes"), 6));
    // One that says the share only is still the one that is gone over.
    let toml = "[limits]\nstretch = 2\n\n[limits.categories.\"Pipes\"]\nstretch_share = 10\n";
    let fifth = vec![narrow(3.0), board(Vec2::splat(2.0), Vec2::splat(2.0))];
    let pipes = self::project(toml);
    let folder = Folder::open(pipes.path()).unwrap();
    let limits = project::limits(&folder).unwrap();
    let reading = reading(stool(fifth, SQUARE));
    let judged = |category| judged_by(&limits.of(category), &folder, "stool.glb", &reading);
    assert_eq!(judged(None), [vec![], vec![]]);
    let [over, _] = judged(Some("pipes"));
    assert_eq!(over_line(&over), ("stretch_share", 10.0, 20.0));
    let limit = over[0].limit.as_ref().unwrap();
    assert_eq!((limit.category.as_deref(), limit.line), (Some("Pipes"), 5));
    // The share is that of the project.
    assert!(
        only(&found)
            .3
            .ends_with(", 3 times on 10% at most for Pipes")
    );
}

#[test]
fn a_stretch_is_said_once() {
    for toml in [
        "[limits]\nstretch = 2\n",
        "[limits]\nstretch_share = 10\n",
        "[limits]\nstretch_share = 10\nstretch = 2\n",
    ] {
        let [over, warnings] = judged(toml, vec![narrow(5.0)]);
        assert_eq!((over.len(), warnings), (1, vec![]), "{toml}");
    }
    // What is not a stretch is still said.
    let [over, warnings] = judged("[limits]\nstretch = 2\n", vec![laid_from_the_top()]);
    assert_eq!((over, kind(&warnings[0])), (vec![], json!("flat_uvs")));
}

#[test]
fn a_palette_and_what_is_left_out_are_not_judged_by_a_strict_stretch() {
    let strict = "[limits]\nstretch = 1\nstretch_share = 0\n";
    assert_eq!(over(strict, vec![narrow(5.0)]).len(), 1);
    // Fewer than 16 pixels from side to side, one colour, and a gradient.
    let small = board(Vec2::ONE, Vec2::new(0.2, 0.05));
    assert_eq!(over(strict, vec![small]), []);
    assert_eq!(over(strict, vec![board(Vec2::ONE, Vec2::ZERO)]), []);
    assert_eq!(
        over(strict, vec![board(Vec2::ONE, Vec2::new(0.0, 0.5))]),
        []
    );
    let left_out = format!("{strict}\n[checks]\nleave_out = [\"wood\"]\n");
    assert_eq!(judged(&left_out, vec![narrow(5.0)]), [vec![], vec![]]);
}

#[test]
fn a_stretch_below_one_is_not_understood() {
    for (line, what) in [
        ("stretch = 0.9", "`stretch` is not a number from 1 up"),
        ("stretch = \"2\"", "`stretch` is not a number from 1 up"),
        ("stretch = [1, 2]", "`stretch` is not a number from 1 up"),
        (
            "stretch_share = -1",
            "`stretch_share` is not a number from 0 to 100",
        ),
        (
            "stretch_share = 101",
            "`stretch_share` is not a number from 0 to 100",
        ),
    ] {
        let project = project(&format!("[limits]\n{line}\n"));
        let folder = Folder::open(project.path()).unwrap();
        let error = project::limits(&folder).unwrap_err().to_string();
        assert!(error.contains(what) && error.contains("line 2"), "{error}");
    }
}

#[test]
fn what_a_model_has_is_the_least_that_lets_it_through() {
    let surfaces = vec![
        narrow(3.0),
        narrow(6.0),
        board(Vec2::new(2.0, 4.0), Vec2::new(2.0, 4.0)),
    ];
    let reading = reading(stool(surfaces, SQUARE));
    let project = project("");
    let folder = Folder::open(project.path()).unwrap();
    let facts = Facts::of(Path::new("stool.glb"), &reading, &folder).unwrap();
    let measures = Measures::of(&reading.model, &folder, Memory::default());
    let limits = |lines: &[(Kind, f64)]| {
        let lines = lines
            .iter()
            .map(|(kind, most)| (*kind, Some(Allowed::Most(*most))));
        ProjectLimits::default()
            .with(None, &lines.collect())
            .of(None)
    };
    let of = |lines: &[(Kind, f64)]| {
        let has = has(&limits(lines), &facts, &measures);
        [Kind::Stretch, Kind::StretchShare].map(|kind| has[&kind].as_f64().unwrap())
    };
    let is_near = |has: f64, expected: f64| assert!((has - expected).abs() < 0.01, "{has}");
    // A tenth of the surface at 3 times, and a tenth at 6: by the checks, none of it matters.
    let [times, share] = of(&[]);
    is_near(times, 1.0);
    is_near(share, 10.0);
    let [times, share] = of(&[(Kind::StretchShare, 15.0), (Kind::Stretch, 2.0)]);
    is_near(times, 3.0);
    is_near(share, 20.0);
    // With that number it goes through, and with less it does not.
    for (most, is_over) in [(times, false), (times - 0.1, true)] {
        let limits = limits(&[(Kind::StretchShare, 15.0), (Kind::Stretch, most)]);
        let over = limits.judge_measured(Path::new("stool.glb"), &facts, &measures);
        assert_eq!(!over.is_empty(), is_over, "{most}");
    }
}

/// The table of `docs/kassets-toml.md` is measured: a row by how many times, a column by share.
#[test]
fn the_demo_chair_goes_over_as_many_times_as_the_page_says() {
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let folder = Folder::open(&root.join("assets/demo")).unwrap();
    let reading = read_model(
        &folder,
        &folder.root().join("chair.glb"),
        &Limits::default(),
    );
    let reading = reading.unwrap();
    let mut measured = String::new();
    for times in ["1.5", "2", "3", "4"] {
        let row = ["5", "10", "25"].map(|share| {
            let lines = [(Kind::Stretch, times), (Kind::StretchShare, share)];
            let lines =
                lines.map(|(kind, most)| (kind, Some(Allowed::Most(most.parse().unwrap()))));
            let limits = ProjectLimits::default().with(None, &lines.into());
            let [over, _] = judged_by(&limits.of(None), &folder, "chair.glb", &reading);
            over.len().to_string()
        });
        measured += &format!("| {times} times | {} |\n", row.join(" | "));
    }
    let page = fs::read_to_string(root.join("docs/kassets-toml.md")).unwrap();
    assert!(page.contains(&measured), "the chair gives:\n{measured}");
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

/// A sign of 32 x 16 pixels, `size` metres, on the stool over its wood: the material 1.
fn with_sign(mut model: Model, size: Vec2) -> (Model, Signs) {
    let mut surface = board(size, size);
    surface.material = Some(1);
    surface
        .uv_sets
        .push([Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y].to_vec());
    model.meshes[0].surfaces.push(surface);
    model.materials.push(Material {
        name: "number".into(),
        base_color_map: Some(Map {
            texture: 1,
            channel: Channel::Rgb,
            uv_set: 1,
            uv_transform: Affine2::IDENTITY,
            wrap: [Wrap::Clamp; 2],
        }),
        ..Material::default()
    });
    model.textures.push(Texture {
        name: "number".into(),
        source: TextureSource::Embedded(png((32, 16)).into()),
        found: None,
    });
    let signed = Signed {
        image: "number.png".into(),
        pixels: [32, 16],
        under: Some(0),
    };
    (model, Signs::from([(1, signed)]))
}

/// The window judges the signs of a model as `ka validate` does: `density` leaves them out, and
/// `sign_texels` says what they have.
#[test]
fn the_window_judges_a_sign_as_validate_does() {
    let project = project("");
    let folder = Folder::open(project.path()).unwrap();
    // 160 pixels by metre, where the wood has 64.
    let (model, signs) = with_sign(stool(vec![narrow(1.0)], SQUARE), Vec2::new(0.2, 0.1));
    let reading = reading(model);
    let file = Path::new("stool.glb");
    let facts = Facts::of(file, &reading, &folder).unwrap();
    let measures = Measures::of(&reading.model, &folder, Memory::default());
    let measures = measures.with_signs(&reading.model, &signs);
    let changes = BTreeMap::from([
        (Kind::Density, Some(Allowed::Between(50.0, 64.0))),
        (Kind::SignTexels, Some(Allowed::Most(8.0))),
    ]);
    let limits = ProjectLimits::default().with(None, &changes).of(None);
    let once = limits.judge(
        file,
        &facts,
        &reading.model,
        &folder,
        &signs,
        Memory::default,
    );
    assert_eq!(once, []);
    assert_eq!(limits.judge_measured(file, &facts, &measures), once);
    let has = has(&ModelLimits::default(), &facts, &measures);
    assert_eq!(has[&Kind::SignTexels], 16);
    let density = has[&Kind::Density].as_array().unwrap();
    assert_eq!(density[0], density[1]);
    assert!(
        (density[0].as_f64().unwrap() - 64.0).abs() < 0.01,
        "{density:?}"
    );
}

/// A sign is left out of `density` alone: stretched, it is said as any picture.
#[test]
fn a_stretched_sign_is_said() {
    let project = project("[limits]\nstretch = 1.5\n");
    let folder = Folder::open(project.path()).unwrap();
    let limits = project::limits(&folder).unwrap().of(None);
    // 80 pixels by metre along it, 160 down it.
    let (model, signs) = with_sign(stool(vec![narrow(1.0)], SQUARE), Vec2::new(0.4, 0.1));
    let reading = reading(model);
    let file = Path::new("stool.glb");
    let facts = Facts::of(file, &reading, &folder).unwrap();
    let over = limits.judge(
        file,
        &facts,
        &reading.model,
        &folder,
        &signs,
        Memory::default,
    );
    assert_eq!(over.len(), 1, "{over:#?}");
    assert!(over[0].what.contains("\"number\""), "{}", over[0].what);
    let measures = Measures::of(&reading.model, &folder, Memory::default());
    let measures = measures.with_signs(&reading.model, &signs);
    assert_eq!(limits.judge_measured(file, &facts, &measures), over);
}
