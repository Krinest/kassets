//! A picture beside the view, or over it: tried, kept with its camera, and changed since. All is done
//! by the pointer and by the keys, and read again on the disk.

use std::io::BufReader;

use clap::Parser;
use gpui_kit::{
    ClipboardItem, ExternalPaths, FileDropEvent, Image, ImageFormat, KeyDownEvent, KeyUpEvent,
    Keystroke, ScrollDelta, ScrollEvent,
};
use kassets_core::eyes::Sight;
use kassets_core::references::{Placed, Reference, References, Stood, Taken, Way};
use kassets_render::Picture;

use super::kept::SEAT;
use super::*;
use crate::window::tests::difference;
use crate::{Cli, Command, render};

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
pub(super) fn picture() -> Vec<u8> {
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
    chair_lit(kept, Shadows::COARSE, cx)
}

/// The same with this light.
fn chair_lit(
    kept: &[(&str, Placed)],
    shadows: Shadows,
    cx: &mut TestAppContext,
) -> (Bench, PathBuf, PathBuf) {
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
        let added = project(&folder).add(&model, name, &taken, Stood::new(SIGHT, 1.0), *placed);
        added.unwrap();
    }
    let mut bench = Bench::starts_lit(home, &folder, shadows, cx);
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
    pub(super) fn drops(&mut self, file: &Path) {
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
    assert_eq!(kept.stood, Stood::new(bench.looks().0.into(), 1.0));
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
    assert_eq!((saved.stood.sight, saved.placed.moved), (SIGHT, OVER.moved));
    assert!(!bench.sees("reference-unsaved"));

    // Taken back, it is on the disk as it was, to the byte, and what was tried is still there.
    bench.press("ctrl-z");
    assert_eq!(text_of(&folder, &kept), text);
    assert_eq!(bench.label("reference-unsaved"), "Not saved");
}

#[gpui_kit::test]
fn a_picture_stays_on_a_model_that_is_corrected(cx: &mut TestAppContext) {
    let (mut bench, folder, _) = chair_with(&[("Shop window", OVER)], cx);
    let kept = the_only(&folder);
    bench.looks_by(&kept);
    assert_eq!(bench.looks().0, Camera::from(SIGHT));

    bench.project_says(&folder, "[scale]\n\"chair.glb\" = 100\n");
    let far = SIGHT.distance * 50.0;
    bench.wait("the size", |bench| bench.looks().0.distance > far);
    bench.lets_messages_go();
    assert!(!bench.sees("reference-camera"), "the view left the picture");
    assert!(!bench.sees("reference-unsaved"));
    let again = |bench: &mut Bench| {
        bench.click("reference-away");
        bench.press("4");
        let reference = the_only(&folder);
        bench.looks_by(&reference);
        bench.looks().0
    };
    assert_eq!(again(&mut bench), Camera::from(kept.stood.at(100.0)));
    assert_eq!(the_only(&folder), kept);

    // What is saved of it is what was changed.
    bench.makes_opaque("72");
    bench.click("reference-keep");
    let saved = the_only(&folder);
    assert_eq!((saved.stood, saved.placed.opacity), (kept.stood, 0.72));

    bench.project_says(&folder, "");
    bench.wait("the size", |bench| bench.looks().0.distance < far);
    bench.lets_messages_go();
    assert!(!bench.sees("reference-camera") && !bench.sees("reference-unsaved"));
    assert_eq!(again(&mut bench), Camera::from(SIGHT));
}

#[gpui_kit::test]
fn a_picture_stays_on_a_model_whose_size_is_typed(cx: &mut TestAppContext) {
    let (mut bench, folder, _) = chair_with(&[("Shop window", OVER)], cx);
    bench.shows_sizes();
    let kept = the_only(&folder);
    bench.looks_by(&kept);
    let height = bench.numbers()[2].clone();
    bench.corrects("size-height", "2 m");
    bench.lets_messages_go();
    assert_ne!(bench.numbers()[2], height);
    let rules = fs::read_to_string(folder.join("kassets.toml")).unwrap();
    let factor = rules.split_once(" = ").unwrap().1.trim().parse().unwrap();
    assert_eq!(bench.looks().0, Camera::from(kept.stood.at(factor)));
    assert!(!bench.sees("reference-camera") && !bench.sees("reference-unsaved"));

    bench.press("ctrl-z");
    bench.wait("the size", |bench| bench.numbers()[2] == height);
    bench.lets_messages_go();
    assert_eq!(bench.looks().0, Camera::from(SIGHT));
}

