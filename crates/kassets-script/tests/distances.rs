//! The picture of how far each place is from an edge and a hollow, of the models of scripts: see
//! docs/one-picture.md.

mod common;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use kassets_core::distances::{self, Distances};
use kassets_core::glam::{DVec2, Mat4, Vec2, Vec3};
use kassets_core::layout::Asked;
use kassets_core::model::{Mesh, Part, Surface};
use kassets_core::trust::Runnable;
use kassets_core::{Folder, Model};
use kassets_script::{Files, Limits, ScriptErrorKind, Stop};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The model of a script of the demo, with these settings.
fn demo(script: &str, typed: &[(&str, &str)]) -> Model {
    let folder = Folder::open(&root().join("assets/demo")).unwrap();
    let runnable = Runnable::named(&folder, &folder.root().join(script)).unwrap();
    let typed = typed
        .iter()
        .map(|(name, value)| ((*name).into(), (*value).into()));
    let asked = kassets_script::Asked {
        typed: typed.collect(),
        ..kassets_script::Asked::default()
    };
    let mut files = Files::default();
    // The corner takes some seconds without optimisation.
    let limits = Limits {
        time: Duration::from_secs(60),
        ..Limits::default()
    };
    let made = kassets_script::model(&runnable, &asked, &limits, &Stop::default(), &mut files);
    made.unwrap_or_else(|error| panic!("{script}: {error}"))
        .reading
        .model
}

fn painted(models: &[&Model], asked: Asked) -> Distances {
    Distances::of(models, asked, &|| true).unwrap_or_else(|why| panic!("{why}"))
}

const AT_512: Asked = Asked {
    density: 512,
    distances: None,
};

#[test]
fn the_distances_have_a_number_of_their_own() {
    let script = |picture: &str| {
        format!(
            "return ka.model({{ version = 1, picture = {picture}, make = function(s) \
             return ka.part('a', {{ ka.box(0.3, 0.2, 0.1) }}) end }})"
        )
    };
    let asked = |picture: &str| {
        let project = common::Project::new(&[("main.kasset", &script(picture))]);
        let made = project
            .model("main.kasset")
            .unwrap_or_else(|error| panic!("{error}"));
        (
            made.picture.expect("a picture is asked"),
            made.reading.model,
        )
    };
    let (own, model) = asked("{ density = 512, distances = 100 }");
    assert_eq!(
        own,
        Asked {
            density: 512,
            distances: Some(100)
        }
    );
    assert_eq!(painted(&[&model], own).by_metre, 100.0);
    // Without it, a quarter.
    let (quarter, model) = asked("{ density = 512 }");
    assert_eq!(quarter.distances, None);
    assert_eq!(painted(&[&model], quarter).by_metre, 128.0);
    // Within its limits.
    for (picture, says) in [
        (
            "{ density = 512, distances = 0 }",
            "\"distances\" of \"picture\" of ka.model is 0: from 1 to 4096",
        ),
        (
            "{ density = 512, distances = 12.5 }",
            "a whole number is asked for",
        ),
        (
            "{ density = 512, distance = 12 }",
            "has no \"distance\": it takes \"density\", \"settings\" and \"distances\"",
        ),
    ] {
        let error = common::error_of(&script(picture));
        assert_eq!(error.kind, ScriptErrorKind::Failed, "{picture}: {error}");
        assert!(error.what.contains(says), "{picture}: {error}");
    }
}

