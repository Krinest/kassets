//! The trials on the disk: found again, never covered nor thrown away in silence.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use kassets_core::changes::text::{MOST_BYTES, TextError};
use kassets_core::changes::{
    Changes, Layer, LayerId, Layers, Mask, Said, Setting, Settings, Share, Target, TextureFile,
    Tint, Worn,
};
use kassets_core::trials::{Opened, TrialError, Trials, TriedModel};
use kassets_core::{Folder, Role};

/// A state folder, and a project beside it with a chair, a lamp and some pictures.
struct Home(tempfile::TempDir);

const CHAIR: &str = "project/seats/chair.glb";
const LAMP: &str = "project/lamp.glb";

impl Home {
    fn new() -> Self {
        let home = Self(tempfile::tempdir().unwrap());
        for file in [
            CHAIR,
            LAMP,
            "project/wood/oak.png",
            // Another picture, at the same path from another folder.
            "project/seats/wood/oak.png",
            "project/seats/wool.png",
        ] {
            home.place(file, "content");
        }
        home
    }

    /// The real path, as the core gives it.
    fn path(&self, path: &str) -> PathBuf {
        fs::canonicalize(self.0.path()).unwrap().join(path)
    }

    fn place(&self, path: &str, content: &str) {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn folder(&self, path: &str) -> Folder {
        Folder::open(&self.path(path)).unwrap()
    }

    fn trials(&self) -> Trials {
        Trials::beside(&self.path("state/kassets/state.toml"))
    }

    fn try_from(&self, folder: &str, model: &str) -> Result<Opened, TrialError> {
        self.trials().open(&self.folder(folder), &self.path(model))
    }

    fn open_from(&self, folder: &str, model: &str) -> Opened {
        self.try_from(folder, model).unwrap()
    }

    fn open(&self, model: &str) -> Opened {
        self.open_from("project", model)
    }

    fn keep(&self, model: &str, changes: &Changes) {
        let opened = self.open(model);
        opened.file.give(changes.clone());
        opened.file.write().unwrap();
    }

    /// All that is in the folder of the trials, sorted.
    fn all(&self) -> Vec<PathBuf> {
        let entries = match fs::read_dir(self.path("state/kassets/trials")) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Vec::new(),
            entries => entries.unwrap(),
        };
        let files = entries.map(|entry| entry.unwrap().path());
        let mut files: Vec<_> = files.filter(|file| !file.ends_with(".lock")).collect();
        files.sort();
        files
    }

    /// The only file there is.
    fn file(&self) -> PathBuf {
        let files = self.all();
        assert_eq!(files.len(), 1, "{files:?}");
        files[0].clone()
    }

    fn text(&self) -> String {
        fs::read_to_string(self.file()).unwrap()
    }
}

fn material(key: &str) -> Target {
    Target::Material(key.to_owned())
}

fn rough(value: f32) -> Setting {
    Setting::Roughness(Said::To(Share::new(value).unwrap()))
}

fn one(target: Target, setting: Setting) -> Changes {
    let mut changes = Changes::default();
    changes.put(target, Settings::default().with(setting));
    changes
}

fn rougher(value: f32) -> Changes {
    one(material("Metal"), rough(value))
}

fn some() -> Changes {
    let mut changes = rougher(0.35);
    let red = Setting::Tint(Said::To(Tint([200, 10, 10])));
    let mut settings = Settings::default().with(red);
    settings.hidden = true;
    changes.put(Target::Object("chair/leg#2".into()), settings);
    changes
}

fn textured(file: TextureFile) -> Setting {
    let worn = Worn::new(BTreeMap::from([(Role::Colour, file)])).unwrap();
    Setting::Texture(Said::To(worn))
}

fn inside(path: &str) -> TextureFile {
    TextureFile::inside(Path::new(path)).unwrap()
}

/// The colour of a material.
fn color(changes: &Changes, key: &str) -> TextureFile {
    let texture = changes.get(&material(key)).texture;
    let worn = texture.and_then(Said::value).unwrap();
    worn.files()[&Role::Colour].clone()
}

