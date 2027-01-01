//! The movements of a script as the clips of its GLB and of its FBX, read again from the file, and a
//! moment of one drawn on the command line: see `docs/movements.md`.

// The models written by hand are of no use here: a script makes them.
#[allow(dead_code)]
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::Arc;

use kassets_core::Folder;
use kassets_core::changes::{Changes, Settings, Target};
use kassets_core::glam::{DMat4, DVec3, Mat4, Quat, Vec3};
use kassets_core::glb;
use kassets_core::motions::{Clip, Noted};
use kassets_core::trust::Runnable;
use kassets_core::variants::Variants;
use kassets_render::{COLOR_FORMAT, Driver, Gpu, Prepared, Renderer};
use kassets_script::motions::{Runs, note};
use kassets_script::{Asked, Files, Limits, Made, Stop, model};
use serde_json::{Value, json};
use tempfile::TempDir;

use common::{command, document, text};

/// A door on a hinge, whose `make` is the same with and without its movements.
const DOOR_MAKE: &str = "\
	make = function(s)
		local door = ka.part('door', { ka.box(0.8, 2, 0.04):move(0.4, 1, 0) }):turn('y', -s.open)
		return ka.part('frame', { ka.part('post', { ka.box(0.1, 2.2, 0.1) }), door:move(0.1, 0, 0) })
	end,
";

/// The door, with its two movements and with clips or not.
fn door(motions: bool, clips: bool) -> String {
    let mut script = "\
return ka.model({
	version = 1,
	settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
"
    .to_owned();
    if motions {
        script.push_str(
            "\
	motions = {
		ka.motion('open', 'open', 0, 90, { seconds = 2 }),
		ka.motion('close', 'open', 90, 0, { seconds = 1 }),
	},
",
        );
    }
    if clips {
        script.push_str("\tclips = 'file',\n");
    }
    script.push_str(DOOR_MAKE);
    script.push_str("})\n");
    script
}

/// A leaf of a gate, which turns around its hinge.
const LEAF: &str = "\
return ka.model({
	version = 1,
	settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
	make = function(s)
		local board = ka.part('board', { ka.box(1.2, 1, 0.04):move(0.6, 0.5, 0) })
		return ka.part('leaf', { board:turn('y', -s.open) })
	end,
})
";

/// Two leaves of one model: the left one opens in the first half of the movement, the right one in
/// the second. Both boards have one name.
const GATE: &str = "\
local leaf = require('./leaf.kasset')
return ka.model({
	version = 1,
	settings = { ka.number('open', 0, { min = 0, max = 1 }) },
	motions = { ka.motion('open', 'open', 0, 1, { seconds = 2 }) },
	clips = 'file',
	make = function(s)
		local first = math.min(s.open * 2, 1) * 90
		local second = math.max(s.open * 2 - 1, 0) * 90
		return ka.part('gate', {
			ka.part('post', { ka.box(0.1, 1.2, 0.1) }),
			leaf:make({ open = first }):named('left'):move(-1.2, 0, 0),
			leaf:make({ open = second }):named('right'):mirror('x'):move(1.2, 0, 0),
		})
	end,
})
";

/// A wheel on a cart: 0 and 360 degrees are one place for the script.
const CART: &str = "\
return ka.model({
	version = 1,
	settings = { ka.number('turns', 0, { min = 0, max = 10 }) },
	motions = {
		ka.motion('one', 'turns', 0, 1, { seconds = 1 }),
		ka.motion('three', 'turns', 0, 3, { seconds = 3 }),
		ka.motion('half', 'turns', 0, 0.5, { seconds = 1 }),
	},
	clips = 'file',
	make = function(s)
		local wheel = ka.part('wheel', { ka.box(0.05, 0.6, 0.6) }):turn('x', (s.turns % 1) * 360)
		return ka.part('cart', { ka.part('body', { ka.box(1, 0.2, 0.5) }), wheel:move(0, 0.3, 0) })
	end,
})
";

/// A hinge, a slide, a crank that turns and slides at once, and a leaf at the end of a long arm that
/// turns its own way.
const MACHINE: &str = "\
return ka.model({
	version = 1,
	settings = { ka.angle('a', 0, { min = 0, max = 90 }) },
	motions = { ka.motion('go', 'a', 0, 90, { seconds = 2 }) },
	clips = 'file',
	make = function(s)
		local door = ka.part('door', { ka.box(0.8, 2, 0.04):move(0.4, 0, 0) }):turn('y', -s.a)
		local drawer = ka.part('drawer', { ka.box(0.5, 0.2, 0.5) }):move(0, 0, s.a / 200)
		local pin = ka.part('pin', { ka.box(0.05, 0.05, 0.2) }):move(0.3, 0, 0):turn('z', s.a * 4)
		local leaf = ka.part('leaf', { ka.box(1, 0.02, 0.4):move(0.5, 0, 0) }):turn('y', s.a * 2):move(2, 0, 0)
		local arm = ka.part('arm', { ka.box(2, 0.05, 0.05):move(1, 0, 0), leaf }):turn('z', s.a)
		return ka.part('machine', { door, drawer, pin, arm:move(0, 1, 0) })
	end,
})
";

/// A frame whose lock grows along its movement: it is refused.
const GROWING: &str = "\
return ka.model({
	version = 1,
	settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
	motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
	clips = 'file',
	make = function(s)
		return ka.part('frame', {
			ka.part('post', { ka.box(0.1, 1, 0.1) }),
			ka.part('lock', { ka.box(0.1 + s.open / 1000, 0.1, 0.1) }),
		})
	end,
})
";

/// A project, and a home of its own that lasts.
struct Workshop {
    project: TempDir,
    home: TempDir,
}

impl Workshop {
    fn new(files: &[(&str, &str)]) -> Self {
        let workshop = Self {
            project: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        };
        workshop.put("kassets.toml", "");
        for (name, text) in files {
            workshop.put(name, text);
        }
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
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let output = command(binary, self.project.path(), &self.home)
            .args(args)
            .output()
            .unwrap();
        println!("$ ka {}", args.join(" "));
        println!("{}{}", text(&output.stdout), text(&output.stderr));
        output
    }

    /// Exports a script, and reads its file again.
    #[track_caller]
    fn export(&self, script: &str, more: &[&str]) -> (Glb, Output) {
        let output = self.run(&[&["export", script, "--json"][..], more].concat());
        ended(&output, 0);
        let file = document(&output)["file"].as_str().unwrap().to_owned();
        (Glb::read(&self.at(&file)), output)
    }

