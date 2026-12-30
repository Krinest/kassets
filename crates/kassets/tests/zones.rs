//! The zones of a variant through the real binary: they are parts like the others for `inspect`,
//! `render` and `export`. The variants are written here as a person would write them.

#[allow(dead_code)]
mod common;
#[path = "../../kassets-render/tests/images/compare.rs"]
#[allow(dead_code)]
mod compare;
#[path = "../../kassets-core/tests/shapes/mod.rs"]
#[allow(dead_code)]
mod shapes;

use std::fs;
use std::path::Path;
use std::process::Output;

use kassets_core::glam::{Mat4, Vec2, Vec3};
use kassets_core::model::{Material, Mesh, Part, Surface};
use kassets_core::zones::Shape;
use kassets_core::{Folder, Limits, Model, glb, read_model};
use serde_json::{Value, json};
use tempfile::TempDir;

use common::{document, run, text};

/// A project with models and variants.
struct Project(TempDir);

impl Project {
    fn new() -> Self {
        let project = TempDir::new().unwrap();
        fs::create_dir_all(project.path().join("kassets/variants")).unwrap();
        Self(project)
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    /// `chair.glb`: one object, one mesh and one material.
    fn with(made: &shapes::Made) -> Self {
        let project = Self::new();
        let mut surface = made.surface.clone();
        surface.material = Some(0);
        surface.normals = normals(&surface);
        let model = Model {
            parts: vec![Part {
                name: "chair".into(),
                rank: 1,
                parent: None,
                local: Mat4::IDENTITY,
                world: Mat4::IDENTITY,
                mesh: Some(0),
                volume: None,
            }],
            meshes: vec![Mesh {
                name: "chair".into(),
                surfaces: vec![surface],
            }],
            materials: vec![Material {
                name: "clay".into(),
                ..Material::default()
            }],
            ..Model::default()
        };
        let file = project.path().join("chair.glb");
        glb::write(&model, &file, &glb::Options::default()).unwrap();
        project
    }

    /// Writes the variant `Zoned` of a model, and gives its text.
    fn keep(&self, model: &str, changes: &str) -> String {
        let text = format!("version = 1\nname = \"Zoned\"\nmodel = \"{model}\"\n\n{changes}");
        fs::write(self.path().join("kassets/variants/zoned.toml"), &text).unwrap();
        text
    }

    #[track_caller]
    fn done(&self, args: &[&str]) -> Output {
        let output = run(self.path(), args);
        println!("$ ka {}\n{}", args.join(" "), text(&output.stderr));
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        output
    }

    /// What `inspect` says of the model with its variant.
    #[track_caller]
    fn inspect(&self, model: &str) -> Value {
        document(&self.done(&["inspect", model, "--variant", "Zoned", "--json"]))
    }

    /// How many pixels are more blue than anything else, and how many are more green, in the left
    /// half of the picture and in the right one.
    #[track_caller]
    fn seen(&self, model: &str, view: &str) -> [[usize; 2]; 2] {
        let options = ["--variant", "Zoned", "--driver", "software", "--force"];
        let output = ["--size", "128x128", "--output", "a.png", "--view", view];
        self.done(&[&["render", model][..], &options, &output].concat());
        let picture = compare::read(&self.path().join("a.png")).unwrap();
        let mut counts = [[0; 2]; 2];
        for (at, &[r, g, b, _]) in picture.rgba.as_chunks::<4>().0.iter().enumerate() {
            let is_right = usize::from(at as u32 % picture.width >= picture.width / 2);
            let [r, g, b] = [r, g, b].map(u32::from);
            counts[is_right][0] += usize::from(b > 40 && b > 2 * r.max(g));
            counts[is_right][1] += usize::from(g > 40 && g > 2 * r.max(b));
        }
        counts
    }
}

/// Of each vertex, from the faces around it.
fn normals(surface: &Surface) -> Vec<Vec3> {
    let mut normals = vec![Vec3::ZERO; surface.positions.len()];
    for triangle in &surface.triangles {
        let [a, b, c] = triangle.map(|at| surface.positions[at as usize]);
        for at in triangle {
            normals[*at as usize] += (b - a).cross(c - a);
        }
    }
    let normals = normals.into_iter();
    normals.map(|sum| sum.normalize_or(Vec3::Y)).collect()
}

/// A zone of the only object, with what is set on it.
fn zone(name: &str, steps: &str, says: &str) -> String {
    let on = format!("on = {{ object = \"chair\", zone = \"{name}\" }}");
    format!("[[change]]\n{on}\nsteps = [{steps}]\n{says}\n\n")
}

const BLUE: &str = "tint = \"#0000dc\"";
const GREEN: &str = "tint = \"#00a000\"";

/// The triangles of each part, by its path.
fn triangles(inspection: &Value) -> Vec<(&str, u64)> {
    let parts = inspection["parts"].as_array().unwrap();
    let parts = parts.iter().map(|part| {
        let path = part["path"].as_str().unwrap();
        (path, part["triangles"].as_u64().unwrap())
    });
    parts.collect()
}

fn count(made: &shapes::Made, piece: usize) -> u64 {
    made.pieces.iter().filter(|it| **it == piece).count() as u64
}

const DOWN: Vec3 = Vec3::NEG_Y;

/// A click on the top of the seat of blocks.
const SEAT: &str = "{ region = [0.1, 0.35, 0.05] }";

#[test]
fn a_zone_is_a_part_like_the_others() {
    let chair = shapes::block_chair(0.1, false);
    let project = Project::with(&chair);
    let layer = "roughness = 0.2\nmetallic = 0.0\n\n[[change.layer]]\nid = 1\nname = \"Dust\"\n\
                 strength = 0.1\nmask = \"from above\"\ntint = \"#0000dc\"";
    project.keep(
        "chair.glb",
        &zone("Seat", SEAT, &format!("{BLUE}\n{layer}")),
    );

    let found = project.inspect("chair.glb");
    let all = chair.surface.triangles.len() as u64;
    let seat = count(&chair, shapes::SEAT);
    let expected = [("chair", all - seat), ("chair/Seat", seat)];
    assert_eq!(triangles(&found), expected, "{found:#}");
    assert_eq!(found["triangles"], all);
    // Its material is its own, and the one of the object is as it was.
    let part = &found["parts"][1];
    assert_eq!(
        (&part["name"], &part["parent"]),
        (&json!("Seat"), &json!("chair"))
    );
    assert_eq!(part["materials"], json!(["clay - Seat"]));
    let materials = found["materials"].as_array().unwrap();
    let of = |key: &str| materials.iter().find(|it| it["key"] == key).unwrap();
    assert!((of("clay - Seat")["roughness"].as_f64().unwrap() - 0.2).abs() < 1e-6);
    assert!((of("clay")["roughness"].as_f64().unwrap() - 0.7).abs() < 1e-6);

    // It is drawn, and what is around it does not change.
    let [left, right] = project.seen("chair.glb", "top");
    assert!(left[0] > 300 && right[0] > 300);
    assert_eq!(project.seen("chair.glb", "back"), [[0; 2]; 2]);
}

/// The armchair is one closed mesh, whose seat melts into the rest.
#[test]
fn the_seat_is_found_again_on_another_mesh() {
    let chair = shapes::armchair();
    let made = [70, 40].map(|cells| chair.mesh(cells));
    // Clicked on the first mesh, and looked for on both.
    let first = Shape::new([&made[0].surface], Mat4::IDENTITY);
    let place = first.hit(Vec3::new(0.0, 2.0, 0.05), DOWN).unwrap().point;
    let step = format!("{{ region = [{}, {}, {}] }}", place.x, place.y, place.z);
    for made in &made {
        let project = Project::with(made);
        project.keep("chair.glb", &zone("Seat", &step, BLUE));
        let found = project.inspect("chair.glb");
        let found = triangles(&found);
        println!("{found:?}");
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].0, "chair/Seat");
        // The faces of these meshes are about of one size.
        let share = found[1].1 as f64 / count(made, chair.wanted) as f64;
        assert!((0.85..1.15).contains(&share), "{share:.2}");
    }
}

