use std::time::Instant;

use kassets_core::{Limits, read_with_sources};

use super::*;

struct Bench {
    home: tempfile::TempDir,
    cache: Cache,
}

impl Bench {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join("models")).unwrap();
        let cache = Cache::new(home.path().join("cache"), 1 << 40, SystemTime::now);
        Self { home, cache }
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.folder().root().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    /// Opened again: what was listed before is forgotten.
    fn folder(&self) -> Folder {
        Folder::open(&self.home.path().join("models")).unwrap()
    }
}

fn picture(grey: u8) -> Thumbnail {
    Thumbnail::Picture(Arc::new(Picture {
        width: WIDTH,
        height: HEIGHT,
        rgba: vec![grey; (WIDTH * HEIGHT * 4) as usize],
    }))
}

/// Later than the last change of any file of these tests, so that all of them are known well.
fn later() -> SystemTime {
    SystemTime::now() + DAY
}

/// The version of a model that is read for real.
fn version(folder: &Folder, path: &Path) -> Version {
    let model = Stamp::of(path);
    let mut sources = Sources::default();
    let _ = read_with_sources(folder, path, &Limits::default(), &mut sources);
    Version::new(folder, path, model, sources, later())
}

#[test]
fn a_file_that_was_missing_and_has_come_is_a_change() {
    let bench = Bench::new();
    let model = r#"{ "asset": { "version": "2.0" }, "buffers": [{ "uri": "chair.bin", "byteLength": 4 }],
        "images": [{ "uri": "wood.png" }], "textures": [{ "source": 0 }], "materials": [
        { "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } } }, { "name": "seat" }] }"#;
    let path = bench.write("chairs/chair.gltf", model.as_bytes());

    // Its geometry, then a picture that its name says, then one that the name of a material says.
    for file in ["chairs/chair.bin", "far/Wood.png", "far/seat_normal.png"] {
        let folder = bench.folder();
        let version = version(&folder, &path);
        assert!(version.is_current(&folder, &path), "before {file}");
        bench.write("far/lamp.png", file.as_bytes());
        assert!(version.is_current(&bench.folder(), &path), "before {file}");
        bench.write(file, b"four");
        assert!(!version.is_current(&bench.folder(), &path), "{file}");
    }
    let folder = bench.folder();
    let version = version(&folder, &path);
    assert_eq!(version.files.len(), 3);
    fs::remove_file(folder.root().join("far/Wood.png")).unwrap();
    assert!(!version.is_current(&bench.folder(), &path));
}

#[test]
fn what_is_kept_is_read_back() {
    let bench = Bench::new();
    let folder = bench.folder();
    let path = bench.write("chair.glb", b"not a model");
    let shown = |thumbnail: &Thumbnail| {
        assert!(bench.cache.keep(
            &folder,
            &path,
            Filter::Smooth,
            &version(&folder, &path),
            thumbnail
        ));
        bench
            .cache
            .find(&folder, &path, Filter::Smooth, true)
            .unwrap()
            .1
            .unwrap()
    };
    let Thumbnail::Picture(read) = shown(&picture(90)) else {
        panic!("it is not a picture");
    };
    assert!(read.rgba[0].abs_diff(90) <= 2 && read.rgba[3] == 255);
    for reason in [
        Reason::AnimationOnly,
        Reason::NothingShown,
        Reason::Unreadable,
    ] {
        let unshown = Thumbnail::unshown(reason, "a sentence, été");
        assert_eq!(shown(&unshown), unshown);
    }

    // Another program may read more than this one: what it could not show is tried again.
    let mut other = Cache::new(bench.home.path().join("cache"), 1 << 40, SystemTime::now);
    other.program = Stamp { size: 1, date: 1 };
    assert!(other.find(&folder, &path, Filter::Smooth, true).is_none());
    shown(&picture(90));
    assert!(other.find(&folder, &path, Filter::Smooth, true).is_some());
}

#[test]
fn a_size_that_makes_no_sense_is_none() {
    let bench = Bench::new();
    let folder = bench.folder();
    let path = bench.write("stool.glb", b"not a model");
    // As it was before sizes were kept, and what a model places.
    let old = Version {
        placed: None,
        ..version(&folder, &path)
    };
    let size = Size {
        width: 0.4,
        depth: 0.4,
        height: 0.45,
    };
    let of = |size| Version {
        size: Some(size),
        ..old.clone()
    };
    let cache = &bench.cache;
    let find = || cache.find(&folder, &path, Filter::Smooth, false).unwrap().0;
    let keep =
        |version: &Version| cache.keep(&folder, &path, Filter::Smooth, version, &picture(90));
    for wrong in [f64::NAN, f64::INFINITY, -0.4] {
        assert!(keep(&of(Size {
            depth: wrong,
            ..size
        })));
        assert_eq!(find().size, None, "{wrong}");
        // It gets a right one, without the picture.
        assert!(cache.keep_measures(&folder, &path, Filter::Smooth, &of(size)));
        assert_eq!(find().size, Some(size), "{wrong}");
    }

    // A file from before sizes were kept is one without its end.
    let file = cache.file(&folder, &path, Filter::Smooth);
    let bytes = fs::read(&file).unwrap();
    assert!(keep(&old));
    let before = fs::read(&file).unwrap();
    assert_eq!(before, signed(&bytes[..bytes.len() - 24]));
    assert_eq!(find().size, None);

    // One that another window made of another version keeps what it says.
    let other = Version {
        model: Stamp { size: 1, date: 1 },
        ..of(size)
    };
    assert!(cache.keep_measures(&folder, &path, Filter::Smooth, &other));
    assert_eq!(fs::read(&file).unwrap(), before);
    // Nor is one made of nothing.
    fs::remove_file(&file).unwrap();
    assert!(cache.keep_measures(&folder, &path, Filter::Smooth, &of(size)));
    assert!(!file.exists());
}

fn wheel() -> Placed {
    Placed {
        path: Some("parts/wheel.kasset".into()),
        name: "wheel".to_owned(),
        times: 4,
    }
}

#[test]
fn what_a_model_places_is_kept_with_its_picture() {
    let bench = Bench::new();
    let folder = bench.folder();
    let path = bench.write("trolley.kasset", b"return ka.model({})");
    let handle = Placed {
        path: None,
        name: "trolley:3".to_owned(),
        times: 1,
    };
    let placed = Placing {
        placed: Arc::from([wheel(), handle]),
        kind: None,
        standalone: false,
    };
    let with = |placed: Option<Placing>| Version {
        placed,
        ..version(&folder, &path)
    };
    let cache = &bench.cache;
    let keep =
        |version: &Version| cache.keep(&folder, &path, Filter::Smooth, version, &picture(90));
    let find = || {
        cache
            .find(&folder, &path, Filter::Smooth, false)
            .map(|(version, _)| version)
    };

    assert!(keep(&with(Some(placed.clone()))));
    assert_eq!(find().unwrap().placed, Some(placed.clone()));
    // The command line reads it without the picture, whichever way the textures look.
    assert_eq!(cache.placed(&folder, &path), Some(placed.clone()));
    let file = cache.file(&folder, &path, Filter::Smooth);
    fs::rename(&file, cache.file(&folder, &path, Filter::Sharp)).unwrap();
    assert_eq!(cache.placed(&folder, &path), Some(placed.clone()));
    fs::remove_file(cache.file(&folder, &path, Filter::Sharp)).unwrap();

    // One that places nothing says it, and one from before says nothing: it is not known.
    assert!(keep(&with(Some(Placing::nothing()))));
    assert_eq!(cache.placed(&folder, &path), Some(Placing::nothing()));
    assert!(keep(&with(None)));
    assert!(find().is_some_and(|version| version.placed.is_none()));
    assert_eq!(cache.placed(&folder, &path), None);
    // It is given what it places once it is read again, and the picture stays.
    assert!(cache.keep_measures(&folder, &path, Filter::Smooth, &with(Some(placed.clone()))));
    assert_eq!(cache.placed(&folder, &path), Some(placed.clone()));

    // One that shows nothing places nothing, and one that cannot be read may place something.
    let unshown = |reason| {
        let unshown = Thumbnail::unshown(reason, "a sentence");
        let version = with(Some(Placing::nothing()));
        assert!(cache.keep(&folder, &path, Filter::Smooth, &version, &unshown));
        cache.placed(&folder, &path)
    };
    assert_eq!(unshown(Reason::NothingShown), Some(Placing::nothing()));
    assert_eq!(unshown(Reason::Unreadable), None);
    assert!(keep(&with(Some(placed.clone()))));

    // A model that changed is not known any more.
    bench.write("trolley.kasset", b"return ka.model({ version = 1 })");
    assert_eq!(cache.placed(&bench.folder(), &path), None);
}

#[test]
fn what_a_script_says_it_is_is_kept_with_its_picture() {
    let bench = Bench::new();
    let folder = bench.folder();
    let path = bench.write("trolley.kasset", b"return ka.model({})");
    let cache = &bench.cache;
    for kind in [None, Some(ModelKind::Asset), Some(ModelKind::Assembly)] {
        for standalone in [false, true] {
            let placing = Placing {
                placed: Arc::from([wheel()]),
                kind,
                standalone,
            };
            let version = Version {
                placed: Some(placing.clone()),
                ..version(&folder, &path)
            };
            assert!(cache.keep(&folder, &path, Filter::Smooth, &version, &picture(90)));
            assert_eq!(cache.placed(&folder, &path), Some(placing));
        }
    }

    // One kept before it was said is not known, and is read again: what it places with it.
    let version = Version {
        placed: Some(Placing {
            placed: Arc::from([wheel()]),
            kind: Some(ModelKind::Assembly),
            standalone: true,
        }),
        ..version(&folder, &path)
    };
    let bytes = cache
        .written(&folder, &path, &version, &picture(90))
        .unwrap();
    let file = cache.file(&folder, &path, Filter::Smooth);
    let find = || cache.find(&folder, &path, Filter::Smooth, false);
    // Before whether it is of use alone was kept, then before what it says it is.
    for missing in [1, 2] {
        fs::write(&file, signed(&bytes[..bytes.len() - missing])).unwrap();
        let found = find();
        assert!(
            found.is_some_and(|(version, _)| version.placed.is_none()),
            "without its last {missing}"
        );
        assert_eq!(cache.placed(&folder, &path), None);
    }

    // What is neither yes nor no is not what was written.
    let mut wrong = bytes;
    *wrong.last_mut().unwrap() = 2;
    fs::write(&file, signed(&wrong)).unwrap();
    assert!(find().is_none());
    assert_eq!(cache.placed(&folder, &path), None);
}

#[test]
fn a_placed_model_outside_the_folder_is_refused() {
    let bench = Bench::new();
    let folder = bench.folder();
    let path = bench.write("trolley.kasset", b"return ka.model({})");
    for outside in ["../models/table.kasset", "/dev/null"] {
        let placed = Placed {
            path: Some(outside.into()),
            ..wheel()
        };
        let version = Version {
            placed: Some(Placing {
                placed: Arc::from([placed]),
                kind: None,
                standalone: false,
            }),
            ..version(&folder, &path)
        };
        let bytes = bench.cache.written(&folder, &path, &version, &picture(90));
        let file = bench.cache.file(&folder, &path, Filter::Smooth);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes.unwrap()).unwrap();
        let found = bench.cache.find(&folder, &path, Filter::Smooth, false);
        assert!(found.is_none(), "{outside}");
        assert_eq!(bench.cache.placed(&folder, &path), None, "{outside}");
    }
}

/// The names of those kept before there was a choice: after the update, none is made again.
#[test]
fn a_smooth_picture_keeps_its_name() {
    let home = tempfile::tempdir().unwrap();
    let cache = Cache::new(home.path().join("cache"), 1 << 40, SystemTime::now);
    let folder = Folder::open(home.path()).unwrap();
    let path = folder.root().join("chair.glb");
    let mut hash = Fnv::new();
    hash.add(folder.root().as_os_str().as_bytes());
    hash.add(&[0]);
    hash.add(path.as_os_str().as_bytes());
    let name = |textures| cache.file(&folder, &path, textures);
    let kept = home.path().join(format!("cache/{VERSION}/{:032x}", hash.0));
    assert_eq!(name(Filter::Smooth), kept);
    assert_ne!(name(Filter::Sharp), kept);
}

/// Whatever the file holds, it is refused or right, and nothing panics.
#[test]
fn a_file_that_is_not_what_was_written_is_not_there() {
    let bench = Bench::new();
    let folder = bench.folder();
    let path = bench.write("chair.glb", b"not a model");
    let other = bench.write("table.glb", b"not a model");
    let version = version(&folder, &path);
    let write =
        |bytes: &[u8]| fs::write(bench.cache.file(&folder, &path, Filter::Smooth), bytes).unwrap();
    let is_there = || {
        bench
            .cache
            .find(&folder, &path, Filter::Smooth, true)
            .is_some()
    };
    let of = |path: &Path, version: &Version, thumbnail: &Thumbnail| {
        let written = bench.cache.written(&folder, path, version, thumbnail);
        written.unwrap()
    };
    let unshown = Thumbnail::unshown(Reason::NothingShown, "nothing is shown");
    assert!(
        bench
            .cache
            .keep(&folder, &path, Filter::Smooth, &version, &unshown)
    );
    let whole = of(&path, &version, &unshown);
    write(&whole);
    assert!(is_there());

    for length in 0..whole.len() {
        write(&whole[..length]);
        assert!(!is_there(), "cut at {length}");
    }
    for at in 0..whole.len() {
        let mut bytes = whole.clone();
        bytes[at] ^= 0x10;
        write(&bytes);
        assert!(!is_there(), "damaged at {at}");
        // The same, by someone who knows how damages are seen.
        write(&signed(&bytes));
        is_there();
        for (at, byte) in bytes[at..].iter_mut().take(4).enumerate() {
            *byte = if at == 3 { 0x7f } else { 0xff };
        }
        write(&signed(&bytes));
        is_there();
    }

    // The file of another model, a picture of another size, and one that is no picture.
    write(&of(&other, &version, &unshown));
    assert!(!is_there());
    let small = Picture {
        width: 8,
        height: 8,
        rgba: vec![9; 256],
    };
    write(&of(&path, &version, &Thumbnail::Picture(Arc::new(small))));
    assert!(!is_there());
    let mut bytes = of(&path, &version, &picture(9));
    let end = bytes.len();
    bytes[end - 400..].fill(0xff);
    write(&signed(&bytes));
    is_there();

    // It says to look outside the folder.
    for outside in ["../models/table.glb", "/dev/null"] {
        let version = Version {
            model: version.model,
            files: vec![(outside.into(), Stamp::of(&other))],
            missing: Vec::new(),
            names: Vec::new(),
            pictures: version.pictures,
            size: None,
            placed: None,
        };
        write(&of(&path, &version, &unshown));
        assert!(!is_there(), "{outside}");
    }

    // Something that would never answer, and a file without end.
    let file = bench.cache.file(&folder, &path, Filter::Smooth);
    fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink("/dev/zero", &file).unwrap();
    assert!(!is_there());
    fs::remove_file(&file).unwrap();
    File::create(&file).unwrap().set_len(LARGEST + 1).unwrap();
    assert!(!is_there());
}

/// The same bytes, with the number that says they are whole.
fn signed(bytes: &[u8]) -> Vec<u8> {
    let start = MAGIC.len() + 16;
    let Some(rest) = bytes.get(start..) else {
        return bytes.to_vec();
    };
    [&MAGIC[..], &Fnv::of(rest).to_le_bytes(), rest].concat()
}

#[test]
fn the_folder_is_in_the_cache_of_the_user() {
    let os = OsStr::new;
    let folder = |folder: &str| Some(Path::new(folder).join("kassets/thumbnails"));
    assert_eq!(Cache::folder(Some(os("/c")), Some(os("/h"))), folder("/c"));
    assert_eq!(Cache::folder(None, Some(os("/h"))), folder("/h/.cache"));
    assert_eq!(
        Cache::folder(Some(os("rel")), Some(os("/h"))),
        folder("/h/.cache")
    );
    assert_eq!(Cache::folder(None, None), None);
}

#[test]
fn a_model_that_loses_a_picture_to_another_one_is_drawn_again() {
    let bench = Bench::new();
    bench.write("other/wood_normal.png", b"wood");
    let path = bench.write("chairs/chair.glb", b"not a model");
    let sources = Sources {
        names: vec!["wood".to_owned()],
        ..Sources::default()
    };
    let folder = bench.folder();
    let version = Version::new(&folder, &path, Stamp::of(&path), sources, later());
    assert!(
        bench
            .cache
            .keep(&folder, &path, Filter::Smooth, &version, &picture(120))
    );
    let is_there = || {
        bench
            .cache
            .find(&bench.folder(), &path, Filter::Smooth, true)
            .is_some()
    };
    assert!(is_there());
    // The picture is kept with a model now.
    bench.write("other/lamp.glb", b"not a model");
    assert!(!is_there());
}

/// Prints what finding the pictures again costs at the start of a window. It fails for no time.
#[test]
fn how_long_the_pictures_of_a_folder_take_to_find_again() {
    const MODELS: usize = 200;
    let bench = Bench::new();
    let folder = bench.folder();
    let files: Vec<_> = (0..4)
        .map(|index| bench.write(&format!("wood_{index}.png"), b"wood"))
        .collect();
    let thumbnail = picture(120);
    let models: Vec<_> = (0..MODELS)
        .map(|index| bench.write(&format!("{index}/chair.glb"), b"not a model"))
        .collect();
    let start = Instant::now();
    for path in &models {
        let sources = Sources {
            files: files.clone(),
            missing: Vec::new(),
            names: vec!["wood".to_owned()],
            ..Sources::default()
        };
        let version = Version::new(&folder, path, Stamp::of(path), sources, later());
        assert!(
            bench
                .cache
                .keep(&folder, path, Filter::Smooth, &version, &thumbnail)
        );
    }
    println!("{MODELS} pictures of a grey kept in {:?}", start.elapsed());
    let folder = bench.folder();
    for shown in [false, true] {
        let start = Instant::now();
        for path in &models {
            assert!(
                bench
                    .cache
                    .find(&folder, path, Filter::Smooth, shown)
                    .is_some()
            );
        }
        let what = if shown { "and decoded" } else { "alone" };
        println!("{MODELS} found again {what} in {:?}", start.elapsed());
    }
}
