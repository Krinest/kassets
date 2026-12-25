//! The projects and the states that published versions wrote, one for each folder of
//! `crates/kassets-core/tests/projects`: `tools/old-project.sh` makes them, and says in the
//! `expected.toml` of each what is to be found there. The tests of the other crates have this file too.

use std::collections::BTreeMap;
use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use kassets_core::changes::{
    Changes, Choices, Given, Layer, LayerId, Layers, Length, Mask, Said, Settings, Share, Target,
    TextureFile, Tint, Worn,
};
use kassets_core::{Folder, Role};
use tempfile::TempDir;

/// Where the script had them: the state says whole paths, and names its files after them.
const MADE_IN: &str = "/tmp/kassets-old-project";

/// What a version wrote, copied in a place of its own as if it had been written there.
pub struct Older {
    pub version: String,
    said: BTreeMap<String, String>,
    root: PathBuf,
    _dir: TempDir,
}

impl Older {
    pub fn all() -> Vec<Self> {
        let projects = std::env::var_os("CARGO_MANIFEST_DIR").unwrap();
        let projects = Path::new(&projects).join("../kassets-core/tests/projects");
        let entries = fs::read_dir(projects).into_iter().flatten();
        let folders = entries.map(|entry| entry.unwrap().path());
        let mut folders: Vec<PathBuf> = folders.filter(|path| path.is_dir()).collect();
        folders.sort();
        assert!(
            !folders.is_empty(),
            "crates/kassets-core/tests/projects holds no project of an older version: \
             `tools/old-project.sh <version>` makes one"
        );
        folders.iter().map(|folder| Self::of(folder)).collect()
    }

