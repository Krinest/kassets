//! The volumes that a script carries: boxes that are placed as points are, and never drawn.

mod common;

use std::fs;
use std::path::Path;

use kassets_core::facts::Facts;
use kassets_core::glam::{Mat4, Quat, Vec3};
use kassets_core::model::{Mesh, Part, Volume, VolumeShape, Volumes};
use kassets_core::{Folder, Limits, Model, fbx, glb, read_model};
use tempfile::TempDir;

use common::{Project, made};
use kassets_script::ScriptErrorKind;

/// A room with the reach of its lamp, turned, and a shelf whose slot is mirrored with it.
const ROOM: &str = "return ka.part('room', {
	ka.box(4, 0.1, 4),
	ka.volume('reach', 0.4, 0.3, 0.2):turn('y', 30):move(1, 0.5, 0),
	ka.part('shelf', {
		ka.box(0.5, 0.02, 0.3),
		ka.volume('slot', 0.1, 0.2, 0.3):move(0.2, 0.1, 0),
	}):mirror('x'):move(-1, 0, 0),
})";

const VOLUMES: [&str; 2] = ["room/reach", "room/shelf/slot"];

#[track_caller]
fn model_of(make: &str) -> Model {
    made(make)
        .unwrap_or_else(|error| panic!("{error}"))
        .reading
        .model
}

/// The same room, with points where it has volumes.
fn with_points() -> Model {
    let points = ROOM
        .replace("ka.volume('reach', 0.4, 0.3, 0.2)", "ka.point('reach')")
        .replace("ka.volume('slot', 0.1, 0.2, 0.3)", "ka.point('slot')");
    model_of(&points)
}

#[track_caller]
fn part<'a>(model: &'a Model, path: &str) -> &'a Part {
    let at = model.part_at(path);
    &model.parts[at.unwrap_or_else(|| panic!("no {path}"))]
}

#[track_caller]
fn assert_near(one: Vec3, other: Vec3, what: &str) {
    assert!(one.distance(other) < 1e-4, "{what}: {one} and {other}");
}

/// Its corners, whatever order its axes give them.
#[track_caller]
fn assert_same_box(one: &Part, other: &Part, what: &str) {
    let [one, other] = [one, other].map(|part| part.volume_corners().expect(what));
    for corner in one {
        let nearest = other.iter().map(|it| it.distance(corner));
        let nearest = nearest.fold(f32::INFINITY, f32::min);
        assert!(nearest < 1e-4, "{what}: {corner} is not in {other:?}");
    }
}

/// The box around its corners, in the space of the model.
#[track_caller]
fn around(part: &Part) -> (Vec3, Vec3) {
    let corners = part.volume_corners().expect("a volume");
    let min = corners.iter().copied().reduce(Vec3::min).unwrap();
    let max = corners.iter().copied().reduce(Vec3::max).unwrap();
    (min, max)
}

fn written(model: &Model, home: &Path, name: &str) -> Vec<u8> {
    let path = home.join(name);
    if name.ends_with(".glb") {
        glb::write(model, &path, &glb::Options::default()).unwrap_or_else(|e| panic!("{e}"));
    } else {
        fbx::write(model, &path, false).unwrap_or_else(|e| panic!("{e}"));
    }
    fs::read(&path).unwrap()
}

fn has(bytes: &[u8], word: &str) -> bool {
    bytes.windows(word.len()).any(|it| it == word.as_bytes())
}

