//! The records of the exports: what makes one out of date, and what is never written over. The scripts
//! are not run here: their text is only a file that went in.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use kassets_core::changes::{Changes, Choices, Given, Said, Settings, Target, Tint, Worn};
use kassets_core::exports::{
    Checked, EXPORTS, Export, ExportError, Exports, Inputs, KeptError, MADE_BY, Numbers, Origin,
    Place, Written,
};
use kassets_core::glam::{Mat4, Vec2, Vec3};
use kassets_core::glb;
use kassets_core::model::{
    Channel, Map, Material, Mesh, Part, Surface, Texture, TextureSource, Wrap,
};
use kassets_core::solids::Detail;
use kassets_core::variants::Variants;
use kassets_core::{Folder, Model, Role};
use tempfile::TempDir;

const SCRIPT: &str = "furniture/chair.kasset";
const FILE: &str = "furniture/chair.glb";

/// A triangle of this width.
fn model(width: f32) -> Model {
    Model {
        parts: vec![Part {
            name: "chair".into(),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(0),
            volume: None,
        }],
        meshes: vec![Mesh {
            name: String::new(),
            surfaces: vec![Surface {
                positions: vec![Vec3::ZERO, Vec3::X * width, Vec3::Y],
                normals: vec![Vec3::Z; 3],
                triangles: vec![[0, 1, 2]],
                ..Surface::default()
            }],
        }],
        materials: Vec::new(),
        textures: Vec::new(),
        animated: false,
        zones: None,
        dressed: Vec::new(),
    }
}

struct Project {
    home: TempDir,
}

impl Project {
    fn new() -> Self {
        let project = Self {
            home: TempDir::new().unwrap(),
        };
        for (name, text) in [
            ("kassets.toml", ""),
            (SCRIPT, "a chair"),
            ("furniture/caster.luau", "a caster"),
            ("furniture/fabric.png", "a fabric"),
        ] {
            project.put(name, text);
        }
        project
    }

    fn at(&self, name: &str) -> PathBuf {
        fs::canonicalize(self.home.path()).unwrap().join(name)
    }

    fn put(&self, name: &str, text: impl AsRef<[u8]>) {
        let path = self.at(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn folder(&self) -> Folder {
        Folder::open(self.home.path()).unwrap()
    }

    fn exports(&self) -> Exports {
        Exports::of(&self.folder()).unwrap()
    }

    fn origin(&self, variant: Option<&str>, settings: &Choices, detail: Detail) -> Origin {
        let variants = Variants::of(&self.folder()).unwrap();
        let variant = variant.map(|file| variants.open(file).unwrap());
        let files = ["chair.kasset", "caster.luau", "fabric.png", "gone.png"]
            .map(|name| self.at("furniture").join(name));
        let inputs = Inputs {
            script: &files[0],
            variant: variant.as_ref(),
            settings,
            detail,
            files: &files,
        };
        self.exports().origin(&inputs).unwrap()
    }

    fn plain(&self) -> Origin {
        self.origin(None, &Choices::default(), Detail::Fine)
    }

    /// As the command does it.
    fn export(&self, origin: &Origin, file: &str, width: f32) -> Result<Written, ExportError> {
        let exports = self.exports();
        let (file, before) = exports.target(origin, file, true)?;
        exports.write(origin, &file, before.as_ref(), &model(width))
    }

    fn checked(&self) -> Vec<(Export, Checked)> {
        let exports = self.exports();
        let listed = exports.list().unwrap();
        assert!(listed.unread.is_empty(), "{:?}", listed.unread);
        let checked = exports.check(&listed);
        listed.exports.into_iter().zip(checked).collect()
    }

    #[track_caller]
    fn one(&self) -> Checked {
        let checked = self.checked();
        assert_eq!(checked.len(), 1);
        checked[0].1.clone()
    }

    /// All the files, by their paths, with what they hold.
    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        let mut next = vec![self.at("")];
        while let Some(folder) = next.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() && !path.is_symlink() {
                    next.push(path);
                } else {
                    let bytes = fs::read(&path).unwrap_or_default();
                    found.insert(path, bytes);
                }
            }
        }
        found
    }

    fn keep(&self, changes: &Changes) -> String {
        let variants = Variants::of(&self.folder()).unwrap();
        let kept = variants.keep(&self.at(SCRIPT), "Blue", changes);
        kept.unwrap().file
    }
}

fn tinted(tint: [u8; 3]) -> Changes {
    let mut changes = Changes::default();
    let settings = Settings {
        tint: Some(Said::To(Tint(tint))),
        ..Settings::default()
    };
    changes.put(Target::Object("chair".into()), settings);
    changes
}

fn width(value: f64) -> Choices {
    let mut choices = Choices::default();
    choices.put("width", Some(Given::Number(value)), &[]);
    choices
}

const CURRENT: Checked = Checked {
    is_current: Ok(true),
    place: Place::There,
};

#[test]
fn a_record_says_what_went_in() {
    let project = Project::new();
    let blue = project.keep(&tinted([0, 0, 200]));
    let origin = project.origin(Some(&blue), &width(0.62), Detail::Light);
    let file = "furniture/chair blue.glb";
    let written = project.export(&origin, file, 1.0).unwrap();
    assert!(!written.is_unchanged && written.lost.is_empty());

    let record = project.at(&written.export.record_path());
    let text = fs::read_to_string(&record).unwrap();
    println!("{text}");
    let glb = fs::read(project.at(file)).unwrap();
    assert!(glb.starts_with(b"glTF"));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "version = 1");
    assert_eq!(lines[1], format!("file = \"{file}\""));
    assert_eq!(lines[2], format!("script = \"{SCRIPT}\""));
    assert_eq!(lines[3], format!("variant = \"{blue}\""));
    assert_eq!(lines[4], "detail = \"light\"");
    assert!(lines[5].starts_with("made = \"") && lines[6].starts_with("content = \""));
    assert_eq!(lines[7], format!("size = {}", glb.len()));
    let end = "sources = [\n  \"furniture/caster.luau\",\n  \"furniture/chair.kasset\",\n  \
               \"furniture/fabric.png\",\n  \"furniture/gone.png\",\n]\npart_paths = [\n  \"chair\",\n]\n\n\
               [settings]\nwidth = 0.62\n";
    assert!(text.ends_with(end), "{text}");
    // Nothing of the project is in the file.
    let holds = |what: &[u8]| glb.windows(what.len()).any(|it| it == what);
    assert!(!holds(b"furniture") && !holds(b"luau"));

    assert_eq!(project.one(), CURRENT);
    // The same again changes nothing, to the byte.
    let before = project.files();
    assert!(project.export(&origin, file, 1.0).unwrap().is_unchanged);
    assert_eq!(project.files(), before);
}

