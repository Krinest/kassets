//! The size of a model, typed on its picture or written by something else: what `kassets.toml` says
//! then, and what is seen of it.

use kassets_core::project::FILE;

use super::by_hand::of_view;
use super::line::kept;
use super::*;

/// A box of one metre that stands on the middle of its ground, as the content of a glTF: eight corners,
/// then twelve triangles.
const BOX: &str = "\
AAAAvwAAAAAAAAC/AAAAvwAAAAAAAAA/AAAAvwAAgD8AAAC/AAAAvwAAgD8AAAA/AAAAPwAAAAAAAAC/\
AAAAPwAAAAAAAAA/AAAAPwAAgD8AAAC/AAAAPwAAgD8AAAA/AAABAAMAAAADAAIABAAGAAcABAAHAAUA\
AAAEAAUAAAAFAAEAAgADAAcAAgAHAAYAAAACAAYAAAAGAAQAAQAFAAcAAQAHAAMA";

/// The width, the height and the depth of a stool, and the lengths that are read over it.
const STOOL: [f32; 3] = [0.45, 0.87, 0.4];
const AS_ITS_FILE: [&str; 3] = ["45 cm", "40 cm", "87 cm"];

pub(super) fn write_box(path: &Path, [width, height, depth]: [f32; 3]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let model = format!(
        r#"{{"asset": {{"version": "2.0"}}, "scene": 0, "scenes": [{{"nodes": [0]}}],
        "nodes": [{{"mesh": 0, "scale": [{width}, {height}, {depth}]}}],
        "meshes": [{{"primitives": [{{"attributes": {{"POSITION": 0}}, "indices": 1}}]}}],
        "accessors": [
        {{"bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3",
        "min": [-0.5, 0, -0.5], "max": [0.5, 1, 0.5]}},
        {{"bufferView": 1, "componentType": 5123, "count": 36, "type": "SCALAR"}}],
        "bufferViews": [{{"buffer": 0, "byteLength": 96}},
        {{"buffer": 0, "byteOffset": 96, "byteLength": 72}}],
        "buffers": [{{"byteLength": 168, "uri": "data:application/octet-stream;base64,{BOX}"}}]}}"#
    );
    fs::write(path, model).unwrap();
}

/// A window on a stool, with its sizes. `rules` is what the project says before.
fn stool(name: &str, rules: Option<&str>, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("opened");
    write_box(&folder.join(name), STOOL);
    if let Some(rules) = rules {
        fs::write(folder.join(FILE), rules).unwrap();
    }
    let mut bench = Bench::starts(home, &folder, cx);
    bench.shows_sizes();
    (bench, folder)
}

impl Bench {
    /// The three lines are long enough to be read, and nothing is over them.
    pub(super) fn shows_sizes(&mut self) {
        let whole = size(px(1600.0), px(1000.0));
        self.cx.simulate_resize(whole);
        self.library.update(&mut self.cx, |library, cx| {
            library
                .view
                .update(cx, |view, cx| view.turn_panel(false, cx));
        });
        self.settle();
        self.press("s");
    }

    /// What is read over the picture: the width, the depth, the height, then what is beside.
    pub(super) fn numbers(&self) -> Vec<String> {
        self.library
            .read_with(&self.cx, |library, cx| library.view.read(cx).said.clone())
    }

    pub(super) fn reads(&self, sides: [&str; 3]) {
        assert_eq!(self.numbers()[..3], sides.map(str::to_owned));
    }

    /// A number of the picture becomes a field, where this is typed.
    fn types_side(&mut self, side: &str, text: &str) {
        self.click(side);
        assert!(self.is_typed(), "{side} is not a field");
        self.write(text);
    }

    /// The same, kept. The model is there, read again.
    pub(super) fn corrects(&mut self, side: &str, text: &str) {
        let before = self.reading();
        self.types_side(side, text);
        self.press("enter");
        self.wait_for_another(before);
        assert!(!self.is_typed());
    }

    /// Something else writes in the project. The model is there, read again, and nothing moved yet.
    pub(super) fn project_says(&mut self, folder: &Path, text: &str) {
        let before = self.reading();
        fs::write(folder.join(FILE), text).unwrap();
        self.rules_change();
        self.wait("the other size", |bench| bench.reading() != before);
    }

