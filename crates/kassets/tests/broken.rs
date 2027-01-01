//! `ka export --engine` of what is broken before the game runs, `ka inspect --pieces`, which counts it, and
//! `ka render --broken`, which draws it.
//! The file of the pieces is read by the reader below, which is written from `docs/pieces.md` alone.

#[allow(dead_code)]
mod common;

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use kassets_core::changes::{Changes, Places};
use kassets_core::engine::breaks::Breaks;
use kassets_core::engine::{Added, Building, EngineError, Ran};
use kassets_core::glam::{DVec3, Vec2, Vec3};
use kassets_core::trust::Runnable;
use kassets_core::{FindingKind, Folder, Limits, read_model};
use kassets_script::{Asked, Files, Stop};
use serde_json::{Value, json};
use tempfile::TempDir;

use common::{command, document, text};

const BUILD: &str = "kassets/build";
const ON: &str = "[modules]\ndestruction = true\n";
const OFF: &str = "[modules]\ndestruction = false\n";

/// What a contact is not, in a run.
const OUTSIDE: u32 = 0xFFFF_FFFF;
const THIN: u32 = 0xFFFF_FFFE;

/// The bytes of a row of each table.
const ROWS: [usize; 13] = [56, 8, 40, 24, 44, 24, 12, 12, 8, 12, 12, 12, 1];

// ---------------------------------------------------------------- the reader

struct File {
    parts: Vec<Part>,
    pieces: Vec<Piece>,
    contacts: Vec<Contact>,
}

struct Part {
    id: String,
    pieces: Range<usize>,
    contacts: Range<usize>,
    made_from: [u8; 32],
}

struct Piece {
    volume: f32,
    centre: Vec3,
    runs: Vec<Run>,
    envelope: Vec<[Vec3; 3]>,
}

struct Run {
    points: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<Vec2>,
    triangles: Vec<[u32; 3]>,
    material: String,
    contact: u32,
}

struct Contact {
    pieces: [usize; 2],
    area: f32,
    centre: Vec3,
    way: Vec3,
    cracks: Vec<[Vec3; 2]>,
}

struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn whole(&self, at: usize) -> u32 {
        assert_eq!(at % 4, 0);
        u32::from_le_bytes(self.0[at..at + 4].try_into().unwrap())
    }

    fn real(&self, at: usize) -> f32 {
        f32::from_bits(self.whole(at))
    }

    fn point(&self, at: usize) -> Vec3 {
        Vec3::new(self.real(at), self.real(at + 4), self.real(at + 8))
    }

    fn corners(&self, at: usize) -> [u32; 3] {
        [0, 4, 8].map(|more| self.whole(at + more))
    }

    /// Where a row of a table is.
    fn row(&self, table: usize, row: usize) -> usize {
        assert!(row < self.whole(16 + 8 * table) as usize);
        self.whole(12 + 8 * table) as usize + row * ROWS[table]
    }

    fn rows(&self, table: usize) -> usize {
        self.whole(16 + 8 * table) as usize
    }

    fn range(&self, at: usize) -> Range<usize> {
        let first = self.whole(at) as usize;
        first..first + self.whole(at + 4) as usize
    }

    fn text(&self, at: usize) -> String {
        let start = self.whole(12 + 8 * 12) as usize;
        let Range { start: from, end } = self.range(at);
        text(&self.0[start + from..start + end])
    }
}

impl File {
    fn read(bytes: &[u8]) -> Self {
        assert_eq!(&bytes[..4], b"KAPC");
        let file = Bytes(bytes);
        assert_eq!(file.whole(4), 1);
        assert_eq!(file.whole(8) as usize, bytes.len());
        // One after the other, with nothing between them.
        let mut start = 116;
        for (table, size) in ROWS.iter().enumerate() {
            assert_eq!(file.whole(12 + 8 * table), start as u32, "{table}");
            start += file.rows(table) * size;
        }
        assert_eq!(start.next_multiple_of(4), bytes.len());
        assert_eq!((file.rows(7), file.rows(8)), (file.rows(6), file.rows(6)));

        let run = |row| {
            let at = file.row(3, row);
            let (points, triangles) = (file.range(at), file.range(at + 8));
            Run {
                points: points
                    .clone()
                    .map(|it| file.point(file.row(6, it)))
                    .collect(),
                normals: points
                    .clone()
                    .map(|it| file.point(file.row(7, it)))
                    .collect(),
                uvs: points
                    .map(|it| file.row(8, it))
                    .map(|at| Vec2::new(file.real(at), file.real(at + 4)))
                    .collect(),
                triangles: triangles.map(|it| file.corners(file.row(9, it))).collect(),
                material: file.text(file.row(1, file.whole(at + 16) as usize)),
                contact: file.whole(at + 20),
            }
        };
        let piece = |row| {
            let at = file.row(2, row);
            let points = file.range(at + 24);
            let points: Vec<Vec3> = points.map(|it| file.point(file.row(10, it))).collect();
            assert!(points.len() <= 255);
            let bits = points
                .iter()
                .map(|point| point.to_array().map(f32::to_bits));
            let once: BTreeSet<[u32; 3]> = bits.collect();
            assert_eq!(once.len(), points.len(), "each point is there once");
            let corner = |corner: u32| points[corner as usize];
            let triangles = file.range(at + 32);
            let triangles = triangles.map(|it| file.corners(file.row(11, it)));
            let triangles: Vec<[u32; 3]> = triangles.collect();
            assert!(triangles.len() <= 506);
            // Closed by the numbers of its points: another triangle goes along each side the other way.
            let sides = triangles.iter();
            let sides = sides.flat_map(|&[a, b, c]| [[a, b], [b, c], [c, a]]);
            let sides: BTreeSet<[u32; 2]> = sides.collect();
            assert_eq!(sides.len(), 3 * triangles.len());
            assert!(sides.iter().all(|&[a, b]| sides.contains(&[b, a])));
            Piece {
                volume: file.real(at),
                centre: file.point(at + 4),
                runs: file.range(at + 16).map(run).collect(),
                envelope: triangles.iter().map(|it| it.map(corner)).collect(),
            }
        };
        let contact = |row| {
            let at = file.row(4, row);
            let cracks = file.range(at + 36).map(|it| file.row(5, it));
            Contact {
                pieces: [0, 4].map(|more| file.whole(at + more) as usize),
                area: file.real(at + 8),
                centre: file.point(at + 12),
                way: file.point(at + 24),
                cracks: cracks
                    .map(|at| [file.point(at), file.point(at + 12)])
                    .collect(),
            }
        };
        let part = |row| {
            let at = file.row(0, row);
            Part {
                id: file.text(at),
                pieces: file.range(at + 8),
                contacts: file.range(at + 16),
                made_from: bytes[at + 24..at + 56].try_into().unwrap(),
            }
        };
        Self {
            parts: (0..file.rows(0)).map(part).collect(),
            pieces: (0..file.rows(2)).map(piece).collect(),
            contacts: (0..file.rows(4)).map(contact).collect(),
        }
    }

    fn part(&self, id: &str) -> &Part {
        let part = self.parts.iter().find(|part| part.id == id);
        part.unwrap_or_else(|| panic!("no part {id}"))
    }

    /// The runs of the mesh of some pieces, without the faces between them.
    fn runs_of(&self, together: &BTreeSet<usize>) -> Vec<&Run> {
        let runs = together.iter().flat_map(|&piece| &self.pieces[piece].runs);
        let is_between = |run: &&Run| {
            run.contact < THIN && {
                let pieces = self.contacts[run.contact as usize].pieces;
                pieces.iter().all(|piece| together.contains(piece))
            }
        };
        runs.filter(|run| !is_between(run)).collect()
    }

    /// The mesh of some pieces.
    fn mesh_of(&self, together: &BTreeSet<usize>) -> Vec<[Vec3; 3]> {
        let runs = self.runs_of(together).into_iter();
        runs.flat_map(Run::faces).collect()
    }
}

impl Run {
    fn faces(&self) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        let triangles = self.triangles.iter();
        triangles.map(|corners| corners.map(|corner| self.points[corner as usize]))
    }

    /// Whether a corner is there, with its light and its place on the picture.
    fn has(&self, corner: &Corner) -> bool {
        (0..self.points.len()).any(|it| {
            self.points[it].distance(corner.place) < 1e-4
                && self.normals[it].distance(corner.normal) < 1e-3
                && self.uvs[it].distance(corner.uv) < 1e-3
        })
    }
}

/// A corner of the mesh of an FBX, by the numbers of the file: in metres, and V as it is written there.
#[derive(Debug)]
struct Corner {
    place: Vec3,
    normal: Vec3,
    uv: Vec2,
}

#[track_caller]
fn corners_of(fbx: &Path, name: &str) -> Vec<Corner> {
    let bytes = fs::read(fbx).unwrap();
    let scene = ufbx::load_memory(&bytes, ufbx::LoadOpts::default());
    let scene = scene.unwrap_or_else(|error| panic!("{}", error.description));
    let mut nodes = scene.nodes.iter();
    let node = nodes.find(|node| node.element.name == name);
    let node = node.unwrap_or_else(|| panic!("no node {name}"));
    let mesh = node.mesh.as_deref().expect("a mesh");
    let (places, normals) = (&mesh.vertex_position, &mesh.vertex_normal);
    let uvs = &mesh.uv_sets[0].vertex_uv;
    let corner = |at: usize| {
        let place = places.values[places.indices[at] as usize];
        let normal = normals.values[normals.indices[at] as usize];
        let uv = uvs.values[uvs.indices[at] as usize];
        Corner {
            place: (DVec3::new(place.x, place.y, place.z) / 100.0).as_vec3(),
            normal: DVec3::new(normal.x, normal.y, normal.z).as_vec3(),
            uv: Vec2::new(uv.x as f32, uv.y as f32),
        }
    };
    (0..places.indices.len()).map(corner).collect()
}

// --------------------------------------------------- what triangles say

fn area(triangles: &[[Vec3; 3]]) -> f64 {
    let of_one = |triangle: &[Vec3; 3]| {
        let [a, b, c] = triangle.map(|point| point.as_dvec3());
        (b - a).cross(c - a).length() / 2.0
    };
    triangles.iter().map(of_one).sum()
}

/// The volume and its middle.
fn volume(triangles: &[[Vec3; 3]]) -> (f64, DVec3) {
    let (mut volume, mut middle) = (0.0, DVec3::ZERO);
    for triangle in triangles {
        let [a, b, c] = triangle.map(|point| point.as_dvec3());
        let one = a.dot(b.cross(c)) / 6.0;
        volume += one;
        middle += (a + b + c) / 4.0 * one;
    }
    (volume, middle / volume)
}

/// The sides that no triangle goes along the other way.
fn open_sides(triangles: &[[Vec3; 3]]) -> usize {
    type Place = [u32; 3];
    let mut ways: HashMap<(Place, Place), i32> = HashMap::new();
    for triangle in triangles {
        let [a, b, c] = triangle.map(|point| point.to_array().map(f32::to_bits));
        for (p, q) in [(a, b), (b, c), (c, a)] {
            *ways.entry((p, q)).or_default() += 1;
            *ways.entry((q, p)).or_default() -= 1;
        }
    }
    ways.into_values().filter(|&more| more > 0).count()
}

#[track_caller]
fn near(found: f64, wanted: f64, by: f64) {
    assert!((found - wanted).abs() <= by, "{found}, not {wanted}");
}

// ---------------------------------------------------------- the projects

/// What the walls are made of, in a file that they share.
const CONCRETE: &str = "\
local raw = ka.material('raw', { tint = '#8c8379', roughness = 1 })
return ka.matter('concrete', { pieces = 0.3, inside = raw })
";

/// A shed whose wall is broken, 2 m wide, 1.5 m high and 0.2 m thick, and whose shelf is not. `matter` is what
/// its wall says of it.
fn shed(matter: &str) -> String {
    format!(
        "local concrete = require('./concrete.luau')\n\
         local plaster = ka.material('plaster', {{ texture = {{ color = './textures/plaster.png' }}, pattern = 0.5 }})\n\
         local oak = ka.material('oak', {{ tint = '#806040' }})\n\
         return ka.model({{ version = 1, make = function()\n\
         \treturn ka.part('shed', {{\n\
         \t\tka.part('wall', {{ ka.box(2, 1.5, 0.2):move(0, 0.75, 0):paint(plaster) }}, {{ {matter} }}):turn('y', 30):move(1, 0, 0),\n\
         \t\tka.part('shelf', {{ ka.box(1, 0.05, 0.3):paint(oak) }}):move(0, 1, 2),\n\
         \t}})\n\
         end }})\n"
    )
}

const BROKEN: &str = "matter = concrete";

struct Workshop {
    project: TempDir,
    home: TempDir,
}

impl Workshop {
    /// A project that says this, with the shed.
    fn new(says: &str) -> Self {
        let workshop = Self {
            project: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        };
        workshop.put("kassets.toml", says);
        workshop.put("textures/plaster.png", picture());
        workshop.put("concrete.luau", CONCRETE);
        workshop.put("shed.kasset", shed(BROKEN));
        workshop
    }

    fn at(&self, name: &str) -> PathBuf {
        self.project.path().join(name)
    }

    fn put(&self, name: &str, content: impl AsRef<[u8]>) {
        let path = self.at(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_on(None, args)
    }

    /// The same, as if the machine had so many cores.
    fn run_on(&self, cores: Option<usize>, args: &[&str]) -> Output {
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

    /// What a command that ends well says, as JSON.
    #[track_caller]
    fn says(&self, args: &[&str]) -> Value {
        let output = self.run(args);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        document(&output)
    }

    #[track_caller]
    fn builds(&self, script: &str) -> Value {
        self.says(&["export", script, "--engine", "--json"])
    }

    fn json(&self, name: &str) -> Value {
        let text = fs::read_to_string(self.at(BUILD).join(name)).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    /// The pieces of an output, as its description names them.
    #[track_caller]
    fn pieces(&self, output: &str) -> File {
        let described = self.json(output);
        let said = &described["pieces"];
        let path = self.at(BUILD).join(said["file"].as_str().unwrap());
        assert_eq!(said["content"], sha256_of(&path));
        File::read(&fs::read(path).unwrap())
    }

    /// The files of the build, by their paths, with what they hold.
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        let whole = self.at(BUILD);
        let mut found = BTreeMap::new();
        let mut next = vec![whole.clone()];
        while let Some(folder) = next.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    next.push(path);
                } else {
                    let name = path.strip_prefix(&whole).unwrap().to_str().unwrap();
                    found.insert(name.to_owned(), fs::read(&path).unwrap());
                }
            }
        }
        found
    }
}

fn sha256_of(file: &Path) -> String {
    let output = Command::new("sha256sum").arg(file).output().unwrap();
    text(&output.stdout[..64])
}

/// Light above and dark below: the other way up, it is not the same.
fn picture() -> Vec<u8> {
    let mut png = std::io::Cursor::new(Vec::new());
    let of_row = |y: u32| {
        image::Rgb(if y < 2 {
            [200_u8, 190, 180]
        } else {
            [90, 80, 70]
        })
    };
    image::RgbImage::from_fn(4, 4, |_, y| of_row(y))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    png.into_inner()
}

fn node<'a>(output: &'a Value, id: &str) -> &'a Value {
    let nodes = output["nodes"].as_array().unwrap();
    let found = nodes.iter().find(|it| it["id"] == id);
    found.unwrap_or_else(|| panic!("no node {id}: {output:#}"))
}

/// This text of each thing of a list.
fn each<'a>(list: &'a Value, what: &str) -> Vec<&'a str> {
    let list = list.as_array().unwrap().iter();
    list.map(|it| it[what].as_str().unwrap()).collect()
}

fn sentences(list: &Value) -> Vec<&str> {
    let list = list.as_array().unwrap().iter();
    list.map(|it| it.as_str().unwrap()).collect()
}

/// A plan or a build of all that the project asks for: the shed, always.
const ALL: &str = "\n[engine.models]\n\"shed.kasset\" = \"always\"\n";

// ------------------------------------------------------------- the tests

/// A guard: the build that the package for Unity is tested on was made before a part of several shapes broke.
#[test]
fn a_part_of_one_shape_breaks_as_before() {
    let workshop = Workshop::new(ON);
    let made = Path::new(env!("CARGO_MANIFEST_DIR"));
    let made = made.join("../../adapters/unity/Tests/Editor/Data~/broken");
    let wall = "parts/wall.kasset";
    for name in [wall, "concrete.luau", "textures/bump_normal.png"] {
        workshop.put(name, fs::read(made.join("project").join(name)).unwrap());
    }
    workshop.builds(wall);
    let pieces = |build: &Path| fs::read(build.join("pieces/parts.wall.pieces")).unwrap();
    let (before, now) = (pieces(&made.join("build")), pieces(&workshop.at(BUILD)));
    let [from, now_from] = [&before, &now].map(|it| File::read(it).part("body").made_from);
    assert_eq!(now_from, from);
    assert!(now == before, "a part of one shape has other pieces");
}

#[test]
fn a_wall_of_concrete_has_its_pieces_in_the_build() {
    let workshop = Workshop::new(ON);
    let said = workshop.builds("shed.kasset");
    assert_eq!(said["outputs"][0]["pieces"], "pieces/shed.pieces");
    assert_eq!(said["lost"], json!([]));
    let described = workshop.json("outputs/shed.json");
    assert_eq!(described["pieces"]["file"], "pieces/shed.pieces");
    assert_eq!(node(&described, "wall")["matter"], "concrete");
    assert_eq!(node(&described, "shelf")["matter"], Value::Null);
    let index = workshop.json("index.json");
    let matters = json!([{ "id": "concrete", "name": "concrete" }]);
    assert_eq!(index["matters"], matters);
    assert_eq!(index["left_out"], Value::Null);
    // The one that is only inside is there, and is not on the intact wall.
    assert_eq!(each(&index["materials"], "id"), ["oak", "plaster", "raw"]);
    let worn = &node(&described, "wall")["mesh"]["materials"];
    assert_eq!(*worn, json!(["plaster"]));

    let file = workshop.pieces("outputs/shed.json");
    let ids: Vec<&str> = file.parts.iter().map(|part| part.id.as_str()).collect();
    assert_eq!(ids, ["wall"]);
    // 7 across, 5 up and 1 deep, at least: a cell may be in several bits.
    let wall = file.part("wall");
    assert!(wall.pieces.len() >= 35, "{}", wall.pieces.len());
    assert_eq!(wall.pieces, 0..file.pieces.len());
    assert_eq!(wall.contacts, 0..file.contacts.len());
    for run in file.pieces.iter().flat_map(|piece| &piece.runs) {
        let wanted = if run.contact == OUTSIDE {
            "plaster"
        } else {
            "raw"
        };
        assert_eq!(run.material, wanted);
    }
}

/// A wall alone, which is its own root.
const WALL: &str = "\
local concrete = require('../concrete.luau')
return ka.model({ version = 1, make = function()
	return ka.part('wall', { ka.box(1, 1, 0.2):move(0, 0.5, 0) }, { matter = concrete })
end })
";

