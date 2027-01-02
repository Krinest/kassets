//! The line over the picture in a narrow window: what has no room goes into a menu at its end, from
//! where it is opened under that menu, by the mouse and by the keys.

use kassets_core::changes::{Changes, Said, Setting, Settings, Share, Target};
use kassets_core::project::FILE;
use kassets_core::variants::Variants;

use super::by_hand::tabs_to;
use super::line::kept;
use super::openers::has_keys;
use super::*;

/// A name that the line cannot say whole at 640.
const LONG: &str = "armchair with a high back and wide arms.glb";
/// What the line has that may go into its menu, by the ids of their buttons, first to last, and their
/// lines in the menu.
const FOLDING: [(&str, &str); 3] = [
    ("category", "line-more-category"),
    ("size-pill", "line-more-size"),
    ("variant-pill", "line-more-variant"),
];
/// All that the line has after the name.
const ENDS: [&str; 6] = [
    "variant-pill",
    "size-pill",
    "category",
    "favourite",
    "line-more",
    "panel-button",
];

/// A model with a long name, a variant, a size that is corrected and a category. A script has no
/// size to correct.
fn all_at_once(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("opened");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join(LONG);
    fs::copy(demo().join("chair.glb"), &file).unwrap();
    let project = format!("[categories]\n\"{LONG}\" = \"Seats\"\n\n[scale]\n\"{LONG}\" = 0.5\n");
    fs::write(folder.join(FILE), project).unwrap();
    let mut changes = Changes::default();
    let metal = Setting::Metallic(Said::To(Share::new(0.5).unwrap()));
    changes.put(Target::Model, Settings::default().with(metal));
    let variants = Variants::of(&Folder::open(&folder).unwrap()).unwrap();
    let model = fs::canonicalize(&file).unwrap();
    variants.keep(&model, "Brass", &changes).unwrap();
    let mut bench = Bench::starts(home, &folder, cx);
    bench.wait("the model", |bench| bench.shown().is_some());
    bench.settle();
    (bench, folder)
}

impl Bench {
    /// Whether it is drawn, with some room.
    fn is_drawn(&mut self, id: &str) -> bool {
        self.sees(id) && f32::from(self.bounds(id).size.width) > 0.0
    }

    /// The lines of the menu of the line, the menu closed again. Nothing when it is not there.
    fn in_line_menu(&mut self) -> Vec<&'static str> {
        if !self.sees("line-more") {
            return Vec::new();
        }
        self.click("line-more");
        let mut lines = Vec::new();
        for (_, line) in FOLDING {
            if self.sees(line) {
                lines.push(line);
            }
        }
        self.press("escape");
        lines
    }

    /// Each thing that may go is once, in the line or in its menu, and what is drawn is whole in it.
    #[track_caller]
    fn line_is_whole(&mut self, width: f32) -> Vec<&'static str> {
        let in_menu = self.in_line_menu();
        for (id, line) in FOLDING {
            let (is_drawn, is_in_menu) = (self.is_drawn(id), in_menu.contains(&line));
            assert_ne!(is_drawn, is_in_menu, "{width}: {id}, {in_menu:?}");
        }
        let start = self.bounds("line-name").left();
        for id in ENDS {
            if self.is_drawn(id) {
                let drawn = self.bounds(id);
                let is_in = drawn.left() >= start && drawn.right() <= px(width);
                assert!(is_in, "{width}: {id} is cut, {drawn:?}");
            }
        }
        let name = f32::from(self.bounds("line-name").size.width);
        assert!(name > 40.0, "{width}: the name has {name} pixels");
        in_menu
    }

    /// Opens a line of the menu of the line by the keys.
    fn opens_by_the_keys(&mut self, at: usize) {
        tabs_to(self, "line-more");
        self.press("enter");
        assert_eq!(self.expanded("line-more"), Some(true));
        for _ in 0..at {
            self.press("down");
        }
        self.press("enter");
    }
}

