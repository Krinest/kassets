//! What is checked of the parts where they stand is kept from a judgement to the next: by count, never by a time,
//! and what is said is that of a judgement that knows nothing.

use std::fs;
use std::path::Path;

use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use kassets_core::boxes::Boxes;
use kassets_core::checking::{Checking, KnownMeshes};
use kassets_core::facts::{Facts, Memory};
use kassets_core::glam::{Affine2, Mat4, Vec2, Vec3};
use kassets_core::known_parts::{KnownParts, Looked};
use kassets_core::limits::{Measures, has};
use kassets_core::model::{
    Channel, Map, Material, Mesh, Model, Part, Surface, Texture, TextureSource, Wrap,
};
use kassets_core::project;
use kassets_core::solids::{Budget, Detail, cuboid};
use kassets_core::{Folder, Reading};
use tempfile::TempDir;

/// The meshes, by their places.
const GROUND: usize = 0;
const CRATE: usize = 1;
const LAMP: usize = 2;
const PLANK: usize = 3;
const NAIL: usize = 4;

/// The materials: the first one has a picture.
const WOOD: usize = 0;
const METAL: usize = 1;

/// How many crates there are, six in a row.
const CRATES: usize = 36;

const LIMITS: &str = "[limits]\napart = 0.002\ndensity = [100, 500]\nstretch = 3\n";

/// A box around the origin, whose picture is laid from its front, so many times along its width.
fn a_box(name: &str, sides: [f64; 3], material: usize, times: f32) -> Mesh {
    let budget = &mut Budget::default();
    let solid = cuboid(sides, 0.0, Detail::Fine, budget).unwrap();
    let mut surface = solid.surface(None, budget).unwrap();
    let laid = surface.positions.iter();
    let laid = laid.map(|at| Vec2::new((at.x + at.z) * times, at.y + at.z * 0.5));
    surface.uv_sets = vec![laid.collect()];
    Mesh {
        name: name.into(),
        surfaces: vec![Surface {
            material: Some(material),
            ..surface
        }],
    }
}

fn put(name: &str, mesh: usize, world: Mat4) -> Part {
    Part {
        name: name.into(),
        rank: 1,
        parent: None,
        local: world,
        world,
        mesh: Some(mesh),
        volume: None,
    }
}

fn at(x: f32, y: f32, z: f32) -> Mat4 {
    Mat4::from_translation(Vec3::new(x, y, z))
}

fn picture() -> Vec<u8> {
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(&[120; 64 * 64 * 3], 64, 64, ExtendedColorType::Rgb8)
        .unwrap();
    bytes
}

/// A ground, crates that stand on it half a metre from each other, a lamp that floats over them, a plank whose
/// picture is stretched, and a nail inside the first crate.
fn yard() -> Model {
    let grain = Map {
        texture: 0,
        channel: Channel::Rgb,
        uv_set: 0,
        uv_transform: Affine2::IDENTITY,
        wrap: [Wrap::Repeat; 2],
    };
    let mut parts = vec![put("ground", GROUND, at(0.0, -0.05, 0.0))];
    for index in 0..CRATES {
        let (row, column) = ((index / 6) as f32, (index % 6) as f32);
        let world = at(column * 1.5, 0.5, row * 1.5);
        parts.push(put(&format!("crate_{index}"), CRATE, world));
    }
    parts.push(put("lamp", LAMP, at(0.0, 3.0, 0.0)));
    parts.push(put("plank", PLANK, at(-3.0, 0.05, 0.0)));
    parts.push(put("nail", NAIL, at(0.0, 0.5, 0.0)));
    Model {
        parts,
        meshes: vec![
            a_box("ground", [30.0, 0.1, 30.0], METAL, 1.0),
            a_box("crate", [1.0; 3], WOOD, 1.0),
            a_box("lamp", [0.3; 3], METAL, 1.0),
            a_box("plank", [2.0, 0.1, 0.2], WOOD, 9.0),
            a_box("nail", [0.05; 3], METAL, 1.0),
        ],
        materials: vec![
            Material {
                name: "wood".into(),
                base_color_map: Some(grain),
                ..Material::default()
            },
            Material {
                name: "metal".into(),
                ..Material::default()
            },
        ],
        textures: vec![Texture {
            name: "wood".into(),
            source: TextureSource::Embedded(picture().into()),
            found: None,
        }],
        ..Model::default()
    }
}

/// A project, and what is known from a judgement to the next.
struct Judge {
    project: TempDir,
    meshes: KnownMeshes,
    parts: KnownParts,
}

impl Judge {
    fn new() -> Self {
        let judge = Self {
            project: tempfile::tempdir().unwrap(),
            meshes: KnownMeshes::default(),
            parts: KnownParts::default(),
        };
        judge.limit(LIMITS);
        judge
    }

    fn limit(&self, toml: &str) {
        fs::write(self.project.path().join("kassets.toml"), toml).unwrap();
    }