#[test]
fn the_same_project_elsewhere_gives_the_same_number() {
    let made = [Project::new(), Project::new()].map(|project| {
        project.export(&project.plain(), FILE, 1.0).unwrap();
        // Dates say nothing.
        let old = std::time::UNIX_EPOCH;
        let script = fs::File::options().append(true).open(project.at(SCRIPT));
        script.unwrap().set_modified(old).unwrap();
        assert_eq!(project.one(), CURRENT);
        let written = project.checked().remove(0).0;
        let text = fs::read_to_string(project.at(&written.record_path())).unwrap();
        assert!(!text.contains(project.home.path().to_str().unwrap()));
        text
    });
    assert_eq!(made[0], made[1]);
}

#[test]
fn each_thing_that_went_in_makes_it_out_of_date() {
    let project = Project::new();
    let blue = project.keep(&tinted([0, 0, 200]));
    let origin = project.origin(Some(&blue), &Choices::default(), Detail::Fine);
    project.export(&origin, FILE, 1.0).unwrap();
    let is_current = || project.one().is_current;
    for (name, text) in [
        (SCRIPT, "a chair"),
        ("furniture/caster.luau", "a caster"),
        ("furniture/fabric.png", "a fabric"),
    ] {
        project.put(name, "another");
        assert_eq!(is_current(), Ok(false), "{name}");
        project.put(name, text);
        assert_eq!(is_current(), Ok(true), "{name}");
    }
    // One that the script looked for comes.
    project.put("furniture/gone.png", "here");
    assert_eq!(is_current(), Ok(false));
    fs::remove_file(project.at("furniture/gone.png")).unwrap();
    // One that did not go in says nothing.
    project.put("furniture/other.luau", "another");
    assert_eq!(is_current(), Ok(true));

    // The variant: its changes count, its name does not.
    let variants = Variants::of(&project.folder()).unwrap();
    let kept = variants.open(&blue).unwrap();
    let renamed = variants.rename(&kept, "Sea").unwrap();
    assert_eq!(is_current(), Ok(true));
    let over = variants.keep_over(&renamed, &tinted([0, 0, 201])).unwrap();
    assert_eq!(is_current(), Ok(false));
    variants.delete(&over).unwrap();
    let why = is_current().unwrap_err();
    assert!(why.contains(&blue), "{why}");
    fs::remove_file(project.at(SCRIPT)).unwrap();
    let why = is_current().unwrap_err();
    assert!(
        why.starts_with("the script furniture/chair.kasset"),
        "{why}"
    );
}

#[test]
fn a_picture_of_the_variant_went_in() {
    let project = Project::new();
    project.put("wool.png", "wool");
    let picture = PathBuf::from("wool.png");
    let mut changes = Changes::default();
    let settings = Settings {
        texture: Worn::inside(&BTreeMap::from([(Role::Colour, picture)])).map(Said::To),
        ..Settings::default()
    };
    changes.put(Target::Model, settings);
    let wool = project.keep(&changes);
    let origin = project.origin(Some(&wool), &Choices::default(), Detail::Fine);
    assert!(origin.elsewhere.is_empty());
    project.export(&origin, FILE, 1.0).unwrap();
    assert_eq!(project.one(), CURRENT);
    project.put("wool.png", "painted again");
    assert_eq!(project.one().is_current, Ok(false));
}

#[test]
fn what_is_not_known_in_a_record_is_kept() {
    let project = Project::new();
    let written = project.export(&project.plain(), FILE, 1.0).unwrap();
    let record = written.export.record_path();
    let text = fs::read_to_string(project.at(&record)).unwrap();
    let mine = text
        .replace("version = 1\n", "# mine\nversion = 1\nlater = { a = 1 }\n")
        .replace("made = ", "# of the shop\nmade = ")
        + "\n[more]\nb = 2 # two\n";
    for ends in ["\n", "\r\n"] {
        project.put(&record, mine.replace('\n', ends));
        project.put(SCRIPT, format!("another{ends}"));
        let written = project.export(&project.plain(), FILE, 2.0).unwrap();
        assert!(!written.is_unchanged && written.export.record_path() == record);
        let text = fs::read_to_string(project.at(&record)).unwrap();
        println!("{text}");
        for kept in [
            "# mine",
            "later = { a = 1 }",
            "# of the shop",
            "[more]",
            "b = 2 # two",
        ] {
            assert!(text.contains(kept), "{kept}");
        }
        assert_eq!(text.contains('\r'), ends == "\r\n");
        assert_eq!(project.one(), CURRENT);
    }

    // One of a later version is not read, and not touched.
    let later = text.replace("version = 1", "version = 2");
    project.put(&record, &later);
    let listed = project.exports().list().unwrap();
    assert_eq!((listed.exports.len(), listed.unread.len()), (0, 1));
    let before = project.files();
    let refused = project.export(&project.plain(), FILE, 3.0);
    assert!(
        matches!(refused, Err(ExportError::Later(_, 2))),
        "{refused:?}"
    );
    assert_eq!(project.files(), before);
}

