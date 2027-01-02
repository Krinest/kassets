//! What the window finds again at the next start: TOML files in the state folder of the user, one for
//! the window and one for each folder. What they hold that is not known here is kept as it is. One
//! that is not TOML is set aside, and is an error only once.

mod folders;

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use toml_edit::{Item, Value, value};

pub use self::folders::{
    Aim, Eyes, FolderState, Look, Tab, folder, keep_favourites, keep_folder, opened,
};
use self::folders::{decimal, is, number, put};
use crate::own_file;

const LAST_FOLDER: &str = "last_folder";
const WINDOW: &str = "window";
const VERSION_LOOKED_AT: &str = "version_looked_at";
const VERSION_FOUND: &str = "version_found";

/// The size of the window, whether it takes the whole screen, and whether its panel is there. Its
/// place is not known: the desktop chooses it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowState {
    /// When it does not take the whole screen.
    pub width: f32,
    pub height: f32,
    pub is_maximized: bool,
    /// The panel at the right was not closed by hand.
    pub has_panel: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: 1280.0,
            height: 800.0,
            is_maximized: false,
            has_panel: true,
        }
    }
}

/// Where the file is, from `XDG_STATE_HOME` and `HOME`.
pub fn path(state_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    Some(own_file::folder(state_home, home, ".local/state")?.join("state.toml"))
}

/// The folder opened last, which may be gone.
pub fn last_folder(state: &Path) -> io::Result<Option<PathBuf>> {
    let document = own_file::read_or_set_aside(state)?;
    let last = document.get(LAST_FOLDER).and_then(|item| item.as_str());
    Ok(last.map(PathBuf::from))
}

/// The file is read again first: another window may have written in it. A path that is not UTF-8 has
/// no place in TOML: the folder before it stays the last one.
pub fn keep_last_folder(state: &Path, folder: &Path) -> io::Result<()> {
    let Some(folder) = folder.to_str() else {
        return Ok(());
    };
    let mut document = own_file::read_or_set_aside(state)?;
    let last = document.get(LAST_FOLDER).and_then(|item| item.as_str());
    if last == Some(folder) {
        return Ok(());
    }
    document[LAST_FOLDER] = value(folder);
    own_file::write(&document, state)
}

/// What is absent, or out of its limits, is as when the window first opens.
pub fn window(state: &Path) -> io::Result<WindowState> {
    let document = own_file::read_or_set_aside(state)?;
    let usual = WindowState::default();
    let Some(table) = document.get(WINDOW).and_then(Item::as_table_like) else {
        return Ok(usual);
    };
    let length = |key, least: f32, usual| {
        let length = number(table, key).filter(|length| (least..=16384.0).contains(length));
        length.unwrap_or(usual)
    };
    Ok(WindowState {
        width: length("width", 400.0, usual.width),
        height: length("height", 300.0, usual.height),
        is_maximized: is(table, "maximized"),
        has_panel: (table.get("panel").and_then(Item::as_bool)).unwrap_or(usual.has_panel),
    })
}

pub fn keep_window(state: &Path, kept: &WindowState) -> io::Result<()> {
    let mut document = own_file::read_or_set_aside(state)?;
    let table = folders::table(&mut document, WINDOW);
    put(table, "width", Some(decimal(kept.width)));
    put(table, "height", Some(decimal(kept.height)));
    put(table, "maximized", Some(kept.is_maximized.into()));
    put(table, "panel", Some(kept.has_panel.into()));
    own_file::write(&document, state)
}

/// When the window last asked which versions of Kassets exist, in seconds since 1970. None when it
/// never did, or when it cannot be read.
pub fn version_looked_at(state: &Path) -> Option<u64> {
    let document = own_file::read_or_set_aside(state).ok()?;
    let seconds = document.get(VERSION_LOOKED_AT)?.as_integer()?;
    u64::try_from(seconds).ok()
}

pub fn keep_version_looked_at(state: &Path, seconds: u64) -> io::Result<()> {
    let mut document = own_file::read_or_set_aside(state)?;
    document[VERSION_LOOKED_AT] = value(i64::try_from(seconds).unwrap_or(i64::MAX));
    own_file::write(&document, state)
}