/// Ten times that wall.
const TEN: &str = "\
local wall = require('./parts/wall.kasset')
return ka.model({ version = 1, make = function()
	local walls = {}
	for at = 1, 10 do
		local one = wall:make():move(at * 2, 0, 0):named('wall_' .. at)
		-- Its mirror is itself, and so are its pieces.
		walls[at] = if at % 2 == 0 then one:mirror('x') else one
	end
	return ka.part('yard', walls)
end })
";

#[test]
fn a_wall_placed_ten_times_has_its_pieces_once() {
    let workshop = Workshop::new(ON);
    workshop.put("parts/wall.kasset", WALL);
    workshop.put("yard.kasset", TEN);
    workshop.builds("yard.kasset");
    let files = workshop.files();
    let pieces: Vec<&String> = files
        .keys()
        .filter(|it| it.starts_with("pieces/"))
        .collect();
    assert_eq!(pieces, ["pieces/parts.wall.pieces"]);
    let index = workshop.json("index.json");
    assert_eq!(each(&index["outputs"], "id"), ["parts/wall", "yard"]);
    assert_eq!(workshop.json("outputs/yard.json")["pieces"], Value::Null);
    let file = workshop.pieces("outputs/parts.wall.json");
    assert_eq!(file.parts.len(), 1);
    assert_eq!(file.parts[0].id, "");
}

#[test]
fn the_intact_model_does_not_change() {
    let built = |says: &str, matter: &str| {
        let workshop = Workshop::new(says);
        workshop.put("shed.kasset", shed(matter));
        workshop.builds("shed.kasset");
        workshop.files()
    };
    let plain = built("", "");
    assert!(!plain.keys().any(|name| name.starts_with("pieces/")));
    // A project without matters has the same build, whatever it says of the module.
    assert!(built(ON, "") == plain);
    assert!(built(OFF, "") == plain);
    let parsed = |bytes: &[u8]| serde_json::from_slice::<Value>(bytes).unwrap();

    // Turned off, one thing says that it was a choice.
    let off = built(OFF, BROKEN);
    assert_eq!(
        off.keys().collect::<Vec<_>>(),
        plain.keys().collect::<Vec<_>>()
    );
    for (name, bytes) in off.iter().filter(|(name, _)| *name != "index.json") {
        assert!(*bytes == plain[name], "{name}");
    }
    let mut index = parsed(&off["index.json"]);
    let left_out = index.as_object_mut().unwrap().remove("left_out");
    assert_eq!(left_out, Some(json!({ "destruction": ["shed"] })));
    assert_eq!(index, parsed(&plain["index.json"]));

    // Turned on, the model is the same, and its description but for what names the pieces and the matter.
    let on = built(ON, BROKEN);
    assert!(on["models/shed.fbx"] == plain["models/shed.fbx"]);
    let mut described = parsed(&on["outputs/shed.json"]);
    assert!(
        described
            .as_object_mut()
            .unwrap()
            .remove("pieces")
            .is_some()
    );
    for node in described["nodes"].as_array_mut().unwrap() {
        node.as_object_mut().unwrap().remove("matter");
    }
    assert_eq!(described, parsed(&plain["outputs/shed.json"]));
}

#[test]
fn the_file_is_read_back_as_it_was_made() {
    let workshop = Workshop::new(ON);
    workshop.builds("shed.kasset");
    let file = workshop.pieces("outputs/shed.json");
    let folder = Folder::open(workshop.project.path()).unwrap();
    let fbx = workshop.at(BUILD).join("models/shed.fbx");
    let model = read_model(&folder, &fbx, &Limits::default()).unwrap().model;
    let wall = model.part_at("shed/wall").unwrap();
    let mesh = &model.meshes[model.parts[wall].mesh.unwrap()];
    let surface = &mesh.surfaces[0];

    // Side by side, the pieces are the wall: its volume, its outside, and nothing out of it.
    let whole: f64 = file.pieces.iter().map(|it| f64::from(it.volume)).sum();
    near(whole, 2.0 * 1.5 * 0.2, 1e-4);
    let runs = file.pieces.iter().flat_map(|piece| &piece.runs);
    let outside: Vec<&Run> = runs.filter(|run| run.contact == OUTSIDE).collect();
    let faces: Vec<[Vec3; 3]> = outside.iter().flat_map(|run| run.faces()).collect();
    let corner = |corner: u32| surface.positions[corner as usize];
    let intact = surface.triangles.iter().map(|it| it.map(corner));
    let intact: Vec<[Vec3; 3]> = intact.collect();
    near(area(&faces), area(&intact), 1e-3);
    let (low, high) = (Vec3::new(-1.0, 0.0, -0.1), Vec3::new(1.0, 1.5, 0.1));
    for point in faces.iter().flatten() {
        assert!(
            point.cmpge(low - 1e-4).all() && point.cmple(high + 1e-4).all(),
            "{point}"
        );
    }

    // A corner of the wall is there with its light and its place on the picture.
    for corner in corners_of(&fbx, "wall") {
        assert!(outside.iter().any(|run| run.has(&corner)), "{corner:?}");
    }

    for piece in &file.pieces {
        // Alone, each is closed, with its volume and its centre, in its envelope.
        let faces: Vec<[Vec3; 3]> = piece.runs.iter().flat_map(Run::faces).collect();
        assert_eq!(open_sides(&faces), 0);
        let (its, centre) = volume(&faces);
        near(its, piece.volume.into(), 1e-5);
        assert!(centre.distance(piece.centre.as_dvec3()) < 1e-3);
        assert_eq!(open_sides(&piece.envelope), 0);
        for triangle in &piece.envelope {
            let [a, b, c] = triangle.map(|point| point.as_dvec3());
            let out = (b - a).cross(c - a);
            // The plane of a thin one is no better than the last bits of its corners: a piece is within 1 m.
            let most = 2e-5 + 2e-6 / out.length();
            for point in faces.iter().flatten() {
                let off = (point.as_dvec3() - a).dot(out.normalize_or_zero());
                assert!(off < most, "{point} is {off} out");
            }
        }
    }
}

#[test]
fn the_picture_is_the_same_way_up_on_the_pieces_as_on_the_wall() {
    let workshop = Workshop::new(ON);
    workshop.builds("shed.kasset");
    let file = workshop.pieces("outputs/shed.json");
    let fbx = workshop.at(BUILD).join("models/shed.fbx");
    let runs = file.pieces.iter().flat_map(|piece| &piece.runs);
    let outside: Vec<&Run> = runs.filter(|run| run.contact == OUTSIDE).collect();
    let mut told = 0;
    for corner in corners_of(&fbx, "wall") {
        let turned = Corner {
            uv: Vec2::new(corner.uv.x, 1.0 - corner.uv.y),
            ..corner
        };
        assert!(outside.iter().any(|run| run.has(&corner)), "{corner:?}");
        told += usize::from(!outside.iter().any(|run| run.has(&turned)));
    }
    assert!(told > 0, "no corner tells one way up from the other");
}

/// A column of 60 sides: its pieces are slices of it.
const COLUMN: &str = "\
local concrete = require('./concrete.luau')
return ka.model({ version = 1, make = function()
	local ring = ka.ring(0.3, 0.3, 0, { soft = 2, sides = 60 })
	return ka.part('column', { ka.extruded(ring, 1.2) }, { matter = concrete })
end })
";

#[test]
fn the_envelope_of_a_round_piece_has_each_point_once() {
    let workshop = Workshop::new(ON);
    workshop.put("column.kasset", COLUMN);
    workshop.builds("column.kasset");
    // The reader refuses more than 255 points, and an envelope that their numbers do not close.
    let file = workshop.pieces("outputs/column.json");
    let points = file.pieces.iter().map(|piece| {
        let corners = piece.envelope.iter().flatten();
        let corners = corners.map(|point| point.to_array().map(f32::to_bits));
        corners.collect::<BTreeSet<_>>().len()
    });
    let most = points.max();
    assert!(most > Some(100), "{most:?}: none is round");
}

/// A wall with a corner cut off, which shows oak there, and a number on its front, from -0.2 to 0.2 m across
/// and from 0 to 0.2 m up.
const SIGNED: &str = "\
local concrete = require('./concrete.luau')
local plaster = ka.material('plaster', { texture = { color = './textures/plaster.png' }, pattern = 0.5 })
local oak = ka.material('oak', { tint = '#806040' })
local number = ka.material('number', { tint = '#ffffff' })
return ka.model({ version = 1, make = function()
	local wall = ka.box(1, 1, 0.2):paint(plaster)
	wall = wall:cut({ 0.4, 0, 0 }, { 1, 0.3, 0 }, { inside = oak })
	wall = wall:sign(number, { 0, 0.1, 0.1 }, { 0, 0, 1 }, 0.4, { height = 0.2 })
	return ka.part('wall', { wall }, { matter = concrete })
end })
";

/// The materials on the outside of the pieces, and those inside.
fn worn(file: &File) -> [BTreeSet<&str>; 2] {
    let runs = || file.pieces.iter().flat_map(|piece| &piece.runs);
    [true, false].map(|is_outside| {
        let of_side = runs().filter(|run| (run.contact == OUTSIDE) == is_outside);
        of_side.map(|run| run.material.as_str()).collect()
    })
}

#[test]
fn a_sign_and_a_cut_are_on_the_pieces_as_on_the_wall() {
    let workshop = Workshop::new(ON);
    workshop.put("signed.kasset", SIGNED);
    workshop.builds("signed.kasset");
    let file = workshop.pieces("outputs/signed.json");
    let outside = BTreeSet::from(["number", "oak", "plaster"]);
    assert_eq!(worn(&file), [outside.clone(), BTreeSet::from(["raw"])]);

    // Each has as much of the outside as on the intact wall.
    let folder = Folder::open(workshop.project.path()).unwrap();
    let fbx = workshop.at(BUILD).join("models/signed.fbx");
    let model = read_model(&folder, &fbx, &Limits::default()).unwrap().model;
    let runs = || file.pieces.iter().flat_map(|piece| &piece.runs);
    let of = |material: &str| {
        let own = runs().filter(|run| run.contact == OUTSIDE && run.material == material);
        own.flat_map(Run::faces).collect::<Vec<_>>()
    };
    for material in outside {
        let surfaces = model.meshes.iter().flat_map(|mesh| &mesh.surfaces);
        let is_it = |at: usize| model.materials[at].name == material;
        let own = surfaces.filter(|surface| surface.material.is_some_and(is_it));
        let intact = own.flat_map(|surface| {
            let corner = move |corner: u32| surface.positions[corner as usize];
            surface.triangles.iter().map(move |it| it.map(corner))
        });
        let intact: Vec<[Vec3; 3]> = intact.collect();
        assert!(area(&intact) > 0.05, "{material}");
        near(area(&of(material)), area(&intact), 1e-3);
    }

    // The picture of the number is laid once on all of it, its top up.
    for run in runs().filter(|run| run.material == "number") {
        for (point, uv) in run.points.iter().zip(&run.uvs) {
            near(uv.x.into(), f64::from(point.x + 0.2) / 0.4, 1e-3);
            near(uv.y.into(), f64::from(point.y) / 0.2, 1e-3);
        }
    }
}

#[test]
fn a_variant_is_on_the_pieces_or_leaves_them_out() {
    let workshop = Workshop::new(ON);
    workshop.put("signed.kasset", SIGNED);
    let yard = "\
local wall = require('./signed.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		wall:make():named('plain'),
		wall:make({}, { variant = 'red' }):move(2, 0, 0):named('red'),
		wall:make({}, { variant = 'bare' }):move(4, 0, 0):named('bare'),
		wall:make({}, { variant = 'posted' }):move(6, 0, 0):named('posted'),
	})
end })
";
    workshop.put("yard.kasset", yard);
    for (name, change) in [
        ("red", "on = { material = \"plaster\" }\ntint = \"#aa0000\""),
        ("bare", "on = { material = \"oak\" }\nhidden = true"),
        (
            "posted",
            "on = { material = \"plaster\" }\ntexture = { color = \"textures/plaster.png\" }",
        ),
    ] {
        let variant = format!(
            "version = 1\nname = \"{name}\"\nmodel = \"signed.kasset\"\n\n[[change]]\n{change}\n"
        );
        workshop.put(&format!("kassets/variants/{name}.toml"), variant);
    }
    let said = workshop.builds("yard.kasset");
    let index = workshop.json("index.json");
    let outputs = index["outputs"].as_array().unwrap();
    let file_of = |id: &str| {
        let output = outputs.iter().find(|it| it["id"] == id);
        let output = output.unwrap_or_else(|| panic!("no {id}: {index:#}"));
        output["file"].as_str().unwrap()
    };

    // A colour is on the outside, and breaks nothing otherwise.
    let plain = workshop.pieces(file_of("signed"));
    let red = workshop.pieces(file_of("signed~red"));
    let outside = BTreeSet::from(["number", "oak", "plaster~red"]);
    assert_eq!(worn(&red), [outside, BTreeSet::from(["raw"])]);
    assert_eq!(red.part("").made_from, plain.part("").made_from);
    assert_eq!(red.pieces.len(), plain.pieces.len());

    // A face that is hidden would be seen on the pieces, and a picture would not. Which, and what to do, is said.
    let lost = sentences(&said["lost"]);
    for (variant, does, mends) in [
        (
            "bare",
            "a variant hides the material \"oak\"",
            "Give what is hidden its own part",
        ),
        (
            "posted",
            "a variant puts a texture on the material \"plaster\"",
            "Give the texture in the script",
        ),
    ] {
        let whole = workshop.json(file_of(&format!("signed~{variant}")));
        assert_eq!(whole["pieces"], Value::Null, "{variant}");
        assert_eq!(whole["not_broken"], json!([""]), "{variant}");
        let is_it = |it: &&&str| it.contains(does) && it.contains(mends);
        assert_eq!(lost.iter().filter(is_it).count(), 1, "{lost:?}");
    }
}

#[test]
fn several_pieces_are_drawn_as_one_mesh() {
    let workshop = Workshop::new(ON);
    workshop.builds("shed.kasset");
    let file = workshop.pieces("outputs/shed.json");
    let count = file.pieces.len();
    for together in [0..count / 2, count / 3..count, 0..count] {
        let together: BTreeSet<usize> = together.collect();
        let mesh = file.mesh_of(&together);
        assert_eq!(open_sides(&mesh), 0);
        let volumes = together.iter().map(|&it| f64::from(file.pieces[it].volume));
        near(volume(&mesh).0, volumes.sum(), 1e-4);
        let apart = together.iter().flat_map(|&it| &file.pieces[it].runs);
        let apart: usize = apart.map(|run| run.triangles.len()).sum();
        assert!(mesh.len() < apart, "{} of {apart}", mesh.len());
        // No face between two of them is left.
        let runs = file.runs_of(&together).into_iter();
        for run in runs.filter(|run| run.contact < THIN) {
            let [one, other] = file.contacts[run.contact as usize].pieces;
            assert!(together.contains(&one) != together.contains(&other));
        }
    }
}

#[test]
fn a_crack_is_known_before_a_piece_comes_off() {
    let workshop = Workshop::new(ON);
    workshop.builds("shed.kasset");
    let file = workshop.pieces("outputs/shed.json");
    let is_on_the_wall = |point: Vec3| {
        let out = [
            point.x.abs() - 1.0,
            (point.y - 0.75).abs() - 0.75,
            point.z.abs() - 0.1,
        ];
        out.iter().any(|by| by.abs() < 1e-4)
    };
    let mut on_the_front = 0;
    for (at, contact) in file.contacts.iter().enumerate() {
        let [one, other] = contact.pieces;
        assert!(one < other);
        // Both pieces have its face, and see it from their own side.
        let faces = contact.pieces.map(|piece| {
            let runs = file.pieces[piece].runs.iter();
            let runs = runs.filter(|run| run.contact == at as u32);
            runs.flat_map(Run::faces).collect::<Vec<_>>()
        });
        for (faces, side) in faces.iter().zip([1.0, -1.0]) {
            near(area(faces), contact.area.into(), 1e-5);
            for [a, b, c] in faces {
                let across = (b - a).cross(c - a);
                assert!(across.dot(contact.way) * side >= -1e-6);
                assert!((a - contact.centre).dot(contact.way).abs() < 1e-3);
            }
        }
        for crack in &contact.cracks {
            for point in crack {
                assert!(is_on_the_wall(*point), "{point}");
                // Drawn before, it is where they part after.
                for faces in &faces {
                    assert!(faces.iter().flatten().any(|it| it == point), "{point}");
                }
            }
            on_the_front += usize::from(crack.iter().all(|it| (it.z - 0.1).abs() < 1e-4));
        }
    }
    assert!(on_the_front >= file.pieces.len(), "{on_the_front}");
}

#[test]
fn a_script_that_asks_for_a_module_without_a_line_stops_the_build() {
    let workshop = Workshop::new(ALL);
    for args in [
        &["export", "shed.kasset", "--engine"][..],
        &["export", "--all", "--engine", "--trust"],
        &["export", "--all", "--plan", "--trust"],
    ] {
        let output = workshop.run(args);
        assert_eq!(output.status.code(), Some(1));
        let said = text(&output.stderr);
        // The matter is in a file that the shed asks for: that one has the line.
        for wanted in [
            "concrete.luau:2 asks for the module",
            "destruction = true",
            "[modules]",
            "kassets.toml",
        ] {
            assert!(said.contains(wanted), "{wanted}: {said}");
        }
        assert!(!workshop.at("kassets").exists());
    }
    // A matter that is only a name asks for nothing.
    workshop.put("concrete.luau", "return ka.matter('concrete')\n");
    workshop.builds("shed.kasset");
    let described = workshop.json("outputs/shed.json");
    assert_eq!(node(&described, "wall")["matter"], Value::Null);
}

#[test]
fn a_module_that_is_off_lists_what_is_left_out() {
    let says = format!("{OFF}{ALL}");
    let workshop = Workshop::new(&says);
    let planned = workshop.says(&["export", "--all", "--plan", "--trust", "--json"]);
    let said = workshop.says(&["export", "--all", "--engine", "--trust", "--json"]);
    assert_eq!(planned["lost"], said["lost"]);
    let lost = sentences(&said["lost"]);
    let wanted = "shed: the part \"shed/wall\" is not broken into pieces, as kassets.toml says destruction = false";
    assert_eq!(lost, [wanted]);
    let index = workshop.json("index.json");
    assert_eq!(index["left_out"], json!({ "destruction": ["shed"] }));
    assert!(!workshop.at(BUILD).join("pieces").exists());
}

