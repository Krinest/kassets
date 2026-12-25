//! The variants of a project: one file for each, that is the user's.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use kassets_core::changes::text::TextError;
use kassets_core::changes::{
    Changes, Layer, LayerId, Layers, Mask, Said, Setting, Settings, Share, Target, TextureFile,
    Worn,
};
use kassets_core::folder::FolderError;
use kassets_core::model::TextureSource;
use kassets_core::project::FILE;
use kassets_core::variants::{LONGEST_NAME, TEXTURES, VARIANTS, Variant, VariantError, Variants};
use kassets_core::{Folder, Limits, Role, read_model};

/// A project with two models and a texture, and textures beside it.
struct Home(tempfile::TempDir);

const CHAIR: &str = "project/seats/chair.glb";
const LAMP: &str = "project/lamp.glb";

/// Of the word `content`, which is all that the models hold.
const CONTENT: &str = "ed7002b439e9ac845f22357d822bac1444730fbdb6016d3ec9432297b9ec9f73";
/// `sha256sum * | sha256sum` in a folder with the two files of the wool.
const WOOL: &str = "kassets/textures/wool-color-e4403beda2e6fd0b";

impl Home {
    fn new() -> Self {
        let home = Self(tempfile::tempdir().unwrap());
        for (file, content) in [
            (CHAIR, "content"),
            (LAMP, "content"),
            ("project/wood/oak.png", "oak"),
            ("away/wool_color.png", "a colour"),
            ("away/wool_normal.png", "a normal"),
        ] {
            home.place(file, content);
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

    fn from(&self, folder: &str) -> Variants {
        Variants::of(&self.folder(folder)).unwrap()
    }

    fn variants(&self) -> Variants {
        self.from("project")
    }

    fn keep(&self, name: &str, changes: &Changes) -> Variant {
        let variants = self.variants();
        variants.keep(&self.path(CHAIR), name, changes).unwrap()
    }

    fn file(&self, variant: &Variant) -> PathBuf {
        let name = format!("project/{VARIANTS}/{}.toml", variant.file);
        self.path(&name)
    }

    fn text(&self, variant: &Variant) -> String {
        fs::read_to_string(self.file(variant)).unwrap()
    }

    /// Every file of the project, and what it holds.
    fn all(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut all = BTreeMap::new();
        let mut folders = vec![self.path("project")];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let content = fs::read(&path).unwrap();
                    all.insert(path, content);
                }
            }
        }
        all
    }

    /// The names in a folder of the project, sorted.
    fn names(&self, folder: &str) -> Vec<String> {
        let entries = fs::read_dir(self.path("project").join(folder)).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<String> = names.collect();
        names.sort();
        names
    }

    /// The wool that is out of the project, with its two files.
    fn wool(&self) -> Setting {
        let file = self.path("away/wool_normal.png");
        let worn = Worn::chosen(&self.folder("project"), &file).unwrap();
        assert_eq!(worn.files().len(), 2);
        Setting::Texture(Said::To(worn))
    }
}

fn material(key: &str) -> Target {
    Target::Material(key.to_owned())
}

fn one(target: Target, setting: Setting) -> Changes {
    let mut changes = Changes::default();
    changes.put(target, Settings::default().with(setting));
    changes
}

fn rougher(value: f32) -> Changes {
    let value = Share::new(value).unwrap();
    one(material("Metal"), Setting::Roughness(Said::To(value)))
}

fn oak() -> Changes {
    let file = TextureFile::inside(Path::new("wood/oak.png")).unwrap();
    let worn = Worn::new(BTreeMap::from([(Role::Colour, file)])).unwrap();
    one(material("Seat"), Setting::Texture(Said::To(worn)))
}

/// The pictures a material wears.
fn worn(changes: &Changes, key: &str) -> Vec<TextureFile> {
    let texture = changes.get(&material(key)).texture;
    let worn = texture.and_then(Said::value).unwrap();
    worn.files().values().cloned().collect()
}

fn inside(path: String) -> TextureFile {
    TextureFile::inside(Path::new(&path)).unwrap()
}

#[test]
fn a_variant_is_kept_and_read_again() {
    let home = Home::new();
    let before = home.all();
    let listed = home.variants().list().unwrap();
    assert!(listed.variants.is_empty() && listed.unread.is_empty());
    // To look writes nothing.
    assert_eq!(home.all(), before);

    let kept = home.keep(" Blue seat ", &rougher(0.35));
    assert!(kept.file.starts_with("blue-seat-") && kept.file.len() == 14);
    let text = format!(
        "version = 1\nname = \"Blue seat\"\nmodel = \"seats/chair.glb\"\ncontent = \"{CONTENT}\"\nsize = 7\n\
         \n[[change]]\non = {{ material = \"Metal\" }}\nroughness = 0.35\n"
    );
    assert_eq!(home.text(&kept), text);

    let read = home.variants().open(&kept.file).unwrap();
    for variant in [&kept, &read] {
        assert_eq!(variant.name, "Blue seat");
        assert_eq!(variant.model, home.path(CHAIR));
        assert_eq!(variant.content.as_deref(), Some(CONTENT));
        assert_eq!(variant.changes, rougher(0.35));
        assert!(variant.wrong.is_empty());
    }
    let listed = home.variants().list().unwrap();
    assert!(listed.unread.is_empty() && !listed.cut);
    let [summary] = listed.variants.as_slice() else {
        panic!("{listed:?}");
    };
    assert_eq!(summary.file, kept.file);
    assert_eq!((&*summary.name, &summary.model), ("Blue seat", &read.model));
    assert_eq!(summary.content.as_deref(), Some(CONTENT));
    assert!(summary.is_there && !summary.has_twin);

    // Its model, and all that was there, are as they were.
    let mut after = home.all();
    assert!(after.remove(&home.file(&kept)).is_some());
    assert_eq!(after, before);

    // Without a change left, it is still a variant.
    let bare = home
        .variants()
        .keep_over(&read, &Changes::default())
        .unwrap();
    assert!(bare.changes.is_empty());
    assert!(home.variants().open(&kept.file).unwrap().changes.is_empty());
}