    /// All the files, by their paths, with what they hold.
    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        let mut next = vec![self.project.path().to_owned()];
        while let Some(folder) = next.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    next.push(path);
                } else {
                    let bytes = fs::read(&path).unwrap();
                    found.insert(path, bytes);
                }
            }
        }
        found
    }
}

#[track_caller]
fn ended(output: &Output, code: i32) {
    let said = text(&output.stderr);
    let found = text(&output.stdout);
    assert_eq!(output.status.code(), Some(code), "{said}\n{found}");
}

/// A GLB as it is read again: its JSON and its numbers.
struct Glb {
    json: Value,
    binary: Vec<u8>,
}

impl Glb {
    #[track_caller]
    fn read(path: &Path) -> Self {
        let bytes = fs::read(path).unwrap();
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(&bytes[..4], b"glTF");
        let length = word(12);
        let json = serde_json::from_slice(&bytes[20..20 + length]).unwrap();
        let at = 20 + length;
        let binary = match bytes.len() > at {
            true => bytes[at + 8..at + 8 + word(at)].to_vec(),
            false => Vec::new(),
        };
        Self { json, binary }
    }

    fn nodes(&self) -> &Vec<Value> {
        self.json["nodes"].as_array().unwrap()
    }

    fn name(&self, node: usize) -> &str {
        self.nodes()[node]["name"].as_str().unwrap_or_default()
    }

    /// Of each node, the one that holds it.
    fn parents(&self) -> Vec<Option<usize>> {
        let mut parents = vec![None; self.nodes().len()];
        for (node, it) in self.nodes().iter().enumerate() {
            for child in it["children"].as_array().into_iter().flatten() {
                parents[child.as_u64().unwrap() as usize] = Some(node);
            }
        }
        parents
    }

    /// The path of a node, by the names from its root.
    fn path(&self, node: usize) -> String {
        let parents = self.parents();
        let mut names = vec![self.name(node).to_owned()];
        let mut at = node;
        while let Some(parent) = parents[at] {
            names.insert(0, self.name(parent).to_owned());
            at = parent;
        }
        names.join("/")
    }

    fn floats(&self, accessor: usize) -> Vec<f32> {
        let accessor = &self.json["accessors"][accessor];
        let view = &self.json["bufferViews"][accessor["bufferView"].as_u64().unwrap() as usize];
        let offset =
            view["byteOffset"].as_u64().unwrap_or(0) + accessor["byteOffset"].as_u64().unwrap_or(0);
        let width = match accessor["type"].as_str().unwrap() {
            "SCALAR" => 1,
            "VEC3" => 3,
            "VEC4" => 4,
            other => panic!("{other}"),
        };
        let count = accessor["count"].as_u64().unwrap() as usize * width;
        let bytes = &self.binary[offset as usize..];
        let float = |at: usize| f32::from_le_bytes(bytes[at * 4..at * 4 + 4].try_into().unwrap());
        (0..count).map(float).collect()
    }

    fn animation_names(&self) -> Vec<&str> {
        let animations = self.json["animations"].as_array().into_iter().flatten();
        animations.map(|it| it["name"].as_str().unwrap()).collect()
    }

    fn animation(&self, name: &str) -> &Value {
        let animations = self.json["animations"].as_array().unwrap();
        let found = animations.iter().find(|it| it["name"] == name);
        found.unwrap_or_else(|| panic!("no animation {name}"))
    }

    /// The node and the path of each channel of an animation, in their order.
    fn channels(&self, name: &str) -> Vec<(usize, &str)> {
        let mut found = Vec::new();
        for it in self.animation(name)["channels"].as_array().unwrap() {
            let node = it["target"]["node"].as_u64().unwrap() as usize;
            found.push((node, it["target"]["path"].as_str().unwrap()));
        }
        found
    }

    /// The times and the values of the channel of a node and a path, when there is one.
    fn keys(&self, name: &str, node: usize, path: &str) -> Option<(Vec<f32>, Vec<f32>)> {
        let animation = self.animation(name);
        let channels = animation["channels"].as_array().unwrap();
        let channel = channels.iter().find(|it| {
            it["target"]["node"].as_u64() == Some(node as u64) && it["target"]["path"] == path
        })?;
        let sampler = &animation["samplers"][channel["sampler"].as_u64().unwrap() as usize];
        let accessor = |key: &str| sampler[key].as_u64().unwrap() as usize;
        Some((
            self.floats(accessor("input")),
            self.floats(accessor("output")),
        ))
    }

    /// Where a node is at rest, relative to the one that holds it, as a move, a turn and a size.
    fn rest(&self, node: usize) -> (Vec3, Quat, Vec3) {
        let node = &self.nodes()[node];
        if let Some(matrix) = node["matrix"].as_array() {
            let numbers: Vec<f32> = matrix
                .iter()
                .map(|it| it.as_f64().unwrap() as f32)
                .collect();
            let (scale, rotation, translation) =
                Mat4::from_cols_slice(&numbers).to_scale_rotation_translation();
            return (translation, rotation, scale);
        }
        let numbers = |key: &str, or: &[f32]| -> Vec<f32> {
            match node[key].as_array() {
                Some(list) => list.iter().map(|it| it.as_f64().unwrap() as f32).collect(),
                None => or.to_vec(),
            }
        };
        let translation = Vec3::from_slice(&numbers("translation", &[0.0; 3]));
        let rotation = Quat::from_slice(&numbers("rotation", &[0.0, 0.0, 0.0, 1.0]));
        let scale = Vec3::from_slice(&numbers("scale", &[1.0; 3]));
        (translation, rotation, scale)
    }

    fn rest_local(&self, node: usize) -> Mat4 {
        let (translation, rotation, scale) = self.rest(node);
        Mat4::from_scale_rotation_translation(scale, rotation, translation)
    }

    /// Where a node is at a time of an animation, relative to the one that holds it: between two keys,
    /// in a straight line and turned by the shortest way, as glTF says.
    fn local_at(&self, name: &str, node: usize, seconds: f32) -> Mat4 {
        let (mut translation, mut rotation, mut scale) = self.rest(node);
        let between = |times: &[f32]| {
            let next = times.partition_point(|time| *time <= seconds);
            if next == 0 {
                return (0, 0, 0.0);
            }
            if next >= times.len() {
                return (times.len() - 1, times.len() - 1, 0.0);
            }
            let (start, end) = (times[next - 1], times[next]);
            (
                next - 1,
                next,
                ((seconds - start) / (end - start)).clamp(0.0, 1.0),
            )
        };
        if let Some((times, values)) = self.keys(name, node, "translation") {
            let (one, other, share) = between(&times);
            let at = |key: usize| Vec3::from_slice(&values[key * 3..key * 3 + 3]);
            translation = at(one).lerp(at(other), share);
        }
        if let Some((times, values)) = self.keys(name, node, "rotation") {
            let (one, other, share) = between(&times);
            let at = |key: usize| Quat::from_slice(&values[key * 4..key * 4 + 4]);
            rotation = at(one).slerp(at(other), share);
        }
        if let Some((times, values)) = self.keys(name, node, "scale") {
            let (one, other, share) = between(&times);
            let at = |key: usize| Vec3::from_slice(&values[key * 3..key * 3 + 3]);
            scale = at(one).lerp(at(other), share);
        }
        Mat4::from_scale_rotation_translation(scale, rotation, translation)
    }