    pub(super) fn has_said(&self, said: &str) {
        let toasts = self.toasts();
        assert!(toasts.iter().any(|toast| toast == said), "{toasts:?}");
    }
}

#[gpui_kit::test]
fn the_length_typed_is_the_one_of_the_model(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool("stool.gltf", None, cx);
    bench.reads(AS_ITS_FILE);
    let line = |factor: &str| Some(format!("[scale]\n\"stool.gltf\" = {factor}\n"));

    // The two others follow, and nothing else does until Enter.
    bench.types_side("size-height", "77");
    bench.reads(["39.8 cm", "35.4 cm", "87 cm"]);
    assert_eq!(kept(&folder), None);
    let before = bench.reading();
    bench.press("enter");
    bench.wait_for_another(before);
    assert_eq!(kept(&folder), line("0.885"));
    bench.reads(["39.8 cm", "35.4 cm", "77 cm"]);
    bench.has_said("stool is 77 cm high | Written in kassets.toml");

    // From what the file says, never from the size it has: nothing is multiplied.
    bench.corrects("size-height", "1.74 m");
    assert_eq!(kept(&folder), line("2"));
    bench.reads(["90 cm", "80 cm", "1.74 m"]);
    // In the unit that was read, and with a comma too.
    bench.corrects("size-height", "0,87");
    assert_eq!(kept(&folder), None);
    bench.reads(AS_ITS_FILE);
    bench.corrects("size-width", "900 mm");
    assert_eq!(kept(&folder), line("2"));

    // What is left without Enter changes nothing, and Tab goes to the next side.
    let before = content(&folder);
    bench.types_side("size-width", "10");
    bench.press("tab");
    assert!(bench.is_typed());
    bench.write("0");
    for refused in ["0", "-3", "a lot", "infinity", "1000000 m"] {
        bench.press("ctrl-a");
        bench.write(refused);
        bench.press("enter");
        assert!(bench.is_typed(), "{refused}");
        assert!(bench.sees("size-depth-refused"), "{refused}");
    }
    bench.press("shift-tab");
    bench.write("12");
    bench.press("escape");
    assert!(!bench.is_typed());
    bench.reads(["90 cm", "80 cm", "1.74 m"]);
    assert_eq!(content(&folder), before);
    // The keys are those of the view again.
    bench.press("s");
    assert!(bench.numbers().is_empty());
}

#[gpui_kit::test]
fn the_size_is_said_where_its_card_is_before_the_judgement(cx: &mut TestAppContext) {
    let line = |factor: &str| format!("[scale]\n\"stool.gltf\" = {factor}\n");
    let (mut bench, folder) = stool("stool.gltf", Some(&line("0.01")), cx);
    bench.wait("what is judged", |bench| {
        of_view(bench, |view| {
            view.shown().is_some_and(|it| !it.waits_for_facts())
        })
    });
    bench.settle();
    assert!(bench.sees("size-strange"));
    let known = of_view(&bench, ModelView::to_know);
    bench.holds_judgement(true);
    bench.project_says(&folder, &line("1"));
    bench.settle();
    assert!(!bench.sees("size-strange"));
    assert_eq!(of_view(&bench, ModelView::to_know), known - 1);

    // Both come back together too.
    bench.project_says(&folder, &line("0.005"));
    bench.settle();
    assert!(bench.sees("size-strange"));
    assert_eq!(of_view(&bench, ModelView::to_know), known);
}

#[gpui_kit::test]
fn a_correction_is_undone(cx: &mut TestAppContext) {
    let first = "# mine\n[scale]\n\"lamp.glb\" = 3 # inches\n\n[later]\nkey = 1\n";
    let (mut bench, folder) = stool("stool.gltf", Some(first), cx);
    bench.corrects("size-height", "174");
    let second = kept(&folder).unwrap();
    assert!(second.contains("\"stool.gltf\" = 2\n") && second.contains("= 3 # inches\n"));
    bench.corrects("size-height", "87 cm");
    assert_eq!(kept(&folder).as_deref(), Some(first));

    // One after the other, the last one first.
    for (text, sides) in [
        (second.as_str(), ["90 cm", "80 cm", "1.74 m"]),
        (first, AS_ITS_FILE),
    ] {
        let before = bench.reading();
        bench.press("ctrl-z");
        bench.wait_for_another(before);
        assert_eq!(kept(&folder).as_deref(), Some(text));
        bench.reads(sides);
    }
    bench.has_said("stool is as its file | Written in kassets.toml");

    // What something else has written since stays.
    bench.corrects("size-height", "174");
    let other = first.replace("[scale]\n", "[scale]\n\"stool.gltf\" = 4\n");
    bench.project_says(&folder, &other);
    bench.settle();
    bench.press("ctrl-z");
    assert_eq!(kept(&folder), Some(other));
    bench.has_said("Nothing was undone | It was changed elsewhere since.");
    bench.reads(["1.8 m", "1.6 m", "3.48 m"]);
}