    /// What is said of a model and what it has, as text, with what had to be looked at for it. It is what is said
    /// from nothing, to the last digit.
    #[track_caller]
    fn judge(&self, model: &Model) -> (String, Looked) {
        let folder = Folder::open(self.project.path()).unwrap();
        let file = Path::new("yard.kasset");
        let numbers: Vec<String> = model.meshes.iter().map(Mesh::number).collect();
        let checking = Checking {
            known: &self.meshes,
            parts: &self.parts,
            numbers: &numbers,
            still_wanted: &|| true,
        };
        let before = self.parts.looked();
        let mut facts = Facts::counted(file, model, &folder, None, &Boxes::of(model)).unwrap();
        let done = facts.check(model, Vec::new(), &folder, &checking);
        assert!(done.is_some());
        let memory = Memory::default();
        let mut measures = Measures::after(model, &folder, memory, &checking).unwrap();
        measures.measure_apart_after(model, &facts, &checking);
        let after = self.parts.looked();

        let reading = Reading {
            model: model.clone(),
            findings: Vec::new(),
        };
        let whole = Facts::of(file, &reading, &folder).unwrap();
        let mut from_nothing = Measures::of(model, &folder, memory);
        from_nothing.measure_apart(model, &whole);

        let limits = project::limits(&folder).unwrap().of(None);
        let said = [(facts, measures), (whole, from_nothing)].map(|(facts, measures)| {
            let over = limits.judge_measured(file, &facts, &measures);
            let has = has(&limits, &facts, &measures);
            let said = serde_json::to_string_pretty(&(&facts, &over)).unwrap();
            format!("{said}\n{has:?}")
        });
        assert_eq!(said[0], said[1]);
        let [said, _] = said;
        let looked = Looked {
            pictures: after.pictures - before.pictures,
            planes: after.planes - before.planes,
            gaps: after.gaps - before.gaps,
        };
        (said, looked)
    }
}

/// The place of a crate among the parts.
fn crate_at(index: usize) -> usize {
    index + 1
}

#[test]
fn a_crate_that_moves_is_compared_with_what_is_near_it_alone() {
    let (judge, mut model) = (Judge::new(), yard());
    let (first, looked) = judge.judge(&model);
    // Each crate with the ground at least.
    assert!(looked.planes >= CRATES as u64, "{looked:?}");
    assert!(looked.gaps >= CRATES as u64, "{looked:?}");
    assert_eq!(judge.judge(&model), (first, Looked::default()));

    // Into the side of the next one: with that one and the ground, whose faces and points are compared, then with
    // the ground alone, which it touches.
    model.parts[crate_at(20)].world = at(3.75, 0.5, 4.5);
    let (said, looked) = judge.judge(&model);
    assert!(said.contains("share a plane"), "{said}");
    assert_eq!(looked.planes, 2, "{looked:?}");
    assert!((1..=4).contains(&looked.gaps), "{looked:?}");
    // It only slid: its picture lies as it did.
    assert_eq!(looked.pictures, 0);

    // Back where it was: the ground alone is near.
    model.parts[crate_at(20)].world = at(3.0, 0.5, 4.5);
    let (_, looked) = judge.judge(&model);
    assert_eq!(looked.planes, 1, "{looked:?}");
    assert!((1..=3).contains(&looked.gaps), "{looked:?}");
}

#[test]
fn what_is_judged_is_the_same_as_from_nothing() {
    let (judge, mut model) = (Judge::new(), yard());
    let (first, _) = judge.judge(&model);
    for said in ["\"stretched\"", "a piece of the part", "pixels by metre"] {
        assert!(first.contains(said), "{said}: {first}");
    }
    let (moved, lamp) = (crate_at(8), CRATES + 1);

    // A crate against the next one, to which it shares four corners.
    model.parts[moved].world = at(4.0, 0.5, 1.5);
    model.parts[moved + 1].world = at(5.0, 0.5, 1.5);
    let said = |change: &str, model: &Model| {
        let said = judge.judge(model).0;
        println!("{change}: {} bytes", said.len());
        said
    };
    said("side by side", &model);
    // Turned, then nearly into the next one.
    model.parts[moved].world = at(3.6, 0.5, 1.5) * Mat4::from_rotation_y(0.4);
    said("turned", &model);
    model.parts[moved].world = at(4.4, 0.5, 1.6);
    assert!(said("into another", &model).contains("share a plane"));
    // Hidden, as a part that shows nothing.
    model.parts[moved].mesh = None;
    said("hidden", &model);
    model.parts[moved].mesh = Some(CRATE);
    said("seen again", &model);
    // Taken away, so that the parts after it have other places, and put back at the end.
    let away = model.parts.remove(moved);
    said("taken away", &model);
    model.parts.push(away);
    said("put back", &model);
    // The lamp elsewhere, higher than the box of the model was: how near two points are one changes too.
    model.parts[lamp - 1].world = at(2.0, 6.0, 2.0);
    let higher = said("higher", &model);
    assert_ne!(higher, first);
    // The first crate, which the nail is inside.
    model.parts[crate_at(0)].world = at(-1.0, 0.5, -3.0);
    said("the nail alone", &model);
    // Another shape for all the crates, then another picture on the metal, and a clear wood.
    model.meshes[CRATE] = a_box("crate", [1.2, 1.0, 0.8], WOOD, 1.0);
    said("another shape", &model);
    model.materials[METAL].base_color_map = model.materials[WOOD].base_color_map.clone();
    said("another material", &model);
    model.materials[WOOD].transmission = 1.0;
    said("a clear one", &model);
    // Another size of the picture, whose name is the same.
    let mut wide = Vec::new();
    PngEncoder::new(&mut wide)
        .write_image(&[120; 128 * 32 * 3], 128, 32, ExtendedColorType::Rgb8)
        .unwrap();
    model.textures[0].source = TextureSource::Embedded(wide.into());
    said("another picture", &model);
    // Another limit, then what is left out.
    judge.limit("[limits]\napart = 0.5\nstretch = 1.5\nstretch_share = 5\n");
    said("another limit", &model);
    judge.limit("[limits]\napart = 0.001\n\n[checks]\nleave_out = [\"wood\"]\n");
    said("left out", &model);
}