/// A version that the window found when it looked, for another window to say it that day without
/// asking again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VersionFound {
    /// The version that looked, and its channel: the same is found for them alone.
    pub from: String,
    pub channel: String,
    pub to: String,
    pub older: bool,
    pub changes: Vec<String>,
    pub more: u64,
    /// In bytes, its archive, when it is known.
    pub size: Option<u64>,
}

/// What was found when the versions were last looked for. None when nothing was, and when what is
/// there is of another look: a Kassets that does not know of it keeps the table as it is, and writes
/// only the time.
pub fn version_found(state: &Path) -> Option<VersionFound> {
    let document = own_file::read_or_set_aside(state).ok()?;
    let table = document.get(VERSION_FOUND)?.as_table_like()?;
    let at = table.get("at")?.as_integer()?;
    if document.get(VERSION_LOOKED_AT)?.as_integer()? != at {
        return None;
    }
    let text = |key| Some(table.get(key)?.as_str()?.to_owned());
    let whole = |key| u64::try_from(table.get(key)?.as_integer()?).ok();
    let changes = table.get("changes").and_then(Item::as_array);
    let changes = changes.map(|all| all.iter().filter_map(|it| Some(it.as_str()?.to_owned())));
    Some(VersionFound {
        from: text("from")?,
        channel: text("channel")?,
        to: text("to")?,
        older: is(table, "older"),
        changes: changes.map(Iterator::collect).unwrap_or_default(),
        more: whole("more").unwrap_or(0),
        size: whole("size"),
    })
}