#[test]
fn two_sides_that_share_their_coordinates_are_told_apart() {
    // Two knobs on a board, and the same place of the picture for a side and the other.
    let x = [-0.5, -0.3, -0.1, 0.1, 0.3, 0.5];
    let y = [0.0, 0.1, 0.3];
    let z = [-0.3, -0.1, 0.1, 0.3];
    let mut made = shapes::blocks([&x, &y, &z], false, |x, y, z| match (x, y, z) {
        (_, 0, _) => Some(0),
        (1, _, 1) => Some(1),
        (3, _, 1) => Some(2),
        _ => None,
    });
    let places = made.surface.positions.iter();
    let coordinates = places.map(|p| Vec2::new(p.x.abs(), p.y + p.z)).collect();
    made.surface.uv_sets = vec![coordinates];
    let project = Project::with(&made);
    project.keep(
        "chair.glb",
        &zone("Knob", "{ region = [-0.22, 0.3, 0.05] }", BLUE),
    );

    // As it is exported: nothing of the other side is in it.
    let found = project.inspect("chair.glb");
    assert_eq!(triangles(&found)[1..], [("chair/Knob", count(&made, 1))]);
    // Seen from the front, +X is at the right.
    let [left, right] = project.seen("chair.glb", "front");
    assert!(left[0] > 50, "{left:?}");
    assert_eq!(right[0], 0);
}