#[test]
fn a_volume_is_carried_and_not_drawn() {
    let model = model_of(ROOM);
    let reach = part(&model, "room/reach");
    assert_eq!(reach.mesh, None);
    let Some(Volume::Box(sides)) = reach.volume else {
        panic!("a box: {:?}", reach.volume);
    };
    assert_near(sides, Vec3::new(0.4, 0.3, 0.2), "reach");
    let slot = part(&model, "room/shelf/slot");
    assert_near(
        slot.volume_size().expect("a volume"),
        Vec3::new(0.1, 0.2, 0.3),
        "slot",
    );

    // Nothing else of the model is changed: no triangle, no mesh, no box around it.
    let points = with_points();
    let mut without = model.clone();
    for part in &mut without.parts {
        part.volume = None;
    }
    assert_eq!(without, points);
    assert_eq!(model.bounds(), points.bounds());

    // It is in the files, and only there.
    let home = TempDir::new().unwrap();
    let glb = written(&model, home.path(), "room.glb");
    assert!(has(&glb, "\"extras\":{\"kassets_volume\":["), "the GLB");
    let fbx = written(&model, home.path(), "room.fbx");
    assert!(has(&fbx, "KassetsVolume"), "the FBX");
    let glb = written(&points, home.path(), "points.glb");
    assert!(!has(&glb, "kassets_volume") && !has(&glb, "extras"));
    let fbx = written(&points, home.path(), "points.fbx");
    assert!(!has(&fbx, "KassetsVolume"));
}

#[test]
fn a_volume_is_read_again() {
    let model = model_of(ROOM);
    for name in ["room.glb", "room.fbx"] {
        let project = Project::new(&[(
            "house.kasset",
            &format!(
                "local room = ka.file('./{name}')
return ka.model({{ version = 1, make = function()
	return ka.part('house', {{ room:make():move(3, 0, 0) }})
end }})"
            ),
        )]);
        let folder = project.folder();
        written(&model, folder.root(), name);
        let path = folder.root().join(name);
        let back = read_model(&folder, &path, &Limits::default()).unwrap();
        let wrong = back.findings.iter().filter(|it| it.what.contains("volume"));
        assert_eq!(wrong.count(), 0, "{name}: {:?}", back.findings);
        for path in VOLUMES {
            let what = format!("{name}: {path}");
            let (own, read) = (part(&model, path), part(&back.model, path));
            assert_eq!(read.mesh, None, "{what}");
            assert_same_box(own, read, &what);
            let size = read.volume_size().expect(&what);
            assert_near(size, own.volume_size().unwrap(), &what);
        }

        // Placed by a script in a project that says it is twice as large: so is its volume.
        let scale = format!("[scale]\n\"{name}\" = 2\n");
        project.write("kassets.toml", scale.as_bytes());
        let house = project.model("house.kasset");
        let house = house
            .unwrap_or_else(|error| panic!("{error}"))
            .reading
            .model;
        for path in VOLUMES {
            let what = format!("{name}: {path}, placed");
            let placed = part(&house, &format!("house/{path}"));
            let own = part(&model, path);
            assert_near(
                placed.volume_size().expect(&what),
                own.volume_size().unwrap() * 2.0,
                &what,
            );
            let twice = Mat4::from_scale_rotation_translation(
                Vec3::splat(2.0),
                Quat::IDENTITY,
                Vec3::X * 3.0,
            );
            let expected = Part {
                world: twice * own.world,
                ..own.clone()
            };
            assert_same_box(&expected, placed, &what);
        }
    }
}