/// A strip that goes twice round and up, whose metres go back over the first turn on the second one.
fn folded() -> Model {
    let mut surface = Surface::default();
    let steps = 64;
    let mut spots = Vec::new();
    for step in 0..=2 * steps {
        let turned = step as f32 / steps as f32 * std::f32::consts::TAU;
        let along = if step <= steps {
            turned
        } else {
            2.0 * std::f32::consts::TAU - turned
        };
        let rise = turned / std::f32::consts::TAU * 0.2;
        for up in [0.0, 0.1] {
            surface
                .positions
                .push(Vec3::new(turned.cos(), rise + up, turned.sin()));
            spots.push(Vec2::new(along, up));
        }
    }
    for step in 0..2 * steps {
        let [low, high, next_low, next_high] = [0, 1, 2, 3].map(|at| step * 2 + at);
        surface
            .triangles
            .extend([[low, next_low, next_high], [low, next_high, high]]);
    }
    surface.uv_sets = vec![spots];
    Model {
        meshes: vec![Mesh {
            name: String::new(),
            surfaces: vec![surface],
        }],
        parts: vec![Part {
            name: String::new(),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(0),
            volume: None,
        }],
        ..Model::default()
    }
}

/// Shapes whose pictures may go over themselves: a line turned that goes out and in again, a bar
/// along a line that turns twice round, and a ring with a hole.
const SHAPES: &str = r#"
return ka.model({
	version = 1,
	make = function(s)
		local coil = ka.turned({
			{ 0.1, 0 }, { 0.2, 0 }, { 0.2, 0.02 }, { 0.05, 0.02 }, { 0.05, 0.04 }, { 0.2, 0.04 }, { 0.2, 0.06 },
		})
		local points = {}
		for at = 0, 8 do
			local turned = at * math.pi / 2
			local point = { 0.1 * math.cos(turned), at * 0.02, 0.1 * math.sin(turned) }
			if at > 0 and at < 8 then
				table.insert(point, 0.03)
			end
			table.insert(points, point)
		end
		local tube = ka.swept(points, { side = { 0, 1, 0 }, width = 0.02, height = 0.02, round = 0.009 })
		local ring = ka.extruded(ka.ring(0.2, 0.2, 0), 0.05, { holes = { ka.ring(0.1, 0.1, 0) } })
		return ka.part("shapes", {
			ka.part("coil", { coil }),
			ka.part("tube", { tube:move(0.5, 0, 0) }),
			ka.part("ring", { ring:move(1, 0, 0) }),
		})
	end,
})
"#;

/// How many texels two faces of one written mesh share, leaving out those whose middle is on a side
/// of each: two faces that touch there.
fn shared(distances: &Distances) -> usize {
    // Nearer to a side, in texels, a middle is on it.
    const ON_SIDE: f64 = 1e-5;
    let size = DVec2::new(distances.width.into(), distances.height.into());
    let mut twice = 0;
    for setting in &distances.settings {
        for written in &setting.meshes {
            // For each texel: whether it is on a side of each face that has it.
            let mut held: HashMap<(i64, i64), bool> = HashMap::new();
            for corners in written.corners.iter().flatten().flatten() {
                for corner in corners {
                    assert!(
                        corner.cmpge(Vec2::ZERO).all() && corner.cmple(Vec2::ONE).all(),
                        "{corner}"
                    );
                }
                let [a, b, c] = corners.map(|it| it.as_dvec2() * size);
                let area = (b - a).perp_dot(c - a);
                if area == 0.0 {
                    continue;
                }
                let low = a.min(b).min(c).floor();
                let high = a.max(b).max(c).ceil();
                for y in low.y as i64..high.y as i64 {
                    for x in low.x as i64..high.x as i64 {
                        let middle = DVec2::new(x as f64 + 0.5, y as f64 + 0.5);
                        let away = [(a, b), (b, c), (c, a)].map(|(from, to)| {
                            (to - from).perp_dot(middle - from) * area.signum() / from.distance(to)
                        });
                        let nearest = away[0].min(away[1]).min(away[2]);
                        if nearest < 0.0 {
                            continue;
                        }
                        let on_side = nearest <= ON_SIDE;
                        match held.get_mut(&(x, y)) {
                            None => {
                                held.insert((x, y), on_side);
                            }
                            Some(was) if *was && on_side => {}
                            Some(was) => {
                                twice += 1;
                                *was = false;
                            }
                        }
                    }
                }
            }
        }
    }
    twice
}

