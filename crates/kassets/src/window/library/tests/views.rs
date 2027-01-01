//! The eye level is kept in the project under a name, worn from the list of its button on any model,
//! renamed and deleted. All is done by the keys and by the pointer, and read again on the disk.

use kassets_core::project::FILE;
use kassets_core::views::{View as Kept, Views};
use kassets_core::watch;
use kassets_render::EyeLevel;

use super::kept::SEAT;
use super::*;
use crate::window::pose::Act;
use crate::window::tests::difference;

/// The field of the name, in the row of the numbers.
const NAME: &str = "eye-name-field";
const USUAL: &str = "Eye level";

const TABLE: EyeLevel = EyeLevel {
    height: 1.2,
    distance: 1.4,
    field_of_view: 50.0,
};
const COUNTER: EyeLevel = EyeLevel {
    height: 1.7,
    distance: 2.5,
    field_of_view: 45.0,
};

fn project(folder: &Path) -> Views {
    Views::of(&Folder::open(folder).unwrap())
}

fn views(folder: &Path) -> Vec<Kept> {
    project(folder).list().unwrap().views
}

fn the_only(folder: &Path) -> Kept {
    let mut all = views(folder);
    assert_eq!(all.len(), 1);
    all.remove(0)
}

fn text_of(folder: &Path, view: &Kept) -> String {
    fs::read_to_string(project(folder).path_of(view).unwrap()).unwrap()
}

fn row(view: &Kept) -> String {
    format!("eyes-{}", view.file)
}

/// A window on two models of other sizes. The project has those views already.
fn two(kept: &[(&str, EyeLevel, f32)], cx: &mut TestAppContext) -> (Bench, PathBuf) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("opened");
    fs::create_dir_all(&folder).unwrap();
    fs::copy(demo().join("chair.glb"), folder.join("a.glb")).unwrap();
    fs::copy(demo().join("chair_simple.glb"), folder.join("b.glb")).unwrap();
    for (name, eyes, direction) in kept {
        project(&folder)
            .keep(name, *eyes, *direction, false)
            .unwrap();
    }
    (Bench::starts(home, &folder, cx), folder)
}

impl Bench {
    pub(super) fn does(&mut self, act: Act) {
        let act = |library: &mut Library, cx: &mut Context<Library>| {
            library.view.update(cx, |view, cx| view.act(act, cx));
        };
        self.library.update(&mut self.cx, act);
        self.settle();
    }

    /// The numbers of the eye level, when someone looks.
    fn eyes(&self) -> Option<EyeLevel> {
        self.library.read_with(&self.cx, |library, cx| {
            let pose = &library.view.read(cx).pose;
            pose.is_at_eye_level().then(|| pose.eyes())
        })
    }

    fn button(&mut self) -> String {
        self.label("eye-level")
    }

    /// Keeps the eye level under a name that is typed.
    pub(super) fn keeps_view(&mut self, name: &str) {
        self.click("eye-keep");
        assert!(self.sees(NAME), "no name is asked");
        self.write(name);
        self.press("enter");
        assert!(!self.sees(NAME), "a name is still asked");
    }

    /// Opens the list, once no message is over the button.
    fn lists_views(&mut self) {
        for _ in 0..20 {
            if self.toasts().is_empty() {
                break;
            }
            self.settle();
        }
        self.click("eye-level-arrow");
    }

    /// The watch says that something was written among the views.
    fn views_changed(&mut self) {
        self.changed(&watch::Changes {
            views: true,
            ..watch::Changes::default()
        });
        self.settle();
    }
}