    /// From the space of each node to that of the model, at a time of an animation or at rest.
    fn worlds(&self, at: Option<(&str, f32)>) -> Vec<Mat4> {
        let parents = self.parents();
        let mut worlds: Vec<Mat4> = Vec::with_capacity(parents.len());
        // A node comes after the one that holds it in a file of Kassets.
        for (node, parent) in parents.iter().enumerate() {
            let local = match at {
                Some((name, seconds)) => self.local_at(name, node, seconds),
                None => self.rest_local(node),
            };
            let above = parent.map_or(Mat4::IDENTITY, |parent| worlds[parent]);
            worlds.push(above * local);
        }
        worlds
    }

    /// The node of this path.
    #[track_caller]
    fn node(&self, path: &str) -> usize {
        let nodes = 0..self.nodes().len();
        let mut found = nodes.filter(|node| self.path(*node) == path);
        let node = found.next().unwrap_or_else(|| panic!("no node {path}"));
        assert!(found.next().is_none(), "two nodes {path}");
        node
    }
}

fn strs(args: &[String]) -> Vec<&str> {
    args.iter().map(String::as_str).collect()
}

/// The angle between two turns, by the shortest way, in turns.
fn turns_between(one: Quat, other: Quat) -> f32 {
    2.0 * one.dot(other).abs().min(1.0).acos() / std::f32::consts::TAU
}

#[test]
fn a_movement_is_a_clip_of_the_glb_under_its_name() {
    let workshop = Workshop::new(&[("door.kasset", &door(true, true))]);
    let (glb, output) = workshop.export("door.kasset", &[]);
    assert_eq!(text(&output.stderr), "");
    assert_eq!(glb.animation_names(), ["open", "close"]);
    let hinged = glb.node("frame/door");
    for (name, seconds) in [("open", 2.0), ("close", 1.0)] {
        // A hinge turns, and its pivot stays where it is.
        assert_eq!(glb.channels(name), [(hinged, "rotation")]);
        let animation = glb.animation(name);
        let samplers = animation["samplers"].as_array().unwrap();
        assert!(samplers.iter().all(|it| it["interpolation"] == "LINEAR"));
        // One list of times for all the channels.
        let inputs: Vec<&Value> = samplers.iter().map(|it| &it["input"]).collect();
        assert!(inputs.iter().all(|it| *it == inputs[0]), "{inputs:?}");
        let (times, _) = glb.keys(name, hinged, "rotation").unwrap();
        assert_eq!(times.first(), Some(&0.0));
        assert_eq!(times.last(), Some(&seconds));
        let accessor = &glb.json["accessors"][inputs[0].as_u64().unwrap() as usize];
        assert_eq!(accessor["min"][0].as_f64(), Some(0.0));
        assert_eq!(accessor["max"][0].as_f64(), Some(f64::from(seconds)));
    }
    // Open, the door has turned by a quarter of a turn; closed, it is back.
    let open = glb.local_at("open", hinged, 2.0);
    let turned = open.transform_vector3(Vec3::X).dot(Vec3::X);
    assert!(turned.abs() < 1e-5, "{turned}");
    let closed = glb.local_at("close", hinged, 1.0);
    assert!(closed.abs_diff_eq(glb.rest_local(hinged), 1e-5), "{closed}");

    // The same bytes from a run to the next.
    let again = Workshop::new(&[("door.kasset", &door(true, true))]);
    again.export("door.kasset", &[]);
    let file = |workshop: &Workshop| fs::read(workshop.at("door.glb")).unwrap();
    assert_eq!(file(&workshop), file(&again));
}

/// An FBX as ufbx reads it, without a change of unit or axes: in centimetres.
struct Fbx {
    scene: ufbx::SceneRoot,
}

impl Fbx {
    #[track_caller]
    fn read(path: &Path) -> Self {
        let bytes = fs::read(path).unwrap();
        let scene = ufbx::load_memory(&bytes, ufbx::LoadOpts::default());
        let scene = scene.unwrap_or_else(|error| panic!("{}", error.description));
        Self { scene }
    }

    fn stack_names(&self) -> Vec<String> {
        let stacks = self.scene.anim_stacks.iter();
        stacks.map(|stack| stack.element.name.to_string()).collect()
    }

    #[track_caller]
    fn stack(&self, name: &str) -> &ufbx::AnimStack {
        let mut stacks = self.scene.anim_stacks.iter();
        let found = stacks.find(|stack| stack.element.name == name);
        found.unwrap_or_else(|| panic!("no stack {name}"))
    }

    /// The names of the parts, the root of the file left out.
    fn parts(&self) -> Vec<String> {
        let nodes = self.scene.nodes.iter().filter(|node| !node.is_root);
        nodes.map(|node| node.element.name.to_string()).collect()
    }

    #[track_caller]
    fn node(&self, name: &str) -> &ufbx::Node {
        let mut nodes = self.scene.nodes.iter();
        let found = nodes.find(|node| node.element.name == name);
        found.unwrap_or_else(|| panic!("no part {name}"))
    }

    /// What a stack moves of a part, by the names of the properties.
    fn moved(&self, stack: &str, part: &str) -> Vec<String> {
        let layer = &self.stack(stack).layers[0];
        let props = ufbx::find_anim_props(layer, &self.node(part).element);
        props.iter().map(|it| it.prop_name.to_string()).collect()
    }

    /// Where a part is in the model at a time of a stack, in metres.
    fn world_at(&self, stack: &str, part: &str, seconds: f64) -> DMat4 {
        let anim = &self.stack(stack).anim;
        let options = ufbx::EvaluateOpts::default();
        let posed = ufbx::evaluate_scene(&self.scene, anim, seconds, options).unwrap();
        let mut nodes = posed.nodes.iter();
        let node = nodes.find(|node| node.element.name == part).unwrap();
        let m = &node.node_to_world;
        let axes = [
            [m.m00, m.m10, m.m20],
            [m.m01, m.m11, m.m21],
            [m.m02, m.m12, m.m22],
        ];
        let [x, y, z] = axes.map(DVec3::from_array);
        let moved = DVec3::new(m.m03, m.m13, m.m23) / 100.0;
        DMat4::from_cols(
            x.extend(0.0),
            y.extend(0.0),
            z.extend(0.0),
            moved.extend(1.0),
        )
    }
}