#[test]
fn a_trial_is_found_again() {
    let home = Home::new();
    let opened = home.open(CHAIR);
    assert!(opened.changes.is_empty() && opened.set_aside.is_none());
    // Of two gestures that wait, the last one is written.
    opened.file.give(rougher(0.1));
    opened.file.give(some());
    opened.file.write().unwrap();
    assert_eq!(home.open(CHAIR).changes, some());
    assert!(home.open(LAMP).changes.is_empty());

    // By its real path, whatever leads to it.
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(home.path(CHAIR), home.path("project/link.glb")).unwrap();
        assert_eq!(home.open("project/link.glb").changes, some());
    }

    // The same again is not written.
    let before = format!("{}\n\n", home.text());
    fs::write(home.file(), &before).unwrap();
    let opened = home.open(CHAIR);
    opened.file.give(some());
    opened.file.write().unwrap();
    assert_eq!(home.text(), before);
}

#[test]
fn what_is_not_known_stays_for_the_whole_session() {
    let home = Home::new();
    home.keep(CHAIR, &rougher(0.35));
    let text = home.text().replace("[[change]]", "[[change]]\nglow = 3");
    let more = "\n[[change]]\non = { zone = \"seat\" }\ntint = \"#ffffff\"\n";
    let text = format!("# mine\nlater = [1, 2]\n{text}{more}");
    fs::write(home.file(), text).unwrap();

    let is_whole = || {
        let text = home.text();
        for kept in ["# mine", "later = [1, 2]", "glow = 3", "zone = \"seat\""] {
            assert_eq!(text.matches(kept).count(), 1, "{kept}: {text}");
        }
    };
    let opened = home.open(CHAIR);
    assert_eq!(opened.changes, rougher(0.35));
    assert_eq!(opened.wrong.len(), 1);
    // Without a change left, the file stays for them.
    for changes in [some(), Changes::default(), rougher(0.5)] {
        opened.file.give(changes.clone());
        opened.file.write().unwrap();
        is_whole();
        assert_eq!(home.open(CHAIR).changes, changes);
    }
}

#[test]
fn a_model_without_a_change_has_no_file() {
    let home = Home::new();
    let opened = home.open(CHAIR);
    opened.file.write().unwrap();
    opened.file.give(Changes::default());
    opened.file.write().unwrap();
    // Nothing was made, not even the folder.
    assert!(!home.path("state").exists());

    for _ in 0..2 {
        opened.file.give(some());
        opened.file.write().unwrap();
        home.file();
        opened.file.give(Changes::default());
        opened.file.write().unwrap();
        assert!(home.all().is_empty());
    }
}

#[test]
fn a_disk_that_refuses_leaves_the_file_of_before() {
    let home = Home::new();
    home.keep(CHAIR, &some());
    let (file, before) = (home.file(), home.text());
    let opened = home.open(CHAIR);

    // A folder is where the new file is written first: an administrator is refused too.
    let name = file.file_name().unwrap().to_str().unwrap();
    let beside = file.with_file_name(format!(".{name}.{}", std::process::id()));
    fs::create_dir(&beside).unwrap();
    opened.file.give(rougher(0.9));
    let error = opened.file.write().unwrap_err();
    assert!(matches!(error, TrialError::Io(_)), "{error}");
    fs::remove_dir(&beside).unwrap();
    assert_eq!(home.text(), before);

    // What was given waited.
    opened.file.write().unwrap();
    assert_eq!(home.open(CHAIR).changes, rougher(0.9));

    // More than is read back.
    let before = home.text();
    opened
        .file
        .give(one(material(&"x".repeat(MOST_BYTES)), rough(0.5)));
    let error = opened.file.write().unwrap_err();
    assert!(
        matches!(error, TrialError::Text(TextError::TooLarge)),
        "{error}"
    );
    assert_eq!(home.text(), before);
}

