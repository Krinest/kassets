//! The references of a project: a picture for each, and a file that is the user's.

mod common;

use std::fs;
use std::io::Cursor;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use image::{ImageFormat, Rgb, RgbImage};
use kassets_core::changes::text::TextError;
use kassets_core::eyes::Sight;
use kassets_core::folder::FolderError;
use kassets_core::project;
use kassets_core::references::{
    KeptError, Placed, REFERENCES, Reference, ReferenceError, References, Stood, Taken, Way,
};
use kassets_core::{Folder, Limits};

const SIGHT: Sight = Sight {
    target: [0.31, 0.4123, 0.017],
    yaw: -32.71,
    pitch: 11.3,
    distance: 2.4517,
    field_of_view: 41.7,
};

const OVER: Placed = Placed {
    way: Way::Over,
    opacity: 0.4,
    moved: [0.1, -0.25],
    scale: 1.5,
};

struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Self {
        let home = Self(tempfile::tempdir().unwrap());
        fs::create_dir_all(home.path("project/seats")).unwrap();
        fs::write(home.path("project/kassets.toml"), "").unwrap();
        for model in ["seats/chair.glb", "seats/stool.glb"] {
            fs::write(home.path("project").join(model), "model").unwrap();
        }
        home
    }

    /// The real path, as the core gives it.
    fn path(&self, path: &str) -> PathBuf {
        fs::canonicalize(self.0.path()).unwrap().join(path)
    }

    fn folder(&self, folder: &str) -> Folder {
        Folder::open(&self.path(folder)).unwrap()
    }

    fn references(&self) -> References {
        References::of(&self.folder("project")).unwrap()
    }

    fn chair(&self) -> PathBuf {
        self.path("project/seats/chair.glb")
    }

    fn add(&self, name: &str) -> Reference {
        let picture = taken(ImageFormat::Png);
        let added = self
            .references()
            .add(&self.chair(), name, &picture, SIGHT, OVER);
        added.unwrap()
    }

    /// What is in the folder of the references, by name.
    fn files(&self) -> Vec<(String, Vec<u8>)> {
        let Ok(entries) = fs::read_dir(self.path("project").join(REFERENCES)) else {
            return Vec::new();
        };
        let entries = entries.map(|entry| {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            (name, fs::read(path).unwrap())
        });
        let mut entries: Vec<_> = entries.collect();
        entries.sort();
        entries
    }

    /// Writes a file of the references by hand.
    fn by_hand(&self, file: &str, bytes: &[u8]) -> PathBuf {
        let folder = self.path("project").join(REFERENCES);
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(file);
        fs::write(&path, bytes).unwrap();
        path
    }
}

fn picture(format: ImageFormat) -> Vec<u8> {
    let shade = |x: u32, y: u32| Rgb([(x * 30) as u8, (y * 40) as u8, 90]);
    let mut bytes = Vec::new();
    let picture = RgbImage::from_fn(8, 6, shade);
    let into = &mut Cursor::new(&mut bytes);
    picture.write_to(into, format).unwrap();
    common::keep_as_seed(Path::new("picture.references"), &bytes);
    bytes
}

fn taken(format: ImageFormat) -> Taken {
    Taken::of_bytes(picture(format), &Limits::default()).unwrap()
}

fn names(references: &References) -> Vec<String> {
    let listed = references.list().unwrap();
    assert!(
        listed.unread.is_empty() && !listed.cut,
        "{:?}",
        listed.unread
    );
    let names = listed.references.into_iter().map(|it| it.name);
    names.collect()
}

const TEXT: &str = "# mine\r\nversion = 1\r\nname = 'Photo' # of the shop\r\nmodel = \"seats/chair.glb\"\r\n\
    picture = \"photo.jpeg\"\r\ncamera.target = [0, 1, 0.5]\r\ncamera.yaw = 35\r\ncamera.pitch = 10\r\n\
    camera.distance = 3\r\ncamera.field_of_view = 40\r\ncamera.later = 1\r\nplace = 'over'\r\n\
    opacity = 1\r\nmove = [0, 0.5]\r\nscale = 2\r\nlater = 4\r\n";