#[gpui_kit::test]
fn a_correction_is_taken_back(cx: &mut TestAppContext) {
    let folders = "[scale]\n\"seats/\" = 2\n";
    let (mut bench, folder) = stool("seats/stool.gltf", Some(folders), cx);
    bench.reads(["90 cm", "80 cm", "1.74 m"]);
    assert_eq!(bench.label("size-pill"), "Size corrected ×2, by seats/");

    // Of a folder, only this model is given back: the others stay as they are.
    let before = bench.reading();
    bench.click("size-pill");
    bench.click("size-as-file");
    bench.wait_for_another(before);
    let text = kept(&folder).unwrap();
    assert!(text.contains("\"seats/\" = 2\n"), "{text}");
    assert!(text.contains("\"seats/stool.gltf\" = 1\n"), "{text}");
    bench.reads(AS_ITS_FILE);
    assert!(!bench.sees("size-pill"));

    // What it has of its own is taken away in its field: the folder counts again.
    let before = bench.reading();
    bench.click("size-height");
    bench.click("size-height-clear");
    bench.wait_for_another(before);
    assert_eq!(kept(&folder).as_deref(), Some(folders));
    bench.reads(["90 cm", "80 cm", "1.74 m"]);

    // One of its own that is given back leaves no line when no folder says otherwise.
    bench.project_says(&folder, "[scale]\n\"seats/stool.gltf\" = 0.885\n");
    bench.settle();
    assert_eq!(bench.label("size-pill"), "Size corrected ×0.89");
    let before = bench.reading();
    bench.click("size-pill");
    bench.click("size-as-file");
    bench.wait_for_another(before);
    assert_eq!(kept(&folder), None);
    bench.reads(AS_ITS_FILE);
}

#[gpui_kit::test]
fn a_refused_write_restores_the_size(cx: &mut TestAppContext) {
    let wrong = "[scale]\n\"stool.gltf\" = \"large\"\n";
    let (mut bench, folder) = stool("stool.gltf", Some(wrong), cx);
    bench.reads(AS_ITS_FILE);
    let (reading, looks) = (bench.reading(), bench.looks());
    bench.types_side("size-height", "77");
    bench.press("enter");
    assert_eq!(kept(&folder).as_deref(), Some(wrong));
    bench.reads(AS_ITS_FILE);
    assert_eq!((bench.reading(), bench.looks()), (reading, looks));
    let toasts = bench.toasts();
    let is_said = toasts.iter().any(|toast| {
        toast.starts_with("The size of the model was not changed | ") && toast.contains("line 2")
    });
    assert!(is_said, "{toasts:?}");
}

#[gpui_kit::test]
fn eye_level_follows_a_correction(cx: &mut TestAppContext) {
    let (mut bench, _) = stool("stool.gltf", None, cx);
    bench.press("e");
    let (before, reading) = (bench.looks().0, bench.reading());
    bench.types_side("size-height", "174");
    bench.tap("enter");
    bench.pass(16);
    // At once: its file is not read again yet.
    assert_eq!(bench.reading(), reading);
    bench.reads(["90 cm", "80 cm", "1.74 m"]);
    let is_same = |bench: &Bench| {
        let after = bench.looks().0;
        assert!(after.eye().distance(before.eye()) < 1e-3, "{after:?}");
        assert!((after.target.y - 0.87).abs() < 1e-4, "{after:?}");
    };
    is_same(&bench);
    bench.wait_for_another(reading);
    is_same(&bench);
    bench.reads(["90 cm", "80 cm", "1.74 m"]);
}

