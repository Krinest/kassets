//! The files of a written model on the disk: nothing there is lost by a stop, nor replaced without
//! being told when Kassets did not write it.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{WriteError, Written};
use crate::project;

/// What the `generator` of a file written here says. The reader looks at it too: an object that shows
/// nothing is a point there, and may be anything in the file of another tool.
pub(crate) const GENERATOR: &str = "Kassets";

/// No JSON written here is near this long.
const LONGEST_JSON: u32 = 256 << 20;

/// A model as it is in files, before any of them is written.
pub(crate) struct Document {
    pub bytes: Vec<u8>,
    /// The pictures of the folder beside, by their names.
    pub beside: Vec<(String, Vec<u8>)>,
    /// What the files do not hold as the model does.
    pub lost: Vec<String>,
}

/// The folder of the pictures of a file, beside it. None when the path names no file.
pub(crate) fn folder_of(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_string_lossy();
    Some(format!("{stem}_textures"))
}

/// Writes a model in its files: the pictures, then the one that is named, or nothing. `make` is given
/// the name of the folder of the pictures. One that `is_ours` does not know is left, unless `replace`.
///
/// `meanwhile` is what happens just before a file takes its name: nothing, but for a test.
pub(crate) fn write(
    path: &Path,
    replace: bool,
    is_ours: impl Fn(&Path) -> bool,
    make: impl FnOnce(&str) -> Result<Document, WriteError>,
    mut meanwhile: impl FnMut(&Path) -> io::Result<()>,
) -> Result<Written, WriteError> {
    // A link stays a link.
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let was_there = path.exists();
    if was_there && !replace && !is_ours(&path) {
        return Err(WriteError::Foreign(path));
    }
    let Some(folder) = folder_of(&path) else {
        return Err(WriteError::Model("the path names no file".into()));
    };
    let document = make(&folder)?;

    let mut made = Made::default();
    let written = (|| {
        let beside = path.parent().unwrap_or(Path::new("")).join(&folder);
        for (name, bytes) in &document.beside {
            made.picture(&beside.join(name), bytes, replace, &mut meanwhile)?;
        }
        // The one rename that makes the new model the one that is there.
        let noclobber = !was_there && !replace;
        place(&path, &document.bytes, noclobber, &mut meanwhile)
    })();
    if let Err(error) = written {
        made.undo();
        return Err(error);
    }
    Ok(Written {
        lost: document.lost,
    })
}

/// Whether the GLB there says that Kassets wrote it.
pub(super) fn is_ours(path: &Path) -> bool {
    let read = || -> Option<bool> {
        let mut file = File::open(path).ok()?;
        let mut head = [0; 20];
        file.read_exact(&mut head).ok()?;
        let length = u32::from_le_bytes(head[12..16].try_into().ok()?);
        if &head[..4] != b"glTF" || &head[16..] != b"JSON" || length > LONGEST_JSON {
            return None;
        }
        let mut json = Vec::new();
        file.take(u64::from(length)).read_to_end(&mut json).ok()?;
        let json: Value = serde_json::from_slice(&json).ok()?;
        Some(json["asset"]["generator"] == GENERATOR)
    };
    read() == Some(true)
}

/// Writes beside, then renames. `noclobber` is for a file that was not there: one that came
/// meanwhile is not replaced.
fn place(
    path: &Path,
    bytes: &[u8],
    noclobber: bool,
    meanwhile: &mut impl FnMut(&Path) -> io::Result<()>,
) -> Result<(), WriteError> {
    let failed = |error| WriteError::Io(path.to_owned(), error);
    let beside = project::write_beside(path, bytes).map_err(failed)?;
    meanwhile(path).map_err(failed)?;
    let placed = if noclobber {
        beside.persist_noclobber(path)
    } else {
        beside.persist(path)
    };
    match placed {
        Ok(_) => Ok(()),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
            Err(WriteError::Foreign(path.to_owned()))
        }
        Err(error) => Err(failed(error.error)),
    }
}

/// The pictures beside, and what was made for them.
#[derive(Default)]
struct Made {
    files: Vec<PathBuf>,
    folder: Option<PathBuf>,
}

impl Made {
    /// A name holds a number of the content: what is there under it is the same, or somebody
    /// else's.
    fn picture(
        &mut self,
        path: &Path,
        bytes: &[u8],
        replace: bool,
        meanwhile: &mut impl FnMut(&Path) -> io::Result<()>,
    ) -> Result<(), WriteError> {
        let failed = |error| WriteError::Io(path.to_owned(), error);
        let was_there = match fs::read(path) {
            Ok(there) if there == bytes => return Ok(()),
            Ok(_) if !replace => return Err(WriteError::Foreign(path.to_owned())),
            Ok(_) => true,
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            Err(error) => return Err(failed(error)),
        };
        if let Some(folder) = path.parent()
            && !folder.exists()
        {
            fs::create_dir(folder).map_err(failed)?;
            self.folder = Some(folder.to_owned());
        }
        place(path, bytes, !was_there, meanwhile)?;
        if !was_there {
            self.files.push(path.to_owned());
        }
        Ok(())
    }

    /// Takes away what was made, when the model that uses it was not written.
    fn undo(self) {
        for file in self.files {
            // Nothing to say of it: the error of the write is the one that counts.
            let _ = fs::remove_file(file);
        }
        if let Some(folder) = self.folder {
            let _ = fs::remove_dir(folder);
        }
    }
}
