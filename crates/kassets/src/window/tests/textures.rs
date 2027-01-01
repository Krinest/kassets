//! The textures of a folder: pointed at, chosen, taken from elsewhere, and the length of their
//! pattern. They are read by threads of the renderer: a test asks for their answers itself.

use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::Instant;

use kassets_core::Role;
use kassets_core::changes::{Setting, Target, Worn};
use kassets_core::project;
use kassets_render::{Filter, Thumbnails};
use tempfile::TempDir;

use super::super::pictures::Pictures;
use super::super::trials::{History, Way};
use super::super::view::Trouble;
use super::parts::*;
use super::*;

pub const RED: [u8; 3] = [200, 30, 30];
pub const GREEN: [u8; 3] = [30, 200, 30];
const BLUE: [u8; 3] = [30, 30, 200];

/// A picture whose columns have these colours.
fn paint(path: &Path, columns: &[[u8; 3]]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let (width, height) = (columns.len() as u32, 4);
    let mut picture = png::Encoder::new(File::create(path).unwrap(), width, height);
    picture.set_color(png::ColorType::Rgb);
    let mut picture = picture.write_header().unwrap();
    let pixels = columns.concat().repeat(height as usize);
    picture.write_image_data(&pixels).unwrap();
}

/// A folder with these textures of one colour.
pub fn folder_of(textures: &[(&str, [u8; 3])]) -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    for (name, colour) in textures {
        paint(&folder.path().join(name), &[*colour; 4]);
    }
    folder
}

pub type Opened = (Screen, Entity<ModelView>, VisualTestContext);

/// The boxes in a window as high as a real one, in this folder. The wood of the left one is chosen,
/// and the pointer is on its controls: nothing is outlined.
pub fn open_in(folder: &TempDir, cx: &mut TestAppContext) -> Opened {
    let (screen, view, mut cx) = open_boxes(cx);
    let folder = Folder::open(folder.path()).unwrap();
    view.update(&mut cx, |view, _| view.open_folder(&folder));
    click_at(ON_LEFT, Modifiers::none(), &mut cx);
    assert_eq!(chosen(&view, &cx), [LEFT_WOOD]);
    cx.simulate_resize(around(2200.0, 700.0));
    settle(&mut cx);
    hover("part-metal-track", &mut cx);
    (screen, view, cx)
}

pub fn hover(id: &str, cx: &mut VisualTestContext) {
    let id = gpui_kit::SharedString::from(id.to_owned());
    cx.update(|window, cx| window.hover(id, cx));
    settle(cx);
}

fn click(id: &str, cx: &mut VisualTestContext) {
    let id = gpui_kit::SharedString::from(id.to_owned());
    cx.update(|window, cx| window.click(id, cx));
    settle(cx);
}

/// Gives the window what the threads have read, until nothing is waited for.
pub fn dressed(view: &Entity<ModelView>, cx: &mut VisualTestContext) {
    let start = Instant::now();
    loop {
        view.update(cx, |view, cx| view.woken(cx));
        settle(cx);
        if !view.read_with(cx, |view, _| view.card().unwrap().is_waiting()) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "it is not read");
        thread::sleep(Duration::from_millis(5));
    }
}

/// A plate of 1 m that stands, `plate.gltf`, with a texture of four pixels by four.
pub(super) fn plate_in(folder: &Path) -> PathBuf {
    let floats = |all: &[f32]| -> Vec<u8> { all.iter().flat_map(|it| it.to_le_bytes()).collect() };
    let mut bytes = floats(&[0., 0., 0., 1., 0., 0., 1., 1., 0., 0., 1., 0.]);
    bytes.extend(floats(&[0., 0., 1., 0., 0., 1., 0., 0., 1., 0., 0., 1.]));
    bytes.extend(floats(&[0., 1., 1., 1., 1., 0., 0., 0.]));
    bytes.extend(
        [0_u16, 1, 2, 0, 2, 3]
            .iter()
            .flat_map(|at| at.to_le_bytes()),
    );
    let model = serde_json::json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"name": "plate", "mesh": 0}],
        "meshes": [{"primitives": [{
            "attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2},
            "indices": 3, "material": 0,
        }]}],
        "materials": [{"name": "tiles", "pbrMetallicRoughness": {
            "baseColorTexture": {"index": 0}, "metallicFactor": 0.0,
        }}],
        "textures": [{"source": 0}],
        "images": [{"uri": "tiles.png"}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3",
             "min": [0.0, 0.0, 0.0], "max": [1.0, 1.0, 0.0]},
            {"bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC3"},
            {"bufferView": 2, "componentType": 5126, "count": 4, "type": "VEC2"},
            {"bufferView": 3, "componentType": 5123, "count": 6, "type": "SCALAR"},
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 48},
            {"buffer": 0, "byteOffset": 48, "byteLength": 48},
            {"buffer": 0, "byteOffset": 96, "byteLength": 32},
            {"buffer": 0, "byteOffset": 128, "byteLength": 12},
        ],
        "buffers": [{"uri": "plate.bin", "byteLength": bytes.len()}],
    });
    paint(&folder.join("tiles.png"), &[RED, GREEN, BLUE, RED]);
    fs::write(folder.join("plate.bin"), bytes).unwrap();
    let path = folder.join("plate.gltf");
    fs::write(&path, model.to_string()).unwrap();
    path
}

