//! The sizes that a project corrects, from `kassets.toml` to the model that is read.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use kassets_core::changes::{Changes, Length, Places, Said, Settings, Target};
use kassets_core::facts::{Facts, Size};
use kassets_core::glam::Vec3;
use kassets_core::project::{self, Done, FILE, ProjectError, Resize, Resized};
use kassets_core::sizes::Correction;
use kassets_core::trials::Trials;
use kassets_core::variants::{VARIANTS, Variants};
use kassets_core::{FindingKind, Folder, Limits, Reading, read_model};
use serde_json::json;
use tempfile::TempDir;

/// Three corners of a triangle one metre wide and high.
const TRIANGLE: &str =
    "data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAA";

const CHAIR: &str = "garden/chairs/chair.gltf";
const STOOL: &str = "garden/chairs/stool.gltf";
const LAMP: &str = "lamps/lamp.gltf";

struct Project(TempDir);

impl Project {
    /// Three models of half a centimetre, as their files say.
    fn new() -> Self {
        let project = Self(tempfile::tempdir().unwrap());
        for model in [CHAIR, STOOL, LAMP] {
            project.add(model, 0.005);
        }
        project
    }

    /// The real path, as the core gives it.
    fn path(&self, path: &str) -> PathBuf {
        fs::canonicalize(self.0.path()).unwrap().join(path)
    }

    fn folder(&self, path: &str) -> Folder {
        Folder::open(&self.path(path)).unwrap()
    }

    /// A model so many metres high: a leg inside a frame that is moved.
    fn add(&self, path: &str, high: f32) {
        let model = json!({
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [
                {"name": "frame", "translation": [high, 0.0, 0.0], "children": [1]},
                {"name": "leg", "scale": [high, high, high], "mesh": 0},
            ],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "material": 0}]}],
            "materials": [{"name": "wood"}],
            "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}],
            "bufferViews": [{"buffer": 0, "byteLength": 36}],
            "buffers": [{"byteLength": 36, "uri": TRIANGLE}],
        });
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, model.to_string()).unwrap();
    }

    fn write(&self, text: &str) {
        fs::write(self.path(FILE), text).unwrap();
    }

    fn text(&self) -> String {
        fs::read_to_string(self.path(FILE)).unwrap()
    }

    fn correct(&self, folder: &str, changes: &[(&str, Option<f64>)]) -> Done {
        let changes = changes.iter().map(|(place, by)| ((*place).to_owned(), *by));
        let changes: BTreeMap<_, _> = changes.collect();
        let folder = self.folder(folder);
        let (sizes, done) = project::correct(&folder, &changes).unwrap();
        // What is said is what is read.
        assert_eq!(sizes, project::sizes(&folder).unwrap());
        done
    }

    /// The model, opened from a folder.
    fn read(&self, folder: &str, model: &str) -> (Reading, Option<Correction>) {
        let (folder, path) = (self.folder(folder), self.path(model));
        let reading = read_model(&folder, &path, &Limits::default()).unwrap();
        reading.corrected(project::size_of(&folder, &path))
    }

    fn facts(&self, folder: &str, model: &str) -> Facts {
        let (reading, _) = self.read(folder, model);
        Facts::of(Path::new(model), &reading, &self.folder(folder)).unwrap()
    }

    fn height(&self, folder: &str, model: &str) -> f64 {
        let Size { height, .. } = self.facts(folder, model).size_m.unwrap();
        height
    }
}

fn kinds(facts: &Facts) -> Vec<FindingKind> {
    let kinds = facts.findings.iter().map(|finding| finding.kind);
    // The triangle has no normals, which is not what is looked at.
    kinds
        .filter(|kind| *kind != FindingKind::NoNormals)
        .collect()
}

