//! What the commands say of the variants of a model: the list of `inspect`, and the one that
//! `render` is asked for.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use kassets_core::changes::{Changes, Lost, Places, Target, lost};
use kassets_core::folder::FolderError;
use kassets_core::trials::Trials;
use kassets_core::variants::{Summary, VARIANTS, Variant, VariantError, Variants, name_of};
use kassets_core::{Folder, facts, state};
use serde::Serialize;

use crate::output::{self, Code, Failure, shown};

/// The ending of the file of a variant.
const ENDING: &str = ".toml";

/// How many variants a message names.
const MOST_NAMED: usize = 8;

/// Where the trials of the user are. None without a home.
pub fn trials() -> Option<Trials> {
    let state = state::path(
        env::var_os("XDG_STATE_HOME").as_deref(),
        env::var_os("HOME").as_deref(),
    );
    state.map(|state| Trials::beside(&state))
}

#[derive(Default)]
pub struct OfModel {
    pub variants: Vec<Entry>,
    pub unread: Vec<Unread>,
}

/// A variant as `inspect` lists it.
#[derive(Serialize)]
pub struct Entry {
    pub name: String,
    /// The name of its file, as `--variant` takes it.
    pub file: String,
    /// How many places it changes.
    pub changes: usize,
    /// The parts it says and that the model does not have.
    pub lost: Vec<Gone>,
    pub has_trial: bool,
}

/// A file of a variant that is not understood: it may be one of any model.
#[derive(Serialize)]
pub struct Unread {
    /// From the root of the project.
    pub file: String,
    pub message: String,
}

#[derive(Serialize)]
pub struct Gone {
    #[serde(flatten)]
    pub part: Part,
    /// The likeliest part that may be it.
    pub likely: Option<Part>,
}

/// A place of a model, by the names of `parts` and `materials`.
#[derive(Serialize)]
pub struct Part {
    pub object: Option<String>,
    pub material: Option<String>,
}

impl From<&Target> for Part {
    fn from(target: &Target) -> Self {
        let (object, material) = match target {
            Target::Model => (None, None),
            Target::Material(material) => (None, Some(material)),
            Target::Object(object) => (Some(object), None),
            Target::MaterialOf { object, material } => (Some(object), Some(material)),
        };
        Self {
            object: object.cloned(),
            material: material.cloned(),
        }
    }
}

impl Part {
    /// The place in words.
    pub fn words(&self) -> String {
        match (&self.object, &self.material) {
            (Some(object), Some(material)) => {
                format!("material `{material}` of object `{object}`")
            }
            (Some(object), None) => format!("object `{object}`"),
            (None, Some(material)) => format!("material `{material}`"),
            (None, None) => "the model".to_owned(),
        }
    }
}

/// The parts that some changes say and that the model does not have.
pub fn gone(places: &Places, changes: &Changes) -> Vec<Gone> {
    let gone = |lost: Lost| Gone {
        part: Part::from(&lost.part),
        likely: lost.likely.first().map(|it| Part::from(&it.part)),
    };
    lost(places, &[changes]).into_iter().map(gone).collect()
}

/// The variants of a model, by its real path, in the project of the opened folder. Nothing that
/// cannot be read stops the rest: it is said.
pub fn of_model(folder: &Folder, real: &Path, places: &Places) -> OfModel {
    let mut of_model = OfModel::default();
    let listed = Variants::of(folder).and_then(|variants| {
        let listed = variants.of_model(real)?;
        Ok((variants, listed))
    });
    let (variants, listed) = match listed {
        Ok(listed) => listed,
        Err(why) => {
            of_model.unread.push(Unread {
                file: VARIANTS.to_owned(),
                message: why.to_string(),
            });
            return of_model;
        }
    };
    let unread = listed.unread.into_iter().map(|(path, why)| Unread {
        file: from_root(&variants, &path),
        message: why.to_string(),
    });
    of_model.unread.extend(unread);
    if listed.variants.is_empty() {
        return of_model;
    }
    // The trials only say whether there is one: without them, the variants are listed all the same.
    let tried = trials().and_then(|trials| match trials.list(folder) {
        Ok(tried) => Some(tried),
        Err(error) => {
            let what = format!("the trials cannot be read: {error}");
            output::message_line("warning", None, Some("trial"), &what);
            None
        }
    });
    for summary in listed.variants {
        let variant = match variants.open(&summary.file) {
            Ok(variant) => variant,
            // Removed meanwhile.
            Err(VariantError::NotThere) => continue,
            Err(why) => {
                of_model.unread.push(Unread {
                    file: file_of(&summary.file),
                    message: why.to_string(),
                });
                continue;
            }
        };
        let changes = &variant.changes;
        let said = changes.iter().map(|(target, _)| target);
        let said: BTreeSet<&Target> = said.chain(changes.layered().map(|(it, _)| it)).collect();
        let has_trial = tried.as_ref().is_some_and(|tried| {
            let mut of_it = tried.of(real).iter();
            of_it.any(|it| {
                let tried = it.variant.as_ref();
                tried.is_some_and(|tried| tried.file == variant.file)
            })
        });
        of_model.variants.push(Entry {
            file: format!("{}{ENDING}", variant.file),
            changes: said.len(),
            lost: gone(places, changes),
            name: variant.name,
            has_trial,
        });
    }
    of_model
}

