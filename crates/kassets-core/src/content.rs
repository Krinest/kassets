//! What tells a file from any other wherever it is: a number made from its content (SHA-256). It
//! is written in the projects, so how it is made does not change: `docs/variants.md` says it.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::folder::FolderError;
use crate::{Folder, Limits, gltf, has_extension};

/// Files are read by pieces of this size, so that a very large one takes no memory.
const PIECE: usize = 64 << 10;

#[derive(Default)]
pub struct Number(Sha256);

impl Number {
    pub fn add(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    fn add_file(&mut self, file: &Path) -> io::Result<()> {
        by_pieces(file, |piece| {
            self.add(piece);
            Ok(())
        })
    }

    /// Sixty-four digits, in lowercase.
    pub fn digits(self) -> String {
        let digits = self.0.finalize();
        digits.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

pub fn of_file(file: &Path) -> io::Result<String> {
    let mut number = Number::default();
    number.add_file(file)?;
    Ok(number.digits())
}

/// The number of a model, by its real path: of its file, then of those that hold the data of a
/// `.gltf`, each once and in the order it names them. One that is not in the folder does not count,
/// nor do the pictures: a model whose texture is painted again is the same.
pub fn of_model(folder: &Folder, model: &Path) -> Result<String, FolderError> {
    let mut number = Number::default();
    if has_extension(model, "gltf") {
        let text = folder.read(model, Limits::default().file)?;
        number.add(&text);
        let from = model.parent().unwrap_or(folder.root());
        let mut counted = BTreeSet::new();
        for written in gltf::data_files(&text) {
            if let Ok(file) = folder.find_uri(from, &written)
                && !counted.contains(&file)
            {
                number.add_file(&file)?;
                counted.insert(file);
            }
        }
    } else {
        number.add_file(model)?;
    }
    Ok(number.digits())
}

/// Gives all that a file holds, a piece at a time.
pub fn by_pieces(file: &Path, mut each: impl FnMut(&[u8]) -> io::Result<()>) -> io::Result<()> {
    let mut file = File::open(file)?;
    let mut piece = vec![0; PIECE];
    loop {
        match file.read(&mut piece) {
            Ok(0) => return Ok(()),
            Ok(length) => each(&piece[..length])?,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}