#[gpui_kit::test]
fn the_bar_of_a_model_is_whole_at_640_wide(cx: &mut TestAppContext) {
    let (mut bench, _) = all_at_once(cx);
    bench.resize(640.0, 800.0);
    assert!(
        !bench.line_is_whole(640.0).is_empty(),
        "nothing went into the menu"
    );
    assert!(bench.is_drawn("panel-button") && bench.is_drawn("line-more"));

    // What went into the menu opens from there, under it, and gives the keyboard back to it.
    let lists = ["variant-menu", "size-more-menu", "category-menu"];
    for (at, list) in lists.into_iter().enumerate() {
        bench.opens_by_the_keys(at);
        assert!(bench.sees(list), "{list} does not open by the keys");
        let (drawn, more) = (bench.bounds(list), bench.bounds("line-more"));
        assert!(drawn.top() >= more.bottom(), "{list} is not under the menu");
        assert!(drawn.right() <= px(640.0), "{list} is cut: {drawn:?}");
        bench.press("escape");
        assert!(!bench.sees(list), "{list} stays open");
        assert!(
            has_keys(&mut bench, "line-more"),
            "{list} kept the keyboard"
        );
    }

    // In its tab the line is the whole window: all is in it.
    bench.enters();
    assert_eq!(bench.tabs().1, 1);
    assert!(bench.line_is_whole(640.0).is_empty());
    assert!(!bench.sees("line-more"));
}

#[gpui_kit::test]
fn what_folds_is_in_the_menu_of_the_bar(cx: &mut TestAppContext) {
    let (mut bench, folder) = all_at_once(cx);
    // The category goes first, then the size, then the variant; each is in the line or in the menu.
    let order: Vec<&str> = FOLDING.iter().map(|(_, line)| *line).collect();
    let mut before = Vec::new();
    for width in (640..=1280).rev().step_by(40) {
        bench.resize(width as f32, 800.0);
        let in_menu = bench.line_is_whole(width as f32);
        assert_eq!(in_menu, order[..in_menu.len()], "{width}");
        // Nothing comes back out of the menu as the window narrows.
        assert!(in_menu.len() >= before.len(), "{width}: {in_menu:?}");
        before = in_menu;
    }
    assert_eq!(before, order, "at 640 all three are in the menu");

    // The lines are in the order they had in the line, with what each is now.
    bench.click("line-more");
    let lines = [
        ("line-more-variant", "Variants…"),
        ("line-more-size", "Size corrected ×0.5"),
        ("line-more-category", "Category…"),
    ];
    let tops = lines.map(|(id, word)| {
        let label = bench.label(id);
        assert!(label.starts_with(word), "{id}: {label}");
        bench.bounds(id).top()
    });
    assert!(tops.is_sorted(), "{tops:?}");
    bench.press("escape");

    // C opens the categories under the menu, where a new one is typed.
    bench.press("c");
    assert!(bench.sees("category-menu"));
    let (drawn, more) = (bench.bounds("category-menu"), bench.bounds("line-more"));
    assert!(
        drawn.top() >= more.bottom(),
        "the categories are not under the menu"
    );
    bench.write("Lights");
    bench.press("enter");
    bench.settle();
    let project = kept(&folder).unwrap();
    assert!(
        project.contains(&format!("\"{LONG}\" = \"Lights\"")),
        "{project}"
    );

    // The size is given back as its file from there: it has nothing more to say.
    bench.click("line-more");
    bench.click("line-more-size");
    assert!(bench.sees("size-more-menu"));
    let before = bench.reading();
    bench.click("size-as-file");
    bench.wait_for_another(before);
    bench.settle();
    assert!(!kept(&folder).unwrap().contains("0.5"));
    bench.click("line-more");
    assert!(!bench.sees("line-more-size"));
    bench.press("escape");

    // A window that is widened while a list is open gives it back its place in the line.
    bench.click("line-more");
    bench.click("line-more-variant");
    assert!(bench.sees("variant-menu"));
    bench.resize(1280.0, 800.0);
    assert!(bench.sees("variant-menu") && bench.is_drawn("variant-pill"));
    assert!(!bench.sees("line-more"));
    let (drawn, pill) = (bench.bounds("variant-menu"), bench.bounds("variant-pill"));
    assert!(
        drawn.top() >= pill.bottom(),
        "the variants are not under their pill"
    );
    bench.press("escape");
}

#[gpui_kit::test]
fn the_menu_of_the_size_says_the_same_under_more_and_on_its_pill(cx: &mut TestAppContext) {
    let (mut bench, _) = all_at_once(cx);
    bench.resize(640.0, 800.0);
    bench.opens_by_the_keys(1);
    assert_eq!(bench.label("size-of"), "Sizes…");
    bench.press("escape");
    bench.press("escape");
    bench.resize(1280.0, 800.0);
    bench.click("size-pill");
    assert_eq!(bench.label("size-of"), "Sizes…");
}
