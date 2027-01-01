//! What a model lost, a part or itself, is given to something else: said over the picture, written in
//! every variant by one click and read again on the disk, and taken back to the byte.

use kassets_core::changes::Target;
use kassets_core::watch::Changes;

use super::again::{left, saved};
use super::column::model;
use super::keeping::{path_of, variants};
use super::kept::{SEAT, chair};
use super::variants::{seats, those_of, tile};
use super::*;

/// The seat of the chair, once the file is exported again.
const NEW_SEAT: &str = "chair/frame/Seat";

fn object(path: &str) -> Target {
    Target::Object(path.to_owned())
}

/// What the files of all the variants hold.
fn texts(file: &Path) -> Vec<Vec<u8>> {
    let all = variants(file).into_iter();
    all.map(|variant| fs::read(path_of(file, &variant)).unwrap())
        .collect()
}

impl Bench {
    /// The chair is exported again, and its seat has another name of the same length.
    fn renames_the_seat(&mut self, file: &Path) {
        let mut bytes = fs::read(file).unwrap();
        let (name, other) = (b"\"seat\"", b"\"Seat\"");
        let found = bytes.windows(name.len()).enumerate();
        let found = found.filter(|(_, at)| at == name).map(|(at, _)| at);
        for at in found.collect::<Vec<usize>>() {
            bytes[at..at + name.len()].copy_from_slice(other);
        }
        fs::write(file, bytes).unwrap();
        let first = self.reading();
        self.changed(&saved(file));
        self.wait_for_another(first);
    }

    /// Two variants of the chair, the last one worn and changed since: all of them on its seat.
    pub(super) fn keeps_two(&mut self) {
        self.press("p");
        self.tries(SEAT, 0.5);
        self.keeps("part-keep", "Blue");
        self.tries(SEAT, 0.25);
        self.keeps("part-as-new", "Red");
        self.tries(SEAT, 0.75);
        self.pass(250);
        // The whole of the picture is left to what is said over it.
        self.press("p");
    }

    /// The file is moved in the folder. Its picture stays, and says that it is gone.
    pub(super) fn moves_the_file(&mut self, from: &Path, to: &Path) {
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::rename(from, to).unwrap();
        self.changed(&Changes {
            added: [to.to_owned()].into(),
            removed: [from.to_owned()].into(),
            ..Changes::default()
        });
        self.wait("the answer", Bench::holds_an_error);
        self.wait_for_the_absent();
        assert!(self.is_gone());
    }
}

#[gpui_kit::test]
fn a_lost_part_is_said_with_the_likely_one(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.tries(SEAT, 0.5);
    let tried = bench.tried();
    bench.renames_the_seat(&file);
    assert_eq!(bench.waiting(), [object(SEAT)]);
    // Over the picture, folded, and not by a message.
    assert!(bench.sees("waits") && bench.toasts().is_empty());
    bench.click("waits");
    assert!(bench.sees("waits-give-0"), "no part is proposed");
    assert!(bench.sees("waits-aim-0"), "no other part can be chosen");
    // It is only said.
    assert_eq!(bench.tried(), tried);
}

#[gpui_kit::test]
fn a_part_given_back_is_in_every_variant(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.keeps_two();
    let trial = bench.tried().get(&object(SEAT));
    let before = variants(&file);
    bench.renames_the_seat(&file);
    bench.click("waits");
    // The target waits for a part, and Escape gives it up.
    bench.click("waits-aim-0");
    assert_eq!(variants(&file)[0].changes, before[0].changes);
    bench.press("escape");
    bench.click("waits-give-0");

    let now = variants(&file);
    assert_eq!(now.len(), 2);
    for (now, before) in now.iter().zip(&before) {
        let (was, is) = (object(SEAT), object(NEW_SEAT));
        assert_eq!(now.changes.get(&is), before.changes.get(&was));
        assert!(now.changes.get(&was).is_empty(), "{}", now.name);
    }
    // What is tried and not kept goes with them, and is still only tried.
    assert_eq!(bench.tried().get(&object(NEW_SEAT)), trial);
    assert!(bench.waiting().is_empty() && bench.is_dotted(&file));
    assert_eq!(bench.worn(), "Variant: Red, changed");
    let said = "Given to Seat | In 2 variants, and in what is tried.".to_owned();
    assert!(bench.toasts().contains(&said), "{:?}", bench.toasts());
}