#[test]
fn a_volume_is_in_no_budget() {
    let project = Project::new(&[]);
    let folder: Folder = project.folder();
    let facts = |model: Model| {
        let reading = kassets_core::Reading::made(model, &folder);
        Facts::of(Path::new("room.kasset"), &reading, &folder).unwrap()
    };
    // A shape counts no more than a box.
    let shaped = ROOM.replace(
        "ka.volume('slot', 0.1, 0.2, 0.3)",
        "ka.volume('slot', ka.turned({ { 0.05, 0 }, { 0.05, 0.2 }, { 0, 0.2 } }))",
    );
    let shaped = facts(model_of(&shaped));
    let slot = shaped.parts.iter().find(|it| it.path == "room/shelf/slot");
    let slot = slot.expect("the slot");
    assert_eq!(slot.triangles, 0);
    assert!(
        slot.volume_triangles.is_some_and(|count| count > 12),
        "{slot:?}"
    );
    let (volumes, points) = (facts(model_of(ROOM)), facts(with_points()));
    for volumes in [&volumes, &shaped] {
        assert_eq!(volumes.triangles, points.triangles);
        assert_eq!(volumes.meshes, points.meshes);
        assert_eq!(volumes.size_m, points.size_m);
        assert_eq!(volumes.materials.len(), points.materials.len());
    }
    assert_eq!(volumes.triangles, points.triangles);
    assert_eq!(volumes.unique_triangles, points.unique_triangles);
    assert_eq!(volumes.meshes, points.meshes);
    assert_eq!(volumes.size_m, points.size_m);
    assert_eq!(volumes.materials.len(), points.materials.len());
    assert_eq!(volumes.textures.len(), points.textures.len());
    // A part as a point is, and said with its size.
    assert_eq!(volumes.parts.len(), points.parts.len());
    let reach = volumes.parts.iter().find(|it| it.path == "room/reach");
    let reach = reach.expect("the reach");
    assert_eq!((reach.triangles, reach.volume), (0, Some([0.4, 0.3, 0.2])));
    let point = points.parts.iter().find(|it| it.path == "room/reach");
    assert_eq!(point.expect("the point").volume, None);

    // What a model shows does not count them: many more than it may show are carried.
    let many = |thing: &str| {
        format!(
            "local shape = ka.box(1, 1, 1)
return ka.model({{ version = 1, make = function()
	local things = {{ ka.box(1, 1, 1) }}
	for at = 1, 200 do
		table.insert(things, {thing})
	end
	return ka.part('room', things)
end }})"
        )
    };
    let mut project = Project::new(&[
        (
            "volumes.kasset",
            &many("ka.volume('reach', shape:move(at, 0, 0))"),
        ),
        ("points.kasset", &many("ka.point('reach'):move(at, 0, 0)")),
        (
            "parts.kasset",
            &many("ka.part('reach', { shape:move(at, 0, 0) })"),
        ),
    ]);
    project.limits.shown = 1_000;
    project.model("volumes.kasset").unwrap();
    let error = project.model("parts.kasset").expect_err("too many shown");
    assert_eq!(error.kind, ScriptErrorKind::TooMuchMemory, "{error}");
    // But they are made: they are taken from what may be made, as the meshes are.
    project.limits.shown = u64::MAX;
    project.limits.shapes.triangles = 1_000;
    project.model("points.kasset").unwrap();
    let error = project.model("volumes.kasset").expect_err("too many made");
    assert_eq!(error.kind, ScriptErrorKind::TooMuchMemory, "{error}");
    assert!(error.what.contains("reach"), "{error}");
}

/// The volumes of a hook, each the same shape as a part named after it would show: turned, cut and
/// mirrored, and thick.
fn hook(as_volumes: bool) -> String {
    let shapes = [
        (
            "col_hook",
            "ka.turned({ { 0.05, 0 }, { 0.05, 0.3 }, { 0, 0.3 } }):turn('z', 90):move(0, 0.9, 0)",
        ),
        (
            "col_cut",
            "ka.box(0.4, 0.2, 0.2):cut({ 0.1, 0, 0 }, { 1, 0, 0 }):mirror('x'):move(0, 0.5, 0)",
        ),
        ("col_ring", "ka.extruded(ka.ring(0.3, 0.2, 0), 0.1)"),
    ];
    let things = shapes.map(|(name, shape)| match as_volumes {
        true => format!("ka.volume('{name}', {shape})"),
        false => format!("ka.part('{name}', {{ {shape} }})"),
    });
    format!(
        "return ka.part('hook', {{ ka.box(0.05, 1, 0.05), {}, ka.volume('reach', 0.1, 0.2, 0.3) }})",
        things.join(", ")
    )
}

/// The volume that the sign of its triangles says: above 0 when they look out.
fn signed(mesh: &Mesh) -> f32 {
    let mut volume = 0.0;
    for surface in &mesh.surfaces {
        for triangle in &surface.triangles {
            let [a, b, c] = triangle.map(|at| surface.positions[at as usize]);
            volume += a.dot(b.cross(c)) / 6.0;
        }
    }
    volume
}