#[gpui_kit::test]
fn the_model_stays_in_the_picture_while_it_shrinks(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool("stool.gltf", None, cx);
    bench.calm(false);
    // Then it grows, until it is larger than who stands beside it.
    for (factor, first, expected) in [(0.6, 0.87, 0.522), (3.0, 0.522, 2.61)] {
        bench.project_says(&folder, &format!("[scale]\n\"stool.gltf\" = {factor}\n"));
        let mut seen = Vec::new();
        for _ in 0..90 {
            bench.pass(16);
            // The height, which is the longest of its sides.
            let numbers = bench.numbers();
            let numbers = numbers.iter().filter(|text| text.as_str() != "1.75 m");
            let metres = numbers.map(|text| {
                let (number, unit) = text.split_once(' ').unwrap();
                let number: f32 = number.parse().unwrap();
                if unit == "cm" { number / 100.0 } else { number }
            });
            let high = metres.fold(0.0, f32::max);
            seen.push(high);
            bench.library.read_with(&bench.cx, |library, cx| {
                let view = library.view.read(cx);
                let (camera, across) = view.pose.seen(cx.background_executor().now());
                let picture = view.picture().size;
                let half = [picture.width / picture.height / 2.0, 0.5];
                let [right, up, back] = camera.axes();
                let far = 2.0 * (camera.field_of_view.to_radians() / 2.0).tan();
                for corner in 0..8 {
                    let [x, y, z] = [0, 1, 2].map(|axis| (corner >> axis & 1) as f32);
                    let size = Vec3::from_array(STOOL) * (high / STOOL[1]);
                    let place = Vec3::new(x - 0.5, y, z - 0.5) * size - camera.eye();
                    let depth = -place.dot(back) * far;
                    let at = [place.dot(right) / depth + across, place.dot(up) / depth];
                    // The number is only right to a millimetre.
                    let is_in = (0..2).all(|axis| at[axis].abs() <= half[axis] + 0.004);
                    assert!(is_in, "{factor}, {high} m: {at:?}");
                }
            });
        }
        let last: f32 = *seen.last().unwrap();
        assert!((last - expected).abs() < 1e-3, "{seen:?}");
        // It goes there, and is not there at once.
        let [low, top] = [last.min(first), last.max(first)].map(|it| (it * 1e3).round());
        let between = seen.iter().map(|high| (high * 1e3).round());
        let between = between.filter(|high| *high > low && *high < top);
        assert!(between.count() > 5, "{seen:?}");
    }
}

#[gpui_kit::test]
fn a_tab_follows_a_correction(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool("stool.gltf", None, cx);
    bench.press("s");
    bench.press("enter");
    for key in ["right", "+"] {
        bench.press(key);
    }
    assert_eq!(bench.named(), None);
    let before = bench.looks().0;
    bench.press("ctrl-pageup");
    let library = bench.looks().0.distance;
    bench.project_says(&folder, "[scale]\n\"stool.gltf\" = 100\n");
    // Before that, the tab would be shown at its size of before, and grow under the eyes.
    bench.wait("the size", |bench| {
        bench.looks().0.distance > library * 50.0
    });
    bench.settle();
    // As it was left, for a model of another size: the lengths of a camera are in metres.
    bench.press("ctrl-pagedown");
    // The camera of the library is still on a view that was chosen.
    bench.wait("the tab", |bench| bench.named().is_none());
    bench.settle();
    let after = bench.looks().0;
    let larger = after.distance / before.distance;
    assert!((larger - 100.0).abs() < 1e-2, "{larger}");
    assert!(after.target.distance(before.target * 100.0) < 1e-2);
    assert_eq!((after.yaw, after.pitch), (before.yaw, before.pitch));
}

#[gpui_kit::test]
fn a_script_says_its_own_size(cx: &mut TestAppContext) {
    let text = "return ka.model({ version = 1, make = function()\n\
                return ka.part('stool', { ka.box(0.45, 0.87, 0.4) })\nend })\n";
    let (mut bench, folder) = super::scripts::trusted(&[("stool.kasset", text)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.press("s");
    bench.click("size-height");
    assert!(!bench.is_typed());
    assert!(!bench.sees("size-height-field") && !bench.sees("size-pill"));
    assert_eq!(kept(&folder), None);
}