#[test]
fn what_an_engine_has_is_not_taken_away_in_silence() {
    let plan = ["export", "--all", "--plan", "--trust", "--json"];
    let build = ["export", "--all", "--engine", "--trust", "--json"];
    let workshop = Workshop::new(&format!("{ON}{ALL}"));
    let planned = workshop.says(&plan);
    assert_eq!(planned["outputs"][0]["pieces"], "pieces/shed.pieces");
    assert_eq!(planned["pieces_gone"], json!([]));
    workshop.says(&build);
    let planned = workshop.says(&plan);
    assert_eq!(planned["is_same"], true);

    // Without its file, the output is written again.
    let file = workshop.at(BUILD).join("pieces/shed.pieces");
    fs::remove_file(&file).unwrap();
    let planned = workshop.says(&plan);
    assert_eq!(planned["damaged"], json!(["pieces/shed.pieces"]));
    workshop.says(&build);
    assert!(file.exists());

    workshop.put("kassets.toml", format!("{OFF}{ALL}"));
    let planned = workshop.says(&plan);
    assert_eq!(planned["pieces_gone"], json!(["pieces/shed.pieces"]));
    assert_eq!(planned["outputs"][0]["state"], "changed");
    let output = workshop.run(&plan[..4]);
    let said = text(&output.stdout);
    assert!(
        said.contains("pieces that leave the build: pieces/shed.pieces"),
        "{said}"
    );
    assert!(file.exists());
    let said = workshop.says(&build);
    assert_eq!(said["removed"], json!(["pieces/shed.pieces"]));
    assert!(!file.exists());
}

#[test]
fn the_folder_of_the_pieces_goes_with_its_last_file() {
    let build = ["export", "--all", "--engine", "--trust", "--json"];
    let other = "\"other.kasset\" = \"always\"\n";
    let workshop = Workshop::new(&format!("{ON}{ALL}{other}"));
    workshop.put("other.kasset", shed(BROKEN).replace("'shed'", "'other'"));
    let folder = workshop.at(BUILD).join("pieces");
    workshop.says(&build);
    let names = || fs::read_dir(&folder).unwrap().count();
    assert_eq!(names(), 2);

    // Another output still has pieces.
    workshop.put("other.kasset", shed("").replace("'shed'", "'other'"));
    let said = workshop.says(&build);
    assert_eq!(said["removed"], json!(["pieces/other.pieces"]));
    assert_eq!(names(), 1);

    workshop.put("kassets.toml", format!("{OFF}{ALL}{other}"));
    let said = workshop.says(&build);
    assert_eq!(said["removed"], json!(["pieces/shed.pieces"]));
    assert!(!folder.exists());

    // What somebody put there stays, and its folder too.
    workshop.put("kassets.toml", format!("{ON}{ALL}{other}"));
    workshop.says(&build);
    fs::write(folder.join("note.txt"), "mine").unwrap();
    workshop.put("kassets.toml", format!("{OFF}{ALL}{other}"));
    workshop.says(&build);
    assert_eq!(fs::read(folder.join("note.txt")).unwrap(), b"mine");
    assert_eq!(names(), 1);
}

#[test]
fn a_change_of_the_wall_changes_the_fingerprint() {
    let workshop = Workshop::new(ON);
    let made_from = || {
        workshop.builds("shed.kasset");
        workshop.pieces("outputs/shed.json").part("wall").made_from
    };
    let first = made_from();
    assert_eq!(made_from(), first);
    // The colours change nothing of the pieces.
    workshop.put("concrete.luau", CONCRETE.replace("#8c8379", "#406080"));
    assert_eq!(made_from(), first);
    workshop.put("concrete.luau", CONCRETE.replace("0.3", "0.4"));
    let coarser = made_from();
    workshop.put("concrete.luau", CONCRETE.replace("0.3,", "0.3, seed = 2,"));
    let otherwise = made_from();
    workshop.put("concrete.luau", CONCRETE);
    workshop.put(
        "shed.kasset",
        shed(BROKEN).replace("ka.box(2,", "ka.box(2.5,"),
    );
    let wider = made_from();
    let all = BTreeSet::from([first, coarser, otherwise, wider]);
    assert_eq!(all.len(), 4);
}

#[test]
fn what_a_game_notes_of_a_piece_stays_when_a_part_comes_before() {
    let workshop = Workshop::new(ON);
    // From the first row of the part.
    let noted = |file: &File| {
        let part = file.part("wall");
        let (first, contacts) = (part.pieces.start, part.contacts.clone());
        let pieces = file.pieces[part.pieces.clone()].iter();
        let pieces: Vec<_> = pieces.map(|it| (it.volume, it.centre)).collect();
        let contacts = file.contacts[contacts].iter();
        let contacts =
            contacts.map(|it| (it.pieces.map(|piece| piece - first), it.area, it.centre));
        (part.made_from, pieces, contacts.collect::<Vec<_>>())
    };
    workshop.builds("shed.kasset");
    let alone = workshop.pieces("outputs/shed.json");
    assert_eq!(alone.part("wall").pieces.start, 0);

    let kerb =
        "ka.part('kerb', { ka.box(1, 0.4, 0.4):move(0, 0.2, 3) }, { matter = concrete }),\n\t\t";
    let wall = "ka.part('wall',";
    let after = shed(BROKEN).replace(wall, &format!("{kerb}{wall}"));
    workshop.put("shed.kasset", after);
    workshop.builds("shed.kasset");
    let after = workshop.pieces("outputs/shed.json");
    assert!(after.part("wall").pieces.start > 0, "the kerb is before");
    assert!(after.part("wall").contacts.start > 0);
    assert!(noted(&after) == noted(&alone));
}

/// Three parts of concrete, of which one is only moved, and one is renamed.
fn site(renamed: &str, more: &str, moved: u32) -> String {
    format!(
        "local concrete = require('./concrete.luau')\n\
         return ka.model({{ version = 1, make = function()\n\
         \treturn ka.part('site', {{\n\
         \t\tka.part({renamed}),\n\
         \t\tka.part('wall_b', {{ ka.box(1, 1, 0.2) }}):move({moved}, 0, 0),{more}\n\
         \t}}, {{ matter = concrete }})\n\
         end }})\n"
    )
}

#[test]
fn a_build_says_which_parts_went_and_which_have_other_pieces() {
    let all = ON.to_owned() + "\n[engine.models]\n\"site.kasset\" = \"always\"\n";
    let workshop = Workshop::new(&all);
    let plan = ["export", "--all", "--plan", "--trust", "--json"];
    let build = ["export", "--all", "--engine", "--trust", "--json"];
    let of = |gone: &[&str], came: &[&str], other: &[&str]| json!([{ "output": "site", "gone": gone, "came": came, "other_pieces": other, "no_pieces": [] }]);
    let wall = "'wall_a', { ka.box(2, 1, 0.2) }";
    let front = "'wall_front', { ka.box(2, 1, 0.2) }";
    workshop.put("site.kasset", site(wall, "", 3));
    // Nothing was there to be compared.
    assert_eq!(workshop.says(&plan)["parts"], json!([]));
    assert_eq!(workshop.says(&build)["parts"], json!([]));

    // Moved, it is the same part with the same pieces.
    workshop.put("site.kasset", site(wall, "", 4));
    let planned = workshop.says(&plan);
    assert_eq!(planned["outputs"][0]["state"], "changed");
    assert_eq!(planned["parts"], json!([]));

    // Renamed without an `id`, it is another one. The plan and the two builds say it, and the text too.
    workshop.put("site.kasset", site(front, "", 3));
    let wanted = of(&["wall_a"], &["wall_front"], &[]);
    assert_eq!(workshop.says(&plan)["parts"], wanted);
    let said = text(&workshop.run(&plan[..4]).stdout);
    let line = "in site, wall_a is gone; wall_front is new. What was noted";
    assert!(said.contains(line), "{said}");
    let output = workshop.run(&build);
    assert_eq!(document(&output)["parts"], wanted);
    let warned = text(&output.stderr);
    assert!(warned.contains(&format!("warning: {line}")), "{warned}");

    // With it, it is the one it was.
    let kept = "'wall_east', { ka.box(2, 1, 0.2) }, { id = 'wall_front' }";
    workshop.put("site.kasset", site(kept, "", 3));
    assert_eq!(workshop.builds("site.kasset")["parts"], json!([]));

    // Another shape is other pieces, and one more part loses nothing.
    let wider = "'wall_east', { ka.box(2.5, 1, 0.2) }, { id = 'wall_front' }";
    workshop.put("site.kasset", site(wider, "", 3));
    let said = workshop.builds("site.kasset");
    assert_eq!(said["parts"], of(&[], &[], &["wall_front"]));
    let post = " ka.part('post', { ka.box(0.4, 2, 0.4) })";
    workshop.put("site.kasset", site(wider, post, 3));
    let output = workshop.run(&["export", "site.kasset", "--engine"]);
    let said = text(&output.stdout);
    assert!(said.starts_with("in site, post is new\n"), "{said}");
    assert!(!text(&output.stderr).contains("post"));

    // One that breaks no more, while another does; then none.
    let whole = site(wider, post, 3).replace(
        "ka.box(1, 1, 0.2) })",
        "ka.box(1, 1, 0.2) }, { matter = ka.matter('concrete') })",
    );
    assert_ne!(whole, site(wider, post, 3));
    workshop.put("site.kasset", &whole);
    let said = workshop.builds("site.kasset");
    assert_eq!(said["parts"][0]["no_pieces"], json!(["wall_b"]));
    assert_eq!(said["parts"][0]["other_pieces"], json!([]));
    let none = whole.replace("matter = concrete", "matter = ka.matter('concrete')");
    workshop.put("site.kasset", none);
    let output = workshop.run(&["export", "site.kasset", "--engine"]);
    let warned = text(&output.stderr);
    let line = "in site, wall_front and post have no pieces any more";
    assert!(warned.contains(line), "{warned}");
}

#[test]
fn a_wall_in_a_mirror_has_its_pieces_in_the_mirror() {
    let workshop = Workshop::new(ON);
    // Its foot goes to one side: its mirror is another one.
    let wall = "\
local concrete = require('./concrete.luau')
local wall = ka.model({ id = 'wall', version = 1, make = function()
	local ring = { { 0, 0, 0 }, { 1, 0, 0 }, { 1, 0, 0.3 }, { 0.3, 0, 0.3 }, { 0.3, 0, 1 }, { 0, 0, 1 } }
	return ka.part('wall', { ka.extruded(ring, 0.4) }, { matter = concrete })
end })
return ka.model({ version = 1, make = function()
	return ka.part('pair', {
		wall:make():named('one'),
		wall:make():mirror('x'):named('other'),
	})
end })
";
    workshop.put("pair.kasset", wall);
    workshop.builds("pair.kasset");
    let index = workshop.json("index.json");
    let outputs = index["outputs"].as_array().unwrap();
    let pieces = |id: &str| {
        let output = outputs.iter().find(|it| it["id"] == id);
        let output = output.unwrap_or_else(|| panic!("no {id}: {index:#}"));
        workshop.pieces(output["file"].as_str().unwrap())
    };
    let (one, other) = (pieces("wall"), pieces("wall~mirrored"));
    assert_eq!(one.pieces.len(), other.pieces.len());
    for (one, other) in one.pieces.iter().zip(&other.pieces) {
        near(one.volume.into(), other.volume.into(), 1e-6);
        let flipped = Vec3::new(-other.centre.x, other.centre.y, other.centre.z);
        assert!(one.centre.distance(flipped) < 1e-5);
        // The outside is still outside.
        let faces: Vec<[Vec3; 3]> = other.runs.iter().flat_map(Run::faces).collect();
        assert_eq!(open_sides(&faces), 0);
        near(volume(&faces).0, other.volume.into(), 1e-5);
    }
}

#[test]
fn two_walls_of_one_model_do_not_break_alike() {
    let workshop = Workshop::new(ON);
    let pair = "\
local concrete = require('./concrete.luau')
return ka.model({ version = 1, make = function()
	return ka.part('pair', {
		ka.part('east', { ka.box(1, 1, 0.2) }),
		ka.part('west', { ka.box(1, 1, 0.2) }),
	}, { matter = concrete })
end })
";
    workshop.put("pair.kasset", pair);
    workshop.builds("pair.kasset");
    let file = workshop.pieces("outputs/pair.json");
    let (east, west) = (file.part("east"), file.part("west"));
    assert_ne!(east.made_from, west.made_from);
    assert_eq!(east.pieces.end, west.pieces.start);
    // Each names its own pieces.
    for part in [east, west] {
        for contact in &file.contacts[part.contacts.clone()] {
            assert!(contact.pieces.iter().all(|it| part.pieces.contains(it)));
        }
    }
    let centre = |part: &Part| file.pieces[part.pieces.start].centre;
    assert_ne!(centre(east), centre(west));
}

/// A wall whose seed is a setting, and a street that has it in two ways, and a thick one of larger pieces.
const STREET: &str = "\
local wall = require('./wall.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('street', {
		wall:make():named('a'),
		wall:make({ look = 1 }):move(3, 0, 0):named('b'),
		wall:make({ size = 0.5 }):move(6, 0, 0):named('c'),
	})
end })
";
const LOOKS: &str = "\
return ka.model({ version = 1, settings = { ka.whole('look', 0), ka.length('size', 0.3, { min = 0.1, max = 1 }) }, make = function(s)
	local concrete = ka.matter('concrete', { pieces = s.size, seed = s.look })
	return ka.part('wall', { ka.box(2, 1, 0.2) }, { matter = concrete })
end })
";

#[test]
fn one_wall_breaks_in_several_ways_in_a_street() {
    let workshop = Workshop::new(ON);
    workshop.put("wall.kasset", LOOKS);
    workshop.put("street.kasset", STREET);
    workshop.builds("street.kasset");
    let index = workshop.json("index.json");
    // One thing for a game, and three outputs, each with its own pieces.
    let matters = json!([{ "id": "concrete", "name": "concrete" }]);
    assert_eq!(index["matters"], matters);
    let files = each(&index["outputs"], "file");
    let walls = files.iter().filter(|file| file.contains("wall"));
    let made_from = walls.map(|file| {
        let described = workshop.json(file);
        assert_eq!(node(&described, "")["matter"], "concrete");
        workshop.pieces(file).part("").made_from
    });
    let made_from: BTreeSet<[u8; 32]> = made_from.collect();
    assert_eq!(made_from.len(), 3, "{files:?}");

    // One line too for whoever looks at the street, with each way to break it.
    let found = workshop.says(&["inspect", "street.kasset", "--pieces", "--json"]);
    let breaks = [(0.3, 0), (0.3, 1), (0.5, 0)];
    let breaks = breaks
        .map(|(size, seed)| json!({ "pieces": size, "into": null, "inside": null, "seed": seed }));
    let matters = json!([{ "name": "concrete", "id": "concrete", "breaks": breaks }]);
    assert_eq!(found["matters"], matters);
    for name in ["a", "b", "c"] {
        let pieces = &part(&found, &format!("street/{name}"))["pieces"];
        assert!(pieces["count"].as_u64() > Some(1), "{name}: {pieces}");
        assert_eq!(pieces["same_as"], Value::Null, "{name}");
    }
}

/// A wall, and two parts that cannot be broken.
const YARD: &str = "\
local concrete = require('./concrete.luau')
local dust = ka.matter('dust', { pieces = 0.01 })
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		ka.part('steps', { ka.box(1, 0.2, 1), ka.skin({ ka.ring(1, 0.5, 0.1), ka.ring(1, 0.5, 0.3) }, { open = 'end' }) }),
		ka.part('slab', { ka.box(4, 0.2, 4) }, { matter = dust }),
		ka.part('wall', { ka.box(1, 1, 0.2) }),
	}, { matter = concrete })
end })
";

#[test]
fn what_cannot_be_broken_is_said_and_the_build_is_made() {
    let workshop = Workshop::new(ON);
    workshop.put("yard.kasset", YARD);
    let said = workshop.builds("yard.kasset");
    let lost = sentences(&said["lost"]);
    assert_eq!(lost.len(), 2, "{lost:?}");
    for (part, why) in [("steps", "2 shapes"), ("slab", "a larger size makes fewer")] {
        let is_it = |it: &&str| it.contains(&format!("\"yard/{part}\"")) && it.contains(why);
        assert!(lost.iter().any(is_it), "{part}: {lost:?}");
    }
    let file = workshop.pieces("outputs/yard.json");
    assert_eq!(file.parts.len(), 1);
    assert_eq!(file.parts[0].id, "wall");
    // A game still knows what they are made of.
    let described = workshop.json("outputs/yard.json");
    assert_eq!(node(&described, "steps")["matter"], "concrete");
    assert_eq!(node(&described, "slab")["matter"], "dust");
    // And that these two were to be broken, and are not.
    assert_eq!(described["not_broken"], json!(["steps", "slab"]));
}

/// The slab is refused as it is broken, the steps before anything is: each is where its node is.
#[test]
fn not_broken_is_in_the_order_of_the_nodes() {
    let workshop = Workshop::new(ON);
    let steps = "\t\tka.part('steps', { ka.box(1, 0.2, 1), ka.skin({ ka.ring(1, 0.5, 0.1), ka.ring(1, 0.5, 0.3) }, { open = 'end' }) }),\n";
    let slab = "\t\tka.part('slab', { ka.box(4, 0.2, 4) }, { matter = dust }),\n";
    let swapped = YARD.replace(&format!("{steps}{slab}"), &format!("{slab}{steps}"));
    assert_ne!(swapped, YARD);
    workshop.put("yard.kasset", swapped);
    workshop.builds("yard.kasset");
    let described = workshop.json("outputs/yard.json");
    assert_eq!(described["not_broken"], json!(["slab", "steps"]));
}

#[test]
fn a_matter_that_breaks_nothing_is_said() {
    let workshop = Workshop::new(ON);
    workshop.put("wall.kasset", LOOKS);
    let yard = "\
local concrete = require('./concrete.luau')
local wall = require('./wall.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', { wall:make() }, { matter = concrete })
end })
";
    workshop.put("yard.kasset", yard);
    let fence = "\
local concrete = ka.matter('concrete', { pieces = 3 })
return ka.model({ version = 1, make = function()
	return ka.part('fence', {
		ka.part('wall', { ka.box(9, 1, 0.2) }),
		ka.part('east', { ka.box(0.1, 1, 0.1) }):move(1, 0, 1),
		ka.part('west', { ka.box(0.1, 1, 0.1) }):move(2, 0, 1),
	}, { matter = concrete })
end })
";
    workshop.put("fence.kasset", fence);
    for (script, of, why, not_broken) in [
        (
            "yard.kasset",
            "\"yard\"",
            "a model that is placed keeps its own matter",
            json!([""]),
        ),
        (
            "fence.kasset",
            "\"fence/east\"",
            "to keep it whole (in 2 places)",
            json!(["east", "west"]),
        ),
    ] {
        let said = workshop.builds(script);
        let lost = sentences(&said["lost"]);
        let [what] = lost[..] else {
            panic!("{lost:?}");
        };
        assert!(what.contains(of) && what.contains(why), "{what}");
        let described = workshop.json(&format!("outputs/{}", script.replace("kasset", "json")));
        assert_eq!(described["not_broken"], not_broken);
    }
    // The file has the wall of the fence alone, and no part in one piece.
    let ids = workshop.pieces("outputs/fence.json").parts.into_iter();
    assert_eq!(ids.map(|it| it.id).collect::<Vec<_>>(), ["wall"]);

    for (script, path, why) in [
        ("yard.kasset", "yard", "keeps its own matter"),
        ("fence.kasset", "fence/east", "pieces of 3 m are too large"),
    ] {
        let found = workshop.says(&["inspect", script, "--pieces", "--json"]);
        let pieces = &part(&found, path)["pieces"];
        assert_eq!(pieces["count"], Value::Null);
        assert!(pieces["why"].as_str().unwrap().contains(why), "{pieces}");
        let said = text(&workshop.run(&["inspect", script, "--pieces"]).stdout);
        let name = path.rsplit('/').next().unwrap();
        let row = row(&said, name);
        assert!(row.contains("not broken: ") && row.contains(why), "{said}");
    }
}