#[test]
fn a_reference_is_read_as_it_was_written() {
    let home = Home::new();
    let references = home.references();
    assert!(names(&references).is_empty() && home.files().is_empty());
    for (name, format, kind) in [
        ("One", ImageFormat::Png, "png"),
        ("Two", ImageFormat::Jpeg, "jpg"),
        ("Three", ImageFormat::WebP, "webp"),
    ] {
        // As a window turns: the same numbers to the last bit.
        let sight = Sight {
            yaw: 0.1_f32 + 0.2,
            distance: 1.0 / 3.0,
            ..SIGHT
        };
        let picture = taken(format);
        let added = references.add(&home.chair(), name, &picture, sight, OVER);
        let added = added.unwrap();
        assert_eq!(references.open(&added.file).unwrap(), added);
        assert_eq!((added.stood.sight, added.placed), (sight, OVER));
        assert_eq!(added.model, home.chair());
        assert_eq!(added.picture, format!("{}.{kind}", added.file));
        let photo = references.photo(&added, &Limits::default()).unwrap();
        assert_eq!(&photo, picture.photo());
        assert_eq!((photo.width, photo.height), (8, 6));
    }
    assert_eq!(names(&references), ["One", "Three", "Two"]);
    // From any folder of the project.
    let below = References::of(&home.folder("project/seats")).unwrap();
    assert_eq!(names(&below), ["One", "Three", "Two"]);
    let of_stool = references.of_model(&home.path("project/seats/stool.glb"));
    assert!(of_stool.unwrap().references.is_empty());
}

#[test]
fn a_reference_written_by_hand_keeps_what_is_not_known() {
    let home = Home::new();
    let references = home.references();
    home.by_hand("photo.toml", TEXT.as_bytes());
    home.by_hand("photo.jpeg", &picture(ImageFormat::Jpeg));
    common::keep_as_seed(Path::new("text.references"), TEXT.as_bytes());
    let read = references.open("photo").unwrap();
    assert_eq!(
        (read.stood.sight.target, read.placed.scale),
        ([0.0, 1.0, 0.5], 2.0)
    );
    let renamed = references.rename(&read, "Shop").unwrap();
    let expected = TEXT.replace("'Photo'", "\"Shop\"").into_bytes();
    assert!(home.files().contains(&("photo.toml".into(), expected)));
    assert_eq!((renamed.file.as_str(), &*renamed.name), ("photo", "Shop"));
    references.photo(&renamed, &Limits::default()).unwrap();

    // What was read before is not written over.
    let why = references.rename(&read, "Other").unwrap_err();
    assert!(matches!(why, ReferenceError::Kept(KeptError::Changed)));
}

#[test]
fn a_file_that_is_not_understood_is_said_and_left() {
    let home = Home::new();
    let references = home.references();
    let too_long = format!("{TEXT}# {}", "x".repeat(64 << 10));
    let wrong = [
        ("camera.yaw = 35\r\n", "", "camera"),
        ("camera.yaw = 35", "camera.yaw = nan", "camera"),
        ("[0, 1, 0.5]", "[0, 1]", "camera"),
        ("camera.later = 1", "camera.model_scale = 0", "camera"),
        ("camera.later = 1", "camera.model_scale = '2'", "camera"),
        ("'over'", "'under'", "place"),
        ("opacity = 1", "opacity = 1.5", "opacity"),
        ("[0, 0.5]", "[0, 1000]", "move"),
        ("scale = 2", "scale = 0", "scale"),
        ("scale = 2\r\n", "", "scale"),
        // It leads nowhere else, and is the one of no other.
        ("photo.jpeg", "../photo.jpeg", "picture"),
        ("photo.jpeg", "other.jpeg", "picture"),
        ("photo.jpeg", "photo.toml", "picture"),
        ("seats/chair.glb", "../chair.glb", "model"),
    ];
    for (from, to, key) in wrong {
        assert!(TEXT.contains(from), "{from}");
        home.by_hand("photo.toml", TEXT.replace(from, to).as_bytes());
        let listed = references.list().unwrap();
        assert!(listed.references.is_empty(), "{to}");
        let why = listed.unread[0].1.to_string();
        assert!(why.contains(&format!("`{key}`")), "{to}: {why}");
    }
    home.by_hand("photo.toml", too_long.as_bytes());
    let why = references.open("photo").unwrap_err();
    let too_large = ReferenceError::Kept(KeptError::Text(TextError::TooLarge));
    assert_eq!(why.to_string(), too_large.to_string());
    home.by_hand("photo.toml", b"version = 2\n");
    assert!(references.open("photo").is_err());
    // The others are there all the same.
    home.add("Other");
    let listed = references.list().unwrap();
    assert_eq!((listed.references.len(), listed.unread.len()), (1, 1));
}