#[gpui_kit::test]
fn a_picture_that_is_tried_stays_on_a_model_that_is_corrected(cx: &mut TestAppContext) {
    let (mut bench, folder, file) = chair_with(&[], cx);
    bench.drops(&file);
    bench.enters();
    bench.wait("the tab", |bench| {
        let is_turning = |library: &Library, cx: &App| library.view.read(cx).is_turning();
        !bench.library.read_with(&bench.cx, is_turning)
    });
    bench.click("reference-way-over");
    bench.press("right");
    let before = bench.looks().0;
    bench.project_says(&folder, "[scale]\n\"chair.glb\" = 100\n");
    let far = before.distance * 50.0;
    bench.wait("the size", |bench| bench.looks().0.distance > far);
    bench.lets_messages_go();
    let after = bench.looks().0;
    let expected = Camera::from(Stood::new(before.into(), 1.0).at(100.0));
    assert_eq!(after, expected);
    bench.click("reference-keep");
    bench.write("Shop window");
    bench.press("enter");
    assert_eq!(the_only(&folder).stood, Stood::new(after.into(), 100.0));
}

impl Bench {
    /// What the window draws of the picture: where, in pixels of the screen, and its opacity.
    fn laid(&self) -> ([u32; 2], Picture, f32) {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            let (at, image, opacity) = view.placing.exact().expect("it is drawn to the pixel");
            let sides = image.size(0);
            let mut rgba = image.as_bytes(0).unwrap().to_vec();
            // The window wants them in another order.
            for pixel in rgba.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            let picture = Picture {
                width: sides.width.0 as u32,
                height: sides.height.0 as u32,
                rgba,
            };
            (at, picture, opacity)
        })
    }

    fn has_guest(&self) -> bool {
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).guesting.guest().is_some()
        })
    }
}

/// What `ka render --with-reference` writes, for a model of this size.
fn written(bench: &Bench, folder: &Path, reference: &Reference, size: [u32; 2]) -> Picture {
    let [width, height] = size;
    let output = bench.home.path().join("written.png");
    let (model, size) = (folder.join("chair.glb"), format!("{width}x{height}"));
    let mut words = vec!["ka", "render", model.to_str().unwrap(), "--force"];
    words.extend(["--output", output.to_str().unwrap(), "--size", &size]);
    words.extend(["--driver", "software", "--with-reference"]);
    words.extend(["--reference", &reference.name]);
    let Some(Command::Render(options)) = Cli::parse_from(words).command else {
        panic!("not the command that draws");
    };
    render::run(&options, false).unwrap();
    let file = BufReader::new(fs::File::open(output).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut rgba = vec![0; reader.output_buffer_size().unwrap()];
    let read = reader.next_frame(&mut rgba).unwrap();
    Picture {
        width: read.width,
        height: read.height,
        rgba,
    }
}

#[gpui_kit::test]
fn the_window_and_the_command_draw_the_same(cx: &mut TestAppContext) {
    let kept = [("Beside", Placed::default()), ("Over", OVER)];
    let (mut bench, folder, _) = chair_lit(&kept, Shadows::EXACT, cx);
    bench.draw_whole();
    let all = references(&folder);
    let [beside, over] = &all[..] else {
        panic!("two references");
    };

    // Over the model, mixed as the window does.
    bench.looks_by(over);
    let mut seen = bench.screen.picture();
    let ([left, top], picture, opacity) = bench.laid();
    assert_eq!(opacity, OVER.opacity);
    assert!(left + picture.width <= seen.width && top + picture.height <= seen.height);
    for (at, over) in picture.rgba.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (at as u32 % picture.width, at as u32 / picture.width);
        let under = ((top + y) * seen.width + left + x) as usize * 4;
        for (under, over) in seen.rgba[under..under + 3].iter_mut().zip(over) {
            let mixed = f32::from(*over) * opacity + f32::from(*under) * (1.0 - opacity);
            *under = mixed.round() as u8;
        }
    }
    let command = written(&bench, &folder, over, [seen.width, seen.height]);
    // Two roundings follow each other here: some pixels may be two apart.
    let apart = difference(&command, &seen);
    assert!(apart < 0.001, "{apart}");

    // Beside it, each has its half, which is narrower than the view is high: the picture is less high.
    // Without the panel, which takes its room from both.
    bench.press("p");
    bench.looks_by(beside);
    let seen = bench.screen.picture();
    let half = seen.width / 2;
    let ([left, top], picture, opacity) = bench.laid();
    assert_eq!(opacity, 1.0);
    assert!(top.abs_diff((seen.height - picture.height) / 2) <= 1);
    assert!(left.abs_diff(half + (half - picture.width) / 2) <= 1);
    let command = written(&bench, &folder, beside, [half, picture.height]);
    assert_eq!(
        (command.width, command.height),
        (half + picture.width, picture.height)
    );
    let rows = command.rgba.chunks_exact(command.width as usize * 4);
    let end = Picture {
        width: picture.width,
        height: command.height,
        rgba: rows
            .flat_map(|row| &row[half as usize * 4..])
            .copied()
            .collect(),
    };
    assert_eq!(difference(&end, &picture), 0.0);
}

