//! The categories, from the folders on the disk to `kassets.toml` and back.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use kassets_core::Folder;
use kassets_core::categories::{Categories, Change, Refusal, Rules};
use kassets_core::folder::FolderError;
use kassets_core::looks::LOOKS;
use kassets_core::project::{self, Done, FILE, ProjectError};
use kassets_core::references::REFERENCES;
use kassets_core::variants::VARIANTS;
use kassets_core::views::VIEWS;
use tempfile::TempDir;

/// A project that holds files of these names, in a temporary folder.
struct Opened {
    home: TempDir,
    /// The folder of the project that is opened: itself, unless it is said.
    inside: &'static str,
}

impl Opened {
    fn new(models: &[&str]) -> Self {
        let opened = Self {
            home: tempfile::tempdir().unwrap(),
            inside: "",
        };
        fs::create_dir(opened.root()).unwrap();
        for model in models {
            opened.add(model);
        }
        opened
    }

    fn root(&self) -> PathBuf {
        self.home.path().join("My_assets")
    }

    fn add(&self, path: &str) {
        let path = self.root().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "content").unwrap();
    }

    fn folder(&self) -> Folder {
        Folder::open(&self.root().join(self.inside)).unwrap()
    }

    /// The category of each model of the opened folder, by its path from the project.
    fn by_model(&self) -> BTreeMap<PathBuf, String> {
        let list = self.shown().into_iter();
        let inside = Path::new(self.inside);
        list.flat_map(|(name, models)| {
            let models = models.into_iter();
            models.map(move |model| (inside.join(model), name.clone()))
        })
        .collect()
    }

    fn categories(&self) -> Categories {
        let folder = self.folder();
        let models = folder.models().files.into_iter();
        let models = models.map(|file| file.strip_prefix(folder.root()).unwrap().to_owned());
        let rules = project::read(&folder).unwrap();
        Categories::new(folder.root(), models.collect(), rules)
    }

    fn keep(&self, change: &Change) -> Done {
        let kept = project::keep(&self.folder(), change).unwrap();
        // What is said is what is read.
        assert_eq!(kept.rules, project::read(&self.folder()).unwrap());
        kept.done
    }

    fn rename(&self, category: &str, name: &str) -> Change {
        let change = self.categories().rename(category, name).unwrap();
        self.keep(&change);
        change
    }

    fn move_to(&self, model: &str, category: &str) -> Change {
        let folder = self.folder();
        let models = folder.models().files;
        let path = folder.root().join(model);
        let rank = models.iter().position(|file| *file == path).unwrap();
        let change = self.categories().move_to(&[rank], category).unwrap();
        self.keep(&change);
        change
    }

    fn file(&self) -> PathBuf {
        self.root().join(FILE)
    }

    fn text(&self) -> String {
        fs::read_to_string(self.file()).unwrap()
    }

    /// Each category with its models.
    fn shown(&self) -> Vec<(String, Vec<String>)> {
        let folder = self.folder();
        let models = folder.models().files;
        let name = |rank: &usize| {
            let path = models[*rank].strip_prefix(folder.root()).unwrap();
            path.to_str().unwrap().to_owned()
        };
        let categories = self.categories();
        for (rank, category) in categories.list().iter().enumerate() {
            for model in &category.models {
                assert_eq!(categories.of(*model).name, categories.list()[rank].name);
            }
        }
        let list = categories.list().iter();
        list.map(|c| (c.name.clone(), c.models.iter().map(name).collect()))
            .collect()
    }
}

fn expected(list: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    let list = list.iter();
    list.map(|(name, models)| {
        let models = models.iter().map(|model| (*model).to_owned());
        ((*name).to_owned(), models.collect())
    })
    .collect()
}