#[cfg(unix)]
#[test]
fn a_state_folder_that_is_read_only_is_said() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new();
    home.keep(CHAIR, &some());
    let trials = home.path("state/kassets/trials");
    let allow = |mode| fs::set_permissions(&trials, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o555);
    // An administrator writes everywhere.
    let is_locked = fs::write(trials.join("probe"), "").is_err();
    let opened = home.open(CHAIR);
    assert_eq!(opened.changes, some());
    opened.file.give(rougher(0.9));
    let written = opened.file.write();
    opened.file.give(Changes::default());
    let removed = opened.file.write();
    allow(0o755);
    if is_locked {
        assert!(matches!(written, Err(TrialError::Io(_))), "{written:?}");
        assert!(matches!(removed, Err(TrialError::Io(_))), "{removed:?}");
        assert_eq!(home.open(CHAIR).changes, some());
        home.file();
    }
}

#[test]
fn what_is_not_a_file_is_left_there() {
    let home = Home::new();
    let early = home.open(CHAIR);
    home.keep(CHAIR, &some());
    let file = home.file();
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    let opened = home.try_from("project", CHAIR);
    assert!(matches!(opened, Err(TrialError::Io(_))), "{opened:?}");
    early.file.give(some());
    assert!(early.file.write().is_err());
    assert!(early.file.write_over().is_err());
    assert!(file.is_dir());
    let listed = home.trials().list(&home.folder("project")).unwrap();
    assert_eq!(listed.unread, [file]);

    // A file in place of the folder of all the trials.
    let home = Home::new();
    home.place("state/kassets/trials", "mine");
    assert!(home.try_from("project", CHAIR).is_err());
    assert!(home.trials().list(&home.folder("project")).is_err());
}

#[cfg(unix)]
#[test]
fn a_link_stays_a_link() {
    let home = Home::new();
    home.keep(CHAIR, &some());
    let (file, away) = (home.file(), home.path("away.toml"));
    fs::rename(&file, &away).unwrap();
    std::os::unix::fs::symlink(&away, &file).unwrap();
    home.keep(CHAIR, &rougher(0.9));
    assert!(fs::symlink_metadata(&file).unwrap().is_symlink());
    assert_eq!(fs::read(&away).unwrap(), fs::read(&file).unwrap());
    assert_eq!(home.open(CHAIR).changes, rougher(0.9));
}

#[test]
fn a_texture_is_still_the_same_from_another_folder() {
    let home = Home::new();
    let oak = one(material("Seat"), textured(inside("wood/oak.png")));
    home.keep(CHAIR, &oak);
    // Something not known beside the picture, whose path goes from the same folder.
    let text = home.text();
    let more = text.replace("\"wood/oak.png\"", "\"wood/oak.png\", sheen = \"a/b.png\"");
    assert_ne!(more, text);
    fs::write(home.file(), more).unwrap();

    let above = home.open_from("", CHAIR);
    assert_eq!(
        color(&above.changes, "Seat"),
        inside("project/wood/oak.png")
    );
    let below = home.open_from("project/seats", CHAIR);
    let whole = TextureFile::elsewhere(&home.path("project/wood/oak.png")).unwrap();
    assert_eq!(color(&below.changes, "Seat"), whole);

    // A change made from there does not move the others.
    let mut changes = below.changes;
    let wool = Settings::default().with(textured(inside("wool.png")));
    changes.put(material("Back"), wool);
    below.file.give(changes);
    below.file.write().unwrap();
    let again = home.open(CHAIR).changes;
    assert_eq!(color(&again, "Seat"), inside("wood/oak.png"));
    assert_eq!(color(&again, "Back"), inside("seats/wool.png"));
    assert!(home.text().contains("sheen = \"a/b.png\""));

    // One that is gone is still where it was.
    fs::remove_file(home.path("project/wood/oak.png")).unwrap();
    let above = home.open_from("", CHAIR).changes;
    assert_eq!(color(&above, "Seat"), inside("project/wood/oak.png"));
}