#[test]
fn what_is_not_known_in_a_variant_is_kept() {
    let home = Home::new();
    let kept = home.keep("Blue", &rougher(0.35));
    let text = home.text(&kept);
    let text = text.replace("name =", "# For the shop.\nname =");
    let text = text.replace("\n[[change]]", "tags = [\"a\"]\n\n[[change]]\nglow = 3");
    let more = "\n[[change]]\non = { zone = \"seat\" }\ntint = \"#ffffff\"\n\n[later]\nb = 2\n";
    let text = format!("{text}{more}");
    let unknown = [
        "# For the shop.\n",
        "tags = [\"a\"]\n",
        "glow = 3\n",
        "on = { zone = \"seat\" }\ntint = \"#ffffff\"\n",
        "[later]\nb = 2\n",
    ];
    for is_windows in [false, true] {
        let text = if is_windows {
            text.replace('\n', "\r\n")
        } else {
            text.clone()
        };
        fs::write(home.file(&kept), &text).unwrap();
        let variants = home.variants();
        let is_whole = |variant: &Variant| {
            let text = home.text(variant);
            let ends = text.matches("\r\n").count();
            let lines = text.matches('\n').count();
            assert_eq!(ends, if is_windows { lines } else { 0 }, "{text:?}");
            for kept in unknown {
                let text = text.replace("\r\n", "\n");
                assert_eq!(text.matches(kept).count(), 1, "{kept}: {text}");
            }
        };
        let read = variants.open(&kept.file).unwrap();
        assert_eq!(read.changes, rougher(0.35));
        assert_eq!(read.wrong.len(), 1);
        // It is found in the list too, whatever is beside its name.
        assert_eq!(variants.list().unwrap().variants[0].name, "Blue");

        let over = variants.keep_over(&read, &rougher(0.5)).unwrap();
        is_whole(&over);
        assert_eq!(over.changes, rougher(0.5));
        let named = variants.rename(&over, "Red").unwrap();
        is_whole(&named);
        let new = variants.keep_as_new(&named, "New", &rougher(0.9)).unwrap();
        is_whole(&new);
        assert_eq!((new.name.as_str(), &new.changes), ("New", &rougher(0.9)));
        let copy = variants.duplicate(&named, "Copy").unwrap();
        is_whole(&copy);
        assert_eq!(copy.changes, rougher(0.5));
        assert_eq!(home.text(&copy).replace("Copy", "Red"), home.text(&named));
        for variant in [new, copy] {
            variants.delete(&variant).unwrap();
        }
    }
}

#[test]
fn a_variant_of_a_newer_version_is_left_alone() {
    let home = Home::new();
    let kept = home.keep("Blue", &rougher(0.35));
    let later = home.text(&kept).replace("version = 1", "version = 2");
    fs::write(home.file(&kept), &later).unwrap();
    let variants = home.variants();
    let read = variants.open(&kept.file);
    let is_newer = |error: &VariantError| matches!(error, VariantError::Text(TextError::Newer(2)));
    assert!(read.as_ref().is_err_and(is_newer), "{read:?}");
    let listed = variants.list().unwrap();
    assert!(listed.variants.is_empty());
    let [(path, why)] = listed.unread.as_slice() else {
        panic!("{listed:?}");
    };
    assert!(*path == home.file(&kept) && is_newer(why), "{why}");

    // By who had read the one before.
    assert!(variants.keep_over(&kept, &rougher(0.9)).is_err());
    assert!(variants.rename(&kept, "Red").is_err());
    assert!(variants.delete(&kept).is_err());
    assert_eq!(home.text(&kept), later);
}