#[test]
fn only_the_same_export_is_written_over() {
    let project = Project::new();
    let blue = project.keep(&tinted([0, 0, 200]));
    let plain = project.plain();
    project.export(&plain, FILE, 1.0).unwrap();
    let before = project.files();

    let of_blue = project.origin(Some(&blue), &Choices::default(), Detail::Fine);
    let refused = project.export(&of_blue, FILE, 2.0);
    assert!(matches!(refused, Err(ExportError::Taken(_))), "{refused:?}");
    // Nor when it is claimed to be the same.
    let exports = project.exports();
    let was = exports.list().unwrap().exports.remove(0);
    for was in [Some(&was), None] {
        let refused = exports.write(&of_blue, FILE, was, &model(2.0));
        assert!(matches!(refused, Err(ExportError::Taken(_))), "{refused:?}");
    }
    // Other settings are for who names the file.
    let wide = project.origin(None, &width(0.7), Detail::Fine);
    let refused = exports.before(&wide, FILE, false);
    assert!(matches!(refused, Err(ExportError::Taken(_))), "{refused:?}");
    assert_eq!(project.files(), before);
    project.export(&wide, FILE, 2.0).unwrap();
    assert_eq!(project.checked().len(), 1);

    // Written by something else since, even by Kassets.
    let elsewhere = project.at("furniture/other.glb");
    glb::write(&model(5.0), &elsewhere, &glb::Options::default()).unwrap();
    fs::rename(&elsewhere, project.at(FILE)).unwrap();
    assert_eq!(project.one().place, Place::Changed);
    let before = project.files();
    let refused = project.export(&wide, FILE, 3.0);
    assert!(
        matches!(refused, Err(ExportError::NotAsWritten(_))),
        "{refused:?}"
    );
    // One that Kassets wrote without a record.
    glb::write(&model(5.0), &elsewhere, &glb::Options::default()).unwrap();
    let refused = project.export(&wide, "furniture/other.glb", 3.0);
    assert!(
        matches!(refused, Err(ExportError::Foreign(_))),
        "{refused:?}"
    );
    fs::remove_file(elsewhere).unwrap();
    assert_eq!(project.files(), before);

    // It was taken away: it comes back.
    fs::remove_file(project.at(FILE)).unwrap();
    assert_eq!(project.one().place, Place::Gone);
    project.export(&wide, FILE, 3.0).unwrap();
    assert_eq!(project.one(), CURRENT);
}

#[test]
fn two_names_that_differ_by_their_case_are_refused() {
    let project = Project::new();
    project.put("furniture/Chair.glb", "of the artist");
    let refused = project.export(&project.plain(), FILE, 1.0);
    assert!(matches!(refused, Err(ExportError::Case(_))), "{refused:?}");
    assert!(!project.at("kassets").exists());
    fs::remove_file(project.at("furniture/Chair.glb")).unwrap();
    project
        .export(&project.plain(), "furniture/CHAIR.GLB", 1.0)
        .unwrap();
    // The record alone is enough.
    fs::remove_file(project.at("furniture/CHAIR.GLB")).unwrap();
    let refused = project.export(&project.plain(), FILE, 1.0);
    assert!(matches!(refused, Err(ExportError::Case(_))), "{refused:?}");
}

#[test]
fn a_file_that_cannot_be_written_leaves_nothing() {
    let project = Project::new();
    let origin = project.plain();
    let before = project.files();
    let long = format!("furniture/{}.glb", "a".repeat(300));
    for file in [
        "nowhere/chair.glb",
        &long,
        "furniture/a\0b.glb",
        "chair.gltf",
        "chair.obj",
    ] {
        let refused = project.export(&origin, file, 1.0).unwrap_err();
        println!("{refused}");
        assert_eq!(project.files(), before, "{file:?}");
        assert!(!project.at("kassets").exists(), "{file:?}");
    }
    let said = project.export(&origin, "chair.obj", 1.0).unwrap_err();
    assert!(said.to_string().contains("GLB and FBX"), "{said}");

    // A folder without the right to write, for the file, then for the record alone.
    let set = |name: &str, mode| {
        fs::set_permissions(project.at(name), fs::Permissions::from_mode(mode)).unwrap();
    };
    set("furniture", 0o555);
    if fs::write(project.at("furniture/probe"), "").is_ok() {
        // The superuser writes anywhere: there is nothing to see.
        return;
    }
    project.export(&origin, FILE, 1.0).unwrap_err();
    assert!(!project.at("kassets").exists());
    set("furniture", 0o755);
    project.export(&origin, FILE, 1.0).unwrap();
    let before = project.files();
    set(EXPORTS, 0o555);
    project.export(&origin, FILE, 2.0).unwrap_err();
    set(EXPORTS, 0o755);
    assert_eq!(project.files(), before);
    // A file that its owner does not want to be written.
    set(FILE, 0o444);
    project.export(&origin, FILE, 2.0).unwrap_err();
    assert_eq!(project.files(), before);
}

#[test]
fn no_link_is_followed() {
    let project = Project::new();
    let outside = TempDir::new().unwrap();
    let origin = project.plain();
    let exports = project.exports();
    symlink(outside.path(), project.at("away")).unwrap();
    let refused = exports.file_at(&project.at("away/chair.glb"));
    assert!(
        matches!(refused, Err(ExportError::Kept(KeptError::Link(_)))),
        "{refused:?}"
    );
    let refused = project.export(&origin, "away/chair.glb", 1.0);
    assert!(refused.is_err(), "{refused:?}");

    // The file itself.
    let mine = outside.path().join("mine.glb");
    fs::write(&mine, "mine").unwrap();
    symlink(&mine, project.at(FILE)).unwrap();
    assert!(exports.file_at(&project.at(FILE)).is_err());
    assert!(project.export(&origin, FILE, 1.0).is_err());
    fs::remove_file(project.at(FILE)).unwrap();

    // The folder of the records.
    fs::create_dir_all(project.at("kassets")).unwrap();
    symlink(outside.path(), project.at(EXPORTS)).unwrap();
    assert!(project.exports().list().is_err());
    assert!(project.export(&origin, FILE, 1.0).is_err());
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 1);
    assert_eq!(fs::read(mine).unwrap(), b"mine");
    assert!(!project.at(FILE).exists());
}

#[test]
fn a_file_is_named_from_the_project() {
    let project = Project::new();
    let exports = project.exports();
    let at = |path: &Path| exports.file_at(path).unwrap();
    assert_eq!(at(&project.at(FILE)).as_deref(), Some(FILE));
    let back = project.at("furniture/../chair.GLB");
    assert_eq!(at(&back).as_deref(), Some("chair.GLB"));
    let outside = TempDir::new().unwrap();
    assert_eq!(at(&outside.path().join("chair.glb")), None);
    assert!(exports.file_at(&project.at("nowhere/chair.glb")).is_err());

    let script = project.at(SCRIPT);
    let default = |detail| exports.default_file(&script, None, detail).unwrap();
    assert_eq!(default(Detail::Fine), FILE);
    assert_eq!(default(Detail::Light), "furniture/chair-light.glb");
}