#[test]
fn the_folders_give_the_categories() {
    let opened = Opened::new(&[
        "loose.glb",
        "FBX/also_loose.fbx",
        "pack/office_chairs/a.glb",
        "pack/office_chairs/Meshes/b.glb",
        "pack/lamps/source/gltf/c.gltf",
        "\u{e9}clairage/d.glb",
        "models/e.glb",
        "sources/f.glb",
    ]);
    assert_eq!(
        opened.shown(),
        expected(&[
            ("\u{c9}clairage", &["\u{e9}clairage/d.glb"]),
            ("Lamps", &["pack/lamps/source/gltf/c.gltf"]),
            // At the root, or in folders that all say nothing: the opened folder.
            (
                "My assets",
                &["FBX/also_loose.fbx", "loose.glb", "models/e.glb"]
            ),
            (
                "Office chairs",
                &[
                    "pack/office_chairs/Meshes/b.glb",
                    "pack/office_chairs/a.glb"
                ]
            ),
            // Only the words of the list say nothing: no plural is guessed.
            ("Sources", &["sources/f.glb"]),
        ])
    );
    assert!(!opened.file().exists());
}

#[test]
fn folders_of_the_same_name_are_one_category() {
    // The accent in one character, then in two.
    let models = [
        "one/B\u{e9}ton_Brut/a.glb",
        "three/be\u{301}ton-brut/fbx/c.glb",
        "two/BETON BRUT/b.glb",
        "two/beton/d.glb",
    ];
    let opened = Opened::new(&models);
    assert_eq!(
        opened.shown(),
        expected(&[("Beton", &models[3..]), ("B\u{e9}ton Brut", &models[..3]),])
    );
}

#[test]
fn a_renamed_category_takes_the_new_files_of_its_folder() {
    let opened = Opened::new(&[
        "a/chairs/1.glb",
        "b/Chairs/fbx/2.fbx",
        "a/chairs/office/3.glb",
    ]);
    opened.rename("chairs", "  Seats ");
    assert_eq!(
        opened.text(),
        "[categories]\n\"a/chairs/\" = \"Seats\"\n\"b/Chairs/\" = \"Seats\"\n"
    );
    for new in ["a/chairs/4.glb", "b/Chairs/glb/5.glb", "c/chairs/6.glb"] {
        opened.add(new);
    }
    assert_eq!(
        opened.shown(),
        expected(&[
            // A folder that was not there is not concerned.
            ("Chairs", &["c/chairs/6.glb"]),
            // Neither is one inside that has a name of its own.
            ("Office", &["a/chairs/office/3.glb"]),
            (
                "Seats",
                &[
                    "a/chairs/1.glb",
                    "a/chairs/4.glb",
                    "b/Chairs/fbx/2.fbx",
                    "b/Chairs/glb/5.glb"
                ]
            ),
        ])
    );
}

#[test]
fn a_name_already_taken_merges() {
    let models = ["chairs/a.glb", "seats/b.glb"];
    let opened = Opened::new(&models);
    // The name of the one that is there, not the one typed.
    let change = opened.rename("Chairs", "SEATS");
    assert_eq!(opened.shown(), expected(&[("Seats", &models)]));
    assert_eq!(opened.text(), "[categories]\n\"chairs/\" = \"Seats\"\n");
    opened.keep(&change.undo());
    assert_eq!(
        opened.shown(),
        expected(&[("Chairs", &models[..1]), ("Seats", &models[1..])])
    );
}

#[test]
fn a_name_that_differs_by_its_case_is_taken_as_typed() {
    let models = ["a/chairs/1.glb", "b/Chairs/2.glb", "c/CHAIRS/3.glb"];
    let opened = Opened::new(&models);
    opened.rename("Chairs", "chairs");
    assert_eq!(opened.shown(), expected(&[("chairs", &models)]));
    opened.rename("chairs", "Seats");
    opened.rename("Seats", "CHAIRS");
    assert_eq!(opened.shown(), expected(&[("CHAIRS", &models)]));
    // The name the folders give by themselves needs no rule.
    opened.rename("CHAIRS", "Chairs");
    assert_eq!(opened.shown(), expected(&[("Chairs", &models)]));
    assert!(!opened.file().exists(), "{}", opened.text());
}

#[test]
fn a_model_moved_by_hand_stays_where_it_was_put() {
    let models = ["chairs/a.glb", "chairs/b.glb"];
    let opened = Opened::new(&models);
    opened.move_to("chairs/b.glb", "Broken");
    opened.rename("Chairs", "Seats");
    assert_eq!(
        opened.text(),
        "[categories]\n\"chairs/\" = \"Seats\"\n\"chairs/b.glb\" = \"Broken\"\n"
    );
    let moved = expected(&[("Broken", &models[1..]), ("Seats", &models[..1])]);
    assert_eq!(opened.shown(), moved);
    // Its own category renamed, it goes with it.
    opened.rename("Broken", "To mend");
    assert_eq!(
        opened.shown(),
        expected(&[("Seats", &models[..1]), ("To mend", &models[1..])])
    );
    // Put back with its folder, it follows it again.
    opened.move_to("chairs/b.glb", "seats");
    assert_eq!(opened.text(), "[categories]\n\"chairs/\" = \"Seats\"\n");
}