#[test]
fn the_wall_with_a_window_of_the_document_is_broken() {
    let written = include_str!("../../../docs/scripts.md");
    let mut blocks = written.split("```lua\n").skip(1);
    let wall = blocks.find(|it| it.starts_with("-- window.kasset"));
    let wall = wall.unwrap().split("```").next().unwrap();
    let workshop = Workshop::new(ON);
    workshop.put("window.kasset", wall);
    let found = workshop.says(&["inspect", "window.kasset", "--pieces", "--json"]);
    // It stands on the ground, and goes behind.
    let own_box = &part(&found, "wall")["box"];
    for (end, wanted) in [("min", [0.0, 0.0, -0.2]), ("max", [4.0, 3.0, 0.0])] {
        for (axis, wanted) in wanted.into_iter().enumerate() {
            near(own_box[end][axis].as_f64().unwrap(), wanted, 1e-5);
        }
    }
    assert!(part(&found, "wall")["pieces"]["count"].as_u64() > Some(100));
    workshop.builds("window.kasset");
    let file = workshop.pieces("outputs/window.json");
    let whole: f64 = file.pieces.iter().map(|it| f64::from(it.volume)).sum();
    near(whole, (4.0 * 3.0 - 1.0 * 1.2) * 0.2, 1e-3);
}

#[test]
fn an_open_part_is_said_as_not_broken() {
    let workshop = Workshop::new(ON);
    let yard = "\
local concrete = require('./concrete.luau')
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		ka.part('bowl', { ka.skin({ ka.ring(0.4, 0.4, 0), ka.ring(0.6, 0.6, 0.3) }, { open = 'end' }) }),
		ka.part('wall', { ka.box(1, 1, 0.2) }):move(2, 0, 0),
	}, { matter = concrete })
end })
";
    workshop.put("yard.kasset", yard);
    let said = workshop.builds("yard.kasset");
    let lost = sentences(&said["lost"]);
    let is_it = |it: &&str| it.contains("\"yard/bowl\"") && it.contains("its shape is open");
    assert!(lost.iter().any(is_it), "{lost:?}");
    let described = workshop.json("outputs/yard.json");
    assert_eq!(described["not_broken"], json!(["bowl"]));
    let file = workshop.pieces("outputs/yard.json");
    assert_eq!(file.parts.len(), 1);
    assert_eq!(file.parts[0].id, "wall");
}

/// Twenty blocks of 1,728 pieces: each is under all the limits alone.
const BLOCKS: &str = "\
local stone = ka.matter('stone', { pieces = 1 })
return ka.model({ version = 1, make = function()
	local blocks = {}
	for at = 1, 20 do
		blocks[at] = ka.part('block_' .. at, { ka.box(12, 12, 12) }):move(at * 20, 0, 0)
	end
	return ka.part('yard', blocks, { matter = stone })
end })
";

#[test]
fn the_parts_of_an_output_have_one_limit_for_all() {
    let workshop = Workshop::new(ON);
    workshop.put("yard.kasset", BLOCKS);
    let output = workshop.run(&["export", "yard.kasset", "--engine"]);
    assert_eq!(output.status.code(), Some(1));
    let said = text(&output.stderr);
    for wanted in [
        "\"yard/block_",
        "all together",
        // How far it went, and the limit.
        " of its 20 parts fit in the 2,000,000 triangles",
        "goes past them. A larger size makes fewer",
    ] {
        assert!(said.contains(wanted), "{wanted}: {said}");
    }
    // The script is named once.
    assert!(
        said.starts_with("error: yard.kasset: its parts are"),
        "{said}"
    );
    // Not the first one: it is what those before it took.
    assert!(!said.contains("\"yard/block_1\""), "{said}");
    assert!(!workshop.at("kassets").exists());
}

#[test]
fn the_part_that_is_too_much_is_the_same_one_each_time() {
    let workshop = Workshop::with_yard(BLOCKS);
    let said = |cores: usize, args: &[&str]| {
        let output = workshop.run_on(Some(cores), args);
        let said = format!("{}{}", text(&output.stdout), text(&output.stderr));
        (output.status.code(), said)
    };
    for args in [
        &["export", "yard.kasset", "--engine"][..],
        &["inspect", "yard.kasset", "--pieces"][..],
        &["inspect", "yard.kasset", "--pieces", "--json"][..],
    ] {
        let one = said(1, args);
        assert!(one.1.contains("all together"), "{}", one.1);
        assert_eq!(said(8, args), one);
    }
    assert!(!workshop.at("kassets").exists());
}

/// Walls that each break in their own way, a crate whose boards go through its battens, a part that cannot be
/// broken and one whose pieces are too many.
const WALLS: &str = "\
local concrete = require('./concrete.luau')
local dust = ka.matter('dust', { pieces = 0.01 })
return ka.model({ version = 1, make = function()
	local parts = {}
	for at = 1, 12 do
		parts[at] = ka.part('wall_' .. at, { ka.box(0.5 + at * 0.25, 1 + at * 0.1, 0.2) }):move(at * 4, 0, 0)
	end
	parts[13] = ka.part('crate', {
		ka.box(1, 0.1, 1),
		ka.box(0.1, 1, 1):move(0.3, 0, 0),
		ka.box(0.1, 1, 1):move(-0.3, 0, 0),
	}):move(0, 0, 5)
	parts[14] = ka.part('steps', { ka.box(1, 0.2, 1), ka.skin({ ka.ring(1, 0.5, 0.1), ka.ring(1, 0.5, 0.3) }, { open = 'end' }) }):move(0, 0, -5)
	parts[15] = ka.part('slab', { ka.box(4, 0.2, 4) }, { matter = dust }):move(10, 0, -5)
	return ka.part('yard', parts, { matter = concrete })
end })
";

#[test]
fn a_model_breaks_the_same_on_one_core_and_on_many() {
    let workshop = Workshop::with_yard(WALLS);
    let built = |cores: usize| {
        let output = workshop.run_on(
            Some(cores),
            &["export", "yard.kasset", "--engine", "--json"],
        );
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let files = workshop.files();
        fs::remove_dir_all(workshop.at("kassets")).unwrap();
        (text(&output.stdout), files)
    };
    let one = built(1);
    let pieces = one.1.iter().find(|(name, _)| name.ends_with(".pieces"));
    let file = File::read(pieces.unwrap_or_else(|| panic!("{:?}", one.1.keys())).1);
    assert!(file.parts.len() >= 12, "{:?}", one.1.keys());
    let counted = |cores: usize| {
        let args = ["inspect", "yard.kasset", "--pieces"];
        text(&workshop.run_on(Some(cores), &args).stdout)
    };
    let lines = counted(1);
    let is_counted = lines.lines().any(|line| line.starts_with("pieces "));
    assert!(is_counted, "{lines}");
    for _ in 0..2 {
        assert!(built(8) == one);
        assert_eq!(counted(8), lines);
    }
}

/// A column that takes more than all that there is, by its sides that each go through all of its pieces, and a wall
/// after it.
const HEAVY: &str = "\
local stone = ka.matter('stone', { pieces = 1 })
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		ka.part('column', { ka.extruded(ka.ring(0.3, 0.3, 0, { sides = 900 }), 1500) }),
		ka.part('wall', { ka.box(3, 2, 0.2) }):move(5, 0, 0),
	}, { matter = stone })
end })
";

#[test]
fn a_part_that_is_too_heavy_alone_is_said_and_the_others_are_broken() {
    let workshop = Workshop::with_yard(HEAVY);
    let why = "in pieces so small, it would make more than";
    let said = workshop.builds("yard.kasset");
    let lost = sentences(&said["lost"]);
    let is_it = |it: &&str| it.contains("\"yard/column\"") && it.contains(why);
    assert!(lost.iter().any(is_it), "{lost:?}");
    let described = workshop.json("outputs/yard.json");
    assert_eq!(described["not_broken"], json!(["column"]));
    let file = workshop.pieces("outputs/yard.json");
    let ids: Vec<&str> = file.parts.iter().map(|part| part.id.as_str()).collect();
    assert_eq!(ids, ["wall"]);

    // The two commands say the same.
    let found = workshop.says(&["inspect", "yard.kasset", "--pieces", "--json"]);
    let of = |path: &str| part(&found, path)["pieces"].clone();
    assert!(of("yard/column")["why"].as_str().unwrap().contains(why));
    assert_eq!(of("yard/wall")["count"], file.pieces.len());
    assert_eq!(found["pieces_stopped"], Value::Null);
    let (_, said) = workshop.draws(&["--broken", "0.5"]);
    assert_eq!(said["broken"]["pieces"], file.pieces.len());
    let whole = drawn_findings(&said, "cannot_break");
    let [column] = &whole[..] else {
        panic!("{whole:?}");
    };
    assert_eq!(column["object"], "yard/column");
    assert!(column["message"].as_str().unwrap().contains(why));
}

#[test]
fn what_a_command_breaks_has_one_limit_for_all() {
    let workshop = Workshop::with_yard(BLOCKS);
    let found = workshop.says(&["inspect", "yard.kasset", "--pieces", "--json"]);
    let stopped = &found["pieces_stopped"];
    let why = stopped["why"].as_str().unwrap();
    assert!(why.contains("all together"), "{why}");
    let blocks: Vec<String> = (1..=20).map(|at| format!("yard/block_{at}")).collect();
    let at = blocks
        .iter()
        .position(|path| stopped["at"] == path.as_str());
    let at = at.expect("it is one of them");
    // Not the first one: it is what those before it took.
    assert!(at > 0);
    let fit = format!("{at} of its 20 parts fit in the 2,000,000 triangles");
    assert!(why.contains(&fit), "{why}");
    for (index, path) in blocks.iter().enumerate() {
        let pieces = &part(&found, path)["pieces"];
        assert_eq!(pieces["count"].is_null(), index >= at, "{path}: {pieces}");
        assert_eq!(pieces["why"], Value::Null);
    }
    let said = text(&workshop.run(&["inspect", "yard.kasset", "--pieces"]).stdout);
    let line = said.lines().find(|line| line.starts_with("pieces "));
    let line = line.unwrap_or_else(|| panic!("{said}"));
    let from = format!("not counted from {} on", blocks[at]);
    assert!(
        line.contains("more than ") && line.contains(&from),
        "{line}"
    );
    assert!(row(&said, "block_20").ends_with("not counted"), "{said}");

    let wanted = format!("all together: {fit}");
    workshop.refuses("yard.kasset", &["--broken", "0"], 1, &wanted);
}

/// A block of 1,728 pieces with a cap on it, a little longer by `grow`: too much twenty times together, as
/// [`BLOCKS`], and each one under all the limits alone.
const CAPPED: &str = "\
local stone = ka.matter('stone', { pieces = 1 })
return ka.model({ version = 1,
	settings = { ka.length('grow', 0, { min = 0, max = 1 }) },
	make = function(s)
		return ka.part('block', {
			ka.part('stone', { ka.box(12 + s.grow, 12, 12):move(0, 6, 0) }),
			ka.part('cap', { ka.box(2, 0.5, 2):move(0, 12.25, 0) }),
		}, { matter = stone })
	end,
})
";

/// Twenty of [`CAPPED`], each a model of its own, in a `block.kasset`.
const LARGE: &str = "\
local block = require('./block.kasset')
return ka.model({ version = 1, make = function()
	local blocks = {}
	for at = 1, 20 do
		blocks[at] = block:make({ grow = at / 100 }):move(at * 20, 0, 0):named('block_' .. at)
	end
	return ka.part('yard', blocks)
end })
";

#[test]
fn a_large_building_says_what_rests_in_each_of_its_models() {
    let workshop = Workshop::new(ON);
    workshop.put("block.kasset", CAPPED);
    workshop.put("yard.kasset", LARGE);
    // Each is an output of its own in a build, with all of the limit.
    let found = workshop.says(&["inspect", "yard.kasset", "--pieces", "--json"]);
    assert_eq!(
        found["pieces_stopped"],
        Value::Null,
        "{}",
        found["pieces_stopped"]
    );
    for at in 1..=20 {
        let pieces = &part(&found, &format!("yard/block_{at}/stone"))["pieces"];
        assert!(pieces["count"].as_u64() > Some(1_000), "{at}: {pieces}");
    }
    let rests = found["rests"].as_array().unwrap();
    let between = rests.iter().map(|it| it["between"].clone());
    let wanted = (1..=20).map(|at| {
        json!([
            format!("yard/block_{at}/stone"),
            format!("yard/block_{at}/cap")
        ])
    });
    assert_eq!(
        between.collect::<Vec<Value>>(),
        wanted.collect::<Vec<Value>>()
    );
    let said = text(&workshop.run(&["inspect", "yard.kasset", "--pieces"]).stdout);
    assert!(said.contains("rests      "), "{said}");
}

#[test]
fn a_large_building_is_drawn_broken_by_a_command() {
    let workshop = Workshop::new(ON);
    workshop.put("block.kasset", CAPPED);
    workshop.put("yard.kasset", LARGE);
    let found = workshop.says(&["inspect", "yard.kasset", "--pieces", "--json"]);
    assert_eq!(found["pieces_stopped"], Value::Null);
    let parts = found["parts"].as_array().unwrap().iter();
    let counts = parts.filter_map(|it| it["pieces"]["count"].as_u64());
    let counts: Vec<u64> = counts.collect();
    // The stone and the cap of each block.
    assert_eq!(counts.len(), 40);
    // Each is an output of its own, with all of the limit, as in a build.
    let (picture, said) = workshop.draws(&["--broken", "0.5"]);
    assert_eq!(said["broken"]["pieces"], counts.iter().sum::<u64>());
    let whole = drawn_findings(&said, "cannot_break");
    assert!(whole.is_empty(), "{whole:?}");
    assert!(picture.pixels().any(|pixel| pixel.0[3] == 255));
}

#[test]
fn what_is_only_inside_a_part_that_is_refused_is_not_in_the_build() {
    let workshop = Workshop::new(ON);
    let grit = "pieces = 0.01, inside = ka.material('grit', { tint = '#202020' })";
    workshop.put("yard.kasset", YARD.replace("pieces = 0.01", grit));
    workshop.builds("yard.kasset");
    let described = workshop.json("outputs/yard.json");
    assert_eq!(described["not_broken"], json!(["steps", "slab"]));
    let index = workshop.json("index.json");
    let materials = each(&index["materials"], "id");
    // That of the wall is there.
    assert!(materials.contains(&"raw"), "{materials:?}");
    assert!(!materials.contains(&"grit"), "{materials:?}");
}

#[test]
fn a_file_in_a_part_with_a_matter_is_said_as_not_broken() {
    let yard = "\
local concrete = require('./concrete.luau')
local chair = ka.file('./chair_simple.glb')
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		ka.part('wall', { ka.box(1, 1, 0.2) }),
		chair:make():named('chair'):move(3, 0, 0),
	}, { matter = concrete })
end })
";
    let workshop = Workshop::with_yard(yard);
    let chair = fs::read(common::demo().join("chair_simple.glb")).unwrap();
    workshop.put("chair_simple.glb", chair);
    let said = workshop.builds("yard.kasset");
    let lost = sentences(&said["lost"]);
    let is_it = |it: &&str| it.contains("\"yard/chair\"") && it.contains("a file gives it");
    assert_eq!(lost.into_iter().filter(is_it).count(), 1);
    let described = workshop.json("outputs/yard.json");
    assert_eq!(described["not_broken"], json!(["chair"]));

    let found = workshop.says(&["inspect", "yard.kasset", "--pieces", "--json"]);
    let pieces = &part(&found, "yard/chair")["pieces"];
    assert_eq!(pieces["count"], Value::Null);
    let why = pieces["why"].as_str().unwrap();
    assert!(why.contains("a file gives it"), "{why}");
    assert!(part(&found, "yard/wall")["pieces"]["count"].as_u64() > Some(1));
}

/// What a script adds to a build, while `go_on` says so.
fn added(
    workshop: &Workshop,
    script: &str,
    go_on: &dyn Fn() -> bool,
) -> Result<Added, EngineError> {
    let folder = Folder::open(workshop.project.path()).unwrap();
    let folder = folder.known_as_project();
    let runnable = Runnable::named(&folder, &folder.root().join(script)).unwrap();
    let asked = Asked {
        breaks: true,
        on_grid: true,
        ..Asked::default()
    };
    let limits = kassets_script::Limits::default();
    let (stop, mut files) = (Stop::default(), Files::default());
    let made = kassets_script::model(&runnable, &asked, &limits, &stop, &mut files).unwrap();
    let ran = Ran {
        folder: &folder,
        model: &made.reading.model,
        made_of: &made.made_of,
        destruction: true,
        signs: &made.signs,
        line_of: &|_| None,
        go_on,
        threads: kassets_core::threads::cores(),
        kept: None,
    };
    Building::new(folder.root(), |_| Ok(None)).piece(&ran)
}

#[test]
fn a_build_that_is_stopped_while_it_breaks_adds_nothing() {
    let workshop = Workshop::new(ON);
    let calls = Cell::new(0_u32);
    let whole = added(&workshop, "shed.kasset", &|| {
        calls.set(calls.get() + 1);
        true
    });
    assert!(whole.is_ok());
    let calls = calls.get();
    assert!(calls > 35, "{calls}: once for each cell at least");
    for before in [0, calls / 2] {
        let left = Cell::new(before);
        let stopped = added(&workshop, "shed.kasset", &|| {
            let goes_on = left.get() > 0;
            left.set(left.get().saturating_sub(1));
            goes_on
        });
        // It is no part that cannot be broken: that would be said, and the build made without it.
        assert!(matches!(stopped, Err(EngineError::Stopped)), "{before}");
    }
}

// ------------------------------------------------------- what is counted

/// The part of this path, as `ka inspect --json` says it.
#[track_caller]
fn part<'a>(found: &'a Value, path: &str) -> &'a Value {
    let parts = found["parts"].as_array().unwrap();
    let part = parts.iter().find(|it| it["path"] == path);
    part.unwrap_or_else(|| panic!("no part {path}: {found:#}"))
}

/// The row of a part in what `ka inspect` says.
#[track_caller]
fn row<'a>(said: &'a str, name: &str) -> &'a str {
    let mut rows = said.lines();
    let row = rows.find(|row| row.trim_start().starts_with(&format!("{name} ")));
    row.unwrap_or_else(|| panic!("no row {name}: {said}"))
}

