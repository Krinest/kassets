//! An export is under its script, and is no model of its own. What the watch says is said by the test;
//! the scripts are run, the files written and their records read for real.

use kassets_core::watch::Changes;

use super::column::model;
use super::exports::{records, stool};
use super::scripts::{a_box, running, trusted};
use super::*;

/// These files came, changed or left, and so did records.
fn told(files: &[&Path]) -> Changes {
    let mut changes = Changes {
        exports: true,
        ..Changes::default()
    };
    for file in files {
        match file.exists() {
            true => changes.added.insert((*file).to_owned()),
            false => changes.removed.insert((*file).to_owned()),
        };
    }
    changes
}

/// The stool and its export, which the watch has told of.
fn exported(cx: &mut TestAppContext) -> (Bench, PathBuf, PathBuf) {
    let (mut bench, folder) = stool(cx);
    bench.exports();
    let file = folder.join("stool.glb");
    assert!(file.exists());
    bench.changed(&told(&[&file]));
    (bench, folder, file)
}

/// The record of the only export.
fn record_of(folder: &Path) -> PathBuf {
    let made = records(folder);
    assert_eq!(made.len(), 1);
    folder.join(made[0].0.record_path())
}

impl Bench {
    pub(super) fn formats(&self) -> Vec<&'static str> {
        self.read(|library| {
            let rows = (0..library.rows.len()).filter_map(|index| library.rows.get(index));
            rows.map(|row| row.format).collect()
        })
    }

    /// Those of the files that are apart from the scripts. The list is about the models after it.
    fn files(&mut self) -> Vec<&'static str> {
        if !self.sees("column-files") {
            return Vec::new();
        }
        self.click("column-files");
        let formats = self.formats();
        self.click("column-all");
        formats
    }

    /// Something is done to the records of the project, and the watch says it.
    fn records_change(&mut self) {
        self.changed(&told(&[]));
        self.settle();
    }

    /// The window is closed, then opened again on the folder. Its projects are trusted as they were.
    pub(super) fn starts_again(self, folder: &Path, cx: &mut TestAppContext) -> Self {
        let home = self.close();
        let loader = running(&home);
        let mut bench = bench_at(home, loader, None, cx);
        bench.calm(true);
        bench.open(folder);
        bench
    }
}

#[gpui_kit::test]
fn an_export_is_not_a_second_model(cx: &mut TestAppContext) {
    let (mut bench, folder, file) = exported(cx);
    // Not even for an image.
    assert_eq!(bench.formats(), ["KASSET"]);
    bench.settle();
    assert_eq!(
        (bench.formats(), bench.count()),
        (vec!["KASSET"], "1".into())
    );
    assert_eq!(bench.categories(), [("Opened".to_owned(), 1)]);
    // Nothing tells the script from a file that is not in the list.
    let apart = bench.read(|library| library.rows.get(0).unwrap().apart.clone());
    assert_eq!(apart, None);

    // Nor in the search, by its name or by its format.
    bench.press("ctrl-f");
    bench.write("stool");
    assert_eq!(bench.formats(), ["KASSET"]);
    bench.write(" glb");
    assert!(bench.formats().is_empty());
    let alone = bench.read(|library| library.rows.alone().to_vec());
    assert_eq!(alone, [("stool".to_owned(), 1)]);
    bench.press("escape");
    bench.press("escape");

    // The script leads to it.
    bench.click("export-pill");
    let id = records(&folder)[0].0.record.clone();
    let said = bench.label(&format!("export-said-{id}"));
    assert!(said.starts_with("As written · Fine"), "{said}");
    bench.press("escape");

    // One of a folder that holds nothing else makes no category, wherever it was moved.
    fs::create_dir(folder.join("out")).unwrap();
    let moved = folder.join("out/seat.glb");
    fs::rename(&file, &moved).unwrap();
    bench.changed(&told(&[&file, &moved]));
    bench.settle();
    assert_eq!(bench.formats(), ["KASSET"]);
    assert_eq!(bench.categories(), [("Opened".to_owned(), 1)]);

    // At the next start too.
    let mut bench = bench.starts_again(&folder, cx);
    assert_eq!(bench.formats(), ["KASSET"]);
    assert_eq!(bench.categories(), [("Opened".to_owned(), 1)]);
}