#[test]
fn taking_a_change_back_leaves_no_trace() {
    let models = ["chairs/a.glb", "chairs/b.glb", "lamps/c.glb", "d.glb"];
    let before =
        "# ours\n[views]\nfront = { yaw = 0 } # kept\n\n[more]\n\"b\" = 2\na = [\n  1,\n]\n";
    for written in [None, Some(before)] {
        let opened = Opened::new(&models);
        if let Some(text) = written {
            fs::write(opened.file(), text).unwrap();
        }
        let untouched = |step: &str| {
            let is = fs::read_to_string(opened.file()).ok();
            assert_eq!(is.as_deref(), written, "{step}");
        };
        let changes = [
            opened.rename("Chairs", "Seats"),
            opened.move_to("chairs/b.glb", "Broken"),
            opened.rename("Lamps", "Seats"),
            opened.rename("My assets", "Loose"),
        ];
        assert_ne!(fs::read_to_string(opened.file()).ok().as_deref(), written);
        for change in changes.iter().rev() {
            opened.keep(&change.undo());
        }
        untouched("undone one by one");

        for change in &changes {
            opened.keep(change);
        }
        for category in ["seats", "Broken", "Loose"] {
            let change = opened.categories().reset(category).unwrap();
            opened.keep(&change);
        }
        untouched("each category as the folders");

        for change in &changes {
            opened.keep(change);
        }
        let change = opened.categories().reset_all();
        opened.keep(&change);
        untouched("all as the folders");
        assert_eq!(opened.shown().len(), 3);
    }
}

#[test]
fn a_category_goes_back_to_its_folders_alone() {
    let models = ["chairs/a.glb", "chairs/b.glb", "lamps/c.glb"];
    let opened = Opened::new(&models);
    opened.rename("Chairs", "Seats");
    opened.move_to("lamps/c.glb", "Broken");
    opened.move_to("chairs/b.glb", "Broken");
    // What leaves goes to its folder, as it is called now.
    let change = opened.categories().reset("broken").unwrap();
    opened.keep(&change);
    let expected_now = expected(&[("Lamps", &models[2..]), ("Seats", &models[..2])]);
    assert_eq!(opened.shown(), expected_now);
    // The name of the folders does too, though nothing is called so any more.
    opened.move_to("chairs/b.glb", "Broken");
    let change = opened.categories().reset("Chairs").unwrap();
    opened.keep(&change);
    assert!(!opened.file().exists());
}

