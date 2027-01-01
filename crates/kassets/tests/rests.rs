//! What the pieces of two parts rest on, as `docs/pieces.md` says it: in a build.

#[allow(dead_code)]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::{Value, json};
use tempfile::TempDir;

use common::{command, document, text};

const BUILD: &str = "kassets/build";
const ON: &str = "[modules]\ndestruction = true\n";

/// Courses of a wall, each a part of its own laid on the one under it, `gap` metres over it. `high` is the matter of
/// the upper ones.
fn wall(courses: usize, gap: f64, high: &str) -> String {
    let mut parts = String::new();
    for course in 0..courses {
        let matter = if course == 0 {
            "{ matter = concrete }"
        } else {
            high
        };
        let y = 0.125 + course as f64 * (0.25 + gap);
        parts.push_str(&format!(
            "\t\tka.part('course_{course}', {{ ka.box(1, 0.25, 0.25) }}, {matter}):move(0, {y}, 0),\n"
        ));
    }
    format!(
        "local concrete = ka.matter('concrete', {{ pieces = 0.2 }})
return ka.model({{ version = 1, make = function()
	return ka.part('wall', {{
{parts}	}})
end }})
"
    )
}

const BROKEN: &str = "{ matter = concrete }";

/// A crate that stands on the ground, a slab, and a yard that puts the one on the other.
const CRATE: &str = "\
local pine = ka.matter('pine', { pieces = 0.25 })
return ka.model({ version = 1, make = function()
	return ka.part('crate', { ka.box(0.5, 0.5, 0.5):move(0, 0.25, 0) }, { matter = pine })
end })
";
const SLAB: &str = "\
local concrete = ka.matter('concrete', { pieces = 0.5 })
return ka.model({ version = 1, make = function()
	return ka.part('slab', { ka.box(2, 0.25, 2):move(0, 0.125, 0) }, { matter = concrete })
end })
";
const YARD: &str = "\
local crate = require('./crate.kasset')
local slab = require('./slab.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		slab:make():named('slab'),
		crate:make():move(0.25, 0.25, -0.5):named('crate'),
	})
end })
";

struct Yard {
    project: TempDir,
    home: TempDir,
}

impl Yard {
    fn new(files: &[(&str, &str)]) -> Self {
        let yard = Self {
            project: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        };
        yard.put("kassets.toml", ON);
        for (name, content) in files {
            yard.put(name, content);
        }
        yard
    }

    fn at(&self, name: &str) -> PathBuf {
        self.project.path().join(name)
    }