#[test]
fn a_damaged_variant_is_said_and_left() {
    let home = Home::new();
    let kept = home.keep("Blue", &rougher(0.35));
    let good = home.text(&kept);
    let line = |start: &str, new: &str| {
        let lines = good.lines();
        let lines = lines.map(|line| if line.starts_with(start) { new } else { line });
        lines.collect::<Vec<_>>().join("\n")
    };
    for damaged in [
        String::new(),
        "name = ".to_owned(),
        line("name", ""),
        line("name", "name = 3"),
        line("name", "name = \"\"\"a\nb\"\"\""),
        line(
            "name",
            &format!("name = \"{}\"", "a".repeat(LONGEST_NAME + 1)),
        ),
        line("model", ""),
        line("model", "model = \"\""),
        line("model", "model = \"../away/chair.glb\""),
        line("model", "model = \"/away/chair.glb\""),
        line("version", "version = \"1\""),
    ] {
        fs::write(home.file(&kept), &damaged).unwrap();
        let read = home.variants().open(&kept.file);
        assert!(matches!(read, Err(VariantError::Text(_))), "{damaged}");
        let listed = home.variants().list().unwrap();
        assert!(listed.variants.is_empty(), "{damaged}");
        assert_eq!(listed.unread[0].0, home.file(&kept), "{damaged}");
        assert_eq!(home.text(&kept), damaged);
        assert_eq!(home.names(VARIANTS).len(), 1);
    }

    // In another order, or with a mark some editors put first, it is the same.
    let mut lines: Vec<&str> = good.lines().take(4).collect();
    lines.reverse();
    let turned = format!("\u{feff}later = {{ a = 1 }}\n{}\n", lines.join("\n"));
    fs::write(home.file(&kept), turned).unwrap();
    assert_eq!(home.variants().list().unwrap().variants[0].name, "Blue");
    let read = home.variants().open(&kept.file).unwrap();
    let named = home.variants().rename(&read, "Red").unwrap();
    assert_eq!(home.variants().open(&kept.file).unwrap().name, "Red");
    assert_eq!(named.content.as_deref(), Some(CONTENT));
}

#[test]
fn two_variants_of_the_same_name_are_both_there() {
    let home = Home::new();
    let one = home.keep("Blue", &rougher(0.1));
    let two = home.keep("Blue", &rougher(0.2));
    home.keep("Red", &rougher(0.3));
    let variants = home.variants();
    let of_lamp = variants.keep(&home.path(LAMP), "Blue", &rougher(0.4));
    of_lamp.unwrap();
    assert_ne!(one.file, two.file);

    let listed = variants.list().unwrap().variants;
    let said: Vec<_> = listed
        .iter()
        .map(|it| (it.model.clone(), it.name.as_str(), it.has_twin))
        .collect();
    let (chair, lamp) = (home.path(CHAIR), home.path(LAMP));
    assert_eq!(
        said,
        [
            (lamp, "Blue", false),
            (chair.clone(), "Blue", true),
            (chair.clone(), "Blue", true),
            (chair, "Red", false),
        ]
    );
    let changes = |variant: &Variant| variants.open(&variant.file).unwrap().changes;
    assert_eq!(changes(&one), rougher(0.1));
    assert_eq!(changes(&two), rougher(0.2));
}

#[test]
fn a_variant_changed_by_another_is_not_written_over() {
    let home = Home::new();
    let variants = home.variants();
    let mine = home.keep("Blue", &rougher(0.1));
    let theirs = variants.open(&mine.file).unwrap();
    variants.keep_over(&theirs, &rougher(0.2)).unwrap();
    let text = home.text(&mine);

    let is_changed = |done: Result<(), VariantError>| {
        assert!(matches!(done, Err(VariantError::Changed)), "{done:?}");
        assert_eq!(home.text(&mine), text);
        assert_eq!(home.names(VARIANTS).len(), 1);
    };
    let mut wool = rougher(0.3);
    wool.put(material("Seat"), Settings::default().with(home.wool()));
    is_changed(variants.keep_over(&mine, &wool).map(drop));
    is_changed(variants.rename(&mine, "Red").map(drop));
    is_changed(variants.delete(&mine).map(drop));
    // Nor was anything copied for it.
    assert!(!home.path("project").join(TEXTURES).exists());

    // Kept again in a new file, or once the other was read.
    let new = variants.keep_as_new(&mine, "Mine", &rougher(0.3)).unwrap();
    variants.delete(&new).unwrap();
    let read = variants.open(&mine.file).unwrap();
    assert_eq!(read.changes, rougher(0.2));
    let over = variants.keep_over(&read, &rougher(0.3)).unwrap();

    // The same bytes written again are no change.
    fs::write(home.file(&mine), home.text(&mine)).unwrap();
    let over = variants.keep_over(&over, &rougher(0.4)).unwrap();

    fs::remove_file(home.file(&mine)).unwrap();
    for done in [
        variants.keep_over(&over, &rougher(0.5)).map(drop),
        variants.rename(&over, "Red").map(drop),
        variants.delete(&over).map(drop),
        variants.open(&over.file).map(drop),
    ] {
        assert!(matches!(done, Err(VariantError::NotThere)), "{done:?}");
    }
    assert!(home.names(VARIANTS).is_empty());
}

