//! The variants are renamed, duplicated and deleted from the list over the view and from the library,
//! which shows them by model. All is done by the keys and by the pointer, and read again on the disk.

use kassets_core::changes::{Changes, Said, Setting, Settings, Share, Target};
use kassets_core::variants::{Variant, Variants};

use super::column::model;
use super::keeping::{path_of, row_of, the_only, variants};
use super::kept::{BACK, SEAT, chair, on_disk};
use super::*;

/// The field over the view.
const NAMING: &str = "variant-naming-rename";

/// Keeps a variant away from the window, as the command line does.
fn keep(file: &Path, name: &str, share: f32) -> Variant {
    let folder = Folder::open(file.parent().unwrap()).unwrap();
    let mut changes = Changes::default();
    let metal = Setting::Metallic(Said::To(Share::new(share).unwrap()));
    let seat = Target::Object(SEAT.to_owned());
    changes.put(seat, Settings::default().with(metal));
    let variants = Variants::of(&folder).unwrap();
    variants
        .keep(&fs::canonicalize(file).unwrap(), name, &changes)
        .unwrap()
}

/// The variants of one model of the folder, by name.
pub(super) fn those_of(file: &Path) -> Vec<Variant> {
    let model = fs::canonicalize(file).unwrap();
    let mut all = variants(file);
    all.retain(|it| it.model == model);
    all
}

/// The element of a variant in the library.
pub(super) fn tile(file: &Path, variant: &Variant) -> String {
    format!("{}#{}", element(file), variant.file)
}

fn element(file: &Path) -> String {
    model(&fs::canonicalize(file).unwrap())
}

/// Three models, the first two with variants, and a window on them.
pub(super) fn seats(cx: &mut TestAppContext) -> (Bench, [PathBuf; 3]) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("opened");
    fs::create_dir_all(&folder).unwrap();
    let files = ["armchair", "bench", "stool"].map(|name| folder.join(format!("{name}.glb")));
    for file in &files {
        fs::copy(demo().join("chair.glb"), file).unwrap();
    }
    keep(&files[0], "Red", 0.75);
    keep(&files[0], "Blue 10", 0.5);
    keep(&files[0], "Blue 2", 0.25);
    keep(&files[1], "Blue", 1.0);
    (Bench::starts(home, &folder, cx), files)
}

impl Bench {
    /// The `Undo` of the last message that has one.
    pub(super) fn undoes(&mut self) {
        let mut all = (1..64).rev().map(|number| format!("toast-{number}-action"));
        let last = all.find(|id| self.sees(id));
        self.click(&last.expect("nothing offers to undo"));
    }

    fn metal(&self) -> Option<f32> {
        let tried = self.tried();
        let mut all = tried.iter();
        all.find_map(|(_, settings)| settings.metallic?.value().map(Share::get))
    }
}

#[gpui_kit::test]
fn a_variant_is_renamed_in_place(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.press("p");
    bench.tries(SEAT, 0.5);
    bench.keeps("part-keep", "Blue");
    bench.wears(None);
    bench.tries(BACK, 0.25);
    bench.keeps("part-keep", "Red");
    let red = variants(&file).remove(1);
    let path = path_of(&file, &red);
    let text = fs::read_to_string(&path).unwrap();

    // From the list over the view, by the key: its name is all selected.
    bench.click("variant-pill");
    bench.press("f2");
    assert!(bench.sees(NAMING), "no name is asked");
    bench.write("blue");
    bench.press("enter");
    // Nobody would tell these two apart.
    assert!(bench.sees(NAMING) && bench.sees("variant-naming-rename-refused"));
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    bench.press("escape");
    assert!(!bench.sees(NAMING));
    assert_eq!(bench.worn(), "Variant: Red");

    bench.click("variant-pill");
    bench.press("f2");
    bench.write("Green");
    bench.press("enter");
    assert!(!bench.sees(NAMING));
    let green = variants(&file).remove(1);
    assert_eq!((green.name.as_str(), &green.file), ("Green", &red.file));
    assert_eq!(green.changes, red.changes);
    assert_eq!(bench.worn(), "Variant: Green");
    assert!(bench.toasts().contains(&"Red is now Green".to_owned()));

    // It goes back to the byte.
    bench.press("ctrl-z");
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    assert_eq!(bench.worn(), "Variant: Red");

    // In the library, by its menu: the name is typed in its row.
    bench.click("column-variants");
    let row = tile(&file, &red);
    bench.right_click(&row);
    bench.click("of-variant-rename");
    assert!(bench.sees(&format!("{row}-naming-rename")));
    bench.write("Dark");
    bench.press("enter");
    assert_eq!(variants(&file)[1].name, "Dark");
    assert_eq!(bench.names(), ["Blue", "Dark"]);
    assert_eq!(bench.worn(), "Variant: Dark");
}