    fn put(&self, name: &str, content: &str) {
        let path = self.at(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    /// As if the machine had so many cores.
    fn run(&self, cores: Option<usize>, args: &[&str]) -> Output {
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let mut command = command(binary, self.project.path(), &self.home);
        if let Some(cores) = cores {
            command.env("KASSETS_THREADS", cores.to_string());
        }
        let output = command.args(args).output().unwrap();
        println!("$ ka {}", args.join(" "));
        println!("{}{}", text(&output.stdout), text(&output.stderr));
        output
    }

    #[track_caller]
    fn builds(&self, script: &str) -> Value {
        let output = self.run(None, &["export", script, "--engine", "--json"]);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        document(&output)
    }

    fn index(&self) -> Value {
        serde_json::from_slice(&self.files()["index.json"]).unwrap()
    }

    /// The description of an output, by its identity.
    #[track_caller]
    fn output(&self, id: &str) -> Value {
        let index = self.index();
        let mut outputs = index["outputs"].as_array().unwrap().iter();
        let output = outputs.find(|it| it["id"] == id);
        let output = output.unwrap_or_else(|| panic!("no {id}: {index:#}"));
        let file = output["file"].as_str().unwrap();
        serde_json::from_slice(&self.files()[file]).unwrap()
    }

    /// The file of the pieces of an output.
    #[track_caller]
    fn pieces_file(&self, output: &str) -> Vec<u8> {
        let described = self.output(output);
        let mut files = self.files();
        files
            .remove(described["pieces"]["file"].as_str().unwrap())
            .unwrap()
    }

    /// What a part of an output was made from, and how many pieces it has, by the file of the pieces alone.
    #[track_caller]
    fn part(&self, output: &str, id: &str) -> (String, usize) {
        let file = self.pieces_file(output);
        let row = part_row(&file, id);
        let digits = file[row + 24..row + 56].iter();
        (
            digits.map(|byte| format!("{byte:02x}")).collect(),
            whole(&file, row + 12),
        )
    }

    /// The lowest and the highest corner of the box around the envelope of a piece of a part, in the space of its
    /// node, by the file of the pieces alone.
    #[track_caller]
    fn envelope_box(&self, output: &str, id: &str, piece: usize) -> [[f64; 3]; 2] {
        let file = self.pieces_file(output);
        let table = |table: usize| whole(&file, 12 + 8 * table);
        let row = part_row(&file, id);
        let piece = table(2) + 40 * (whole(&file, row + 8) + piece);
        let first = whole(&file, piece + 24);
        let corners = (first..first + whole(&file, piece + 28)).map(|point| {
            let at = table(10) + 12 * point;
            [0, 4, 8].map(|it| f64::from(f32::from_bits(whole(&file, at + it) as u32)))
        });
        let around = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
        corners.fold(around, |[low, high], it| {
            [
                std::array::from_fn(|axis| low[axis].min(it[axis])),
                std::array::from_fn(|axis| high[axis].max(it[axis])),
            ]
        })
    }

    /// The files of the build, by their paths, with what they hold.
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        let build = self.at(BUILD);
        let mut files = BTreeMap::new();
        for folder in ["", "outputs", "models", "pieces"] {
            let Ok(all) = fs::read_dir(build.join(folder)) else {
                continue;
            };
            for file in all.map(|it| it.unwrap().path()).filter(|it| it.is_file()) {
                let name = file.strip_prefix(&build).unwrap().to_str().unwrap();
                files.insert(name.to_owned(), fs::read(&file).unwrap());
            }
        }
        files
    }
}

/// A number of a file of pieces.
fn whole(file: &[u8], at: usize) -> usize {
    u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize
}

/// Where the row of a part is in a file of pieces.
#[track_caller]
fn part_row(file: &[u8], id: &str) -> usize {
    let table = |table: usize| whole(file, 12 + 8 * table);
    let mut rows = (0..whole(file, 16)).map(|row| table(0) + 56 * row);
    let row = rows.find(|&row| {
        let start = table(12) + whole(file, row);
        file[start..start + whole(file, row + 4)] == *id.as_bytes()
    });
    row.unwrap_or_else(|| panic!("no part {id}"))
}

/// One row of what two parts rest on.
#[derive(Debug)]
struct Row {
    pieces: [usize; 2],
    area: f64,
    centre: [f64; 3],
    way: [f64; 3],
}

/// The paths of the two parts, then the rows of their pieces, for each two parts of an output.
fn rests_of(output: &Value) -> Vec<([Value; 2], Vec<Row>)> {
    let all = output["rests"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let number = |row: &Value, at: usize| row[at].as_f64().unwrap();
    all.iter()
        .map(|two| {
            let paths = [0, 1].map(|end| two["between"][end]["path"].clone());
            let rows = two["pieces"].as_array().unwrap().iter().map(|row| {
                assert_eq!(row.as_array().unwrap().len(), 9, "{row}");
                Row {
                    pieces: [0, 1].map(|at| row[at].as_u64().unwrap() as usize),
                    area: number(row, 2),
                    centre: [3, 4, 5].map(|at| number(row, at)),
                    way: [6, 7, 8].map(|at| number(row, at)),
                }
            });
            (paths, rows.collect())
        })
        .collect()
}

fn is_up(row: &Row) -> bool {
    row.way[1] > 0.999
}

#[test]
fn a_block_between_two_gaps_rests_on_the_course_below() {
    let yard = Yard::new(&[("wall.kasset", &wall(2, 0.0, BROKEN))]);
    yard.builds("wall.kasset");
    let output = yard.output("wall");
    let rests = rests_of(&output);
    assert_eq!(rests.len(), 1, "{output:#}");
    let (paths, rows) = &rests[0];
    assert_eq!(paths, &[json!(["course_0"]), json!(["course_1"])]);
    let (low, under) = yard.part("wall", "course_0");
    let (high, over) = yard.part("wall", "course_1");
    let ends = &output["rests"][0]["between"];
    assert_eq!(ends[0]["made_from"], json!(low));
    assert_eq!(ends[1]["made_from"], json!(high));
    // Whichever of its neighbours are gone, each block of the upper course lies on the one below.
    for piece in 0..over {
        let on = rows.iter().filter(|row| row.pieces[1] == piece);
        assert!(on.clone().any(is_up), "{piece}: {rows:#?}");
        assert!(
            on.clone()
                .all(|row| row.pieces[0] < under && row.area > 0.0)
        );
    }
    // From the first part to the second, in the space of the first, on its top face.
    for row in rows {
        assert!(is_up(row), "{row:?}");
        assert!((row.centre[1] - 0.125).abs() < 0.001, "{row:?}");
        assert!(
            row.centre[0].abs() <= 0.5 && row.centre[2].abs() <= 0.125,
            "{row:?}"
        );
    }
    let area: f64 = rows.iter().map(|row| row.area).sum();
    assert!((area - 0.25).abs() < 0.0025, "{area}");
}

#[test]
fn rests_are_only_between_two_parts() {
    // Two shapes of one part, whose contacts are in the file of the pieces, and a part on them.
    let wall = "\
local concrete = ka.matter('concrete', { pieces = 0.2 })
return ka.model({ version = 1, make = function()
	return ka.part('wall', {
		ka.part('courses', {
			ka.box(1, 0.25, 0.25):move(0, 0.125, 0),
			ka.box(1, 0.25, 0.25):move(0, 0.375, 0),
		}, { matter = concrete }),
		ka.part('cap', { ka.box(1, 0.25, 0.25) }, { matter = concrete }):move(0, 0.625, 0),
	})
end })
";
    let yard = Yard::new(&[("wall.kasset", wall)]);
    yard.builds("wall.kasset");
    let rests = rests_of(&yard.output("wall"));
    assert_eq!(rests.len(), 1);
    let (paths, rows) = &rests[0];
    assert_eq!(paths, &[json!(["courses"]), json!(["cap"])]);
    assert!(!rows.is_empty() && rows.iter().all(is_up), "{rows:#?}");
    // Only the upper course bears the cap.
    assert!(
        rows.iter().all(|row| (row.centre[1] - 0.5).abs() < 0.001),
        "{rows:#?}"
    );
}

#[test]
fn a_gap_of_a_millimetre_rests_and_two_do_not() {
    let yard = Yard::new(&[("wall.kasset", &wall(2, 0.0009, BROKEN))]);
    yard.builds("wall.kasset");
    let rests = rests_of(&yard.output("wall"));
    assert_eq!(rests.len(), 1);
    assert!(rests[0].1.iter().all(is_up));
    let area: f64 = rests[0].1.iter().map(|row| row.area).sum();
    assert!((area - 0.25).abs() < 0.0025, "{area}");

    for gap in [0.0011, 0.002] {
        yard.put("wall.kasset", &wall(2, gap, BROKEN));
        yard.builds("wall.kasset");
        assert_eq!(yard.output("wall")["rests"], Value::Null, "{gap}");
    }
}

#[test]
fn an_edge_alone_is_no_rest() {
    // The upper block is beside the lower one: they meet along one edge.
    let blocks = wall(2, 0.0, BROKEN).replace("move(0, 0.375, 0)", "move(1, 0.375, 0)");
    let yard = Yard::new(&[("wall.kasset", &blocks)]);
    yard.builds("wall.kasset");
    let output = yard.output("wall");
    assert_eq!(output["rests"], Value::Null, "{output:#}");
}

/// The area of the rows that go up.
fn up(rows: &[Row]) -> f64 {
    rows.iter()
        .filter(|row| is_up(row))
        .map(|row| row.area)
        .sum()
}

/// What `ka inspect --pieces` says of what goes too deep to rest, `sunk`, or of what nearly touches, `near`: in
/// `--json`, and its line.
fn inspected(yard: &Yard, model: &str, field: &str) -> (Value, Option<String>) {
    let output = yard.run(None, &["inspect", model, "--pieces", "--json"]);
    assert_eq!(output.status.code(), Some(0));
    let said = document(&output)[field].clone();
    let page = text(&yard.run(None, &["inspect", model, "--pieces"]).stdout);
    let line = page
        .lines()
        .find(|line| line.starts_with(&format!("{field} ")));
    (said, line.map(str::to_owned))
}

#[test]
fn a_block_sunk_up_to_25_mm_rests_on_the_one_below() {
    // Laid in its mortar, whichever of its pieces is over a joint of the one below.
    let yard = Yard::new(&[("wall.kasset", &wall(2, -0.02, BROKEN))]);
    yard.builds("wall.kasset");
    let rests = rests_of(&yard.output("wall"));
    assert_eq!(rests.len(), 1);
    let area = up(&rests[0].1);
    // Sunk, pieces that lean go under each other at their joints: what they share is counted for each.
    assert!(area > 0.125 && area < 0.275, "{area}: {:#?}", rests[0].1);
    yard.put("wall.kasset", &wall(2, -0.0009, BROKEN));
    yard.builds("wall.kasset");
    assert_eq!(rests_of(&yard.output("wall")).len(), 1);

    // Deeper, nothing goes up: where the way out is a guess, a fixing says what holds there.
    yard.put("wall.kasset", &wall(2, -0.03, BROKEN));
    yard.builds("wall.kasset");
    let rests = rests_of(&yard.output("wall"));
    assert!(rests.iter().all(|(_, rows)| up(rows) == 0.0), "{rests:#?}");
    let (said, line) = inspected(&yard, "wall.kasset", "sunk");
    assert_eq!(said["count"], 1, "{said}");
    assert_eq!(said["deepest"], json!(["wall/course_0", "wall/course_1"]));
    let depth = said["depth"].as_f64().unwrap();
    assert!((depth - 0.03).abs() < 0.001, "{depth}");
    let line = line.unwrap_or_default();
    let wanted = "sunk       1 two parts go too deep into each other to rest, the deepest wall/course_0 and \
                  wall/course_1, 30 mm in";
    assert_eq!(line.trim_end(), wanted);
}

#[test]
fn a_beam_deep_in_a_wall_is_said_by_inspect_and_not_by_the_build() {
    let house = "\
local concrete = ka.matter('concrete', { pieces = 0.3 })
return ka.model({ version = 1, make = function()
	return ka.part('house', {
		ka.part('wall', { ka.box(0.5, 2, 2):move(-0.25, 1, 0) }, { matter = concrete }),
		ka.part('beam', { ka.box(1, 0.2, 0.2):move(0.4, 1.5, 0) }, { matter = concrete }),
	})
end })
";
    let yard = Yard::new(&[("house.kasset", house)]);
    let built = yard.builds("house.kasset");
    assert!(!built.to_string().contains("deep"), "{built:#}");
    let (said, line) = inspected(&yard, "house.kasset", "sunk");
    assert_eq!(
        said["deepest"],
        json!(["house/wall", "house/beam"]),
        "{said}"
    );
    assert!(said["depth"].as_f64().unwrap() > 0.05, "{said}");
    let line = line.unwrap_or_default();
    assert!(
        line.contains("the deepest house/wall and house/beam, "),
        "{line}"
    );
}

#[test]
fn a_part_that_does_not_break_rests_on_nothing() {
    let yard = Yard::new(&[("wall.kasset", &wall(2, 0.0, "{}"))]);
    yard.builds("wall.kasset");
    let output = yard.output("wall");
    assert_eq!(output["rests"], Value::Null, "{output:#}");
    assert!(output["pieces"].is_object());
}

#[test]
fn a_crate_rests_on_the_slab_of_the_yard_that_places_both() {
    let files = [
        ("crate.kasset", CRATE),
        ("slab.kasset", SLAB),
        ("yard.kasset", YARD),
    ];
    let yard = Yard::new(&files);
    yard.builds("yard.kasset");
    for alone in ["crate", "slab"] {
        assert_eq!(yard.output(alone)["rests"], Value::Null, "{alone}");
    }
    let output = yard.output("yard");
    let rests = rests_of(&output);
    assert_eq!(rests.len(), 1, "{output:#}");
    let (paths, rows) = &rests[0];
    assert_eq!(paths, &[json!(["slab", ""]), json!(["crate", ""])]);
    let ends = &output["rests"][0]["between"];
    assert_eq!(ends[0]["made_from"], json!(yard.part("slab", "").0));
    assert_eq!(ends[1]["made_from"], json!(yard.part("crate", "").0));
    // Under the crate, in the space of the slab.
    for row in rows {
        assert!(is_up(row), "{row:?}");
        assert!((row.centre[1] - 0.25).abs() < 0.001, "{row:?}");
        assert!((0.0..=0.5).contains(&row.centre[0]), "{row:?}");
        assert!((-0.75..=-0.25).contains(&row.centre[2]), "{row:?}");
    }
    let area: f64 = rows.iter().map(|row| row.area).sum();
    assert!((area - 0.25).abs() < 0.0025, "{area}");

    // The command finds the same, by the paths of the parts in the whole model.
    let output = yard.run(None, &["inspect", "yard.kasset", "--pieces", "--json"]);
    assert_eq!(output.status.code(), Some(0));
    let found = document(&output);
    let found = found["rests"].as_array().unwrap();
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0]["between"], json!(["yard/slab", "yard/crate"]));
    let pieces = found[0]["pieces"].as_array().unwrap();
    assert_eq!(pieces.len(), rows.len());
    for (row, its) in rows.iter().zip(pieces) {
        assert_eq!(json!(row.pieces), json!([its[0], its[1]]));
        assert!(
            (row.area - its[2].as_f64().unwrap()).abs() < 1e-5,
            "{row:?}: {its}"
        );
    }
    let page = text(
        &yard
            .run(None, &["inspect", "yard.kasset", "--pieces"])
            .stdout,
    );
    let line = format!(
        "rests      {}, between the pieces of 1 two parts",
        rows.len()
    );
    assert!(page.contains(&line), "{page}");
}