#[test]
fn any_name_gives_a_file() {
    let home = Home::new();
    let variants = home.variants();
    let long = "é".repeat(LONGEST_NAME);
    for (name, start) in [
        ("Été à la plage", "ete-a-la-plage-"),
        ("a/b\\c", "a-b-c-"),
        ("1:2", "1-2-"),
        ("CON", "con-"),
        ("..", "variant-"),
        ("\"quoted\" 'too' # no", "quoted-too-no-"),
        ("🪑", ""),
        (long.as_str(), "eeee"),
    ] {
        let kept = home.keep(name, &rougher(0.35));
        assert_eq!(kept.name, name);
        assert!(kept.file.starts_with(start), "{name}: {}", kept.file);
        let is_plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        assert!(kept.file.chars().all(is_plain), "{name}: {}", kept.file);
        assert!(kept.file.len() <= 45, "{name}: {}", kept.file);
        assert_eq!(variants.open(&kept.file).unwrap().name, name);
        let listed = variants.list().unwrap();
        assert!(listed.variants.iter().any(|it| it.name == name), "{name}");
    }
    // The same accents, stored another way.
    assert_eq!(home.keep("E\u{301}te\u{301}", &rougher(0.1)).name, "Été");

    let count = home.names(VARIANTS).len();
    let more = "a".repeat(LONGEST_NAME + 1);
    for name in ["", "  ", "a\nb", "a\u{2028}b", "a\u{0}", &more] {
        let kept = variants.keep(&home.path(CHAIR), name, &rougher(0.1));
        assert!(matches!(kept, Err(VariantError::NotAName)), "{name:?}");
    }
    assert_eq!(home.names(VARIANTS).len(), count);

    // What is typed for a file leads nowhere else.
    for file in [
        "",
        ".",
        "..",
        "../../seats/chair",
        "a/",
        "/a",
        ".a",
        "nobody",
    ] {
        let read = variants.open(file);
        assert!(matches!(read, Err(VariantError::NotThere)), "{file}");
    }
}