#[gpui_kit::test]
fn the_variants_of_a_model_that_is_gone_stay(cx: &mut TestAppContext) {
    let (mut bench, files) = seats(cx);
    let [armchair, _, stool] = &files;
    let red = those_of(armchair).pop().unwrap();
    let row = tile(armchair, &red);
    let before = texts(armchair);
    bench.click("column-variants");
    assert_eq!(bench.names(), ["Blue 2", "Blue 10", "Red", "Blue"]);

    fs::remove_file(armchair).unwrap();
    bench.changed(&left(armchair));
    bench.wait_for_the_absent();
    // After those of the models that are there.
    assert_eq!(bench.names(), ["Blue", "Blue 2", "Blue 10", "Red"]);
    bench.click(&row);
    bench.wait("the page", |bench| {
        bench.told().is_some() || bench.is_gone()
    });
    bench.settle();
    assert!(bench.sees("adrift"), "nothing is said of the model");
    // Two others are the same: neither is proposed as the one.
    assert!(!bench.sees("adrift-give"));
    assert_eq!(texts(armchair), before);

    // They go to another one together.
    bench.click("adrift-other");
    bench.click("adrift-models-stool.glb");
    let names = those_of(stool);
    let names: Vec<&str> = names.iter().map(|it| it.name.as_str()).collect();
    assert_eq!(names, ["Blue 10", "Blue 2", "Red"]);
    assert_eq!(bench.names(), ["Blue", "Blue 2", "Blue 10", "Red"]);
    assert_eq!(bench.chosen(), Some(stool.clone()));
}

#[gpui_kit::test]
fn a_model_that_moved_is_found_by_its_content(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.keeps_two();
    let before = texts(&file);
    let moved = file.with_file_name("kitchen").join("chair_02.glb");
    bench.moves_the_file(&file, &moved);
    assert!(bench.sees("adrift-give"), "the model is not found");
    // Nothing is given before it is asked.
    assert_eq!(texts(&file), before);

    bench.click("adrift-give");
    let all = variants(&file);
    assert_eq!(all.len(), 2);
    let real = fs::canonicalize(&moved).unwrap();
    assert!(all.iter().all(|variant| variant.model == real), "{all:?}");
    assert_eq!(bench.chosen(), Some(real));
    bench.wait("the model where it is", |bench| {
        bench.shown().as_deref() == Some("chair_02")
    });
    bench.settle();
    assert!(!bench.sees("adrift") && bench.sees("variant-pill"));
    // What was tried on one of them is there too.
    assert!(bench.is_dotted(&moved));
    bench.click("column-variants");
    assert_eq!(bench.names(), ["Blue", "Red"]);
}

#[gpui_kit::test]
fn each_of_them_can_be_undone(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.keeps_two();
    let tried = bench.tried();
    let own = fs::read(&file).unwrap();
    bench.renames_the_seat(&file);
    let before = texts(&file);
    bench.click("waits");
    bench.click("waits-give-0");
    assert_ne!(texts(&file), before);
    bench.press("ctrl-z");
    assert_eq!(texts(&file), before);
    assert_eq!(bench.tried(), tried);
    assert!(bench.sees("waits"), "the part is not said to be gone again");

    // The variants hold the number of the chair as it was: with another seat, it is another model.
    fs::write(&file, own).unwrap();
    let first = bench.reading();
    bench.changed(&saved(&file));
    bench.wait_for_another(first);
    let row = model(&fs::canonicalize(&file).unwrap());
    let moved = file.with_file_name("kitchen").join("chair_02.glb");
    bench.moves_the_file(&file, &moved);
    bench.click("adrift-give");
    let given = texts(&file);
    assert_ne!(given, before);
    bench.press("ctrl-z");
    assert_eq!(texts(&file), before);
    // They wait for their model again, in the library.
    bench.click("column-variants");
    assert_eq!(bench.names(), ["Blue", "Red"]);
    let red = variants(&file).pop().unwrap();
    bench.click(&format!("{row}#{}", red.file));
    bench.wait("the page", |bench| {
        bench.told().is_some() || bench.is_gone()
    });
    bench.settle();
    assert!(bench.sees("adrift-give"));
}
