//! `ka variants`, and what the other commands say of the variants of a model: the list of `inspect`,
//! and the one that `render` is asked for.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use kassets_core::changes::{Changes, Known, Lost, Places, Target, lost_but};
use kassets_core::exports::Exports;
use kassets_core::folder::FolderError;
use kassets_core::project;
use kassets_core::references::{REFERENCES, References};
use kassets_core::scripts::{SCRIPT, is_helper, is_luau};
use kassets_core::solids::grouped;
use kassets_core::trials::{self, Opened, TrialError, Trials};
use kassets_core::variants::{Summary, VARIANTS, Variant, VariantError, Variants, folded};
use kassets_core::zones::{self, Unfound};
use kassets_core::{Finding, FindingKind, Folder, Model, facts, state};
use kassets_render::thumbnails::Stamp;
use serde::Serialize;

use crate::categories::by_folder;
use crate::ending::{self, Besides, Keep, Reset};
use crate::giving::{self, Give};
use crate::inspect::table;
use crate::named::{
    ENDING, is_file, leads_to, listing, matching, some_of, typed, typed_path, word,
};
use crate::output::{self, Code, Failure, shown};
use crate::tried::changed_in_words;
use crate::validate::listable;

#[derive(Args)]
pub struct Options {
    /// A folder of the project [default: the current one]
    #[arg(long, global = true)]
    folder: Option<PathBuf>,
    #[command(subcommand)]
    change: Option<Change>,
}

#[derive(Subcommand)]
enum Change {
    /// Rename a variant. Its file keeps its own name
    Rename {
        #[arg(value_name = "NAME OR FILE")]
        variant: String,
        #[arg(value_name = "NEW NAME")]
        name: String,
    },
    /// Make another variant, the same under another name
    Duplicate {
        #[arg(value_name = "NAME OR FILE")]
        variant: String,
        /// [default: the same name with the next number, as `Blue 2`]
        #[arg(value_name = "NEW NAME")]
        name: Option<String>,
    },
    /// Delete a variant
    Delete {
        #[arg(value_name = "NAME OR FILE")]
        variant: String,
    },
    /// Give the variants of a model that is gone to another model, or what was set on a part that is gone
    /// to one that is there
    Give(Give),
    /// Keep what is tried on a model under a name, as `Keep` does in the window
    Keep(Keep),
    /// Give up what is tried on a model, and say what it was, as `All as opened` does in the window
    Reset(Reset),
}

/// Where the trials of the user are. None without a home.
pub fn trials() -> Option<Trials> {
    let state = state::path(
        env::var_os("XDG_STATE_HOME").as_deref(),
        env::var_os("HOME").as_deref(),
    );
    state.map(|state| Trials::beside(&state))
}

/// The trial of a model as opened, for a command. When the model has none, the trial of one of its variants that
/// is not there any more becomes it, as `docs/changes.md` says; the others wait for the one of the model to end.
/// Each is told to `say`, in a line, with how it ends. `model` is as it was given.
pub fn trial_of_model(
    trials: &Trials,
    folder: &Folder,
    (model, real): (&Path, &Path),
    say: impl Fn(&str),
) -> Result<Opened, TrialError> {
    let mut opened = trials.open(folder, real)?;
    // When they cannot be read, none is known to be left.
    let listed = trials.list(folder).unwrap_or_default();
    let of_model = listed.of(real);
    let mut has_own = of_model.iter().any(|it| it.variant.is_none());
    let left = of_model.iter().filter_map(|it| it.variant.as_ref());
    for variant in left.filter(|it| !it.is_there) {
        let file = &variant.file;
        let on_left = trials.open_left(folder, real, file)?;
        if let Some(aside) = &on_left.set_aside {
            say(&format!(
                "{}. It is set aside: {}",
                aside.why,
                aside.file.display()
            ));
            continue;
        }
        let model = typed_path(model);
        if !has_own {
            has_own = true;
            say(&format!(
                "what is tried on it is what was tried on its variant {file}{ENDING}, which is not there any \
                 more: ka variants keep {model} <name> keeps it, ka variants reset {model} gives it up"
            ));
            opened = on_left;
            continue;
        }
        let all = changed_in_words(&Changes::default(), &on_left.changes).into_iter();
        let all: Vec<String> = all.map(|(_, what)| what).collect();
        say(&format!(
            "what was tried on its variant {file}{ENDING}, which is not there any more, is what is tried on it \
             once this is kept or given up: {}",
            all.join("; ")
        ));
    }
    Ok(opened)
}