#[test]
fn a_texture_from_elsewhere_is_copied_once() {
    let home = Home::new();
    let wool = one(material("Seat"), home.wool());
    let kept = home.keep("Wool", &wool);
    let copied = [
        inside(format!("{WOOL}/wool_color.png")),
        inside(format!("{WOOL}/wool_normal.png")),
    ];
    assert_eq!(worn(&kept.changes, "Seat"), copied);
    assert_eq!(
        worn(&home.variants().open(&kept.file).unwrap().changes, "Seat"),
        copied
    );
    assert_eq!(home.names(WOOL), ["wool_color.png", "wool_normal.png"]);
    let copy = home.path("project").join(WOOL).join("wool_color.png");
    assert_eq!(fs::read(&copy).unwrap(), b"a colour");
    assert!(!home.text(&kept).contains("elsewhere"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // The rights of any new folder.
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let folder = copy.parent().unwrap();
        assert_eq!(mode(folder), mode(folder.parent().unwrap()));
    }

    // In a layer, for another model, from another folder: it is the same one.
    let layer = Layer {
        id: LayerId::new(1).unwrap(),
        name: "Dust".into(),
        strength: Share::new(0.5).unwrap(),
        mask: Mask::Edges,
        settings: Settings::default().with(home.wool()),
    };
    let layers = Layers {
        list: vec![layer],
        ..Layers::default()
    };
    let mut changes = wool.clone();
    changes.put_layers(material("Back"), layers);
    let variants = home.variants();
    variants.keep(&home.path(LAMP), "Two", &changes).unwrap();
    home.place("other/wool_color.png", "a colour");
    home.place("other/wool_normal.png", "a normal");
    let file = home.path("other/wool_color.png");
    let again = Worn::chosen(&home.folder("project"), &file).unwrap();
    let again = one(material("Seat"), Setting::Texture(Said::To(again)));
    variants.keep_over(&kept, &again).unwrap();
    assert_eq!(home.names(TEXTURES).len(), 1);

    // Files that other tools put beside do not make it another one. A picture painted again does,
    // and it is left as it is.
    home.place(&format!("project/{WOOL}/wool_color.png.import"), "mine");
    home.keep("Three", &wool);
    assert_eq!(home.names(TEXTURES).len(), 1);
    fs::write(&copy, "painted").unwrap();
    let kept = home.keep("Four", &wool);
    let second = WOOL.replace("wool-color-", "wool-color-2-");
    let copied = inside(format!("{second}/wool_color.png"));
    assert_eq!(worn(&kept.changes, "Seat")[0], copied);
    home.keep("Five", &wool);
    assert_eq!(home.names(TEXTURES).len(), 2);
    assert_eq!(fs::read(&copy).unwrap(), b"painted");
}

#[test]
fn a_texture_that_is_gone_keeps_nothing() {
    let home = Home::new();
    let before = home.all();
    let mut changes = one(material("Back"), home.wool());
    home.place("away/felt.png", "felt");
    let felt = home.path("away/felt.png");
    let worn_felt = Worn::chosen(&home.folder("project"), &felt).unwrap();
    let setting = Setting::Texture(Said::To(worn_felt));
    changes.put(material("Seat"), Settings::default().with(setting));
    fs::remove_file(&felt).unwrap();
    let variants = home.variants();
    let kept = variants.keep(&home.path(CHAIR), "Felt", &changes);
    let is_said = matches!(
        &kept,
        Err(VariantError::Texture(file, FolderError::NotFound)) if *file == felt
    );
    assert!(is_said, "{kept:?}");
    assert_eq!(home.all(), before);
    // Not even a folder.
    assert!(!home.path("project/kassets").exists());

    let blue = home.keep("Blue", &rougher(0.1));
    assert!(variants.keep_over(&blue, &changes).is_err());
    assert_eq!(variants.open(&blue.file).unwrap().changes, rougher(0.1));
    assert!(!home.path("project").join(TEXTURES).exists());
}

#[test]
fn two_files_of_one_name_are_both_copied() {
    let home = Home::new();
    home.place("away/one/map.png", "one");
    home.place("away/two/MAP.png", "two");
    let elsewhere = |path: &str| TextureFile::elsewhere(&home.path(path)).unwrap();
    let files = BTreeMap::from([
        (Role::Colour, elsewhere("away/one/map.png")),
        (Role::Roughness, elsewhere("away/two/MAP.png")),
        // The same one twice, and one of the project by its whole path.
        (Role::Metallic, elsewhere("away/one/map.png")),
        (Role::Height, elsewhere("project/wood/oak.png")),
    ]);
    let worn = Setting::Texture(Said::To(Worn::new(files).unwrap()));
    let kept = home.keep("Maps", &one(material("Seat"), worn));
    let folder = format!("{TEXTURES}/{}", home.names(TEXTURES)[0]);
    assert_eq!(home.names(&folder), ["2-MAP.png", "map.png"]);
    let texture = kept.changes.get(&material("Seat")).texture;
    let worn = texture.and_then(Said::value).unwrap();
    let of = |role: Role| worn.files()[&role].path().to_owned();
    assert_eq!(of(Role::Colour), format!("{folder}/map.png"));
    assert_eq!(of(Role::Metallic), format!("{folder}/map.png"));
    assert_eq!(of(Role::Roughness), format!("{folder}/2-MAP.png"));
    assert_eq!(of(Role::Height), "wood/oak.png");
}

#[test]
fn a_variant_is_the_same_from_a_folder_of_the_project() {
    let home = Home::new();
    // Without anything of Kassets above, the opened folder is the project.
    assert_eq!(
        home.from("project/seats").root(),
        home.path("project/seats")
    );

    let from_root = home.keep("Oak", &oak());
    let below = home.from("project/seats");
    assert_eq!(below.root(), home.path("project"));
    let read = below.open(&from_root.file).unwrap();
    let whole = TextureFile::elsewhere(&home.path("project/wood/oak.png")).unwrap();
    assert_eq!(worn(&read.changes, "Seat"), [whole]);
    let kept = below.keep(&home.path(CHAIR), "Oak", &read.changes).unwrap();
    assert_eq!(home.text(&kept), home.text(&from_root));
    // One of the project is not copied.
    assert!(!home.path("project").join(TEXTURES).exists());
    let before = home.text(&from_root);
    below.keep_over(&read, &read.changes).unwrap();
    assert_eq!(home.text(&from_root), before);

    // The rules of the project say where it is too, and a repository is not left.
    let home = Home::new();
    fs::write(home.path(FILE), "").unwrap();
    assert_eq!(home.from("project/seats").root(), home.path(""));
    fs::create_dir(home.path("project/.git")).unwrap();
    assert_eq!(home.from("project/seats").root(), home.path("project"));
    fs::write(home.path("project/seats").join(FILE), "").unwrap();
    assert_eq!(
        home.from("project/seats").root(),
        home.path("project/seats")
    );
}

#[test]
fn a_renamed_variant_keeps_its_file() {
    let home = Home::new();
    let kept = home.keep("Blue", &rougher(0.35));
    // As a hand may write it: only the line of the name changes.
    let text = home.text(&kept);
    let text = text.replace("name = \"Blue\"", "name   =   'Blue'   # mine");
    let text = text.replace("roughness = 0.35", "roughness=0.350\nmetallic = 7");
    fs::write(home.file(&kept), &text).unwrap();
    // The model was exported again since: its number is still the one of the day it was kept.
    home.place(CHAIR, "exported again");
    let variants = home.variants();
    let read = variants.open(&kept.file).unwrap();
    let named = variants.rename(&read, "Red: \"2\"").unwrap();
    assert_eq!(named.file, kept.file);
    assert_eq!(named.name, "Red: \"2\"");
    assert_eq!(
        home.text(&kept),
        text.replace("'Blue'", "\"Red: \\\"2\\\"\"")
    );
    assert_eq!(home.names(VARIANTS).len(), 1);
    assert_eq!(variants.open(&kept.file).unwrap().name, named.name);
    let refused = variants.rename(&named, " ");
    assert!(matches!(refused, Err(VariantError::NotAName)));

    // Kept over, it says the model it is for now.
    let over = variants.keep_over(&named, &named.changes).unwrap();
    assert_ne!(over.content.as_deref(), Some(CONTENT));
    // Without a model, it says the last one that was seen.
    fs::remove_file(home.path(CHAIR)).unwrap();
    let last = variants.keep_over(&over, &rougher(0.9)).unwrap();
    assert_eq!(last.content, over.content);
    assert!(!variants.list().unwrap().variants[0].is_there);
}

#[test]
fn a_name_that_is_taken_is_refused() {
    let home = Home::new();
    let variants = home.variants();
    let blue = home.keep("Blue", &rougher(0.1));
    let red = home.keep("Été", &rougher(0.2));
    let of_lamp = variants.keep(&home.path(LAMP), "Lamp", &rougher(0.3));
    of_lamp.unwrap();
    let before = home.all();
    let is_taken = |done: Result<Variant, VariantError>, by: &str| {
        let is_it = matches!(&done, Err(VariantError::Taken(name)) if name == by);
        assert!(is_it, "{done:?}");
        assert_eq!(home.all(), before);
    };
    // Nobody would choose the right one in a list.
    is_taken(variants.rename(&blue, " ete"), "Été");
    is_taken(variants.duplicate(&blue, "BLUE"), "Blue");

    // Its own name is not another one, and neither is the one of another model.
    let blue = variants.rename(&blue, "BLUE").unwrap();
    let lamp = variants.rename(&blue, "Lamp").unwrap();
    // What took a name since keeps it, whatever is undone.
    let deleted = variants.delete(&red).unwrap();
    let late = variants.rename(&lamp, "ETE").unwrap();
    let back = variants.put_back(&deleted);
    assert!(
        matches!(&back, Err(VariantError::Taken(name)) if name == "ETE"),
        "{back:?}"
    );
    variants.duplicate(&late, "Lamp").unwrap();
    let back = variants.take_back_kept(&late, Some(&lamp), &[]);
    assert!(matches!(back, Err(VariantError::Taken(_))), "{back:?}");
    assert_eq!(variants.open(&late.file).unwrap().name, "ETE");
}

#[test]
fn a_copy_has_the_next_name() {
    let home = Home::new();
    let variants = home.variants();
    let blue = home.keep("Blue", &one(material("Seat"), home.wool()));
    let mut last = blue.clone();
    for name in ["Blue 2", "Blue 3"] {
        assert_eq!(variants.free_name(&last).unwrap(), name);
        last = variants.duplicate(&last, name).unwrap();
        assert_ne!(last.file, blue.file);
        let read = variants.open(&last.file).unwrap();
        assert_eq!((read.name.as_str(), &read.changes), (name, &blue.changes));
    }
    // It is undone as what is kept is: the first one keeps its texture.
    variants.take_back_kept(&last, None, &[]).unwrap();
    assert_eq!(home.names(VARIANTS).len(), 2);
    assert_eq!(home.names(WOOL).len(), 2);

    let long = home.keep(&"é".repeat(LONGEST_NAME), &rougher(0.1));
    let name = variants.free_name(&long).unwrap();
    assert_eq!(name, "é".repeat(LONGEST_NAME - 2) + " 2");
    variants.duplicate(&long, &name).unwrap();
}

#[test]
fn a_renamed_variant_is_taken_back() {
    let home = Home::new();
    let variants = home.variants();
    let kept = home.keep("Blue", &rougher(0.35));
    let text = home.text(&kept).replace("\"Blue\"", "'Blue' # mine");
    fs::write(home.file(&kept), &text).unwrap();
    let read = variants.open(&kept.file).unwrap();
    let named = variants.rename(&read, "Red").unwrap();
    variants.take_back_kept(&named, Some(&read), &[]).unwrap();
    assert_eq!(home.text(&kept), text);
}

#[test]
fn a_deleted_variant_is_put_back() {
    let home = Home::new();
    let kept = home.keep("Wool", &one(material("Seat"), home.wool()));
    let odd = format!("# mine\r\n{}", home.text(&kept));
    fs::write(home.file(&kept), &odd).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(home.file(&kept), fs::Permissions::from_mode(0o600)).unwrap();
    }
    let before = home.all();
    let variants = home.variants();
    let read = variants.open(&kept.file).unwrap();
    let deleted = variants.delete(&read).unwrap();
    assert!(home.names(VARIANTS).is_empty());
    // What was copied for it stays.
    assert_eq!(home.names(WOOL).len(), 2);
    assert!(variants.list().unwrap().variants.is_empty());

    // Even once the folder is gone too.
    fs::remove_dir(home.path("project").join(VARIANTS)).unwrap();
    let back = variants.put_back(&deleted).unwrap();
    assert_eq!(home.all(), before);
    assert_eq!((back.name, back.changes), (read.name, read.changes));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let rights = fs::metadata(home.file(&kept)).unwrap().permissions();
        assert_eq!(rights.mode() & 0o777, 0o600);
    }
    // Twice is once, and what took its place is left.
    variants.put_back(&deleted).unwrap();
    fs::write(home.file(&kept), "mine").unwrap();
    let back = variants.put_back(&deleted);
    assert!(matches!(back, Err(VariantError::Changed)), "{back:?}");
    assert_eq!(home.text(&kept), "mine");
    assert_eq!(home.names(VARIANTS).len(), 1);
}