#[test]
fn rests_are_the_same_in_any_order_of_the_threads() {
    let files = [
        ("wall.kasset", wall(5, 0.0, BROKEN)),
        ("crate.kasset", CRATE.to_owned()),
        ("slab.kasset", SLAB.to_owned()),
        ("yard.kasset", YARD.to_owned()),
    ];
    let files = files
        .each_ref()
        .map(|(name, content)| (*name, content.as_str()));
    let built = |cores: usize| {
        let yard = Yard::new(&files);
        // A build is whole: both are in it.
        let asked = ["export", "wall.kasset", "yard.kasset", "--engine"];
        assert_eq!(yard.run(Some(cores), &asked).status.code(), Some(0));
        for id in ["wall", "yard"] {
            assert!(!rests_of(&yard.output(id)).is_empty(), "{id}");
        }
        yard.files()
    };
    let one = built(1);
    assert!(one == built(8));
    assert_eq!(
        rests_of(&serde_json::from_slice(&one["outputs/wall.json"]).unwrap()).len(),
        4
    );
}

#[test]
fn without_a_rest_the_description_is_the_same_to_the_byte() {
    let yard = Yard::new(&[("wall.kasset", &wall(2, 0.0, BROKEN))]);
    yard.builds("wall.kasset");
    let apart = Yard::new(&[("wall.kasset", &wall(2, 0.05, BROKEN))]);
    apart.builds("wall.kasset");
    let (with, without) = (yard.files(), apart.files());
    assert!(with["pieces/wall.pieces"] == without["pieces/wall.pieces"]);
    let described = text(&without["outputs/wall.json"]);
    assert!(!described.contains("rest"), "{described}");
    // But for the place of the upper course, it is what the one that touches says without its rests.
    let mut output = yard.output("wall");
    let fields = output.as_object_mut().unwrap();
    assert!(fields.remove("rests").is_some());
    let keys: Vec<&String> = fields.keys().collect();
    let other = apart.output("wall");
    let other_keys: Vec<&String> = other.as_object().unwrap().keys().collect();
    assert_eq!(keys, other_keys);
    output["nodes"][2]["position"] = json!([0, 0.425, 0]);
    assert_eq!(output, other);
}