#[gpui_kit::test]
fn a_variant_is_duplicated(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.press("p");
    bench.tries(SEAT, 0.5);
    bench.keeps("part-keep", "Blue");
    let blue = the_only(&file);
    // The copy is of what is kept: what is tried stays where it is.
    bench.tries(BACK, 0.25);
    let tried = bench.tried();
    bench.click("variant-pill");
    bench.right_click(&row_of(Some(&blue)));
    bench.click("of-variant-copy");
    bench.press("escape");
    let all = variants(&file);
    let [first, second] = &all[..] else {
        panic!("{all:?}");
    };
    assert_eq!((&first.file, &first.changes), (&blue.file, &blue.changes));
    assert_eq!(second.name, "Blue 2");
    assert_eq!(second.changes, blue.changes);
    assert_eq!(bench.worn(), "Variant: Blue 2");
    assert_eq!(bench.tried(), blue.changes);
    let said = format!("Blue 2 kept | kassets/variants/{}.toml", second.file);
    assert!(bench.toasts().contains(&said), "{:?}", bench.toasts());

    // What is tried on the copy since is not lost.
    bench.tries(BACK, 0.75);
    let since = bench.tried();
    bench.undoes();
    assert_eq!(variants(&file).len(), 2);
    assert_eq!(bench.tried(), since);

    // The next one has the next number, by the key.
    bench.click("variant-pill");
    bench.press("ctrl-d");
    bench.press("escape");
    assert_eq!(bench.worn(), "Variant: Blue 3");
    bench.press("ctrl-z");
    assert_eq!(variants(&file).len(), 2);
    assert_eq!(bench.worn(), "Variant: Blue 2, changed");
    bench.wears(Some(&blue));
    assert_eq!(bench.tried(), tried);
}

#[gpui_kit::test]
fn a_deleted_variant_comes_back(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.press("p");
    bench.tries(SEAT, 0.5);
    bench.keeps("part-keep", "Blue");
    let blue = the_only(&file);
    let path = path_of(&file, &blue);
    let text = fs::read(&path).unwrap();
    bench.tries(BACK, 0.25);
    let tried = bench.tried();

    for by in ["ctrl-z", "toast"] {
        bench.click("variant-pill");
        bench.press("delete");
        assert!(!path.exists());
        // It was the only one: there is no list any more.
        assert!(!bench.sees("variant-pill"));
        assert!(bench.tried().is_empty() && !bench.is_dotted(&file));
        assert!(bench.toasts().contains(&"Blue deleted".to_owned()));
        bench.variants_changed();
        let away = "Blue is not there any more".to_owned();
        assert!(!bench.toasts().iter().any(|said| said.starts_with(&away)));

        match by {
            "toast" => bench.undoes(),
            key => bench.press(key),
        }
        assert_eq!(fs::read(&path).unwrap(), text);
        assert_eq!(bench.worn(), "Variant: Blue, changed");
        assert_eq!(bench.tried(), tried);
        assert!(bench.is_dotted(&file));
    }
    bench.rest();
    // What was tried has its steps still, and is on the disk.
    assert!(on_disk(&bench.home, &file).is_empty());
    bench.press("ctrl-z");
    assert_eq!(bench.tried(), blue.changes);
    bench.press("ctrl-shift-z");

    // One that something else has changed since is not deleted blindly.
    let other = fs::read_to_string(&path).unwrap() + "# Somebody else.\n";
    fs::write(&path, &other).unwrap();
    bench.click("variant-pill");
    bench.press("delete");
    assert_eq!(fs::read_to_string(&path).unwrap(), other);
    let said = "Blue was not deleted | Something else has changed it since.".to_owned();
    assert!(bench.toasts().contains(&said), "{:?}", bench.toasts());
    assert_eq!(bench.tried(), tried);
}