#[gpui_kit::test]
fn the_window_and_the_command_line_have_the_same_pixels(cx: &mut TestAppContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let (home, made) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let model = plate_in(home.path());
    let folder = Folder::open(home.path()).unwrap();
    let limits = Limits::default();
    let reading = read_model(&folder, &model, &limits).unwrap();
    let (screen, view, mut cx) = open_on(Prepared::new(&folder, &reading.model, &limits), cx);
    for _ in 0..4 {
        cx.simulate_keystrokes("+");
    }
    settle(&mut cx);
    let camera = state(&view, &cx).0;
    let camera = serde_json::json!({
        "target": camera.target.to_array(),
        "yaw": camera.yaw,
        "pitch": camera.pitch,
        "distance": camera.distance,
        "field_of_view": camera.field_of_view,
    });
    let camera = camera.to_string();
    let output = made.path().join("plate.png");
    let command = |more: &[&str]| {
        let words = [&["--size", "400x300", "--camera", &camera], more].concat();
        rendered(&model, &output, &words)
    };

    // The project says nothing: both are smooth.
    let smooth = screen.picture();
    assert_eq!(difference(&command(&[]), &smooth), 0.0);
    assert_eq!(
        difference(&command(&["--textures", "smooth"]), &smooth),
        0.0
    );

    // Tried in the window.
    cx.simulate_keystrokes("i");
    settle(&mut cx);
    let sharp = screen.picture();
    assert_eq!(difference(&command(&["--textures", "sharp"]), &sharp), 0.0);
    let share = difference(&smooth, &sharp);
    assert!(share > 0.1, "only {share} of the picture changes");
    cx.simulate_keystrokes("i");
    settle(&mut cx);
    assert_eq!(difference(&screen.picture(), &smooth), 0.0);

    // Said by the project.
    let (said, _) = project::keep_textures(&folder, Filter::Sharp).unwrap();
    view.update(&mut cx, |view, cx| {
        view.pixels_follow(said.after.unwrap(), cx);
    });
    settle(&mut cx);
    assert_eq!(difference(&screen.picture(), &sharp), 0.0);
    assert_eq!(difference(&command(&[]), &sharp), 0.0);
}

fn history(view: &Entity<ModelView>, cx: &VisualTestContext) -> History {
    view.read_with(cx, |view, _| view.trials.history())
}

fn tiles(view: &Entity<ModelView>, cx: &VisualTestContext) -> Vec<String> {
    view.read_with(cx, |view, _| view.textures_there())
}

/// The texture that the wood of the left box was given.
fn worn(view: &Entity<ModelView>, cx: &VisualTestContext) -> Option<Worn> {
    let left = Target::MaterialOf {
        object: "frame/left".into(),
        material: "Wood".into(),
    };
    let changes = view.read_with(cx, |view, _| view.trials.changes());
    let like = Setting::Texture(kassets_core::changes::Said::AsOpened);
    match changes.get(&left).like(&like) {
        Some(Setting::Texture(said)) => said.value(),
        _ => None,
    }
}

pub fn label(id: &'static str, cx: &mut VisualTestContext) -> String {
    let label = |window: &mut Window| window.find(id).label().map(str::to_owned);
    cx.update(|window, _| label(window)).unwrap_or_default()
}