/// The trials of the models of a folder. When they cannot be read, it is said.
fn tried(folder: &Folder) -> Option<trials::Listed> {
    trials().and_then(|trials| match trials.list(folder) {
        Ok(tried) => Some(tried),
        Err(error) => {
            let what = format!("the trials cannot be read: {error}");
            output::message_line("warning", None, Some("trial"), &what);
            None
        }
    })
}

/// Whether something is tried on a variant of a model, by the real path of the model.
fn has_trial(tried: &trials::Listed, real: &Path, file: &str) -> bool {
    let mut of_it = tried.of(real).iter();
    of_it.any(|it| it.variant.as_ref().is_some_and(|it| it.file == file))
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
    /// How many settings of a script it gives.
    pub settings: usize,
    /// How many places it changes.
    pub changes: usize,
    /// The parts it says and that the model does not have.
    pub lost: Vec<Gone>,
    /// The places it gives a pattern and where no texture of a change is worn: nothing changes there.
    pub patterns_alone: Vec<Part>,
    pub has_trial: bool,
}

/// A file of a variant that is not understood: it may be one of any model.
#[derive(Clone, Serialize)]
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
    /// Of that object. Not there for anything else.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
}

impl From<&Target> for Part {
    fn from(target: &Target) -> Self {
        let (object, material, zone) = match target {
            Target::Model => (None, None, None),
            Target::Material(material) => (None, Some(material), None),
            Target::Object(object) => (Some(object), None, None),
            Target::MaterialOf { object, material } => (Some(object), Some(material), None),
            Target::Zone { object, zone } => (Some(object), None, Some(zone)),
        };
        Self {
            object: object.cloned(),
            material: material.cloned(),
            zone: zone.cloned(),
        }
    }
}

