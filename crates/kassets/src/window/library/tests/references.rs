//! A picture beside the view, or over it: tried, kept with its camera, and changed since. All is done
//! by the pointer and by the keys, and read again on the disk.

use gpui_kit::{
    ExternalPaths, FileDropEvent, KeyDownEvent, KeyUpEvent, Keystroke, ScrollDelta, ScrollEvent,
};
use kassets_core::eyes::Sight;
use kassets_core::references::{Placed, Reference, References, Taken, Way};

use super::*;

/// The field of the name, in the line of the reference.
const NAME: &str = "reference-name-field";

const SIGHT: Sight = Sight {
    target: [0.02, 0.43, 0.01],
    yaw: 32.5,
    pitch: 8.25,
    distance: 2.6,
    field_of_view: 40.0,
};

const OVER: Placed = Placed {
    way: Way::Over,
    opacity: 0.5,
    moved: [0.04, -0.1],
    scale: 0.8,
};

/// A square whose columns are not the same.
fn picture() -> Vec<u8> {
    const SIDE: u32 = 48;
    let pixels = (0..SIDE * SIDE).flat_map(|at| [(at % SIDE * 5) as u8, 60, 120, 255]);
    let pixels: Vec<u8> = pixels.collect();
    let mut bytes = Vec::new();
    let mut picture = png::Encoder::new(&mut bytes, SIDE, SIDE);
    picture.set_color(png::ColorType::Rgba);
    let mut picture = picture.write_header().unwrap();
    picture.write_image_data(&pixels).unwrap();
    picture.finish().unwrap();
    bytes
}

fn project(folder: &Path) -> References {
    References::of(&Folder::open(folder).unwrap()).unwrap()
}

fn references(folder: &Path) -> Vec<Reference> {
    project(folder).list().unwrap().references
}

fn the_only(folder: &Path) -> Reference {
    let mut all = references(folder);
    assert_eq!(all.len(), 1);
    all.remove(0)
}

fn text_of(folder: &Path, reference: &Reference) -> String {
    fs::read_to_string(project(folder).root().join(reference.path())).unwrap()
}

/// A window on a chair in its own tab, whose project has those references already, and a picture that
/// is not in that project.
fn chair_with(kept: &[(&str, Placed)], cx: &mut TestAppContext) -> (Bench, PathBuf, PathBuf) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("opened");
    fs::create_dir_all(&folder).unwrap();
    let model = folder.join("chair.glb");
    fs::copy(demo().join("chair.glb"), &model).unwrap();
    let file = home.path().join("shop_window.png");
    fs::write(&file, picture()).unwrap();
    let taken = Taken::of_file(&file, &Limits::default()).unwrap();
    for (name, placed) in kept {
        let added = project(&folder).add(&model, name, &taken, SIGHT, *placed);
        added.unwrap();
    }
    let mut bench = Bench::starts(home, &folder, cx);
    if !kept.is_empty() {
        bench.enters();
    }
    (bench, folder, file)
}

impl Bench {
    fn middle(&self) -> Point<Pixels> {
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).picture().center()
        })
    }

    /// A file comes from another window, and is let go over the picture.
    fn drops(&mut self, file: &Path) {
        let position = self.middle();
        let paths = ExternalPaths([file.to_owned()].into_iter().collect());
        self.cx
            .simulate_event(FileDropEvent::Entered { position, paths });
        self.cx.simulate_event(FileDropEvent::Pending { position });
        self.cx.simulate_event(FileDropEvent::Submit { position });
        self.settle();
    }

    fn holds_r(&mut self, is_held: bool) {
        let keystroke = Keystroke::parse("r").unwrap();
        match is_held {
            true => self.cx.simulate_event(KeyDownEvent {
                keystroke,
                is_held: false,
                prefer_character_input: false,
            }),
            false => self.cx.simulate_event(KeyUpEvent { keystroke }),
        }
        self.settle();
    }

    /// Drags from the middle of the picture, by so many pixels.
    fn drags_by(&mut self, across: f32, down: f32) {
        let from = self.middle();
        let to = from + point(px(across), px(down));
        let (button, none) = (MouseButton::Left, Modifiers::none());
        self.cx.simulate_mouse_move(from, None, none);
        self.cx.simulate_mouse_down(from, button, none);
        self.cx.simulate_mouse_move(to, button, none);
        self.cx.simulate_mouse_up(to, button, none);
        self.settle();
    }

    /// Chooses a reference in the list of the bar.
    fn looks_by(&mut self, reference: &Reference) {
        self.click("reference");
        self.click(&format!("references-{}", reference.file));
        self.settle();
    }

    /// Lets the messages go: they are over the end of the bar.
    fn lets_messages_go(&mut self) {
        for _ in 0..20 {
            if self.toasts().is_empty() {
                return;
            }
            self.settle();
        }
        panic!("still there: {:?}", self.toasts());
    }

    /// Types the opacity in the place of the one that is written.
    fn makes_opaque(&mut self, hundredths: &str) {
        self.click("reference-opacity-value");
        self.write(hundredths);
        self.press("enter");
    }
}

