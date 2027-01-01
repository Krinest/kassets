//! What the pieces of two parts rest on, as `docs/pieces.md` says it: in a build.

#[allow(dead_code)]
mod common;

use std::collections::BTreeMap;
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

    /// What a part of an output was made from, and how many pieces it has, by the file of the pieces alone.
    #[track_caller]
    fn part(&self, output: &str, id: &str) -> (String, usize) {
        let described = self.output(output);
        let file = &self.files()[described["pieces"]["file"].as_str().unwrap()];
        let whole = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        let table = |table: usize| whole(12 + 8 * table);
        let mut rows = (0..whole(16)).map(|row| table(0) + 56 * row);
        let row = rows.find(|&row| {
            let start = table(12) + whole(row);
            file[start..start + whole(row + 4)] == *id.as_bytes()
        });
        let row = row.unwrap_or_else(|| panic!("no part {id}"));
        let digits = file[row + 24..row + 56].iter();
        (
            digits.map(|byte| format!("{byte:02x}")).collect(),
            whole(row + 12),
        )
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

    yard.put("wall.kasset", &wall(2, 0.002, BROKEN));
    yard.builds("wall.kasset");
    assert_eq!(yard.output("wall")["rests"], Value::Null);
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

#[test]
fn a_block_sunk_in_the_one_below_rests_on_nothing() {
    // The way out of each other would be a guess: a fixing says what holds there.
    let yard = Yard::new(&[("wall.kasset", &wall(2, -0.02, BROKEN))]);
    yard.builds("wall.kasset");
    assert_eq!(yard.output("wall")["rests"], Value::Null);
    yard.put("wall.kasset", &wall(2, -0.0009, BROKEN));
    yard.builds("wall.kasset");
    assert_eq!(rests_of(&yard.output("wall")).len(), 1);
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
        for script in ["wall.kasset", "yard.kasset"] {
            let output = yard.run(Some(cores), &["export", script, "--engine"]);
            assert_eq!(output.status.code(), Some(0));
            let id = script.trim_end_matches(".kasset");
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
    let stack = "\
local concrete = ka.matter('concrete', { pieces = 0.2 })
return ka.model({ version = 1, make = function()
	return ka.part('stack', {
		ka.part('low', { ka.box(1, 0.25, 0.25) }, { matter = concrete }):move(0, 0.125, 0),
		ka.part('high', { ka.box(0.5, 0.25, 0.25) }, { matter = concrete }):move(0.25, 0.375, 0),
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
    // Where the upper block lies on the lower one, by the area.
    let under = |id: &str| {
        let rests = rests_of(&yard.output(id));
        assert_eq!(rests.len(), 1, "{id}");
        let rows = &rests[0].1;
        assert!(rows.iter().all(is_up), "{id}: {rows:#?}");
        let area: f64 = rows.iter().map(|row| row.area).sum();
        let x: f64 = rows.iter().map(|row| row.centre[0] * row.area).sum();
        (area, x / area)
    };
    let (area, x) = under("stack");
    let (its_area, its_x) = under("stack~mirrored");
    assert!((area - 0.125).abs() < 0.002, "{area}");
    assert!((its_area - area).abs() < 0.002, "{its_area}, {area}");
    assert!((x - 0.25).abs() < 0.01, "{x}");
    assert!((its_x + 0.25).abs() < 0.01, "{its_x}");
}