#[gpui_kit::test]
fn an_export_without_its_record_is_a_file(cx: &mut TestAppContext) {
    let (mut bench, folder, _) = exported(cx);
    bench.settle();
    let record = record_of(&folder);
    let text = fs::read(&record).unwrap();
    fs::remove_file(&record).unwrap();
    bench.records_change();
    assert_eq!(
        (bench.formats(), bench.files()),
        (vec!["KASSET"], vec!["GLB"])
    );
    assert_eq!(bench.categories(), [("Opened".to_owned(), 1)]);
    bench.press("ctrl-f");
    bench.write("glb");
    assert!(bench.formats().is_empty());
    assert_eq!(bench.files(), ["GLB"]);
    bench.press("ctrl-f");
    bench.press("escape");
    bench.press("escape");

    // And the other way round.
    fs::write(&record, &text).unwrap();
    bench.records_change();
    assert_eq!((bench.formats(), bench.files()), (vec!["KASSET"], vec![]));

    // Two records say it is theirs: nobody knows whose it is.
    let other = record.with_file_name("from-a-branch.toml");
    fs::write(&other, &text).unwrap();
    bench.records_change();
    assert_eq!(
        (bench.formats(), bench.files()),
        (vec!["KASSET"], vec!["GLB"])
    );
    fs::remove_file(&other).unwrap();
    bench.records_change();
    assert_eq!((bench.formats(), bench.files()), (vec!["KASSET"], vec![]));
}

#[gpui_kit::test]
fn an_export_that_was_changed_by_hand_is_a_file(cx: &mut TestAppContext) {
    let (mut bench, _, file) = exported(cx);
    bench.settle();
    let was = fs::read(&file).unwrap();
    // Of the same size.
    let mut other = was.clone();
    *other.last_mut().unwrap() ^= 1;
    for (bytes, files) in [(&other, vec!["GLB"]), (&was, vec![])] {
        fs::write(&file, bytes).unwrap();
        bench.changed(&super::again::saved(&file));
        bench.settle();
        assert_eq!((bench.formats(), bench.files()), (vec!["KASSET"], files));
    }
}

