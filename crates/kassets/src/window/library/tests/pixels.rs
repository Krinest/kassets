//! How the textures look from close: tried in the window, kept for the project, and followed when
//! something else writes it.

use std::sync::atomic::Ordering;

use kassets_core::project::FILE;
use kassets_core::watch::Changes;
use kassets_render::Filter;

use super::grid::easel_bench;
use super::*;

const SHARP: &str = "[render]\ntextures = \"sharp\"\n";
const SMOOTH: &str = "[render]\ntextures = \"smooth\"\n";

impl Bench {
    fn textures(&mut self) -> String {
        self.label("pixels")
    }

    /// The watch says that `kassets.toml` was written.
    pub(super) fn rules_change(&mut self) {
        self.changed(&Changes {
            rules: true,
            ..Changes::default()
        });
        self.settle();
    }
}

fn text(folder: &Path) -> Option<String> {
    fs::read_to_string(folder.join(FILE)).ok()
}

/// A window on two models.
fn two(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("opened");
    fs::create_dir_all(&folder).unwrap();
    fs::copy(demo().join("chair.glb"), folder.join("a.glb")).unwrap();
    fs::copy(demo().join("chair_simple.glb"), folder.join("b.glb")).unwrap();
    (Bench::starts(home, &folder, cx), folder)
}

#[gpui_kit::test]
fn a_filter_that_is_tried_is_not_written(cx: &mut TestAppContext) {
    let (mut bench, folder) = two(cx);
    let before = content(&folder);
    assert_eq!(bench.textures(), "Smooth");
    assert!(!bench.sees("pixels-keep"));

    // By the key, then by the button. It is on every model, and nothing says a model is not kept.
    bench.press("i");
    assert_eq!(bench.textures(), "Sharp");
    assert!(bench.sees("pixels-keep") && !bench.sees("before"));
    bench.press("down");
    bench.wait("the other model", |bench| {
        bench.shown().as_deref() == Some("b")
    });
    bench.settle();
    assert_eq!(bench.textures(), "Sharp");
    bench.click("pixels");
    assert_eq!(bench.textures(), "Smooth");
    assert!(!bench.sees("pixels-keep"));
    bench.press("i");
    assert_eq!(content(&folder), before);

    // Kept, then taken back: what is seen stays, and is only tried again.
    bench.click("pixels-keep");
    assert_eq!(text(&folder).as_deref(), Some(SHARP));
    assert_eq!(bench.textures(), "Sharp");
    assert!(!bench.sees("pixels-keep"));
    let said = format!("The project has sharp textures | Written in {FILE}");
    assert!(bench.toasts().contains(&said), "{:?}", bench.toasts());
    bench.press("ctrl-z");
    assert_eq!(content(&folder).len(), before.len());
    assert_eq!(text(&folder), None);
    assert_eq!(bench.textures(), "Sharp");
    assert!(bench.sees("pixels-keep"));

    // A line that something else writes is followed, and what is tried against it is dropped.
    fs::write(folder.join(FILE), SHARP).unwrap();
    bench.rules_change();
    assert_eq!(bench.textures(), "Sharp");
    assert!(!bench.sees("pixels-keep"));
    fs::write(folder.join(FILE), SMOOTH).unwrap();
    bench.rules_change();
    assert_eq!(bench.textures(), "Smooth");
    assert!(!bench.sees("pixels-keep"));

    // One that is not understood is said, once, and is never written over.
    let wrong = "[render]\ntextures = \"crisp\"\n";
    fs::write(folder.join(FILE), wrong).unwrap();
    bench.rules_change();
    bench.rules_change();
    let said = |bench: &Bench| {
        let toasts = bench.toasts().into_iter();
        let said = toasts.filter(|said| said.starts_with("How textures look cannot be read"));
        said.collect::<Vec<_>>()
    };
    let all = said(&bench);
    assert!(all.len() == 1 && all[0].contains("line 2"), "{all:?}");
    assert_eq!(bench.textures(), "Smooth");
    bench.press("i");
    bench.click("pixels-keep");
    assert_eq!(text(&folder).as_deref(), Some(wrong));
    assert!(bench.sees("pixels-keep"));

    // Another folder has its own.
    let other = bench.folder("other", &[]);
    fs::copy(demo().join("chair_simple.glb"), other.join("c.glb")).unwrap();
    bench.open(&other);
    bench.wait("its model", |bench| bench.shown().is_some());
    bench.settle();
    assert_eq!(bench.textures(), "Smooth");
    assert!(!bench.sees("pixels-keep"));
}

#[gpui_kit::test]
fn the_pictures_of_the_library_follow_the_project(cx: &mut TestAppContext) {
    let (mut bench, easel) = easel_bench(None, cx);
    bench.calm(true);
    let folder = bench.folder("opened", &["a.glb", "b.glb"]);
    fs::write(folder.join(FILE), SHARP).unwrap();
    easel.allow(20);
    bench.open(&folder);
    let images = |bench: &Bench| {
        bench.read(|library| {
            let pictures = library.pictures.as_ref().unwrap();
            (pictures.made.len(), pictures.has_awaited())
        })
    };
    bench.wait_for_pictures("both", |bench| images(bench) == (2, false));
    // From the first one: none was made the other way before.
    assert_eq!(easel.made(), ["a", "b"]);
    assert!(easel.sharp.load(Ordering::Relaxed));

    fs::write(folder.join(FILE), SMOOTH).unwrap();
    bench.rules_change();
    bench.wait_for_pictures("the new ones", |bench| images(bench).0 == 4);
    assert_eq!(easel.made(), ["a", "b", "a", "b"]);
    assert!(!easel.sharp.load(Ordering::Relaxed));

    // What is not about the textures makes none again.
    fs::write(
        folder.join(FILE),
        format!("{SMOOTH}\n[scale]\n\"a.glb\" = 2\n"),
    )
    .unwrap();
    bench.rules_change();
    fs::write(folder.join(FILE), "").unwrap();
    bench.rules_change();
    assert_eq!(easel.made().len(), 4);

    // Those of the variants are drawn as the project says too.
    let textures = |bench: &Bench| bench.read(|library| library.varying.textures);
    assert_eq!(textures(&bench), Filter::Smooth);
    fs::write(folder.join(FILE), SHARP).unwrap();
    bench.rules_change();
    assert_eq!(textures(&bench), Filter::Sharp);
}