#[test]
fn a_name_is_the_one_of_a_single_reference_of_a_model() {
    let home = Home::new();
    let references = home.references();
    let first = home.add("Café");
    let second = home.add("Shop");
    let files = home.files();
    let is_taken =
        |why: ReferenceError| matches!(why, ReferenceError::Taken(name) if name == "Café");
    let picture = taken(ImageFormat::Png);
    let again = references.add(&home.chair(), "CAFE", &picture, SIGHT, OVER);
    assert!(is_taken(again.unwrap_err()));
    assert!(is_taken(references.rename(&second, "cafe").unwrap_err()));
    assert_eq!(home.files(), files);
    // Its own, written in another way, and the one of another model.
    references.rename(&first, "CAFÉ").unwrap();
    let stool = home.path("project/seats/stool.glb");
    let other = references.add(&stool, "Café", &picture, SIGHT, OVER);
    other.unwrap();
}

#[test]
fn a_deleted_reference_comes_back_to_the_byte() {
    let home = Home::new();
    let references = home.references();
    let limits = Limits::default();
    let kept = home.add("Photo");
    let files = home.files();
    let picture_path = home.path("project").join(kept.picture_path());
    fs::set_permissions(&picture_path, PermissionsExt::from_mode(0o600)).unwrap();
    let deleted = references.delete(&kept, &limits).unwrap();
    assert!(home.files().is_empty());
    assert_eq!(references.put_back(&deleted).unwrap(), kept);
    assert_eq!(home.files(), files);
    let mode = fs::metadata(&picture_path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    // What is there already is no mistake.
    references.put_back(&deleted).unwrap();
    assert_eq!(home.files(), files);

    // What took its place meanwhile stays, and nothing else is written.
    references.delete(&kept, &limits).unwrap();
    fs::write(&picture_path, "another").unwrap();
    assert!(references.put_back(&deleted).is_err());
    let left = home.files();
    assert_eq!(left, [(kept.picture.clone(), b"another".to_vec())]);
    fs::remove_file(&picture_path).unwrap();
    let text = format!("{}.toml", kept.file);
    home.by_hand(&text, b"another");
    assert!(references.put_back(&deleted).is_err());
    assert_eq!(home.files(), [(text.clone(), b"another".to_vec())]);
    fs::remove_file(home.path("project").join(REFERENCES).join(text)).unwrap();

    // One without its picture is deleted, and put back, without it.
    references.put_back(&deleted).unwrap();
    fs::remove_file(&picture_path).unwrap();
    assert!(!references.has_picture(&kept));
    let why = references.photo(&kept, &limits).unwrap_err();
    assert!(matches!(
        why,
        ReferenceError::Picture(_, FolderError::NotFound)
    ));
    let deleted = references.delete(&kept, &limits).unwrap();
    assert!(home.files().is_empty());
    references.put_back(&deleted).unwrap();
    assert_eq!(home.files().len(), 1);
}

#[test]
fn a_reference_is_kept_over_and_taken_back_to_the_byte() {
    let home = Home::new();
    let references = home.references();
    let limits = Limits::default();
    let made = references.not_there();
    let first = home.add("Photo");
    // What a person writes in it stays.
    let path = home.path("project").join(first.path());
    let text = fs::read_to_string(&path).unwrap() + "# by hand\nmine = 1\n";
    fs::write(&path, &text).unwrap();
    let kept = references.open(&first.file).unwrap();
    let files = home.files();

    // Nothing to change is nothing to write.
    assert_eq!(references.keep_over(&kept, SIGHT, OVER).unwrap(), kept);
    assert_eq!(home.files(), files);
    let placed = Placed {
        opacity: 0.7,
        ..OVER
    };
    let over = references.keep_over(&kept, SIGHT, placed).unwrap();
    assert_eq!((over.placed, over.stood.sight), (placed, SIGHT));
    let written = fs::read_to_string(&path).unwrap();
    assert_eq!(written, text.replace("opacity = 0.4", "opacity = 0.7"));
    let turned = Sight { yaw: 12.5, ..SIGHT };
    let turned = references.keep_over(&over, turned, placed).unwrap();

    // One that something else has written since is left.
    let why = references.keep_over(&kept, SIGHT, OVER).unwrap_err();
    assert!(matches!(why, ReferenceError::Kept(KeptError::Changed)));
    let why = references.take_back(&over, Some(&kept), &[], &limits);
    assert!(matches!(
        why.unwrap_err(),
        ReferenceError::Kept(KeptError::Changed)
    ));

    let back = references.take_back(&turned, Some(&kept), &[], &limits);
    back.unwrap();
    assert_eq!(home.files(), files);
    // A new one goes with its picture and the folders that were made for it.
    references.take_back(&kept, None, &made, &limits).unwrap();
    assert!(!home.path("project/kassets").exists());
}

#[test]
fn a_camera_is_the_same_place_around_a_model_of_another_size() {
    let stood = Stood::new(SIGHT, 0.01);
    assert_eq!(stood.at(0.01), SIGHT);
    let larger = stood.at(1.0);
    assert!((larger.distance / SIGHT.distance - 100.0).abs() < 1e-4);
    for (larger, before) in larger.target.into_iter().zip(SIGHT.target) {
        assert!((larger / before - 100.0).abs() < 1e-4);
    }
    assert_eq!(
        (larger.yaw, larger.pitch, larger.field_of_view),
        (SIGHT.yaw, SIGHT.pitch, SIGHT.field_of_view)
    );
    // No camera may be so far.
    assert_eq!(Stood::new(SIGHT, 1e-6).at(1e6), SIGHT);

    let home = Home::new();
    let references = home.references();
    let picture = taken(ImageFormat::Png);
    let add = |stood: Stood| references.add(&home.chair(), "Photo", &picture, stood, OVER);
    for wrong in [0.0, 1e7, f64::NAN] {
        assert!(add(Stood::new(SIGHT, wrong)).is_err(), "{wrong}");
    }
    let kept = add(stood).unwrap();
    assert_eq!(kept.stood, stood);
    assert_eq!(references.open(&kept.file).unwrap(), kept);
}

#[test]
fn a_reference_of_before_is_read_as_it_was() {
    let home = Home::new();
    let references = home.references();
    let kept = home.add("Photo");
    let path = home.path("project").join(kept.path());
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains("model_scale"));
    // Nothing says the size that its model had.
    assert_eq!((kept.stood.scale, kept.stood.at(100.0)), (None, SIGHT));
    let placed = Placed {
        opacity: 0.7,
        ..OVER
    };
    let saved = references.keep_over(&kept, kept.stood, placed).unwrap();
    let written = fs::read_to_string(&path).unwrap();
    assert_eq!(written, text.replace("opacity = 0.4", "opacity = 0.7"));

    // Its next camera says it.
    let stood = Stood::new(SIGHT, 100.0);
    let saved = references.keep_over(&saved, stood, placed).unwrap();
    assert_eq!(saved.stood, stood);
    let with = "field_of_view = 41.7, model_scale = 100 }";
    assert!(fs::read_to_string(&path).unwrap().contains(with));
    // A Kassets of before writes the camera without it, and is read as it means it.
    let turned = Sight { yaw: 12.5, ..SIGHT };
    let saved = references.keep_over(&saved, turned, placed).unwrap();
    assert_eq!(saved.stood, Stood::from(turned));
}

