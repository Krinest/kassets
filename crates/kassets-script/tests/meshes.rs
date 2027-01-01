//! The meshes of a model that a script gives: which parts share one, and what a file holds of it.

mod common;

use std::collections::BTreeSet;
use std::fs;

use common::Project;
use kassets_core::changes::{Changes, Places, Said, Settings, Target, Tint};
use kassets_core::glam::Mat4;
use kassets_core::model::{Mesh, Model};
use kassets_core::solids::Budget;
use kassets_core::{Limits as ReadLimits, export, fbx, glb, read_model};
use kassets_script::{Limits, ScriptErrorKind};

/// A script whose own `make` is written, beside a box that is as wide as its setting.
fn with_box(make: &str) -> Model {
    let script = format!(
        "local wood = ka.material('wood', {{ tint = '#cdb48a' }})
        local box = ka.model({{
            version = 1,
            settings = {{ ka.length('width', 0.5, {{ min = 0.1, max = 1 }}) }},
            make = function(s) return ka.part('box', {{ ka.box(s.width, 1, 1):paint(wood) }}) end,
        }})
        return ka.model({{ version = 1, make = function()
            {make}
        end }})"
    );
    model(&Project::new(&[("main.kasset", &script)]))
}

fn model(project: &Project) -> Model {
    let made = project.model("main.kasset");
    made.unwrap_or_else(|error| panic!("{error}")).reading.model
}

/// The mesh of each part, in the order of the parts.
fn meshes(model: &Model) -> Vec<Option<usize>> {
    model.parts.iter().map(|part| part.mesh).collect()
}

#[test]
fn a_box_made_150_times_is_one_mesh() {
    let model = with_box(
        "local things = {}
        for i = 1, 150 do
            things[i] = box:make():move(2 * i, 0, 0):named('box_' .. i)
        end
        return ka.part('boxes', things)",
    );
    assert_eq!(model.meshes.len(), 1);
    assert_eq!(model.meshes[0].name, "box");
    assert_eq!(model.parts.len(), 151);
    assert!(model.parts[1..].iter().all(|part| part.mesh == Some(0)));
    // Each is still drawn, in its own place.
    assert_eq!(model.triangle_count(), 150 * 12);
    let last = model.part_at("boxes/box_150").unwrap();
    assert_eq!(model.parts[last].pivot().x, 300.0);
}

#[test]
fn two_settings_are_two_meshes() {
    let model = with_box(
        "return ka.part('boxes', {
            box:make({ width = 0.4 }),
            box:make({ width = 0.6 }),
            box:make({ width = 0.4 }),
        })",
    );
    assert_eq!(meshes(&model), [None, Some(0), Some(1), Some(0)]);
}

#[test]
fn the_same_shape_under_two_names_stays_two() {
    let model = with_box(
        "return ka.part('stool', {
            ka.part('seat', { ka.box(1, 1, 1) }),
            ka.part('foot', { ka.box(1, 1, 1) }),
        })",
    );
    assert_eq!(meshes(&model), [None, Some(0), Some(1)]);
    let names: Vec<&str> = model.meshes.iter().map(|mesh| mesh.name.as_str()).collect();
    assert_eq!(names, ["seat", "foot"]);
}

#[test]
fn the_same_shape_of_two_materials_stays_two() {
    let model = with_box(
        "local red = ka.material('red', { tint = '#a03028' })
        local function one(paint) return ka.part('box', { ka.box(1, 1, 1):paint(paint) }) end
        return ka.part('boxes', { one(wood), one(red), one(wood) })",
    );
    assert_eq!(meshes(&model), [None, Some(0), Some(1), Some(0)]);
}

#[test]
fn the_mirrored_ones_share_another_mesh() {
    let model = with_box(
        "return ka.part('boxes', {
            box:make(), box:make():mirror('x'), box:make(), box:make():mirror('x'),
        })",
    );
    let wanted = [None, Some(0), Some(1), Some(0), Some(1)];
    assert_eq!(meshes(&model), wanted);
}