#[test]
fn a_variant_that_was_kept_is_taken_back() {
    let home = Home::new();
    let variants = home.variants();
    let empty = home.all();
    let wool = one(material("Seat"), home.wool());
    let kept = home.keep("Wool", &wool);
    assert_eq!(kept.copied.len(), 1);
    assert_eq!(kept.copied[0].folder(), WOOL);
    variants.take_back_kept(&kept, None, &[]).unwrap();
    assert_eq!(home.all(), empty);
    assert!(!home.path("project/kassets").exists());

    // Over another one: every byte is there again, those nobody understands too.
    let blue = home.keep("Blue", &rougher(0.1));
    fs::write(home.file(&blue), format!("# mine\r\n{}", home.text(&blue))).unwrap();
    let before = home.all();
    let blue = variants.open(&blue.file).unwrap();
    let over = variants.keep_over(&blue, &wool).unwrap();
    assert!(over.is_as(&variants.open(&over.file).unwrap()) && !over.is_as(&blue));
    variants.take_back_kept(&over, Some(&blue), &[]).unwrap();
    assert_eq!(home.all(), before);

    // What something else has written since is left, with its textures.
    let over = variants.keep_over(&blue, &wool).unwrap();
    fs::write(home.file(&over), "mine").unwrap();
    let after = home.all();
    for before in [Some(&blue), None] {
        let back = variants.take_back_kept(&over, before, &[]);
        assert!(matches!(back, Err(VariantError::Changed)), "{back:?}");
    }
    assert_eq!(home.all(), after);
}