#[test]
fn a_record_made_for_harm_is_refused() {
    let project = Project::new();
    let written = project.export(&project.plain(), FILE, 1.0).unwrap();
    let record = written.export.record_path();
    let text = fs::read_to_string(project.at(&record)).unwrap();
    let number = "0".repeat(63);
    for (from, to) in [
        ("file = \"", "file = \"../"),
        ("file = \"", "file = \"/"),
        ("script = \"", "script = \"../../"),
        ("  \"furniture/fabric.png\"", "  \"/etc/passwd\""),
        ("  \"furniture/fabric.png\"", "  \"../secret\""),
        ("  \"furniture/fabric.png\"", "  7"),
        ("detail = \"fine\"", "detail = \"rough\""),
        ("detail = \"fine\"", "detail = 1"),
        ("made = \"", &format!("made = \"{number}")),
        ("content = ", "content = [] #"),
        ("version = 1", "version = 1\nsettings = 3"),
        ("version = 1", "version = 1\nsettings = { \"a b\" = 3 }"),
        ("version = 1", "version = \"1\""),
        ("version = 1", "version"),
    ] {
        project.put(&record, text.replacen(from, to, 1));
        let listed = project.exports().list().unwrap();
        assert_eq!((listed.exports.len(), listed.unread.len()), (0, 1), "{to}");
        println!("{}", listed.unread[0].1);
    }
    for bytes in [
        vec![b'#'; (1 << 20) + 1],
        b"file = \"\xff\"".to_vec(),
        Vec::new(),
    ] {
        project.put(&record, bytes);
        assert_eq!(project.exports().list().unwrap().unread.len(), 1);
    }
    // A variant that leads elsewhere is one that is not there.
    let away = text.replacen("detail", "variant = \"../../away\"\ndetail", 1);
    project.put(&record, away);
    assert!(project.one().is_current.is_err());
    // What a source has become is not read out of the project.
    project.put(&record, &text);
    let fabric = project.at("furniture/fabric.png");
    fs::remove_file(&fabric).unwrap();
    symlink("/dev/zero", &fabric).unwrap();
    assert_eq!(project.one().is_current, Ok(false));
}

#[test]
fn an_export_is_found_by_its_content_alone() {
    let project = Project::new();
    project.export(&project.plain(), FILE, 1.0).unwrap();
    let moved = "old/chairs/seat.glb";
    fs::create_dir_all(project.at("old/chairs")).unwrap();
    fs::rename(project.at(FILE), project.at(moved)).unwrap();
    // Of the same size, and not the same.
    let mut other = fs::read(project.at(moved)).unwrap();
    *other.last_mut().unwrap() ^= 1;
    project.put("old/other.glb", &other);
    assert_eq!(project.one().place, Place::Moved(moved.into()));

    // With a copy, nobody knows.
    fs::copy(project.at(moved), project.at("old/copy.glb")).unwrap();
    let both = vec![moved.to_owned(), "old/copy.glb".to_owned()];
    assert_eq!(project.one().place, Place::Several(both));
    fs::remove_file(project.at("old/copy.glb")).unwrap();

    // A new one goes there, unless somebody names the place of before.
    let (exports, origin) = (project.exports(), project.plain());
    let target = |file, is_named| exports.target(&origin, file, is_named).unwrap();
    assert_eq!(target(FILE, false).0, moved);
    assert_eq!(target(FILE, true).0, FILE);
    let (at, before) = target(moved, true);
    assert_eq!((at.as_str(), before.unwrap().file.as_str()), (moved, FILE));

    let was = exports.list().unwrap().exports.remove(0);
    assert!(exports.follow(&was, "old/other.glb").is_err());
    let before = fs::read_to_string(project.at(&was.record_path())).unwrap();
    let now = exports.follow(&was, moved).unwrap();
    assert_eq!((now.file.as_str(), &now.record), (moved, &was.record));
    let after = fs::read_to_string(project.at(&was.record_path())).unwrap();
    assert_eq!(after, before.replace(FILE, moved));
    assert_eq!(project.one(), CURRENT);
    // The record is not the one that was read any more.
    assert!(exports.follow(&was, moved).is_err());

    // The same content belongs to another export: it is not this one.
    fs::remove_file(project.at(moved)).unwrap();
    let blue = project.keep(&tinted([0, 0, 200]));
    let of_blue = project.origin(Some(&blue), &Choices::default(), Detail::Fine);
    project.export(&of_blue, "blue.glb", 1.0).unwrap();
    let places: Vec<Place> = project.checked().into_iter().map(|it| it.1.place).collect();
    assert_eq!(places, [Place::There, Place::Gone]);
}

#[test]
fn several_at_once_leave_one_file_and_its_record() {
    let project = Project::new();
    let origin = project.plain();
    let done: Vec<bool> = thread::scope(|scope| {
        let threads: Vec<_> = (0..8)
            .map(|round| {
                let (project, origin) = (&project, &origin);
                scope.spawn(move || project.export(origin, FILE, 1.0 + round as f32).is_ok())
            })
            .collect();
        threads.into_iter().map(|it| it.join().unwrap()).collect()
    });
    assert!(done.contains(&true));
    // Whoever came last, the record is the one of the file.
    assert_eq!(project.one(), CURRENT);
    assert_eq!(fs::read_dir(project.at(EXPORTS)).unwrap().count(), 1);
}

#[test]
fn an_export_is_taken_back_to_the_byte() {
    let project = Project::new();
    let before = project.files();
    let first = project.export(&project.plain(), FILE, 1.0).unwrap();
    project.exports().take_back(&first.undo).unwrap();
    assert_eq!(project.files(), before);
    assert!(!project.at("kassets").exists());

    // One that took the place of another.
    project.export(&project.plain(), FILE, 1.0).unwrap();
    let before = project.files();
    project.put(SCRIPT, "a wider chair");
    let second = project.export(&project.plain(), FILE, 2.0).unwrap();
    assert!(second.undo.size() > before[&project.at(FILE)].len());
    project.exports().take_back(&second.undo).unwrap();
    project.put(SCRIPT, "a chair");
    assert_eq!(project.files(), before);
    assert_eq!(project.one(), CURRENT);
    // Once.
    let refused = project.exports().take_back(&second.undo);
    assert!(
        matches!(refused, Err(ExportError::Stopped(_))),
        "{refused:?}"
    );
    assert_eq!(project.files(), before);

    // Nothing was written: nothing is taken back.
    let same = project.export(&project.plain(), FILE, 1.0).unwrap();
    assert!(same.is_unchanged && same.undo.is_empty());
}