#[gpui_kit::test]
fn the_library_shows_the_variants_by_model(cx: &mut TestAppContext) {
    let (mut bench, files) = seats(cx);
    // They are not unfolded among the models.
    assert_eq!(bench.names(), ["armchair", "bench", "stool"]);
    bench.click("column-variants");
    let all = ["Blue 2", "Blue 10", "Red", "Blue"];
    assert_eq!(bench.names(), all);
    assert_eq!(bench.count(), "4");
    let groups = bench.read(|library| library.rows.groups().to_vec());
    let sizes: Vec<usize> = groups.iter().map(|(_, count)| *count).collect();
    assert_eq!(sizes, [3, 1]);

    // One that is chosen is seen on its model.
    let blue = those_of(&files[1]).remove(0);
    bench.click(&tile(&files[1], &blue));
    bench.waits_for("bench");
    assert_eq!(bench.worn(), "Variant: Blue");
    assert_eq!(bench.metal(), Some(1.0));
    let red = those_of(&files[0]).remove(2);
    bench.click(&tile(&files[0], &red));
    bench.waits_for("armchair");
    assert_eq!(bench.worn(), "Variant: Red");
    // From one to another of the same model, by the keys too.
    bench.press("up");
    assert_eq!(bench.worn(), "Variant: Blue 10");
    assert_eq!(bench.metal(), Some(0.5));
    // What is worn from the list over the view is the one that is chosen here.
    bench.wears(Some(&red));
    let on = bench.read(|library| library.rows.chosen().and_then(|it| it.variant.clone()));
    assert_eq!(on.as_deref(), Some(&*red.file));

    // The grid has them too.
    bench.press("g");
    assert_eq!(bench.names(), all);
    assert!(bench.sees(&tile(&files[0], &red)));
    bench.press("g");

    // Back among the models, the one that wears it is chosen, and wears it still.
    bench.click("column-all");
    let on = bench.read(|library| library.rows.chosen().cloned());
    assert_eq!(on.map(|it| it.variant), Some(None));
    assert!(bench.read(|library| library.rows.chosen_index()).is_some());
    assert_eq!(bench.worn(), "Variant: Red");
    bench.click("column-variants");

    // The entry goes with the last of them.
    for _ in 0..4 {
        let (path, file) = bench.read(|library| {
            let place = library.rows.get(0).unwrap().place.clone();
            (place.path, place.variant.unwrap())
        });
        bench.click(&format!("{}#{file}", model(&path)));
        bench.press("delete");
        bench.settle();
    }
    assert!(!bench.sees("column-variants"));
    assert_eq!(bench.names(), ["armchair", "bench", "stool"]);
    bench.press("ctrl-z");
    assert!(bench.sees("column-variants"));
    assert_eq!(files.map(|file| those_of(&file).len()), [0, 1, 0]);
}

#[gpui_kit::test]
fn a_variant_is_found_by_its_name(cx: &mut TestAppContext) {
    let (mut bench, files) = seats(cx);
    bench.press("/");
    bench.write("blue");
    // What is typed is the whole of a name, and then as the models are found: by path.
    assert_eq!(bench.names(), ["Blue", "Blue 10", "Blue 2"]);
    assert_eq!(bench.count(), "3");
    // The name of its model alone does not unfold it.
    bench.press("ctrl-a");
    bench.write("armchair");
    assert_eq!(bench.names(), ["armchair"]);
    bench.press("ctrl-a");
    bench.write("bench blue");
    assert_eq!(bench.names(), ["Blue"]);
    // It says which model it is of.
    let blue = those_of(&files[1]).remove(0);
    let said = bench.label(&tile(&files[1], &blue));
    assert_eq!(said, "Blue, variant of bench");
    bench.press("enter");
    bench.waits_for("bench");
    assert_eq!(bench.worn(), "Variant: Blue");
    assert_eq!(bench.tabs(), (vec!["bench".to_owned()], 1));
}

#[gpui_kit::test]
fn a_model_says_how_many_variants_it_has(cx: &mut TestAppContext) {
    let (mut bench, files) = seats(cx);
    for _ in ["list", "grid"] {
        let counts = files.each_ref().map(|file| {
            let id = format!("{}-count", element(file));
            bench.sees(&id).then(|| bench.label(&id))
        });
        let [three, one] = ["3 variants", "1 variant"].map(|it| Some(it.to_owned()));
        assert_eq!(counts, [three, one, None]);
        bench.press("g");
    }
    // It leads to their list.
    bench.click(&format!("{}-count", element(&files[1])));
    bench.waits_for("bench");
    let blue = those_of(&files[1]).remove(0);
    assert!(bench.sees(&row_of(Some(&blue))), "their list is not there");
    // And it follows them.
    bench.press("down");
    bench.press("ctrl-d");
    bench.press("escape");
    assert_eq!(those_of(&files[1]).len(), 2);
    let id = format!("{}-count", element(&files[1]));
    assert_eq!(bench.label(&id), "2 variants");
}

#[gpui_kit::test]
fn a_script_started_among_the_variants_is_seen(cx: &mut TestAppContext) {
    let (mut bench, files) = seats(cx);
    bench.click("column-variants");
    bench.click("new-script");
    // As under `All`.
    assert_eq!(bench.label("new-script-name-hint"), "In opened");
    bench.write("box");
    bench.press("enter");
    let file = files[0].with_file_name("box.luau");
    assert!(file.exists());
    assert_eq!(bench.names(), ["armchair", "bench", "box", "stool"]);
    assert_eq!(bench.chosen(), Some(file.clone()));
    // Its text is in its tab.
    bench.wait_for_the_text();
    bench.click_tab("tabs-library");
    // What is done to a variant and what is started are undone in their order.
    bench.click("column-variants");
    let blue = those_of(&files[1]).remove(0);
    bench.click(&tile(&files[1], &blue));
    bench.waits_for("bench");
    bench.press("delete");
    assert!(those_of(&files[1]).is_empty());
    bench.press("ctrl-z");
    assert_eq!(those_of(&files[1]).len(), 1);
    assert!(file.exists());
    bench.press("ctrl-z");
    assert!(!file.exists());
}