impl Part {
    /// The place in words.
    pub fn words(&self) -> String {
        if let (Some(object), Some(zone)) = (&self.object, &self.zone) {
            return format!("zone `{zone}` of object `{object}`");
        }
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

/// The parts that some changes say and that the model does not have. For the model of a script, those
/// that are `known` to come back with other settings are not gone. `places` are those of the model, whose
/// zones are looked for when it does not have them yet.
pub fn gone(model: &Model, places: &Places, known: &Known, changes: &Changes) -> Vec<Gone> {
    let gone = |lost: Lost| Gone {
        part: Part::from(&lost.part),
        likely: lost.likely.first().map(|it| Part::from(&it.part)),
    };
    let lost = lost_of(model, places, known, changes);
    lost.into_iter().map(gone).collect()
}

/// The same, with what was set on each.
pub fn lost_of(model: &Model, places: &Places, known: &Known, changes: &Changes) -> Vec<Lost> {
    let with_zones = with_zones(model, changes);
    let places = with_zones.as_ref().unwrap_or(places);
    lost_but(places, known, &[changes])
}

/// The keys of the changes of a variant that are not known, each at its line.
pub fn unknown_keys(variant: &Variant) -> impl Iterator<Item = Finding> {
    let file = variant.path();
    let keys = variant.not_known().into_iter();
    keys.map(move |(line, what)| {
        let place = line.map_or_else(|| file.clone(), |line| format!("{file}:{line}"));
        Finding::new(FindingKind::UnknownKey, place, what)
    })
}

/// The places of a model with the zones of some changes. None when they have none.
fn with_zones(model: &Model, changes: &Changes) -> Option<Places> {
    match zones::on(model, changes).0 {
        Cow::Borrowed(_) => None,
        Cow::Owned(zoned) => Some(Places::of(&zoned)),
    }
}

/// The places that some changes give a pattern, and where no texture of a change is worn. `places` are those
/// of the model, as for [`gone`].
pub fn patterns_alone(model: &Model, places: &Places, changes: &Changes) -> Vec<Part> {
    // Most say none: their zones are not looked for again.
    if changes.iter().all(|(_, said)| said.pattern.is_none()) {
        return Vec::new();
    }
    let with_zones = with_zones(model, changes);
    let places = with_zones.as_ref().unwrap_or(places);
    let alone = places.patterns_alone(changes);
    alone.iter().map(Part::from).collect()
}

/// What is said of a place that has a pattern and no texture of a change, with what to write.
pub const PATTERN_ALONE: &str = "`pattern` changes nothing without a `texture` of a change: write the \
    texture beside it, as `texture = { color = \"wood.png\" }`, or change the pattern in the model";

/// What was not found of a zone, in words.
pub fn unfound(unfound: &Unfound) -> String {
    format!("{}: {}", Part::from(&unfound.zone).words(), unfound.what)
}

/// The variants of a model, by its real path, in the project of the opened folder. Nothing that
/// cannot be read stops the rest: it is said. `known` says what only sleeps, in the model of a script.
pub fn of_model(
    folder: &Folder,
    real: &Path,
    (model, places): (&Model, &Places),
    mut known: impl FnMut(&Changes) -> Known,
) -> OfModel {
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
    let tried = tried(folder);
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
        let has_trial = tried
            .as_ref()
            .is_some_and(|it| has_trial(it, real, &variant.file));
        of_model.variants.push(Entry {
            file: format!("{}{ENDING}", variant.file),
            settings: changes.choices().len(),
            changes: said.len(),
            lost: gone(model, places, &known(changes), changes),
            patterns_alone: patterns_alone(model, places, changes),
            name: variant.name,
            has_trial,
        });
    }
    of_model
}

/// The name of a variant in a sentence. Two of the same name are told apart by their files.
pub fn called(summary: &Summary, variant: &Variant) -> String {
    let mut name = format!("`{}`", shown(&variant.name));
    if summary.has_twin {
        name.push_str(&format!(" ({}{ENDING})", shown(&summary.file)));
    }
    name
}

/// What names a model that is not there any more: a variant, or a reference, the record of an export
/// or a line of `[categories]` that names a script.
#[derive(Clone, Serialize)]
pub struct WithoutModel {
    /// `variant`, `reference`, `export` or `category`.
    pub of: &'static str,
    /// Its name, or the name of the record, or the category.
    pub name: String,
    /// The file that names it, from the root of the project.
    pub file: String,
    /// Where its model was, from the opened folder.
    pub model: String,
    /// The script of the same name that is there, from the opened folder: the model of a helper of
    /// before, which became a `.kasset`.
    pub beside: Option<String>,
}

impl WithoutModel {
    fn of(of: &'static str, folder: &Folder, (name, file): (String, String), model: &Path) -> Self {
        let script = model.with_extension(SCRIPT);
        let is_beside = is_helper(model) && folder.locate(&script).is_ok();
        Self {
            of,
            name,
            file,
            model: facts::relative(folder, model),
            beside: is_beside.then(|| facts::relative(folder, &script)),
        }
    }