#[test]
fn inspect_counts_the_pieces_of_a_wall() {
    let workshop = Workshop::new(ON);
    let found = workshop.says(&["inspect", "shed.kasset", "--json"]);
    // Nothing is broken before it is asked.
    assert_eq!(part(&found, "shed/wall")["pieces"], Value::Null);

    let found = workshop.says(&["inspect", "shed.kasset", "--pieces", "--json"]);
    workshop.builds("shed.kasset");
    let count = workshop.pieces("outputs/shed.json").pieces.len();
    let pieces = &part(&found, "shed/wall")["pieces"];
    assert_eq!(pieces["count"], count);
    assert_eq!(pieces["same_as"], Value::Null);
    assert_eq!(pieces["why"], Value::Null);
    let mean = (2.0 * 1.5 * 0.2 / count as f64).cbrt();
    near(pieces["mean"].as_f64().unwrap(), mean, 1e-5);
    for path in ["shed", "shed/shelf"] {
        assert_eq!(part(&found, path)["pieces"], Value::Null);
    }
    // The one that is only inside is no material of the model.
    assert_eq!(each(&found["materials"], "name"), ["plaster", "oak"]);

    let said = text(&workshop.run(&["inspect", "shed.kasset", "--pieces"]).stdout);
    let line = format!("pieces     {count}, each part once");
    assert!(said.lines().any(|it| it == line), "{said}");
    let wanted = format!("  {count}, {mean:.2} m");
    assert!(row(&said, "wall").ends_with(&wanted), "{said}");
}

#[test]
fn ten_walls_that_are_one_are_counted_once() {
    let workshop = Workshop::new(ON);
    workshop.put("parts/wall.kasset", WALL);
    workshop.put("yard.kasset", TEN);
    let found = workshop.says(&["inspect", "yard.kasset", "--pieces", "--json"]);
    workshop.builds("yard.kasset");
    let count = workshop.pieces("outputs/parts.wall.json").pieces.len();
    for at in 1..=10 {
        let pieces = &part(&found, &format!("yard/wall_{at}"))["pieces"];
        assert_eq!(pieces["count"], count, "{at}");
        let first = (at > 1).then_some("yard/wall_1");
        assert_eq!(pieces["same_as"], json!(first), "{at}");
    }
    let said = text(&workshop.run(&["inspect", "yard.kasset", "--pieces"]).stdout);
    let line = format!("pieces     {count}, each part once");
    assert!(said.lines().any(|it| it == line), "{said}");
    assert!(row(&said, "wall_1").ends_with(" m, ×10"), "{said}");
}

#[test]
fn a_part_that_cannot_be_broken_says_why() {
    let workshop = Workshop::new(ON);
    workshop.put("yard.kasset", YARD);
    let found = workshop.says(&["inspect", "yard.kasset", "--pieces", "--json"]);
    let said = text(&workshop.run(&["inspect", "yard.kasset", "--pieces"]).stdout);
    for (name, why) in [("steps", "2 shapes"), ("slab", "a larger size makes fewer")] {
        let pieces = &part(&found, &format!("yard/{name}"))["pieces"];
        assert_eq!(pieces["count"], Value::Null);
        assert_eq!(pieces["mean"], Value::Null);
        assert!(pieces["why"].as_str().unwrap().contains(why), "{pieces}");
        let row = row(&said, name);
        assert!(row.contains("not broken: ") && row.contains(why), "{said}");
    }
    // The others are counted all the same.
    assert!(part(&found, "yard/wall")["pieces"]["count"].as_u64() > Some(1));
}

#[test]
fn pieces_are_counted_where_the_module_is_on() {
    // Without a line, nobody chose: it says the one to write.
    let workshop = Workshop::new("");
    let output = workshop.run(&["inspect", "shed.kasset", "--pieces"]);
    assert_eq!(output.status.code(), Some(1));
    let said = text(&output.stderr);
    assert!(
        said.contains("destruction = true under [modules]"),
        "{said}"
    );

    workshop.put("kassets.toml", OFF);
    let found = workshop.says(&["inspect", "shed.kasset", "--pieces", "--json"]);
    assert_eq!(part(&found, "shed/wall")["pieces"], Value::Null);
    let said = text(&workshop.run(&["inspect", "shed.kasset", "--pieces"]).stdout);
    assert!(!said.contains("pieces   "), "{said}");
}

#[test]
fn what_is_counted_is_what_a_build_has() {
    let workshop = Workshop::new(ON);
    workshop.put("parts/wall.kasset", WALL);
    // The wall is its own mirror, and is only there in one. The corner is not, nor what holds a wall aside.
    let yard = "\
local concrete = require('./concrete.luau')
local wall = require('./parts/wall.kasset')
local corner = ka.model({ id = 'corner', version = 1, make = function()
	local ring = { { 0, 0, 0 }, { 1, 0, 0 }, { 1, 0, 0.3 }, { 0.3, 0, 0.3 }, { 0.3, 0, 1 }, { 0, 0, 1 } }
	return ka.part('corner', { ka.extruded(ring, 0.4) }, { matter = concrete })
end })
local gate = ka.model({ id = 'gate', version = 1, make = function()
	return ka.part('gate', {
		ka.part('post', { ka.box(0.4, 2, 0.4) }):move(1, 1, 0),
		ka.part('lintel', { ka.box(2, 0.3, 0.4) }):move(0, 2.2, 0),
	}, { matter = concrete })
end })
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		ka.part('kerb', { ka.box(3, 0.2, 0.2) }, { matter = concrete }),
		wall:make():mirror('x'):named('wall'),
		corner:make():named('corner'),
		corner:make():mirror('x'):named('turned'),
		gate:make():mirror('x'):named('gate'),
	})
end })
";
    workshop.put("yard.kasset", yard);
    let (built, seen, count) = built_and_seen(&workshop);
    // The kerb, the wall, the corner and its mirror, the post and the lintel.
    assert_eq!(count, 6);
    assert_eq!(seen, built);
}

#[test]
fn a_wall_beside_a_rope_is_seen_in_a_mirror_as_it_is_built() {
    let workshop = Workshop::new(ON);
    // Each shape is its own mirror. The rope is one as it has an even number of steps: a ring is at its bottom.
    let yard = "\
local concrete = require('./concrete.luau')
local bay = ka.model({ id = 'bay', version = 1, make = function()
	return ka.part('bay', {
		ka.part('wall', { ka.box(1, 1, 0.2) }, { matter = concrete }),
		ka.part('cord', { ka.rope({ { -1, 2, 0 }, { 1, 2, 0 } }, { width = 0.02, length = 2.3 }) }),
	})
end })
return ka.model({ version = 1, make = function()
	return ka.part('yard', { bay:make():named('plain'), bay:make():mirror('x'):named('other') })
end })
";
    workshop.put("yard.kasset", yard);
    let (built, seen, count) = built_and_seen(&workshop);
    // A model that holds a rope is two outputs, and so are its pieces.
    assert_eq!(count, 2);
    assert_eq!(seen, built);
}

/// What parts are made from, with how many pieces each one has.
type Broken = BTreeSet<([u8; 32], usize)>;

/// Those of the build of `yard.kasset`, those that whoever shows it without a build has, and how many breaks these are.
fn built_and_seen(workshop: &Workshop) -> (Broken, Broken, usize) {
    workshop.builds("yard.kasset");
    let index = workshop.json("index.json");
    let files = each(&index["outputs"], "file").into_iter();
    let files = files.filter(|file| !workshop.json(file)["pieces"].is_null());
    let built = files.flat_map(|file| workshop.pieces(file).parts);
    let built = built.map(|part| (part.made_from, part.pieces.len()));
    let built: Broken = built.collect();

    let folder = Folder::open(workshop.project.path()).unwrap();
    let folder = folder.known_as_project();
    let runnable = Runnable::named(&folder, &folder.root().join("yard.kasset")).unwrap();
    let asked = Asked {
        breaks: true,
        ..Asked::default()
    };
    let limits = kassets_script::Limits::default();
    let (stop, mut files) = (Stop::default(), Files::default());
    let made = kassets_script::model(&runnable, &asked, &limits, &stop, &mut files).unwrap();
    let model = &made.reading.model;
    let looks = Places::of(model).looks(&Changes::default());
    let all = Breaks::of(model, &made.made_of, &looks, &folder, &|| true).unwrap();
    let seen = all.breaks.iter();
    let seen = seen.map(|it| (it.from, it.pieces().unwrap().pieces.len()));
    (built, seen.collect(), all.breaks.len())
}

#[test]
fn a_part_that_a_variant_changes_is_counted_as_it_is_seen() {
    let workshop = Workshop::new(ON);
    let variant = "version = 1\nname = \"Bare\"\nmodel = \"yard.kasset\"\n\n\
         [[change]]\non = { object = \"yard/steps\" }\nhidden = true\n";
    workshop.put("yard.kasset", YARD);
    workshop.put("kassets/variants/bare-9f8e.toml", variant);
    let asked = ["inspect", "yard.kasset", "--pieces", "--json"];
    let plain = workshop.says(&asked);
    let found = workshop.says(&[&asked[..], &["--variant", "Bare"]].concat());
    // The parts that are left keep their own pieces.
    let paths = each(&found["parts"], "path");
    assert_eq!(paths, ["yard", "yard/slab", "yard/wall"]);
    for path in ["yard/slab", "yard/wall"] {
        let wanted = &part(&plain, path)["pieces"];
        assert_eq!(part(&found, path)["pieces"], *wanted);
    }
}

#[test]
fn a_part_whose_materials_are_all_hidden_is_not_there() {
    let workshop = Workshop::with_yard(LIT);
    let bare = |model: &str| {
        format!(
            "version = 1\nname = \"Bare\"\nmodel = \"{model}\"\n\n\
             [[change]]\non = {{ material = \"plaster\" }}\nhidden = true\n"
        )
    };
    workshop.put("kassets/variants/bare-9f8e.toml", bare("yard.kasset"));
    let more = ["--broken", "0.5", "--variant", "Bare"];
    let wanted = "no part that is seen has a shape to break";
    workshop.refuses("yard.kasset", &more, 1, wanted);

    // One that holds another is still there, and shows nothing: neither the build nor the count says it.
    let post = "\
local concrete = require('../concrete.luau')
local plaster = ka.material('plaster', { tint = '#b0b0b0' })
local oak = ka.material('oak', { tint = '#806040' })
return ka.model({ version = 1, make = function()
	return ka.part('post', {
		ka.box(1, 1, 0.2):paint(plaster),
		ka.part('cap', { ka.box(1, 0.4, 0.4):paint(oak) }):move(0, 0.7, 0),
	}, { matter = concrete })
end })
";
    workshop.put("parts/post.kasset", post);
    workshop.put("kassets/variants/bare.toml", bare("parts/post.kasset"));
    let yard = "\
local post = require('./parts/post.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', { post:make({}, { variant = 'bare' }):named('post') })
end })
";
    workshop.put("other.kasset", yard);
    let said = workshop.builds("other.kasset");
    assert_eq!(said["lost"], json!([]));
    let index = workshop.json("index.json");
    let outputs = index["outputs"].as_array().unwrap();
    let post = outputs.iter().find(|it| it["id"] == "parts/post~bare");
    let post = post.unwrap_or_else(|| panic!("{index:#}"));
    let file = post["file"].as_str().unwrap();
    assert_eq!(workshop.json(file)["not_broken"], Value::Null);
    let ids = workshop.pieces(file).parts.into_iter().map(|part| part.id);
    assert_eq!(ids.collect::<Vec<_>>(), ["cap"]);
    let found = workshop.says(&["inspect", "other.kasset", "--pieces", "--json"]);
    assert_eq!(part(&found, "yard/post")["pieces"], Value::Null);
    let cap = &part(&found, "yard/post/cap")["pieces"];
    assert!(cap["count"].as_u64() > Some(1), "{cap}");
}

// --------------------------------------------------------- what is drawn

/// A grey wall, red inside, and a green lamp that nothing breaks.
const LIT: &str = "\
local raw = ka.material('raw', { tint = '#c01010', roughness = 1 })
local plaster = ka.material('plaster', { tint = '#b0b0b0', roughness = 1 })
local iron = ka.material('iron', { tint = '#20a020', roughness = 1 })
local concrete = ka.matter('concrete', { pieces = 0.5, inside = raw })
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		ka.part('wall', { ka.box(2, 1.5, 0.2):move(0, 0.75, 0):paint(plaster) }, { matter = concrete }),
		ka.part('lamp', { ka.box(0.3, 0.6, 0.3):move(1.5, 0.3, 0.3):paint(iron) }),
	})
end })
";

impl Workshop {
    /// One that has this yard.
    fn with_yard(yard: &str) -> Self {
        let workshop = Self::new(ON);
        workshop.put("yard.kasset", yard);
        workshop
    }

    /// The yard as `ka render` draws it with these options, alone and without a shadow, and what it says.
    #[track_caller]
    fn draws(&self, more: &[&str]) -> (image::RgbaImage, Value) {
        let args = "render yard.kasset --driver software --size 256x256 --light inside \
                    --background transparent --output out.png --force --json";
        let args: Vec<&str> = args.split(' ').collect();
        let said = self.says(&[&args[..], more].concat());
        let picture = image::open(self.at("out.png")).unwrap();
        (picture.into_rgba8(), said)
    }

    /// That `ka render` refuses to draw this, with this code and these words.
    #[track_caller]
    fn refuses(&self, model: &str, more: &[&str], code: i32, wanted: &str) {
        let args = ["render", model, "--output", "refused.png"];
        let output = self.run(&[&args[..], more].concat());
        assert_eq!(output.status.code(), Some(code));
        let said = text(&output.stderr);
        assert!(said.contains(wanted), "{wanted}: {said}");
        assert!(!self.at("refused.png").exists());
    }
}

fn count(picture: &image::RgbaImage, is_one: impl Fn([u8; 4]) -> bool) -> usize {
    picture.pixels().filter(|pixel| is_one(pixel.0)).count()
}

fn is_red([r, g, _, a]: [u8; 4]) -> bool {
    a == 255 && r > g.saturating_add(60)
}

fn is_green([r, g, _, a]: [u8; 4]) -> bool {
    a == 255 && g > r.saturating_add(30)
}

/// The share of the pixels that are seen to differ.
fn difference(one: &image::RgbaImage, other: &image::RgbaImage) -> f64 {
    let pairs = one.pixels().zip(other.pixels());
    let apart = pairs.filter(|(a, b)| a.0.iter().zip(&b.0).any(|(a, b)| a.abs_diff(*b) > 24));
    apart.count() as f64 / f64::from(one.width() * one.height())
}

/// The findings of the drawing that are of this kind.
fn drawn_findings<'a>(said: &'a Value, kind: &str) -> Vec<&'a Value> {
    let found = said["drawing_findings"].as_array().unwrap().iter();
    found.filter(|it| it["kind"] == kind).collect()
}

#[test]
fn render_draws_a_model_in_its_pieces() {
    let workshop = Workshop::with_yard(LIT);
    let (whole, said) = workshop.draws(&[]);
    assert_eq!(said["broken"], Value::Null);
    let camera = said["camera"].to_string();
    let found = workshop.says(&["inspect", "yard.kasset", "--pieces", "--json"]);
    let pieces = &part(&found, "yard/wall")["pieces"]["count"];
    assert!(pieces.as_u64() >= Some(12), "{pieces}");

    // Side by side, they are the model with its cracks.
    let (together, now) = workshop.draws(&["--broken", "0", "--camera", &camera]);
    let wanted = json!({ "apart": 0.0, "pieces": pieces, "colours": false });
    assert_eq!(now["broken"], wanted);
    assert_eq!(now["camera"], said["camera"]);
    let cracks = difference(&whole, &together);
    assert!(cracks > 0.0 && cracks < 0.05, "{cracks}");
    assert_eq!(count(&together, is_red), 0);

    // Away from each other, they show what is inside, and the lamp is still there.
    let (apart, halfway) = workshop.draws(&["--broken", "0.5"]);
    assert_eq!(halfway["broken"]["apart"], 0.5);
    let red = count(&apart, is_red);
    assert!(red > 200, "{red}");
    assert!(count(&apart, is_green) > 20);

    // The eyes of someone do not move.
    let camera = |more: &[&str]| workshop.draws(more).1["camera"].clone();
    let eyes = ["--view", "eye-level"];
    assert_eq!(
        camera(&[&eyes[..], &["--broken", "0.5"]].concat()),
        camera(&eyes)
    );
}

#[test]
fn a_side_frames_the_pieces_where_they_are_drawn() {
    let workshop = Workshop::with_yard(LIT);
    let (_, whole) = workshop.draws(&[]);
    let distance = |said: &Value| said["camera"]["distance"].as_f64().unwrap();
    let mut before = 0.0;
    for apart in ["0", "0.2", "0.5", "1"] {
        let (picture, said) = workshop.draws(&["--broken", apart]);
        let far = distance(&said);
        assert!(far > before, "{apart}: {far}, {before}");
        before = far;
        // Nothing is cut.
        let (width, height) = picture.dimensions();
        let pixels = picture.enumerate_pixels();
        let mut edge =
            pixels.filter(|(x, y, _)| [0, width - 1].contains(x) || [0, height - 1].contains(y));
        assert!(edge.all(|(_, _, pixel)| pixel.0[3] == 0), "{apart}");
        if apart == "0" {
            assert_eq!(said["camera"], whole["camera"]);
        }
    }
    // Pictures that are laid over one another have the camera that they are given.
    let camera = whole["camera"].to_string();
    for apart in ["0.2", "1"] {
        let (_, said) = workshop.draws(&["--broken", apart, "--camera", &camera]);
        assert_eq!(said["camera"], whole["camera"], "{apart}");
    }
}

#[test]
fn each_piece_has_a_colour_when_it_is_asked() {
    let workshop = Workshop::with_yard(LIT);
    let blue = |[r, _, b, a]: [u8; 4]| a == 255 && b > r.saturating_add(25);
    let warm = |[r, _, b, a]: [u8; 4]| a == 255 && r > b.saturating_add(25);
    let (plain, _) = workshop.draws(&["--broken", "0"]);
    assert_eq!([count(&plain, blue), count(&plain, warm)], [0, 0]);
    assert!(count(&plain, is_green) > 20);
    let (coloured, said) = workshop.draws(&["--broken", "0", "--piece-colours"]);
    assert_eq!(said["broken"]["colours"], true);
    let seen = [count(&coloured, blue), count(&coloured, warm)];
    assert!(seen.iter().all(|it| *it > 100), "{seen:?}");
}