/// The points of the meshes as an export writes them today, each mesh that a part shows once; then
/// as they are written with their distances, a corner once for each place it has in the picture; and
/// how many of those the cuts add.
fn points(models: &[&Model], distances: &Distances) -> [usize; 3] {
    let [mut today, mut written, mut cut] = [0; 3];
    for (model, setting) in models.iter().zip(&distances.settings) {
        let shown: BTreeSet<usize> = model.parts.iter().filter_map(|part| part.mesh).collect();
        for mesh in shown {
            let surfaces = &model.meshes[mesh].surfaces;
            let used = surfaces.iter().map(|surface| {
                let corners = surface.triangles.iter().flatten();
                corners.collect::<BTreeSet<_>>().len()
            });
            today += used.sum::<usize>();
        }
        for mesh in &setting.meshes {
            let surfaces = &model.meshes[mesh.mesh].surfaces;
            for (surface, corners) in surfaces.iter().zip(&mesh.corners) {
                let mut places: BTreeMap<u32, BTreeSet<[u32; 2]>> = BTreeMap::new();
                for (triangle, corners) in surface.triangles.iter().zip(corners) {
                    let Some(corners) = corners else { continue };
                    for (point, corner) in triangle.iter().zip(corners) {
                        let bits = corner.to_array().map(f32::to_bits);
                        places.entry(*point).or_default().insert(bits);
                    }
                }
                written += places.values().map(BTreeSet::len).sum::<usize>();
                cut += places.values().map(|it| it.len() - 1).sum::<usize>();
            }
        }
    }
    [today, written, cut]
}

#[test]
fn no_two_faces_share_a_texel_of_the_distances() {
    let project = common::Project::new(&[("shapes.kasset", SHAPES)]);
    let shapes = project
        .model("shapes.kasset")
        .unwrap_or_else(|error| panic!("{error}"))
        .reading
        .model;
    let folded = folded();
    let chair = demo("chair.kasset", &[]);
    let corner = demo("corner/corner.kasset", &[]);
    for (name, model) in [
        ("A folded strip", &folded),
        ("Shapes", &shapes),
        ("Demo chair", &chair),
        ("Demo corner", &corner),
    ] {
        let distances = painted(&[model], AT_512);
        let [_, written, cut] = points(&[model], &distances);
        println!(
            "{name}: {} x {} at {} texels by metre, {written} points written, {cut} of them by cuts",
            distances.width, distances.height, distances.by_metre
        );
        assert_eq!(shared(&distances), 0, "{name}");
        if name == "A folded strip" {
            // Its second turn is apart from the first.
            assert!(cut > 0, "{name}");
        }
    }
}

/// What the distances add to the demo, at 512 texels by metre: the meshes that are written once for
/// each list of distances, and their points. The figures are in the page.
#[test]
fn what_the_distances_add_to_the_demo() {
    for (name, script, settings) in [
        ("Demo chair", "chair.kasset", vec![vec![]]),
        (
            "Demo corner",
            "corner/corner.kasset",
            vec![vec![], vec![("seed", "2")], vec![("lamp", "false")]],
        ),
    ] {
        let models: Vec<Model> = settings.iter().map(|typed| demo(script, typed)).collect();
        let models: Vec<&Model> = models.iter().collect();
        let start = Instant::now();
        let distances = painted(&models, AT_512);
        let took = start.elapsed();
        let shown: usize = models
            .iter()
            .map(|model| {
                let meshes = model.parts.iter().filter_map(|part| part.mesh);
                meshes.collect::<BTreeSet<_>>().len()
            })
            .sum();
        let written: usize = distances.settings.iter().map(|it| it.meshes.len()).sum();
        let [today, points, cut] = points(&models, &distances);
        println!(
            "{name}, {} settings: {} x {} at {} texels by metre, a reach of {:.4} m, in {took:?}; \
             {shown} meshes written {written} times, {today} points then {points}, {cut} of them by cuts",
            models.len(),
            distances.width,
            distances.height,
            distances.by_metre,
            distances.reach,
        );
        assert!(written >= shown && points >= today);
        assert_eq!(distances::reach(&models), distances.reach);
    }
}