#[track_caller]
fn shape_of(part: &Part) -> &VolumeShape {
    match &part.volume {
        Some(Volume::Shape(shape)) => shape,
        other => panic!("{}: no shape, but {other:?}", part.name),
    }
}

#[test]
fn a_volume_takes_any_shape() {
    let model = model_of(&hook(true));
    let drawn = model_of(&hook(false));
    for name in ["col_hook", "col_cut", "col_ring"] {
        let path = format!("hook/{name}");
        let (volume, part) = (part(&model, &path), part(&drawn, &path));
        assert_eq!(volume.mesh, None, "{name}");
        let shape = shape_of(volume);
        let mesh = &drawn.meshes[part.mesh.expect("drawn")];
        // The same triangles at the same places, with nothing of a material.
        assert_eq!(shape.mesh.triangle_count(), mesh.triangle_count(), "{name}");
        let (own, other) = (shape.mesh.bounds().unwrap(), mesh.bounds().unwrap());
        assert_near(own.min, other.min, name);
        assert_near(own.max, other.max, name);
        let surfaces = &shape.mesh.surfaces;
        assert!(
            surfaces
                .iter()
                .all(|it| it.material.is_none() && it.uv_sets.is_empty())
        );
        // They look out, after a mirror too.
        assert!(signed(&shape.mesh) > 0.0, "{name}");
        assert!(!shape.outline.is_empty(), "{name}");
        assert_near(
            volume.volume_size().unwrap(),
            other.size(),
            &format!("{name}: its size"),
        );
    }
    // Three lengths are a box, as before.
    let reach = part(&model, "hook/reach");
    assert_eq!(reach.volume, Some(Volume::Box(Vec3::new(0.1, 0.2, 0.3))));
    // Nothing of them is drawn: the model shows what the hook alone shows.
    let alone = model_of("return ka.part('hook', { ka.box(0.05, 1, 0.05) })");
    assert_eq!(model.meshes, alone.meshes);
    assert_eq!(model.bounds(), alone.bounds());

    for (written, said) in [
        (
            "ka.volume('reach', 1, 2)",
            "ka.volume: a box is given its width, its height and its depth",
        ),
        (
            "ka.volume('reach', ka.box(1, 1, 1), 2, 3)",
            "ka.volume: a shape is given alone: its height and its depth are its own",
        ),
        (
            "ka.volume('reach', ka.point('p'))",
            "a part: a shape, or a number is asked for",
        ),
    ] {
        let error = made(&format!("return ka.part('it', {{ {written} }})"));
        let error = error.expect_err(written);
        assert!(error.what.contains(said), "{written}: {error}");
    }
}

/// A bench, with what an engine collides with and the room it takes.
const BENCH: &str = "return ka.part('bench', {
	ka.box(1, 0.05, 0.3):move(0, 0.4, 0),
	ka.volume('col_seat', ka.box(1, 0.05, 0.3):move(0, 0.4, 0)),
	ka.volume('col_leg_left', ka.box(0.05, 0.4, 0.3):move(-0.45, 0.2, 0)),
	ka.volume('col_leg_right', ka.box(0.05, 0.4, 0.3):move(0.45, 0.2, 0)),
	ka.volume('reach', 1.2, 0.6, 0.5):move(0, 0.3, 0),
})";

const BENCH_VOLUMES: [&str; 4] = ["col_seat", "col_leg_left", "col_leg_right", "reach"];

fn written_as(model: &Model, home: &Path, name: &str, volumes: Volumes) -> Vec<u8> {
    let path = home.join(name);
    if name.ends_with(".glb") {
        let options = glb::Options {
            volumes,
            ..glb::Options::default()
        };
        glb::write(model, &path, &options).unwrap_or_else(|e| panic!("{e}"));
    } else {
        fbx::write_volumes(model, &path, false, volumes).unwrap_or_else(|e| panic!("{e}"));
    }
    fs::read(&path).unwrap()
}