#[gpui_kit::test]
fn a_view_is_kept_and_used_on_another_model(cx: &mut TestAppContext) {
    let (mut bench, folder) = two(&[], cx);
    let before = content(&folder);
    assert!(!bench.sees("eye-keep"));
    bench.press("e");
    bench.does(Act::Eyes(TABLE));
    bench.press("3");
    // It is only tried: nothing is in the project before it is asked for.
    assert!(bench.sees("eye-keep"));
    assert_eq!(content(&folder), before);
    bench.click("eye-keep");
    bench.write("Acr");
    bench.press("escape");
    assert!(!bench.sees(NAME) && bench.sees("eye-keep"));
    assert_eq!(content(&folder), before);

    bench.keeps_view("Across the table");
    let kept = the_only(&folder);
    assert_eq!(kept.name, "Across the table");
    assert_eq!((kept.eyes, kept.direction), (TABLE, 90.0));
    let path = format!("kassets/views/{}.toml", kept.file);
    assert_eq!(bench.toasts(), [format!("Across the table kept | {path}")]);
    assert!(!bench.sees("eye-keep"));

    // Another model, that nobody looks at from there.
    bench.press("e");
    assert_eq!(bench.eyes(), None);
    let first = bench.shown();
    bench.press("down");
    bench.wait("the other model", |bench| bench.shown() != first);
    bench.settle();
    bench.lists_views();
    bench.click(&row(&kept));
    assert_eq!(bench.eyes(), Some(TABLE));
    // Beside the list, a long name is not whole.
    assert_eq!(bench.button(), "Across the t…");
    assert_eq!(bench.named(), Some(View::Right));
    // It is what `ka render --view` draws.
    let bounds = bench.library.read_with(&bench.cx, |library, cx| {
        *library.view.read(cx).pose.bounds()
    });
    let (height, distance) = (TABLE.height, TABLE.distance);
    let expected = Camera::at_eye_level(&bounds, 90.0, height, distance, TABLE.field_of_view);
    assert_eq!(bench.looks().0, expected);
}

#[gpui_kit::test]
fn a_kept_view_keeps_the_light_of_the_inside(cx: &mut TestAppContext) {
    let (mut bench, folder) = two(&[], cx);
    bench.press("e");
    bench.does(Act::Eyes(TABLE));
    let usual = bench.screen.picture();
    bench.press("shift-i");
    let inside = bench.screen.picture();
    bench.keeps_view("In the room");
    let kept = the_only(&folder);
    let text = text_of(&folder, &kept);
    assert!(text.ends_with("\nlight = \"inside\"\n"), "{text}");
    assert_eq!(bench.button(), "In the room");

    // In the usual light, it is not that view any more.
    bench.press("shift-i");
    assert_eq!(bench.button(), USUAL);
    assert_eq!(difference(&usual, &bench.screen.picture()), 0.0);
    bench.lists_views();
    bench.click(&row(&kept));
    assert_eq!(bench.button(), "In the room");
    assert_eq!(difference(&inside, &bench.screen.picture()), 0.0);
}

#[gpui_kit::test]
fn the_button_of_the_eye_level_takes_its_name(cx: &mut TestAppContext) {
    let (mut bench, folder) = two(&[], cx);
    assert_eq!(bench.button(), USUAL);
    // There is nothing to choose from.
    assert!(!bench.sees("eye-level-arrow"));
    bench.press("shift-e");
    assert!(!bench.sees("eyes-usual"));

    bench.press("e");
    bench.does(Act::Eyes(TABLE));
    assert_eq!(bench.button(), USUAL);
    bench.keeps_view("Seated");
    assert_eq!(bench.button(), "Seated");
    assert!(bench.sees("eye-level-arrow"));

    // Other numbers, or another side, are not that view any more.
    bench.does(Act::Eyes(COUNTER));
    assert_eq!(bench.button(), USUAL);
    assert!(bench.sees("eye-keep"));
    bench.does(Act::Eyes(TABLE));
    assert_eq!(bench.button(), "Seated");
    bench.press("4");
    assert_eq!(bench.button(), USUAL);
    bench.press("1");
    assert_eq!(bench.button(), "Seated");

    // From the list, by the keys: the usual one first.
    bench.press("shift-e");
    bench.press("home");
    bench.press("enter");
    assert!(!bench.sees("eyes-usual"), "the list is still there");
    assert_eq!(bench.eyes(), Some(EyeLevel::default()));
    assert_eq!(bench.button(), USUAL);
    bench.press("shift-e");
    bench.press("end");
    bench.press("enter");
    assert_eq!(
        (bench.eyes(), bench.button()),
        (Some(TABLE), "Seated".into())
    );
    // The keys are for what had them: the list of the models.
    let first = bench.chosen();
    bench.press("down");
    assert_ne!(bench.chosen(), first);

    // Its name is for who looks from there.
    bench.press("e");
    assert_eq!(bench.button(), USUAL);
    bench.press("e");
    assert_eq!(bench.button(), "Seated");

    // Something else changes it, then takes it away: the numbers stay.
    let kept = the_only(&folder);
    let changed = project(&folder)
        .keep_over(&kept, COUNTER, 0.0, false)
        .unwrap();
    bench.views_changed();
    assert_eq!((bench.eyes(), bench.button()), (Some(TABLE), USUAL.into()));
    assert!(bench.sees("eye-keep"));
    let back = project(&folder)
        .keep_over(&changed, TABLE, 35.0, false)
        .unwrap();
    bench.views_changed();
    assert_eq!(bench.button(), "Seated");
    project(&folder).delete(&back).unwrap();
    bench.views_changed();
    assert_eq!((bench.eyes(), bench.button()), (Some(TABLE), USUAL.into()));
    assert!(bench.sees("eye-keep") && !bench.sees("eye-level-arrow"));
}

