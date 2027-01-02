//! A variant that something else writes on the disk, by Git or by the command line: it is worn when
//! nothing is tried on it, and it is asked otherwise. Nothing is kept over what was not seen, and what
//! was tried is never lost.

use kassets_core::changes::{Changes, Said, Settings, Share, Target};
use kassets_core::variants::{Variant, Variants};

use super::keeping::{path_of, the_only, variants};
use super::kept::{BACK, SEAT, chair, files, on_disk};
use super::settings::{STOOL, stool};
use super::*;

/// The line that asks, over the picture.
const ASKS: &str = "variant-moved";

/// What another one writes there.
fn metal(part: &str, share: f32) -> Changes {
    let mut changes = Changes::default();
    let settings = Settings {
        metallic: Some(Said::To(Share::new(share).unwrap())),
        ..Settings::default()
    };
    changes.put(Target::Object(part.to_owned()), settings);
    changes
}

/// Another one writes over a variant: a colleague, by Git, or the command line.
fn another_writes(model: &Path, variant: &Variant, changes: &Changes) -> Variant {
    let folder = Folder::open(model.parent().unwrap()).unwrap();
    let project = Variants::of(&folder).unwrap();
    let as_it_is = project.open(&variant.file).unwrap();
    project.keep_over(&as_it_is, changes).unwrap()
}

impl Bench {
    /// What is asked of the variant that is worn, if anything is.
    fn is_asked_of(&mut self) -> Option<String> {
        self.sees(ASKS).then(|| self.label(ASKS))
    }

    /// Keeps `Blue`, made of metal, and tries something else on it.
    fn blue(&mut self, file: &Path) -> (Variant, Changes) {
        self.has_its_panel();
        self.tries(SEAT, 0.5);
        self.keeps("part-keep", "Blue");
        let blue = the_only(file);
        self.tries(BACK, 0.25);
        self.rest();
        (blue, self.tried())
    }

    /// Nothing was said since `told`, some of which may have gone.
    fn says_no_more(&self, told: &[String]) {
        let now = self.toasts();
        assert!(now.iter().all(|said| told.contains(said)), "{now:?}");
    }

    fn says(&self, what: &str) -> bool {
        self.toasts().iter().any(|said| said == what)
    }
}

const CHANGED: &str = "Blue changed on the disk";

#[gpui_kit::test]
fn a_variant_changed_by_another_is_worn(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let (blue, _) = bench.blue(&file);
    bench.click("part-all");
    let told = bench.toasts();

    let theirs = metal(BACK, 0.75);
    another_writes(&file, &blue, &theirs);
    bench.variants_changed();
    assert_eq!(bench.tried(), theirs);
    assert_eq!(bench.worn(), "Variant: Blue");
    assert_eq!(bench.is_asked_of(), None);
    assert!(!bench.is_dotted(&file));
    bench.says_no_more(&told);
    // It was seen: it can be kept over.
    bench.tries(SEAT, 1.0);
    let tried = bench.tried();
    bench.press("ctrl-s");
    assert_eq!(the_only(&file).changes, tried);
}