#[test]
fn what_something_else_wrote_since_is_not_taken_back() {
    let project = Project::new();
    let written = project.export(&project.plain(), FILE, 1.0).unwrap();
    let record = written.export.record_path();
    for name in [FILE, record.as_str()] {
        let ours = fs::read(project.at(name)).unwrap();
        project.put(name, "somebody else's");
        let before = project.files();
        let refused = project.exports().take_back(&written.undo);
        assert!(
            matches!(&refused, Err(ExportError::Stopped(it)) if it.error.is_none()),
            "{refused:?}"
        );
        assert_eq!(project.files(), before);
        project.put(name, ours);
    }
    // All was taken away: nothing is made for it.
    fs::remove_dir_all(project.at("kassets")).unwrap();
    let before = project.files();
    project.exports().take_back(&written.undo).unwrap_err();
    assert_eq!(project.files(), before);
    assert!(!project.at("kassets").exists());

    // What somebody put in the folder stays, and the folder with it.
    fs::remove_file(project.at(FILE)).unwrap();
    let written = project.export(&project.plain(), FILE, 1.0).unwrap();
    project.put("kassets/exports/notes.txt", "mine");
    project.exports().take_back(&written.undo).unwrap();
    assert!(!project.at(FILE).exists());
    assert!(project.at("kassets/exports/notes.txt").exists());

    // No link is followed there either.
    let written = project.export(&project.plain(), FILE, 1.0).unwrap();
    fs::rename(project.at("furniture"), project.at("away")).unwrap();
    symlink(project.at("away"), project.at("furniture")).unwrap();
    let refused = project.exports().take_back(&written.undo);
    assert!(
        matches!(refused, Err(ExportError::Kept(KeptError::Link(_)))),
        "{refused:?}"
    );
    assert!(project.at("away/chair.glb").exists());
}

#[test]
fn several_exports_are_taken_back_together() {
    let project = Project::new();
    let before = project.files();
    let light = project.origin(None, &Choices::default(), Detail::Light);
    let mut all = project.export(&project.plain(), FILE, 1.0).unwrap().undo;
    let other = "furniture/chair-light.glb";
    all.then(project.export(&light, other, 2.0).unwrap().undo);
    // The first one was made again meanwhile.
    project.put(SCRIPT, "a wider chair");
    all.then(project.export(&project.plain(), FILE, 3.0).unwrap().undo);
    project.put(SCRIPT, "a chair");

    // One of them is not ours any more: none is taken back.
    let ours = fs::read(project.at(other)).unwrap();
    project.put(other, "somebody else's");
    let changed = project.files();
    project.exports().take_back(&all).unwrap_err();
    assert_eq!(project.files(), changed);
    project.put(other, ours);
    project.exports().take_back(&all).unwrap();
    assert_eq!(project.files(), before);
    assert!(!project.at("kassets").exists());
}

#[test]
fn those_of_one_script_are_checked_alone() {
    let project = Project::new();
    project.export(&project.plain(), FILE, 1.0).unwrap();
    let light = project.origin(None, &Choices::default(), Detail::Light);
    project
        .export(&light, "furniture/chair-light.glb", 2.0)
        .unwrap();
    let state = |script: &str| {
        let exports = project.exports();
        let checked = exports.check_of(&exports.list().unwrap(), script);
        let state = checked.into_iter().map(|(export, it)| (export.file, it));
        state.collect::<Vec<_>>()
    };
    assert!(state("furniture/caster.luau").is_empty());
    let both = ["furniture/chair-light.glb", FILE].map(str::to_owned);
    let current = both.clone().map(|file| (file, CURRENT));
    assert_eq!(state(SCRIPT), current);
    // It is looked for among all those of the project.
    fs::rename(project.at(FILE), project.at("seat.glb")).unwrap();
    let moved = Checked {
        place: Place::Moved("seat.glb".to_owned()),
        ..CURRENT
    };
    let [first, second] = both;
    assert_eq!(state(SCRIPT), [(first, CURRENT), (second, moved)]);
}

#[test]
fn two_records_of_one_file_are_said() {
    let project = Project::new();
    let written = project.export(&project.plain(), FILE, 1.0).unwrap();
    let text = fs::read(project.at(&written.export.record_path())).unwrap();
    project.put(&format!("{EXPORTS}/from-a-branch.toml"), text);
    let refused = project.export(&project.plain(), FILE, 2.0);
    assert!(matches!(refused, Err(ExportError::Twice(_))), "{refused:?}");
}

/// The files that are filed under the chair, and those that are at a glance.
fn filed(project: &Project, numbers: &mut Numbers) -> [Vec<String>; 2] {
    let exports = project.exports();
    let listed = exports.list().unwrap();
    [
        exports.filed(&listed, numbers),
        exports.filed_by_size(&listed),
    ]
    .map(|filed| {
        assert!(filed.values().all(|script| *script == project.at(SCRIPT)));
        let files = filed
            .keys()
            .map(|file| file.strip_prefix(project.at("")).unwrap());
        files.map(|file| file.display().to_string()).collect()
    })
}

#[test]
fn only_an_export_that_is_as_it_was_written_is_filed() {
    let project = Project::new();
    let mut numbers = Numbers::default();
    let none: [Vec<String>; 2] = [vec![], vec![]];
    assert_eq!(filed(&project, &mut numbers), none);
    let written = project.export(&project.plain(), FILE, 1.0).unwrap();
    project.put("furniture/other.glb", "somebody else's");
    let one = [vec![FILE.to_owned()], vec![FILE.to_owned()]];
    assert_eq!(filed(&project, &mut numbers), one);
    // Out of date or not.
    project.put(SCRIPT, "another chair");
    assert_eq!(filed(&project, &mut numbers), one);

    // Changed since, and of the same size: only the reading of it says so.
    let was = fs::read(project.at(FILE)).unwrap();
    let mut other = was.clone();
    *other.last_mut().unwrap() ^= 1;
    project.put(FILE, &other);
    numbers.forget(&project.at(FILE));
    assert_eq!(filed(&project, &mut numbers), [vec![], one[1].clone()]);
    project.put(FILE, "longer or shorter");
    assert_eq!(filed(&project, &mut numbers), none);
    project.put(FILE, &was);
    numbers.forget(&project.at(FILE));

    // Two records say it.
    let record = project.at(&written.export.record_path());
    let twin = record.with_file_name("from-a-branch.toml");
    fs::copy(&record, &twin).unwrap();
    assert_eq!(filed(&project, &mut numbers), none);
    fs::remove_file(twin).unwrap();
    assert_eq!(filed(&project, &mut numbers), one);

    // Moved, then copied: which one it is, nobody can tell.
    let moved = "seat.glb".to_owned();
    fs::rename(project.at(FILE), project.at(&moved)).unwrap();
    assert_eq!(filed(&project, &mut numbers), [vec![moved.clone()], vec![]]);
    fs::copy(project.at(&moved), project.at("copy.glb")).unwrap();
    assert_eq!(filed(&project, &mut numbers), none);
}