#[test]
fn a_sign_laid_with_a_material_is_the_same_on_the_pieces() {
    // Red in its middle: laid by its metres, it would show all of the red or none.
    let mut png = std::io::Cursor::new(Vec::new());
    let is_middle = |at: u32| (16..48).contains(&at);
    image::RgbImage::from_fn(64, 64, |x, y| match is_middle(x) && is_middle(y) {
        true => image::Rgb([200, 10, 10]),
        false => image::Rgb([10, 10, 200]),
    })
    .write_to(&mut png, image::ImageFormat::Png)
    .unwrap();
    let sign = "\
:paint(plaster):sign(ka.material('number', { texture = { color = './textures/number.png' }, pattern = 2 }), \
{ 0, 0.75, 0.1 }, { 0, 0, 1 }, 0.8, { height = 0.8 })";
    let workshop = Workshop::with_yard(&LIT.replace(":paint(plaster)", sign));
    workshop.put("textures/number.png", png.into_inner());
    let (whole, said) = workshop.draws(&["--view", "front"]);
    let camera = said["camera"].to_string();
    let (pieces, _) = workshop.draws(&["--broken", "0", "--camera", &camera]);
    let [whole, pieces] = [whole, pieces].map(|it| count(&it, is_red));
    // The cracks go over it.
    assert!(whole > 400, "{whole}");
    assert!(
        pieces * 2 > whole && pieces <= whole + 50,
        "{pieces} {whole}"
    );
}

/// A layer on all of a yard.
const DUSTY: &str = "version = 1\nname = \"Dusty\"\nmodel = \"yard.kasset\"\n\n\
     [[change]]\non = \"model\"\n\n[[change.layer]]\nid = 1\nname = \"Dust\"\nstrength = 0.5\n\
     tint = \"#ffffff\"\n";

#[test]
fn layers_that_pieces_do_not_show_are_said() {
    let workshop = Workshop::with_yard(LIT);
    workshop.put("kassets/variants/dusty-9f8e.toml", DUSTY);
    let zone = "zone.Stain={ object = \"yard/wall\", steps = [{ region = [0, 0.75, 0.1] }], \
         tint = \"#3f6a8c\" }";
    let said = |more: &[&str]| {
        let said = workshop.draws(more).1;
        let found = drawn_findings(&said, "not_read");
        let found = found.iter().map(|it| it["message"].as_str().unwrap());
        found.map(str::to_owned).collect::<Vec<_>>()
    };
    let broken = ["--broken", "0.5"];
    assert_eq!(said(&broken), [""; 0]);
    for more in [["--variant", "Dusty"], ["--set", zone]] {
        assert_eq!(said(&more), [""; 0]);
        // Once, and not of the lamp, which is whole.
        let said = said(&[&broken[..], &more].concat());
        let wanted =
            "the layers and the zones of a part are not drawn on its pieces: \"yard/wall\"";
        assert_eq!(said, [wanted]);
    }
    // Beside the colours of the pieces, what is whole loses them too.
    let coloured = ["--broken", "0.5", "--piece-colours", "--variant", "Dusty"];
    let said = said(&coloured);
    assert_eq!(said.len(), 2, "{said:?}");
    let wanted = "the layers and the zones of what is whole are not drawn beside the colours of the \
                  pieces: \"yard/lamp\"";
    assert_eq!(said[1], wanted);
}

#[test]
fn layers_on_pieces_are_said_once() {
    let workshop = Workshop::with_yard(
        "\
local concrete = ka.matter('concrete', { pieces = 0.5 })
return ka.model({ version = 1, make = function()
	local walls = {}
	for at = 1, 6 do
		walls[at] = ka.part('wall_' .. at, { ka.box(1, 1, 0.2):move(0, 0.5, at) }, { matter = concrete })
	end
	return ka.part('yard', walls)
end })
",
    );
    let said = |variant: &str| {
        workshop.put("kassets/variants/dusty-9f8e.toml", variant);
        let said = workshop.draws(&["--broken", "0.5", "--variant", "Dusty"]).1;
        let found = drawn_findings(&said, "not_read").into_iter();
        let found = found.map(|it| it["message"].as_str().unwrap().to_owned());
        found.collect::<Vec<_>>()
    };
    let what = "the layers and the zones of a part are not drawn on its pieces";
    assert_eq!(said(DUSTY), [format!("{what}: all 6 parts")]);

    // Of some of them, the first are named.
    let (head, change) = DUSTY.split_once("[[change]]").unwrap();
    let changes = (1..=5).map(|at| {
        let on = format!("on = {{ object = \"yard/wall_{at}\" }}");
        format!("[[change]]{}\n", change.replace("on = \"model\"", &on))
    });
    let some = format!("{head}{}", changes.collect::<String>());
    let named = "\"yard/wall_1\", \"yard/wall_2\", \"yard/wall_3\" and 2 more";
    assert_eq!(said(&some), [format!("{what}: {named}")]);
}

/// A wall in one colour, then in another one: they are one shape.
const PAINTED: &str = "\
local raw = ka.material('raw', { tint = '#c01010', roughness = 1 })
local concrete = ka.matter('concrete', { pieces = 0.5, inside = raw })
local tints = { grey = '#b0b0b0', blue = '#2040c0' }
local wall = ka.model({
	id = 'wall',
	version = 1,
	settings = { ka.choice('colour', 'grey', { 'grey', 'blue' }) },
	make = function(s)
		local paint = ka.material(s.colour, { tint = tints[s.colour], roughness = 1 })
		return ka.part('wall', { ka.box(1, 1.5, 0.2):move(0, 0.75, 0):paint(paint) }, { matter = concrete })
	end,
})
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		wall:make():move(-0.7, 0, 0):named('one'),
		wall:make({ colour = 'blue' }):move(0.7, 0, 0):named('other'),
	})
end })
";

fn is_blue([r, _, b, a]: [u8; 4]) -> bool {
    a == 255 && b > r.saturating_add(40)
}

#[test]
fn a_wall_that_is_painted_otherwise_keeps_its_colour() {
    let workshop = Workshop::with_yard(PAINTED);
    let (whole, said) = workshop.draws(&["--view", "front"]);
    let camera = said["camera"].to_string();
    let (pieces, _) = workshop.draws(&["--broken", "0", "--camera", &camera]);
    let [blue, still] = [&whole, &pieces].map(|it| count(it, is_blue));
    assert!(blue > 1000, "{blue}");
    // The cracks go over it.
    assert!(still * 10 > blue * 8, "{still} of {blue}");
    let cracks = difference(&whole, &pieces);
    assert!(cracks < 0.1, "{cracks}");
    // They break alike all the same.
    let found = workshop.says(&["inspect", "yard.kasset", "--pieces", "--json"]);
    let pieces = &part(&found, "yard/other")["pieces"];
    assert_eq!(pieces["same_as"], "yard/one");
}

#[test]
fn a_variant_is_not_on_the_inside_that_a_matter_says() {
    let workshop = Workshop::with_yard(LIT);
    let variant = "version = 1\nname = \"Blue\"\nmodel = \"yard.kasset\"\n\n\
         [[change]]\non = { object = \"yard/wall\" }\ntint = \"#0000aa\"\n";
    workshop.put("kassets/variants/blue-9f8e.toml", variant);
    let (plain, _) = workshop.draws(&["--broken", "0.5"]);
    let (blue, _) = workshop.draws(&["--broken", "0.5", "--variant", "Blue"]);
    assert_eq!(count(&plain, is_blue), 0);
    assert!(count(&blue, is_blue) > 200);
    // But for the edges, which have some of the outside.
    let [plain, blue] = [plain, blue].map(|it| count(&it, is_red));
    assert!(plain > 200 && blue * 10 > plain * 8, "{blue} of {plain}");
}

#[test]
fn what_is_over_a_whole_part_is_drawn_beside_the_pieces() {
    let workshop = Workshop::with_yard(LIT);
    workshop.put("kassets/variants/dusty-9f8e.toml", DUSTY);
    let zone = "zone.Stain={ object = \"yard/lamp\", steps = [{ region = [1.5, 0.3, 0.45] }], \
         tint = \"#3f6a8c\" }";
    let (plain, said) = workshop.draws(&[]);
    let camera = said["camera"].to_string();
    // The share of the lamp that is not the same in two pictures.
    let on_the_lamp = |one: &image::RgbaImage, other: &image::RgbaImage| {
        let pixels = plain.pixels().zip(one.pixels().zip(other.pixels()));
        let lamp = pixels.filter(|(plain, _)| is_green(plain.0));
        let lamp: Vec<bool> = lamp
            .map(|(_, (a, b))| a.0.iter().zip(&b.0).any(|(a, b)| a.abs_diff(*b) > 24))
            .collect();
        assert!(lamp.len() > 20, "{}", lamp.len());
        lamp.iter().filter(|it| **it).count() as f64 / lamp.len() as f64
    };
    for more in [["--set", zone], ["--variant", "Dusty"]] {
        let (whole, _) = workshop.draws(&[&more[..], &["--camera", &camera]].concat());
        let broken = ["--broken", "0", "--camera", &camera];
        let (pieces, _) = workshop.draws(&[&more[..], &broken].concat());
        let seen = on_the_lamp(&plain, &whole);
        assert!(seen > 0.1, "{more:?}: {seen}");
        let apart = on_the_lamp(&whole, &pieces);
        assert!(apart < 0.05, "{more:?}: {apart}");
    }
}

#[test]
fn a_part_that_cannot_be_broken_is_drawn_whole() {
    let workshop = Workshop::with_yard(YARD);
    let (_, said) = workshop.draws(&["--broken", "0.5"]);
    let found = drawn_findings(&said, "cannot_break");
    let whole: Vec<&str> = found
        .iter()
        .map(|it| it["object"].as_str().unwrap())
        .collect();
    assert_eq!(whole, ["yard/steps", "yard/slab"]);
    for (found, why) in found.iter().zip(["2 shapes", "a larger size makes fewer"]) {
        assert!(found["message"].as_str().unwrap().contains(why), "{found}");
    }

    // With none that can be, there is nothing to draw.
    let wall = "ka.part('wall', { ka.box(1, 1, 0.2) }),";
    workshop.put("yard.kasset", YARD.replace(wall, ""));
    workshop.refuses("yard.kasset", &["--broken", "0.5"], 1, "2 shapes");
}

/// Five steps of 2 or 3 shapes, one of them open, a post that its pieces are too large for, and a wall that breaks.
const STEPS: &str = "\
local stone = ka.matter('stone', { pieces = 0.3 })
local thick = ka.matter('thick', { pieces = 3 })
return ka.model({ version = 1, make = function()
	local all = {}
	for at = 1, 5 do
		local shapes = { ka.box(1, 0.2, 1 + at / 10), ka.skin({ ka.ring(0.8, 0.5, 0.1), ka.ring(0.8, 0.5, 0.3) }, { open = 'end' }) }
		if at == 2 then
			table.insert(shapes, ka.box(0.5, 0.2, 0.2):move(0, 0.4, 0))
		end
		all[at] = ka.part('steps_' .. at, shapes):move(at * 2, 0, 0)
	end
	table.insert(all, ka.part('post', { ka.box(0.1, 1, 0.1) }, { matter = thick }))
	table.insert(all, ka.part('wall', { ka.box(1, 1, 0.2) }):move(0, 0, 3))
	return ka.part('yard', all, { matter = stone })
end })
";

#[test]
fn parts_that_do_not_break_for_one_reason_are_said_together() {
    let workshop = Workshop::with_yard(STEPS);
    let args = "render yard.kasset --driver software --size 64x64 --broken 0.5 --output out.png";
    let args: Vec<&str> = args.split(' ').collect();
    let output = workshop.run(&args);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let said = text(&output.stderr);
    let lines: Vec<&str> = said.lines().filter(|it| it.contains("broken")).collect();
    let [steps, post] = lines[..] else {
        panic!("{said}");
    };
    let named = "\"yard/steps_1\", \"yard/steps_2\", \"yard/steps_3\" and 2 more. For each: one of its \
                 2 to 3 shapes is open, and has no inside. Close it, as ka.skin does without \"open\", or give it \
                 its own part";
    let start =
        "warning: yard.kasset: 5 parts cannot be broken into pieces, and are drawn as they are";
    assert_eq!(steps, format!("{start}: {named}"));
    let start = "warning: yard.kasset: yard/post: it cannot be broken into pieces, and is drawn as it is: \
                 pieces of 3 m are too large for it";
    assert!(post.starts_with(start), "{post}");
    // The document has a finding for each part.
    let (_, found) = workshop.draws(&["--broken", "0.5"]);
    assert_eq!(drawn_findings(&found, "cannot_break").len(), 6);

    // It is the same when none is broken: the document has the sentence of each.
    let wall = "	table.insert(all, ka.part('wall', { ka.box(1, 1, 0.2) }):move(0, 0, 3))\n";
    workshop.put("yard.kasset", STEPS.replace(wall, ""));
    let output = workshop.run(&[&args[..], &["--force", "--json"]].concat());
    assert_eq!(output.status.code(), Some(1));
    let said = text(&output.stderr);
    let start = "error: yard.kasset: 5 parts cannot be broken into pieces";
    assert!(said.starts_with(&format!("{start}: {named}\n")), "{said}");
    assert_eq!(said.lines().count(), 2, "{said}");
    let error = document(&output)["error"]["message"].to_string();
    let each = error.matches("cannot be broken into pieces").count();
    assert_eq!(each, 6, "{error}");
}

#[test]
fn inspect_says_once_why_parts_are_not_broken() {
    let workshop = Workshop::with_yard(STEPS);
    let said = text(&workshop.run(&["inspect", "yard.kasset", "--pieces"]).stdout);
    for (name, why) in [("steps_1", "2 shapes"), ("steps_2", "3 shapes")] {
        let row = row(&said, name);
        assert!(row.contains("not broken: ") && row.contains(why), "{said}");
    }
    let third = row(&said, "steps_3");
    assert!(third.ends_with("not broken, as yard/steps_1"), "{said}");
}

#[test]
fn pieces_are_drawn_of_a_script_that_asks_for_them() {
    let workshop = Workshop::new(ON);
    let chair = common::demo().join("chair.glb");
    let wanted = "--broken goes with a script";
    workshop.refuses(chair.to_str().unwrap(), &["--broken", "0.5"], 2, wanted);
    workshop.put("concrete.luau", "return ka.matter('concrete')\n");
    let wanted = "--broken goes with a script that asks for pieces";
    workshop.refuses("shed.kasset", &["--broken", "0.5"], 2, wanted);
}

#[test]
fn pieces_are_drawn_where_the_module_is_on() {
    let workshop = Workshop::with_yard(LIT);
    for (says, code) in [("", 1), (OFF, 2)] {
        workshop.put("kassets.toml", says);
        let wanted = "destruction = true under [modules]";
        workshop.refuses("yard.kasset", &["--broken", "0.5"], code, wanted);
    }
}

#[test]
fn what_does_not_go_with_pieces_is_refused() {
    let workshop = Workshop::with_yard(LIT);
    let motion = ["--broken", "0.5", "--motion", "open"];
    workshop.refuses("yard.kasset", &motion, 2, "--motion");
    workshop.refuses("yard.kasset", &["--piece-colours"], 2, "--broken");
    for apart in ["1.5", "-0.1", "NaN", "far"] {
        let wanted = "the pieces go from 0";
        workshop.refuses("yard.kasset", &["--broken", apart], 2, wanted);
    }
}

#[test]
fn the_other_model_of_a_picture_stays_whole() {
    let workshop = Workshop::with_yard(LIT);
    let (picture, _) = workshop.draws(&["--broken", "0.5", "--beside", "yard.kasset"]);
    let half = |from: u32| {
        let half = image::imageops::crop_imm(&picture, from, 0, 128, 256).to_image();
        count(&half, is_red)
    };
    let (left, right) = (half(0), half(128));
    assert!(left > 50 && right == 0, "{left} {right}");
}

/// An open crate, each board a part, of one timber.
const CRATE: &str = "\
local raw = ka.material('pine_raw', { tint = '#d8b98a', roughness = 1 })
local timber = ka.matter('timber', { pieces = 0.04, into = 'splinters', inside = raw })
local function board(name, long, wide)
	return ka.part(name, { ka.box(long, 0.02, wide) })
end
return ka.model({ version = 1, make = function()
	return ka.part('crate', {
		board('floor', 0.90, 0.56):move(0, -0.01, 0),
		board('front', 0.90, 0.12):turn('x', 90):move(0, 0.06, 0.27),
		board('back', 0.90, 0.12):turn('x', 90):move(0, 0.06, -0.27),
		board('left', 0.52, 0.12):turn('x', 90):turn('y', 90):move(-0.44, 0.06, 0),
		board('right', 0.52, 0.12):turn('x', 90):turn('y', 90):move(0.44, 0.06, 0),
	}, { matter = timber })
end })
";

#[test]
fn splinters_are_read_by_the_reader_of_today() {
    let workshop = Workshop::new(ON);
    workshop.put("crate.kasset", CRATE);
    workshop.builds("crate.kasset");
    // The reader refuses another version than 1, and a table that is not as it was.
    let file = workshop.pieces("outputs/crate.json");
    for (id, long, wide, count) in [
        ("floor", 0.90, 0.56, 42),
        ("front", 0.90, 0.12, 9),
        ("back", 0.90, 0.12, 9),
        ("left", 0.52, 0.12, 6),
        ("right", 0.52, 0.12, 6),
    ] {
        let part = file.part(id);
        assert_eq!(part.pieces.len(), count, "{id}");
        assert!(!part.contacts.is_empty(), "{id}");
        let pieces = &file.pieces[part.pieces.clone()];
        let whole: f64 = pieces.iter().map(|it| f64::from(it.volume)).sum();
        near(whole, long * 0.02 * wide, 1e-6);
        for piece in pieces {
            let faces: Vec<[Vec3; 3]> = piece.runs.iter().flat_map(Run::faces).collect();
            assert_eq!(open_sides(&faces), 0, "{id}");
            near(volume(&faces).0, piece.volume.into(), 1e-6);
            assert_eq!(open_sides(&piece.envelope), 0, "{id}");
            // Along X in the space of its part, wherever the board is turned to.
            let points = || piece.envelope.iter().flatten().copied();
            let low = points().reduce(Vec3::min).unwrap();
            let size = points().reduce(Vec3::max).unwrap() - low;
            assert!(size.x > 2.0 * size.y.max(size.z), "{id}: {size}");
            let of_contacts = piece.runs.iter().filter(|run| run.contact < THIN);
            assert!(of_contacts.clone().count() > 0, "{id}");
            for run in of_contacts {
                assert_eq!(run.material, "pine_raw");
            }
        }
        for contact in &file.contacts[part.contacts.clone()] {
            assert!(contact.pieces.iter().all(|it| part.pieces.contains(it)));
            assert!(contact.area > 0.0, "{id}");
            near(contact.way.length().into(), 1.0, 1e-5);
        }
    }

    let found = workshop.says(&["inspect", "crate.kasset", "--pieces", "--json"]);
    let breaks = json!([{ "pieces": 0.04, "into": "splinters", "inside": "pine_raw", "seed": 0 }]);
    assert_eq!(found["matters"][0]["breaks"], breaks);
    assert_eq!(part(&found, "crate/floor")["pieces"]["count"], 42);
}

