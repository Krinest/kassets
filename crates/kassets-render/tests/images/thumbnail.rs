//! The thumbnail of the demo chair, made as a window has it made.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use kassets_core::made_of::ModelKind;
use kassets_core::trust::{Answer, Trust};
use kassets_core::{Folder, Limits, facts, project, read_model};
use kassets_render::thumbnails::{HEIGHT, VERSION, WIDTH};
use kassets_render::{Picture, Scripts, Shadows, Thumbnail, Thumbnails};

use crate::compare::Difference;
use crate::gpu;
use crate::model::{chair, draw, three_quarters};

/// Of the slowest machine: the first picture of a device takes some ten seconds on CI.
const TOO_LONG: Duration = Duration::from_secs(300);

/// A window that has the chair in sight, and no device yet.
struct Window {
    thumbnails: Thumbnails,
    woken: Receiver<()>,
    chair: PathBuf,
}

impl Window {
    fn new(cache: &Path) -> Self {
        Self::on(&demo(), cache)
    }

    fn on(folder: &Path, cache: &Path) -> Self {
        Self::of(folder, "chair.glb", cache, Scripts::default())
    }

    fn of(folder: &Path, model: &str, cache: &Path, scripts: Scripts) -> Self {
        let folder = Folder::open(folder).unwrap();
        let chair = folder.root().join(model);
        let (wake, woken) = mpsc::channel();
        let wake = move || {
            let _ = wake.send(());
        };
        let cache = Some(cache.to_owned());
        let thumbnails = Thumbnails::with_scripts(cache, Limits::default(), scripts, wake);
        let thumbnails = thumbnails.unwrap();
        thumbnails.open(&folder);
        thumbnails.in_sight(std::slice::from_ref(&chair));
        Self {
            thumbnails,
            woken,
            chair,
        }
    }

    fn picture(&self) -> Picture {
        loop {
            self.woken.recv_timeout(TOO_LONG).expect("no thumbnail");
            match self.thumbnails.get(&self.chair) {
                Some(Thumbnail::Picture(picture)) => return (*picture).clone(),
                Some(Thumbnail::Unshown { what, .. }) => panic!("it is not shown: {what}"),
                // It only begins.
                None => {}
            }
        }
    }

    /// The width, the depth and the height that are given for the chair.
    fn size(&self) -> [f64; 3] {
        let size = self.thumbnails.size(&self.chair).unwrap();
        [size.width, size.depth, size.height]
    }
}

fn demo() -> PathBuf {
    Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/demo")
}

/// The only file of the cache.
fn kept(cache: &Path) -> Vec<u8> {
    let files = fs::read_dir(cache.join(VERSION.to_string())).unwrap();
    let files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    assert_eq!(files.len(), 1);
    fs::read(&files[0]).unwrap()
}

/// The width, the depth and the height that end a kept file, in metres, before how many models it
/// places, what it says it is and whether it is of use alone: none, nothing and no, for a file.
fn kept_size(file: &[u8]) -> [f64; 3] {
    let (file, placed) = file.split_at(file.len() - 6);
    assert_eq!(placed, [0; 6], "a file places nothing, and says nothing");
    let sides = file[file.len() - 24..].as_chunks::<8>().0;
    [0, 1, 2].map(|side| f64::from_le_bytes(sides[side]))
}

/// What the file of the chair says, read apart.
fn said_size(folder: &Path) -> [f64; 3] {
    let folder = Folder::open(folder).unwrap();
    let chair = folder.root().join("chair.glb");
    let reading = read_model(&folder, &chair, &Limits::default()).unwrap();
    let size = facts::size(reading.model.bounds().unwrap().size());
    [size.width, size.depth, size.height]
}