#[test]
fn an_export_that_did_not_change_is_read_once() {
    let project = Project::new();
    project.export(&project.plain(), FILE, 1.0).unwrap();
    let mut numbers = Numbers::default();
    let is_filed = |numbers: &mut Numbers| !filed(&project, numbers)[0].is_empty();
    assert!(is_filed(&mut numbers));
    // Another content under the same size and the same date is not seen, as it is not read.
    let path = project.at(FILE);
    let date = fs::metadata(&path).unwrap().modified().unwrap();
    let write = |bytes: &[u8], date: SystemTime| {
        fs::write(&path, bytes).unwrap();
        let file = fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(date).unwrap();
    };
    let mut other = fs::read(&path).unwrap();
    *other.last_mut().unwrap() ^= 1;
    write(&other, date);
    assert!(is_filed(&mut numbers));
    // The watch told of it, or it has another date.
    numbers.forget(&path);
    assert!(!is_filed(&mut numbers));
    *other.last_mut().unwrap() ^= 1;
    write(&other, date + Duration::from_secs(1));
    assert!(is_filed(&mut numbers));
}

#[test]
fn a_hundred_records_and_one_change_read_one_file() {
    let project = Project::new();
    let origin = project.plain();
    let files: Vec<String> = (0..100)
        .map(|n| format!("furniture/chair-{n}.glb"))
        .collect();
    for (n, file) in files.iter().enumerate() {
        project.export(&origin, file, 1.0 + n as f32).unwrap();
    }
    let exports = project.exports();
    let listed = exports.list().unwrap();
    let there =
        |checked: Vec<Checked>| checked.iter().filter(|it| it.place == Place::There).count();
    let mut numbers = Numbers::default();
    assert_eq!(there(exports.check_with(&listed, &mut numbers)), 100);

    // Each file gets another content under the same size and the same date: only one that is read
    // says so.
    let change = |file: &str, later: Duration| {
        let path = project.at(file);
        let date = fs::metadata(&path).unwrap().modified().unwrap();
        let mut bytes = fs::read(&path).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(&path, bytes).unwrap();
        let file = fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(date + later).unwrap();
    };
    for file in &files[1..] {
        change(file, Duration::ZERO);
    }
    // One is changed as anybody changes it.
    change(&files[0], Duration::from_secs(1));
    assert_eq!(there(exports.check_with(&listed, &mut numbers)), 99);
    // Without what was read before, each is read.
    assert_eq!(there(exports.check(&listed)), 0);
}

#[test]
fn the_project_is_found_by_its_exports() {
    let project = Project::new();
    project.export(&project.plain(), FILE, 1.0).unwrap();
    fs::remove_file(project.at("kassets.toml")).unwrap();
    let inside = Folder::open(&project.at("furniture")).unwrap();
    assert_eq!(Exports::of(&inside).unwrap().root(), project.at(""));
}

/// The exports are out of date when what writes them changes, and only by this number. When this fails,
/// the same model gives another file: raise `MADE_BY`, and write both here.
#[test]
fn another_writing_has_another_version() {
    let mut picture = std::io::Cursor::new(Vec::new());
    let blue = image::RgbImage::from_pixel(2, 2, image::Rgb([20, 40, 200]));
    blue.write_to(&mut picture, image::ImageFormat::Png)
        .unwrap();
    let mut model = model(0.5);
    let map = Map {
        texture: 0,
        channel: Channel::Rgb,
        uv_set: 0,
        uv_transform: kassets_core::glam::Affine2::IDENTITY,
        wrap: [Wrap::Repeat; 2],
    };
    model.textures.push(Texture {
        name: "blue".into(),
        source: TextureSource::Embedded(picture.into_inner().into()),
        found: None,
    });
    model.materials.push(Material {
        name: "paint".into(),
        base_color_map: Some(map),
        ..Material::default()
    });
    let surface = &mut model.meshes[0].surfaces[0];
    surface.material = Some(0);
    surface.uv_sets = vec![vec![Vec2::ZERO, Vec2::X, Vec2::Y]];
    let home = TempDir::new().unwrap();
    // Under a tint, which makes a new picture.
    let places = kassets_core::changes::Places::of(&model);
    let looks = places.looks(&tinted([200, 90, 30]));
    let folder = Folder::open(home.path()).unwrap();
    let limits = kassets_core::Limits::default();
    let seen = kassets_core::export::as_seen(&model, &looks, &folder, &limits).unwrap();
    let path = home.path().join("model.glb");
    glb::write(&seen.model, &path, &glb::Options::default()).unwrap();
    let bytes = fs::read(path).unwrap();
    let hash_of = |bytes: &[u8]| {
        bytes
            .iter()
            .fold(0xcbf2_9ce4_8422_2325, |hash: u64, &byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
            })
    };
    let hash = hash_of(&bytes);
    assert!(
        (MADE_BY, hash) == (6, 0x6b08_8252_a3e9_1233),
        "it is now ({MADE_BY}, {hash:#018x})"
    );

    // An FBX is two files.
    let path = home.path().join("model.fbx");
    kassets_core::fbx::write(&seen.model, &path, false).unwrap();
    let folder = fs::read_dir(home.path().join("model_textures")).unwrap();
    let pictures: Vec<PathBuf> = folder.map(|it| it.unwrap().path()).collect();
    assert_eq!(pictures.len(), 1);
    let hash = hash_of(&[fs::read(path).unwrap(), fs::read(&pictures[0]).unwrap()].concat());
    assert!(
        (MADE_BY, hash) == (6, 0x4896_dbdc_e121_26a7),
        "of an FBX, it is now ({MADE_BY}, {hash:#018x})"
    );
}

const FBX: &str = "furniture/chair.fbx";