#[test]
fn a_corrected_model_has_its_real_size() {
    let project = Project::new();
    let facts = project.facts("", CHAIR);
    assert_eq!(kinds(&facts), [FindingKind::TooSmall]);
    assert!(
        facts
            .findings
            .iter()
            .any(|f| f.what.contains("ka size set"))
    );

    project.write(&format!("[scale]\n\"{CHAIR}\" = 200\n"));
    let (reading, correction) = project.read("", CHAIR);
    let expected = Correction {
        factor: 200.0,
        place: CHAIR.to_owned(),
    };
    assert_eq!(correction, Some(expected));
    let size = project.facts("", CHAIR).size_m.unwrap();
    assert_eq!((size.width, size.height), (1.0, 1.0));
    assert_eq!(kinds(&project.facts("", CHAIR)), []);

    // The whole model is larger, around the origin, and a part is still where its parent says.
    let parts = &reading.model.parts;
    assert!((parts[0].pivot() - Vec3::X).length() < 1e-5);
    let from_parent = parts[0].world * parts[1].local;
    assert!(from_parent.abs_diff_eq(parts[1].world, 1e-5));
    assert!(parts[0].local.abs_diff_eq(parts[0].world, 0.0));

    // It is the corrected size that is judged.
    project.write(&format!("[scale]\n\"{CHAIR}\" = 1000000\n"));
    assert_eq!(kinds(&project.facts("", CHAIR)), [FindingKind::TooBig]);
}

#[test]
fn a_folder_corrects_all_its_models() {
    let project = Project::new();
    project.correct("", &[("garden/", Some(200.0)), (STOOL, Some(100.0))]);
    assert_eq!(project.height("", CHAIR), 1.0);
    // A model in it says otherwise.
    assert_eq!(project.height("", STOOL), 0.5);
    assert_eq!(project.height("", LAMP), 0.005);

    // The nearest folder wins, and the root is one.
    project.correct("", &[("garden/chairs/", Some(400.0)), ("./", Some(2.0))]);
    assert_eq!(project.height("", CHAIR), 2.0);
    assert_eq!(project.height("", STOOL), 0.5);
    assert_eq!(project.height("", LAMP), 0.01);
    // 1 says that the file is right.
    project.correct("", &[(CHAIR, Some(1.0))]);
    assert_eq!(project.height("", CHAIR), 0.005);
}

#[test]
fn a_correction_is_taken_back() {
    let project = Project::new();
    assert_eq!(
        project.correct("", &[("garden/", Some(200.0)), (CHAIR, Some(2.54))]),
        Done::Written
    );
    assert_eq!(
        project.text(),
        format!("[scale]\n\"garden/\" = 200\n\"{CHAIR}\" = 2.54\n")
    );
    assert_eq!(project.correct("", &[(CHAIR, None)]), Done::Written);
    assert_eq!(project.height("", CHAIR), 1.0);
    assert_eq!(project.correct("", &[(CHAIR, None)]), Done::Unchanged);
    // The file goes away with the last line.
    assert_eq!(project.correct("", &[("garden/", None)]), Done::Removed);
    assert!(!project.path(FILE).exists());
    assert_eq!(project.height("", CHAIR), 0.005);
}

#[test]
fn the_model_is_never_written() {
    let project = Project::new();
    let ours =
        "# mine\r\n[categories]\r\n\"garden/\" = \"Seats\" # why\r\n\r\n[views]\r\nfront = 1";
    project.write(ours);
    let before = fs::read(project.path(CHAIR)).unwrap();
    project.correct("", &[("garden/", Some(200.0))]);
    assert_eq!(project.height("", CHAIR), 1.0);
    // Nor what is not ours in the file.
    let text = project.text();
    assert_eq!(text, format!("{ours}\r\n\r\n[scale]\r\n\"garden/\" = 200"));
    let rules = project::read(&project.folder("")).unwrap();
    assert_eq!(rules.get("garden/"), Some("Seats"));
    project.correct("", &[("garden/", None)]);
    assert_eq!(project.text(), ours);
    assert_eq!(fs::read(project.path(CHAIR)).unwrap(), before);
}

#[test]
fn the_same_correction_from_any_folder_of_the_project() {
    let project = Project::new();
    project.correct("", &[("garden/", Some(200.0))]);
    for folder in ["", "garden", "garden/chairs"] {
        assert_eq!(project.height(folder, CHAIR), 1.0, "{folder}");
        let (_, correction) = project.read(folder, CHAIR);
        assert_eq!(correction.unwrap().place, "garden/", "{folder}");
    }
    // Given from below, it is written for the same place, in the same file.
    project.correct("garden/chairs", &[(CHAIR, Some(100.0))]);
    assert_eq!(
        project.text(),
        format!("[scale]\n\"garden/\" = 200\n\"{CHAIR}\" = 100\n")
    );
    assert_eq!(project.height("", CHAIR), 0.5);
    // Taken back from below, the file stays: it says where the project is.
    let all = [("garden/", None), (CHAIR, None)];
    assert_eq!(project.correct("garden", &all), Done::Written);
    assert_eq!(project.text(), "");

    // A project inside has its own.
    project.write("[scale]\n\"garden/\" = 200\n");
    fs::write(project.path("garden/chairs").join(FILE), "").unwrap();
    assert_eq!(project.height("garden/chairs", CHAIR), 0.005);
    assert_eq!(project.height("", CHAIR), 1.0);
}