#[gpui_kit::test]
fn a_picture_dropped_on_the_view_is_a_trial(cx: &mut TestAppContext) {
    let (mut bench, folder, file) = chair_with(&[], cx);
    let before = content(&folder);
    assert!(!bench.sees("reference-pill"));
    bench.drops(&file);
    assert!(bench.sees("reference-pill"), "the picture is not there");
    assert_eq!(bench.label("reference-pill"), "Reference: shop_window.png");
    assert_eq!(bench.label("reference-unsaved"), "Not kept");
    // Its model has a tab, as for any trial, and its project has nothing.
    assert_eq!(bench.tabs().0, ["chair"]);
    assert_eq!(content(&folder), before);

    // Left, it is as if it had never come, and it may come back.
    bench.click("reference-leave");
    assert!(!bench.sees("reference-pill"));
    bench.press("ctrl-z");
    assert!(bench.sees("reference-pill"));
    assert_eq!(content(&folder), before);

    // Its tab is not closed in silence.
    bench.lets_messages_go();
    bench.enters();
    bench.press("ctrl-w");
    assert!(bench.is_asked(), "nothing is asked");
    bench.press("escape");
    assert_eq!(content(&folder), before);

    // It is in the project once it is asked for, under a name.
    bench.click("reference-keep");
    assert!(bench.sees(NAME), "no name is asked");
    assert_eq!(content(&folder), before);
    bench.write("Shop window");
    bench.press("enter");
    let kept = the_only(&folder);
    assert_eq!(kept.name, "Shop window");
    assert_eq!(kept.placed, Placed::default());
    assert_eq!(kept.sight, Sight::from(bench.looks().0));
    let copy = fs::read(project(&folder).root().join(kept.picture_path()));
    assert_eq!(copy.unwrap(), fs::read(&file).unwrap());
    assert!(!bench.sees("reference-unsaved") && !bench.sees("reference-keep"));
    bench.press("ctrl-w");
    assert!(!bench.is_asked() && bench.tabs().0.is_empty());

    // One that is not read is refused in words, and takes the place of none.
    bench.drops(&folder.join("chair.glb"));
    let refused = |said: &String| said.starts_with("chair.glb is not a picture that is read");
    assert!(bench.toasts().iter().any(refused), "{:?}", bench.toasts());
    assert_eq!(bench.label("reference-pill"), "Reference: Shop window");
}