/// A hundred faces, some of them as large as the seat.
#[test]
fn a_coarse_mesh_has_its_zones() {
    for other_way in [false, true] {
        let chair = shapes::block_chair(0.05, other_way);
        let project = Project::with(&chair);
        // The brush is far smaller than the face it is on, which it takes whole.
        let stroke = "{ paint = [[0.33, 0.6, 0.1]], radius = 0.02 }";
        let zones = [zone("Seat", SEAT, BLUE), zone("Arm", stroke, GREEN)].concat();
        project.keep("chair.glb", &zones);
        let found = project.inspect("chair.glb");
        let expected = [
            ("chair/Seat", count(&chair, shapes::SEAT)),
            ("chair/Arm", 1),
        ];
        assert_eq!(triangles(&found)[1..], expected, "{found:#}");
    }
}

#[test]
fn a_zone_that_finds_nothing_is_said() {
    let project = Project::with(&shapes::block_chair(0.1, false));
    let far = zone("Seat", "{ region = [0, 5, 0] }", BLUE);
    let kept = project.keep("chair.glb", &far);
    let lost = |found: &Value| {
        let variants = found["variants"].as_array().unwrap();
        assert_eq!(variants.len(), 1, "{found:#}");
        variants[0]["lost"].clone()
    };
    let gone = json!([{"object": "chair", "material": null, "zone": "Seat", "likely": null}]);
    let found = document(&project.done(&["inspect", "chair.glb", "--json"]));
    assert_eq!(lost(&found), gone);
    // The picture is made all the same.
    let drawn = [
        "render",
        "chair.glb",
        "--variant",
        "Zoned",
        "--driver",
        "software",
    ];
    let output = project.done(&[&drawn[..], &["--size", "64x64", "--json"]].concat());
    let findings = document(&output)["drawing_findings"].clone();
    let finding = &findings[0];
    assert_eq!(finding["kind"], "part_gone", "{findings:#}");
    assert_eq!(finding["place"], "zone `Seat` of object `chair`");
    assert_eq!(finding["object"], "chair");
    assert!(text(&output.stderr).contains("too far from the surface"));

    // Its object is gone: it is the object that is said.
    let away = far.replace("\"chair\"", "\"stool\"");
    project.keep("chair.glb", &away);
    let found = document(&project.done(&["inspect", "chair.glb", "--json"]));
    assert_eq!(lost(&found)[0]["object"], "stool");
    assert_eq!(lost(&found)[0].get("zone"), None);

    // Neither is dropped nor changed in the file.
    assert_eq!(project.keep("chair.glb", &far), kept);
    project.done(&["variants", "rename", "Zoned", "Far"]);
    let file = project.path().join("kassets/variants/zoned.toml");
    let text = fs::read_to_string(file).unwrap();
    assert_eq!(text, kept.replace("\"Zoned\"", "\"Far\""));
}