#[gpui_kit::test]
fn an_export_whose_script_is_not_there_is_a_file(cx: &mut TestAppContext) {
    let (stool, zinc) = (a_box("1"), a_box("2"));
    let (mut bench, folder) = trusted(&[("stool.kasset", &stool), ("zinc.kasset", &zinc)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.exports();
    let (script, file) = (folder.join("stool.kasset"), folder.join("stool.glb"));
    bench.changed(&told(&[&file]));
    bench.settle();
    assert_eq!(bench.names(), ["stool", "zinc"]);
    bench.click(&model(&folder.join("zinc.kasset")));
    bench.wait_for_width(2.0);

    fs::remove_file(&script).unwrap();
    bench.changed(&super::again::left(&script));
    bench.wait_for_the_absent();
    assert_eq!(
        (bench.formats(), bench.files()),
        (vec!["KASSET"], vec!["GLB"])
    );
    assert_eq!(bench.names(), ["zinc"]);
    fs::write(&script, a_box("1")).unwrap();
    bench.changed(&super::again::came(&script));
    bench.settle();
    assert_eq!(bench.formats(), ["KASSET", "KASSET"]);
    assert!(bench.files().is_empty());
}

/// Nothing else would show them: the scripts lead to nothing yet.
#[gpui_kit::test]
fn exports_are_files_as_long_as_no_script_runs(cx: &mut TestAppContext) {
    let (mut bench, folder, _) = exported(cx);
    bench.settle();
    let list = bench.home.path().join("state/kassets/trusted.toml");
    fs::remove_file(list).unwrap();
    let mut bench = bench.starts_again(&folder, cx);
    assert_eq!(
        (bench.formats(), bench.files()),
        (vec!["KASSET"], vec!["GLB"])
    );
    bench.click(&model(&folder.join("stool.kasset")));
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    bench.click("run-scripts");
    bench.wait("the stool", |bench| {
        bench.told().is_none() && bench.shown().is_some()
    });
    bench.settle();
    assert_eq!((bench.formats(), bench.files()), (vec!["KASSET"], vec![]));
}

#[gpui_kit::test]
fn what_is_done_with_a_file_stays_when_it_is_an_export(cx: &mut TestAppContext) {
    let (mut bench, folder, file) = exported(cx);
    bench.settle();
    let record = record_of(&folder);
    let text = fs::read(&record).unwrap();
    fs::remove_file(&record).unwrap();
    bench.records_change();

    // It has a star, and is looked at in its tab.
    bench.click("column-files");
    bench.click(&model(&file));
    bench.press("f");
    let has_star = |bench: &Bench, file: &Path| {
        bench.read(|library| library.rows.find(file).unwrap().is_favourite)
    };
    assert!(has_star(&bench, &file));
    bench.press("enter");
    assert_eq!(bench.tabs(), (vec!["stool".to_owned()], 1));
    fs::write(&record, &text).unwrap();
    bench.records_change();
    // The tab stays, without what is of the models of the list.
    assert_eq!(bench.tabs(), (vec!["stool".to_owned()], 1));
    assert_eq!(bench.label("line-name"), "stool");
    assert!(!bench.sees("line-lost") && !bench.sees("category") && !bench.sees("favourite"));
    // The files have nothing any more: the list is about the models again.
    bench.press("ctrl-tab");
    assert_eq!((bench.formats(), bench.files()), (vec!["KASSET"], vec![]));

    // It was chosen: the picture stays until something else is.
    assert_eq!(bench.chosen(), Some(file.clone()));
    let script = folder.join("stool.kasset");
    bench.click(&model(&script));
    assert_eq!(bench.chosen(), Some(script.clone()));

    // Its star is there again with its file, and it is no longer chosen among several with its record.
    fs::remove_file(&record).unwrap();
    let lamp = folder.join("lamp.glb");
    fs::write(&lamp, "not a model").unwrap();
    bench.changed(&told(&[&lamp]));
    bench.settle();
    assert_eq!(
        (bench.formats(), bench.files()),
        (vec!["KASSET"], vec!["GLB", "GLB"])
    );
    assert!(has_star(&bench, &file));
    bench.click("column-files");
    bench.click(&model(&lamp));
    bench.press("ctrl-a");
    assert_eq!(bench.read(|library| library.rows.count_chosen()), 2);
    fs::write(&record, &text).unwrap();
    bench.records_change();
    assert_eq!(bench.read(|library| library.rows.count_chosen()), 1);
    assert_eq!(bench.chosen(), Some(lamp));

    // One that was looked at last gives its place to its script at the next start.
    fs::remove_file(&record).unwrap();
    bench.records_change();
    bench.click(&model(&file));
    assert_eq!(bench.chosen(), Some(file));
    fs::write(&record, &text).unwrap();
    let bench = bench.starts_again(&folder, cx);
    assert_eq!(bench.chosen(), Some(script));
    assert_eq!(bench.formats(), ["KASSET"]);
}

#[gpui_kit::test]
fn an_export_that_is_taken_back_never_comes_in_the_list(cx: &mut TestAppContext) {
    let (mut bench, _, file) = exported(cx);
    bench.settle();
    bench.press("ctrl-z");
    assert!(!file.exists());
    bench.changed(&told(&[&file]));
    for _ in 0..20 {
        assert_eq!(bench.formats(), ["KASSET"]);
        bench.pass(400);
    }
    // The first one of a list is the script, not its export.
    assert_eq!(bench.exporting(), "Export");
}
