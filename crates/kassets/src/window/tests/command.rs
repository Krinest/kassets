//! The command of what is seen: the line that is copied is read by the parser of `ka render`, and draws
//! the pixels of the window.

use super::parts::{boxes, open_these};
use super::textures::plate_in;
use super::*;

/// The line that the window copies now.
fn copied(view: &Entity<ModelView>, cx: &mut VisualTestContext) -> String {
    let command = cx.update(|window, cx| view.read(cx).picture_command(window, cx));
    command.expect("a model is in the picture").0
}

/// What the line draws, once it is pasted in a terminal that is in `folder`.
fn drawn(line: &str, folder: &Path, output: &Path) -> Picture {
    let words = words_of(line);
    assert_eq!(words[..2], ["ka", "render"], "{line}");
    let mut options = words[3..].to_vec();
    // It goes out of the project: here, where the test looks.
    let at = options.iter().position(|it| it == "--output").unwrap();
    let asked: Vec<String> = options.drain(at..at + 3).collect();
    assert_eq!(asked[1..], [in_temp("plate.png"), "--force".to_owned()]);
    if let Some(at) = options.iter().position(|it| it == "--folder") {
        options[at + 1] = folder.join(&options[at + 1]).display().to_string();
    }
    let options: Vec<&str> = options.iter().map(String::as_str).collect();
    rendered(&folder.join(&words[2]), output, &options)
}

/// Where the line writes a picture of this name.
fn in_temp(name: &str) -> String {
    std::env::temp_dir().join(name).display().to_string()
}

/// The value given to an option of the line.
fn value_of<'a>(words: &'a [String], option: &str) -> Option<&'a str> {
    let at = words.iter().position(|it| it == option)?;
    Some(words[at + 1].as_str())
}

/// The camera that `--camera` gives.
fn camera_of(words: &[String]) -> Option<Camera> {
    let values: render::CameraValues = serde_json::from_str(value_of(words, "--camera")?).unwrap();
    Some(values.into())
}

fn drag(cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(at(100.0, 75.0), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at(130.0, 90.0), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at(130.0, 90.0), MouseButton::Left, Modifiers::none());
    settle(cx);
}

#[gpui_kit::test]
fn the_copied_command_draws_the_pixels_of_the_window(cx: &mut TestAppContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let (home, made) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let file = plate_in(home.path());
    let folder = Folder::open(home.path()).unwrap();
    let limits = Limits::default();
    let reading = read_model(&folder, &file, &limits).unwrap();
    let model = Model {
        file: "plate.gltf".into(),
        ..named(Prepared::new(&folder, &reading.model, &limits))
    };
    let (screen, view, mut cx) = open_model(model, 1, cx);
    let output = made.path().join("plate.png");
    let same = |cx: &mut VisualTestContext| {
        let line = copied(&view, cx);
        let changed = difference(&drawn(&line, home.path(), &output), &screen.picture());
        assert_eq!(changed, 0.0, "{line}");
        line
    };

    // As it opens, with nothing that the command does not do by itself.
    let output = crate::named::typed(&in_temp("plate.png"));
    assert_eq!(
        same(&mut cx),
        format!("ka render plate.gltf --size 400x300 --output {output} --force")
    );
    cx.simulate_keystrokes("2");
    settle(&mut cx);
    assert_eq!(value_of(&words_of(&same(&mut cx)), "--view"), Some("front"));
    // Turned and brought closer by hand.
    drag(&mut cx);
    cx.simulate_keystrokes("+ +");
    settle(&mut cx);
    let words = words_of(&same(&mut cx));
    assert_eq!(camera_of(&words), Some(state(&view, &cx).0));
    // The light turned, and the textures tried sharp.
    cx.simulate_keystrokes("l i");
    settle(&mut cx);
    let words = words_of(&same(&mut cx));
    assert!(value_of(&words, "--light").is_some(), "{words:?}");
    assert_eq!(value_of(&words, "--textures"), Some("sharp"));
    // At eye level, in the light of the inside.
    cx.simulate_keystrokes("e shift-i");
    settle(&mut cx);
    let words = words_of(&same(&mut cx));
    assert_eq!(value_of(&words, "--light"), Some("inside"));
    assert_eq!(camera_of(&words), Some(state(&view, &cx).0));
}

#[gpui_kit::test]
fn the_copied_command_has_the_light_that_was_turned(cx: &mut TestAppContext) {
    let (view, mut cx) = open_unseen(cx);
    let light = |cx: &VisualTestContext| {
        view.read_with(cx, |view, cx| {
            view.pose.light(cx.background_executor().now())
        })
    };
    assert!(value_of(&words_of(&copied(&view, &mut cx)), "--light").is_none());
    cx.simulate_keystrokes("l l");
    settle(&mut cx);
    let Light { yaw, pitch } = light(&cx);
    assert_ne!(yaw, Light::default().yaw);
    let words = words_of(&copied(&view, &mut cx));
    assert_eq!(
        value_of(&words, "--light"),
        Some(&*format!("{yaw},{pitch}"))
    );
    assert!(Cli::try_parse_from(&words).is_ok(), "{words:?}");
    // The other way, past where it started.
    cx.simulate_keystrokes("shift-l shift-l shift-l");
    settle(&mut cx);
    let Light { yaw, pitch } = light(&cx);
    let words = words_of(&copied(&view, &mut cx));
    assert_eq!(
        value_of(&words, "--light"),
        Some(&*format!("{yaw},{pitch}"))
    );
    assert!(Cli::try_parse_from(&words).is_ok(), "{words:?}");
    cx.simulate_keystrokes("shift-i");
    settle(&mut cx);
    let words = words_of(&copied(&view, &mut cx));
    assert_eq!(value_of(&words, "--light"), Some("inside"));
}

#[gpui_kit::test]
fn a_model_beside_the_list_is_copied_without_the_slide(cx: &mut TestAppContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let (_, view, mut cx) = open_these(boxes(), cx);
    // Too wide for what the panel leaves: it glides, and is seen from a little further.
    cx.simulate_resize(around(1000.0, 400.0));
    settle(&mut cx);
    cx.simulate_keystrokes("p");
    settle(&mut cx);
    let (seen, across) = view.read_with(&cx, |view, cx| {
        view.pose.seen(cx.background_executor().now())
    });
    let camera = state(&view, &cx).0;
    assert!(across < 0.0 && seen != camera, "{across}");
    // The view that the user chose, as the command frames it in the whole picture.
    let words = words_of(&copied(&view, &mut cx));
    assert_eq!(value_of(&words, "--view"), Some("front"));
    assert_eq!(camera_of(&words), None);

    // A camera of the hand is the one of the user too.
    drag(&mut cx);
    let words = words_of(&copied(&view, &mut cx));
    assert_eq!(camera_of(&words), Some(state(&view, &cx).0));
}