#[test]
fn too_many_pieces_at_one_place_stop_the_build() {
    let heap = "\
local pine = ka.matter('pine', { pieces = 0.1 })
return ka.model({ version = 1, make = function()
	local boxes = {}
	for at = 1, 1000 do
		boxes[at] = ka.part('box_' .. at, { ka.box(0.1, 0.1, 0.2) }, { matter = pine })
	end
	return ka.part('heap', boxes)
end })
";
    let yard = Yard::new(&[("heap.kasset", heap)]);
    let output = yard.run(None, &["export", "heap.kasset", "--engine"]);
    assert_eq!(output.status.code(), Some(1));
    let error = text(&output.stderr);
    let wanted = "are too many at one place to find what rests on what: ";
    assert!(error.contains("the pieces of \"heap/box_"), "{error}");
    assert!(error.contains(wanted), "{error}");
    assert!(
        error.contains("put the parts apart, or give them larger pieces"),
        "{error}"
    );
    assert!(!yard.at(BUILD).exists());
}

#[test]
fn a_rest_in_a_mirror_is_mirrored() {
    // On a slope, the upper block off the middle of the lower one: a mirror across X changes the way and the pieces.
    let stack = "\
local concrete = ka.matter('concrete', { pieces = 0.2 })
return ka.model({ version = 1, make = function()
	return ka.part('stack', {
		ka.part('low', { ka.box(1, 0.25, 0.25):turn('z', 30) }, { matter = concrete }):move(0, 0.5, 0),
		ka.part('high', { ka.box(0.5, 0.25, 0.25):turn('z', 30) }, { matter = concrete })
			:move(0.0482051, 0.8165064, 0),
	})
end })
";
    let yard = "\
local stack = require('./stack.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		stack:make():named('plain'),
		stack:make():mirror('x'):move(3, 0, 0):named('turned'),
	})