#[gpui_kit::test]
fn a_window_that_loses_the_keyboard_lets_the_picture_go(cx: &mut TestAppContext) {
    let (mut bench, _, file) = chair_with(&[], cx);
    // One that never had the keyboard does not lose it.
    bench.cx.update(|window, _| window.activate_window());
    bench.settle();
    bench.drops(&file);
    bench.enters();
    // Beside, there is nothing to move.
    bench.holds_r(true);
    assert!(!bench.sees("reference-hint"));
    bench.holds_r(false);
    bench.click("reference-way-over");
    bench.holds_r(true);
    assert!(bench.sees("reference-hint"));
    bench.cx.deactivate_window();
    bench.settle();
    assert!(!bench.sees("reference-hint"));
    let looks = bench.looks();
    bench.drags_by(30.0, 0.0);
    assert_ne!(bench.looks(), looks);
    // The button does the same without holding anything, until Escape.
    bench.click("reference-move");
    assert!(bench.sees("reference-hint"));
    let looks = bench.looks();
    bench.press("left");
    assert_eq!(bench.looks(), looks);
    bench.press("escape");
    assert!(!bench.sees("reference-hint") && bench.sees("reference-pill"));
}

#[gpui_kit::test]
fn a_picture_that_was_copied_is_pasted(cx: &mut TestAppContext) {
    let (mut bench, folder, _) = chair_with(&[], cx);
    let before = content(&folder);
    let copied = Image::from_bytes(ImageFormat::Png, picture());
    bench
        .cx
        .write_to_clipboard(ClipboardItem::new_image(&copied));
    bench.press("ctrl-v");
    assert_eq!(bench.label("reference-pill"), "Reference: Pasted picture");
    assert_eq!(content(&folder), before);
    // A field that has the keyboard takes the letter.
    bench.click("reference-way-over");
    bench.press("ctrl-f");
    bench.write("r");
    assert_eq!(bench.typed(), "r");
    assert!(!bench.sees("reference-hint"));
}

#[gpui_kit::test]
fn the_question_of_a_tab_keeps_a_picture_and_undo_brings_it_back(cx: &mut TestAppContext) {
    let (mut bench, folder, file) = chair_with(&[], cx);
    bench.drops(&file);
    bench.enters();
    bench.press("ctrl-w");
    let said = bench.read(|library| library.closing.sentence());
    assert!(said.contains("shop_window.png is not kept"), "{said}");
    bench.click("leave-action");
    assert!(bench.tabs().0.is_empty());
    assert_eq!(the_only(&folder).name, "shop window");
    bench.press("ctrl-z");
    assert!(references(&folder).is_empty());
    assert!(!folder.join("kassets/references").exists());
    assert_eq!(bench.tabs().0, ["chair"]);
    assert_eq!(bench.label("reference-unsaved"), "Not kept");

    // Thrown away, it is not on the model any more, and comes back all the same.
    bench.press("ctrl-w");
    bench.click("leave-danger");
    assert!(!bench.sees("reference-pill"));
    bench.press("ctrl-z");
    assert_eq!(bench.label("reference-unsaved"), "Not kept");
}

