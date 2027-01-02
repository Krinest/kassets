//! What the window finds again of each folder: a file for each, so that a damaged one loses that
//! folder only. No value of it is an error: one that is absent, of another kind or out of its
//! limits is as if it was never written.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use toml_edit::{Array, ArrayOfTables, Item, Table, TableLike, Value, value};

use crate::scripts::is_luau;
use crate::{is_model, own_file, sizes};

/// How many folders are kept, beside those that have favourites. The ones written the longest ago go
/// first.
const MOST: usize = 100;

/// The most paths of a list, of the favourites or of what is unfolded: more than anyone chooses by
/// hand.
const MOST_PATHS: usize = 100_000;

/// Beside `state.toml`.
const FOLDERS: &str = "folders";

/// The name of the library among the tabs. No model has an empty path.
const LIBRARY: &str = "";

/// The most letters a search is kept with.
const MOST_LETTERS: usize = 1000;

/// No length is larger, in metres or in pixels.
const FAR: f32 = 1e6;

/// What is kept of a folder. The paths go from it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FolderState {
    /// From left to right.
    pub tabs: Vec<Tab>,
    /// The tabs by the last time they were shown, the last one being shown. None is the library.
    pub used: Vec<Option<PathBuf>>,
    /// Where the chosen model of the library is looked at from.
    pub library: Look,
    pub chosen: Option<PathBuf>,
    /// What is looked for.
    pub words: String,
    /// The name of the category that is chosen.
    pub category: Option<String>,
    /// What the list is about when it is no category, by its word. None when it was never chosen.
    pub entry: Option<String>,
    /// The models whose pieces are unfolded under them in the list, there or not.
    pub unfolded: BTreeSet<PathBuf>,
    /// The first model in sight in the list. None at its top.
    pub first: Option<PathBuf>,
    pub list_width: Option<f32>,
    pub grid_width: Option<f32>,
    pub is_grid: bool,
    /// The variant that a model wears, by its file, for the models that wear one.
    pub worn: BTreeMap<PathBuf, String>,
    /// Those whose model is not there too. Only [`keep_favourites`] changes them.
    pub favourites: BTreeSet<PathBuf>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub path: PathBuf,
    pub look: Look,
}

/// Where a model is looked at from. What is None is as when a model is first seen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// The name of a view. None when the camera is held by the hand.
    pub view: Option<String>,
    pub yaw: Option<f32>,
    pub pitch: Option<f32>,
    /// None when the whole model is in the picture.
    pub aim: Option<Aim>,
    pub light: Option<f32>,
    /// It is in the light of the inside, and not in the one that has a direction.
    pub is_inside: bool,
    pub has_sizes: bool,
    pub is_at_eye_level: bool,
    pub eyes: Eyes,
}

/// What a camera held by the hand looks at, and from how far.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    pub target: [f32; 3],
    pub distance: f32,
    /// What was done for the sizes to be seen too: the distance multiplied, and the target moved.
    pub back: Option<(f32, [f32; 3])>,
    /// What the project corrected the size of the model by: these lengths are for it. None when that is
    /// not known.
    pub corrected: Option<f64>,
}

/// Someone who looks at the model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Eyes {
    pub view: Option<String>,
    pub yaw: Option<f32>,
    pub height: Option<f32>,
    pub distance: Option<f32>,
    pub field_of_view: Option<f32>,
}

/// None for a folder that was never kept, or whose path is not UTF-8.
pub fn folder(state: &Path, root: &Path) -> io::Result<Option<FolderState>> {
    let Some((file, name)) = file(state, root) else {
        return Ok(None);
    };
    let document = own_file::read_or_set_aside(&file)?;
    // Another folder may have the same number.
    let is_its = text(document.as_table(), "folder") == Some(name);
    Ok(is_its.then(|| read(&document)))
}

/// The folders that were opened, the last one first: those that are kept, there or not. What is not
/// understood is left out, and left as it is.
pub fn opened(state: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(state.with_file_name(FOLDERS));
    let kept = entries.into_iter().flatten().flatten().filter_map(|entry| {
        let document = own_file::read(&entry.path()).ok()?;
        let written = entry.metadata().and_then(|about| about.modified()).ok()?;
        let name = text(document.as_table(), "folder")?;
        Some((written, PathBuf::from(name)))
    });
    let mut kept: Vec<(SystemTime, PathBuf)> = kept.collect();
    kept.sort();
    kept.into_iter().rev().map(|(_, folder)| folder).collect()
}