#[gpui_kit::test]
fn the_list_of_the_views_says_their_side(cx: &mut TestAppContext) {
    let kept = [
        ("Behind", TABLE, 175.0),
        ("Beside", TABLE, -90.0),
        ("Corner", TABLE, 35.0),
        ("Elsewhere", TABLE, -120.4),
    ];
    let (mut bench, folder) = two(&kept, cx);
    let all = views(&folder);
    // The usual one keeps the side that is seen, whatever it is.
    bench.press("e");
    bench.press("4");
    bench.lists_views();
    assert_eq!(bench.label("eyes-usual-line"), "1.60 m · 3.00 m · 60°");
    for (view, side) in all.iter().zip(["back", "left", "three-quarters", "-120°"]) {
        let line = bench.label(&format!("{}-line", row(view)));
        assert_eq!(line, format!("1.20 m · 1.40 m · 50° · {side}"));
    }

    // It is the one of the file, also once something else has changed it.
    project(&folder)
        .keep_over(&all[0], TABLE, 0.0, false)
        .unwrap();
    bench.views_changed();
    let line = bench.label(&format!("{}-line", row(&all[0])));
    assert_eq!(line, "1.20 m · 1.40 m · 50° · front");
}

#[gpui_kit::test]
fn a_long_name_pushes_nothing_out_of_the_bar(cx: &mut TestAppContext) {
    let name = "From the last seat of the long table under the window of the yard";
    let (mut bench, folder) = two(&[(name, TABLE, 35.0)], cx);
    let kept = the_only(&folder);
    // In its tab, the view is as wide as the window.
    bench.press("enter");
    // `Before` is there too.
    bench.tries(SEAT, 1.0);
    bench.settle();
    bench.lists_views();
    bench.click(&row(&kept));
    // And what keeps the other way to see textures, beside the longer of the two words.
    fs::write(folder.join(FILE), "[render]\ntextures = \"sharp\"\n").unwrap();
    bench.rules_change();
    bench.press("i");
    let widths = [
        330.0, 354.0, 355.0, 509.0, 510.0, 544.0, 545.0, 584.0, 585.0, 799.0, 800.0, 979.0, 980.0,
    ];
    for width in widths
        .into_iter()
        .chain([1129.0, 1130.0, 1254.0, 1255.0, 1310.0])
    {
        bench.cx.simulate_resize(size(px(width), px(600.0)));
        bench.settle();
        // The points, then the sizes, the light and the middle leave their place first, for the menu.
        let ends: &[&'static str] = match width < 510.0 {
            true => &[],
            false => &["sizes", "inside", "turn-light", "centre"],
        };
        let points = (width >= 585.0).then_some(&"points");
        // It has the command of the picture, whatever room there is.
        let more = ["bar-more"];
        let views = match width < 800.0 {
            true => "view",
            false => "view-top",
        };
        // In the narrowest, what keeps how textures look leaves its place too.
        let keep = (width >= 355.0).then_some(&"pixels-keep");
        let line = [views, "eye-level-split", "before"];
        let line = line.iter().chain(keep);
        let line = line.chain(&["pixels", "compare", "reference"]);
        let line = line.chain(points).chain(ends).chain(&more);
        let mut end = px(0.0);
        for id in line {
            let bounds = bench.cx.update(|window, _| window.find(*id).bounds());
            assert!(bounds.left() >= end, "{width}, {id}: {bounds:?}, {end:?}");
            end = bounds.right();
        }
        // The last button is at the edge that the bar keeps.
        assert!(end <= px(width - 6.0), "{width}: {end:?}");
    }
}