#[gpui_kit::test]
fn a_texture_is_worn_while_it_is_pointed_at(cx: &mut TestAppContext) {
    let folder = folder_of(&[("blue.png", BLUE), ("red.png", RED)]);
    let (screen, view, mut cx) = open_in(&folder, cx);
    let before = screen.picture();
    press("t", &mut cx);
    let all = ["texture-as-opened", "texture-blue.png", "texture-red.png"];
    assert_eq!(tiles(&view, &cx), all);
    let nothing = History::default();

    // By the pointer: it goes away with it.
    hover("texture-red.png", &mut cx);
    dressed(&view, &mut cx);
    let red = screen.picture();
    assert!(difference(&before, &red) > 0.02);
    assert_eq!(history(&view, &cx), nothing);
    hover("textures-back", &mut cx);
    dressed(&view, &mut cx);
    assert_eq!(difference(&before, &screen.picture()), 0.0);
    assert_eq!((worn(&view, &cx), history(&view, &cx)), (None, nothing));

    // By the arrows, then Escape: the list and its controls are there again.
    press("up", &mut cx);
    press("right", &mut cx);
    dressed(&view, &mut cx);
    let blue = screen.picture();
    assert!(difference(&before, &blue) > 0.02 && difference(&red, &blue) > 0.02);
    assert_eq!(history(&view, &cx), nothing);
    press("escape", &mut cx);
    dressed(&view, &mut cx);
    assert!(!has("texture-page", &mut cx) && has("part-metal-track", &mut cx));
    assert_eq!(difference(&before, &screen.picture()), 0.0);
    assert_eq!((worn(&view, &cx), history(&view, &cx)), (None, nothing));
    assert_eq!(chosen(&view, &cx), [LEFT_WOOD]);

    // A click keeps it, in one step, whatever was pointed at on the way.
    press("t", &mut cx);
    hover("texture-blue.png", &mut cx);
    click("texture-red.png", &mut cx);
    dressed(&view, &mut cx);
    hover("textures-back", &mut cx);
    assert_eq!(difference(&red, &screen.picture()), 0.0);
    assert!(worn(&view, &cx).is_some() && has("texture-page", &mut cx));
    let is_undone = view.update(&mut cx, |view, cx| {
        cx.notify();
        view.trials.travel(Way::Undo).is_some()
    });
    dressed(&view, &mut cx);
    assert!(is_undone && !history(&view, &cx).can_undo);
    assert_eq!(difference(&before, &screen.picture()), 0.0);

    // Enter takes what the keys are on, and goes back.
    press("up", &mut cx);
    press("right", &mut cx);
    press("enter", &mut cx);
    dressed(&view, &mut cx);
    assert!(!has("texture-page", &mut cx) && worn(&view, &cx).is_some());
    assert_eq!(label("part-texture", &mut cx), "Texture: blue, colour");
}

#[gpui_kit::test]
fn another_choice_gives_back_what_is_pointed_at(cx: &mut TestAppContext) {
    let folder = folder_of(&[("red.png", RED)]);
    let (screen, view, mut cx) = open_in(&folder, cx);
    let before = screen.picture();
    press("t", &mut cx);
    hover("texture-red.png", &mut cx);
    dressed(&view, &mut cx);
    assert!(difference(&before, &screen.picture()) > 0.02);
    view.update(&mut cx, |view, cx| {
        view.parts.clear();
        cx.notify();
    });
    dressed(&view, &mut cx);
    assert!(!has("texture-page", &mut cx));
    assert_eq!(difference(&before, &screen.picture()), 0.0);
    assert_eq!(history(&view, &cx), History::default());
}

#[gpui_kit::test]
fn the_files_that_go_together_come_together(cx: &mut TestAppContext) {
    let folder = folder_of(&[
        ("walls/oak_basecolor.png", RED),
        ("walls/oak_normal.png", [128, 128, 255]),
        ("walls/oak_roughness.png", [90; 3]),
        // Alone, it is not a colour.
        ("walls/stone_normal.png", [128, 128, 255]),
    ]);
    let (_, view, mut cx) = open_in(&folder, cx);
    assert_eq!(label("part-texture", &mut cx), "Texture: No texture");
    press("t", &mut cx);
    let oak = "texture-walls/oak_basecolor.png";
    assert_eq!(tiles(&view, &cx), ["texture-as-opened", oak]);
    click(oak, &mut cx);
    dressed(&view, &mut cx);
    press("escape", &mut cx);

    let files = worn(&view, &cx).expect("it is worn");
    let roles: Vec<Role> = files.files().keys().copied().collect();
    assert_eq!(roles, [Role::Colour, Role::Normal, Role::Roughness]);
    let said = "Texture: oak, colour, normal, roughness";
    assert_eq!(label("part-texture", &mut cx), said);
    // The roughness is now the one of a picture. The metal is still a number.
    let values = view.read_with(&cx, |view, _| {
        view.trials.values(&view.parts.pieces(), None)
    });
    let values = values.unwrap();
    assert_eq!(
        (values.roughness.word, values.metallic.word),
        (Some("texture"), None)
    );
    // All of it came in one step.
    view.update(&mut cx, |view, _| view.trials.travel(Way::Undo));
    assert_eq!(worn(&view, &cx), None);
    assert!(!history(&view, &cx).can_undo);
}