#[test]
fn a_make_that_draws_numbers_is_not_shared() {
    let project = Project::new(&[(
        "main.kasset",
        "local post = ka.model({ version = 1, make = function()
            return ka.part('post', { ka.box(0.1, 1 + math.random(), 0.1) })
        end })
        return ka.model({ version = 1, make = function()
            local things = {}
            for i = 1, 5 do things[i] = post:make():move(i, 0, 0) end
            return ka.part('fence', things)
        end })",
    )]);
    let model = model(&project);
    let wanted = [None, Some(0), Some(1), Some(2), Some(3), Some(4)];
    assert_eq!(meshes(&model), wanted);
    let height = |part| model.part_bounds(part).unwrap().size().y.to_bits();
    let heights: BTreeSet<u32> = (1..6).map(height).collect();
    assert_eq!(heights.len(), 5);
}

/// Three chairs, each made for itself: a chair, its leg and the mirrored one are three meshes.
const ROW: &str = "\
local wood = ka.material('wood', { tint = '#cdb48a' })
local cloth = ka.material('cloth', { tint = '#2840a0', roughness = 0.9 })
local chair = ka.model({ version = 1, make = function()
	local leg = ka.part('leg', { ka.box(0.05, 0.4, 0.05):move(0.2, 0.2, 0):paint(wood) })
	return ka.part('chair', {
		ka.box(0.5, 0.1, 0.5):move(0, 0.45, 0):paint(cloth),
		ka.box(0.5, 0.5, 0.05):move(0, 0.75, -0.3):paint(wood),
		leg,
		leg:mirror('x'):named('other_leg'),
	})
end })
return ka.model({ version = 1, make = function()
	local things = {}
	for i = 1, 3 do
		things[i] = chair:make():turn('y', 30 * i):move(i, 0, 0):named('chair_' .. i)
	end
	return ka.part('row', things)
end })
";

/// What is drawn: each part by its path, with its place and all that its mesh holds.
fn drawn(model: &Model) -> Vec<(String, Mat4, Option<&Mesh>)> {
    let parts = model.parts.iter().enumerate();
    let parts = parts.map(|(at, part)| {
        let mesh = part.mesh.map(|mesh| &model.meshes[mesh]);
        (model.part_path(at), part.world, mesh)
    });
    parts.collect()
}

/// The same model whose parts share nothing.
fn apart(model: &Model) -> Model {
    let mut apart = model.clone();
    apart.meshes.clear();
    for part in &mut apart.parts {
        if let Some(mesh) = part.mesh {
            part.mesh = Some(apart.meshes.len());
            apart.meshes.push(model.meshes[mesh].clone());
        }
    }
    apart
}

#[test]
fn an_export_with_shared_meshes_reads_the_same() {
    let project = Project::new(&[("main.kasset", ROW)]);
    let shared = model(&project);
    let apart = apart(&shared);
    let folder = project.folder();
    for format in ["glb", "fbx"] {
        // What is read again, and the length of the file.
        let written = |model: &Model, name: &str| {
            let path = folder.root().join(format!("{name}.{format}"));
            if format == "glb" {
                glb::write(model, &path, &glb::Options::default()).unwrap();
            } else {
                fbx::write(model, &path, false).unwrap();
            }
            let reading = read_model(&folder, &path, &ReadLimits::default()).unwrap();
            assert_eq!(reading.findings, [], "{format}");
            (reading.model, fs::metadata(&path).unwrap().len())
        };
        let (with_shared, length) = written(&shared, "shared");
        let (with_apart, length_apart) = written(&apart, "apart");
        assert_eq!(with_apart.meshes.len(), 9, "{format}");
        assert_eq!(with_shared.meshes.len(), 3, "{format}");
        assert!(length < length_apart, "{format}: {length}");

        assert!(drawn(&with_shared) == drawn(&with_apart), "{format}");
        assert_eq!(with_shared.materials, with_apart.materials, "{format}");
        assert_eq!(with_shared.triangle_count(), shared.triangle_count());
        let (here, there) = (shared.bounds().unwrap(), with_shared.bounds().unwrap());
        let is_near =
            here.min.abs_diff_eq(there.min, 1e-5) && here.max.abs_diff_eq(there.max, 1e-5);
        assert!(is_near, "{format}: {here:?} is now {there:?}");
    }
}