#[test]
fn a_copy_that_is_worn_is_not_taken_back() {
    let home = Home::new();
    let variants = home.variants();
    let wool = one(material("Seat"), home.wool());
    let is_there = || home.path("project").join(WOOL).exists();

    // By another variant.
    let first = home.keep("One", &wool);
    let second = home.keep("Two", &wool);
    assert!(second.copied.is_empty());
    variants.take_back_kept(&first, None, &[]).unwrap();
    assert!(is_there());
    variants.delete(&second).unwrap();
    fs::remove_dir_all(home.path("project").join(WOOL)).unwrap();

    // By what is tried.
    let kept = home.keep("One", &wool);
    let tried = [kept.changes.clone()];
    variants.take_back_kept(&kept, None, &tried).unwrap();
    assert!(is_there());
    fs::remove_dir_all(home.path("project").join(WOOL)).unwrap();

    // One where somebody put something, or painted.
    for file in ["wool_color.png", "mine.txt"] {
        let kept = home.keep("One", &wool);
        home.place(&format!("project/{WOOL}/{file}"), "mine");
        variants.take_back_kept(&kept, None, &[]).unwrap();
        assert!(is_there(), "{file}");
        fs::remove_dir_all(home.path("project").join(WOOL)).unwrap();
    }
}

#[test]
fn what_is_not_kept_leaves_no_texture() {
    let home = Home::new();
    let variants = home.variants();
    let blue = home.keep("Blue", &rougher(0.1));
    fs::write(home.file(&blue), "mine").unwrap();
    let before = home.all();
    // The first texture can be copied, and the second one is gone.
    home.place("away/felt.png", "felt");
    let felt = home.path("away/felt.png");
    let felt = Worn::chosen(&home.folder("project"), &felt).unwrap();
    let mut changes = one(material("Seat"), home.wool());
    let gone = Settings::default().with(Setting::Texture(Said::To(felt)));
    changes.put(material("Back"), gone);
    fs::remove_file(home.path("away/felt.png")).unwrap();
    let kept = variants.keep(&home.path(CHAIR), "Wool", &changes);
    assert!(
        matches!(kept, Err(VariantError::Texture(..))),
        "{:?}",
        kept.err()
    );
    // It was changed by something else.
    let over = variants.keep_over(&blue, &one(material("Seat"), home.wool()));
    assert!(matches!(over, Err(VariantError::Changed)));
    assert_eq!(home.all(), before);
    assert!(!home.path("project").join(TEXTURES).exists());
}

#[test]
fn ten_thousand_variants_are_read_in_time() {
    let home = Home::new();
    let kept = home.keep("Blue", &rougher(0.35));
    let text = home.text(&kept);
    // No name that is drawn for one that is kept, which may be `blue-1234`.
    for index in 0..10_000 {
        let text = text.replace("Blue", &format!("Blue {index}"));
        home.place(
            &format!("project/{VARIANTS}/other-blue-{index}.toml"),
            &text,
        );
    }
    home.place(&format!("project/{VARIANTS}/broken.toml"), "name = [");
    // Large, and without a name where one looks for it.
    let large = format!("later = [{}]\n{text}", "1, ".repeat(100_000));
    home.place(&format!("project/{VARIANTS}/large.toml"), &large);
    // What is none of them.
    home.place(&format!("project/{VARIANTS}/notes.txt"), "mine");
    fs::create_dir(home.path("project").join(VARIANTS).join("folder.toml")).unwrap();

    let start = Instant::now();
    let listed = home.variants().list().unwrap();
    let took = start.elapsed();
    assert_eq!(listed.variants.len(), 10_001);
    let unread = listed.unread.iter();
    let unread: Vec<_> = unread.map(|(path, _)| path.file_name().unwrap()).collect();
    assert_eq!(unread, ["broken.toml", "folder.toml", "large.toml"]);
    // Kept in the log. The build of the tests is not optimized, and the machine is shared.
    eprintln!("{took:?}");
    assert!(took < Duration::from_secs(20), "{took:?}");
}