/// The triangle, with a picture of this grey.
fn painted(grey: u8) -> Model {
    let mut picture = std::io::Cursor::new(Vec::new());
    let plain = image::RgbImage::from_pixel(2, 2, image::Rgb([grey; 3]));
    plain
        .write_to(&mut picture, image::ImageFormat::Png)
        .unwrap();
    let mut model = model(1.0);
    model.textures.push(Texture {
        name: "fabric".into(),
        source: TextureSource::Embedded(picture.into_inner().into()),
        found: None,
    });
    model.materials.push(Material {
        name: "fabric".into(),
        base_color: Vec3::ONE,
        base_color_map: Some(Map {
            texture: 0,
            channel: Channel::Rgb,
            uv_set: 0,
            uv_transform: kassets_core::glam::Affine2::IDENTITY,
            wrap: [Wrap::Repeat; 2],
        }),
        ..Material::default()
    });
    model.meshes[0].surfaces[0].material = Some(0);
    model
}

impl Project {
    /// Exports the painted triangle as an FBX, as the command does it.
    fn export_fbx(&self, grey: u8) -> Result<Written, ExportError> {
        let (exports, origin) = (self.exports(), self.plain());
        let (file, before) = exports.target(&origin, FBX, true)?;
        exports.write(&origin, &file, before.as_ref(), &painted(grey))
    }

    /// The pictures beside the FBX.
    fn pictures(&self, folder: &str) -> Vec<PathBuf> {
        let there = fs::read_dir(self.at(folder)).unwrap();
        there.map(|entry| entry.unwrap().path()).collect()
    }
}

#[test]
fn an_fbx_is_exported_with_its_pictures() {
    let project = Project::new();
    let empty = project.files();
    let first = project.export_fbx(90).unwrap();
    assert_eq!(first.export.file, FBX);
    assert_eq!(project.one(), CURRENT);
    let pictures = project.pictures("furniture/chair_textures");
    assert_eq!(pictures.len(), 1);
    let name = pictures[0].file_name().unwrap().to_str().unwrap();
    let record = fs::read_to_string(project.at(&first.export.record_path())).unwrap();
    let says = format!("pictures = [\n  \"chair_textures/{name}\",\n]\n");
    assert!(record.contains(&says), "{record}");

    // The same again changes nothing.
    let one = project.files();
    assert!(project.export_fbx(90).unwrap().is_unchanged);
    assert_eq!(project.files(), one);

    // Another picture has another name, and all of it is taken back to the byte.
    let second = project.export_fbx(120).unwrap();
    assert_eq!(project.one(), CURRENT);
    assert_eq!(project.pictures("furniture/chair_textures").len(), 2);
    project.exports().take_back(&second.undo).unwrap();
    assert_eq!(project.files(), one);
    project.exports().take_back(&first.undo).unwrap();
    assert_eq!(project.files(), empty);
    assert!(!project.at("furniture/chair_textures").exists());
}

#[test]
fn an_fbx_without_its_pictures_is_out_of_date() {
    let project = Project::new();
    project.export_fbx(90).unwrap();
    let whole = project.files();
    fs::remove_file(&project.pictures("furniture/chair_textures")[0]).unwrap();
    let late = Checked {
        is_current: Ok(false),
        place: Place::There,
    };
    assert_eq!(project.one(), late);
    let exports = project.exports();
    let of_it = exports.check_of(&exports.list().unwrap(), SCRIPT);
    assert_eq!(of_it[0].1, late);
    // To export it again is enough.
    assert!(!project.export_fbx(90).unwrap().is_unchanged);
    assert_eq!(project.files(), whole);
    assert_eq!(project.one(), CURRENT);

    // Moved alone it lacks them, moved with them it is whole.
    fs::create_dir(project.at("shop")).unwrap();
    fs::rename(project.at(FBX), project.at("shop/seat.fbx")).unwrap();
    let moved = Place::Moved("shop/seat.fbx".into());
    let found = project.one();
    assert_eq!((found.is_current, &found.place), (Ok(false), &moved));
    let (from, to) = ("furniture/chair_textures", "shop/chair_textures");
    fs::rename(project.at(from), project.at(to)).unwrap();
    let found = project.one();
    assert_eq!((found.is_current, &found.place), (Ok(true), &moved));
}

#[test]
fn an_fbx_that_cannot_be_whole_is_not_written() {
    let project = Project::new();
    project.export_fbx(90).unwrap();
    let picture = project.pictures("furniture/chair_textures").remove(0);

    // A picture that somebody changed is theirs.
    fs::write(&picture, "theirs").unwrap();
    let before = project.files();
    let refused = project.export_fbx(90).unwrap_err().to_string();
    let name = picture.file_name().unwrap().to_str().unwrap();
    assert!(refused.contains(name), "{refused}");
    assert_eq!(project.files(), before);

    // A link leads nobody knows where.
    let outside = TempDir::new().unwrap();
    fs::remove_dir_all(project.at("furniture/chair_textures")).unwrap();
    symlink(outside.path(), project.at("furniture/chair_textures")).unwrap();
    let refused = project.export_fbx(120).unwrap_err();
    assert!(
        matches!(refused, ExportError::Kept(KeptError::Link(_))),
        "{refused:?}"
    );
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    fs::remove_file(project.at("furniture/chair_textures")).unwrap();

    // A file that is no export is left, and no folder is made for it.
    let project = Project::new();
    project.put(FBX, "theirs");
    let before = project.files();
    let refused = project.export_fbx(90).unwrap_err();
    assert!(matches!(refused, ExportError::Foreign(_)), "{refused:?}");
    assert_eq!(project.files(), before);
    assert!(!project.at("furniture/chair_textures").exists());
}

#[test]
fn a_picture_that_another_export_lists_is_not_taken_back() {
    let project = Project::new();
    project.put(
        "kassets.toml",
        "[export]\nmodels = \"models\"\nformat = \"fbx\"\n",
    );
    let (exports, origin) = (project.exports(), project.plain());
    let first = exports
        .write(&origin, "models/chair/chair.fbx", None, &painted(90))
        .unwrap();
    let pictures = project.pictures("models/chair/textures");
    assert_eq!(pictures.len(), 1);
    // The other one has the same picture: it is not written again.
    exports
        .write(&origin, "models/chair/seat.fbx", None, &painted(90))
        .unwrap();
    assert_eq!(project.pictures("models/chair/textures"), pictures);

    exports.take_back(&first.undo).unwrap();
    assert!(!project.at("models/chair/chair.fbx").exists());
    assert!(pictures[0].is_file());
    assert_eq!(project.one(), CURRENT);
}

