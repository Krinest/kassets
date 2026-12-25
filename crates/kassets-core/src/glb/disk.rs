//! The files of a written model on the disk: nothing there is lost by a stop, nor replaced without
//! being told when Kassets did not write it.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::WriteError;
use crate::project;

/// What the `generator` of a file written here says. The reader looks at it too: an object that shows
/// nothing is a point there, and may be anything in the file of another tool.
pub(crate) const GENERATOR: &str = "Kassets";

/// No JSON written here is near this long.
const LONGEST_JSON: u32 = 256 << 20;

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
pub(crate) fn place(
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
pub(super) struct Made {
    files: Vec<PathBuf>,
    folder: Option<PathBuf>,
}

impl Made {
    /// A name holds a number of the content: what is there under it is the same, or somebody
    /// else's.
    pub fn picture(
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
    pub fn undo(self) {
        for file in self.files {
            // Nothing to say of it: the error of the write is the one that counts.
            let _ = fs::remove_file(file);
        }
        if let Some(folder) = self.folder {
            let _ = fs::remove_dir(folder);
        }
    }
}