/// A plate that stands up, whose model is made by a script.
const PLATE: &str = "\
local wood = ka.material('wood', { tint = '#cdb48a' })

return ka.model({
	version = 1,
	settings = { ka.length('width', 1, { min = 0.5, max = 2 }) },
	make = function(s)
		return ka.part('chair', { ka.box(s.width, 1, 0.1):move(0, 0.5, 0):paint(wood) })
	end,
})
";

/// Both triangles of the front of the plate, whichever way its square is cut.
const FRONT: &str = "{ paint = [[0.3, 0.5, 0.05], [-0.3, 0.5, 0.05]], radius = 0.02 }";

#[test]
fn a_zone_is_written_in_the_file() {
    let project = Project::new();
    fs::write(project.path().join("plate.kasset"), PLATE).unwrap();
    project.keep("plate.kasset", &zone("Front", FRONT, BLUE));
    for file in ["plate.glb", "plate.fbx"] {
        project.done(&["export", "plate.kasset", "--variant", "Zoned", "--to", file]);
        let folder = Folder::open(project.path()).unwrap();
        let read = read_model(&folder, &folder.root().join(file), &Limits::default());
        let model = read.unwrap().model;
        let paths: Vec<String> = (0..model.parts.len())
            .map(|it| model.part_path(it))
            .collect();
        assert_eq!(paths, ["chair", "chair/Front"], "{file}");
        // Each triangle once, on its side.
        let surfaces = |part: usize| &model.meshes[model.parts[part].mesh.unwrap()].surfaces;
        let looks_ahead = |part: usize| {
            let world = model.parts[part].world;
            let corners = surfaces(part).iter().flat_map(|surface| {
                let all = surface.triangles.iter();
                all.map(move |it| {
                    it.map(|at| world.transform_point3(surface.positions[at as usize]))
                })
            });
            let ahead = corners.map(|[a, b, c]| (b - a).cross(c - a).normalize().z > 0.9);
            ahead.collect::<Vec<bool>>()
        };
        assert_eq!(looks_ahead(0), [false; 10], "{file}");
        assert_eq!(looks_ahead(1), [true; 2], "{file}");
        let color = |part: usize| {
            let material = surfaces(part)[0].material.unwrap();
            model.materials[material].base_color
        };
        let [plate, front] = [color(0), color(1)];
        assert!(
            front.z > 0.5 && front.x < 0.01 && front.y < 0.01,
            "{file}: {front}"
        );
        assert!(plate.x > plate.z && plate.z > 0.1, "{file}: {plate}");
        // Another program reads the size that the plate had.
        let size = model.bounds().unwrap().size();
        assert!(
            (size - Vec3::new(1.0, 1.0, 0.1)).length() < 1e-4,
            "{file}: {size}"
        );
    }
}