end })
";
    let yard = Yard::new(&[("stack.kasset", stack), ("yard.kasset", yard)]);
    yard.builds("yard.kasset");
    assert_eq!(yard.output("yard")["rests"], Value::Null);
    // Each row where its two pieces are, as the file of the pieces has them, and the area of all.
    let rested = |id: &str, lean: f64| {
        let output = yard.output(id);
        let rests = rests_of(&output);
        assert_eq!(rests.len(), 1, "{id}");
        let (paths, rows) = &rests[0];
        assert_eq!(paths, &[json!(["low"]), json!(["high"])], "{id}");
        let nodes = output["nodes"].as_array().unwrap();
        let at = |node: &str| {
            let node = nodes.iter().find(|it| it["id"] == node).unwrap();
            assert_eq!(node["rotation"][3].as_f64(), Some(1.0), "{id}: {node}");
            [0, 1, 2].map(|axis| node["position"][axis].as_f64().unwrap())
        };
        let [low, high] = [at("low"), at("high")];
        let within = |[from, to]: [[f64; 3]; 2], place: [f64; 3]| {
            (0..3).all(|axis| (from[axis] - 0.002..=to[axis] + 0.002).contains(&place[axis]))
        };
        for row in rows {
            assert!(
                (row.way[0] - lean).abs() < 0.001 && (row.way[1] - 0.866).abs() < 0.001,
                "{id}: {row:?}"
            );
            let under = yard.envelope_box(id, "low", row.pieces[0]);
            assert!(within(under, row.centre), "{id}: {row:?} {under:?}");
            let centre = std::array::from_fn(|axis| row.centre[axis] + low[axis] - high[axis]);
            let over = yard.envelope_box(id, "high", row.pieces[1]);
            assert!(within(over, centre), "{id}: {row:?} {over:?}");
        }
        rows.iter().map(|row| row.area).sum::<f64>()
    };
    let area = rested("stack", -0.5);
    assert!((area - 0.125).abs() < 0.002, "{area}");
    let its_area = rested("stack~mirrored", 0.5);
    assert!((its_area - area).abs() < 0.002, "{its_area}, {area}");
}