#[gpui_kit::test]
fn a_reference_is_never_thrown_away_with_the_trials(cx: &mut TestAppContext) {
    let (mut bench, _, file) = chair_with(&[], cx);
    bench.tries(SEAT, 0.5);
    let tried = bench.tried();
    bench.drops(&file);
    bench.enters();
    bench.press("ctrl-shift-w");
    let title = "Close 1 tab, with something tried?";
    assert_eq!(bench.asked_of_all().as_deref(), Some(title));
    assert_eq!(bench.label("leave-all-reference-0"), "chair");
    let said = bench.label("leave-all-reference-0-line");
    assert_eq!(said, "reference that was placed");
    bench.click("leave-all-throw");
    assert!(bench.tabs().0.is_empty() && bench.tried().is_empty());
    assert_eq!(bench.label("reference-unsaved"), "Not kept");
    bench.press("ctrl-z");
    assert_eq!((bench.tabs().1, bench.tried()), (1, tried.clone()));

    // Its own line throws it away, and `Undo` brings it back.
    bench.press("ctrl-shift-w");
    bench.click("leave-all-reference-0-line");
    bench.click("leave-all-action");
    assert!(!bench.sees("reference-pill"));
    assert_eq!(bench.tried(), tried);
    bench.press("ctrl-z");
    assert_eq!(bench.label("reference-unsaved"), "Not kept");
}

#[gpui_kit::test]
fn a_reference_is_renamed_and_deleted(cx: &mut TestAppContext) {
    let kept = [("Shop window", OVER), ("Workshop", Placed::default())];
    let (mut bench, folder, _) = chair_with(&kept, cx);
    let before = content(&folder);
    let shop = references(&folder).remove(0);
    let row = format!("references-{}", shop.file);
    bench.looks_by(&shop);
    bench.press("shift-r");
    assert_eq!(bench.label(&format!("{row}-line")), "Over the view, 50 %");
    bench.press("f2");
    // Never two of one name on a model.
    bench.write("workshop");
    bench.press("enter");
    assert!(bench.sees(&format!("{row}-rename-refused")));
    bench.press("ctrl-a");
    bench.write("Shop");
    bench.press("enter");
    assert_eq!(references(&folder)[0].name, "Shop");
    assert_eq!(bench.label("reference-pill"), "Reference: Shop");

    // Deleted, it leaves the view too, and comes back with its picture.
    bench.press("delete");
    assert_eq!(references(&folder).len(), 1);
    bench.press("escape");
    assert!(!bench.sees("reference-pill"));
    bench.press("ctrl-z");
    assert_eq!(bench.label("reference-pill"), "Reference: Shop");
    bench.press("ctrl-z");
    let files = |all: BTreeMap<PathBuf, (Vec<u8>, SystemTime)>| {
        let bytes = all.into_iter().map(|(path, (bytes, _))| (path, bytes));
        bytes.collect::<BTreeMap<_, _>>()
    };
    assert_eq!(files(content(&folder)), files(before));
}

#[gpui_kit::test]
fn a_comparison_and_a_reference_put_each_other_away(cx: &mut TestAppContext) {
    let (mut bench, folder, file) = chair_with(&[], cx);
    fs::copy(demo().join("chair_simple.glb"), folder.join("other.glb")).unwrap();
    bench.open(&folder);
    bench.wait("the chair", |bench| bench.shown().is_some());
    bench.settle();
    bench.drops(&file);
    assert!(bench.sees("reference-pill"));
    bench.press("x");
    bench.click("compare-with-other.glb##");
    bench.wait("the guest", Bench::has_guest);
    bench.settle();
    assert!(bench.sees("guest-line") && !bench.sees("reference-pill"));
    // It was only put aside.
    bench.press("x");
    assert!(!bench.sees("guest-line"));
    assert_eq!(bench.label("reference-unsaved"), "Not kept");

    bench.press("x");
    bench.click("compare-with-other.glb##");
    bench.wait("the guest again", Bench::has_guest);
    bench.drops(&file);
    assert!(bench.sees("reference-pill") && !bench.sees("guest-line"));
}