/// What a hand does for long: the same crates pushed around, one at a time, into each other and away.
#[test]
fn a_crate_that_is_pushed_around_is_judged_as_from_nothing() {
    let (judge, mut model) = (Judge::new(), yard());
    judge.judge(&model);
    // The same numbers each time.
    let mut last = 7_u32;
    let mut next = |most: u32| {
        last = last.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (last >> 16) % most
    };
    for _ in 0..20 {
        let index = crate_at(next(CRATES as u32) as usize);
        // By quarters of a metre: some have their sides in one plane, or their corners at one place.
        let [x, z] = [(); 2].map(|()| next(30) as f32 * 0.25);
        let turned = Mat4::from_rotation_y(next(4) as f32 * std::f32::consts::FRAC_PI_4);
        model.parts[index].world = at(x, 0.5 + next(3) as f32 * 0.5, z) * turned;
        judge.judge(&model);
    }
}

#[test]
fn the_stretch_of_a_part_is_found_once() {
    let (judge, mut model) = (Judge::new(), yard());
    // Each of the five shapes once, for what is said, for what is measured, and for all the crates.
    let (_, looked) = judge.judge(&model);
    assert_eq!(looked.pictures, 5);
    assert_eq!(judge.judge(&model).1.pictures, 0);
    // One that is made longer, and no other.
    let longer = Mat4::from_scale(Vec3::new(5.0, 1.0, 1.0));
    model.parts[crate_at(3)].world = at(4.5, 0.5, -4.0) * longer;
    let (said, looked) = judge.judge(&model);
    assert!(
        said.contains("the part \\\"crate_3\\\" has the picture"),
        "{said}"
    );
    assert_eq!(looked.pictures, 1);
}

#[test]
fn a_part_that_goes_takes_what_was_found_of_it() {
    let (judge, model) = (Judge::new(), yard());
    judge.judge(&model);
    let (count, bytes) = (judge.parts.count(), judge.parts.bytes());
    let mut without = model.clone();
    without.parts.remove(crate_at(20));
    judge.judge(&without);
    assert!(judge.parts.count() < count);
    assert!(judge.parts.bytes() < bytes);
    // It is looked at again once it is back.
    let (_, looked) = judge.judge(&model);
    assert_eq!(looked.planes, 1, "{looked:?}");
    assert!(looked.gaps >= 1, "{looked:?}");

    // The next model has none of them but the ground, which is known once by each check, and its box.
    without.parts.truncate(1);
    judge.judge(&without);
    assert!(judge.parts.count() <= 4);
}

#[test]
fn a_judgement_that_is_given_up_keeps_what_it_found() {
    let (judge, model) = (Judge::new(), yard());
    let folder = Folder::open(judge.project.path()).unwrap();
    let numbers: Vec<String> = model.meshes.iter().map(Mesh::number).collect();
    let asked = std::cell::Cell::new(0);
    // Once some of the crates were compared with the ground.
    let still_wanted = || {
        asked.set(asked.get() + 1);
        asked.get() < 80
    };
    let checking = Checking {
        known: &judge.meshes,
        parts: &judge.parts,
        numbers: &numbers,
        still_wanted: &still_wanted,
    };
    let file = Path::new("yard.kasset");
    let mut facts = Facts::counted(file, &model, &folder, None, &Boxes::of(&model)).unwrap();
    let done = facts.check(&model, Vec::new(), &folder, &checking);
    assert!(done.is_none());
    let found = judge.parts.looked().planes;
    assert!(found > 0);
    // From nothing it takes that much more.
    let (_, looked) = judge.judge(&model);
    let whole = Judge::new().judge(&model).1;
    assert_eq!(looked.planes, whole.planes - found);
}