#[test]
fn a_picture_is_placed_beside_a_view_or_over_it() {
    let beside = Placed::default();
    // As high as the view, in the middle of the room at its right.
    let area = beside.area([400.0, 300.0], 400.0, 0.5);
    assert_eq!((area.middle, area.size), ([600.0, 150.0], [150.0, 300.0]));
    // Whole when it is too wide for it.
    let area = beside.area([400.0, 300.0], 400.0, 4.0);
    assert_eq!((area.middle, area.size), ([600.0, 150.0], [400.0, 100.0]));
    let over = Placed {
        way: Way::Over,
        moved: [0.25, -0.5],
        scale: 2.0,
        ..beside
    };
    let area = over.area([400.0, 300.0], 0.0, 1.5);
    assert_eq!((area.middle, area.size), ([275.0, 0.0], [900.0, 600.0]));
}

#[test]
fn no_link_is_followed_in_the_folder_of_the_references() {
    let home = Home::new();
    let references = home.references();
    let limits = Limits::default();
    let kept = home.add("Photo");
    let path = home.path("project").join(kept.picture_path());
    let outside = home.path("private.png");
    fs::rename(&path, &outside).unwrap();
    symlink(&outside, &path).unwrap();
    assert!(!references.has_picture(&kept));
    let why = references.photo(&kept, &limits).unwrap_err();
    assert!(matches!(why, ReferenceError::Kept(KeptError::Link(_))));
    assert!(references.delete(&kept, &limits).is_err());
    assert_eq!(home.files().len(), 2);
    assert!(outside.exists());
}

