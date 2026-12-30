//! The models of a project are its scripts: the files that no script made are apart. What changes on
//! the disk is said by the test.

use super::again::{came, left};
use super::column::model;
use super::exports::stool;
use super::keeping::the_only;
use super::kept::SEAT;
use super::scripts::{a_box, scripts};
use super::*;

/// The files of a project beside its scripts. The chair is a real one.
const FILES: [&str; 3] = ["chair.glb", "lamps/brass.glb", "seats/bench.fbx"];

fn furnish(folder: &Path) {
    for file in FILES {
        let path = folder.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "not a model").unwrap();
    }
    fs::copy(demo().join("chair.glb"), folder.join(FILES[0])).unwrap();
}

/// Two scripts and three files, opened. Its scripts are not trusted.
fn mixed(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (one, two) = (a_box("1"), a_box("2"));
    let files = [("seats/chair.kasset", &*one), ("tables/desk.kasset", &*two)];
    let (mut bench, folder) = scripts(&files, cx);
    furnish(&folder);
    bench.open(&folder);
    bench.wait("the first model", |bench| {
        bench.told().is_some() || bench.shown().is_some()
    });
    bench.settle();
    (bench, folder)
}

fn category(name: &str, count: usize) -> (String, usize) {
    (name.to_owned(), count)
}

#[gpui_kit::test]
fn the_list_is_the_scripts_and_the_files_are_apart(cx: &mut TestAppContext) {
    let (mut bench, folder) = mixed(cx);
    assert_eq!(bench.names(), ["chair", "desk"]);
    assert_eq!(bench.formats(), ["KASSET", "KASSET"]);
    assert_eq!(bench.count(), "2");
    // A category that holds nothing but files is not there.
    let categories = [category("Seats", 1), category("Tables", 1)];
    assert_eq!(bench.categories(), categories);
    assert_eq!(bench.chosen(), Some(folder.join("seats/chair.kasset")));
    // Nothing tells the script from a file that is not beside it.
    let apart = bench.read(|library| library.rows.get(0).unwrap().apart.clone());
    assert_eq!(apart, None);

    // They have their place, and the picture stays as it goes there.
    assert!(bench.sees("column-files"));
    bench.click("column-files");
    assert_eq!(bench.names(), ["bench", "brass", "chair"]);
    assert_eq!(bench.formats(), ["FBX", "GLB", "GLB"]);
    assert_eq!(bench.count(), "3");
    assert_eq!(bench.categories(), categories);
    assert_eq!(bench.chosen(), Some(folder.join("seats/chair.kasset")));

    // They are walked, chosen, looked at and kept as variants there.
    let chair = folder.join("chair.glb");
    bench.click(&model(&folder.join("lamps/brass.glb")));
    bench.press("down");
    assert_eq!(bench.chosen(), Some(chair.clone()));
    bench.wait("the file", |bench| {
        bench.shown().as_deref() == Some("chair")
    });
    bench.settle();
    bench.press("p");
    bench.tries(SEAT, 0.5);
    bench.keeps("part-keep", "Blue");
    assert_eq!(the_only(&chair).name, "Blue");
    bench.click(&model(&chair));
    bench.press("ctrl-a");
    assert_eq!(bench.read(|library| library.rows.count_chosen()), 3);

    // The favourites are of the models.
    bench.click(&model(&chair));
    bench.press("f");
    assert_eq!(bench.favourites(), None);
    bench.click("column-all");
    assert_eq!(bench.names(), ["chair", "desk"]);
    bench.click(&model(&folder.join("tables/desk.kasset")));
    bench.press("f");
    assert_eq!(bench.favourites(), Some(1));
}

#[gpui_kit::test]
fn a_file_that_was_looked_at_last_is_shown_again(cx: &mut TestAppContext) {
    let (mut bench, folder) = mixed(cx);
    // A model, as long as it was not a file.
    let bench_of = |bench: Bench, cx: &mut TestAppContext| bench.starts_again(&folder, cx);
    bench.click(&model(&folder.join("tables/desk.kasset")));
    let mut bench = bench_of(bench, cx);
    assert_eq!(bench.chosen(), Some(folder.join("tables/desk.kasset")));
    assert_eq!(bench.names(), ["chair", "desk"]);

    assert!(bench.sees("column-files"));
    bench.click("column-files");
    bench.click(&model(&folder.join("lamps/brass.glb")));
    let bench = bench_of(bench, cx);
    assert_eq!(bench.chosen(), Some(folder.join("lamps/brass.glb")));
    assert_eq!(bench.names(), ["bench", "brass", "chair"]);
}

#[gpui_kit::test]
fn a_folder_without_a_script_lists_its_files(cx: &mut TestAppContext) {
    // One that gives no model counts for nothing.
    let (mut bench, folder) = scripts(&[("sizes.kasset", "return 2")], cx);
    furnish(&folder);
    bench.open(&folder);
    assert_eq!(bench.names(), ["brass", "chair", "bench"]);
    assert_eq!(bench.count(), "3");
    let categories = ["Lamps", "Opened", "Seats"].map(|name| category(name, 1));
    assert_eq!(bench.categories(), categories);
    assert!(!bench.sees("column-files"));
    bench.press("f");
    assert_eq!(bench.favourites(), Some(1));
}