#[gpui_kit::test]
fn a_variant_changed_on_both_sides_asks(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let (blue, tried) = bench.blue(&file);
    let told = bench.toasts();
    let theirs = metal(BACK, 0.75);
    another_writes(&file, &blue, &theirs);
    bench.variants_changed();
    assert_eq!(bench.is_asked_of().as_deref(), Some(CHANGED));
    // Nothing else is said, and the trial goes on.
    bench.says_no_more(&told);
    assert_eq!(bench.tried(), tried);
    assert_eq!(bench.worn(), "Variant: Blue, changed");
    bench.tries(SEAT, 0.75);
    let tried = bench.tried();
    assert_eq!(bench.is_asked_of().as_deref(), Some(CHANGED));

    // Taken, in one step that is undone.
    bench.click("variant-take");
    assert_eq!(bench.tried(), theirs);
    assert_eq!(bench.is_asked_of(), None);
    assert_eq!(bench.worn(), "Variant: Blue");
    assert!(!bench.is_dotted(&file));
    bench.rest();
    assert_eq!(files(&bench.home), 0);
    bench.press("ctrl-z");
    assert_eq!(bench.tried(), tried);
    // It was seen meanwhile.
    assert_eq!(bench.is_asked_of(), None);
    assert!(bench.is_dotted(&file) && bench.sees("part-keep"));

    // Kept beside: theirs stays as they wrote it.
    let theirs = metal(BACK, 0.5);
    another_writes(&file, &blue, &theirs);
    bench.variants_changed();
    bench.keeps("variant-mine", "Red");
    let all = variants(&file);
    let changes: Vec<_> = all
        .iter()
        .map(|it| (it.name.as_str(), &it.changes))
        .collect();
    assert_eq!(changes, [("Blue", &theirs), ("Red", &tried)]);
    assert_eq!(bench.worn(), "Variant: Red");
    assert_eq!(bench.is_asked_of(), None);
    assert!(!bench.is_dotted(&file));
    // Taken back, it is asked again.
    bench.press("ctrl-z");
    assert_eq!(the_only(&file).changes, theirs);
    assert_eq!(bench.tried(), tried);
    assert_eq!(bench.worn(), "Variant: Blue, changed");
    assert_eq!(bench.is_asked_of().as_deref(), Some(CHANGED));
}

#[gpui_kit::test]
fn the_same_change_on_both_sides_is_no_question(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let (blue, tried) = bench.blue(&file);
    let path = path_of(&file, &blue);
    let text = fs::read(&path).unwrap();
    another_writes(&file, &blue, &tried);
    bench.variants_changed();
    assert_eq!(bench.is_asked_of(), None);
    assert_eq!(bench.tried(), tried);
    assert_eq!(bench.worn(), "Variant: Blue");
    assert!(!bench.is_dotted(&file));
    bench.rest();
    assert_eq!(files(&bench.home), 0);

    // A branch that is left, then taken again.
    fs::write(&path, &text).unwrap();
    bench.variants_changed();
    bench.tries(BACK, 1.0);
    another_writes(&file, &blue, &metal(BACK, 0.75));
    bench.variants_changed();
    assert_eq!(bench.is_asked_of().as_deref(), Some(CHANGED));
    fs::write(&path, &text).unwrap();
    bench.variants_changed();
    assert_eq!(bench.is_asked_of(), None);

    // Another name is no other change.
    let folder = Folder::open(file.parent().unwrap()).unwrap();
    let project = Variants::of(&folder).unwrap();
    project.rename(&the_only(&file), "Navy").unwrap();
    bench.variants_changed();
    assert_eq!(bench.is_asked_of(), None);
    assert_eq!(bench.worn(), "Variant: Navy, changed");
    let tried = bench.tried();
    bench.press("ctrl-s");
    let kept = the_only(&file);
    assert_eq!((kept.name.as_str(), &kept.changes), ("Navy", &tried));
}

#[gpui_kit::test]
fn nothing_is_kept_over_what_was_not_seen(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let (blue, tried) = bench.blue(&file);
    let path = path_of(&file, &blue);
    // Nobody told the window: it is seen as it is kept.
    another_writes(&file, &blue, &metal(BACK, 0.75));
    let theirs = fs::read(&path).unwrap();
    bench.press("ctrl-s");
    assert_eq!(fs::read(&path).unwrap(), theirs);
    assert_eq!(bench.tried(), tried);
    assert_eq!(bench.is_asked_of().as_deref(), Some(CHANGED));

    // From then on, `Keep` asks for another name, and theirs is not one.
    assert!(!bench.sees("part-keep") && bench.sees("part-as-new"));
    let refuses = |bench: &mut Bench| {
        bench.press("ctrl-s");
        assert!(bench.sees("part-name-field"), "no name is asked");
        bench.write("blue");
        bench.press("enter");
        assert!(bench.sees("part-name-field"), "it was kept");
        bench.press("escape");
        assert_eq!(fs::read(&path).unwrap(), theirs);
    };
    refuses(&mut bench);

    // So it is at the next start, and at the one after it, whatever is tried between them.
    for share in [0.75, 1.0] {
        bench.tries(SEAT, share);
        let tried = bench.tried();
        bench.rest();
        let home = bench.close();
        bench = Bench::starts(home, file.parent().unwrap(), cx);
        bench.has_its_panel();
        bench.wears(Some(&blue));
        assert_eq!(bench.tried(), tried);
        assert_eq!(bench.is_asked_of().as_deref(), Some(CHANGED));
        refuses(&mut bench);
    }
}