#[cfg(unix)]
#[test]
fn no_link_is_followed_out_of_the_folder_of_kassets() {
    use std::os::unix::fs::symlink;
    let home = Home::new();
    let kept = home.keep("Blue", &rougher(0.35));
    let folder = home.path("project").join(VARIANTS);
    let is_link = |done: Result<(), VariantError>| {
        assert!(matches!(done, Err(VariantError::Link(_))), "{done:?}");
    };

    // A file.
    let away = home.path("away/blue.toml");
    fs::rename(home.file(&kept), &away).unwrap();
    symlink(&away, home.file(&kept)).unwrap();
    let variants = home.variants();
    is_link(variants.open(&kept.file).map(drop));
    is_link(variants.rename(&kept, "Red").map(drop));
    is_link(variants.delete(&kept).map(drop));
    let listed = variants.list().unwrap();
    assert!(matches!(listed.unread[0].1, VariantError::Link(_)));
    let before = fs::read(&away).unwrap();

    // The folder, to a place that is there or not.
    fs::remove_dir_all(&folder).unwrap();
    let keep = || variants.keep(&home.path(CHAIR), "Red", &rougher(0.1));
    for to in ["away", "nowhere"] {
        symlink(home.path(to), &folder).unwrap();
        is_link(keep().map(drop));
        is_link(variants.list().map(drop));
        fs::remove_file(&folder).unwrap();
    }
    // The one of the textures.
    symlink(home.path("away"), home.path("project").join(TEXTURES)).unwrap();
    let wool = one(material("Seat"), home.wool());
    is_link(variants.keep(&home.path(CHAIR), "Red", &wool).map(drop));
    fs::remove_dir_all(home.path("project/kassets")).unwrap();
    symlink(home.path("away"), home.path("project/kassets")).unwrap();
    is_link(keep().map(drop));
    assert_eq!(fs::read(&away).unwrap(), before);
    assert_eq!(fs::read_dir(home.path("away")).unwrap().count(), 3);
}

#[test]
fn a_model_keeps_its_pictures_once_one_of_the_same_name_is_copied() {
    let home = Home::new();
    let model = "project/seats/bench.gltf";
    let text = r#"{"asset":{"version":"2.0"},"images":[{"uri":"gone/wool_color.png"}],
        "textures":[{"source":0}],
        "materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}]}"#;
    home.place(model, text);
    let picture = || {
        let read = read_model(
            &home.folder("project"),
            &home.path(model),
            &Limits::default(),
        );
        read.unwrap().model.textures[0].source.clone()
    };
    let is_missing = |source: &TextureSource| matches!(source, TextureSource::Missing(_));
    assert!(is_missing(&picture()));
    let wool = one(material("Seat"), home.wool());
    home.keep("Wool", &wool);
    assert!(is_missing(&picture()));

    home.place("project/wool/wool_color.png", "its own");
    let own = home.path("project/wool/wool_color.png");
    let source = picture();
    assert!(
        matches!(&source, TextureSource::File(file) if *file == own),
        "{source:?}"
    );

    // The copy is one of the textures to choose from all the same.
    let copy = home.path("project").join(WOOL).join("wool_color.png");
    assert!(home.folder("project").textures().files.contains(&copy));
}

#[test]
fn the_number_of_a_model_counts_the_files_of_its_data() {
    let home = Home::new();
    let text = concat!(
        r#"{"asset":{"version":"2.0"},"buffers":[{"uri":"a%20b.bin","byteLength":4},"#,
        r#"{"uri":"a%20b.bin","byteLength":4},{"uri":"data:,abcd","byteLength":4}]}"#
    );
    home.place("project/bench.gltf", text);
    home.place("project/a b.bin", "data");
    let variants = home.variants();
    let number = || {
        let model = home.path("project/bench.gltf");
        let kept = variants.keep(&model, "Blue", &Changes::default());
        kept.unwrap().content.unwrap()
    };
    // `cat bench.gltf 'a b.bin' | sha256sum`
    let expected = "c15b16097625dfcf71ea729f005b9fa37c201d085831159963b7343f3dc5da35";
    assert_eq!(number(), expected);
    home.place("project/a b.bin", "DATA");
    assert_ne!(number(), expected);
}

#[test]
fn a_model_out_of_the_project_has_no_variant() {
    let home = Home::new();
    home.place("away/stool.glb", "content");
    let variants = home.variants();
    for (model, is_out) in [("away/stool.glb", true), ("project/none.glb", false)] {
        let kept = variants.keep(&home.path(model), "Blue", &rougher(0.1));
        let is_said = match &kept {
            Err(VariantError::Model(FolderError::Outside)) => is_out,
            Err(VariantError::Model(FolderError::NotFound)) => !is_out,
            _ => false,
        };
        assert!(is_said, "{kept:?}");
    }
    assert!(!home.path("project/kassets").exists());
}

#[cfg(unix)]
#[test]
fn a_read_only_variant_is_left() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new();
    let kept = home.keep("Blue", &rougher(0.1));
    let before = home.text(&kept);
    fs::set_permissions(home.file(&kept), fs::Permissions::from_mode(0o444)).unwrap();
    let variants = home.variants();
    for done in [
        variants.keep_over(&kept, &rougher(0.2)).map(drop),
        variants.rename(&kept, "Red").map(drop),
        variants.delete(&kept).map(drop),
    ] {
        assert!(matches!(done, Err(VariantError::Io(_))), "{done:?}");
    }
    assert_eq!(home.text(&kept), before);
}