#[gpui_kit::test]
fn a_pattern_of_a_metre_is_a_metre_long(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let columns = [[RED; 32], [GREEN; 32], [BLUE; 32]].concat();
    paint(&folder.path().join("bands.png"), &columns);
    let (screen, view, mut cx) = open_in(&folder, cx);
    assert!(!has("part-pattern-track", &mut cx));
    press("t", &mut cx);
    click("texture-bands.png", &mut cx);
    dressed(&view, &mut cx);
    press("escape", &mut cx);

    for (typed, length) in [("1", 1.0), ("0.5 m", 0.5)] {
        click("part-pattern-value", &mut cx);
        cx.update(|window, cx| window.input(typed, cx));
        press("enter", &mut cx);
        dressed(&view, &mut cx);
        let picture = screen.picture();

        // Along the middle of the front of the box, which is a metre wide.
        let now = cx.executor().now();
        let (camera, aside) = view.read_with(&cx, |view, _| view.pose.seen(now));
        assert_eq!(aside, 0.0, "the panel leaves it whole");
        let [right, _, back] = camera.axes();
        let half = (camera.field_of_view.to_radians() / 2.0).tan();
        let scale = picture.height as f32 / 2.0 / half;
        let place = |x: f32| {
            let from = Vec3::new(x, 0.0, 0.5) - camera.eye();
            picture.width as f32 / 2.0 + from.dot(right) * scale / -from.dot(back)
        };
        let (first, last) = (place(-1.23) as usize, place(-0.27) as usize);
        let line = (picture.height / 2 * picture.width) as usize;
        let pixels = picture.rgba.as_chunks::<4>().0;
        let band = |x: usize| (0..3).max_by_key(|at| pixels[line + x][*at]).unwrap();
        let edges: Vec<usize> = (first + 1..last)
            .filter(|x| band(*x) != band(*x - 1))
            .collect();
        let metre = place(-0.25) - place(-1.25);
        assert!(edges.len() >= 2, "{typed}: {edges:?}");
        for (one, next) in edges.iter().zip(&edges[1..]) {
            let band = (next - one) as f32 / metre;
            assert!((band * 3.0 - length).abs() < 0.06, "{typed}: {edges:?}");
        }
    }
    // Delete gives back what the model says.
    press("delete", &mut cx);
    let values = view.read_with(&cx, |view, _| {
        view.trials.values(&view.parts.pieces(), None)
    });
    let pattern = values.unwrap().pattern.expect("it wears a texture");
    assert_eq!(
        (pattern.word, pattern.is_changed),
        (Some("as opened"), false)
    );
}

#[gpui_kit::test]
fn a_texture_from_elsewhere_is_worn(cx: &mut TestAppContext) {
    let folder = folder_of(&[("red.png", RED)]);
    let away = folder_of(&[
        ("felt_color.png", BLUE),
        ("felt_normal.png", [128, 128, 255]),
    ]);
    let file = fs::canonicalize(away.path())
        .unwrap()
        .join("felt_color.png");
    let (screen, view, mut cx) = open_in(&folder, cx);
    let before = screen.picture();
    let take = |file: PathBuf, cx: &mut VisualTestContext| {
        view.update(cx, |view, cx| view.take_elsewhere(file, cx));
        dressed(&view, cx);
    };
    press("t", &mut cx);
    take(file.clone(), &mut cx);
    assert!(difference(&before, &screen.picture()) > 0.02);
    let felt = worn(&view, &cx).expect("it is worn");
    let files: Vec<_> = felt.files().iter().collect();
    assert!(files.iter().all(|(_, file)| file.is_elsewhere()));
    let roles: Vec<Role> = files.iter().map(|(role, _)| **role).collect();
    assert_eq!(roles, [Role::Colour, Role::Normal]);
    // It is offered from now on, before those of the folder.
    let key = format!("texture-{}", file.display());
    let all = ["texture-as-opened", &key, "texture-red.png"];
    assert_eq!(tiles(&view, &cx), all);

    // One of the folder is one of the folder, wherever it was chosen.
    take(folder.path().join("red.png"), &mut cx);
    let red = worn(&view, &cx).unwrap();
    assert!(red.files().values().all(|file| !file.is_elsewhere()));
    assert_eq!(tiles(&view, &cx).len(), 3);

    // What is no picture is said, and changes nothing.
    let said: Rc<RefCell<Vec<String>>> = Rc::default();
    let told = said.clone();
    cx.update(|_, cx| {
        let hear = move |_: Entity<ModelView>, trouble: &Trouble, _: &mut gpui_kit::App| {
            told.borrow_mut().push(trouble.title.to_string());
        };
        cx.subscribe(&view, hear).detach();
    });
    let note = away.path().join("note.txt");
    fs::write(&note, "a note").unwrap();
    take(note, &mut cx);
    assert_eq!(*said.borrow(), ["note.txt is not a texture"]);
    assert_eq!(worn(&view, &cx), Some(red));
}