#[test]
fn a_factor_that_makes_no_sense_is_refused() {
    let project = Project::new();
    for factor in [
        "0", "-1", "nan", "inf", "1e7", "1e-7", "\"100\"", "true", "[2]",
    ] {
        let text =
            format!("[categories]\n\"garden/\" = \"Seats\"\n[scale]\n\"garden/\" = {factor}\n");
        project.write(&text);
        let folder = project.folder("");
        let Err(ProjectError::NotUnderstood(what)) = project::sizes(&folder) else {
            panic!("{factor}");
        };
        assert!(what.starts_with("line 4: "), "{factor}: {what}");
        // It is never written over.
        let change = BTreeMap::from([("lamps/".to_owned(), Some(2.0))]);
        assert!(project::correct(&folder, &change).is_err(), "{factor}");
        assert_eq!(project.text(), text);
        // The model is shown as its file says, and it is said.
        let (reading, correction) = project.read("", CHAIR);
        assert_eq!(correction, None);
        assert_eq!(project.height("", CHAIR), 0.005);
        let said = reading.findings.last().unwrap();
        assert_eq!(said.kind, FindingKind::NotCorrected);
        assert!(said.what.contains("kassets.toml: ") && said.what.contains("line 4"));
        // The other tables are still read.
        assert_eq!(
            project::read(&folder).unwrap().get("garden/"),
            Some("Seats")
        );
    }

    // One that is right in itself, and takes this model out of what a model may be.
    project.add("huge.gltf", 1e8);
    project.write("[scale]\n\"huge.gltf\" = 1000000\n");
    let (reading, correction) = project.read("", "huge.gltf");
    assert_eq!(correction, None);
    let kinds: Vec<_> = reading.findings.iter().map(|f| f.kind).collect();
    assert!(kinds.contains(&FindingKind::NotCorrected), "{kinds:?}");
    let height = reading.model.bounds().unwrap().size().y;
    assert!((height / 1e8 - 1.0).abs() < 1e-5, "{height}");
}

#[test]
fn a_variant_and_a_trial_hold_on_a_corrected_model() {
    let project = Project::new();
    let settings = Settings {
        pattern: Some(Said::To(Length::new(0.5).unwrap())),
        ..Settings::default()
    };
    let mut changes = Changes::default();
    changes.put(Target::Material("wood".to_owned()), settings.clone());
    changes.put(Target::Object("frame/leg".to_owned()), settings);

    let folder = project.folder("");
    let variants = Variants::of(&folder).unwrap();
    let variant = variants.keep(&project.path(CHAIR), "Fine", &changes);
    let variant = variant.unwrap();
    let trials = Trials::beside(&project.path("state/kassets/state.toml"));
    let trial = trials.open(&folder, &project.path(CHAIR)).unwrap();
    trial.file.give(changes.clone());
    trial.file.write().unwrap();

    project.correct("", &[("garden/", Some(200.0))]);
    assert_eq!(project.height("", CHAIR), 1.0);
    let variant = variants.open(&variant.file).unwrap();
    let trial = trials.open(&folder, &project.path(CHAIR)).unwrap();
    let (reading, _) = project.read("", CHAIR);
    for kept in [&variant.changes, &trial.changes] {
        assert_eq!(*kept, changes);
        let places = Places::of(&reading.model);
        let looks = places.looks(kept);
        assert!(looks.waiting().is_empty());
        // The number is the one that was said: it is the model that is larger under it.
        let piece = places.pieces().next().unwrap();
        assert_eq!(looks.of(piece).pattern, Length::new(0.5));
    }
    // The variants alone say where the project is: the file still goes away.
    assert!(project.path(VARIANTS).is_dir());
    assert_eq!(
        project.correct("garden", &[("garden/", None)]),
        Done::Removed
    );
}