    /// What is said of it, after its file.
    pub fn what(&self) -> String {
        let gone = format!(
            "the {} `{}` names a model that is not there: {}",
            self.of, self.name, self.model
        );
        match &self.beside {
            Some(beside) => format!("{gone}, and {beside} is: a model is a .kasset file"),
            None => gone,
        }
    }
}

/// Whether a model of the opened folder is not there.
fn is_gone(folder: &Folder, model: &Path) -> bool {
    model.starts_with(folder.root()) && matches!(folder.locate(model), Err(FolderError::NotFound))
}

/// The references, the records of exports and the lines of `[categories]` that name a script of the
/// opened folder that is not there. Those of the variants are found as they are listed. What cannot be
/// read is said elsewhere.
pub fn others_without_model(folder: &Folder) -> Vec<WithoutModel> {
    let mut gone = Vec::new();
    let is_gone_script = |model: &Path| is_luau(model) && is_gone(folder, model);
    let references = References::of(folder).and_then(|references| references.list());
    for reference in references
        .map(|listed| listed.references)
        .unwrap_or_default()
    {
        if is_gone_script(&reference.model) {
            let file = format!("{REFERENCES}/{}.toml", reference.file);
            let said = (reference.name.clone(), file);
            gone.push(WithoutModel::of(
                "reference",
                folder,
                said,
                &reference.model,
            ));
        }
    }
    if let Ok(exports) = Exports::of(folder)
        && let Ok(listed) = exports.list()
    {
        for export in listed.exports {
            let model = exports.root().join(&export.script);
            if is_gone_script(&model) {
                let said = (export.record.clone(), export.record_path());
                gone.push(WithoutModel::of("export", folder, said, &model));
            }
        }
    }
    for (place, category) in project::read(folder).unwrap_or_default().iter() {
        let model = folder.root().join(place);
        if !place.ends_with('/') && is_gone_script(&model) {
            let said = (category.to_owned(), project::FILE.to_owned());
            gone.push(WithoutModel::of("category", folder, said, &model));
        }
    }
    gone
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
                let said = (summary.name, file_of(&summary.file));
                let gone = WithoutModel::of("variant", folder, said, &summary.model);
                of_folder.without_model.push(gone);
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

    /// What the variants of a model are, without opening them: as long as it is the same, so are they.
    pub fn stamps(&self, model: &Path) -> Vec<(Summary, Stamp)> {
        let Some(variants) = self
            .variants
            .as_ref()
            .filter(|_| !self.of_models.is_empty())
        else {
            return Vec::new();
        };
        let real = fs::canonicalize(model).ok();
        let of_model = real.and_then(|real| self.of_models.get(&real));
        let all = of_model.into_iter().flatten().map(|summary| {
            let file = variants.root().join(file_of(&summary.file));
            (summary.clone(), Stamp::of(&file))
        });
        all.collect()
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
/// two variants are refused. `option` is the one that asks for it.
pub fn named(
    folder: &Folder,
    model: &Path,
    real: &Path,
    given: &str,
    option: &str,
) -> Result<Variant, Failure> {
    let refused = |why: VariantError| not_understood(model, why.to_string());
    let variants = Variants::of(folder).map_err(refused)?;
    let listed = variants.of_model(real).map_err(refused)?;
    let mut found = matching(&listed.variants, given, |it| (&it.file, &it.name));
    if found.is_empty() {
        // As names are compared when a variant is made, once none is the very one.
        let name = folded(given.trim());
        let alike = listed.variants.iter().filter(|it| folded(&it.name) == name);
        let alike: Vec<&Summary> = alike.collect();
        if alike.len() == 1 {
            found = alike;
        }
    }
    match found[..] {
        [one] => variants.open(&one.file).map_err(|why| {
            let what = format!("the variant {}{ENDING}: {why}", one.file);
            not_understood(model, what)
        }),
        [] => {
            let says = inspecting(folder, model, real);
            Err(none_of_it(
                model,
                given,
                &listed.variants,
                (&listed.unread[..], says.as_str()),
            ))
        }
        _ => {
            let each = found.iter();
            let each: Vec<_> = each
                .map(|it| format!("{option} {}", word(&it.file)))
                .collect();
            let what = format!(
                "{} variants of this model are `{given}`: give one by its file, {}",
                grouped(found.len() as u64),
                each.join(" or ")
            );
            Err(Failure::usage_of(model, what))
        }
    }
}

/// The command that says what is wrong with the files of a model, as it is typed from the current folder.
fn inspecting(folder: &Folder, model: &Path, real: &Path) -> String {
    let root = project::root_of(folder);
    let mut said = format!("ka inspect {}", typed_path(model));
    if !real.parent().is_some_and(|beside| leads_to(beside, root)) {
        said.push_str(&format!(" --folder {}", typed(&root.to_string_lossy())));
    }
    said
}

/// `says` is the command that says what is wrong with those that are `unread`.
fn none_of_it(
    model: &Path,
    given: &str,
    all: &[Summary],
    (unread, says): (&[(PathBuf, VariantError)], &str),
) -> Failure {
    // A file that is asked for and is not understood is not one that is missing.
    if let Some((path, why)) = unread.iter().find(|(path, _)| is_file(path, given)) {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        return not_understood(model, format!("the variant {file}: {why}"));
    }
    let mut what = format!("this model has no variant `{given}`");
    if all.is_empty() {
        what.push_str(": it has none");
    } else {
        let names = some_of(all.iter().map(|it| it.name.as_str()));
        what.push_str(&format!(". It has {names}"));
    }
    if !unread.is_empty() {
        let count = unread.len();
        let files = match count {
            1 => format!("1 file of a variant is not understood: `{says}` says it"),
            _ => format!(
                "{} files of variants are not understood: `{says}` says them",
                grouped(count as u64)
            ),
        };
        what.push_str(&format!(". {files}"));
    }
    Failure::usage_of(model, what)
}

fn not_understood(model: &Path, what: String) -> Failure {
    Failure::of_kind(Code::Unreadable, "not_understood", Some(model), what)
}

/// The lines of the text of `inspect`: none for a model without a variant.
pub fn lines(variants: &[Entry]) -> Vec<Vec<String>> {
    let rows = variants.iter().map(|variant| {
        let mut has = Vec::new();
        match variant.settings {
            0 => {}
            1 => has.push("1 setting".to_owned()),
            count => has.push(format!("{} settings", grouped(count as u64))),
        }
        match variant.changes {
            0 if !has.is_empty() => {}
            1 => has.push("1 change".to_owned()),
            count => has.push(format!("{} changes", grouped(count as u64))),
        }
        match variant.lost.len() {
            0 => {}
            1 => has.push("1 part gone".to_owned()),
            count => has.push(format!("{} parts gone", grouped(count as u64))),
        }
        match variant.patterns_alone.len() {
            0 => {}
            1 => has.push("1 pattern that changes nothing".to_owned()),
            count => has.push(format!(
                "{} patterns that change nothing",
                grouped(count as u64)
            )),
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

/// A variant as `ka variants` lists it.
#[derive(Serialize)]
pub(crate) struct Kept {
    /// Its model, by the folder given, or the whole path when it is not in that folder.
    model: String,
    name: String,
    /// The name of its file, as `--variant` takes it.
    file: String,
    /// Whether the model is there.
    is_there: bool,
}

#[derive(Serialize)]
pub(crate) struct Listing {
    /// Where they are, said as the models are.
    folder: String,
    /// By model, then by name.
    variants: Vec<Kept>,
    unread: Vec<Unread>,
    /// Whether every file was looked at.
    complete: bool,
}

#[derive(Serialize)]
struct Changed {
    /// `written`, `removed` or `unchanged`.
    action: &'static str,
    /// The file of the variant, said as `folder` is.
    file: String,
    /// What it is now, or was before it was removed.
    variant: Kept,
    /// After `keep`.
    #[serde(flatten)]
    besides: Option<Besides>,
    #[serde(flatten)]
    listing: Listing,
}

const UNCHANGED: &str = "unchanged";

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    let folder = listable(options.folder.as_deref())?;
    let variants = Variants::of(&folder);
    let project = Project {
        variants: variants.map_err(|why| failed(Path::new(VARIANTS), &why, "unreadable"))?,
        folder,
        given: options.folder.as_deref(),
    };
    let Some(change) = &options.change else {
        let listing = project.list()?;
        warn(&listing);
        return Ok(if json {
            output::print_document(&listing, Code::Done)
        } else {
            output::print(&text(&listing), Code::Done)
        });
    };
    let mut besides = None;
    let (variant, action) = match change {
        Change::Rename { variant, name } => project.rename(variant, name)?,
        Change::Duplicate { variant, name } => project.duplicate(variant, name.as_deref())?,
        Change::Delete { variant } => project.delete(variant)?,
        Change::Give(asked) => return giving::run(asked, &project, json),
        Change::Keep(asked) => {
            let (kept, also) = ending::keep(asked, &project)?;
            besides = Some(also);
            (kept, "written")
        }
        Change::Reset(asked) => return ending::reset(asked, &project, json),
    };
    let listing = project.list()?;
    warn(&listing);
    let file = project.said(&variant.file);
    if json {
        let body = Changed {
            action,
            file,
            variant: project.kept(&variant),
            besides,
            listing,
        };
        return Ok(output::print_document(&body, Code::Done));
    }
    if action == UNCHANGED {
        return Ok(output::print("nothing to change\n", Code::Done));
    }
    let row = table(vec![row(&project.kept(&variant))]).concat();
    let mut text = format!("{}\n{action}: {}\n", row.trim(), shown(&file));
    text.extend(besides.iter().map(Besides::lines));
    Ok(output::print(&text, Code::Done))
}

/// The variants of the project a folder is in, and how that folder was given.
pub(crate) struct Project<'a> {
    pub variants: Variants,
    pub folder: Folder,
    pub given: Option<&'a Path>,
}

impl Project<'_> {
    pub fn by_folder(&self, path: PathBuf) -> String {
        let path = by_folder(path, &self.folder, self.given);
        path.to_string_lossy().into_owned()
    }

    /// The file of a variant, as it is said.
    pub fn said(&self, file: &str) -> String {
        self.by_folder(self.variants.root().join(file_of(file)))
    }

    /// Files that are not understood, as they are said.
    pub fn unread(&self, unread: Vec<(PathBuf, VariantError)>) -> Vec<Unread> {
        let unread = unread.into_iter().map(|(path, why)| Unread {
            file: self.by_folder(path),
            message: why.to_string(),
        });
        unread.collect()
    }

    pub fn list(&self) -> Result<Listing, Failure> {
        let folder = self.by_folder(self.variants.root().join(VARIANTS));
        let listed = self.variants.list();
        let listed = listed.map_err(|why| failed(Path::new(&folder), &why, "unreadable"))?;
        let variants = listed.variants.into_iter().map(|it| Kept {
            model: self.by_folder(it.model),
            name: it.name,
            file: format!("{}{ENDING}", it.file),
            is_there: it.is_there,
        });
        Ok(Listing {
            folder,
            variants: variants.collect(),
            unread: self.unread(listed.unread),
            complete: !listed.cut,
        })
    }

    fn kept(&self, variant: &Variant) -> Kept {
        Kept {
            model: self.by_folder(variant.model.clone()),
            name: variant.name.clone(),
            file: format!("{}{ENDING}", variant.file),
            is_there: variant.model.exists(),
        }
    }

    /// The variant that was asked for, of whatever model: by its name or by its file, with or without
    /// `.toml`, or by its name without accents and capitals once none is the very one. Two that have the
    /// name are refused.
    fn find(&self, given: &str) -> Result<Variant, Failure> {
        let listed = self.variants.list();
        let mut listed = listed.map_err(|why| failed(Path::new(VARIANTS), &why, "unreadable"))?;
        let mut found = matching(&listed.variants, given, |it| (&it.file, &it.name));
        if found.is_empty() {
            let name = folded(given.trim());
            found = listed
                .variants
                .iter()
                .filter(|it| folded(&it.name) == name)
                .collect();
        }
        match found[..] {
            [one] => {
                let opened = self.variants.open(&one.file);
                let file = self.said(&one.file);
                return opened.map_err(|why| failed(Path::new(&file), &why, "unreadable"));
            }
            [] => {}
            _ => {
                let mut each = found.iter().map(|it| {
                    let model = self.by_folder(it.model.clone());
                    format!("{} (of {model})", word(&it.file))
                });
                let some: Vec<String> = each.by_ref().take(MOST_TOLD).collect();
                let more = match each.len() {
                    0 => String::new(),
                    more => format!(" or {} more", grouped(more as u64)),
                };
                let what = format!(
                    "{} variants are `{given}`: give one by its file, {}{more}",
                    grouped(found.len() as u64),
                    some.join(" or ")
                );
                return Err(Failure::usage(what));
            }
        }
        // A file that is asked for and is not understood is not one that is missing.
        let is_it = |(path, _): &(PathBuf, VariantError)| is_file(path, given);
        if let Some(at) = listed.unread.iter().position(is_it) {
            let (path, why) = listed.unread.swap_remove(at);
            return Err(failed(Path::new(&self.by_folder(path)), &why, "unreadable"));
        }
        let mut what = format!("no variant is `{given}`");
        if listed.variants.is_empty() {
            what.push_str(": the project keeps none");
        } else {
            let names = some_of(listed.variants.iter().map(|it| it.name.as_str()));
            what.push_str(&format!(". The project keeps {names}"));
        }
        if !listed.unread.is_empty() {
            let count = listed.unread.len();
            what.push_str(&format!(
                ". Files that are not understood: {}, and {} says them",
                grouped(count as u64),
                listing("variants", self.variants.root())
            ));
        }
        Err(Failure::usage(what))
    }
}

/// How many files a message says.
const MOST_TOLD: usize = 4;

/// The variant that was changed, as it is now or was, and the word of what was done.
type Made = Result<(Variant, &'static str), Failure>;

impl Project<'_> {
    fn refused(&self, variant: &Variant, why: &VariantError) -> Failure {
        failed(Path::new(&self.said(&variant.file)), why, "unwritable")
    }

    fn rename(&self, given: &str, name: &str) -> Made {
        let variant = self.find(given)?;
        let renamed = self.variants.rename(&variant, name);
        let renamed = renamed.map_err(|why| self.refused(&variant, &why))?;
        let is_same = renamed.name == variant.name;
        Ok((renamed, if is_same { UNCHANGED } else { "written" }))
    }

    fn duplicate(&self, given: &str, name: Option<&str>) -> Made {
        let (variant, variants) = (self.find(given)?, &self.variants);
        let copy = match name {
            Some(name) => variants.duplicate(&variant, name),
            None => variants
                .free_name(&variant)
                .and_then(|name| variants.duplicate(&variant, &name)),
        };
        Ok((copy.map_err(|why| self.refused(&variant, &why))?, "written"))
    }

    fn delete(&self, given: &str) -> Made {
        let variant = self.find(given)?;
        let real = fs::canonicalize(&variant.model);
        let real = real.unwrap_or_else(|_| variant.model.clone());
        let tried = tried(&self.folder);
        let deleted = self.variants.delete(&variant);
        deleted.map_err(|why| self.refused(&variant, &why))?;
        if tried.is_some_and(|it| has_trial(&it, &real, &variant.file)) {
            let what = "what was tried on it and not kept is found again if the file comes back";
            let file = self.said(&variant.file);
            output::message_line("warning", Some(&file), None, what);
        }
        Ok((variant, "removed"))
    }
}

/// `on_disk` is the word for what the disk refuses.
pub(crate) fn failed(file: &Path, why: &VariantError, on_disk: &str) -> Failure {
    let kind = match why {
        VariantError::Taken(_) | VariantError::NotAName => {
            return Failure::usage(why.to_string());
        }
        VariantError::Text(_) | VariantError::Model(_) | VariantError::NotUtf8 => "not_understood",
        _ => on_disk,
    };
    Failure::of_kind(Code::Unreadable, kind, Some(file), why.to_string())
}

pub(crate) fn warn(listing: &Listing) {
    for unread in &listing.unread {
        output::message_line("warning", Some(&unread.file), None, &unread.message);
    }
    if !listing.complete {
        let what = "there are too many files: some were not looked at";
        output::message_line("warning", Some(&listing.folder), None, what);
    }
}

fn row(variant: &Kept) -> Vec<String> {
    let mut row = vec![
        shown(&variant.model),
        shown(&variant.name),
        shown(&variant.file),
    ];
    if !variant.is_there {
        row.push("the model is not there".to_owned());
    }
    row
}

fn text(listing: &Listing) -> String {
    if listing.variants.is_empty() {
        return "no variant is kept\n".to_owned();
    }
    let rows = table(listing.variants.iter().map(row).collect());
    let rows = rows.iter().map(|row| format!("{}\n", row.trim()));
    rows.collect()
}