#[test]
fn a_movement_is_a_stack_of_the_fbx_under_its_name() {
    let workshop = Workshop::new(&[("door.kasset", &door(true, true))]);
    let output = workshop.run(&["export", "door.kasset", "--to", "door.fbx"]);
    ended(&output, 0);
    // Nothing is said of the movements: the file holds them.
    assert_eq!(text(&output.stderr), "");
    let fbx = Fbx::read(&workshop.at("door.fbx"));
    assert_eq!(fbx.stack_names(), ["open", "close"]);
    for (name, seconds) in [("open", 2.0), ("close", 1.0)] {
        let stack = fbx.stack(name);
        assert_eq!((stack.time_begin, stack.time_end), (0.0, seconds), "{name}");
        assert_eq!(stack.layers.len(), 1);
        // A hinge turns, and its pivot stays where it is.
        assert_eq!(fbx.moved(name, "door"), ["Lcl Rotation"], "{name}");
        assert!(fbx.moved(name, "frame").is_empty());
        assert!(fbx.moved(name, "post").is_empty());
    }
    // Open, the door has turned by a quarter of a turn; closed, it is back.
    let along = |stack: &str, seconds: f64| {
        let world = fbx.world_at(stack, "door", seconds);
        world.transform_vector3(DVec3::X)
    };
    assert!(along("open", 0.0).abs_diff_eq(DVec3::X, 1e-6));
    assert!(along("open", 2.0).dot(DVec3::X).abs() < 1e-6);
    assert!(along("close", 1.0).abs_diff_eq(DVec3::X, 1e-6));
    // Half way, as `Noted::at` says it: a turn by an eighth.
    let half = along("open", 1.0).dot(DVec3::X);
    assert!(
        (half - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-5,
        "{half}"
    );

    // The same bytes from a run to the next, and when the project says FBX.
    let again = Workshop::new(&[
        ("kassets.toml", "[export]\nformat = \"fbx\"\n"),
        ("door.kasset", &door(true, true)),
    ]);
    let output = again.run(&["export", "door.kasset"]);
    ended(&output, 0);
    assert_eq!(text(&output.stderr), "");
    let file = |workshop: &Workshop| fs::read(workshop.at("door.fbx")).unwrap();
    assert_eq!(file(&workshop), file(&again));
}

#[test]
fn an_fbx_without_clips_is_the_same_file() {
    // A movement that would be refused, were it noted.
    let refused = GROWING.replace("\tclips = 'file',\n", "");
    let workshop = Workshop::new(&[
        ("kassets.toml", "[export]\nformat = \"fbx\"\n"),
        ("door.kasset", &door(true, false)),
        ("still.kasset", &door(false, false)),
        ("frame.kasset", &refused),
    ]);
    let said = workshop.run(&["export", "door.kasset"]);
    ended(&said, 0);
    let line =
        "its movements are not written: clips = \"file\" in ka.model writes them in the file\n";
    assert!(text(&said.stdout).ends_with(line), "{}", text(&said.stdout));
    assert_eq!(text(&said.stderr), "");
    ended(&workshop.run(&["export", "still.kasset"]), 0);
    let file = |name: &str| fs::read(workshop.at(name)).unwrap();
    assert_eq!(file("door.fbx"), file("still.fbx"));
    assert!(Fbx::read(&workshop.at("door.fbx")).stack_names().is_empty());
    ended(&workshop.run(&["export", "frame.kasset"]), 0);
    assert!(
        Fbx::read(&workshop.at("frame.fbx"))
            .stack_names()
            .is_empty()
    );
}

#[test]
fn a_movement_of_a_gate_moves_two_occurrences_at_two_times() {
    let workshop = Workshop::new(&[("gate.kasset", GATE), ("leaf.kasset", LEAF)]);
    let (glb, _) = workshop.export("gate.kasset", &[]);
    let (left, right) = (glb.node("gate/left/board"), glb.node("gate/right/board"));
    // Two parts of one name, each moved by a channel of its own.
    assert_eq!(glb.name(left), glb.name(right));
    let moved: Vec<usize> = glb.channels("open").iter().map(|(node, _)| *node).collect();
    assert_eq!(moved, [left, right]);
    let rest = glb.worlds(None);
    let board = |node: usize, seconds: f32| {
        let worlds = glb.worlds(Some(("open", seconds)));
        worlds[node].transform_vector3(Vec3::X)
    };
    let still = |node: usize, seconds: f32| {
        board(node, seconds).abs_diff_eq(rest[node].transform_vector3(Vec3::X), 1e-5)
    };
    assert!(still(right, 0.5) && still(right, 1.0) && !still(left, 0.5));
    assert!(!still(right, 1.5) && board(left, 1.5).abs_diff_eq(board(left, 2.0), 1e-5));
    for node in [left, right] {
        let turned = board(node, 2.0).dot(board(node, 0.0));
        assert!(turned.abs() < 1e-4, "{node}: {turned}");
    }
}

#[test]
fn a_wheel_keeps_its_turns() {
    let workshop = Workshop::new(&[("cart.kasset", CART)]);
    let (glb, _) = workshop.export("cart.kasset", &[]);
    let wheel = glb.node("cart/wheel");
    for (name, turns) in [("one", 1.0), ("three", 3.0), ("half", 0.5)] {
        let (_, values) = glb.keys(name, wheel, "rotation").unwrap();
        let keys: Vec<Quat> = values.chunks(4).map(Quat::from_slice).collect();
        // Each key on the side of the one before: any reader turns the way the wheel does.
        for two in keys.windows(2) {
            assert!(two[0].dot(two[1]) > 0.0, "{name}");
        }
        let made: f32 = keys
            .windows(2)
            .map(|two| turns_between(two[0], two[1]))
            .sum();
        assert!((made - turns).abs() < 1e-3, "{name}: {made} turns");
    }
}

/// The model of a script as written, run here.
fn rest_of(folder: &Folder, name: &str) -> (Runnable, Made) {
    let script = Runnable::named(folder, &folder.root().join(name)).unwrap();
    let made = model(
        &script,
        &Asked::default(),
        &Limits::default(),
        &Stop::default(),
        &mut Files::default(),
    );
    (script, made.unwrap_or_else(|error| panic!("{error}")))
}

#[test]
fn the_clip_read_again_is_what_is_noted() {
    let workshop = Workshop::new(&[("machine.kasset", MACHINE)]);
    let folder = Folder::open(workshop.project.path()).unwrap();
    let (script, rest) = rest_of(&folder, "machine.kasset");
    let motion = rest.motions[0].clone();
    let run = |asked: &Asked| {
        let limits = Limits::default();
        model(
            &script,
            asked,
            &limits,
            &Stop::default(),
            &mut Files::default(),
        )
    };
    let noted: Noted = note(
        &motion,
        &rest,
        &Asked::default(),
        &Stop::default(),
        &mut Runs::new(1),
        run,
    )
    .unwrap();
    let path = workshop.at("machine.glb");
    let clip = Clip {
        name: motion.name.clone(),
        noted: noted.clone(),
    };
    let model = &rest.reading.model;
    let options = glb::Options::default();
    glb::write_beside(model, &path, &options, &[], &[clip]).unwrap();
    let glb = Glb::read(&path);
    assert_eq!(glb.nodes().len(), model.parts.len());
    // At the moments, between them, before and after.
    const STEPS: usize = 397;
    for step in 0..=STEPS {
        let seconds = -0.1 + 2.2 * step as f32 / STEPS as f32;
        let mut locals: Vec<Mat4> = model.parts.iter().map(|part| part.local).collect();
        for (part, local) in noted.at(seconds) {
            locals[part] = local;
        }
        for (part, local) in locals.iter().enumerate() {
            let read = glb.local_at("go", part, seconds);
            let path = model.part_path(part);
            assert!(
                read.abs_diff_eq(*local, 1e-5),
                "{path} at {seconds} s: {read} and {local}"
            );
        }
    }
}

/// The places of a moment that is no key of the movement, in the three ways to have them: the model put
/// at them as `ka render --at` does, the scene of the window, and the file that is written. The
/// command line is seen by what it uses, `note` and `put_places`: its own function is not reachable
/// from here, and what it draws is looked at in `a_moment_is_drawn_on_the_command_line`.
#[test]
fn a_moment_is_the_same_in_the_window_on_the_command_line_and_in_the_file() {
    // A handle on the door: what a part that moves holds follows it in each of the three.
    let handled = door(true, true).replace(
        "{ ka.box(0.8, 2, 0.04):move(0.4, 1, 0) }",
        "{ ka.box(0.8, 2, 0.04):move(0.4, 1, 0), ka.part('handle', { ka.box(0.1, 0.05, 0.08):move(0.7, 1, 0.05) }) }",
    );
    let workshop = Workshop::new(&[("door.kasset", &handled)]);
    let (glb, _) = workshop.export("door.kasset", &[]);
    // The handle is there: the replacement found its place.
    glb.node("frame/door/handle");
    let folder = Folder::open(workshop.project.path()).unwrap();
    let (script, rest) = rest_of(&folder, "door.kasset");
    let run = |asked: &Asked| {
        let limits = Limits::default();
        model(
            &script,
            asked,
            &limits,
            &Stop::default(),
            &mut Files::default(),
        )
    };
    let motion = rest.motions[0].clone();
    let noted = note(
        &motion,
        &rest,
        &Asked::default(),
        &Stop::default(),
        &mut Runs::new(1),
        run,
    )
    .unwrap();
    // 0.7 s of 2: between the keys at 0.5 and 1 s.
    let seconds = 0.7_f32;
    assert!(!noted.times.contains(&seconds), "{:?}", noted.times);
    let noted = Arc::new(noted);

    let at_rest = &rest.reading.model;
    let mut line = at_rest.clone();
    line.put_places(noted.at(seconds));

    let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
    let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    let prepared = Prepared::new(&folder, at_rest, &kassets_core::Limits::default());
    let mut scene = renderer.upload(&prepared).unwrap();
    scene.pose(&noted, seconds);

    let file = glb.worlds(Some(("open", seconds)));
    let mut moved = Vec::new();
    for (part, held) in line.parts.iter().enumerate() {
        let path = line.part_path(part);
        let (command, in_file) = (held.world, file[glb.node(&path)]);
        assert!(
            in_file.abs_diff_eq(command, 1e-5),
            "{path}: {in_file} in the file, {command} on the command line"
        );
        match scene.moved(part) {
            Some(shown) => {
                assert!(
                    shown.abs_diff_eq(command, 1e-5),
                    "{path}: {shown} in the window, {command} on the command line"
                );
                moved.push(path);
            }
            // What the movement does not reach is where the model has it.
            None => assert!(
                command.abs_diff_eq(at_rest.parts[part].world, 1e-6),
                "{path}"
            ),
        }
    }
    moved.sort();
    assert_eq!(moved, ["frame/door", "frame/door/handle"]);
    scene.free();
}

/// Without `clips = 'file'` the movements are in no file, and the command line draws them all the same.
/// The window plays them too: `a_model_that_exports_no_movement_still_plays_it`, in its tests.
#[test]
fn a_model_that_exports_no_movement_still_plays_it() {
    let workshop = Workshop::new(&[("door.kasset", &door(true, false))]);
    let (glb, _) = workshop.export("door.kasset", &[]);
    assert!(glb.json.get("animations").is_none());
    ended(
        &workshop.run(&["export", "door.kasset", "--to", "door.fbx"]),
        0,
    );
    assert!(Fbx::read(&workshop.at("door.fbx")).stack_names().is_empty());

    let small = ["--size", "96x96", "--driver", "software", "--json"];
    let draw = |at: &str, file: &str| {
        let moment = ["--motion", "open", "--at", at];
        let args = [
            &["render", "door.kasset", "--output", file][..],
            &moment,
            &small,
        ]
        .concat();
        let output = workshop.run(&args);
        ended(&output, 0);
        document(&output)
    };
    let start = draw("0", "start.png");
    let end = draw("2", "end.png");
    assert_eq!(start["motion"]["name"], "open");
    assert_eq!(end["motion"]["at"].as_f64(), Some(2.0));
    let (start, end) = (
        pixels(&workshop.at("start.png")),
        pixels(&workshop.at("end.png")),
    );
    assert_ne!(start, end, "the door did not move");
}

#[test]
fn an_export_with_clips_is_right_for_a_check() {
    let workshop = Workshop::new(&[("door.kasset", &door(true, true))]);
    for file in ["door.glb", "door.fbx"] {
        ended(&workshop.run(&["export", "door.kasset", "--to", file]), 0);
        let output = workshop.run(&["inspect", file, "--json"]);
        ended(&output, 0);
        assert_eq!(document(&output)["findings"], json!([]), "{file}");
    }
}

#[test]
fn the_model_is_at_rest_in_the_file_of_its_clips() {
    let workshop = Workshop::new(&[
        ("door.kasset", &door(true, true)),
        ("still.kasset", &door(false, false)),
    ]);
    for set in [None, Some("open=30")] {
        let to = |name: &str| format!("{name}-{}.glb", set.is_some());
        let (door_file, still_file) = (to("door"), to("still"));
        let args = |file: &str| {
            let mut args = vec!["--to".to_owned(), file.to_owned()];
            args.extend(
                set.iter()
                    .flat_map(|set| ["--set".to_owned(), (*set).to_owned()]),
            );
            args
        };
        let (door_args, still_args) = (args(&door_file), args(&still_file));
        let (moving, _) = workshop.export("door.kasset", &strs(&door_args));
        let (still, _) = workshop.export("still.kasset", &strs(&still_args));
        assert!(still.json.get("animations").is_none());
        assert_eq!(moving.json["meshes"], still.json["meshes"]);
        assert_eq!(moving.nodes().len(), still.nodes().len());
        for node in 0..still.nodes().len() {
            assert_eq!(moving.path(node), still.path(node));
            let (one, other) = (moving.rest_local(node), still.rest_local(node));
            assert!(
                one.abs_diff_eq(other, 1e-6),
                "{}: {one} and {other}",
                still.path(node)
            );
        }
        // The door is where the settings put it, and a clip goes from where its movement starts.
        let door = moving.node("frame/door");
        let at_start = moving.local_at("open", door, 0.0);
        let (_, rotation, _) = at_start.to_scale_rotation_translation();
        assert!(rotation.abs_diff_eq(Quat::IDENTITY, 1e-6), "{rotation}");
    }
}

#[test]
fn a_script_that_asks_for_no_clip_gives_the_same_bytes() {
    // A movement that would be refused, were it noted.
    let refused = GROWING.replace("\tclips = 'file',\n", "");
    let workshop = Workshop::new(&[
        ("door.kasset", &door(true, false)),
        ("still.kasset", &door(false, false)),
        ("frame.kasset", &refused),
    ]);
    let said = workshop.run(&["export", "door.kasset"]);
    ended(&said, 0);
    let line =
        "its movements are not written: clips = \"file\" in ka.model writes them in the file\n";
    assert!(text(&said.stdout).ends_with(line), "{}", text(&said.stdout));
    assert_eq!(text(&said.stderr), "");
    let still = workshop.run(&["export", "still.kasset"]);
    ended(&still, 0);
    assert!(!text(&still.stdout).contains("clips"));
    let file = |name: &str| fs::read(workshop.at(name)).unwrap();
    assert_eq!(file("door.glb"), file("still.glb"));
    let frame = workshop.run(&["export", "frame.kasset"]);
    ended(&frame, 0);
    assert!(
        Glb::read(&workshop.at("frame.glb"))
            .json
            .get("animations")
            .is_none()
    );
}

#[test]
fn a_movement_that_is_refused_writes_nothing() {
    let workshop = Workshop::new(&[("frame.kasset", GROWING)]);
    let before = workshop.files();
    let said = workshop.run(&["export", "frame.kasset"]);
    ended(&said, 1);
    let sentence = "the movement open changes the shape of frame/lock at open = 22.5";
    assert!(
        text(&said.stderr).contains(sentence),
        "{}",
        text(&said.stderr)
    );
    assert_eq!(workshop.files(), before, "nothing is written");
    // A file of before stays whole.
    workshop.put("frame.kasset", GROWING.replace("s.open / 1000", "0"));
    ended(&workshop.run(&["export", "frame.kasset"]), 0);
    workshop.put("frame.kasset", GROWING);
    let before = workshop.files();
    ended(&workshop.run(&["export", "frame.kasset"]), 1);
    let json = workshop.run(&["export", "frame.kasset", "--json"]);
    ended(&json, 1);
    assert_eq!(document(&json)["error"]["kind"], "motion_refused");
    assert_eq!(workshop.files(), before, "nothing is written");
}

#[test]
fn the_clips_of_one_picture_move_the_nodes_that_are_written() {
    let painted = door(true, true).replace(
        "\tclips = 'file',\n",
        "\tclips = 'file',\n\tpicture = { density = 64 },\n",
    );
    let workshop = Workshop::new(&[
        ("door.kasset", &door(true, true)),
        ("painted.kasset", &painted),
    ]);
    // The post comes before the door, and is not written.
    let mut changes = Changes::default();
    let hidden = Settings {
        hidden: true,
        ..Settings::default()
    };
    changes.put(Target::Object("frame/post".into()), hidden);
    let folder = Folder::open(workshop.project.path()).unwrap();
    let variants = Variants::of(&folder).unwrap();
    for name in ["door.kasset", "painted.kasset"] {
        variants
            .keep(&folder.root().join(name), "No post", &changes)
            .unwrap();
    }
    for name in ["door.kasset", "painted.kasset"] {
        let (glb, _) = workshop.export(name, &["--variant", "No post"]);
        assert_eq!(glb.nodes().len(), 2, "{name}");
        let door = glb.node("frame/door");
        assert_eq!(glb.channels("open"), [(door, "rotation")], "{name}");
        let open = glb.worlds(Some(("open", 2.0)))[door];
        let turned = open.transform_vector3(Vec3::X).dot(Vec3::X);
        assert!(turned.abs() < 1e-5, "{name}: {turned}");
    }
}

/// The pixels of a PNG.
fn pixels(path: &Path) -> Vec<u8> {
    let decoder = png::Decoder::new(std::io::BufReader::new(fs::File::open(path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    pixels.truncate(info.buffer_size());
    pixels
}

#[test]
fn a_moment_is_drawn_on_the_command_line() {
    let workshop = Workshop::new(&[
        ("door.kasset", &door(true, false)),
        ("still.kasset", &door(false, false)),
    ]);
    let small = ["--size", "96x96", "--driver", "software", "--json"];
    let draw = |more: &[&str], file: &str| {
        let args = [
            &["render", "door.kasset", "--output", file][..],
            &small,
            more,
        ]
        .concat();
        let output = workshop.run(&args);
        ended(&output, 0);
        document(&output)
    };
    // 0.7 s of 2 is 31.5 degrees.
    let said = draw(&["--motion", "open", "--at", "0.7"], "moment.png");
    assert_eq!(said["motion"]["name"], "open");
    assert!(
        (said["motion"]["at"].as_f64().unwrap() - 0.7).abs() < 1e-6,
        "{said}"
    );
    assert_eq!(said["motion"]["seconds"], 2.0);
    let set = draw(&["--set", "open=31.5"], "set.png");
    assert_eq!(set["motion"], Value::Null);
    let (moment, set) = (
        pixels(&workshop.at("moment.png")),
        pixels(&workshop.at("set.png")),
    );
    assert_eq!(moment.len(), set.len());
    let apart = moment
        .iter()
        .zip(&set)
        .filter(|(a, b)| a.abs_diff(**b) > 2)
        .count();
    assert!(
        apart * 1000 <= moment.len(),
        "{apart} of {} are apart",
        moment.len()
    );
    // Another moment is another picture.
    draw(&["--motion", "open", "--at", "1.5"], "later.png");
    assert_ne!(pixels(&workshop.at("later.png")), moment);

    // What is wrong is said.
    ended(&workshop.run(&["export", "still.kasset"]), 0);
    for (args, why) in [
        (
            &["render", "door.kasset", "--motion", "opne"][..],
            "it has no movement \"opne\": \"open\"?",
        ),
        (
            &["render", "door.kasset", "--motion", "open", "--at", "3"][..],
            "the movement open lasts 2 s: --at goes from 0 to 2",
        ),
        (
            &["render", "still.kasset", "--motion", "open"][..],
            "--motion goes with a script that declares movements: this one declares none",
        ),
        (
            &["render", "still.glb", "--motion", "open"][..],
            "--motion goes with a script: a file declares no movement",
        ),
    ] {
        let output =
            workshop.run(&[args, &["--output", "wrong.png", "--driver", "software"]].concat());
        ended(&output, 2);
        assert!(
            text(&output.stderr).contains(why),
            "{args:?}: {}",
            text(&output.stderr)
        );
        assert!(!workshop.at("wrong.png").exists());
    }
}

#[test]
fn an_assembly_leaves_out_the_movements_of_what_it_places() {
    let yard = "\
local door = require('./door.kasset')
return ka.model({
	version = 1,
	make = function(s)
		return ka.part('yard', {
			door:make({ open = 10 }):named('one'),
			door:make({ open = 20 }):named('two'):move(2, 0, 0),
		})
	end,
})
";
    let workshop = Workshop::new(&[("door.kasset", &door(true, true)), ("yard.kasset", yard)]);
    let (glb, output) = workshop.export("yard.kasset", &[]);
    assert!(glb.json.get("animations").is_none());
    let said = text(&output.stderr);
    let line =
        "2 movements are left out, of door.kasset: a model does not write those of what it places";
    assert_eq!(said.matches(line).count(), 1, "{said}");
}

/// What the script reads at a moment of a movement alone is in the record: the export is out of date
/// when it changes.
#[test]
fn what_a_moment_reads_is_in_the_record() {
    let script = "\
return ka.model({
	version = 1,
	settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
	motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
	clips = 'file',
	make = function(s)
		local away = if s.open > 0 then require('./away') else 0
		return ka.part('frame', { ka.part('lid', { ka.box(1, 0.1, 1) }):move(0, away * s.open, 0) })
	end,
})
";
    let workshop = Workshop::new(&[("lid.kasset", script), ("away.luau", "return 0.01\n")]);
    let (_, output) = workshop.export("lid.kasset", &[]);
    let record = document(&output)["record"].as_str().unwrap().to_owned();
    let record = fs::read_to_string(workshop.at(&record)).unwrap();
    assert!(record.contains("away.luau"), "{record}");
}

/// Typed, or said by the project.
#[test]
fn a_movement_that_is_refused_writes_no_fbx() {
    let workshop = Workshop::new(&[("frame.kasset", GROWING)]);
    let sentence = "the movement open changes the shape of frame/lock at open = 22.5";
    let before = workshop.files();
    let said = workshop.run(&["export", "frame.kasset", "--to", "frame.fbx", "--json"]);
    ended(&said, 1);
    assert_eq!(document(&said)["error"]["kind"], "motion_refused");
    let error = document(&said)["error"].to_string();
    assert!(error.contains(sentence), "{error}");
    assert_eq!(workshop.files(), before, "nothing is written");

    workshop.put("kassets.toml", "[export]\nformat = \"fbx\"\n");
    let before = workshop.files();
    let said = workshop.run(&["export", "frame.kasset"]);
    ended(&said, 1);
    assert!(
        text(&said.stderr).contains(sentence),
        "{}",
        text(&said.stderr)
    );
    assert_eq!(workshop.files(), before, "nothing is written");
    // A file of before stays whole.
    workshop.put("frame.kasset", GROWING.replace("s.open / 1000", "0"));
    ended(&workshop.run(&["export", "frame.kasset"]), 0);
    workshop.put("frame.kasset", GROWING);
    let before = workshop.files();
    ended(&workshop.run(&["export", "frame.kasset"]), 1);
    assert_eq!(workshop.files(), before, "nothing is written");
}

#[test]
fn the_fbx_of_one_picture_moves_the_nodes_that_are_written() {
    let painted = door(true, true).replace(
        "\tclips = 'file',\n",
        "\tclips = 'file',\n\tpicture = { density = 64 },\n",
    );
    let workshop = Workshop::new(&[
        ("door.kasset", &door(true, true)),
        ("painted.kasset", &painted),
    ]);
    // The post comes before the door, and is not written.
    let mut changes = Changes::default();
    let hidden = Settings {
        hidden: true,
        ..Settings::default()
    };
    changes.put(Target::Object("frame/post".into()), hidden);
    let folder = Folder::open(workshop.project.path()).unwrap();
    let variants = Variants::of(&folder).unwrap();
    for name in ["door.kasset", "painted.kasset"] {
        variants
            .keep(&folder.root().join(name), "No post", &changes)
            .unwrap();
    }
    for name in ["door", "painted"] {
        let (script, file) = (format!("{name}.kasset"), format!("{name}.fbx"));
        let args = ["export", &script, "--variant", "No post", "--to", &file];
        ended(&workshop.run(&args), 0);
        let fbx = Fbx::read(&workshop.at(&file));
        assert_eq!(fbx.parts(), ["frame", "door"], "{name}");
        assert_eq!(fbx.moved("open", "door"), ["Lcl Rotation"], "{name}");
        let open = fbx.world_at("open", "door", 2.0);
        let turned = open.transform_vector3(DVec3::X).dot(DVec3::X);
        assert!(turned.abs() < 1e-5, "{name}: {turned}");
    }
}

/// The model of another script is its own when it gives it back: its movements are written.
#[test]
fn the_model_of_another_script_that_is_given_back_keeps_its_clips() {
    let front = "return require('./door.kasset')\n";
    let workshop = Workshop::new(&[("front.kasset", front), ("door.kasset", &door(true, true))]);
    let (glb, output) = workshop.export("front.kasset", &[]);
    assert_eq!(glb.json["animations"].as_array().map(Vec::len), Some(2));
    let said = text(&output.stderr);
    assert!(!said.contains("left out"), "{said}");
}

/// 1.1 is not the same number in the two sizes of a float.
#[test]
fn the_end_of_any_movement_is_drawn() {
    let script = door(true, false).replace("seconds = 2", "seconds = 1.1");
    let workshop = Workshop::new(&[("door.kasset", &script)]);
    let args = [
        "render",
        "door.kasset",
        "--motion",
        "open",
        "--at",
        "1.1",
        "--size",
        "64x64",
        "--output",
        "end.png",
        "--driver",
        "software",
    ];
    ended(&workshop.run(&args), 0);
}

/// The findings of a model checked alone, which has no error.
#[track_caller]
fn warnings_of(workshop: &Workshop, script: &str) -> Vec<Value> {
    let output = workshop.run(&["validate", script, "--json"]);
    ended(&output, 0);
    let found = document(&output);
    assert_eq!(found["models"][0]["error"], Value::Null);
    found["models"][0]["findings"].as_array().unwrap().clone()
}

/// A crate whose movement goes along a setting that its script does not read.
const STILL: &str = "\
return ka.model({
	version = 1,
	settings = { ka.length('lift', 0, { min = 0, max = 1 }) },
	motions = { ka.motion('rise', 'lift', 0, 1, { seconds = 1 }) },
	clips = 'file',
	make = function(s)
		return ka.part('crate', { ka.box(1, 1, 1) })
	end,
})
";