/// Everything in the folder but the file of Kassets: contents, dates and rights.
fn snapshot(folder: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime, u32)> {
    let mut all = BTreeMap::new();
    let mut left = vec![folder.to_owned()];
    while let Some(path) = left.pop() {
        let about = fs::symlink_metadata(&path).unwrap();
        let content = if about.is_dir() {
            left.extend(fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
            Vec::new()
        } else {
            fs::read(&path).unwrap()
        };
        // The folder that holds the file changes with it.
        if path != folder && path != folder.join(FILE) {
            let date = about.modified().unwrap();
            all.insert(path, (content, date, about.permissions().mode()));
        }
    }
    all
}

#[test]
fn no_model_is_moved_or_changed() {
    let opened = Opened::new(&["chairs/a.glb", "chairs/fbx/b.fbx", "lamps/c.glb", "d.glb"]);
    let before = snapshot(&opened.root());
    opened.rename("Chairs", "Lamps");
    opened.move_to("d.glb", "New");
    assert_eq!(snapshot(&opened.root()), before);
    let change = opened.categories().reset_all();
    assert_eq!(opened.keep(&change), Done::Removed);
    assert_eq!(snapshot(&opened.root()), before);
    assert_eq!(fs::read_dir(opened.root()).unwrap().count(), 3);
}

#[test]
fn a_file_that_is_not_understood_is_said_and_kept() {
    let opened = Opened::new(&["chairs/a.glb"]);
    let change = opened.categories().rename("Chairs", "Seats").unwrap();
    let texts: [&[u8]; 4] = [
        b"[categories\n\"chairs/\" = \"Seats\"\n",
        b"[categories]\n\"chairs/\" = 3\n",
        b"categories = \"Seats\"\n",
        b"# \xff\n",
    ];
    for text in texts {
        fs::write(opened.file(), text).unwrap();
        let read = project::read(&opened.folder());
        assert!(matches!(read, Err(ProjectError::NotUnderstood(_))));
        let kept = project::keep(&opened.folder(), &change);
        assert!(matches!(kept, Err(ProjectError::NotUnderstood(_))));
        assert_eq!(fs::read(opened.file()).unwrap(), text);
        assert_eq!(fs::read_dir(opened.root()).unwrap().count(), 2);
    }
}

#[test]
fn a_rule_for_what_is_not_there_waits_for_it() {
    let opened = Opened::new(&["chairs/a.glb", "chairs2/b.glb"]);
    let text = "[categories]\n\"away/\" = \"Seats\"\n\"chairs/gone.glb\" = \"Broken\"\n";
    fs::write(opened.file(), text).unwrap();
    let names = |opened: &Opened| -> Vec<String> {
        opened.shown().into_iter().map(|(name, _)| name).collect()
    };
    assert_eq!(names(&opened), ["Chairs", "Chairs2"]);
    let change = opened.rename("Chairs2", "Stools");
    assert!(opened.text().contains("\"away/\" = \"Seats\"\n"));
    opened.keep(&change.undo());
    assert_eq!(opened.text(), text);
    opened.add("away/c.glb");
    opened.add("chairs/gone.glb");
    assert_eq!(names(&opened), ["Broken", "Chairs", "Chairs2", "Seats"]);
}

#[test]
fn the_nearest_rule_wins() {
    let models = vec![
        PathBuf::from("chairs/a.glb"),
        PathBuf::from("chairs/fbx/b.fbx"),
        PathBuf::from("chairs/fbx/c.fbx"),
    ];
    let opened = Opened::new(&["chairs/a.glb", "chairs/fbx/b.fbx", "chairs/fbx/c.fbx"]);
    let text = "[categories]\n\"chairs/\" = \"One\"\n\"chairs/fbx/\" = \"Two\"\n\
                \"chairs/fbx/c.fbx\" = \"Three\"\n";
    fs::write(opened.file(), text).unwrap();
    let rules = project::read(&opened.folder()).unwrap();
    let categories = Categories::new(Path::new("/"), models, rules);
    let names = [0, 1, 2].map(|model| categories.of(model).name.clone());
    assert_eq!(names, ["One", "Two", "Three"]);
}

#[test]
fn the_file_is_replaced_whole_with_its_rights() {
    let opened = Opened::new(&["chairs/a.glb"]);
    fs::write(opened.file(), "[views]\n").unwrap();
    let mode = |mode| fs::set_permissions(opened.file(), fs::Permissions::from_mode(mode));
    mode(0o640).unwrap();
    let change = opened.rename("Chairs", "Seats");
    let rights = fs::metadata(opened.file()).unwrap().permissions().mode();
    assert_eq!(rights & 0o777, 0o640);

    mode(0o440).unwrap();
    let kept = project::keep(&opened.folder(), &change.undo());
    let error = kept.expect_err("it is read-only");
    assert!(error.to_string().contains("read-only"), "{error}");
    assert!(opened.text().contains("Seats"));
}

#[test]
fn a_folder_that_cannot_be_written_is_said() {
    let opened = Opened::new(&["chairs/a.glb"]);
    let change = opened.categories().rename("Chairs", "Seats").unwrap();
    fs::set_permissions(opened.root(), fs::Permissions::from_mode(0o555)).unwrap();
    let kept = project::keep(&opened.folder(), &change);
    fs::set_permissions(opened.root(), fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(kept, Err(ProjectError::Unwritable(_))), "{kept:?}");
    assert_eq!(fs::read_dir(opened.root()).unwrap().count(), 1);
}

#[test]
fn a_link_is_followed_only_in_the_folder() {
    let opened = Opened::new(&["chairs/a.glb", "kept/real.toml"]);
    let change = opened.categories().rename("Chairs", "Seats").unwrap();
    let real = opened.root().join("kept/real.toml");
    fs::write(&real, "[views]\n").unwrap();
    symlink("kept/real.toml", opened.file()).unwrap();
    opened.keep(&change);
    assert!(opened.file().is_symlink());
    assert!(fs::read_to_string(&real).unwrap().contains("Seats"));

    // It leads to a file even when there is nothing left to keep.
    fs::write(&real, "").unwrap();
    opened.keep(&change);
    opened.keep(&change.undo());
    assert_eq!(fs::read_to_string(opened.file()).unwrap(), "");

    let outside = opened.home.path().join("outside.toml");
    fs::write(&outside, "[views]\n").unwrap();
    fs::remove_file(opened.file()).unwrap();
    symlink(&outside, opened.file()).unwrap();
    let kept = project::keep(&opened.folder(), &change);
    let refused = matches!(kept, Err(ProjectError::Unreadable(FolderError::Outside)));
    assert!(refused, "{kept:?}");
    assert_eq!(fs::read_to_string(&outside).unwrap(), "[views]\n");
}

#[test]
fn a_change_that_cannot_be_made_is_refused() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let odd = PathBuf::from(OsStr::from_bytes(b"chairs\xff/a.glb"));
    let models = vec![PathBuf::from("chairs/a.glb"), odd];
    let categories = Categories::new(Path::new("/x"), models, Rules::default());
    let no_name = categories.rename("Chairs", " \t");
    assert_eq!(no_name.unwrap_err(), Refusal::NoName);
    let unknown = categories.rename("Sofas", "Seats").unwrap_err();
    assert_eq!(unknown, Refusal::NoCategory("Sofas".into()));
    assert!(categories.reset("Sofas").is_err());
    let moved = categories.move_to(&[0, 1], "Seats");
    assert!(matches!(moved, Err(Refusal::NotText(_))), "{moved:?}");
    let name = categories.of(1).name.clone();
    let renamed = categories.rename(&name, "Seats");
    assert!(matches!(renamed, Err(Refusal::NotText(_))), "{renamed:?}");
}