/// A variant whose model is not there any more.
#[derive(Serialize)]
pub struct WithoutModel {
    pub name: String,
    /// The file of the variant, from the root of the project.
    pub file: String,
    /// Where its model was, from the opened folder.
    pub model: String,
}

/// The variants of the project of a folder, listed once for all the models that are checked.
#[derive(Default)]
pub struct OfFolder {
    variants: Option<Variants>,
    /// By the real path of their model.
    of_models: HashMap<PathBuf, Vec<Summary>>,
    /// Those of the models that are not in the opened folder, where they should be.
    pub without_model: Vec<WithoutModel>,
    /// The files that are not understood, by their path from the root of the project.
    unread: BTreeMap<String, String>,
}

impl OfFolder {
    /// Only the first lines of each file are read, and no model is.
    pub fn list(folder: &Folder) -> Self {
        let mut of_folder = Self::default();
        let listed = Variants::of(folder).and_then(|variants| {
            let listed = variants.list()?;
            Ok((variants, listed))
        });
        let (variants, listed) = match listed {
            Ok(listed) => listed,
            Err(why) => {
                of_folder
                    .unread
                    .insert(VARIANTS.to_owned(), why.to_string());
                return of_folder;
            }
        };
        for (path, why) in &listed.unread {
            let file = from_root(&variants, path);
            of_folder.unread.insert(file, why.to_string());
        }
        if listed.cut {
            let why = "there are too many files: some were not seen";
            of_folder.unread.insert(VARIANTS.to_owned(), why.to_owned());
        }
        for summary in listed.variants {
            if let Ok(real) = fs::canonicalize(&summary.model) {
                of_folder.of_models.entry(real).or_default().push(summary);
                continue;
            }
            // Only a model that was to be found among those checked is missed.
            let is_inside = summary.model.starts_with(folder.root());
            let found = folder.locate(&summary.model);
            if is_inside && matches!(found, Err(FolderError::NotFound)) {
                of_folder.without_model.push(WithoutModel {
                    file: file_of(&summary.file),
                    model: facts::relative(folder, &summary.model),
                    name: summary.name,
                });
            }
        }
        of_folder.variants = Some(variants);
        of_folder
    }

    /// The variants of a model, with their changes. One that is not understood is noted.
    pub fn open(&mut self, model: &Path) -> Vec<(Summary, Variant)> {
        let mut open = Vec::new();
        let Some(variants) = &self.variants else {
            return open;
        };
        // A model without any variant asks nothing of the disk.
        if self.of_models.is_empty() {
            return open;
        }
        let real = fs::canonicalize(model).ok();
        let of_model = real.and_then(|real| self.of_models.get(&real));
        for summary in of_model.into_iter().flatten() {
            match variants.open(&summary.file) {
                Ok(variant) => open.push((summary.clone(), variant)),
                // Removed meanwhile.
                Err(VariantError::NotThere) => {}
                Err(why) => {
                    self.unread.insert(file_of(&summary.file), why.to_string());
                }
            }
        }
        open
    }

    /// The files that are not understood, each one once.
    pub fn unread(&mut self) -> Vec<Unread> {
        let unread = std::mem::take(&mut self.unread).into_iter();
        unread
            .map(|(file, message)| Unread { file, message })
            .collect()
    }
}

/// The path of the file of a variant from the root of the project.
fn file_of(file: &str) -> String {
    format!("{VARIANTS}/{file}{ENDING}")
}