#[test]
fn a_part_holds_several_volumes() {
    let model = model_of(BENCH);
    let bench = model.part_at("bench").unwrap();
    let held: Vec<&str> = model
        .parts
        .iter()
        .filter(|it| it.parent == Some(bench) && it.volume.is_some())
        .map(|it| it.name.as_str())
        .collect();
    assert_eq!(held, BENCH_VOLUMES);
    // Each one where its shape is.
    let left = shape_of(part(&model, "bench/col_leg_left"))
        .mesh
        .bounds()
        .unwrap();
    assert_near(left.min, Vec3::new(-0.475, 0.0, -0.15), "the left leg");
    // As many in a file, by their names.
    let home = TempDir::new().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    for name in ["bench.glb", "bench.fbx"] {
        written_as(&model, home.path(), name, Volumes::Meshes);
        let back = read_model(&folder, &home.path().join(name), &Limits::default()).unwrap();
        let bench = back.model.part_at("bench").unwrap();
        let held = back.model.parts.iter();
        let held = held.filter(|it| it.parent == Some(bench) && it.volume.is_some());
        let held: Vec<&str> = held.map(|it| it.name.as_str()).collect();
        assert_eq!(held, BENCH_VOLUMES, "{name}");
    }
}

#[test]
fn a_volume_read_again_is_a_volume() {
    let model = model_of(BENCH);
    let drawn = model_of("return ka.part('bench', { ka.box(1, 0.05, 0.3):move(0, 0.4, 0) })");
    for name in ["bench.glb", "bench.fbx"] {
        let project = Project::new(&[(
            "street.kasset",
            &format!(
                "local bench = ka.file('./{name}')
return ka.model({{ version = 1, make = function()
	return ka.part('street', {{ bench:make(), bench:make():mirror('x'):move(2, 0, 0):named('other') }})
end }})"
            ),
        )]);
        let folder = project.folder();
        written_as(&model, folder.root(), name, Volumes::Meshes);
        let back = read_model(&folder, &folder.root().join(name), &Limits::default()).unwrap();
        let wrong = back.findings.iter().filter(|it| it.what.contains("volume"));
        assert_eq!(wrong.count(), 0, "{name}: {:?}", back.findings);
        // Volumes still, and not parts that are drawn: the meshes are those of the bench alone.
        assert_eq!(back.model.meshes.len(), drawn.meshes.len(), "{name}");
        assert_eq!(
            back.model.triangle_count(),
            drawn.triangle_count(),
            "{name}"
        );
        for volume in BENCH_VOLUMES {
            let path = format!("bench/{volume}");
            let (own, read) = (part(&model, &path), part(&back.model, &path));
            let what = format!("{name}: {path}");
            assert_eq!(read.mesh, None, "{what}");
            let shape = shape_of(read);
            let (min, max) = {
                let bounds = shape.mesh.bounds().unwrap();
                (bounds.min, bounds.max)
            };
            let around = |part: &Part| {
                let bounds = match &part.volume {
                    Some(Volume::Shape(shape)) => shape.mesh.bounds().unwrap(),
                    _ => {
                        let corners = part.volume_corners().unwrap();
                        let local = corners.map(|it| part.world.inverse().transform_point3(it));
                        let min = local.iter().copied().reduce(Vec3::min).unwrap();
                        let max = local.iter().copied().reduce(Vec3::max).unwrap();
                        return (min, max);
                    }
                };
                (bounds.min, bounds.max)
            };
            let (own_min, own_max) = around(own);
            assert_near(min, own_min, &what);
            assert_near(max, own_max, &what);
            assert!(signed(&shape.mesh) > 0.0, "{what}");
        }
        // Placed by a script, they are carried; mirrored, they still look out.
        let street = project.model("street.kasset");
        let street = street
            .unwrap_or_else(|error| panic!("{error}"))
            .reading
            .model;
        assert_eq!(
            street.triangle_count(),
            2 * drawn.triangle_count(),
            "{name}"
        );
        for occurrence in ["street/bench", "street/other"] {
            let seat = part(&street, &format!("{occurrence}/col_seat"));
            assert!(signed(&shape_of(seat).mesh) > 0.0, "{name}: {occurrence}");
        }
    }
}