#[gpui_kit::test]
fn a_variant_changed_while_the_window_was_closed_asks(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let (blue, tried) = bench.blue(&file);
    let home = bench.close();
    let theirs = metal(BACK, 0.75);
    another_writes(&file, &blue, &theirs);
    let mut bench = Bench::starts(home, file.parent().unwrap(), cx);
    // What was worn comes back at the start: the window asks once the variants are read, after the
    // model.
    bench.wait_to_see(ASKS);
    assert_eq!(bench.tried(), tried);
    assert_eq!(bench.is_asked_of().as_deref(), Some(CHANGED));
    bench.click("variant-take");
    assert_eq!(bench.tried(), theirs);
    assert!(!bench.is_dotted(&file));
    bench.rest();
    assert_eq!(files(&bench.home), 0);
}

#[gpui_kit::test]
fn a_variant_that_was_removed_leaves_its_trial(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let (blue, tried) = bench.blue(&file);
    let path = path_of(&file, &blue);
    let text = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    bench.variants_changed();
    // It was the only one: there is no list any more. What is seen does not change.
    assert!(!bench.sees("variant-pill"));
    assert_eq!(bench.is_asked_of(), None);
    assert_eq!(bench.tried(), tried);
    assert!(bench.is_dotted(&file) && bench.sees("part-keep"));
    let gone = "Blue is not there any more | What was tried on it is on the model now, not kept.";
    assert!(bench.says(gone), "{:?}", bench.toasts());
    bench.rest();
    assert_eq!(on_disk(&bench.home, &file), tried);
    assert_eq!(files(&bench.home), 1);
    // With its steps.
    bench.press("ctrl-z");
    assert_eq!(bench.tried(), blue.changes);
    bench.press("ctrl-shift-z");

    // The model has a trial of its own: neither takes the place of the other.
    fs::write(&path, &text).unwrap();
    bench.variants_changed();
    assert_eq!(bench.tried(), tried);
    bench.wears(Some(&blue));
    bench.tries(SEAT, 1.0);
    let on_blue = bench.tried();
    bench.rest();
    fs::remove_file(&path).unwrap();
    bench.variants_changed();
    assert_eq!(bench.tried(), tried);
    let waits = "Blue is not there any more | What was tried on it waits: something else is tried \
                 on the model.";
    assert!(bench.says(waits), "{:?}", bench.toasts());
    bench.rest();
    assert_eq!(files(&bench.home), 2);

    // It takes the place once it is free.
    bench.click("part-all");
    bench.rest();
    let home = bench.close();
    let mut bench = Bench::starts(home, file.parent().unwrap(), cx);
    assert_eq!(bench.tried(), on_blue);
    assert!(bench.is_dotted(&file));
    bench.rest();
    assert_eq!(files(&bench.home), 1);
    assert_eq!(on_disk(&bench.home, &file), on_blue);
}

#[gpui_kit::test]
fn a_variant_removed_while_the_window_was_closed_leaves_its_trial(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let (blue, tried) = bench.blue(&file);
    let home = bench.close();
    fs::remove_file(path_of(&file, &blue)).unwrap();
    let mut bench = Bench::starts(home, file.parent().unwrap(), cx);
    assert_eq!(bench.tried(), tried);
    assert!(bench.is_dotted(&file));
    assert!(!bench.sees("variant-pill"));
    let said = bench.toasts();
    let gone = "is not there any more | What was tried on it is on the model now, not kept.";
    assert!(said.iter().any(|it| it.ends_with(gone)), "{said:?}");
    // Thrown away, it does not come back.
    bench.has_its_panel();
    bench.click("part-all");
    bench.rest();
    assert_eq!(files(&bench.home), 0);
}