#[gpui_kit::test]
fn a_texture_that_cannot_be_read_is_said_once(cx: &mut TestAppContext) {
    let folder = folder_of(&[("red.png", RED)]);
    fs::write(folder.path().join("broken.png"), "not a picture").unwrap();
    let (screen, view, mut cx) = open_in(&folder, cx);
    let before = screen.picture();
    let said: Rc<RefCell<Vec<String>>> = Rc::default();
    let told = said.clone();
    cx.update(|_, cx| {
        let hear = move |_: Entity<ModelView>, trouble: &Trouble, _: &mut gpui_kit::App| {
            told.borrow_mut().push(trouble.title.to_string());
        };
        cx.subscribe(&view, hear).detach();
    });
    press("t", &mut cx);
    for _ in 0..2 {
        hover("texture-broken.png", &mut cx);
        dressed(&view, &mut cx);
        assert_eq!(difference(&before, &screen.picture()), 0.0);
        hover("texture-red.png", &mut cx);
        dressed(&view, &mut cx);
        assert!(difference(&before, &screen.picture()) > 0.02);
    }
    assert_eq!(*said.borrow(), ["broken.png cannot be worn"]);
}

#[gpui_kit::test]
fn a_folder_of_five_thousand_textures_stops_nothing(cx: &mut TestAppContext) {
    let folder = folder_of(&[("00/t_00.png", RED)]);
    let one = fs::read(folder.path().join("00/t_00.png")).unwrap();
    for at in 1..5_000 {
        let within = folder.path().join(format!("{:02}", at / 100));
        fs::create_dir_all(&within).unwrap();
        fs::write(within.join(format!("t_{:02}.png", at % 100)), &one).unwrap();
    }
    let (screen, view, mut cx) = open_in(&folder, cx);
    let thumbnails = Thumbnails::of_textures(None, Limits::default(), || {}).unwrap();
    let pictures = Pictures::new(thumbnails, screen.current());
    let opened = Folder::open(folder.path()).unwrap();
    view.update(&mut cx, |view, _| {
        view.read_with(Arc::new(|| {}), Some(pictures));
        view.open_folder(&opened);
    });
    press("t", &mut cx);
    assert_eq!(tiles(&view, &cx).len(), 5_001);
    // Only those in sight, and a line or two around them.
    let asked = view.read_with(&cx, |view, _| view.textures_asked());
    assert!((3..40).contains(&asked), "{asked} pictures");

    // Those that are only gone over are not read: the last one is.
    let counts = |cx: &VisualTestContext| view.read_with(cx, |view, _| view.card().unwrap().counts);
    let [sent, put] = counts(&cx);
    for _ in 0..50 {
        cx.simulate_keystrokes("right");
    }
    dressed(&view, &mut cx);
    assert_eq!(counts(&cx), [sent, put + 1]);
    press("enter", &mut cx);
    let last = worn(&view, &cx).unwrap();
    let last = last.files()[&Role::Colour].path().to_owned();
    assert_eq!(last, "00/t_49.png");

    // One of them is found by its folder and its name.
    press("t", &mut cx);
    cx.update(|window, cx| window.input("37 t_42", cx));
    settle(&mut cx);
    assert_eq!(tiles(&view, &cx), ["texture-37/t_42.png"]);
}