#[test]
fn a_tint_on_one_of_those_that_share_changes_it_alone() {
    let project = Project::new(&[("main.kasset", ROW)]);
    let model = model(&project);
    let mut changes = Changes::default();
    let settings = Settings {
        tint: Some(Said::To(Tint([200, 90, 30]))),
        ..Settings::default()
    };
    changes.put(Target::Object("row/chair_2/leg".into()), settings);
    let looks = Places::of(&model).looks(&changes);
    let seen = export::as_seen(&model, &looks, &project.folder(), &ReadLimits::default());
    let seen = seen.unwrap().model;
    let mesh = |path: &str| seen.parts[seen.part_at(path).unwrap()].mesh.unwrap();
    let colour = |path: &str| {
        let material = seen.meshes[mesh(path)].surfaces[0].material.unwrap();
        seen.materials[material].base_color
    };
    assert_eq!(mesh("row/chair_1/leg"), mesh("row/chair_3/leg"));
    assert_ne!(mesh("row/chair_1/leg"), mesh("row/chair_2/leg"));
    assert_ne!(colour("row/chair_1/leg"), colour("row/chair_2/leg"));
    assert_eq!(
        colour("row/chair_1/other_leg"),
        colour("row/chair_2/other_leg")
    );
    assert_eq!(seen.meshes.len(), 4);
}

/// One post of so many boxes, of 12 triangles each, that is shown so many times.
fn fence(boxes: usize, posts: usize) -> Project {
    let script = format!(
        "return ka.model({{ version = 1, make = function()
            local boxes, posts = {{}}, {{}}
            for at = 1, {boxes} do boxes[at] = ka.box(0.1, 0.01, 0.1):move(0, at * 0.02, 0) end
            local post = ka.part('post', boxes)
            for at = 1, {posts} do posts[at] = post:move(at * 0.2, 0, 0) end
            return ka.part('fence', posts)
        end }})"
    );
    Project::new(&[("main.kasset", &script)])
}

#[test]
fn many_occurrences_show_more_than_is_made() {
    let mut project = fence(10, 100);
    project.limits.shapes.triangles = 200;
    let small = model(&project);
    assert_eq!(small.meshes.len(), 1);
    assert_eq!(small.meshes[0].triangle_count(), 10 * 12);
    assert_eq!(small.triangle_count(), 100 * 10 * 12);

    // With the limits of whoever runs a script.
    let project = fence(100, 2_000);
    let large = model(&project);
    assert_eq!(large.triangle_count(), 2_000 * 100 * 12);
    assert!(large.triangle_count() as u64 > Budget::default().triangles);
    // Its file holds one post, and opens.
    let folder = project.folder();
    let path = folder.root().join("fence.glb");
    glb::write(&large, &path, &glb::Options::default()).unwrap();
    let length = fs::metadata(&path).unwrap().len();
    assert!(length < 1 << 20, "{length}");
    let read = read_model(&folder, &path, &ReadLimits::default()).unwrap();
    assert_eq!(read.model.meshes.len(), 1);
    assert_eq!(read.model.triangle_count(), large.triangle_count());
}

/// More than a file may show, so whatever the limit of a script is: it is counted, and never made.
#[test]
fn too_many_shown_is_still_refused() {
    let error = fence(1_000, 5_000).model("main.kasset").unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::TooMuchMemory, "{error}");
    let wanted = "the part \"fence\" shows 60,000,000 triangles: ";
    assert!(error.what.contains(wanted), "{error}");
}

#[test]
fn the_most_that_is_shown_is_a_limit_of_its_own() {
    let mut project = fence(10, 100);
    project.limits.shown = 12_000;
    assert_eq!(model(&project).triangle_count(), 12_000);
    project.limits.shown = 11_999;
    let error = project.model("main.kasset").unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::TooMuchMemory, "{error}");
    let wanted = "the part \"fence\" shows 12,000 triangles: 11,999 at most";
    assert!(error.what.contains(wanted), "{error}");

    // A file that a script gives can be read again.
    let most = Limits::default().shown;
    assert!(most > Budget::default().triangles);
    assert!(most < ReadLimits::default().triangles);
}