/// What the file holds that is not known here is kept as it is, and so are the favourites: another
/// window may have changed them.
pub fn keep_folder(state: &Path, root: &Path, kept: &FolderState) -> io::Result<()> {
    change(state, root, |document| write(document, kept))
}

/// Puts models among the favourites of a folder, or takes them out. The others are those of the file.
pub fn keep_favourites(
    state: &Path,
    root: &Path,
    models: &[PathBuf],
    are_favourites: bool,
) -> io::Result<()> {
    change(state, root, |document| {
        let mut all = paths(document, "favourites");
        for path in models {
            if are_favourites {
                all.insert(path.clone());
            } else {
                all.remove(path);
            }
        }
        put(document, "favourites", array(&all));
    })
}

/// Changes the file of a folder, which is read again first.
fn change(state: &Path, root: &Path, change: impl FnOnce(&mut Table)) -> io::Result<()> {
    let Some((file, name)) = file(state, root) else {
        return Ok(());
    };
    let mut document = own_file::read_or_set_aside(&file)?;
    if text(document.as_table(), "folder") != Some(name) {
        document.clear();
        document.insert("folder", value(name));
    }
    change(document.as_table_mut());
    own_file::write(&document, &file)?;
    forget_the_oldest(&file)
}

/// The file of a folder, and the path of that folder as it is written.
fn file<'a>(state: &Path, root: &'a Path) -> Option<(PathBuf, &'a str)> {
    let name = root.to_str()?;
    let folders = state.parent()?.join(FOLDERS);
    Some((folders.join(own_file::named_after(name)), name))
}

