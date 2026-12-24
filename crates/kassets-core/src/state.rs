//! What the window finds again at the next start: one TOML file in the state folder of the user.
//! What the file holds that is not known here is kept as it is.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use toml_edit::value;

use crate::own_file;

const LAST_FOLDER: &str = "last_folder";

/// Where the file is, from `XDG_STATE_HOME` and `HOME`.
pub fn path(state_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    Some(own_file::folder(state_home, home, ".local/state")?.join("state.toml"))
}

/// The folder opened last, which may be gone.
pub fn last_folder(state: &Path) -> io::Result<Option<PathBuf>> {
    let document = own_file::read(state)?;
    let last = document.get(LAST_FOLDER).and_then(|item| item.as_str());
    Ok(last.map(PathBuf::from))
}

/// The file is read again first: another window may have written in it. One that is not understood
/// is left as it is, and is an error. A path that is not UTF-8 has no place in TOML: the folder
/// before it stays the last one.
pub fn keep_last_folder(state: &Path, folder: &Path) -> io::Result<()> {
    let Some(folder) = folder.to_str() else {
        return Ok(());
    };
    let mut document = own_file::read(state)?;
    let last = document.get(LAST_FOLDER).and_then(|item| item.as_str());
    if last == Some(folder) {
        return Ok(());
    }
    document[LAST_FOLDER] = value(folder);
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
    fn a_state_that_is_not_understood_is_left_as_it_is() {
        let home = tempfile::tempdir().unwrap();
        let state = home.path().join("state.toml");
        fs::write(&state, "last_folder = ").unwrap();
        assert!(last_folder(&state).is_err());
        assert!(keep_last_folder(&state, Path::new("/new")).is_err());
        assert_eq!(fs::read_to_string(&state).unwrap(), "last_folder = ");

        fs::write(&state, "last_folder = 3\n").unwrap();
        assert_eq!(last_folder(&state).unwrap(), None);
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
    fn the_file_is_in_the_state_folder_of_the_user() {
        let os = OsStr::new;
        let file = |folder: &str| Some(Path::new(folder).join("kassets/state.toml"));
        assert_eq!(path(Some(os("/s")), Some(os("/h"))), file("/s"));
        assert_eq!(path(None, Some(os("/h"))), file("/h/.local/state"));
    }
}
