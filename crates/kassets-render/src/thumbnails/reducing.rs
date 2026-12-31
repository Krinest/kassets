//! Makes the small picture of a texture: its file is read, decoded and made smaller. Nothing is
//! drawn.

use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use kassets_core::changes::TextureFile;
use kassets_core::folder::FolderError;
use kassets_core::solids::grouped;
use kassets_core::{Folder, Limits, Sources, is_texture};

use super::{Made, Maker, Reason, TEXTURE, Thumbnail};
use crate::pixels::{self, Kind};
use crate::{Filter, Picture};

pub(super) struct Reducing {
    pub limits: Limits,
}

impl Maker for Reducing {
    fn make(&mut self, folder: &Folder, path: &Path, _: Filter, go_on: &dyn Fn() -> bool) -> Made {
        // It is the only file, whose date is looked at apart.
        let unreadable = |what: &str| {
            Made::Right(
                Thumbnail::unshown(Reason::Unreadable, what),
                None,
                Sources::default(),
            )
        };
        let bytes = match read(folder, path, self.limits.file) {
            Ok(bytes) => bytes,
            // It may be given later without any change that shows.
            Err(error) if !(path.is_file() && File::open(path).is_ok()) => {
                return Made::Failed(error.to_string());
            }
            Err(error) => return unreadable(&error.to_string()),
        };
        let header = match pixels::header(&bytes, is_named_tga(path)) {
            Ok(header) => header,
            Err(what) => return unreadable(&what),
        };
        // One at a time: this is all that it takes, with as much for its decoder.
        if header.memory() > self.limits.memory {
            let (width, height) = (header.width, header.height);
            return unreadable(&format!(
                "its {} x {} pixels take too much memory",
                grouped(width.into()),
                grouped(height.into())
            ));
        }
        if !go_on() {
            return Made::GivenUp;
        }
        let decoded = pixels::decode_while(&bytes, &header, go_on);
        drop(bytes);
        let rgba = match decoded {
            Ok(rgba) => rgba,
            Err(_) if !go_on() => return Made::GivenUp,
            Err(what) => return unreadable(&what),
        };
        let size = (header.width, header.height);
        let Some((size, mut rgba)) = pixels::reduced(size, rgba, Kind::Color, TEXTURE, go_on)
        else {
            return Made::GivenUp;
        };
        // What it hides is worn all the same: see `docs/changes.md`.
        for [.., opacity] in rgba.as_chunks_mut::<4>().0 {
            *opacity = 255;
        }
        let picture = Picture {
            width: size.0,
            height: size.1,
            rgba,
        };
        Made::Right(
            Thumbnail::Picture(Arc::new(picture)),
            None,
            Sources::default(),
        )
    }
}

/// Out of the opened folder, only what whoever asks for it has chosen there: a link that leaves it
/// is refused.
fn read(folder: &Folder, path: &Path, most: u64) -> Result<Vec<u8>, FolderError> {
    if path.starts_with(folder.root()) {
        return folder.read(path, most);
    }
    let file = TextureFile::elsewhere(path).filter(|_| is_texture(path));
    file.ok_or(FolderError::Outside)?.read(folder, most)
}

fn is_named_tga(path: &Path) -> bool {
    path.extension()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("tga"))
}