fn from_root(variants: &Variants, path: &Path) -> String {
    match Folder::open(variants.root()) {
        Ok(root) => facts::relative(&root, path),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

/// The variant of a model that was asked for, by its name or by its file, with or without
/// `.toml`. A file that ends so is one that is meant; otherwise a name and a file both count, and
/// two variants are refused.
pub fn named(folder: &Folder, model: &Path, real: &Path, given: &str) -> Result<Variant, Failure> {
    let refused = |why: VariantError| not_understood(model, why.to_string());
    let variants = Variants::of(folder).map_err(refused)?;
    let listed = variants.of_model(real).map_err(refused)?;
    let all = &listed.variants;
    let by_file = |file: &str| all.iter().filter(|it| it.file == file).collect::<Vec<_>>();
    let mut found = given.strip_suffix(ENDING).map(by_file).unwrap_or_default();
    if found.is_empty() {
        let name = name_of(given);
        let is_it = |it: &&Summary| it.file == given || name.as_ref() == Some(&it.name);
        found = all.iter().filter(is_it).collect();
    }
    match found[..] {
        [one] => variants.open(&one.file).map_err(|why| {
            let what = format!("the variant {}{ENDING}: {why}", one.file);
            not_understood(model, what)
        }),
        [] => Err(none_of_it(model, given, &listed.variants, &listed.unread)),
        _ => {
            let each = found.iter();
            let each: Vec<_> = each
                .map(|it| format!("--variant {}", word(&it.file)))
                .collect();
            let what = format!(
                "{} variants of this model are `{given}`: give one by its file, {}",
                found.len(),
                each.join(" or ")
            );
            Err(Failure::usage_of(model, what))
        }
    }
}

fn none_of_it(
    model: &Path,
    given: &str,
    all: &[Summary],
    unread: &[(PathBuf, VariantError)],
) -> Failure {
    // A file that is asked for and is not understood is not one that is missing.
    let stem = given.strip_suffix(ENDING).unwrap_or(given);
    let file = format!("{stem}{ENDING}");
    let damaged = unread.iter().find(|(path, _)| {
        path.file_name()
            .is_some_and(|name| name.to_str() == Some(file.as_str()))
    });
    if let Some((_, why)) = damaged {
        return not_understood(model, format!("the variant {file}: {why}"));
    }
    let mut what = format!("this model has no variant `{given}`");
    if all.is_empty() {
        what.push_str(": it has none");
    } else {
        let names = all.iter().take(MOST_NAMED);
        let names: Vec<_> = names.map(|it| format!("`{}`", it.name)).collect();
        what.push_str(&format!(". It has {}", names.join(", ")));
        if all.len() > MOST_NAMED {
            what.push_str(&format!(" and {} more", all.len() - MOST_NAMED));
        }
    }
    if !unread.is_empty() {
        let count = unread.len();
        let files = match count {
            1 => "1 file of a variant is not understood: `ka inspect` says it".to_owned(),
            _ => format!("{count} files of variants are not understood: `ka inspect` says them"),
        };
        what.push_str(&format!(". {files}"));
    }
    Failure::usage_of(model, what)
}

fn not_understood(model: &Path, what: String) -> Failure {
    Failure::of_kind(Code::Unreadable, "not_understood", Some(model), what)
}

/// The file of a variant as it is typed in a shell.
fn word(file: &str) -> String {
    let file = format!("{file}{ENDING}");
    let is_plain = |c: char| c.is_alphanumeric() || matches!(c, '.' | '_' | '-');
    if file.chars().all(is_plain) {
        file
    } else {
        format!("'{}'", file.replace('\'', r"'\''"))
    }
}

/// The lines of the text of `inspect`: none for a model without a variant.
pub fn lines(variants: &[Entry]) -> Vec<Vec<String>> {
    let rows = variants.iter().map(|variant| {
        let mut has = vec![match variant.changes {
            1 => "1 change".to_owned(),
            count => format!("{count} changes"),
        }];
        match variant.lost.len() {
            0 => {}
            1 => has.push("1 part gone".to_owned()),
            count => has.push(format!("{count} parts gone")),
        }
        if variant.has_trial {
            has.push("a trial".to_owned());
        }
        vec![shown(&variant.name), shown(&variant.file), has.join("; ")]
    });
    rows.collect()
}

/// The line of a part that is gone.
pub fn line(gone: &Gone) -> String {
    let mut line = format!("gone: {}", gone.part.words());
    if let Some(likely) = &gone.likely {
        line.push_str(&format!("; it may be {}", likely.words()));
    }
    shown(&line)
}