/// Keeps what was found by the look of `seconds`, or that nothing was.
pub fn keep_version_found(
    state: &Path,
    seconds: u64,
    found: Option<&VersionFound>,
) -> io::Result<()> {
    let mut document = own_file::read_or_set_aside(state)?;
    let Some(found) = found else {
        if document.remove(VERSION_FOUND).is_none() {
            return Ok(());
        }
        return own_file::write(&document, state);
    };
    let whole = |number: u64| Value::from(i64::try_from(number).unwrap_or(i64::MAX));
    let table = folders::table(&mut document, VERSION_FOUND);
    put(table, "at", Some(whole(seconds)));
    put(table, "from", Some(found.from.as_str().into()));
    put(table, "channel", Some(found.channel.as_str().into()));
    put(table, "to", Some(found.to.as_str().into()));
    put(table, "older", Some(found.older.into()));
    let changes: toml_edit::Array = found.changes.iter().map(String::as_str).collect();
    put(table, "changes", Some(changes.into()));
    put(table, "more", Some(whole(found.more)));
    put(table, "size", found.size.map(whole));
    own_file::write(&document, state)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn the_last_folder_is_read_back_and_unknown_keys_are_kept() {
        let home = tempfile::tempdir().unwrap();
        let state = home.path().join("kassets/state.toml");
        assert_eq!(last_folder(&state).unwrap(), None);
        keep_last_folder(&state, Path::new("/a \"quoted\" one")).unwrap();

        let text = fs::read_to_string(&state).unwrap();
        fs::write(&state, format!("# mine\n{text}\n[window]\nwidth = 900\n")).unwrap();
        keep_last_folder(&state, Path::new("/été")).unwrap();
        assert_eq!(last_folder(&state).unwrap(), Some("/été".into()));
        let text = fs::read_to_string(&state).unwrap();
        assert!(text.starts_with("# mine\n"), "{text}");
        assert!(text.contains("[window]\nwidth = 900\n"), "{text}");
        assert_eq!(fs::read_dir(state.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn a_state_that_is_not_understood_is_set_aside() {
        let home = tempfile::tempdir().unwrap();
        let state = home.path().join("state.toml");
        fs::write(&state, "last_folder = ").unwrap();
        let error = last_folder(&state).unwrap_err().to_string();
        assert!(error.contains("state.toml.damaged"), "{error}");
        assert_eq!(last_folder(&state).unwrap(), None);
        keep_last_folder(&state, Path::new("/new")).unwrap();
        assert_eq!(last_folder(&state).unwrap(), Some("/new".into()));
        let aside = home.path().join("state.toml.damaged");
        assert_eq!(fs::read_to_string(aside).unwrap(), "last_folder = ");

        fs::write(&state, "last_folder = 3\n").unwrap();
        assert_eq!(last_folder(&state).unwrap(), None);
    }

    #[test]
    fn the_size_of_the_window_is_read_back_within_its_limits() {
        let home = tempfile::tempdir().unwrap();
        let state = home.path().join("state.toml");
        let usual = WindowState::default();
        assert_eq!(window(&state).unwrap(), usual);
        keep_last_folder(&state, Path::new("/a")).unwrap();
        let kept = WindowState {
            width: 1100.5,
            height: 700.0,
            is_maximized: true,
            has_panel: false,
        };
        keep_window(&state, &kept).unwrap();
        assert_eq!(window(&state).unwrap(), kept);
        assert_eq!(last_folder(&state).unwrap(), Some("/a".into()));

        for text in [
            "window = 3",
            "[window]\nwidth = -900\nheight = nan\nmaximized = 1",
            "[window]\nwidth = 1e9\nheight = \"tall\"\npanel = 0",
        ] {
            fs::write(&state, text).unwrap();
            assert_eq!(window(&state).unwrap(), usual, "{text}");
        }
        fs::write(&state, "[window]\nwidth = 900\nheight = 2").unwrap();
        let expected = WindowState {
            width: 900.0,
            ..usual
        };
        assert_eq!(window(&state).unwrap(), expected);
        keep_window(&state, &kept).unwrap();
        assert_eq!(window(&state).unwrap(), kept);
    }

    #[cfg(unix)]
    #[test]
    fn a_path_that_is_not_utf_8_is_not_kept() {
        use std::os::unix::ffi::OsStrExt;
        let home = tempfile::tempdir().unwrap();
        let state = home.path().join("state.toml");
        keep_last_folder(&state, Path::new(OsStr::from_bytes(b"/a\xff"))).unwrap();
        assert!(!state.exists());
    }

    #[test]
    fn what_was_found_is_kept_beside_the_time_it_was_looked_at() {
        let home = tempfile::tempdir().unwrap();
        let state = home.path().join("state.toml");
        // As a Kassets before it writes it.
        fs::write(&state, "version_looked_at = 100\n").unwrap();
        assert_eq!(version_found(&state), None);
        let found = VersionFound {
            from: "1.1.0".into(),
            channel: "stable".into(),
            to: "1.2.0".into(),
            older: false,
            changes: vec!["feat: a \"quoted\" one".into(), "fix: another".into()],
            more: 3,
            size: Some(1234),
        };
        keep_version_looked_at(&state, 200).unwrap();
        keep_version_found(&state, 200, Some(&found)).unwrap();
        assert_eq!(version_found(&state), Some(found.clone()));
        // A Kassets before it reads the time as it did, and writes the time alone.
        assert_eq!(version_looked_at(&state), Some(200));
        keep_version_looked_at(&state, 300).unwrap();
        assert_eq!(version_found(&state), None, "of another look");
        keep_version_found(&state, 300, None).unwrap();
        let text = fs::read_to_string(&state).unwrap();
        assert!(!text.contains("version_found"), "{text}");
        assert_eq!(version_looked_at(&state), Some(300));
        let unknown = VersionFound {
            size: None,
            ..found
        };
        keep_version_found(&state, 300, Some(&unknown)).unwrap();
        assert_eq!(version_found(&state), Some(unknown));
    }

    #[test]
    fn the_file_is_in_the_state_folder_of_the_user() {
        let os = OsStr::new;
        let file = |folder: &str| Some(Path::new(folder).join("kassets/state.toml"));
        assert_eq!(path(Some(os("/s")), Some(os("/h"))), file("/s"));
        assert_eq!(path(None, Some(os("/h"))), file("/h/.local/state"));
    }
}