#[test]
fn rests_do_not_depend_on_where_the_output_is_placed() {
    let wall = wall(5, 0.0, BROKEN);
    let yard = "\
local wall = require('./wall.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', { wall:make():turn('y', 30):move(12.3, 0, 7.7):named('wall') })
end })
";
    let alone = Yard::new(&[("wall.kasset", &wall)]);
    alone.builds("wall.kasset");
    let placed = Yard::new(&[("wall.kasset", &wall), ("yard.kasset", yard)]);
    placed.builds("yard.kasset");
    assert_eq!(rests_of(&alone.output("wall")).len(), 4);
    let [one, other] = [&alone, &placed].map(|it| it.files()["outputs/wall.json"].clone());
    assert!(one == other, "{}\n{}", text(&one), text(&other));
}

/// A crate of pine, as [`CRATE`], placed in a yard as it says.
fn crates(yard: &str) -> Yard {
    Yard::new(&[("crate.kasset", CRATE), ("yard.kasset", yard)])
}

#[test]
fn a_crate_rests_on_another_one_of_the_same_model() {
    let yard = crates(
        "\
local crate = require('./crate.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', { crate:make():named('low'), crate:make():move(0, 0.5, 0):named('high') })
end })
",
    );
    yard.builds("yard.kasset");
    assert_eq!(yard.output("crate")["rests"], Value::Null);
    let output = yard.output("yard");
    let rests = rests_of(&output);
    assert_eq!(rests.len(), 1, "{output:#}");
    let (paths, rows) = &rests[0];
    assert_eq!(paths, &[json!(["low", ""]), json!(["high", ""])]);
    let made_from = json!(yard.part("crate", "").0);
    let ends = &output["rests"][0]["between"];
    assert_eq!(
        [&ends[0]["made_from"], &ends[1]["made_from"]],
        [&made_from; 2]
    );
    assert!((up(rows) - 0.25).abs() < 0.0025, "{rows:#?}");
    // On the top of the lower one, in its space.
    assert!(rows.iter().all(|row| (row.centre[1] - 0.5).abs() < 0.001));
}