#[test]
fn a_file_counts_the_shapes_of_its_volumes() {
    // A file whose meshes are all volumes: they are kept, and counted as any mesh of a file.
    let cols = model_of(
        "return ka.part('cols', {
	ka.volume('col_box', ka.box(1, 1, 1)),
	ka.volume('col_ring', ka.extruded(ka.ring(0.3, 0.2, 0), 0.1)),
})",
    );
    let mut project = Project::new(&[(
        "street.kasset",
        "local cols = ka.file('./cols.glb')
return ka.model({ version = 1, make = function()
	return ka.part('street', { ka.box(1, 1, 1), cols:make() })
end })",
    )]);
    written_as(&cols, project.folder().root(), "cols.glb", Volumes::Meshes);
    project
        .model("street.kasset")
        .unwrap_or_else(|error| panic!("{error}"));
    // Room for the box of the street, not for the shapes of the file.
    project.limits.shapes.triangles = 20;
    let error = project
        .model("street.kasset")
        .expect_err("too many triangles");
    assert_eq!(error.kind, ScriptErrorKind::TooMuchMemory, "{error}");
    assert!(error.what.contains("cols.glb"), "{error}");
    assert!(error.what.contains("triangles"), "{error}");
}

#[test]
fn a_volume_follows_its_occurrence() {
    let project = Project::new(&[(
        "room.kasset",
        "local lamp = ka.model({ version = 1, make = function()
	return ka.part('lamp', { ka.box(0.2, 1, 0.2), ka.volume('reach', 0.4, 0.3, 0.2):move(0.3, 1, 0) })
end })
return ka.model({ version = 1, make = function()
	return ka.part('room', {
		lamp:make():named('lamp_door'),
		lamp:make():turn('y', 90):move(2, 0, 0):named('lamp_window'),
		lamp:make():mirror('x'):move(-2, 0, 0):named('lamp_bed'),
	})
end })",
    )]);
    let made = project.model("room.kasset");
    let model = made.unwrap_or_else(|error| panic!("{error}")).reading.model;
    let half = Vec3::new(0.2, 0.15, 0.1);
    // Turned a quarter around Y, its width goes along Z.
    let turned = Vec3::new(0.1, 0.15, 0.2);
    for (path, middle, half) in [
        ("room/lamp_door/reach", Vec3::new(0.3, 1.0, 0.0), half),
        ("room/lamp_window/reach", Vec3::new(2.0, 1.0, -0.3), turned),
        ("room/lamp_bed/reach", Vec3::new(-2.3, 1.0, 0.0), half),
    ] {
        let reach = part(&model, path);
        let (min, max) = around(reach);
        assert_near(min, middle - half, path);
        assert_near(max, middle + half, path);
        assert_near(reach.volume_size().unwrap(), Vec3::new(0.4, 0.3, 0.2), path);
    }
}

/// A tank of 16 sides, divided and turned: the points between its corners are on its faces, as near
/// as a rounding puts them.
const TANK: &str = "ka.turned({ { 0.5, 0 }, { 0.5, 1.2 } }, { sides = 16 }):divided(0.1):turn('x', 30):move(0.2, 0.6, 0)";

/// The same shape, as it is and as its convex form, once in a part and once in a mirror of it.
fn tanks() -> Model {
    model_of(&format!(
        "return ka.part('tanks', {{
	ka.part('tank', {{ ka.volume('plain', {TANK}), ka.volume('hull', {TANK}, {{ convex = true }}) }}),
	ka.part('other', {{ ka.volume('hull', {TANK}, {{ convex = true }}) }}):mirror('x'):move(3, 0, 0),
}})"
    ))
}