#[gpui_kit::test]
fn a_variant_that_cannot_be_read_is_not_gone(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let (blue, tried) = bench.blue(&file);
    let path = path_of(&file, &blue);
    let text = fs::read(&path).unwrap();
    // As Git leaves it when two people changed it.
    fs::write(&path, "<<<<<<< ours\nversion = 1\n").unwrap();
    bench.variants_changed();
    assert_eq!(bench.worn(), "Variant: Blue, changed");
    assert_eq!(bench.tried(), tried);
    bench.press("ctrl-s");
    assert_eq!(fs::read(&path).unwrap(), b"<<<<<<< ours\nversion = 1\n");
    fs::write(&path, &text).unwrap();
    bench.variants_changed();
    assert_eq!(bench.is_asked_of(), None);
    bench.press("ctrl-s");
    assert_eq!(the_only(&file).changes, tried);
}

#[gpui_kit::test]
fn a_branch_that_changes_them_all_is_one_look(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.has_its_panel();
    let names = ["Blue", "Green", "Red"];
    for name in names {
        bench.wears_as_opened();
        bench.tries(SEAT, 0.5);
        bench.keeps("part-keep", name);
        bench.tries(BACK, 0.25);
    }
    bench.rest();
    let all = variants(&file);
    let told = bench.toasts();
    for variant in &all {
        another_writes(&file, variant, &metal(BACK, 0.75));
    }
    bench.variants_changed();
    // Only the one that is looked at asks, and the others when they are.
    bench.says_no_more(&told);
    for variant in &all {
        bench.wears(Some(variant));
        let asked = format!("{} changed on the disk", variant.name);
        assert_eq!(bench.is_asked_of(), Some(asked));
    }

    for variant in &all {
        fs::remove_file(path_of(&file, variant)).unwrap();
    }
    bench.variants_changed();
    let told = bench.toasts();
    let gone = told
        .iter()
        .filter(|said| said.contains("not there any more"));
    let gone: Vec<_> = gone.collect();
    assert_eq!(gone.len(), 1, "{told:?}");
    assert!(gone[0].starts_with("3 variants are not there any more | "));
    bench.rest();
    assert_eq!(files(&bench.home), 3);
}

#[gpui_kit::test]
fn the_settings_of_a_script_are_asked_as_the_rest(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    let file = folder.join("a.kasset");
    bench.drags("width", &[0.4]);
    bench.keeps("part-keep", "Blue");
    let blue = the_only(&file);
    bench.click("setting-foot");
    bench.rests();
    let (tried, width) = (bench.tried(), bench.width());
    assert!(width > 1.0);

    // Theirs says no setting any more.
    another_writes(&file, &blue, &Changes::default());
    bench.variants_changed();
    bench.rests();
    assert_eq!(bench.is_asked_of().as_deref(), Some(CHANGED));
    assert_eq!((bench.tried(), bench.width()), (tried.clone(), width));
    bench.click("variant-take");
    bench.rests();
    assert_eq!((bench.width(), bench.choices().len()), (1.0, 0));
    assert_eq!(bench.is_asked_of(), None);
    bench.press("ctrl-z");
    bench.rests();
    assert_eq!((bench.tried(), bench.width()), (tried, width));
}

impl Bench {
    /// It is there again at the next start when it was not closed.
    fn has_its_panel(&mut self) {
        if !self.sees("part-undo") {
            self.press("p");
        }
    }

    /// The model as opened, when there is a list to choose it in.
    fn wears_as_opened(&mut self) {
        if self.sees("variant-pill") {
            self.wears(None);
        }
    }
}