#[test]
fn an_export_out_of_the_project_is_taken_back_with_its_folders() {
    let home = TempDir::new().unwrap();
    let root = fs::canonicalize(home.path()).unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    let kit = root.join("kit");
    fs::create_dir(&kit).unwrap();
    let export = "[export]\nmodels = \"../Assets/Models\"\nformat = \"fbx\"\n";
    fs::write(kit.join("kassets.toml"), export).unwrap();
    let script = kit.join("chair.kasset");
    fs::write(&script, "a chair").unwrap();
    let exports = Exports::of(&Folder::open(&kit).unwrap()).unwrap();
    let inputs = Inputs {
        script: &script,
        variant: None,
        settings: &Choices::default(),
        detail: Detail::Fine,
        files: &[],
    };
    let origin = exports.origin(&inputs).unwrap();
    let file = exports.default_file(&script, None, Detail::Fine).unwrap();
    assert_eq!(file, "../Assets/Models/chair/chair.fbx");
    let written = exports.write(&origin, &file, None, &painted(90)).unwrap();
    assert!(root.join("Assets/Models/chair/textures").is_dir());

    exports.take_back(&written.undo).unwrap();
    assert!(!root.join("Assets").exists());
    assert!(!kit.join("kassets").exists());
}

impl Project {
    /// Writes a model over the export of [`FILE`], as the command does it.
    fn export_model(&self, model: &Model) -> Written {
        let (exports, origin) = (self.exports(), self.plain());
        let (file, before) = exports.target(&origin, FILE, true).unwrap();
        exports
            .write(&origin, &file, before.as_ref(), model)
            .unwrap()
    }

    fn record_of(&self, written: &Written) -> String {
        fs::read_to_string(self.at(&written.export.record_path())).unwrap()
    }
}

#[test]
fn the_names_of_the_parts_are_left_out_of_a_record_they_would_make_too_large() {
    let project = Project::new();
    project.export(&project.plain(), FILE, 1.0).unwrap();
    let mut many = model(1.0);
    for rank in 0..20_000 {
        many.parts.push(Part {
            name: format!("{rank:05}{}", "-".repeat(60)),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: None,
            volume: None,
        });
    }
    let written = project.export_model(&many);
    // Nothing is said of them.
    assert!(written.parts_gone.is_empty());
    let record = project.record_of(&written);
    assert!(!record.contains("part_paths"), "{} bytes", record.len());
    assert_eq!(project.one(), CURRENT);
}

#[test]
fn a_model_without_named_parts_leaves_an_empty_list() {
    let project = Project::new();
    project.export(&project.plain(), FILE, 1.0).unwrap();
    let unnamed = |width: f32| {
        let mut model = model(width);
        model.parts[0].name = String::new();
        model
    };
    let written = project.export_model(&unnamed(2.0));
    assert_eq!(written.parts_gone, ["chair"]);
    let record = project.record_of(&written);
    assert!(record.contains("\npart_paths = []\n"), "{record}");
    // It is said once.
    let written = project.export_model(&unnamed(3.0));
    assert!(written.parts_gone.is_empty());
    assert!(project.record_of(&written).contains("\npart_paths = []\n"));

    // Without names before and now, there is no list.
    let project = Project::new();
    project.export_model(&unnamed(1.0));
    let written = project.export_model(&unnamed(2.0));
    assert!(!project.record_of(&written).contains("part_paths"));
}

/// A rack whose parts are these, by their names and the place of their holders.
fn rack(parts: &[(&str, Option<usize>)]) -> Model {
    let mut rack = model(1.0);
    let part = |&(name, parent): &(&str, Option<usize>)| Part {
        name: name.into(),
        rank: 1,
        parent,
        local: Mat4::IDENTITY,
        world: Mat4::IDENTITY,
        mesh: Some(0),
        volume: None,
    };
    rack.parts = parts.iter().map(part).collect();
    rack
}

const PEGS: [(&str, Option<usize>); 5] = [
    ("rack", None),
    ("left", Some(0)),
    ("peg", Some(1)),
    ("right", Some(0)),
    ("peg", Some(3)),
];

#[test]
fn a_part_that_goes_under_one_holder_is_said() {
    let project = Project::new();
    project.export(&project.plain(), FILE, 1.0).unwrap();
    project.export_model(&rack(&PEGS));
    let written = project.export_model(&rack(&PEGS[..4]));
    assert_eq!(written.parts_gone, ["rack/right/peg"]);
}

#[test]
fn a_part_under_another_holder_is_one_that_goes_and_one_that_comes() {
    let project = Project::new();
    project.export(&project.plain(), FILE, 1.0).unwrap();
    let on_the_left = [PEGS[0], PEGS[1], PEGS[2], PEGS[3]];
    project.export_model(&rack(&on_the_left));
    let on_the_right = [PEGS[0], PEGS[1], PEGS[3], ("peg", Some(2))];
    let written = project.export_model(&rack(&on_the_right));
    assert_eq!(written.parts_gone, ["rack/left/peg"]);
    let record = project.record_of(&written);
    assert!(record.contains("\n  \"rack/right/peg\",\n"), "{record}");
    assert!(!record.contains("\"rack/left/peg\""), "{record}");
}

#[test]
fn a_record_of_before_compares_the_names_that_it_holds() {
    let project = Project::new();
    project.export(&project.plain(), FILE, 1.0).unwrap();
    let written = project.export_model(&rack(&PEGS));
    // As a Kassets of before wrote it: the names, each once.
    let path = project.at(&written.export.record_path());
    let record = fs::read_to_string(&path).unwrap();
    let start = record.find("part_paths = [").unwrap();
    let end = start + record[start..].find("]\n").unwrap() + 2;
    let names = "parts = [\n  \"left\",\n  \"peg\",\n  \"rack\",\n  \"right\",\n]\n";
    fs::write(
        &path,
        format!("{}{names}{}", &record[..start], &record[end..]),
    )
    .unwrap();

    // A peg is still there: nothing is said, and not everything is gone.
    let written = project.export_model(&rack(&PEGS[..4]));
    assert!(written.parts_gone.is_empty(), "{:?}", written.parts_gone);
    let record = project.record_of(&written);
    assert!(record.contains("part_paths = ["), "{record}");
    assert!(!record.contains("\nparts = ["), "{record}");
    let written = project.export_model(&rack(&PEGS[..2]));
    assert_eq!(written.parts_gone, ["rack/left/peg", "rack/right"]);
}