/// Each face looks out, with its normal, and every point of `held` is behind it or on it.
#[track_caller]
fn assert_convex(mesh: &Mesh, held: &[Vec3], what: &str) {
    let surface = &mesh.surfaces[0];
    for triangle in &surface.triangles {
        let [a, b, c] = triangle.map(|at| surface.positions[at as usize]);
        let normal = (b - a).cross(c - a).normalize();
        for corner in triangle {
            let given = surface.normals[*corner as usize];
            assert!(given.dot(normal) > 0.999, "{what}: {given} and {normal}");
        }
        for point in surface.positions.iter().chain(held) {
            let side = (*point - a).dot(normal);
            assert!(
                side < 1e-5,
                "{what}: {point} is {side} in front of {triangle:?}"
            );
        }
    }
    assert!(signed(mesh) > 0.0, "{what}");
}

#[test]
fn a_volume_around_a_tank_is_convex() {
    let model = tanks();
    let plain = shape_of(part(&model, "tanks/tank/plain"));
    let hull = part(&model, "tanks/tank/hull");
    let shape = shape_of(hull);
    // Its corners alone: those of its two rims.
    assert_eq!(
        hull.volume.as_ref().and_then(Volume::corner_count),
        Some(32)
    );
    assert!(plain.mesh.triangle_count() > shape.mesh.triangle_count());
    let points = &plain.mesh.surfaces[0].positions;
    assert_convex(&shape.mesh, points, "the tank");
    // As much room as the tank, that of 16 triangles of its rim 1.2 high.
    let room = 16.0 * 0.5 * 0.25 * (std::f32::consts::TAU / 16.0).sin() * 1.2;
    assert!(
        (signed(&shape.mesh) - room).abs() < 1e-4,
        "{}",
        signed(&shape.mesh)
    );
    assert!((signed(&plain.mesh) - room).abs() < 1e-4);
    // In a mirror, it still looks out.
    let other = part(&model, "tanks/other/hull");
    let mirrored: Vec<Vec3> = points
        .iter()
        .map(|it| *it * Vec3::new(-1.0, 1.0, 1.0))
        .collect();
    assert_convex(&shape_of(other).mesh, &mirrored, "the mirrored tank");

    // Written as any volume, a plain mesh with the normals of its faces, and read again as it was.
    let home = TempDir::new().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    for name in ["tanks.glb", "tanks.fbx"] {
        written_as(&model, home.path(), name, Volumes::Meshes);
        let back = read_model(&folder, &home.path().join(name), &Limits::default()).unwrap();
        let read = part(&back.model, "tanks/tank/hull");
        let what = format!("{name}: the tank");
        assert_eq!(
            read.volume.as_ref().and_then(Volume::corner_count),
            Some(32),
            "{what}"
        );
        assert_convex(&shape_of(read).mesh, points, &what);
    }
}