#[test]
fn validate_warns_of_a_movement_that_moves_nothing() {
    let workshop = Workshop::new(&[("crate.kasset", STILL), ("door.kasset", &door(true, true))]);
    let warnings = warnings_of(&workshop, "crate.kasset");
    let [warning] = &warnings[..] else {
        panic!("{warnings:?}");
    };
    assert_eq!(warning["kind"], "moves_nothing");
    let said =
        "the movement rise moves nothing that is written: no part changes its place with lift";
    assert_eq!(warning["message"], said);
    let output = workshop.run(&["validate", "crate.kasset"]);
    ended(&output, 0);
    assert!(text(&output.stdout).contains(said));
    // The words of the export.
    let (_, output) = workshop.export("crate.kasset", &[]);
    let lost = document(&output)["lost"].to_string();
    assert!(lost.contains("moves nothing that is written"), "{lost}");
    // One that moves a part says nothing.
    assert_eq!(warnings_of(&workshop, "door.kasset"), [] as [Value; 0]);
}

/// A drum in a yard, whose shape is 3 m above its origin, and that `placed` turns around itself. It
/// makes a turn, or a little of one.
fn drum(placed: &str) -> String {
    format!(
        "\
return ka.model({{
	version = 1,
	settings = {{ ka.angle('turn', 0, {{ min = 0, max = 360 }}) }},
	motions = {{
		ka.motion('spin', 'turn', 0, 360, {{ seconds = 4 }}),
		ka.motion('nudge', 'turn', 0, 10, {{ seconds = 1 }}),
	}},
	make = function(s)
		local drum = ka.part('drum', {{ ka.box(1, 0.6, 0.6):move(0, 3, 0) }})
		return ka.part('yard', {{ ka.part('post', {{ ka.box(0.1, 2, 0.1) }}), {placed} }})
	end,
}})
"
    )
}