#[test]
fn the_texture_of_a_layer_is_still_the_same_from_another_folder() {
    let home = Home::new();
    let of = |file: &str| {
        let layer = Layer {
            id: LayerId::new(1).unwrap(),
            name: "Dust".into(),
            strength: Share::new(0.5).unwrap(),
            mask: Mask::Edges,
            settings: Settings::default().with(textured(inside(file))),
        };
        let mut changes = Changes::default();
        let layers = Layers {
            list: vec![layer],
            ..Layers::default()
        };
        changes.put_layers(material("Seat"), layers);
        changes
    };
    home.keep(CHAIR, &of("wood/oak.png"));
    let above = home.open_from("", CHAIR).changes;
    assert_eq!(above, of("project/wood/oak.png"));
}

#[cfg(unix)]
#[test]
fn a_link_that_leads_out_of_the_opened_folder_is_from_elsewhere() {
    let home = Home::new();
    home.place("shared/felt.png", "content");
    let link = home.path("project/felt.png");
    std::os::unix::fs::symlink(home.path("shared/felt.png"), &link).unwrap();
    let opened = home.open_from("", CHAIR);
    let felt = textured(inside("project/felt.png"));
    opened.file.give(one(material("Seat"), felt));
    opened.file.write().unwrap();
    let file = color(&home.open(CHAIR).changes, "Seat");
    assert_eq!(file, TextureFile::elsewhere(&link).unwrap());
    let real = file.locate(&home.folder("project")).unwrap();
    assert_eq!(real, home.path("shared/felt.png"));
}

#[test]
fn a_damaged_trial_is_set_aside() {
    let home = Home::new();
    home.keep(CHAIR, &some());
    let (file, good) = (home.file(), home.text());
    let without = |key: &str| {
        let lines = good.lines().filter(|line| !line.starts_with(key));
        lines.collect::<Vec<_>>().join("\n").into_bytes()
    };
    let damaged = [
        b"change = ".to_vec(),
        b"\xff\xfe".to_vec(),
        Vec::new(),
        // Nobody can tell what model it is of, or where its pictures are.
        without("model"),
        without("folder"),
        vec![b'#'; MOST_BYTES + 1],
    ];
    for (round, content) in damaged.iter().enumerate() {
        fs::write(&file, content).unwrap();
        let opened = home.open(CHAIR);
        assert!(opened.changes.is_empty());
        let aside = opened.set_aside.unwrap().file;
        assert!(fs::read(&aside).unwrap() == *content, "{round}");
        // Those of before are still there, and it is said once.
        assert_eq!(home.all().len(), round + 1);
        assert!(home.open(CHAIR).set_aside.is_none());
        opened.file.give(some());
        opened.file.write().unwrap();
        assert_eq!(home.open(CHAIR).changes, some());
    }
}

#[test]
fn a_trial_of_a_later_version_is_left_alone() {
    let home = Home::new();
    home.keep(CHAIR, &some());
    let early = home.open(CHAIR);
    let later = home.text().replace("version = 1", "version = 2");
    fs::write(home.file(), &later).unwrap();
    let error = home.try_from("project", CHAIR).unwrap_err();
    assert!(
        matches!(error, TrialError::Text(TextError::Newer(2))),
        "{error}"
    );
    // Not even by who asks for it.
    early.file.give(rougher(0.9));
    let error = early.file.write_over().unwrap_err();
    assert!(
        matches!(error, TrialError::Text(TextError::Newer(2))),
        "{error}"
    );
    assert_eq!(home.text(), later);
    let listed = home.trials().list(&home.folder("project")).unwrap();
    assert_eq!(listed.models.len(), 1);
}

#[test]
fn the_trial_of_another_model_is_left_alone() {
    let home = Home::new();
    home.keep(LAMP, &some());
    let lamp = home.file();
    home.keep(CHAIR, &rougher(0.9));
    let files = home.all();
    let chair = files.iter().find(|file| **file != lamp).unwrap();
    fs::copy(&lamp, chair).unwrap();
    let opened = home.try_from("project", CHAIR);
    let is_said = matches!(&opened, Err(TrialError::OfAnother(of)) if *of == home.path(LAMP));
    assert!(is_said, "{opened:?}");
    assert_eq!(home.all().len(), 2);
    let listed = home.trials().list(&home.folder("project")).unwrap();
    assert_eq!(listed.unread, [chair.as_path()]);
}

