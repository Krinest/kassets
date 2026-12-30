//! The models that are not there any more, found by their content where they are now.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use super::{Listed, Variants};
use crate::exports::Numbers;
use crate::{content, has_extension};

/// What is read, in all, of the models that nothing tells from the one that is looked for.
const MOST_READ: u64 = 1 << 30;

/// A model of the project, a script or a file, that holds what one that is not there did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The path its variants say.
    pub gone: PathBuf,
    /// Where it is now, or a copy of it.
    pub model: PathBuf,
    /// The files of the variants that were kept on this content, without `.toml`.
    pub variants: Vec<String>,
}

/// What a model that may be one of those is, the likeliest first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    SameSize,
    /// These two are for the variants that do not say the size.
    SameName,
    Other,
}

impl Variants {
    /// Looks in the project for the models that are not there any more, all of them at once. Those
    /// of the same size are read, and nothing else, unless a variant does not say the size: then
    /// those of the same name are too, and the others from the smallest, 1 GiB in all. One that is as
    /// `numbers` knows it is not read again.
    ///
    /// `each` is called after each folder that is listed and each model that is read, and with
    /// what is found as it is. It says when to stop. Gives whether some models were not looked at.
    pub fn find_moved(
        &self,
        listed: &Listed,
        numbers: &mut Numbers,
        mut each: impl FnMut(Option<Found>) -> ControlFlow<()>,
    ) -> bool {
        let gone = || listed.variants.iter().filter(|it| !it.is_there);
        let mut wanted: HashMap<&str, BTreeMap<&Path, Vec<String>>> = HashMap::new();
        let mut sizes: HashSet<u64> = HashSet::new();
        // The contents whose size is not known, until they are found.
        let mut blind: HashSet<&str> = HashSet::new();
        let mut names: HashSet<&OsStr> = HashSet::new();
        for it in gone() {
            let Some(content) = it.content.as_deref() else {
                continue;
            };
            let of_content = wanted.entry(content).or_default();
            of_content
                .entry(&it.model)
                .or_default()
                .push(it.file.clone());
            names.extend(it.model.file_name());
            sizes.extend(it.size);
            if it.size.is_none() {
                blind.insert(content);
            }
        }
        for it in gone().filter(|it| it.size.is_some()) {
            blind.remove(it.content.as_deref().unwrap_or_default());
        }
        if wanted.is_empty() {
            return false;
        }

        let folder = self.project.listed_again();
        let mut is_cut = false;
        let mut models: Vec<(Rank, bool, u64, PathBuf)> = Vec::new();
        for some in folder.models_and_scripts_as_read() {
            is_cut |= some.cut || !some.unread.is_empty();
            for file in some.files {
                let Ok(real) = folder.locate(&file) else {
                    continue;
                };
                let Ok(size) = fs::metadata(&real).map(|it| it.len()) else {
                    continue;
                };
                let has_name = real.file_name().is_some_and(|name| names.contains(name));
                let rank = if sizes.contains(&size) {
                    Rank::SameSize
                } else if blind.is_empty() {
                    continue;
                } else if has_name {
                    Rank::SameName
                } else {
                    Rank::Other
                };
                models.push((rank, !has_name, size, real));
            }
            if each(None).is_break() {
                return true;
            }
        }
        models.sort();
        // One that a link leads to is there twice.
        models.dedup();

        let mut read = 0;
        for (rank, _, size, model) in models {
            if rank != Rank::SameSize && blind.is_empty() {
                break;
            }
            if rank == Rank::Other {
                read += size;
                if read > MOST_READ {
                    return true;
                }
            }
            let content = match has_extension(&model, "gltf") {
                // Its data is in other files, whose dates are not looked at.
                true => content::of_model(&folder, &model).ok(),
                false => numbers.of(&model).ok(),
            };
            let found = content.as_deref().and_then(|it| wanted.get_key_value(it));
            if let Some((content, of_content)) = found {
                blind.remove(content);
                for (gone, variants) in of_content {
                    let found = Found {
                        gone: gone.to_path_buf(),
                        model: model.clone(),
                        variants: variants.clone(),
                    };
                    if each(Some(found)).is_break() {
                        return true;
                    }
                }
            }
            if each(None).is_break() {
                return true;
            }
        }
        is_cut
    }
}
