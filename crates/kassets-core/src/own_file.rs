//! The TOML files Kassets keeps for the user. What one holds that is not known here is kept as it is.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use toml_edit::DocumentMut;

use crate::toml_text::{self, Refused};

/// The folder of Kassets in one of those of the XDG specification: the one of the variable, or
/// else `by_default` in the home. As it says, a folder that is not absolute does not count.
pub fn folder(variable: Option<&OsStr>, home: Option<&OsStr>, by_default: &str) -> Option<PathBuf> {
    let absolute = |folder: Option<&OsStr>| {
        folder
            .map(PathBuf::from)
            .filter(|folder| folder.is_absolute())
    };
    let folder = absolute(variable).or_else(|| Some(absolute(home)?.join(by_default)))?;
    Some(folder.join("kassets"))
}

/// A file that is not there is empty.
pub fn read(path: &Path) -> io::Result<DocumentMut> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    let document = toml_text::parse(&text).map_err(|refused| match refused {
        // Not the fault of the file: it is not to be set aside.
        Refused::NotRead(_) => io::Error::other(refused.to_string()),
        _ => invalid(refused.to_string()),
    })?;
    Ok(document.into_mut())
}

/// The same for a file that nobody writes by hand: one that is not TOML is renamed beside, for the
/// next one to take its place. It is an error that says where it went.
pub fn read_or_set_aside(path: &Path) -> io::Result<DocumentMut> {
    let error = match read(path) {
        Err(error) if error.kind() == io::ErrorKind::InvalidData => error,
        read => return read,
    };
    match rename_aside(path) {
        Ok(aside) => Err(invalid(format!("{error}. It is now {}", aside.display()))),
        // Another window did it.
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(DocumentMut::new()),
        Err(error) => Err(error),
    }
}

/// Renames a damaged file beside itself, over none that was set aside before. Gives where it is.
pub fn rename_aside(path: &Path) -> io::Result<PathBuf> {
    let mut aside = path.with_added_extension("damaged");
    let mut round = 1;
    while fs::symlink_metadata(&aside).is_ok() {
        round += 1;
        aside = path.with_added_extension(format!("damaged-{round}"));
    }
    fs::rename(path, &aside)?;
    Ok(aside)
}

/// The name of the file kept for a path, in a folder that has one for each. It is made with FNV-1a
/// on 64 bits: the same on every machine and in every version.
pub fn named_after(path: &str) -> String {
    let number = path.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{number:016x}.toml")
}

/// In one step: the file is the old one or the new one, never a part of it. A link is followed, so
/// that it stays a link.
pub fn write(document: &DocumentMut, path: &Path) -> io::Result<()> {
    write_bytes(document.to_string().as_bytes(), path)
}

/// The same, for what is written already.
pub fn write_bytes(bytes: &[u8], path: &Path) -> io::Result<()> {
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(invalid("a file without a folder".into()));
    };
    fs::create_dir_all(folder)?;
    let mut beside = OsString::from(".");
    beside.push(name);
    beside.push(format!(".{}", std::process::id()));
    let beside = folder.join(beside);
    let written = (|| {
        let mut file = File::create(&beside)?;
        if let Ok(old) = fs::metadata(&path) {
            file.set_permissions(old.permissions())?;
        }
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&beside, &path)
    })();
    if written.is_err() {
        // Nothing to say of it: the error of the write is the one that counts.
        let _ = fs::remove_file(&beside);
    }
    written
}

/// Why the disk refuses, in the words of a message. What Kassets said itself stays as it is.
pub fn refusal(error: &io::Error) -> String {
    use io::ErrorKind::{PermissionDenied, QuotaExceeded, ReadOnlyFilesystem, StorageFull};
    let said = error.to_string();
    match error.kind() {
        StorageFull | QuotaExceeded => "the disk is full".to_owned(),
        // Of a temporary file, the error of the system is inside another one: only its words tell.
        PermissionDenied | ReadOnlyFilesystem if said.contains("os error") => {
            "it is not allowed there".to_owned()
        }
        _ => said,
    }
}

pub fn invalid(what: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_is_said_in_plain_words() {
        // As Linux numbers them: ENOSPC, EDQUOT, EACCES, EROFS.
        for (number, said) in [
            (28, "the disk is full"),
            (122, "the disk is full"),
            (13, "it is not allowed there"),
            (30, "it is not allowed there"),
        ] {
            let error = io::Error::from_raw_os_error(number);
            assert_eq!(refusal(&error), said, "{number}");
        }
        let folder = tempfile::tempdir().unwrap();
        let inside = tempfile::tempfile_in(folder.path().join("nowhere")).unwrap_err();
        assert_eq!(refusal(&inside), inside.to_string());
        let own = io::Error::new(io::ErrorKind::PermissionDenied, "it is read-only");
        assert_eq!(refusal(&own), "it is read-only");
    }
}