#[test]
fn a_course_of_a_wall_in_a_yard_rests_three_models_down() {
    let course = "\
local concrete = ka.matter('concrete', { pieces = 0.2 })
return ka.model({ version = 1, make = function()
	return ka.part('course', { ka.box(1, 0.25, 0.25):move(0, 0.125, 0) }, { matter = concrete })
end })
";
    let wall = "\
local course = require('./course.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('wall', { course:make():named('low'), course:make():move(0, 0.25, 0):named('high') })
end })
";
    let yard = "\
local slab = require('./slab.kasset')
local wall = require('./wall.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', { slab:make():named('slab'), wall:make():move(0, 0.25, 0):named('wall') })
end })
";
    let files = [
        ("course.kasset", course),
        ("wall.kasset", wall),
        ("slab.kasset", SLAB),
        ("yard.kasset", yard),
    ];
    let yard = Yard::new(&files);
    yard.builds("yard.kasset");
    let course = json!(yard.part("course", "").0);
    // The wall says its courses, and the yard what the lower one rests on, through the wall.
    for (id, paths) in [
        ("wall", [json!(["low", ""]), json!(["high", ""])]),
        ("yard", [json!(["slab", ""]), json!(["wall", "low", ""])]),
    ] {
        let output = yard.output(id);
        let rests = rests_of(&output);
        assert_eq!(rests.len(), 1, "{id}: {output:#}");
        assert_eq!(rests[0].0, paths, "{id}");
        assert_eq!(output["rests"][0]["between"][1]["made_from"], course);
        assert!(
            (up(&rests[0].1) - 0.25).abs() < 0.0025,
            "{id}: {:#?}",
            rests[0].1
        );
    }
}

#[test]
fn a_part_rests_on_the_part_that_holds_it() {
    let base = "\
local concrete = ka.matter('concrete', { pieces = 0.2 })
return ka.model({ version = 1, make = function()
	return ka.part('base', {
		ka.box(1, 0.25, 0.25):move(0, 0.125, 0),
		ka.part('top', { ka.box(1, 0.25, 0.25) }, { matter = concrete }):move(0, 0.375, 0),
	}, { matter = concrete })
end })
";
    let yard = Yard::new(&[("base.kasset", base)]);
    yard.builds("base.kasset");
    let output = yard.output("base");
    let rests = rests_of(&output);
    assert_eq!(rests.len(), 1, "{output:#}");
    let (paths, rows) = &rests[0];
    assert_eq!(paths[0], json!([""]));
    assert!(paths[1].to_string().contains("top"), "{paths:?}");
    assert!((up(rows) - 0.25).abs() < 0.0025, "{rows:#?}");
    assert!(rows.iter().all(|row| (row.centre[1] - 0.25).abs() < 0.001));
}

#[test]
fn two_parts_that_nearly_touch_are_said_with_their_gap() {
    // A course laid 2 mm too high rests on nothing, and falls in a game: the build says nothing of it.
    let yard = Yard::new(&[("wall.kasset", &wall(2, 0.002, BROKEN))]);
    yard.builds("wall.kasset");
    assert_eq!(yard.output("wall")["rests"], Value::Null);
    let (said, line) = inspected(&yard, "wall.kasset", "near");
    assert_eq!(said["count"], 1, "{said}");
    assert_eq!(said["nearest"], json!(["wall/course_0", "wall/course_1"]));
    let gap = said["gap"].as_f64().unwrap();
    assert!((gap - 0.002).abs() < 1e-5, "{gap}");
    let wanted = "near       1 two parts nearly touch and rest on nothing, the nearest wall/course_0 and \
                  wall/course_1, 2 mm apart";
    assert_eq!(line.unwrap_or_default().trim_end(), wanted);

    // Resting, or further than 5 mm, nothing is said.
    for gap in [0.0009, 0.006] {
        yard.put("wall.kasset", &wall(2, gap, BROKEN));
        let (said, line) = inspected(&yard, "wall.kasset", "near");
        assert_eq!(said, Value::Null, "{gap}");
        assert_eq!(line, None, "{gap}");
    }
}