#[test]
fn splinters_too_large_leave_a_part_whole() {
    let workshop = Workshop::new(ON);
    let fence = "\
return ka.model({ version = 1, make = function()
	return ka.part('fence', {
		ka.part('beam', { ka.box(2, 0.4, 0.03) }),
		ka.part('east', { ka.box(2, 0.2, 0.03) }):move(0, 1, 0),
		ka.part('west', { ka.box(2, 0.2, 0.03) }):move(0, 2, 0),
		ka.part('peg', { ka.box(0.11, 0.012, 0.012) }):move(0, 3, 0),
		ka.part('cap', { ka.box(0.1, 0.1, 0.1) }, { matter = ka.matter('stone', { pieces = 0.2 }) }),
	}, { matter = ka.matter('timber', { pieces = 0.2, into = 'splinters' }) })
end })
";
    workshop.put("fence.kasset", fence);
    // Nothing is broken for it. Splinters and lumps of one size are two sentences, and so is what the
    // smallest splinters would leave whole too.
    let checked = workshop.says(&["validate", "fence.kasset", "--json"]);
    let findings = checked["models"][0]["findings"].as_array().unwrap();
    let whole = findings.iter().filter(|it| it["kind"] == "cannot_break");
    let whole: Vec<(&str, &Value)> = whole
        .map(|it| (it["message"].as_str().unwrap(), &it["count"]))
        .collect();
    let [(wood, twice), (thin, alone), (stone, once)] = whole[..] else {
        panic!("{findings:#?}");
    };
    let why = "splinters of 0.2 m are too large for it, and leave it in one. Write a smaller size, as half of \
               its width or a sixteenth of its length, and 0.01 at least";
    assert!(wood.contains(why), "{wood}");
    let why = "splinters of 0.2 m are too large for it, and leave it in one, as the smallest would, of 0.01 m. \
               Leave \"into\" out, for lumps of half of its longest side or less, or \"pieces\" too, to keep it \
               whole";
    assert!(thin.contains(why), "{thin}");
    assert_eq!((twice, alone, once), (&json!(2), &json!(1), &json!(1)));
    assert!(stone.contains("pieces of 0.2 m are too large"), "{stone}");

    let said = workshop.builds("fence.kasset");
    let lost = sentences(&said["lost"]);
    assert_eq!(lost.len(), 3, "{lost:?}");
    let described = workshop.json("outputs/fence.json");
    assert_eq!(
        described["not_broken"],
        json!(["east", "west", "peg", "cap"])
    );
    let parts = workshop.pieces("outputs/fence.json").parts.into_iter();
    assert_eq!(parts.map(|it| it.id).collect::<Vec<_>>(), ["beam"]);
}

// ------------------------------------------------------ several shapes

/// The front of a crate in one part: two posts of 0.05 m and three planks of 0.02 m, sunk in them by 2 mm. Each
/// board has a paint of its own, and the matter says nothing of the inside.
const FRONT: &str = "\
local pine = ka.matter('pine', { pieces = 0.2 })
local function paint(name, tint)
	return ka.material(name, { tint = tint })
end
return ka.model({ version = 1, make = function()
	return ka.part('front', {
		ka.box(0.05, 0.6, 0.05):move(-0.4, 0.3, 0):paint(paint('left', '#806040')),
		ka.box(0.05, 0.6, 0.05):move(0.4, 0.3, 0):paint(paint('right', '#705030')),
		ka.box(1, 0.1, 0.02):move(0, 0.1, 0.033):paint(paint('low', '#c0a070')),
		ka.box(1, 0.1, 0.02):move(0, 0.3, 0.033):paint(paint('middle', '#c0a080')),
		ka.box(1, 0.1, 0.02):move(0, 0.5, 0.033):paint(paint('high', '#c0a090')),
	}, { matter = pine })
end })
";

/// What each piece of a file shows on its outside.
fn boards(file: &File) -> Vec<BTreeSet<&str>> {
    let pieces = file.pieces.iter();
    pieces
        .map(|piece| {
            let outside = piece.runs.iter().filter(|run| run.contact == OUTSIDE);
            outside.map(|run| run.material.as_str()).collect()
        })
        .collect()
}

#[test]
fn a_crate_breaks_board_by_board() {
    let workshop = Workshop::new(ON);
    workshop.put("front.kasset", FRONT);
    let said = workshop.builds("front.kasset");
    assert_eq!(said["lost"], json!([]));
    let file = workshop.pieces("outputs/front.json");
    let boards = boards(&file);
    // As many as each board gives alone, in the order of the script.
    let mut wanted = Vec::new();
    for (board, count) in [
        ("left", 3),
        ("right", 3),
        ("low", 5),
        ("middle", 5),
        ("high", 5),
    ] {
        wanted.extend(vec![BTreeSet::from([board]); count]);
    }
    assert_eq!(boards, wanted);
    for piece in &file.pieces {
        let faces: Vec<[Vec3; 3]> = piece.runs.iter().flat_map(Run::faces).collect();
        assert_eq!(open_sides(&faces), 0);
        near(volume(&faces).0, piece.volume.into(), 1e-6);
    }

    // What touches across two boards has neither cracks nor triangles, and holds them all together.
    let named: BTreeSet<u32> = file
        .pieces
        .iter()
        .flat_map(|piece| piece.runs.iter().map(|run| run.contact))
        .collect();
    let mut group: Vec<usize> = (0..file.pieces.len()).collect();
    let mut across = 0;
    for (number, contact) in (0..).zip(&file.contacts) {
        let [one, other] = contact.pieces;
        assert!(one < other && contact.area > 0.0, "{one} {other}");
        near(contact.way.length().into(), 1.0, 1e-5);
        let is_across = boards[one] != boards[other];
        assert_eq!(named.contains(&number), !is_across, "{number}");
        if is_across {
            assert!(contact.cracks.is_empty(), "{number}");
            across += 1;
        }
        let (from, to) = (group[other], group[one]);
        for it in group.iter_mut().filter(|it| **it == from) {
            *it = to;
        }
    }
    // Each plank is on both posts.
    assert!(across >= 6, "{across}");
    assert!(group.iter().all(|it| *it == group[0]), "{group:?}");
}

#[test]
fn the_inside_of_each_shape_has_its_paint() {
    let workshop = Workshop::new(ON);
    workshop.put("front.kasset", FRONT);
    workshop.builds("front.kasset");
    let file = workshop.pieces("outputs/front.json");
    for (piece, board) in file.pieces.iter().zip(boards(&file)) {
        let inside = piece.runs.iter().filter(|run| run.contact != OUTSIDE);
        let inside: BTreeSet<&str> = inside.map(|run| run.material.as_str()).collect();
        assert_eq!(inside, board);
    }
    // One that the matter says is that of all of them.
    let raw = "{ pieces = 0.2, inside = ka.material('raw', { tint = '#d8b98a' }) }";
    workshop.put("front.kasset", FRONT.replace("{ pieces = 0.2 }", raw));
    workshop.builds("front.kasset");
    let file = workshop.pieces("outputs/front.json");
    let runs = file.pieces.iter().flat_map(|piece| &piece.runs);
    let inside: BTreeSet<&str> = runs
        .filter(|run| run.contact != OUTSIDE)
        .map(|run| run.material.as_str())
        .collect();
    assert_eq!(inside, BTreeSet::from(["raw"]));
}

#[test]
fn another_shape_changes_what_a_part_was_made_from() {
    let workshop = Workshop::new(ON);
    let made_from = |script: &str| {
        workshop.put("front.kasset", script);
        workshop.builds("front.kasset");
        workshop.pieces("outputs/front.json").parts[0].made_from
    };
    let first = made_from(FRONT);
    assert_eq!(made_from(&FRONT.replace("#806040", "#204060")), first);
    let high = "\t\tka.box(1, 0.1, 0.02):move(0, 0.5, 0.033):paint(paint('high', '#c0a090')),\n";
    let left = "\t\tka.box(0.05, 0.6, 0.05):move(-0.4, 0.3, 0)";
    let others = [
        FRONT.replace(
            "0.3, 0):paint(paint('right'",
            "0.31, 0):paint(paint('right'",
        ),
        FRONT.replace(high, ""),
        // The same shapes in another order.
        FRONT
            .replace(high, "")
            .replace(left, &format!("{high}{left}")),
        FRONT.replace("pieces = 0.2", "pieces = 0.2, seed = 1"),
    ];
    let mut all = BTreeSet::from([first]);
    for other in &others {
        assert_ne!(other, FRONT);
        assert!(all.insert(made_from(other)), "{other}");
    }
}

/// Why the only part of a script is not broken, as a build and `ka inspect --pieces` say it, and whether `ka validate`,
/// which breaks nothing, does.
#[track_caller]
fn whole(things: &str, matter: &str) -> (String, bool) {
    let workshop = Workshop::new(ON);
    let script = format!(
        "return ka.model({{ version = 1, make = function()\n\
         \treturn ka.part('it', {{ {things} }}, {{ matter = ka.matter('stone', {{ {matter} }}) }})\n\
         end }})\n"
    );
    workshop.put("it.kasset", script);
    let found = workshop.says(&["inspect", "it.kasset", "--pieces", "--json"]);
    let why = part(&found, "it")["pieces"]["why"].as_str().unwrap();
    let said = workshop.builds("it.kasset");
    let lost = sentences(&said["lost"]);
    assert!(lost.len() == 1 && lost[0].ends_with(why), "{lost:?}");
    assert_eq!(workshop.json("outputs/it.json")["not_broken"], json!([""]));
    let checked = workshop.says(&["validate", "it.kasset", "--json"]);
    let mut findings = checked["models"][0]["findings"].as_array().unwrap().iter();
    let is_said = findings.any(|it| it["kind"] == "cannot_break");
    (why.to_owned(), is_said)
}

#[test]
fn shapes_that_stay_in_one_say_why() {
    // A bar of two pieces, whatever the number of chance, in a block that is most of both.
    let bar = "ka.box(0.4, 0.1, 0.1), ka.box(0.29, 0.29, 0.29)";
    let why = "in pieces of 0.2 m, its shapes stay in one: they go far into each other, or are too small to come off \
               alone. Write a smaller size, or give what comes off its own part";
    assert_eq!(whole(bar, "pieces = 0.2"), (why.to_owned(), false));
    // A plate that is smaller than the pieces, with bolts through it: that is known without breaking it.
    let bolt = |x: f64, z: f64| format!(", ka.box(0.014, 0.04, 0.014):move({x}, 0, {z})");
    let bolts = [
        bolt(-0.1, -0.1),
        bolt(-0.1, 0.1),
        bolt(0.1, -0.1),
        bolt(0.1, 0.1),
    ];
    let plate = format!("ka.box(0.3, 0.012, 0.3){}", bolts.concat());
    let why = why.replace("0.2 m", "0.25 m");
    assert_eq!(whole(&plate, "pieces = 0.25"), (why, true));
}

/// A bar of six pieces, and a block in which two of them are one with it.
#[test]
fn a_piece_of_several_bits_is_read_as_any_other_one() {
    let workshop = Workshop::new(ON);
    let script = "\
return ka.model({ version = 1, make = function()
	return ka.part('it', {
		ka.box(1.2, 0.1, 0.1):paint(ka.material('bar', { tint = '#705030' })),
		ka.box(0.29, 0.29, 0.29):paint(ka.material('block', { tint = '#c0a070' })),
	}, { matter = ka.matter('stone', { pieces = 0.2 }) })
end })
";
    workshop.put("it.kasset", script);
    workshop.builds("it.kasset");
    let file = workshop.pieces("outputs/it.json");
    let boards = boards(&file);
    let mut both = (0..boards.len()).filter(|&it| boards[it].len() == 2);
    let (Some(both), None) = (both.next(), both.next()) else {
        panic!("one piece has both paints: {boards:?}");
    };
    let faces_of = |piece: &Piece, contact: u32| -> Vec<[Vec3; 3]> {
        let runs = piece.runs.iter().filter(|run| run.contact == contact);
        runs.flat_map(Run::faces).collect()
    };
    // The bar goes through the block from side to side: what both hold there is counted once, and has the faces of both.
    let shared = 0.29 * 0.1 * 0.1;
    for (at, piece) in file.pieces.iter().enumerate() {
        let faces: Vec<[Vec3; 3]> = piece.runs.iter().flat_map(Run::faces).collect();
        assert_eq!(open_sides(&faces), 0);
        let twice = if at == both { shared } else { 0.0 };
        near(volume(&faces).0 - twice, piece.volume.into(), 1e-6);
    }
    // What was between its two bits of the bar is seen from both: the section of the bar, at least twice.
    let between = faces_of(&file.pieces[both], THIN);
    assert_eq!(open_sides(&between), 0);
    assert!(area(&between) > 0.0199, "{}", area(&between));
    // Each cut contact is in both of its pieces, whatever number it had before, with its area.
    let mut cut = 0;
    for (number, contact) in (0..).zip(&file.contacts) {
        let own = contact.pieces.map(|it| faces_of(&file.pieces[it], number));
        if own.iter().all(Vec::is_empty) {
            assert!(contact.cracks.is_empty(), "{number}");
            continue;
        }
        cut += 1;
        for faces in &own {
            near(area(faces), contact.area.into(), 1e-5);
        }
        let named = file.pieces.iter().flat_map(|piece| &piece.runs);
        assert_eq!(named.filter(|run| run.contact == number).count(), 2);
    }
    assert!(cut >= 4, "{cut}");
}

#[test]
fn a_fixing_on_a_crate_goes_with_the_piece_that_is_there() {
    let workshop = Workshop::new(ON);
    // In a plank, in the back of a post, and in the 2 mm that both have.
    let points = "\
		ka.point('plank'):anchors():move(-0.2, 0.1, 0.036),
		ka.point('post'):anchors():move(-0.4, 0.1, -0.02),
		ka.point('joint'):anchors():move(-0.4, 0.1, 0.024),
	}, { matter = pine })";
    let front = FRONT.replace("\t}, { matter = pine })", points);
    assert_ne!(front, FRONT);
    workshop.put("front.kasset", front);
    workshop.builds("front.kasset");
    let output = workshop.json("outputs/front.json");
    let file = workshop.pieces("outputs/front.json");
    let boards = boards(&file);
    let found = workshop.says(&["inspect", "front.kasset", "--pieces", "--json"]);
    let of = |list: &Value, id: &str| {
        let mut all = list.as_array().unwrap().iter();
        let one = all.find(|it| it["id"] == id);
        one.cloned().unwrap_or_else(|| panic!("no {id}: {list:#}"))
    };
    for (id, board, beside) in [
        ("plank", "low", None),
        ("post", "left", None),
        ("joint", "left", Some("low")),
    ] {
        let (built, seen) = (of(&output["fixings"], id), of(&found["fixings"], id));
        let piece = &built["anchored"]["piece"];
        let on = |piece: &Value| boards[piece.as_u64().unwrap() as usize].clone();
        assert_eq!(on(piece), BTreeSet::from([board]), "{id}");
        // The command finds it in what it broke, and the build in what it draws.
        let end = &seen["ends"][0];
        assert_eq!(&end["piece"], piece, "{id}");
        let other = Some(&end["beside"]).filter(|it| !it.is_null());
        assert_eq!(other.map(on), beside.map(|it| BTreeSet::from([it])), "{id}");
    }
}

#[test]
fn a_crate_in_a_mirror_has_its_pieces_in_the_mirror() {
    let workshop = Workshop::new(ON);
    // One post is nearer to the middle: its mirror is another one.
    let front = FRONT.replace(":move(0.4, 0.3, 0)", ":move(0.3, 0.3, 0)");
    assert_ne!(front, FRONT);
    workshop.put("front.kasset", front);
    let pair = "\
local front = require('./front.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('pair', { front:make():named('one'), front:make():mirror('x'):named('other') })
end })
";
    workshop.put("pair.kasset", pair);
    workshop.builds("pair.kasset");
    let index = workshop.json("index.json");
    let pieces = |id: &str| {
        let mut outputs = index["outputs"].as_array().unwrap().iter();
        let output = outputs.find(|it| it["id"] == id);
        let output = output.unwrap_or_else(|| panic!("no {id}: {index:#}"));
        workshop.pieces(output["file"].as_str().unwrap())
    };
    let (one, other) = (pieces("front"), pieces("front~mirrored"));
    let flipped = |it: Vec3| Vec3::new(-it.x, it.y, it.z);
    assert_eq!(boards(&one), boards(&other));
    for (one, other) in one.pieces.iter().zip(&other.pieces) {
        near(one.volume.into(), other.volume.into(), 1e-6);
        assert!(one.centre.distance(flipped(other.centre)) < 1e-5);
        // The same envelope is cut, by the same face.
        let ends = |piece: &Piece| {
            let points = || piece.envelope.iter().flatten().copied();
            points()
                .reduce(Vec3::min)
                .zip(points().reduce(Vec3::max))
                .unwrap()
        };
        let ((low, high), (from, to)) = (ends(one), ends(other));
        let (from, to) = (from.with_x(-to.x), to.with_x(-from.x));
        assert!(low.distance(from) < 1e-5 && high.distance(to) < 1e-5);
    }
    assert_eq!(one.contacts.len(), other.contacts.len());
    for (one, other) in one.contacts.iter().zip(&other.contacts) {
        assert_eq!(one.pieces, other.pieces);
        near(one.area.into(), other.area.into(), 1e-5);
        assert!(one.centre.distance(flipped(other.centre)) < 1e-4);
        assert!(one.way.distance(flipped(other.way)) < 1e-4);
    }
}

#[test]
fn shapes_smaller_than_the_pieces_come_off_whole() {
    let workshop = Workshop::new(ON);
    let crate_of = |size: &str| {
        format!(
            "\
return ka.model({{ version = 1, make = function()
	return ka.part('yard', {{ ka.part('crate', {{
		ka.box(1, 0.1, 1):move(0, 0.05, 0),
		ka.box(1, 0.6, 0.1):move(0, 0.4, 0.45),
		ka.box(1, 0.6, 0.1):move(0, 0.4, -0.45),
	}}, {{ matter = ka.matter('pine', {{ pieces = {size} }}) }}) }})
end }})
"
        )
    };
    workshop.put("yard.kasset", crate_of("2"));
    workshop.builds("yard.kasset");
    let crate_ = workshop.pieces("outputs/yard.json");
    assert_eq!(crate_.pieces.len(), 3);
    // Each side stands on the floor.
    let pairs = crate_.contacts.iter().map(|contact| contact.pieces);
    assert_eq!(pairs.collect::<Vec<_>>(), [[0, 1], [0, 2]]);
    let checked = workshop.says(&["validate", "yard.kasset", "--json"]);
    let mut findings = checked["models"][0]["findings"].as_array().unwrap().iter();
    assert!(
        findings.all(|it| it["kind"] != "cannot_break"),
        "{checked:#}"
    );
}

#[test]
fn several_shapes_have_one_limit_of_cells() {
    // 1,500 each.
    let slabs = "ka.box(5, 0.1, 3), ka.box(5, 0.1, 3):move(0, 1, 0)";
    let why =
        "pieces of 0.1 m would be 3,000, and 2,000 are made at most: a larger size makes fewer";
    assert_eq!(whole(slabs, "pieces = 0.1"), (why.to_owned(), false));
}