/// What the window does, with what takes it back.
#[test]
fn a_model_is_resized_and_that_is_taken_back() {
    let project = Project::new();
    let (folder, chair) = (project.folder(""), project.path(CHAIR));
    let asked = |factor| Resize {
        path: chair.clone(),
        is_folder: false,
        factor,
    };
    let resize = |factor| {
        let (mut said, sizes, done) = project::resize(&folder, &[asked(factor)]).unwrap();
        (said.remove(0), sizes, done)
    };
    let back = |kept: &Resized| {
        let kept = std::slice::from_ref(kept);
        project::take_sizes_back(&folder, kept).unwrap().2
    };
    let own = |after| after == project::sizes(&folder).unwrap().get(CHAIR);

    let (first, sizes, done) = resize(Some(2.54));
    assert_eq!(
        (first.before, first.after, done),
        (None, Some(2.54), Done::Written)
    );
    assert_eq!(first.place, CHAIR);
    assert!(sizes.of(&chair).unwrap().is_own());
    // The size its file says needs no line.
    let (second, _, done) = resize(Some(1.0));
    assert_eq!(
        (second.before, second.after, done),
        (Some(2.54), None, Done::Removed)
    );
    assert_eq!(back(&second), Done::Written);
    assert!(own(Some(2.54)));
    assert_eq!(back(&first), Done::Removed);

    // Under a folder that is corrected, it does.
    project.write("[scale]\n\"garden/\" = 200\n");
    let (own_line, sizes, _) = resize(Some(1.0));
    assert_eq!(own_line.after, Some(1.0));
    assert_eq!(sizes.of(&chair).unwrap().factor, 1.0);
    let (_, sizes, _) = resize(None);
    let folders = sizes.of(&chair).unwrap();
    assert!(folders.factor == 200.0 && !folders.is_own());
    assert_eq!(resize(Some(200.0)).2, Done::Unchanged);

    // What something else has written since stays, and so does a file that is not understood.
    let (kept, _, _) = resize(Some(3.0));
    project.correct("", &[(CHAIR, Some(4.0))]);
    assert_eq!(back(&kept), Done::Unchanged);
    assert!(own(Some(4.0)));
    let wrong = "[scale]\n\"garden/\" = \"large\"\n";
    project.write(wrong);
    assert!(project::resize(&folder, &[asked(Some(2.0))]).is_err());
    assert_eq!(project.text(), wrong);
}

#[test]
fn several_are_resized_in_one_writing() {
    let project = Project::new();
    let folder = project.folder("");
    let asked = |place: &str, factor| Resize {
        path: match place {
            "./" => folder.root().to_owned(),
            place => project.path(place),
        },
        is_folder: place.ends_with('/'),
        factor: Some(factor),
    };
    let first = "[scale]\n\"garden/\" = 200\n\"lamp.glb\" = 3 # inches\n";
    project.write(first);

    // The one that is already so by its folder needs no line. The folder above says nothing for it.
    let all = [asked(CHAIR, 200.0), asked("./", 10.0)];
    let (said, sizes, done) = project::resize(&folder, &all).unwrap();
    let after: Vec<_> = said
        .iter()
        .map(|it| (&*it.place, it.before, it.after))
        .collect();
    assert_eq!(after, [(CHAIR, None, None), ("./", None, Some(10.0))]);
    assert_eq!(done, Done::Written);
    assert_eq!(sizes.of(&project.path(CHAIR)).unwrap().factor, 200.0);

    // Of two lines, the one that something else has changed since stays.
    let all = [asked("./", 20.0), asked("garden/", 5.0)];
    let (said, ..) = project::resize(&folder, &all).unwrap();
    project.correct("", &[("garden/", Some(7.0))]);
    let (_, sizes, _) = project::take_sizes_back(&folder, &said).unwrap();
    assert_eq!(
        (sizes.get("./"), sizes.get("garden/")),
        (Some(10.0), Some(7.0))
    );

    // One that cannot have a line stops them all.
    let text = project.text();
    let mut far = asked(CHAIR, 2.0);
    far.path = "/nowhere/stool.glb".into();
    assert!(project::resize(&folder, &[asked("garden/", 2.0), far]).is_err());
    assert_eq!(project.text(), text);
}