#[test]
fn two_parts_that_rest_elsewhere_are_not_said_near() {
    // The upper course is of two blocks: one lies on the course below, the other is 2 mm over it.
    let wall = "\
local concrete = ka.matter('concrete', { pieces = 0.2 })
return ka.model({ version = 1, make = function()
	return ka.part('wall', {
		ka.part('course_0', { ka.box(1, 0.25, 0.25) }, { matter = concrete }):move(0, 0.125, 0),
		ka.part('course_1', {
			ka.box(0.5, 0.25, 0.25):move(-0.25, 0, 0),
			ka.box(0.5, 0.25, 0.25):move(0.25, 0.002, 0),
		}, { matter = concrete }):move(0, 0.375, 0),
	})
end })
";
    let yard = Yard::new(&[("wall.kasset", wall)]);
    yard.builds("wall.kasset");
    assert_eq!(rests_of(&yard.output("wall")).len(), 1);
    let (said, _) = inspected(&yard, "wall.kasset", "near");
    assert_eq!(said, Value::Null);

    // A leaf hung 3 mm from its post is held there by its hinge.
    let gate = |hinge: &str| {
        format!(
            "\
local timber = ka.matter('timber', {{ pieces = 0.2 }})
return ka.model({{ version = 1, make = function()
	local post = ka.part('post', {{ ka.box(0.12, 1.4, 0.12) }}, {{ matter = timber }})
	local leaf = ka.part('leaf', {{ ka.box(1, 1, 0.04):move(0.5, 0, 0) }}, {{ matter = timber }})
	return ka.part('gate', {{
		post:move(0, 0.7, 0),
		leaf:move(0.063, 0.7, 0),
		{hinge}
	}})
end }})
"
        )
    };
    let hinge = "ka.point('hinge', { role = 'hinge' }):holds('post', 'leaf'):move(0.0615, 1.1, 0),";
    yard.put("gate.kasset", &gate(""));
    let (said, _) = inspected(&yard, "gate.kasset", "near");
    assert_eq!(said["nearest"], json!(["gate/post", "gate/leaf"]), "{said}");
    let gap = said["gap"].as_f64().unwrap();
    assert!((gap - 0.003).abs() < 1e-5, "{gap}");
    yard.put("gate.kasset", &gate(hinge));
    let (said, _) = inspected(&yard, "gate.kasset", "near");
    assert_eq!(said, Value::Null);
}

#[test]
fn a_lintel_rests_on_both_ends_alike() {
    // Each block goes 0.5 mm into the next one of its course: the first of two keeps what they share, so the outer block
    // on the left keeps a strip under the end of the lintel, and the inner one on the right.
    let door = r##"--!strict
-- lintel.kasset: a lintel on two courses of blocks, each block 0.5 mm into the next one of its course.
local stone = ka.material("sandstone", { tint = "#c8b48a" })
local blocks = ka.matter("stone", { pieces = 3 })
local lumps = ka.matter("stone_lumps", { pieces = 0.12 })
local E = 0.0005

local function block(a: number, b: number): Thing
	return ka.box(b - a + 2 * E, 0.25, 0.2):move((a + b) / 2, 0.125, 0):paint(stone)
end

return ka.model({
	version = 1,
	make = function()
		return ka.part("door", {
			ka.part("course", { block(-1.0, -0.6), block(-0.6, -0.4), block(0.4, 0.6), block(0.6, 1.0) }, { matter = blocks }),
			ka.part("lintel", { ka.box(1.2, 0.25, 0.2):move(0, 0.375, 0):paint(stone) }, { matter = lumps }),
			-- On one side alone: a model that is its own mirror is one output for both.
			ka.part("step", { ka.box(0.3, 0.1, 0.3):move(1.5, 0.05, 0):paint(stone) }),
		})
	end,
})
"##;
    let yard = "\
local door = require('./lintel.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		door:make():named('plain'),
		door:make():mirror('x'):move(3, 0, 0):named('turned'),
	})
end })
";
    let yard = Yard::new(&[("lintel.kasset", door), ("yard.kasset", yard)]);
    yard.builds("yard.kasset");
    for id in ["lintel", "lintel~mirrored"] {
        let rests = rests_of(&yard.output(id));
        assert_eq!(rests.len(), 1, "{id}: {rests:#?}");
        let (paths, rows) = &rests[0];
        assert_eq!(paths, &[json!(["course"]), json!(["lintel"])], "{id}");
        // Each end stands on one block, the inner one, by as much.
        let mut pieces: [BTreeSet<usize>; 2] = Default::default();
        let mut areas = [0.0; 2];
        for row in rows {
            assert!(is_up(row), "{id}: {row:?}");
            let side = usize::from(row.centre[0] > 0.0);
            pieces[side].insert(row.pieces[0]);
            areas[side] += row.area;
        }
        for piece in pieces.iter().flatten() {
            let [from, to] = yard.envelope_box(id, "course", *piece);
            assert!(to[0] - from[0] < 0.25, "{id}: {piece} {from:?} {to:?}");
        }
        assert_eq!(pieces.map(|it| it.len()), [1, 1], "{id}: {rows:#?}");
        assert!((areas[0] - areas[1]).abs() < 0.0002, "{id}: {areas:?}");
    }
}