#[test]
fn inspect_counts_the_pieces_of_several_shapes() {
    let workshop = Workshop::new(ON);
    let steps = "\
return ka.model({ version = 1, make = function()
	return ka.part('yard', { ka.part('steps', {
		ka.box(1, 0.2, 1):move(0, 0.1, 0),
		ka.box(1, 0.2, 0.5):move(0, 0.3, -0.25),
	}, { matter = ka.matter('concrete', { pieces = 0.25 }) }) })
end })
";
    workshop.put("yard.kasset", steps);
    let found = workshop.says(&["inspect", "yard.kasset", "--pieces", "--json"]);
    let pieces = &part(&found, "yard/steps")["pieces"];
    // 4 by 4 for the lower one, 4 by 2 for the other.
    assert_eq!(pieces["count"], 24, "{pieces}");
    near(
        pieces["mean"].as_f64().unwrap(),
        (0.3_f64 / 24.0).cbrt(),
        1e-5,
    );
    workshop.builds("yard.kasset");
    assert_eq!(workshop.pieces("outputs/yard.json").pieces.len(), 24);
    let said = text(&workshop.run(&["inspect", "yard.kasset", "--pieces"]).stdout);
    assert!(row(&said, "steps").ends_with("  24, 0.23 m"), "{said}");
}

/// The seat of a bench: three slats 12 mm apart, that come off whole. `more` is put after them.
fn seat(more: &str) -> String {
    format!(
        "\
local timber = ka.matter('timber', {{ pieces = 3 }})
return ka.model({{ version = 1, make = function()
	return ka.part('bench', {{ ka.part('seat', {{
		ka.box(1.4, 0.022, 0.06):move(0, 0, -0.072),
		ka.box(1.4, 0.022, 0.06),
		ka.box(1.4, 0.022, 0.06):move(0, 0, 0.072),
		{more}
	}}, {{ matter = timber }}) }})
end }})
"
    )
}

/// What is said of a part that is in several, after the words that name it.
const IN_THREE: &str = "in 3 that touch nowhere: a game has nothing that holds them together. Put a shape across them, or give each its own part and a fixing";

/// The findings of `ka inspect --pieces` of this kind.
fn in_several(found: &Value) -> Vec<&Value> {
    let findings = found["findings"].as_array().unwrap().iter();
    findings.filter(|it| it["kind"] == "in_several").collect()
}

#[test]
fn a_part_in_several_that_touch_nowhere_is_said() {
    let says = format!("{ON}[engine.models]\n\"bench.kasset\" = \"always\"\n");
    let workshop = Workshop::new(&says);
    workshop.put("bench.kasset", seat(""));
    let asked = ["inspect", "bench.kasset", "--pieces", "--json"];
    let found = workshop.says(&asked);
    let [said] = in_several(&found)[..] else {
        panic!("{found:#}");
    };
    assert_eq!(said["object"], "bench/seat");
    assert_eq!(said["message"], format!("it is {IN_THREE}"));
    assert_eq!(part(&found, "bench/seat")["pieces"]["count"], 3);

    // The build says it, and its plan before it.
    let wanted = json!([format!("bench: the part \"bench/seat\" is {IN_THREE}")]);
    let planned = workshop.says(&["export", "--all", "--plan", "--trust", "--json"]);
    assert_eq!(planned["lost"], wanted);
    assert_eq!(workshop.builds("bench.kasset")["lost"], wanted);
    // Nothing is broken for this one.
    let checked = text(&workshop.run(&["validate", "bench.kasset"]).stdout);
    assert!(!checked.contains("touch nowhere"), "{checked}");

    // A board across them, 1 mm into each.
    workshop.put(
        "bench.kasset",
        seat("ka.box(0.06, 0.022, 0.24):move(0, -0.021, 0),"),
    );
    let found = workshop.says(&asked);
    assert!(in_several(&found).is_empty(), "{found:#}");
    assert_eq!(workshop.builds("bench.kasset")["lost"], json!([]));
}

/// Each has a name of its own, so a chance of its own: none is broken as another one.
#[test]
fn parts_that_are_in_as_many_are_said_once() {
    let workshop = Workshop::new(ON);
    let row = "\
local timber = ka.matter('timber', { pieces = 3 })
return ka.model({ version = 1, make = function()
	local benches = {}
	for i = 1, 5 do
		local slats = {}
		for slat = 1, i == 5 and 2 or 3 do
			slats[slat] = ka.box(1.4, 0.022, 0.06):move(0, 0, slat * 0.072)
		end
		benches[i] = ka.part('bench_' .. i, slats, { matter = timber }):move(0, 0, i)
	end
	return ka.part('row', benches)
end })
";
    workshop.put("row.kasset", row);
    let found = workshop.says(&["inspect", "row.kasset", "--pieces", "--json"]);
    let said = in_several(&found).into_iter();
    let said: Vec<[&Value; 2]> = said.map(|it| [&it["object"], &it["count"]]).collect();
    let wanted = [
        [&json!("row/bench_1"), &json!(4)],
        [&json!("row/bench_5"), &json!(1)],
    ];
    assert_eq!(said, wanted);

    let lost = workshop.builds("row.kasset")["lost"].clone();
    let mut said = sentences(&lost);
    said.sort_unstable();
    let [three, two] = said[..] else {
        panic!("{lost:#}");
    };
    let first = format!("the part \"row/bench_1\" is {IN_THREE} (in 4 places)");
    assert!(three.ends_with(&first), "{three}");
    assert!(two.contains("the part \"row/bench_5\" is in 2 "), "{two}");
}

#[test]
fn loose_things_are_a_warning_and_no_error() {
    let workshop = Workshop::new(ON);
    // Books that lie apart, which may be meant: a model that is placed twice, and is broken once.
    let books = "\
local paper = ka.matter('paper', { pieces = 3 })
return ka.model({ version = 1, make = function()
	return ka.part('books', {
		ka.box(0.15, 0.03, 0.2),
		ka.box(0.15, 0.03, 0.2):move(0.3, 0, 0),
		ka.box(0.15, 0.03, 0.2):move(0.6, 0, 0),
	}, { matter = paper })
end })
";
    let library = "\
local books = require('./books.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('library', {
		books:make():named('low'),
		books:make():move(0, 1, 0):named('high'),
	})
end })
";
    workshop.put("books.kasset", books);
    workshop.put("library.kasset", library);
    // Both end well.
    let found = workshop.says(&["inspect", "library.kasset", "--pieces", "--json"]);
    let [said] = in_several(&found)[..] else {
        panic!("{found:#}");
    };
    assert_eq!(
        (&said["object"], &said["count"]),
        (&json!("library/low"), &json!(2))
    );
    let lost = workshop.builds("library.kasset")["lost"].clone();
    let [what] = sentences(&lost)[..] else {
        panic!("{lost:#}");
    };
    assert!(what.ends_with(IN_THREE), "{what}");
    assert_eq!(workshop.pieces("outputs/books.json").pieces.len(), 3);
    assert!(!FindingKind::InSeveral.is_error());
    let several = "2 parts are in several that touch nowhere: put a shape across each, or give each its own part and a fixing";
    assert_eq!(
        FindingKind::InSeveral.of_several(2).as_deref(),
        Some(several)
    );
}

/// Five boards, each through three battens: all of them are one piece, as their envelopes cannot be parted.
const CROSSED: &str = r##"
local pine = ka.material("pine", { tint = "#b08a5c" })
return ka.model({ version = 1, make = function()
	local t = {}
	for j = -2, 2 do table.insert(t, ka.box(0.96, 0.174, 0.8):move(0, 0.5 + j * 0.186, 0):paint(pine)) end
	for i = -1, 1 do table.insert(t, ka.box(0.09, 0.984, 0.844):move(i * 0.413, 0.5, 0):paint(pine)) end
	return ka.part("crate", t, { matter = ka.matter("timber", { pieces = 0.1, into = "splinters" }) })
end })
"##;

/// What is said of the crate after its share.
const THROUGH: &str = "% of it: 8 of its shapes go through each other. Make them touch, or give each a part of its own";

/// The findings of `ka inspect --pieces` that say a part hardly breaks.
fn hardly(found: &Value) -> Vec<&Value> {
    let findings = found["findings"].as_array().unwrap().iter();
    findings
        .filter(|it| it["kind"] == "hardly_breaks")
        .collect()
}

#[test]
fn a_crate_whose_boards_go_through_its_battens_is_said() {
    let workshop = Workshop::new(ON);
    workshop.put("crate.kasset", CROSSED);
    let found = workshop.says(&["inspect", "crate.kasset", "--pieces", "--json"]);
    let [said] = hardly(&found)[..] else {
        panic!("{found:#}");
    };
    assert_eq!(said["object"], "crate");
    let message = said["message"].as_str().unwrap();
    let share = message.strip_prefix("it breaks into 7 pieces, but one is ");
    let share = share.and_then(|it| it.strip_suffix(THROUGH));
    let share: u32 = share
        .unwrap_or_else(|| panic!("{message}"))
        .parse()
        .unwrap();
    assert!((51..100).contains(&share), "{message}");
    assert_eq!(part(&found, "crate")["pieces"]["count"], 7);

    // The build says it as the part's own words.
    let lost = workshop.builds("crate.kasset")["lost"].clone();
    let wanted = format!("the part \"crate\" {}", &message["it ".len()..]);
    let lost = sentences(&lost);
    assert!(lost.iter().any(|it| it.ends_with(&wanted)), "{lost:?}");

    assert!(!FindingKind::HardlyBreaks.is_error());
    let several = "2 parts hardly break, as one of their pieces is most of each: make their shapes touch, or give each a part of its own";
    assert_eq!(
        FindingKind::HardlyBreaks.of_several(2).as_deref(),
        Some(several)
    );
}

/// The cure that the sentence gives: the boards stop at the battens, face against face, and break as they are.
#[test]
fn a_crate_whose_boards_touch_its_battens_is_not_said() {
    let workshop = Workshop::new(ON);
    let touching = r##"
local pine = ka.material("pine", { tint = "#b08a5c" })
return ka.model({ version = 1, make = function()
	local t = {}
	for j = -2, 2 do
		for _, x in ipairs({ -0.2065, 0.2065 }) do
			table.insert(t, ka.box(0.323, 0.174, 0.8):move(x, 0.5 + j * 0.186, 0):paint(pine))
		end
	end
	for i = -1, 1 do table.insert(t, ka.box(0.09, 0.984, 0.844):move(i * 0.413, 0.5, 0):paint(pine)) end
	return ka.part("crate", t, { matter = ka.matter("timber", { pieces = 0.1, into = "splinters" }) })
end })
"##;
    workshop.put("crate.kasset", touching);
    let found = workshop.says(&["inspect", "crate.kasset", "--pieces", "--json"]);
    assert!(hardly(&found).is_empty(), "{found:#}");
    assert!(in_several(&found).is_empty(), "{found:#}");
    // Each of its 13 boards and battens in several splinters.
    let count = part(&found, "crate")["pieces"]["count"].as_u64().unwrap();
    assert!(count > 2 * 13, "{count}");
}

/// Four walls, each 1 mm into the next, around nothing: their envelopes are cut apart, and no piece is most of it.
#[test]
fn a_hollow_box_of_walls_1_mm_into_each_other_is_not_said() {
    let workshop = Workshop::new(ON);
    let hollow = "\
return ka.model({ version = 1, make = function()
	local front = ka.box(1, 0.5, 0.02):move(0, 0, 0.49)
	local side = ka.box(0.02, 0.5, 0.962):move(0.489, 0, 0)
	return ka.part('box', { front, front:mirror('z'), side, side:mirror('x') }, { matter = ka.matter('timber', { pieces = 0.2 }) })
end })
";
    workshop.put("box.kasset", hollow);
    let found = workshop.says(&["inspect", "box.kasset", "--pieces", "--json"]);
    assert!(hardly(&found).is_empty(), "{found:#}");
    assert!(part(&found, "box")["pieces"]["count"].as_u64().unwrap() > 4);
}

/// A beam 1 m long through a plate, in pieces of 0.5 m: the plate stays whole, and the upper half of the beam is one
/// piece with it. `plate` is its width and its thickness.
fn beam_through(plate: [f64; 2]) -> String {
    let [width, thick] = plate;
    format!(
        "\
return ka.model({{ version = 1, make = function()
	return ka.part('sign', {{ ka.box(0.1, 1, 0.1), ka.box({width}, {thick}, {width}):move(0, 0.3, 0) }}, {{ matter = ka.matter('steel', {{ pieces = 0.5 }}) }})
end }})
"
    )
}

/// Beam and plate together are most of it, and neither alone: made to touch, the plate would be a piece of its own.
#[test]
fn a_beam_through_a_plate_is_said() {
    let workshop = Workshop::new(ON);
    workshop.put("sign.kasset", beam_through([0.6, 0.02]));
    let found = workshop.says(&["inspect", "sign.kasset", "--pieces", "--json"]);
    let [said] = hardly(&found)[..] else {
        panic!("{found:#}");
    };
    let message = said["message"].as_str().unwrap();
    assert!(
        message.starts_with("it breaks into 2 pieces, but one is "),
        "{message}"
    );
    assert!(
        message.contains(": 2 of its shapes go through each other. "),
        "{message}"
    );
}

/// The plate alone is most of it, as it stays whole: going through each other is not why, and nothing is said.
#[test]
fn a_beam_through_a_plate_that_is_most_of_it_is_not_said() {
    let workshop = Workshop::new(ON);
    workshop.put("sign.kasset", beam_through([0.7, 0.04]));
    let found = workshop.says(&["inspect", "sign.kasset", "--pieces", "--json"]);
    assert_eq!(part(&found, "sign")["pieces"]["count"], 2);
    assert!(hardly(&found).is_empty(), "{found:#}");
}

/// A door and a pin that move, and a wall and a crate that break.
const MOVING: &str = "\
local stone = ka.matter('stone', { pieces = 0.4 })
return ka.model({
	version = 1,
	settings = { ka.angle('a', 0, { min = 0, max = 90 }) },
	motions = {
		ka.motion('go', 'a', 0, 90, { seconds = 2 }),
		ka.motion('back', 'a', 90, 0, { seconds = 1 }),
	},
	clips = 'file',
	make = function(s)
		local door = ka.part('door', { ka.box(0.8, 2, 0.04):move(0.4, 0, 0) }):turn('y', -s.a)
		local pin = ka.part('pin', { ka.box(0.05, 0.05, 0.2) }):move(0.3, 0, 0):turn('z', s.a * 4)
		local wall = ka.part('wall', { ka.box(2, 1, 0.2) }, { matter = stone }):move(0, 0, 2)
		local crate = ka.part('crate', { ka.box(1, 1, 1) }, { matter = stone }):move(3, 0, 0)
		return ka.part('yard', { door, pin, wall, crate })
	end,
})
";

#[test]
fn a_movement_and_its_pieces_are_the_same_on_one_core_and_on_eight() {
    let workshop = Workshop::with_yard(MOVING);
    let said = |cores: usize, args: &[&str]| {
        let output = workshop.run_on(Some(cores), args);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        text(&output.stdout)
    };
    let clips = |cores: usize| {
        said(cores, &["export", "yard.kasset", "--json"]);
        let glb = fs::read(workshop.at("yard.glb")).unwrap();
        fs::remove_file(workshop.at("yard.glb")).unwrap();
        glb
    };
    let built = |cores: usize| {
        let said = said(cores, &["export", "yard.kasset", "--engine", "--json"]);
        let files = workshop.files();
        fs::remove_dir_all(workshop.at("kassets")).unwrap();
        (said, files)
    };
    let inspected = |cores: usize| {
        [
            said(cores, &["inspect", "yard.kasset", "--json", "--motions"]),
            said(cores, &["inspect", "yard.kasset", "--pieces"]),
        ]
    };
    let one = (clips(1), built(1), inspected(1));
    let [motions, pieces] = &one.2;
    assert!(motions.contains("\"back\""), "{motions}");
    let is_counted = pieces.lines().any(|line| line.starts_with("pieces "));
    assert!(is_counted, "{pieces}");
    assert!((clips(8), built(8), inspected(8)) == one);
}

/// Two walls that are worth keeping, and a crate that is broken in less time than it is read.
const KEPT: &str = "\
local stone = ka.matter('stone', { pieces = 0.2 })
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		ka.part('wall', { ka.box(3, 2, 0.2) }),
		ka.part('long_wall', { ka.box(4, 2, 0.2) }):move(0, 0, 3),
		ka.part('crate', { ka.box(0.5, 0.5, 0.5) }):move(6, 0, 0),
	}, { matter = stone })
end })
";

#[test]
fn the_pieces_read_back_write_the_same_bytes() {
    let workshop = Workshop::with_yard(KEPT);
    // What a command says with the cache of `cache`, and how many parts its time says that it took from there, of
    // the two that are worth keeping: as the plan, it does not count the crate.
    let said = |args: &[&str], cache: &Path| {
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let mut command = command(binary, workshop.project.path(), &workshop.home);
        let output = command
            .env("XDG_CACHE_HOME", cache)
            .env("KASSETS_TIMES", "1")
            .args(args)
            .output()
            .unwrap();
        let times = text(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{times}");
        let kept = times.lines().map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words[..] {
                [_, "ms", "pieces", .., count, "of", "2", "kept"] => {
                    count.parse::<usize>().unwrap()
                }
                _ => 0,
            }
        });
        (text(&output.stdout), kept.sum::<usize>())
    };
    let built = || {
        let args = ["export", "yard.kasset", "--engine", "--json"];
        let (said, kept) = said(&args, workshop.home.path());
        let files = workshop.files();
        fs::remove_dir_all(workshop.at("kassets")).unwrap();
        (said, files, kept)
    };
    let (first, files, kept) = built();
    assert_eq!(kept, 0);
    assert!(workshop.home.path().join("kassets/pieces/2").is_dir());
    let (again, files_again, kept) = built();
    // The walls, and not the crate.
    assert_eq!(kept, 2);
    assert_eq!(again, first);
    assert!(files_again == files);

    // The two commands take what the build kept, and say and draw what they do with an empty cache.
    let inspected = ["inspect", "yard.kasset", "--pieces", "--json"];
    let drawn = "render yard.kasset --broken 0.5 --driver software --size 64x64 --light inside \
                 --background transparent --output out.png --force --json";
    let drawn: Vec<&str> = drawn.split(' ').collect();
    let picture = || fs::read(workshop.at("out.png")).ok();
    for args in [&inspected[..], &drawn[..]] {
        let empty = TempDir::new().unwrap();
        let (broken, kept) = said(args, empty.path());
        assert_eq!(kept, 0, "{args:?}");
        let cold = picture();
        assert_eq!(said(args, workshop.home.path()), (broken, 2), "{args:?}");
        assert!(picture() == cold, "{args:?}");
    }
    assert!(picture().is_some());
}