    fn of(kept: &Path) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        for name in ["project", "state", "config"] {
            copy(&kept.join(name), &root.join(name));
        }
        fs::create_dir(root.join("home")).unwrap();
        let text = fs::read_to_string(kept.join("expected.toml")).unwrap();
        let said = text.lines().filter_map(|line| line.split_once(" = "));
        let said = said.map(|(key, text)| (key.to_owned(), text.trim_matches('"').to_owned()));
        let older = Self {
            version: kept.file_name().unwrap().to_str().unwrap().to_owned(),
            said: said.collect(),
            root,
            _dir: dir,
        };
        assert_eq!(older.said("version"), older.version);
        older.bring_state();
        older
    }

    /// Puts this place where the state says the one of the script.
    fn bring_state(&self) {
        for (path, bytes) in self.files("state") {
            let was = String::from_utf8(bytes).unwrap();
            let now = was.replace(MADE_IN, self.root.to_str().unwrap());
            fs::remove_file(&path).unwrap();
            let folder = path.parent().unwrap();
            let own = match folder.file_name().unwrap().to_str().unwrap() {
                "trials" => "model",
                "texts" => "script",
                "folders" => "folder",
                _ => {
                    write(&path, &now);
                    continue;
                }
            };
            let name = |text: &str| {
                let mut name = value(text, own).unwrap().to_owned();
                if let Some(variant) = value(text, "variant") {
                    name.push('\0');
                    name.push_str(variant);
                }
                named_after(&name)
            };
            // Else it would not have been found by the version that wrote it.
            assert_eq!(path.file_name().unwrap().to_str().unwrap(), name(&was));
            write(&folder.join(name(&now)), &now);
        }
    }

    /// What the script says of this name.
    #[track_caller]
    pub fn said(&self, name: &str) -> &str {
        let said = self.may_say(name);
        said.unwrap_or_else(|| panic!("the expected.toml of {} has no {name}", self.version))
    }

    /// The same, for what some versions do not know.
    pub fn may_say(&self, name: &str) -> Option<&str> {
        self.said.get(name).map(String::as_str)
    }

    #[track_caller]
    pub fn number(&self, name: &str) -> f32 {
        self.said(name).parse().unwrap()
    }

    /// A path from the place of it all: `project`, `home`, `state` and `config`.
    pub fn at(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    /// A file of the project, by the name of its path in `expected.toml`.
    pub fn file(&self, name: &str) -> PathBuf {
        self.at("project").join(self.said(name))
    }

    pub fn state(&self) -> PathBuf {
        self.at("state/kassets/state.toml")
    }

    pub fn folder(&self) -> Folder {
        Folder::open(&self.at("project")).unwrap()
    }

    /// All the files under a folder, but for the locks, which hold nothing.
    pub fn files(&self, folder: &str) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        let mut folders = vec![self.at(folder)];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if !path.ends_with(".lock") && !path.ends_with("trusted.lock") {
                    let bytes = fs::read(&path).unwrap();
                    files.insert(path, bytes);
                }
            }
        }
        files
    }

    /// The changes of the variant of the chair, or of what is tried on it, at this roughness.
    pub fn blue(&self, roughness: &str) -> Changes {
        let chair = Target::MaterialOf {
            object: "chair_simple".to_owned(),
            material: "chair_simple".to_owned(),
        };
        let file = TextureFile::inside(Path::new(self.said("texture"))).unwrap();
        let worn = Worn::new(BTreeMap::from([(Role::Colour, file)])).unwrap();
        let share = |name: &str| Share::new(self.number(name)).unwrap();
        let settings = Settings {
            texture: Some(Said::To(worn)),
            pattern: Some(Said::To(Length::new(self.number("blue_pattern")).unwrap())),
            roughness: Some(Said::To(share(roughness))),
            ..self.tinted("blue_tint")
        };
        let dust = Layer {
            id: LayerId::new(1).unwrap(),
            name: self.said("dust_name").into(),
            strength: share("dust_strength"),
            mask: Mask::Everywhere,
            settings: self.tinted("dust_tint"),
        };
        let mut changes = Changes::default();
        changes.put(chair.clone(), settings);
        let layers = Layers {
            list: vec![dust],
            ..Layers::default()
        };
        changes.put_layers(chair, layers);
        changes
    }

    /// The changes of the variant of the stool.
    pub fn low(&self) -> Changes {
        let mut changes = self.with_choices([("height", "low_height"), ("legs", "low_legs")]);
        let seat = Target::Object("stool/seat".to_owned());
        changes.put(seat, self.tinted("low_tint"));
        changes
    }

    /// Settings of a script, by the names of their values.
    pub fn with_choices<const N: usize>(&self, all: [(&str, &str); N]) -> Changes {
        let mut choices = Choices::default();
        for (setting, name) in all {
            let number: f64 = self.said(name).parse().unwrap();
            choices.put(setting, Some(Given::Number(number)), &[]);
        }
        let mut changes = Changes::default();
        changes.put_choices(choices);
        changes
    }

    pub fn tinted(&self, name: &str) -> Settings {
        Settings {
            tint: Some(Said::To(Tint::parse(self.said(name)).unwrap())),
            ..Settings::default()
        }
    }
}

/// The text of a key in the first lines of a file.
fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let mut lines = text.lines().take_while(|line| !line.starts_with('['));
    lines.find_map(|line| {
        let value = line.strip_prefix(key)?.strip_prefix(" = \"")?;
        value.strip_suffix('"')
    })
}

/// FNV-1a on 64 bits: how the files of the state are named, in every version.
fn named_after(text: &str) -> String {
    let number = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{number:016x}.toml")
}

/// For the user alone, as Kassets asks of some of them: Git does not keep it.
fn write(path: &Path, bytes: impl AsRef<[u8]>) {
    fs::write(path, bytes).unwrap();
    fs::set_permissions(path, Permissions::from_mode(0o600)).unwrap();
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir(to).unwrap();
    fs::set_permissions(to, Permissions::from_mode(0o700)).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let to = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy(&path, &to);
        } else {
            write(&to, fs::read(&path).unwrap());
        }
    }
}