#[test]
fn a_category_is_the_same_from_a_folder_of_the_project() {
    let mut opened = Opened::new(&[
        "chairs/a.glb",
        "chairs/fbx/b.fbx",
        "chairs/fbx/glb/c.glb",
        "chairs/fbx/old/d.glb",
        "fbx/e.fbx",
        "lamps/f.glb",
        "lamps/source/g.glb",
    ]);
    for rules in [
        "",
        "\"chairs/\" = \"Seats\"\n",
        "\"chairs/\" = \"Seats\"\n\"chairs/fbx/\" = \"Two\"\n",
        "\"./\" = \"Loose\"\n\"chairs/fbx/b.fbx\" = \"Broken\"\n",
        "\"chairs/fbx/glb/\" = \"Three\"\n\"lamps/\" = \"Lights\"\n",
    ] {
        fs::write(opened.file(), format!("[categories]\n{rules}")).unwrap();
        opened.inside = "";
        let from_above = opened.by_model();
        assert_eq!(from_above.len(), 7);
        for inside in [
            "chairs",
            "chairs/fbx",
            "chairs/fbx/glb",
            "chairs/fbx/old",
            "fbx",
            "lamps",
            "lamps/source",
        ] {
            opened.inside = inside;
            let mut same = from_above.clone();
            same.retain(|model, _| model.starts_with(inside));
            assert_eq!(opened.by_model(), same, "{inside}: {rules}");
        }
    }
}