#[test]
fn what_is_refused_leaves_no_folder() {
    let home = Home::new();
    let references = home.references();
    let picture = taken(ImageFormat::Png);
    let outside = home.path("chair.glb");
    fs::write(&outside, "model").unwrap();
    let far = Sight {
        distance: 0.0,
        ..SIGHT
    };
    let faint = Placed {
        opacity: f32::NAN,
        ..OVER
    };
    let chair = home.chair();
    for (model, name, sight, placed) in [
        (&outside, "Photo", SIGHT, OVER),
        (&chair, " \n", SIGHT, OVER),
        (&chair, "Photo", far, OVER),
        (&chair, "Photo", SIGHT, faint),
    ] {
        let added = references.add(model, name, &picture, sight, placed);
        assert!(added.is_err(), "{model:?}, {name}");
    }
    assert!(!home.path("project/kassets").exists());

    let limits = Limits {
        file: 40,
        ..Limits::default()
    };
    let photo = home.path("photo.png");
    fs::write(&photo, self::picture(ImageFormat::Png)).unwrap();
    let why = Taken::of_file(&photo, &limits).unwrap_err();
    assert!(matches!(&why, ReferenceError::Picture(path, _) if *path == photo));
    assert!(Taken::of_file(&home.path("project"), &Limits::default()).is_err());
    assert!(Taken::of_file(&home.path("gone.png"), &Limits::default()).is_err());
    let pointer = b"version https://git-lfs.github.com/spec/v1\noid sha256:00\nsize 12\n";
    assert!(Taken::of_bytes(pointer.to_vec(), &Limits::default()).is_err());
}

#[test]
fn the_picture_of_a_reference_is_no_texture() {
    let home = Home::new();
    fs::write(
        home.path("project/seats/wool.png"),
        picture(ImageFormat::Png),
    )
    .unwrap();
    let textures = || {
        let folder = home.folder("project");
        let paths = folder.textures_as_read().flat_map(|found| found.files);
        let names = paths.map(|path| path.file_name().unwrap().to_owned());
        names.collect::<Vec<_>>()
    };
    assert_eq!(textures(), ["wool.png"]);
    home.add("Photo");
    assert_eq!(textures(), ["wool.png"]);
}

#[test]
fn the_references_alone_say_where_the_project_is() {
    let home = Home::new();
    home.add("Photo");
    fs::remove_file(home.path("project/kassets.toml")).unwrap();
    let seats = home.folder("project/seats");
    assert_eq!(project::root_of(&seats), home.path("project"));
}