#[test]
fn a_far_pivot_is_named_with_what_mends_it() {
    let far = drum("drum:move(0, -3, 0):turn('x', s.turn):move(0, 3, 0)");
    let mended = drum("ka.part('axle', { drum:move(0, -3, 0) }):turn('x', s.turn):move(0, 3, 0)");
    let workshop = Workshop::new(&[("far.kasset", &far), ("mended.kasset", &mended)]);
    let output = workshop.run(&["inspect", "far.kasset", "--motions", "--json"]);
    ended(&output, 0);
    let found = document(&output);
    let moments = found["motions"][0]["noted"]["moments"].as_u64().unwrap();
    assert!(moments >= 200, "{moments}");
    // The one that turns a little says nothing.
    let findings = found["findings"].as_array().unwrap();
    let [warning] = &findings[..] else {
        panic!("{findings:?}");
    };
    let said = format!(
        "the movement spin takes {moments} moments: yard/drum turns around an axis 3 m away from \
         its origin, which goes along a circle, and a clip only knows straight lines. What mends \
         it is a part around it, whose origin is on the axis, that turns in its place"
    );
    assert_eq!(warning["kind"], "far_pivot");
    assert_eq!(warning["object"], "yard/drum");
    assert_eq!(warning["message"], said.as_str());
    // The same of both commands, in the text too.
    assert_eq!(&warnings_of(&workshop, "far.kasset"), findings);
    for command in [
        &["inspect", "far.kasset", "--motions"][..],
        &["validate", "far.kasset"],
    ] {
        let output = workshop.run(command);
        ended(&output, 0);
        assert!(text(&output.stdout).contains(&said), "{command:?}");
    }
    // Without --motions nothing is noted, and nothing is known of it.
    let output = workshop.run(&["inspect", "far.kasset", "--json"]);
    assert_eq!(document(&output)["findings"], json!([]));

    // What mends it does.
    assert_eq!(warnings_of(&workshop, "mended.kasset"), [] as [Value; 0]);
    let output = workshop.run(&["inspect", "mended.kasset", "--motions", "--json"]);
    let noted = &document(&output)["motions"][0]["noted"];
    assert_eq!(noted["parts"], json!(["yard/axle"]));
    assert!(noted["moments"].as_u64().unwrap() < 20, "{noted}");
}

/// Many moments, for its turns alone: nothing is wrong with its pivot, wherever the wheel is.
#[test]
fn a_wheel_around_its_own_origin_says_nothing() {
    let wheel = "\
return ka.model({
	version = 1,
	settings = { ka.number('turns', 0, { min = 0, max = 60 }) },
	motions = { ka.motion('roll', 'turns', 0, 60, { seconds = 60 }) },
	make = function(s)
		local wheel = ka.part('wheel', { ka.box(0.05, 0.6, 0.6) }):turn('x', (s.turns % 1) * 360)
		return ka.part('cart', { ka.part('body', { ka.box(1, 0.2, 0.5) }), wheel:move(0, 3, 0) })
	end,
})
";
    let workshop = Workshop::new(&[("cart.kasset", wheel)]);
    let output = workshop.run(&["inspect", "cart.kasset", "--motions", "--json"]);
    ended(&output, 0);
    let found = document(&output);
    let moments = found["motions"][0]["noted"]["moments"].as_u64().unwrap();
    assert!(moments >= 200, "{moments}");
    assert_eq!(found["findings"], json!([]));
    assert_eq!(warnings_of(&workshop, "cart.kasset"), [] as [Value; 0]);
}