#[test]
fn a_category_changed_from_below_is_written_at_the_root() {
    let mut opened = Opened::new(&["seats/a.glb", "seats/b.glb", "lamps/c.glb"]);
    let text = "# ours\n[categories]\n\"lamps/\" = \"Lights\"\n";
    fs::write(opened.file(), text).unwrap();
    opened.inside = "seats";
    let renamed = opened.rename("Seats", "Chairs");
    let moved = opened.move_to("b.glb", "Broken");
    let own = "\"seats/\" = \"Chairs\"\n\"seats/b.glb\" = \"Broken\"\n";
    assert_eq!(opened.text(), format!("{text}{own}"));
    let root = fs::canonicalize(opened.root()).unwrap();
    assert_eq!(project::file_of(&opened.folder()), root.join(FILE));
    let below = opened.root().join("seats");
    assert_eq!(fs::read_dir(&below).unwrap().count(), 2);

    let all = opened.categories().reset_all();
    opened.keep(&all);
    assert_eq!(opened.text(), text);
    opened.keep(&all.undo());
    assert_eq!(opened.text(), format!("{text}{own}"));
    opened.keep(&moved.undo());
    opened.keep(&renamed.undo());
    assert_eq!(opened.text(), text);

    // The file alone says where the project is: without a rule it stays, so that the last change
    // is undone in it too.
    let text = "[categories]\n\"seats/\" = \"Chairs\"\n";
    fs::write(opened.file(), text).unwrap();
    let last = opened.categories().reset_all();
    assert_eq!(opened.keep(&last), Done::Written);
    assert_eq!(opened.text(), "");
    opened.keep(&last.undo());
    assert_eq!(opened.text(), text);
    assert_eq!(fs::read_dir(&below).unwrap().count(), 2);

    // The variants say it too, and so do the views and the repository: the file comes and goes, as
    // from the root.
    for kept in [VARIANTS, VIEWS, LOOKS, REFERENCES, ".git"] {
        let kept = opened.root().join(kept);
        fs::create_dir_all(&kept).unwrap();
        assert_eq!(opened.keep(&last), Done::Removed);
        assert!(!opened.file().exists());
        opened.keep(&last.undo());
        assert_eq!(opened.text(), text);
        fs::remove_dir(kept).unwrap();
    }
    assert_eq!(fs::read_dir(&below).unwrap().count(), 2);
}

#[test]
fn a_rule_of_another_folder_is_left() {
    let mut opened = Opened::new(&["seats/a.glb", "seats2/b.glb", "lamps/c.glb", "d.glb"]);
    let others = [
        "[categories] # mine\n 'lamps/'  =  'Lights' # why\n",
        "\"seats2/\" = \"Stools\"\n\"lamps/gone.glb\" = \"Broken\"\n\"./\" = \"Loose\"\n",
    ];
    let text = others.join("\"seats/\" = \"Chairs\"\n");
    fs::write(opened.file(), &text).unwrap();
    opened.inside = "seats";
    let rules = project::read(&opened.folder()).unwrap();
    assert_eq!(rules.iter().collect::<Vec<_>>(), [("./", "Chairs")]);
    assert_eq!(opened.shown(), expected(&[("Chairs", &["a.glb"])]));
    let unseen = opened.categories().reset("Lights").unwrap_err();
    assert_eq!(unseen, Refusal::NoCategory("Lights".into()));

    let change = opened.categories().reset_all();
    opened.keep(&change);
    assert_eq!(opened.text(), others.concat());
    opened.keep(&change.undo());
    assert_eq!(opened.text(), text);
}

#[test]
fn a_folder_with_its_own_file_keeps_it() {
    let mut opened = Opened::new(&["seats/fbx/a.glb", "lamps/b.glb"]);
    let above = "[categories]\n\"seats/\" = \"Chairs\"\n";
    fs::write(opened.file(), above).unwrap();
    let own = opened.root().join("seats").join(FILE);
    fs::write(&own, "[categories]\n\"./\" = \"Benches\"\n").unwrap();
    for inside in ["seats", "seats/fbx"] {
        opened.inside = inside;
        let real = fs::canonicalize(&own).unwrap();
        assert_eq!(project::file_of(&opened.folder()), real);
        assert_eq!(opened.categories().of(0).name, "Benches");
    }
    opened.inside = "seats";
    opened.rename("Benches", "Stools");
    let text = fs::read_to_string(&own).unwrap();
    assert_eq!(text, "[categories]\n\"./\" = \"Stools\"\n");
    assert_eq!(opened.text(), above);

    // One that leads to nothing is its own too: it is said, and the one above is not taken.
    fs::remove_file(&own).unwrap();
    symlink("gone.toml", &own).unwrap();
    let read = project::read(&opened.folder());
    let said = matches!(read, Err(ProjectError::Unreadable(FolderError::NotFound)));
    assert!(said, "{read:?}");
}