#[test]
fn two_windows_do_not_cover_each_other() {
    let home = Home::new();
    let changed = |opened: &Opened, changes: Changes| {
        opened.file.give(changes);
        let written = opened.file.write();
        assert!(matches!(written, Err(TrialError::Changed)), "{written:?}");
    };
    let (one, two) = (home.open(CHAIR), home.open(CHAIR));
    one.file.give(rougher(0.1));
    one.file.write().unwrap();
    changed(&two, rougher(0.2));
    assert_eq!(home.open(CHAIR).changes, rougher(0.1));

    // Its own, once it is asked for. The first is then the one that has not seen it.
    two.file.write_over().unwrap();
    assert_eq!(home.open(CHAIR).changes, rougher(0.2));
    changed(&one, rougher(0.3));
    changed(&one, Changes::default());

    // The other, by reading it again.
    let one = home.open(CHAIR);
    assert_eq!(one.changes, rougher(0.2));
    one.file.give(Changes::default());
    one.file.write().unwrap();
    // One that was removed was changed too.
    changed(&two, rougher(0.4));
    assert!(home.all().is_empty());

    // Both did the same.
    let (one, two) = (home.open(CHAIR), home.open(CHAIR));
    for opened in [&one, &two] {
        opened.file.give(some());
        opened.file.write().unwrap();
    }
    two.file.give(rougher(0.5));
    two.file.write().unwrap();
}

#[test]
fn the_models_with_a_trial_are_listed() {
    let home = Home::new();
    let list = |folder: &str| home.trials().list(&home.folder(folder)).unwrap();
    assert!(list("project").models.is_empty());

    let odd = "project/odd \"one\"\n[é]\u{7f}.glb";
    home.place(odd, "content");
    for model in [CHAIR, LAMP, odd] {
        home.keep(model, &some());
    }
    let tried = |path: &str, is_there| TriedModel {
        path: home.path(path),
        is_there,
    };
    fs::remove_file(home.path(LAMP)).unwrap();
    let all = [tried(LAMP, false), tried(odd, true), tried(CHAIR, true)];
    let listed = list("project");
    assert_eq!(listed.models, all);
    assert!(listed.unread.is_empty());
    assert_eq!(list("project/seats").models, [tried(CHAIR, true)]);
    assert!(list("state").models.is_empty());

    // What comes after the first lines is not read.
    for file in home.all() {
        let mut bytes = fs::read(&file).unwrap();
        bytes.extend(b"\xff = [");
        fs::write(&file, bytes).unwrap();
    }
    let stranger = home.path("state/kassets/trials/notes.toml");
    let deep = format!("model = {}", "[".repeat(50_000));
    fs::write(&stranger, deep).unwrap();
    let listed = list("project");
    assert_eq!(listed.models, all);
    assert_eq!(listed.unread, [stranger]);
}

#[test]
fn the_trial_of_a_model_that_is_gone_can_be_taken_away() {
    let home = Home::new();
    home.keep(LAMP, &some());
    fs::remove_file(home.path(LAMP)).unwrap();
    let opened = home.open(LAMP);
    assert_eq!(opened.changes, some());
    opened.file.give(Changes::default());
    opened.file.write().unwrap();
    assert!(home.all().is_empty());
}

#[cfg(unix)]
#[test]
fn a_model_whose_path_is_not_utf_8_is_said() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let home = Home::new();
    let odd = home
        .path("project")
        .join(OsStr::from_bytes(b"ch\xffir.glb"));
    fs::write(&odd, "content").unwrap();
    let opened = home.trials().open(&home.folder("project"), &odd);
    assert!(matches!(opened, Err(TrialError::NotUtf8)), "{opened:?}");
}