#[gpui_kit::test]
fn a_picture_is_laid_over_with_its_opacity(cx: &mut TestAppContext) {
    let (mut bench, folder, file) = chair_with(&[], cx);
    bench.drops(&file);
    bench.enters();
    assert!(bench.sees("reference-way-over"), "it cannot be laid over");
    // Beside, there is nothing to see through.
    assert!(!bench.sees("reference-opacity"));
    bench.click("reference-way-over");
    assert!(bench.sees("reference-opacity"));
    bench.makes_opaque("35");

    // The key gives the mouse to the picture, and the camera stays.
    let looks = bench.looks();
    bench.holds_r(true);
    assert!(bench.sees("reference-hint"));
    bench.drags_by(60.0, -30.0);
    let position = bench.middle();
    bench.cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(0.0, 3.0)),
        ..ScrollEvent::default()
    });
    bench.settle();
    assert_eq!(bench.looks(), looks);
    bench.holds_r(false);
    assert!(!bench.sees("reference-hint"));
    // Without it, the mouse has the camera again.
    bench.drags_by(40.0, 0.0);
    assert_ne!(bench.looks(), looks);

    bench.click("reference-keep");
    bench.write("Shop window");
    bench.press("enter");
    let placed = the_only(&folder).placed;
    assert_eq!((placed.way, placed.opacity), (Way::Over, 0.35));
    let height = bench.library.read_with(&bench.cx, |library, cx| {
        f32::from(library.view.read(cx).picture().size.height)
    });
    assert!(placed.scale > 1.0, "{placed:?}");
    // The wheel makes it larger from what is under the pointer, which is the middle of the view.
    let moved = [60.0, -30.0].map(|pixels| pixels / height * placed.scale);
    let is_near = |(is, wanted): (f32, f32)| (is - wanted).abs() < 0.01;
    assert!(
        placed.moved.into_iter().zip(moved).all(is_near),
        "{placed:?} and not {moved:?}"
    );
}

#[gpui_kit::test]
fn a_reference_chosen_again_brings_its_camera_back(cx: &mut TestAppContext) {
    let kept = [("Shop window", OVER), ("Workshop", Placed::default())];
    let (mut bench, folder, _) = chair_with(&kept, cx);
    let before = content(&folder);
    let camera = Camera::from(SIGHT);
    assert_ne!(bench.looks().0, camera);
    assert!(bench.sees("reference"), "no reference can be chosen");
    for reference in references(&folder) {
        bench.looks_by(&reference);
        assert_eq!(bench.looks().0, camera, "{}", reference.name);
        assert!(!bench.sees("reference-camera"));

        // Turning the model is not a change of it: its camera is one click away.
        bench.press("4");
        bench.press("right");
        assert_ne!(bench.looks().0, camera);
        assert!(!bench.sees("reference-unsaved"));
        bench.click("reference-camera");
        assert_eq!(bench.looks().0, camera, "{}", reference.name);

        // Put away, then chosen again from elsewhere.
        bench.click("reference-away");
        assert!(!bench.sees("reference-pill"));
        bench.press("e");
        bench.looks_by(&reference);
        assert_eq!(bench.looks().0, camera, "{}", reference.name);
    }
    assert_eq!(content(&folder), before);
}

#[gpui_kit::test]
fn a_change_of_a_reference_is_not_saved_by_itself(cx: &mut TestAppContext) {
    let (mut bench, folder, _) = chair_with(&[("Shop window", OVER)], cx);
    let (before, kept) = (content(&folder), the_only(&folder));
    let text = text_of(&folder, &kept);
    assert!(bench.sees("reference"), "no reference can be chosen");
    bench.looks_by(&kept);
    assert!(!bench.sees("reference-unsaved"));

    bench.makes_opaque("72");
    assert_eq!(bench.label("reference-unsaved"), "Not saved");
    assert_eq!(content(&folder), before);
    bench.press("ctrl-w");
    assert!(bench.is_asked(), "nothing is asked");
    bench.press("escape");

    // As it was kept, there is nothing to save.
    bench.click("reference-as-kept");
    assert!(!bench.sees("reference-unsaved") && !bench.sees("reference-keep"));

    bench.makes_opaque("72");
    bench.click("reference-keep");
    let saved = the_only(&folder);
    assert_eq!((&saved.file, &saved.name), (&kept.file, &kept.name));
    assert_eq!(saved.placed.opacity, 0.72);
    assert_eq!((saved.sight, saved.placed.moved), (SIGHT, OVER.moved));
    assert!(!bench.sees("reference-unsaved"));

    // Taken back, it is on the disk as it was, to the byte, and what was tried is still there.
    bench.press("ctrl-z");
    assert_eq!(text_of(&folder, &kept), text);
    assert_eq!(bench.label("reference-unsaved"), "Not saved");
}