#[test]
fn the_convex_form_holds_every_point_of_the_shape() {
    // Turned, cut, bent, far from its pivot: whatever it is, open or with hollows.
    let shapes = [
        "ka.box(0.4, 0.2, 0.3):cut({ 0.1, 0, 0 }, { 1, 0, 0 }):turn('y', 17):move(40, -3, 12)",
        "ka.extruded(ka.ring(0.6, 0.3, 0, { sides = 40, soft = 4 }), 0.05):divided(0.02)",
        "ka.skin({ ka.ring(0.3, 0.3, 0, { sides = 12 }), ka.ring(0.1, 0.4, 1, { sides = 12 }) }, { open = 'end' })",
        "ka.turned({ { 0.2, 0 }, { 0.05, 0.1 }, { 0.3, 0.4 }, { 0, 0.5 } }, { sides = 9 }):turn('z', 80)",
        "ka.turned({ { 0.0005, 0 }, { 0.0005, 10 } }, { sides = 6 }):turn('z', 33)",
        "ka.box(0.00002, 0.00003, 0.00005):turn('x', 45)",
    ];
    for shape in shapes {
        let model = model_of(&format!(
            "return ka.part('it', {{ ka.volume('plain', {shape}), ka.volume('hull', {shape}, {{ convex = true }}) }})"
        ));
        let plain = shape_of(part(&model, "it/plain"));
        let hull = shape_of(part(&model, "it/hull"));
        let surface = &hull.mesh.surfaces[0];
        let largest = plain.mesh.surfaces[0].positions.iter();
        let largest = largest.map(|it| it.abs().max_element()).fold(0.0, f32::max);
        let near = kassets_core::model::tolerance(largest) as f32;
        for triangle in &surface.triangles {
            let [a, b, c] = triangle.map(|at| surface.positions[at as usize]);
            let normal = (b - a).cross(c - a).normalize();
            for point in &plain.mesh.surfaces[0].positions {
                let side = (*point - a).dot(normal);
                assert!(side <= near, "{shape}: {point} is {side} in front");
            }
        }
        // In f64, around a point of the shape: far from the pivot, the sums of f32 lose the millimetre.
        let room = |mesh: &Mesh| {
            let surface = &mesh.surfaces[0];
            let from = surface.positions[0].as_dvec3();
            let corners = surface.triangles.iter();
            let corners =
                corners.map(|it| it.map(|at| surface.positions[at as usize].as_dvec3() - from));
            corners
                .map(|[a, b, c]| a.dot(b.cross(c)) / 6.0)
                .sum::<f64>()
        };
        // Less by what the grid moves its corners by: half a step, some 2 µm at 40 m.
        assert!(room(&hull.mesh) >= room(&plain.mesh) - 1e-5, "{shape}");
        assert!(signed(&hull.mesh) > 0.0, "{shape}");
    }
}

#[test]
fn a_shape_of_too_many_corners_is_refused_and_says_what_to_do() {
    let error = made(
        "return ka.part('tank', {
	ka.volume('hull', ka.extruded(ka.ring(1, 1, 0, { sides = 200 }), 0.5), { convex = true }),
})",
    )
    .expect_err("400 corners");
    assert_eq!(error.kind, ScriptErrorKind::Failed, "{error}");
    assert_eq!(
        error.what,
        "the convex form of the volume \"hull\" has 400 corners, and an engine takes 255 at most: give the shape fewer sides",
    );
    // As it is, it is a volume: nothing counts its corners.
    model_of(
        "return ka.part('tank', { ka.volume('hull', ka.extruded(ka.ring(1, 1, 0, { sides = 200 }), 0.5)) })",
    );
}

#[test]
fn a_flat_shape_has_no_convex_form_and_is_refused() {
    // A plate of 10 µm, turned: thinner than what is near, 15 µm for a shape that reaches 2.5 m.
    let disc = "ka.extruded(ka.ring(1, 1, 0), 0.00001):turn('x', 30):move(2, 0, 0)";
    model_of(&format!(
        "return ka.part('sign', {{ ka.volume('flat', {disc}) }})"
    ));
    let error = made(&format!(
        "return ka.part('sign', {{ ka.volume('flat', {disc}, {{ convex = true }}) }})"
    ))
    .expect_err("flat");
    assert_eq!(error.kind, ScriptErrorKind::Failed, "{error}");
    assert_eq!(
        error.what,
        "the volume \"flat\" is flat, or nearly: it has no convex form. Give the shape some thickness, or leave out convex",
    );
    // A box is convex already: the option is for a shape alone.
    let error = made("return ka.volume('reach', 1, 2, 3, { convex = true })").expect_err("a box");
    assert!(
        error.what.contains("\"convex\" is only for a shape"),
        "{error}"
    );
}

#[test]
fn the_same_shape_gives_the_same_bytes() {
    let home = TempDir::new().unwrap();
    // Made again each time: nothing is kept from one to the other.
    let bytes = |name: &str| written_as(&tanks(), home.path(), name, Volumes::Meshes);
    for name in ["tanks.glb", "tanks.fbx"] {
        let first = bytes(name);
        assert!(has(&first, "hull"), "{name}");
        assert!(first == bytes(name), "{name}");
    }
}