fn forget_the_oldest(written: &Path) -> io::Result<()> {
    let Some(folders) = written.parent() else {
        return Ok(());
    };
    let mut files: Vec<(SystemTime, PathBuf)> = Vec::new();
    for entry in fs::read_dir(folders)? {
        let entry = entry?;
        let path = entry.path();
        // Neither those that were set aside, nor those being written.
        let is_one = path.extension() == Some(OsStr::new("toml"))
            && !entry.file_name().as_encoded_bytes().starts_with(b".");
        if is_one && path != written {
            // Another window may have removed it.
            let written = entry.metadata().and_then(|about| about.modified());
            files.extend(written.ok().map(|written| (written, path)));
        }
    }
    let Some(more) = (files.len() + 1).checked_sub(MOST) else {
        return Ok(());
    };
    files.sort();
    // They were chosen by hand, and are nowhere else.
    let has_none =
        |path: &Path| own_file::read(path).is_ok_and(|it| paths(&it, "favourites").is_empty());
    let files = files.into_iter().filter(|(_, path)| has_none(path));
    for (_, path) in files.take(more) {
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

fn read(document: &Table) -> FolderState {
    let tabs = document.get("tabs").and_then(Item::as_array_of_tables);
    let tabs = tabs.into_iter().flat_map(ArrayOfTables::iter);
    let tabs = tabs.filter_map(|table| {
        Some(Tab {
            path: model(text(table, "path")?)?,
            look: read_look(table),
        })
    });
    let used = document.get("used").and_then(Item::as_array);
    let used = used.into_iter().flat_map(Array::iter);
    let used = used.filter_map(Value::as_str);
    let used = used.filter_map(|name| match name {
        LIBRARY => Some(None),
        name => Some(Some(model(name)?)),
    });
    let library = document.get("library").and_then(Item::as_table_like);
    let line = |key| {
        let is_line = |text: &&str| {
            text.chars().count() <= MOST_LETTERS && !text.chars().any(char::is_control)
        };
        text(document, key).filter(is_line).map(str::to_owned)
    };
    let widths = document.get("widths").and_then(Item::as_table_like);
    let width = |key| number(widths?, key).filter(|width| (1.0..FAR).contains(width));
    FolderState {
        tabs: tabs.collect(),
        used: used.collect(),
        library: library.map(read_look).unwrap_or_default(),
        chosen: text(document, "chosen").and_then(model),
        words: line("words").unwrap_or_default(),
        category: line("category"),
        entry: line("entry"),
        unfolded: paths(document, "unfolded"),
        first: text(document, "first").and_then(model),
        list_width: width("list"),
        grid_width: width("grid"),
        is_grid: widths.is_some_and(|widths| is(widths, "is_grid")),
        worn: read_worn(document),
        favourites: paths(document, "favourites"),
    }
}

/// The variant of each model that wears one. A name that is not a line, or a model that is not below
/// the folder, is left out.
fn read_worn(document: &Table) -> BTreeMap<PathBuf, String> {
    let worn = document.get("worn").and_then(Item::as_table_like);
    let worn = worn.into_iter().flat_map(|worn| worn.iter());
    let is_line = |text: &str| {
        !text.is_empty()
            && text.chars().count() <= MOST_LETTERS
            && !text.chars().any(char::is_control)
    };
    let worn = worn.filter_map(|(name, variant)| {
        let variant = variant.as_str().filter(|variant| is_line(variant))?;
        Some((model(name)?, variant.to_owned()))
    });
    worn.take(MOST_PATHS).collect()
}

fn paths(document: &Table, key: &str) -> BTreeSet<PathBuf> {
    let paths = document.get(key).and_then(Item::as_array);
    let paths = paths.into_iter().flat_map(Array::iter);
    let paths = paths.filter_map(Value::as_str).filter_map(model);
    paths.take(MOST_PATHS).collect()
}

/// None when there is none: nothing is written then.
fn array(paths: &BTreeSet<PathBuf>) -> Option<Value> {
    let paths: Array = paths.iter().filter_map(|path| path.to_str()).collect();
    Some(paths).filter(|all| !all.is_empty()).map(Value::Array)
}

fn read_look(table: &dyn TableLike) -> Look {
    let name = |key| text(table, key).map(str::to_owned);
    let near = |length: &f32| length.abs() <= FAR;
    let length = |key| number(table, key).filter(|length| *length > 0.0 && near(length));
    let place = |key| {
        let numbers = table.get(key)?.as_array()?.iter();
        let numbers: Option<Vec<f32>> = numbers.map(|it| of_value(it).filter(near)).collect();
        <[f32; 3]>::try_from(numbers?).ok()
    };
    let angle = |key| number(table, key).map(|angle| angle % 360.0);
    let corrected = || {
        let factor = table.get("corrected")?.as_float()?;
        sizes::factor(factor).ok()
    };
    let aim = || {
        Some(Aim {
            target: place("target")?,
            distance: length("distance")?,
            back: length("stepped_back").zip(place("moved")),
            corrected: corrected(),
        })
    };
    Look {
        view: name("view"),
        yaw: angle("yaw"),
        pitch: number(table, "pitch").filter(|pitch| pitch.abs() <= 90.0),
        aim: aim(),
        light: angle("light"),
        is_inside: is(table, "inside"),
        has_sizes: is(table, "sizes"),
        is_at_eye_level: is(table, "eye_level"),
        eyes: Eyes {
            view: name("eye_view"),
            yaw: angle("eye_yaw"),
            height: length("eye_height"),
            distance: length("eye_distance"),
            field_of_view: length("eye_field_of_view"),
        },
    }
}

fn write(document: &mut Table, kept: &FolderState) {
    let path = |path: &Option<PathBuf>| path.as_ref()?.to_str().map(Value::from);
    put(document, "chosen", path(&kept.chosen));
    put(document, "first", path(&kept.first));
    let words = Some(kept.words.as_str()).filter(|words| !words.is_empty());
    put(document, "words", words.map(Value::from));
    let category = kept.category.as_deref().map(Value::from);
    put(document, "category", category);
    let entry = kept.entry.as_deref().map(Value::from);
    put(document, "entry", entry);
    put(document, "unfolded", array(&kept.unfolded));
    let used = kept.used.iter().filter_map(|tab| match tab {
        Some(path) => path.to_str(),
        None => Some(LIBRARY),
    });
    put(document, "used", Some(Value::Array(used.collect())));

    let widths = table(document, "widths");
    put(widths, "list", kept.list_width.map(decimal));
    put(widths, "grid", kept.grid_width.map(decimal));
    put(widths, "is_grid", Some(kept.is_grid.into()));
    write_worn(document, &kept.worn);
    write_look(table(document, "library"), &kept.library);

    let before = match document.remove("tabs") {
        Some(Item::ArrayOfTables(before)) => before,
        _ => ArrayOfTables::new(),
    };
    let mut tabs = ArrayOfTables::new();
    for Tab { path, look } in &kept.tabs {
        let Some(path) = path.to_str() else { continue };
        let known = before
            .iter()
            .find(|table| text(*table, "path") == Some(path));
        let mut table = known.cloned().unwrap_or_default();
        put(&mut table, "path", Some(path.into()));
        write_look(&mut table, look);
        // It is written where it is now, not where it was in the file.
        table.set_position(None);
        tabs.push(table);
    }
    if !tabs.is_empty() {
        document.insert("tabs", Item::ArrayOfTables(tabs));
    }
}

/// A table of its own, so that what is not worn any more is not kept.
fn write_worn(document: &mut Table, worn: &BTreeMap<PathBuf, String>) {
    let mut table = Table::new();
    for (model, variant) in worn {
        if let Some(model) = model.to_str() {
            drop(table.insert(model, value(variant.as_str())));
        }
    }
    match table.is_empty() {
        true => drop(document.remove("worn")),
        false => drop(document.insert("worn", Item::Table(table))),
    }
}

fn write_look(table: &mut dyn TableLike, look: &Look) {
    let eyes = &look.eyes;
    let place = |[x, y, z]: [f32; 3]| Value::Array([x, y, z].map(decimal).into_iter().collect());
    let back = look.aim.and_then(|aim| aim.back);
    let is_on = |is: bool| is.then_some(Value::from(true));
    let values = [
        ("view", look.view.as_deref().map(Value::from)),
        ("yaw", look.yaw.map(decimal)),
        ("pitch", look.pitch.map(decimal)),
        ("target", look.aim.map(|aim| place(aim.target))),
        ("distance", look.aim.map(|aim| decimal(aim.distance))),
        ("stepped_back", back.map(|(by, _)| decimal(by))),
        ("moved", back.map(|(_, moved)| place(moved))),
        (
            "corrected",
            look.aim.and_then(|aim| Some(aim.corrected?.into())),
        ),
        ("light", look.light.map(decimal)),
        ("inside", is_on(look.is_inside)),
        ("sizes", is_on(look.has_sizes)),
        ("eye_level", is_on(look.is_at_eye_level)),
        ("eye_view", eyes.view.as_deref().map(Value::from)),
        ("eye_yaw", eyes.yaw.map(decimal)),
        ("eye_height", eyes.height.map(decimal)),
        ("eye_distance", eyes.distance.map(decimal)),
        ("eye_field_of_view", eyes.field_of_view.map(decimal)),
    ];
    for (key, value) in values {
        put(table, key, value);
    }
}

/// A path that stays in the folder it goes from, to a model or to a script. A `.luau` that was a model
/// before 1.4 is understood too: the window opens no tab for it, and leaves it out when it writes its
/// tabs again.
fn model(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    let is_below = path
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    (is_below && (is_model(path) || is_luau(path))).then(|| path.to_owned())
}

/// The table of that name, which takes the place of what is not one.
pub(super) fn table<'a>(document: &'a mut Table, key: &str) -> &'a mut dyn TableLike {
    if !document.get(key).is_some_and(Item::is_table_like) {
        document.insert(key, toml_edit::table());
    }
    let table = document.get_mut(key).and_then(Item::as_table_like_mut);
    table.expect("it was just put there")
}

