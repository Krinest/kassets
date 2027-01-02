//! What is tried is kept in the project when the user asks for it, and only then. All is done by the
//! keys and by the pointer, and read again on the disk.

use kassets_core::changes::{Changes, Said};
use kassets_core::variants::{Variant, Variants};
use kassets_core::watch;

use super::again::paint;
use super::kept::{BACK, SEAT, chair, dressed, files, on_disk, on_the_textures};
use super::*;
use crate::window::tests::difference;

/// The variants of the project, by their names.
pub(super) fn variants(model: &Path) -> Vec<Variant> {
    let folder = Folder::open(model.parent().unwrap()).unwrap();
    let variants = Variants::of(&folder).unwrap();
    let listed = variants.list().unwrap().variants;
    let all = listed.iter().map(|it| variants.open(&it.file).unwrap());
    let mut all: Vec<Variant> = all.collect();
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

pub(super) fn the_only(model: &Path) -> Variant {
    let mut all = variants(model);
    assert_eq!(all.len(), 1);
    all.remove(0)
}

/// What a variant is: its file, its name, and what it looks like.
fn said(variant: &Variant) -> (&str, &str, &Changes) {
    (&variant.file, &variant.name, &variant.changes)
}

pub(super) fn path_of(model: &Path, variant: &Variant) -> PathBuf {
    let folder = model.with_file_name("kassets").join("variants");
    folder.join(format!("{}.toml", variant.file))
}

impl Bench {
    /// Keeps what is seen under a name that is typed.
    pub(super) fn keeps(&mut self, button: &str, name: &str) {
        self.click(button);
        assert!(self.sees("part-name-field"), "no name is asked");
        self.write(name);
        self.press("enter");
        assert!(!self.sees("part-name-field"), "a name is still asked");
    }

    /// What is worn, as the button of the list says it.
    pub(super) fn worn(&mut self) -> String {
        self.label("variant-pill")
    }

    /// Chooses in the list over the view: a variant, or the model as it was opened.
    pub(super) fn wears(&mut self, variant: Option<&Variant>) {
        self.click("variant-pill");
        self.click(&row_of(variant));
    }

    /// How many rows of the list of the parts have a dot.
    fn dots(&mut self) -> usize {
        self.cx.update(|window, _| {
            let rows = 0..64_usize;
            rows.filter(|row| window.try_find(("part-dot", *row)).is_some())
                .count()
        })
    }

    /// The watch says that something was written among the variants.
    pub(super) fn variants_changed(&mut self) {
        self.changed(&watch::Changes {
            variants: true,
            ..watch::Changes::default()
        });
        self.settle();
    }
}

pub(super) fn row_of(variant: Option<&Variant>) -> String {
    let file = variant.map_or("as-opened", |variant| &variant.file);
    format!("variant-{file}")
}

#[gpui_kit::test]
fn a_trial_is_kept_under_a_name(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let before = content(file.parent().unwrap());
    bench.press("p");
    bench.tries(SEAT, 0.5);
    bench.pass(250);
    let tried = bench.tried();
    // Nothing is in the project before it is asked for.
    assert_eq!(content(file.parent().unwrap()), before);
    assert!(bench.is_dotted(&file));
    assert!(bench.sees("part-unkept"));

    // Giving up the name changes nothing.
    bench.click("part-keep");
    bench.write("Bl");
    bench.press("escape");
    assert!(!bench.sees("part-name-field"));
    assert_eq!(content(file.parent().unwrap()), before);

    bench.keeps("part-keep", "Blue seat");
    let kept = the_only(&file);
    assert_eq!((kept.name.as_str(), &kept.changes), ("Blue seat", &tried));
    let path = format!("kassets/variants/{}.toml", kept.file);
    assert_eq!(bench.toasts(), [format!("Blue seat kept | {path}")]);
    // It is worn, and nothing is left to keep.
    assert_eq!(bench.worn(), "Variant: Blue seat");
    assert_eq!(bench.tried(), tried);
    assert!(!bench.is_dotted(&file));
    assert!(!bench.sees("part-keep") && !bench.sees("part-as-new"));
    // Once kept, no part says that it is changed.
    assert!(!bench.sees("part-unkept"));
    assert_eq!(bench.dots(), 0);
    bench.rest();
    assert_eq!(files(&bench.home), 0);

    // The model is as it was opened again.
    bench.wears(None);
    assert_eq!(bench.worn(), "Variant: As opened");
    assert!(bench.tried().is_empty() && !bench.is_dotted(&file));
    // What is tried on it has its name.
    bench.tries(BACK, 0.25);
    assert_eq!(bench.worn(), "Variant: Not kept, changed");
    assert_eq!(the_only(&file).changes, tried);
}

#[gpui_kit::test]
fn a_changed_variant_is_kept_over_or_as_new(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.press("p");
    bench.tries(SEAT, 0.5);
    bench.keeps("part-keep", "Blue");
    let first = the_only(&file);

    // The arrow goes back to what is kept.
    bench.tries(BACK, 0.25);
    assert_eq!(bench.worn(), "Variant: Blue, changed");
    // What the variant changes and nobody touched since has no dot.
    assert!(bench.sees("part-unkept"));
    let tried = bench.dots();
    assert!(tried > 0);
    assert!(bench.is_dotted(&file));
    assert_eq!(said(&the_only(&file)), said(&first));
    bench.click("part-all");
    assert_eq!(bench.tried(), first.changes);
    assert!(!bench.sees("part-unkept"));
    assert_eq!(bench.dots(), 0);
    assert_eq!(bench.worn(), "Variant: Blue");
    assert!(!bench.is_dotted(&file));

    // Over it, without a name.
    bench.tries(BACK, 0.25);
    let tried = bench.tried();
    bench.click("part-keep");
    assert!(!bench.sees("part-name-field"));
    let second = the_only(&file);
    assert_eq!((&second.file, &second.name), (&first.file, &first.name));
    assert_eq!(second.changes, tried);
    assert_eq!(bench.worn(), "Variant: Blue");

    // As new, the first one stays as it was kept.
    bench.tries(SEAT, 0.75);
    let tried = bench.tried();
    bench.keeps("part-as-new", "Red");
    let all = variants(&file);
    let [blue, red] = &all[..] else {
        panic!("{all:?}");
    };
    assert_eq!(said(blue), said(&second));
    assert_eq!((red.name.as_str(), &red.changes), ("Red", &tried));
    assert_eq!(bench.worn(), "Variant: Red");
    bench.wears(Some(blue));
    assert_eq!(bench.worn(), "Variant: Blue");
    assert_eq!(bench.tried(), second.changes);
    assert!(!bench.is_dotted(&file));
}

#[gpui_kit::test]
fn a_name_that_is_there_asks_to_replace(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.press("p");
    bench.tries(SEAT, 0.5);
    bench.keeps("part-keep", "Écru");
    let first = the_only(&file);
    bench.wears(None);
    bench.tries(BACK, 0.25);
    let tried = bench.tried();

    bench.click("part-keep");
    assert_eq!(bench.label("part-name-do"), "Keep");
    // Nobody would tell these two apart in the list.
    bench.write("ecru");
    assert_eq!(bench.label("part-name-do"), "Replace");
    assert_eq!(said(&the_only(&file)), said(&first));
    bench.write("s");
    assert_eq!(bench.label("part-name-do"), "Keep");
    bench.press("backspace");
    bench.press("enter");
    let kept = the_only(&file);
    assert_eq!((&kept.file, &kept.name), (&first.file, &first.name));
    assert_eq!(kept.changes, tried);
    assert_eq!(bench.worn(), "Variant: Écru");
}

#[gpui_kit::test]
fn the_variant_pointed_at_is_worn(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.draw_whole();
    bench.press("p");
    bench.settle();
    let plain = bench.screen.picture();
    bench.tries(SEAT, 1.0);
    bench.keeps("part-keep", "Metal");
    let metal = the_only(&file);
    let kept = bench.screen.picture();
    assert!(difference(&plain, &kept) > 0.0);
    bench.wears(None);
    bench.rest();
    assert_eq!(difference(&plain, &bench.screen.picture()), 0.0);

    let before = content(file.parent().unwrap());
    let point_at = |bench: &mut Bench, row: String| {
        let row = SharedString::from(row);
        bench.cx.update(|window, cx| window.hover(row, cx));
        bench.settle();
    };
    bench.click("variant-pill");
    point_at(&mut bench, row_of(Some(&metal)));
    assert_eq!(difference(&kept, &bench.screen.picture()), 0.0);
    // It is only looked at.
    assert_eq!(bench.worn(), "Variant: As opened");
    assert!(bench.tried().is_empty() && !bench.is_dotted(&file));
    bench.press("escape");
    assert_eq!(difference(&plain, &bench.screen.picture()), 0.0);
    assert_eq!(bench.worn(), "Variant: As opened");
    bench.rest();
    assert_eq!(content(file.parent().unwrap()), before);
    assert_eq!(files(&bench.home), 0);

    // What is tried on the model is still there after another one was looked at, and worn.
    bench.tries(BACK, 0.25);
    let tried = bench.tried();
    bench.click("variant-pill");
    point_at(&mut bench, row_of(Some(&metal)));
    bench.press("escape");
    assert_eq!(bench.tried(), tried);
    bench.wears(Some(&metal));
    assert_eq!(bench.tried(), metal.changes);
    assert!(bench.is_dotted(&file), "the one of the model is not kept");
    bench.wears(None);
    assert_eq!(bench.tried(), tried);
}

#[gpui_kit::test]
fn a_texture_from_elsewhere_is_copied_when_it_is_kept(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let away = tempfile::tempdir().unwrap();
    let away = fs::canonicalize(away.path()).unwrap();
    let blue = away.join("blue.png");
    fs::create_dir_all(&away).unwrap();
    paint(&blue, [30, 30, 200]);
    on_the_textures(&mut bench);
    let take = |library: &mut Library, cx: &mut Context<Library>| {
        let blue = blue.clone();
        library
            .view
            .update(cx, |view, cx| view.take_elsewhere(blue, cx));
    };
    bench.library.update(&mut bench.cx, take);
    bench.settle();
    dressed(&mut bench);
    let tried = bench.tried();
    let project = file.with_file_name("kassets");
    assert!(!project.exists());

    // Without its file, it is not kept, and what is tried stays.
    let hidden = away.join("hidden.png");
    fs::rename(&blue, &hidden).unwrap();
    bench.keeps("part-keep", "Blue");
    let told = bench.toasts();
    assert!(told[0].starts_with("Blue was not kept | "), "{told:?}");
    assert!(!project.exists(), "something is left of it");
    assert_eq!(bench.tried(), tried);
    assert!(bench.is_dotted(&file));

    // The name is not to be typed again.
    fs::rename(&hidden, &blue).unwrap();
    bench.click("part-keep");
    bench.press("enter");
    let kept = the_only(&file);
    assert_eq!(kept.name, "Blue");
    let worn = kept.changes.iter().filter_map(|(_, is)| is.texture.clone());
    let worn: Vec<_> = worn.filter_map(Said::value).collect();
    assert!(!worn.is_empty());
    for copy in worn.iter().flat_map(|worn| worn.files().values()) {
        assert!(!copy.is_elsewhere());
        let copy = file.with_file_name(copy.path());
        assert_eq!(fs::read(copy).unwrap(), fs::read(&blue).unwrap());
    }
    // Nothing of this machine is in the project, and the copy is said.
    let text = fs::read_to_string(path_of(&file, &kept)).unwrap();
    assert!(!text.contains(&*away.to_string_lossy()), "{text}");
    let copies = "Blue kept | Copied in kassets/textures/blue-";
    assert!(bench.toasts().iter().any(|said| said.starts_with(copies)));
    assert_eq!(bench.tried(), kept.changes);

    // The copy goes with what brought it. The keys are for the search of the textures.
    bench.click("part-undo");
    assert!(!project.exists());
    assert_eq!(bench.tried(), tried);
}

#[gpui_kit::test]
fn each_of_them_can_be_undone(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.press("p");
    bench.tries(SEAT, 0.5);
    let tried = bench.tried();
    // A new one, by the message.
    bench.keeps("part-keep", "Blue");
    bench.click("toast-1-action");
    assert!(variants(&file).is_empty());
    assert!(!file.with_file_name("kassets").exists());
    assert!(!bench.sees("variant-pill") && bench.sees("part-keep"));
    assert_eq!(bench.tried(), tried);
    assert!(bench.is_dotted(&file));
    bench.pass(250);
    assert_eq!(on_disk(&bench.home, &file), tried);

    // The steps of before are there again.
    bench.press("ctrl-z");
    assert!(bench.tried().is_empty());
    bench.press("ctrl-shift-z");
    assert_eq!(bench.tried(), tried);

    // Over a variant, by the key: to the byte, with what a hand wrote there.
    bench.keeps("part-keep", "Blue");
    let path = path_of(&file, &the_only(&file));
    let text = fs::read_to_string(&path).unwrap() + "\n# A word of mine.\n";
    fs::write(&path, &text).unwrap();
    bench.variants_changed();
    bench.tries(BACK, 0.25);
    let over = bench.tried();
    bench.click("part-keep");
    assert_ne!(fs::read_to_string(&path).unwrap(), text);
    bench.press("ctrl-z");
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    assert_eq!(bench.tried(), over);
    assert_eq!(bench.worn(), "Variant: Blue, changed");

    // Not over what somebody else wrote since.
    bench.click("part-keep");
    let other = fs::read_to_string(&path).unwrap() + "# Somebody else.\n";
    fs::write(&path, &other).unwrap();
    bench.press("ctrl-z");
    assert_eq!(fs::read_to_string(&path).unwrap(), other);
    let nothing = "Nothing was undone | It was changed elsewhere since.".to_owned();
    assert!(bench.toasts().contains(&nothing), "{:?}", bench.toasts());
}

#[gpui_kit::test]
fn without_a_variant_nothing_more_is_there(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.press("p");
    let is_plain = |bench: &mut Bench| {
        assert!(!bench.sees("variant-pill"));
        assert!(!bench.sees("part-as-new"));
        assert!(!file.with_file_name("kassets").exists());
    };
    is_plain(&mut bench);
    assert!(!bench.sees("part-keep"), "there is nothing to keep");
    // The keys ask nothing either.
    bench.press("ctrl-s");
    bench.press("ctrl-shift-s");
    assert!(!bench.sees("part-name-field"));

    bench.tries(SEAT, 0.5);
    is_plain(&mut bench);
    assert!(bench.sees("part-keep"));
    bench.click("part-all");
    is_plain(&mut bench);
    assert!(!bench.sees("part-keep"));
}

#[gpui_kit::test]
fn a_disk_that_refuses_leaves_the_trial(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.press("p");
    bench.tries(SEAT, 0.5);
    bench.keeps("part-keep", "Blue");
    let kept = the_only(&file);
    let path = path_of(&file, &kept);
    bench.tries(BACK, 0.25);
    let tried = bench.tried();

    let rights = |mode| fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
    rights(0o444);
    bench.press("ctrl-s");
    assert_eq!(said(&the_only(&file)), said(&kept));
    assert_eq!(bench.tried(), tried);
    assert_eq!(bench.worn(), "Variant: Blue, changed");
    let told = bench.toasts();
    assert!(told.iter().any(|it| it.starts_with("Blue was not kept | ")));

    rights(0o644);
    bench.press("ctrl-s");
    assert_eq!(the_only(&file).changes, tried);
    // It worked: the refusal is not said any more.
    let told = bench.toasts();
    assert!(!told.iter().any(|it| it.starts_with("Blue was not kept")));
}

#[gpui_kit::test]
fn what_somebody_else_writes_is_told_from_what_is_kept_here(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.press("p");
    bench.tries(SEAT, 0.5);
    bench.keeps("part-keep", "Blue");
    let kept = the_only(&file);
    let told = bench.toasts();
    bench.tries(BACK, 0.25);
    let tried = bench.tried();
    // The watch tells what this window wrote too.
    bench.variants_changed();
    assert_eq!(bench.worn(), "Variant: Blue, changed");
    assert_eq!(bench.tried(), tried);
    assert_eq!(bench.toasts(), told);
    bench.click("part-all");

    // Nothing is tried on it: it is as the other one wrote it.
    let folder = Folder::open(file.parent().unwrap()).unwrap();
    let project = Variants::of(&folder).unwrap();
    let changes = Changes::default();
    project.keep_over(&kept, &changes).unwrap();
    project.keep(&kept.model, "Green", &tried).unwrap();
    bench.variants_changed();
    assert_eq!(bench.worn(), "Variant: Blue");
    assert!(bench.tried().is_empty());
    let all = variants(&file);
    bench.wears(Some(&all[1]));
    assert_eq!(bench.worn(), "Variant: Green");

    // Something is tried on it: it is not written over in silence.
    bench.tries(SEAT, 0.75);
    let tried = bench.tried();
    let green = project.keep_over(&all[1], &changes).unwrap();
    bench.variants_changed();
    assert_eq!(bench.tried(), tried);
    // Another name is asked.
    bench.press("ctrl-s");
    assert!(bench.sees("part-name-field"));
    bench.press("escape");
    assert_eq!(said(&variants(&file)[1]), said(&green));
    assert_eq!(bench.tried(), tried);
}

#[gpui_kit::test]
fn what_is_tried_on_a_variant_is_there_at_the_next_start(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.press("p");
    bench.tries(SEAT, 0.5);
    bench.keeps("part-keep", "Blue");
    let kept = the_only(&file);
    bench.tries(BACK, 0.25);
    let tried = bench.tried();
    let home = bench.close();

    let mut bench = Bench::starts(home, file.parent().unwrap(), cx);
    assert!(bench.is_dotted(&file));
    assert_eq!(bench.tabs(), (vec!["chair".to_owned()], 0));
    bench.wears(Some(&kept));
    assert_eq!(bench.tried(), tried);
    assert_eq!(bench.worn(), "Variant: Blue, changed");
}

#[gpui_kit::test]
fn the_variant_that_was_worn_is_worn_again_at_the_next_start(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.press("p");
    bench.tries(SEAT, 0.5);
    bench.keeps("part-keep", "Blue");
    let blue = the_only(&file);
    bench.wears(None);
    bench.wears(Some(&blue));
    assert_eq!(bench.worn(), "Variant: Blue");
    bench.rest();
    let home = bench.close();

    let mut bench = Bench::starts(home, file.parent().unwrap(), cx);
    assert_eq!(bench.worn(), "Variant: Blue");
    // Worn as it was opened, it is left so.
    bench.wears(None);
    bench.rest();
    let home = bench.close();
    let mut bench = Bench::starts(home, file.parent().unwrap(), cx);
    assert_eq!(bench.worn(), "Variant: As opened");
    bench.wears(Some(&blue));
    bench.rest();
    let home = bench.close();

    // Gone meanwhile, it is the model as it is written, and nothing is said.
    fs::remove_file(path_of(&file, &blue)).unwrap();
    let mut bench = Bench::starts(home, file.parent().unwrap(), cx);
    assert_eq!(bench.worn(), "Variant: As opened");
    assert!(bench.toasts().is_empty(), "{:?}", bench.toasts());
}