#[test]
fn a_thumbnail_is_the_usual_picture_and_is_found_again_without_a_device() {
    let home = tempfile::tempdir().unwrap();
    let gpu = gpu();
    let window = Window::new(home.path());
    let start = Instant::now();
    window
        .thumbnails
        .draw_with(Some((&gpu.device, &gpu.queue, Shadows::EXACT)));
    let made = window.picture();
    println!("the first thumbnail is there after {:?}", start.elapsed());
    drop(window);

    let prepared = chair();
    let usual = draw(&prepared, &three_quarters(prepared.bounds, WIDTH, HEIGHT));
    let difference = Difference::between(&usual, &made).unwrap();
    println!("against the usual picture: {difference}");
    assert!(difference.is_tolerated(), "{difference}");

    let kept = home.path().join(VERSION.to_string());
    let files: Vec<_> = fs::read_dir(kept).unwrap().map(Result::unwrap).collect();
    assert_eq!(files.len(), 1);
    println!("it takes {} bytes", files[0].metadata().unwrap().len());

    let start = Instant::now();
    let found = Window::new(home.path()).picture();
    println!("it is found again in {:?}", start.elapsed());
    let moved = usual.rgba.iter().zip(&found.rgba);
    let moved: u64 = moved.map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
    let moved = moved as f64 / usual.rgba.len() as f64;
    println!("a channel moved by {moved:.2} once kept");
    assert!(moved < 2.0, "{moved}");
}

#[test]
fn a_thumbnail_wears_the_variant_that_is_placed() {
    let gpu = gpu();
    let picture = |tint: &str, placed: &str| {
        let home = tempfile::tempdir().unwrap();
        let [shop, cache, state] = ["shop", "cache", "state"].map(|name| home.path().join(name));
        fs::create_dir_all(shop.join("kassets/variants")).unwrap();
        let write = |name: &str, text: &str| fs::write(shop.join(name), text).unwrap();
        write(
            "box.kasset",
            &format!(
                "local paint = ka.material('paint', {{ tint = '{tint}' }})
                return ka.model({{ version = 1, make = function()
                    return ka.part('box', {{ ka.box(1, 1, 1):paint(paint) }})
                end }})"
            ),
        );
        write(
            "shelf.kasset",
            &format!(
                "local box = require('./box.kasset')
                return ka.model({{ version = 1, make = function()
                    return ka.part('shelf', {{ box:make({{}}, {{ {placed} }}) }})
                end }})"
            ),
        );
        write(
            "kassets/variants/red.toml",
            "version = 1\nname = \"Red\"\nmodel = \"box.kasset\"\n
[[change]]\non = { object = \"box\" }\ntint = \"#c01010\"\n",
        );
        let trust = Trust::of(Some(state.as_os_str()), Some(home.path().as_os_str())).unwrap();
        let Answer::Not(question) = trust.ask(&Folder::open(&shop).unwrap()) else {
            panic!("it is not asked");
        };
        trust.trust(&question).unwrap();
        let window = Window::of(&shop, "shelf.kasset", &cache, Scripts::new(Some(trust)));
        window
            .thumbnails
            .draw_with(Some((&gpu.device, &gpu.queue, Shadows::EXACT)));
        window.picture()
    };
    let worn = picture("#808080", "variant = 'red'");
    let painted = picture("#c01010", "");
    let difference = Difference::between(&painted, &worn).unwrap();
    assert!(difference.is_tolerated(), "{difference}");
    let plain = picture("#808080", "");
    assert!(!Difference::between(&plain, &worn).unwrap().is_tolerated());
}

#[test]
fn what_a_script_says_of_itself_is_known_without_running_it_again() {
    let home = tempfile::tempdir().unwrap();
    let [shop, cache, state] = ["shop", "cache", "state"].map(|name| home.path().join(name));
    fs::create_dir(&shop).unwrap();
    fs::write(
        shop.join("chair.kasset"),
        "return ka.model({ version = 1, kind = 'asset', standalone = true, make = function()
            return ka.part('chair', { ka.box(1, 1, 1) })
        end })",
    )
    .unwrap();
    let trust = Trust::of(Some(state.as_os_str()), Some(home.path().as_os_str())).unwrap();
    let Answer::Not(question) = trust.ask(&Folder::open(&shop).unwrap()) else {
        panic!("it is not asked");
    };
    trust.trust(&question).unwrap();
    let said = |window: &Window| {
        window.picture();
        let placed = window.thumbnails.placed(&mut None).unwrap();
        let chair = &placed[&window.chair];
        (chair.kind, chair.standalone)
    };
    let gpu = gpu();
    let window = Window::of(&shop, "chair.kasset", &cache, Scripts::new(Some(trust)));
    window
        .thumbnails
        .draw_with(Some((&gpu.device, &gpu.queue, Shadows::EXACT)));
    assert_eq!(said(&window), (Some(ModelKind::Asset), true));
    drop(window);

    // Without a device nor the right to run a script, it can only be what was kept.
    let window = Window::of(&shop, "chair.kasset", &cache, Scripts::default());
    assert_eq!(said(&window), (Some(ModelKind::Asset), true));
}