#[gpui_kit::test]
fn a_view_is_renamed_and_deleted(cx: &mut TestAppContext) {
    let kept = [("Counter", COUNTER, 0.0), ("Seated", TABLE, 35.0)];
    let (mut bench, folder) = two(&kept, cx);
    let seated = views(&folder).remove(1);
    let (text, row) = (text_of(&folder, &seated), row(&seated));
    let field = format!("{row}-rename");
    bench.lists_views();
    bench.click(&row);
    assert_eq!(bench.button(), "Seated");

    // By the key, in its row. Never two views of one name, nor one that is there without any.
    bench.press("shift-e");
    bench.press("f2");
    assert!(bench.sees(&field), "no name is asked");
    for name in ["counter", "Front"] {
        bench.press("ctrl-a");
        bench.write(name);
        bench.press("enter");
        assert!(bench.sees(&format!("{field}-refused")), "{name}");
        assert_eq!(text_of(&folder, &seated), text);
    }
    bench.press("escape");
    assert!(!bench.sees(&field) && bench.sees(&row));
    bench.press("f2");
    bench.write("On a chair");
    bench.press("enter");
    let renamed = views(&folder).remove(1);
    assert_eq!(
        (&*renamed.name, &renamed.file),
        ("On a chair", &seated.file)
    );
    assert!(
        bench
            .toasts()
            .contains(&"Seated is now On a chair".to_owned())
    );
    bench.press("escape");
    assert!(!bench.sees(&row));
    assert_eq!(bench.button(), "On a chair");
    // It goes back to the byte.
    bench.press("ctrl-z");
    assert_eq!(text_of(&folder, &seated), text);
    assert_eq!(bench.button(), "Seated");

    // By its menu.
    bench.lists_views();
    bench.click(&format!("{row}-more"));
    bench.click("of-view-rename");
    bench.write("At the table");
    bench.press("enter");
    assert_eq!(views(&folder)[0].name, "At the table");
    bench.press("escape");
    bench.undoes();
    assert_eq!(text_of(&folder, &seated), text);

    // What is worn stays, without its name.
    bench.press("shift-e");
    bench.press("delete");
    assert_eq!(the_only(&folder).name, "Counter");
    assert!(bench.toasts().contains(&"Seated deleted".to_owned()));
    bench.press("escape");
    assert_eq!((bench.eyes(), bench.button()), (Some(TABLE), USUAL.into()));
    bench.undoes();
    assert_eq!(text_of(&folder, &seated), text);
    assert_eq!(bench.button(), "Seated");

    // The usual one is of no file.
    bench.press("shift-e");
    bench.press("home");
    bench.press("delete");
    bench.press("f2");
    assert_eq!(views(&folder).len(), 2);
    assert!(!bench.sees("eyes-usual-rename"));
}

#[gpui_kit::test]
fn keeping_over_a_view_asks(cx: &mut TestAppContext) {
    let (mut bench, folder) = two(&[("Seated", TABLE, 35.0)], cx);
    let text = text_of(&folder, &the_only(&folder));
    bench.lists_views();
    bench.click(&row(&the_only(&folder)));
    bench.does(Act::Eyes(COUNTER));
    // The name of the one it comes from is there: it is not to be typed again.
    bench.click("eye-keep");
    assert_eq!(bench.label("eye-name-do"), "Replace");
    bench.press("ctrl-a");
    bench.write("Bar");
    assert_eq!(bench.label("eye-name-do"), "Keep");
    bench.press("ctrl-a");
    bench.write("eye level");
    assert!(bench.sees("eye-name-refused"));
    bench.press("ctrl-a");
    bench.write("seated");
    assert_eq!(bench.label("eye-name-do"), "Replace");
    bench.press("enter");
    let over = the_only(&folder);
    assert_eq!((&*over.name, over.eyes), ("Seated", COUNTER));
    assert_eq!(bench.button(), "Seated");
    bench.press("ctrl-z");
    assert_eq!(text_of(&folder, &over), text);
    assert_eq!(
        (bench.eyes(), bench.button()),
        (Some(COUNTER), USUAL.into())
    );

    // One that came since, and that the window does not know of yet, is not written over.
    project(&folder).keep("Bar", TABLE, 0.0, false).unwrap();
    bench.click("eye-keep");
    bench.press("ctrl-a");
    bench.write("bar");
    assert_eq!(bench.label("eye-name-do"), "Keep");
    bench.press("enter");
    let all = views(&folder);
    assert_eq!((all.len(), all[0].eyes), (2, TABLE));
    let refused = "bar was not kept | Another view has this name.";
    assert!(bench.toasts().contains(&refused.to_owned()));
    // The window knows of it now.
    bench.click("eye-keep");
    assert_eq!(bench.label("eye-name-do"), "Replace");
}