#[test]
fn a_later_zone_is_over_an_earlier_one() {
    let project = Project::new();
    fs::write(project.path().join("plate.kasset"), PLATE).unwrap();
    let front = zone("Front", FRONT, GREEN);
    // One of the two triangles of the front.
    let half = zone(
        "Half",
        "{ paint = [[0.3, 0.5, 0.05]], radius = 0.02 }",
        BLUE,
    );
    project.keep("plate.kasset", &[&*front, &*half].concat());
    let found = project.inspect("plate.kasset");
    let expected = [("chair", 10), ("chair/Front", 1), ("chair/Half", 1)];
    assert_eq!(triangles(&found), expected);
    let [left, right] = project.seen("plate.kasset", "front");
    assert!(left[0] + right[0] > 500 && left[1] + right[1] > 500);

    // The other way round, nothing is seen of the smaller one.
    project.keep("plate.kasset", &[&*half, &*front].concat());
    let found = project.inspect("plate.kasset");
    assert_eq!(triangles(&found), [("chair", 10), ("chair/Front", 2)]);
    let [left, right] = project.seen("plate.kasset", "front");
    assert_eq!((left[0], right[0]), (0, 0));
    assert!(left[1] > 500 && right[1] > 500);
}

/// An agent has no window: it reads where the object is, and types a place of it.
#[test]
fn a_zone_is_made_from_a_place_that_is_typed() {
    let chair = shapes::block_chair(0.1, false);
    let project = Project::with(&chair);
    let found = document(&project.done(&["inspect", "chair.glb", "--json"]));
    let own = json!({"min": [-0.4, 0.0, -0.4], "max": [0.4, 0.85, 0.5]});
    assert_eq!(found["parts"][0]["box"], own);

    let typed = format!("zone.Seat={{ object = \"chair\", steps = [{SEAT}], {BLUE} }}");
    let with = ["inspect", "chair.glb", "--json", "--set", &typed];
    let found = document(&project.done(&with));
    let seat = ("chair/Seat", count(&chair, shapes::SEAT));
    assert_eq!(triangles(&found)[1], seat);
    let drawn = [
        "render",
        "chair.glb",
        "--driver",
        "software",
        "--view",
        "top",
    ];
    let small = ["--size", "64x64", "--output", "a.png", "--force"];
    let [plain, zoned] = [&[][..], &["--set", &typed][..]].map(|more| {
        project.done(&[&drawn[..], &small, more].concat());
        compare::read(&project.path().join("a.png")).unwrap()
    });
    assert!(
        compare::Difference::between(&plain, &zoned)
            .unwrap()
            .changed
            > 300
    );
    // It comes over the one of the variant that has its name.
    project.keep("chair.glb", &zone("Seat", "{ region = [0, 5, 0] }", GREEN));
    let over = [&with[..], &["--variant", "Zoned"]].concat();
    assert_eq!(triangles(&document(&project.done(&over)))[1], seat);

    let refused = |command: &str, model: &str, set: &str, why: &str| {
        let output = run(project.path(), &[command, model, "--set", set]);
        let said = text(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{set}: {said}");
        assert!(said.contains(why), "{said}");
    };
    let none = "zone.Seat={ object = \"chair\" }";
    refused("inspect", "chair.glb", none, "steps");
    refused("inspect", "chair.glb", "width=2", "goes with a script");
    // No record would say it.
    fs::write(project.path().join("plate.kasset"), PLATE).unwrap();
    refused(
        "export",
        "plate.kasset",
        &typed,
        "the variant that holds it",
    );
}

/// The place goes by the object that the script names, whatever the size it is made at.
#[test]
fn a_zone_lives_through_another_setting() {
    let project = Project::new();
    fs::write(project.path().join("plate.kasset"), PLATE).unwrap();
    project.keep("plate.kasset", &zone("Front", FRONT, BLUE));
    for width in ["width=0.8", "width=2"] {
        let args = ["inspect", "plate.kasset", "--variant", "Zoned", "--json"];
        let found = document(&project.done(&[&args[..], &["--set", width]].concat()));
        assert_eq!(triangles(&found), [("chair", 10), ("chair/Front", 2)]);
        assert_eq!(found["variants"][0]["lost"], json!([]));
    }
}