pub(super) fn put(table: &mut dyn TableLike, key: &str, new: Option<Value>) {
    match new {
        Some(new) => drop(table.insert(key, Item::Value(new))),
        None => drop(table.remove(key)),
    }
}

fn text<'a>(table: &'a dyn TableLike, key: &str) -> Option<&'a str> {
    table.get(key)?.as_str()
}

pub(super) fn is(table: &dyn TableLike, key: &str) -> bool {
    table.get(key).and_then(Item::as_bool) == Some(true)
}

pub(super) fn number(table: &dyn TableLike, key: &str) -> Option<f32> {
    of_value(table.get(key)?.as_value()?)
}

fn of_value(value: &Value) -> Option<f32> {
    let whole = || value.as_integer().map(|whole| whole as f64);
    let number = value.as_float().or_else(whole)? as f32;
    number.is_finite().then_some(number)
}

/// With no more digits than it takes to read the same number again.
pub(super) fn decimal(number: f32) -> Value {
    let short = number.to_string().parse();
    Value::from(short.unwrap_or(f64::from(number)))
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::time::Duration;

    use super::*;

    const ROOT: &str = "/a/folder";

    fn whole() -> FolderState {
        let by_hand = Look {
            yaw: Some(-93.7),
            pitch: Some(12.1),
            aim: Some(Aim {
                target: [0.1, 0.45, -1e-7],
                distance: 1.234_567_9,
                back: Some((1.3, [0.2, 0.0, 0.0])),
                corrected: Some(0.885),
            }),
            light: Some(75.0),
            is_inside: true,
            has_sizes: true,
            is_at_eye_level: true,
            eyes: Eyes {
                view: Some("back".into()),
                yaw: Some(180.0),
                height: Some(1.7),
                distance: Some(4.2),
                field_of_view: Some(47.0),
            },
            ..Look::default()
        };
        let named = Look {
            view: Some("left".into()),
            light: Some(-30.0),
            ..Look::default()
        };
        let tab = |path: &str, look: &Look| Tab {
            path: path.into(),
            look: look.clone(),
        };
        FolderState {
            tabs: vec![
                tab("seats/chaise \"été\".glb", &by_hand),
                tab("lamp.fbx", &named),
            ],
            used: vec![Some("lamp.fbx".into()), None],
            library: named,
            chosen: Some("lamp.fbx".into()),
            words: "old chair".into(),
            category: Some("Seats".into()),
            entry: Some("objects".into()),
            unfolded: ["lamp.fbx", "seats/été.glb"].map(PathBuf::from).into(),
            first: Some("seats/a.gltf".into()),
            list_width: Some(333.3),
            grid_width: Some(620.0),
            is_grid: true,
            worn: [("seats/été.glb", "blue-2k4p"), ("lamp.fbx", "red")]
                .map(|(model, variant)| (PathBuf::from(model), variant.to_owned()))
                .into(),
            favourites: BTreeSet::new(),
        }
    }

    struct Home(tempfile::TempDir);

    impl Home {
        fn new() -> Self {
            Self(tempfile::tempdir().unwrap())
        }

        fn state(&self) -> PathBuf {
            self.0.path().join("kassets/state.toml")
        }

        fn keep(&self, kept: &FolderState) {
            keep_folder(&self.state(), Path::new(ROOT), kept).unwrap();
        }

        fn read(&self) -> Option<FolderState> {
            folder(&self.state(), Path::new(ROOT)).unwrap()
        }

        fn file(&self) -> PathBuf {
            file(&self.state(), Path::new(ROOT)).unwrap().0
        }

        /// What is read once the file holds this, under the path of the folder.
        fn written(&self, text: &str) -> FolderState {
            fs::create_dir_all(self.file().parent().unwrap()).unwrap();
            fs::write(self.file(), format!("folder = \"{ROOT}\"\n{text}")).unwrap();
            self.read().unwrap()
        }
    }

    #[test]
    fn a_folder_is_read_back_as_it_was_kept() {
        let home = Home::new();
        assert_eq!(home.read(), None);
        home.keep(&whole());
        assert_eq!(home.read(), Some(whole()));
        let mut other_way = whole();
        other_way.tabs.reverse();
        home.keep(&other_way);
        assert_eq!(home.read(), Some(other_way));
        // What is gone is not kept from before.
        home.keep(&FolderState::default());
        assert_eq!(home.read(), Some(FolderState::default()));

        // Another folder knows nothing of it, whatever the name of its file is.
        let other = Path::new("/another");
        assert_eq!(folder(&home.state(), other).unwrap(), None);
        fs::copy(home.file(), file(&home.state(), other).unwrap().0).unwrap();
        assert_eq!(folder(&home.state(), other).unwrap(), None);
    }

    #[test]
    fn the_variant_that_was_worn_is_kept_by_its_model() {
        let home = Home::new();
        home.keep(&whole());
        let text = fs::read_to_string(home.file()).unwrap();
        assert!(text.contains("[worn]"), "{text}");
        assert!(text.contains("\"lamp.fbx\" = \"red\""), "{text}");
        // One that is not worn any more is not kept.
        let mut other = whole();
        other.worn.remove(Path::new("lamp.fbx"));
        home.keep(&other);
        assert_eq!(home.read(), Some(other));
        home.keep(&FolderState::default());
        let text = fs::read_to_string(home.file()).unwrap();
        assert!(!text.contains("worn"), "{text}");
    }

    #[test]
    fn two_windows_do_not_lose_the_favourites_of_each_other() {
        let home = Home::new();
        let star = |paths: &[&str], are_favourites| {
            let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
            keep_favourites(&home.state(), Path::new(ROOT), &paths, are_favourites).unwrap();
        };
        // The file is not there yet.
        star(&["seats/été.glb", "lamp.fbx"], true);
        let both = BTreeSet::from(["lamp.fbx", "seats/été.glb"].map(PathBuf::from));
        assert_eq!(home.read().unwrap().favourites, both);

        // Another window knew nothing of them when it opened.
        home.keep(&whole());
        star(&["bed.glb"], true);
        star(&["lamp.fbx", "never.glb"], false);
        let expected = FolderState {
            favourites: ["bed.glb", "seats/été.glb"].map(PathBuf::from).into(),
            ..whole()
        };
        assert_eq!(home.read(), Some(expected));

        star(&["bed.glb", "seats/été.glb"], false);
        assert_eq!(home.read(), Some(whole()));
        let text = fs::read_to_string(home.file()).unwrap();
        assert!(!text.contains("favourites"), "{text}");
    }

    #[test]
    fn a_value_that_is_wrong_is_as_if_it_was_not_there() {
        let home = Home::new();
        let nothing = FolderState::default();
        for text in [
            "",
            "tabs = 3\nused = 1\nlibrary = \"a\"\nwidths = []\nwords = 4\nchosen = []",
            "words = \"two\\nlines\"\ncategory = \"\\u0007\"",
            "chosen = \"../a.glb\"\nfirst = \"/a.glb\"",
            "chosen = \"notes.txt\"\nfirst = \"\"",
            "used = [3, \"../a.glb\", \"/etc/a.glb\", \"notes.txt\"]",
            "favourites = 3",
            "worn = 3",
            "[worn]\n\"../a.glb\" = \"x\"\n\"notes.txt\" = \"x\"\n\"a.glb\" = 3\n\"b.glb\" = \"\"\n\"c.glb\" = \"two\\nlines\"",
            "entry = 3\nunfolded = \"a.glb\"",
            "entry = \"\\u0007\"\nunfolded = [3, \"../a.glb\", \"notes.txt\"]",
            "favourites = [3, \"../a.glb\", \"/a.glb\", \"notes.txt\", [\"a.glb\"]]",
            "[widths]\nlist = nan\ngrid = inf\nis_grid = 1",
            "[widths]\nlist = -4\ngrid = 1e30",
            "[library]\nview = 3\nyaw = nan\npitch = 91\nlight = \"a\"\ninside = 1\nsizes = 1",
            // Of what it looks at and how far, one alone says nothing.
            "[library]\ndistance = 2.0\ntarget = [1, 2]",
            "[library]\ndistance = -2.0\ntarget = [1, 2, 3]",
            "[library]\ndistance = 2.0\ntarget = [1, 2, inf]",
            "[library]\neye_height = 0\neye_distance = -1\neye_field_of_view = nan",
            "[[tabs]]\npath = \"../a.glb\"\n[[tabs]]\nview = \"left\"\n[[tabs]]\npath = 3",
        ] {
            assert_eq!(home.written(text), nothing, "{text}");
        }

        // The others stay.
        let kept = home.written(
            "words = 3\nchosen = \"a.glb\"\nunfolded = [3, \"b.glb\"]\n[widths]\nlist = 300\ngrid = -1\n\
             [[tabs]]\npath = \"b.glb\"\nyaw = 725\npitch = \"up\"\nlight = 10",
        );
        assert_eq!(kept.chosen, Some("a.glb".into()));
        assert_eq!(kept.unfolded, [PathBuf::from("b.glb")].into());
        assert_eq!((kept.list_width, kept.grid_width), (Some(300.0), None));
        let look = &kept.tabs[0].look;
        assert_eq!((look.yaw, look.pitch), (Some(5.0), None));
        assert_eq!(look.light, Some(10.0));
    }

    #[test]
    fn what_a_newer_version_wrote_is_kept() {
        let home = Home::new();
        home.written(
            "later = [1, 2]\n[widths]\npanel = 200\n[library]\nfog = 0.5\n\
             [[tabs]]\npath = \"lamp.fbx\"\npinned = true\n[[tabs]]\npath = \"gone.glb\"\n",
        );
        home.keep(&whole());
        assert_eq!(home.read(), Some(whole()));
        let text = fs::read_to_string(home.file()).unwrap();
        for kept in [
            "later = [1, 2]",
            "panel = 200",
            "fog = 0.5",
            "pinned = true",
        ] {
            assert_eq!(text.matches(kept).count(), 1, "{kept}: {text}");
        }
        assert!(!text.contains("gone"), "{text}");
    }

    #[test]
    fn a_file_that_is_not_toml_is_set_aside_and_loses_one_folder_only() {
        let home = Home::new();
        let other = Path::new("/another");
        keep_folder(&home.state(), other, &whole()).unwrap();
        for (round, content) in [&b"words = "[..], b"\xff\xfe"].into_iter().enumerate() {
            home.keep(&whole());
            fs::write(home.file(), content).unwrap();
            assert!(folder(&home.state(), Path::new(ROOT)).is_err());
            assert_eq!(home.read(), None);
            // The one set aside before is not written over.
            let aside = match round {
                0 => home.file().with_extension("toml.damaged"),
                _ => home.file().with_extension("toml.damaged-2"),
            };
            assert_eq!(fs::read(aside).unwrap(), content);
        }
        assert_eq!(folder(&home.state(), other).unwrap(), Some(whole()));
    }

    #[test]
    fn a_path_that_is_not_utf_8_is_left_out() {
        use std::os::unix::ffi::OsStrExt;
        let home = Home::new();
        let odd = PathBuf::from(OsStr::from_bytes(b"ch\xffir.glb"));
        let mut kept = whole();
        kept.tabs[0].path.clone_from(&odd);
        kept.used.push(Some(odd.clone()));
        kept.chosen = Some(odd.clone());
        home.keep(&kept);
        let mut expected = whole();
        expected.tabs.remove(0);
        expected.chosen = None;
        assert_eq!(home.read(), Some(expected));

        keep_folder(&home.state(), &odd, &whole()).unwrap();
        assert_eq!(folder(&home.state(), &odd).unwrap(), None);
    }

    #[test]
    fn the_folders_kept_the_longest_ago_go_first() {
        let home = Home::new();
        let root = |index: usize| PathBuf::from(format!("/folder {index}"));
        let start = SystemTime::now() - Duration::from_secs(10_000);
        let keep = |index: usize| {
            keep_folder(&home.state(), &root(index), &whole()).unwrap();
            // As if there was a second between two of them.
            let (file, _) = file(&home.state(), &root(index)).unwrap();
            let time = start + Duration::from_secs(index as u64);
            File::open(file).unwrap().set_modified(time).unwrap();
        };
        (0..MOST).for_each(keep);
        let aside = home.file().with_extension("toml.damaged");
        fs::write(&aside, "").unwrap();
        let is_there = |index| folder(&home.state(), &root(index)).unwrap().is_some();
        assert!((0..MOST).all(is_there));

        // Nobody could find its favourites again.
        let starred = PathBuf::from("lamp.fbx");
        keep_favourites(&home.state(), &root(1), &[starred], true).unwrap();
        let (file, _) = file(&home.state(), &root(1)).unwrap();
        File::open(file).unwrap().set_modified(start).unwrap();

        (MOST..MOST + 3).for_each(keep);
        assert!([0, 2, 3].into_iter().all(|index| !is_there(index)));
        assert!(is_there(1) && (4..MOST + 3).all(is_there));
        // The user may want it.
        assert!(aside.exists());
    }

    #[test]
    fn a_write_that_fails_leaves_the_file_whole() {
        use std::os::unix::fs::PermissionsExt;
        let home = Home::new();
        home.keep(&whole());
        let folders = home.file().parent().unwrap().to_owned();
        let allow = |mode| fs::set_permissions(&folders, fs::Permissions::from_mode(mode));
        allow(0o555).unwrap();
        let is_locked = File::create(folders.join("probe")).is_err();
        let kept = keep_folder(&home.state(), Path::new(ROOT), &FolderState::default());
        allow(0o755).unwrap();
        // An administrator writes everywhere.
        if is_locked {
            assert!(kept.is_err());
            assert_eq!(home.read(), Some(whole()));
            assert_eq!(fs::read_dir(folders).unwrap().count(), 1);
        }
    }
}