#[test]
fn the_size_of_the_file_is_kept_with_its_picture() {
    let home = tempfile::tempdir().unwrap();
    let gpu = gpu();
    let window = Window::new(home.path());
    window
        .thumbnails
        .draw_with(Some((&gpu.device, &gpu.queue, Shadows::EXACT)));
    window.picture();
    drop(window);
    assert_eq!(kept_size(&kept(home.path())), said_size(&demo()));

    // It is given with the picture, by the next window too.
    let window = Window::new(home.path());
    window.picture();
    assert_eq!(window.size(), said_size(&demo()));
}

#[test]
fn a_correction_does_not_make_a_picture_again() {
    let home = tempfile::tempdir().unwrap();
    let [shop, cache] = ["shop", "cache"].map(|name| home.path().join(name));
    fs::create_dir(&shop).unwrap();
    fs::copy(demo().join("chair.glb"), shop.join("chair.glb")).unwrap();
    let gpu = gpu();
    let window = Window::on(&shop, &cache);
    window
        .thumbnails
        .draw_with(Some((&gpu.device, &gpu.queue, Shadows::EXACT)));
    window.picture();
    drop(window);
    let made = kept(&cache);

    let folder = Folder::open(&shop).unwrap();
    let change = BTreeMap::from([("chair.glb".to_owned(), Some(100.0))]);
    project::correct(&folder, &change).unwrap();
    // Without a device, it can only be the one that is kept.
    let window = Window::on(&shop, &cache);
    window.picture();
    let correction = project::size_of(&folder, &window.chair).unwrap();
    assert_eq!(correction.unwrap().factor, 100.0);
    assert_eq!(window.size(), said_size(&shop));
    drop(window);
    assert!(kept(&cache) == made, "it was written again");
    // Never the corrected one.
    assert_eq!(kept_size(&made), said_size(&shop));
}

#[test]
fn a_thumbnail_waits_for_the_device_that_replaces_a_lost_one() {
    let home = tempfile::tempdir().unwrap();
    let window = Window::new(home.path());
    let lost = gpu();
    lost.device.destroy();
    window
        .thumbnails
        .draw_with(Some((&lost.device, &lost.queue, Shadows::EXACT)));
    let end = Instant::now() + Duration::from_secs(5);
    let left = || end.saturating_duration_since(Instant::now());
    while window.woken.recv_timeout(left()).is_ok() {
        let early = window.thumbnails.get(&window.chair);
        assert_eq!(early, None, "it was drawn, or given up");
    }
    window.thumbnails.draw_with(None);
    let new = gpu();
    window
        .thumbnails
        .draw_with(Some((&new.device, &new.queue, Shadows::EXACT)));
    window.picture();
}

/// The thumbnails kept by the users are only made again when their version changes. When this fails,
/// a kept picture was replaced: raise `VERSION`, and write both here.
#[test]
fn a_new_look_has_a_new_version() {
    const LOOK: (u32, u64) = (4, 0x3c0e706416a1b87b);
    let kept = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("tests/images/kept");
    let files = ["chair.png", "materials.png"].map(|file| fs::read(kept.join(file)).unwrap());
    let hash = files
        .iter()
        .flatten()
        .fold(0xcbf2_9ce4_8422_2325, |hash: u64, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    assert!(
        (VERSION, hash) == LOOK,
        "it is now ({VERSION}, {hash:#018x})"
    );
}