#[gpui_kit::test]
fn the_first_script_of_a_folder_puts_the_files_apart(cx: &mut TestAppContext) {
    let (mut bench, folder) = scripts(&[], cx);
    furnish(&folder);
    bench.open(&folder);
    let brass = folder.join("lamps/brass.glb");
    bench.click(&model(&brass));
    let files = ["brass", "chair", "bench"];
    assert_eq!(bench.names(), files);

    // What is looked at stays so: the list goes where it is.
    let script = folder.join("stool.kasset");
    fs::write(&script, a_box("1")).unwrap();
    bench.changed(&came(&script));
    bench.settle();
    assert!(bench.sees("column-files"));
    assert_eq!(bench.names(), ["bench", "brass", "chair"]);
    assert_eq!(bench.chosen(), Some(brass.clone()));
    assert_eq!(bench.categories(), [category("Opened", 1)]);
    bench.click("column-all");
    assert_eq!(bench.formats(), ["KASSET"]);

    // The last one that goes brings them back, whatever is looked at.
    bench.click("column-files");
    fs::remove_file(&script).unwrap();
    bench.changed(&left(&script));
    bench.wait_for_the_absent();
    bench.settle();
    assert!(!bench.sees("column-files"));
    assert_eq!(bench.names(), files);
    assert_eq!(bench.chosen(), Some(brass));
}

/// The first script may be the last thing that is read.
#[gpui_kit::test]
fn no_file_is_among_the_models_while_the_folder_is_read(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let (say, folder) = bench.slow_folder();
    say.try_send(News::Scripted(true)).unwrap();
    let files = ["a.glb", "z.glb"].map(str::to_owned);
    say.try_send(found(&folder, files)).unwrap();
    bench.settle();
    assert!(bench.names().is_empty());
    assert_eq!(bench.chosen(), None);
    say.try_send(found(&folder, ["stool.kasset".to_owned()]))
        .unwrap();
    bench.settle();
    assert_eq!(bench.names(), ["stool"]);
    assert_eq!(bench.chosen(), Some(folder.join("stool.kasset")));
    drop(say);
    bench.settle();
    assert_eq!(bench.names(), ["stool"]);
    bench.click("column-files");
    assert_eq!(bench.names(), ["a", "z"]);
}

#[gpui_kit::test]
fn a_search_finds_the_models_before_the_files(cx: &mut TestAppContext) {
    let (mut bench, _) = mixed(cx);
    bench.press("ctrl-f");
    bench.write("chair");
    assert_eq!(bench.formats(), ["KASSET"]);
    // The column says that there is one there too.
    assert!(bench.sees("column-files"));
    bench.click("column-files");
    assert_eq!(bench.formats(), ["GLB"]);
    bench.click("column-all");

    // What is only among the files is said, and is a click away.
    bench.press("ctrl-f");
    bench.press("ctrl-a");
    bench.write("brass");
    assert!(bench.names().is_empty());
    let said = bench.label("nothing-found");
    assert_eq!(said, "\u{201c}brass\u{201d} is not in the models");
    assert_eq!(bench.label("in-files"), "Files  1");
    assert!(!bench.sees("everywhere"));
    bench.click("in-files");
    assert_eq!(bench.names(), ["brass"]);
    assert!(bench.is_finding());

    // And the other way round.
    bench.press("ctrl-a");
    bench.write("desk");
    assert!(bench.names().is_empty());
    let said = bench.label("nothing-found");
    assert_eq!(said, "\u{201c}desk\u{201d} is not in Files");
    bench.click("everywhere");
    assert_eq!(bench.names(), ["desk"]);
}

#[gpui_kit::test]
fn an_export_is_in_neither(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(cx);
    bench.exports();
    let lamp = folder.join("lamp.glb");
    fs::write(&lamp, "not a model").unwrap();
    for file in [&folder.join("stool.glb"), &lamp] {
        assert!(file.exists());
        let mut changes = came(file);
        changes.exports = true;
        bench.changed(&changes);
    }
    bench.settle();
    assert_eq!(bench.formats(), ["KASSET"]);
    assert_eq!(bench.categories(), [category("Opened", 1)]);
    assert!(bench.sees("column-files"));
    bench.click("column-files");
    assert_eq!(bench.names(), ["lamp"]);

    // Without another file, there is no such place.
    fs::remove_file(&lamp).unwrap();
    bench.changed(&left(&lamp));
    bench.wait_for_the_absent();
    bench.settle();
    assert!(!bench.sees("column-files"));
    assert_eq!(bench.formats(), ["KASSET"]);
}

#[gpui_kit::test]
fn the_comparison_gives_the_models_first(cx: &mut TestAppContext) {
    let (one, two) = (a_box("1"), a_box("2"));
    let files = [("seats/chair.kasset", &*one), ("tables/desk.kasset", &*two)];
    let (mut bench, folder) = scripts(&files, cx);
    furnish(&folder);
    bench.open(&folder);
    bench.click(&model(&folder.join("seats/chair.kasset")));
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    bench.click("run-scripts");
    bench.wait("the chair", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("x");
    let offers = bench.library.read_with(&bench.cx, |library, cx| {
        let offers = &library.view.read(cx).guesting.offers;
        let offers = offers.iter().map(|offer| {
            let line = offer.line.clone().unwrap_or_default();
            (offer.who.of.file.to_string(), line.to_string())
        });
        offers.collect::<Vec<_>>()
    });
    let named: Vec<&str> = offers.iter().map(|(file, _)| &**file).collect();
    let files = ["seats/bench.fbx", "lamps/brass.glb", "chair.glb"];
    // The first one is the chair as it is now.
    let models = ["seats/chair.kasset", "tables/desk.kasset"];
    assert_eq!(named, [&models[..], &files].concat());
    // Each one says that it is a file.
    for (file, line) in &offers {
        assert_eq!(line.starts_with("File · "), !file.ends_with(".kasset"));
    }
    bench.click("compare-with-chair.glb##");
    bench.wait("the guest", |bench| {
        bench.library.read_with(&bench.cx, |library, cx| {
            let guest = library.view.read(cx).guesting.guest();
            guest.is_some_and(|guest| guest.model().is_some())
        })
    });
}
