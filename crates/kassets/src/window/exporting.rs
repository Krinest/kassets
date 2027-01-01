//! What the exports of a script ask of the disk and of the scripts, for the background. Nothing here
//! knows of the window.

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use kassets_core::changes::{Changes, Choices, Places};
use kassets_core::exports::{
    Checked, Export, ExportError, Exports, Inputs, Listed, Numbers, Origin, Place, Undo,
    check_format,
};
use kassets_core::project::root_of;
use kassets_core::solids::{Detail, grouped};
use kassets_core::variants::{Variant, Variants};
use kassets_core::{Folder, Limits, export, glb, zones};
use kassets_render::{Scripts, Unread, Untrusted};
use kassets_script::{Asked, Made, ScriptError, ScriptErrorKind, Shown};

use super::said::sentence;
use crate::clips::{self, Clips, Unwritten};
use crate::export::{self as command, entries};
use crate::output::shown;
use crate::picture;
use crate::variants::unfound;

/// An export that is there, whatever its file became.
#[derive(Clone, Debug)]
pub struct Row {
    pub export: Export,
    /// Where it is now, from the root of the project.
    pub file: String,
    pub state: State,
    /// When its file was written.
    pub when: Option<SystemTime>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Current,
    /// It would be made otherwise now: a click makes it again.
    Late,
    /// Somebody has to look at it, and why.
    Untold(String),
}

impl State {
    fn of(checked: &Checked) -> Self {
        let why = match &checked.place {
            Place::There | Place::Moved(_) => match &checked.is_current {
                Ok(true) => return Self::Current,
                Ok(false) => return Self::Late,
                Err(why) => sentence(why),
            },
            Place::Changed => {
                "Something else has written it since it was exported: it is left.".to_owned()
            }
            Place::Several(files) => {
                let files: Vec<String> = files.iter().map(|file| shown(file)).collect();
                format!(
                    "It was moved, and these are the same: {}. Keep one.",
                    files.join(", ")
                )
            }
            Place::Gone => "It is not in the project any more.".to_owned(),
        };
        Self::Untold(why)
    }
}

/// The exports of a script, as they are on the disk.
#[derive(Clone, Debug, Default)]
pub struct Known {
    /// By file.
    pub rows: Vec<Row>,
    /// What keeps some of them from being known.
    pub trouble: Option<String>,
}

impl Known {
    /// Nothing is run nor written.
    pub fn read(folder: &Folder, script: &Path) -> Self {
        let read = || -> Result<Self, String> {
            let exports = Exports::of(folder).map_err(|error| sentence(&error.to_string()))?;
            let listed = exports
                .list()
                .map_err(|error| sentence(&error.to_string()))?;
            let real = folder.locate(script);
            let real = real.map_err(|error| sentence(&error.to_string()))?;
            let inside = real.strip_prefix(exports.root()).ok();
            let Some(script) = inside.and_then(Path::to_str) else {
                return Ok(Self::default());
            };
            let rows = exports.check_of(&listed, script).into_iter();
            let rows = rows.map(|(export, checked)| {
                let file = match &checked.place {
                    Place::Moved(to) => to.clone(),
                    _ => export.file.clone(),
                };
                let known = fs::metadata(exports.whole(&file));
                Row {
                    state: State::of(&checked),
                    when: known.and_then(|known| known.modified()).ok(),
                    file,
                    export,
                }
            });
            let mut rows: Vec<Row> = rows.collect();
            rows.sort_by(|a, b| a.file.cmp(&b.file));
            Ok(Self {
                rows,
                trouble: trouble(&listed),
            })
        };
        read().unwrap_or_else(|why| Self {
            rows: Vec::new(),
            trouble: Some(why),
        })
    }

    /// The detail that the next export of a variant starts from: that of those that are there, which
    /// it would replace, or else the one that is looked at.
    pub fn detail(&self, variant: Option<&str>, looked_at: Detail) -> Detail {
        let there = self.rows.iter().filter(|row| row.when.is_some());
        let mut there = there.filter(|row| row.export.variant.as_deref() == variant);
        let first = there.next().map(|row| row.export.detail);
        match first {
            Some(detail) if there.all(|row| row.export.detail == detail) => detail,
            _ => looked_at,
        }
    }

    /// Those that a click makes again.
    pub fn late(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|row| row.state == State::Late)
    }
}

/// The exports of the whole project, as `ka export --all --check` finds them.
#[derive(Clone, Debug, Default)]
pub struct All {
    /// In the order `ka export --all` makes them. Those it makes are late, and those that its code 3
    /// is for are to be looked at.
    pub rows: Vec<Row>,
    /// The records whose script is not in the project any more: they may be taken away.
    pub orphans: HashSet<String>,
    /// What keeps some of them from being known.
    pub trouble: Option<String>,
    /// The project has a record, read or not.
    pub has_records: bool,
    /// What is to be asked before the scripts of the late ones run, when it is.
    pub locked: Option<Untrusted>,
    /// The root of the project, which the paths of the records go from.
    pub root: PathBuf,
}

impl All {
    /// No script is run, and nothing is written. A file of `numbers` is not read again as long as it
    /// has the same size and the same date.
    pub fn read(folder: &Folder, scripts: &Scripts, numbers: &mut Numbers) -> Self {
        let Ok(exports) = Exports::of(folder) else {
            return Self::default();
        };
        let listed = match exports.list() {
            Ok(listed) => listed,
            Err(error) => {
                return Self {
                    trouble: Some(sentence(&error.to_string())),
                    has_records: true,
                    root: exports.root().to_owned(),
                    ..Self::default()
                };
            }
        };
        let checked = exports.check_with(&listed, numbers);
        let entries = entries(&exports, &listed, &checked);
        let mut orphans = HashSet::new();
        let all = listed.exports.iter().zip(&checked).zip(&entries);
        let rows = all.map(|((export, checked), entry)| {
            let script = exports.whole(&export.script);
            let is_orphan =
                entry.state == command::State::Unknown && fs::symlink_metadata(&script).is_err();
            // Its sentence offers to take the record away.
            if is_orphan || checked.place == Place::Gone {
                orphans.insert(export.record.clone());
            }
            // As the command judges it: the window does not count again.
            let state = match entry.state {
                _ if is_orphan => State::Untold(format!(
                    "Its script, {}, is not in the project any more. Export it again from where \
                     it went, or take its record away.",
                    shown(&export.script)
                )),
                command::State::OutOfDate => State::Late,
                command::State::UpToDate => State::Current,
                command::State::ToLookAt | command::State::Unknown => {
                    State::Untold(sentence(entry.problem.as_deref().unwrap_or_default()))
                }
            };
            let known = fs::metadata(exports.whole(&entry.file));
            Row {
                export: export.clone(),
                file: entry.file.clone(),
                state,
                when: known.and_then(|known| known.modified()).ok(),
            }
        });
        let rows: Vec<Row> = rows.collect();
        let has_late = rows.iter().any(|row| row.state == State::Late);
        Self {
            has_records: !rows.is_empty() || !listed.unread.is_empty() || listed.cut,
            rows,
            orphans,
            trouble: trouble(&listed),
            locked: has_late.then(|| scripts.ask(folder).err()).flatten(),
            root: exports.root().to_owned(),
        }
    }

    /// Those that `ka export --all` makes again, in its order.
    pub fn late(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|row| row.state == State::Late)
    }

    /// The one of this record was made again: it is up to date until the records are read again.
    pub fn written(&mut self, record: &str) {
        let row = self.rows.iter_mut().find(|row| row.export.record == record);
        if let Some(row) = row.filter(|row| row.state == State::Late) {
            row.state = State::Current;
        }
    }
}

/// Takes the record of an export away, and gives what puts it back. Its file stays.
pub fn forget(folder: &Folder, export: &Export) -> Result<Undo, ExportError> {
    Exports::of(folder)?.forget(export)
}

/// The records of the project that are not understood: which script they are of is not known.
fn trouble(listed: &Listed) -> Option<String> {
    if listed.cut {
        return Some("There are too many records: not all the exports are here.".to_owned());
    }
    let (path, why) = listed.unread.first()?;
    let name = shown(&path.file_name().unwrap_or_default().to_string_lossy());
    let more = match listed.unread.len() - 1 {
        0 => String::new(),
        more => format!(" And {} more.", grouped(more as u64)),
    };
    Some(format!(
        "{name} cannot be read: {}{more}",
        sentence(&why.to_string())
    ))
}

/// An export that is asked for, of what is kept.
#[derive(Clone, Debug)]
pub struct Wanted {
    /// The opened folder.
    pub folder: Folder,
    pub script: PathBuf,
    /// The name of the file of the variant.
    pub variant: Option<String>,
    pub detail: Detail,
    /// Where it goes when it is not beside its script.
    pub into: Option<PathBuf>,
    /// The name that was typed, which may be a path. None for the usual one.
    pub name: Option<String>,
}

/// Where an export goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// From the root of the project, whose name comes with it.
    pub file: String,
    pub project: String,
    pub is_beside: bool,
    /// An export is there, whose place it takes.
    pub is_there: bool,
    /// The detail of that export.
    pub was: Option<Detail>,
    /// Why nothing would be written.
    pub refused: Option<String>,
}

/// What an export is made with, and what it is made of.
struct Origins<'a> {
    exports: &'a Exports,
    variant: Option<&'a Variant>,
}

impl Wanted {
    /// Nothing is run nor written: it is said before the export is asked for.
    pub fn target(&self) -> Target {
        let mut target = Target {
            file: String::new(),
            project: String::new(),
            is_beside: true,
            is_there: false,
            was: None,
            refused: None,
        };
        if let Err(why) = self.look_at(&mut target) {
            target.refused = Some(why);
        }
        target
    }

    fn look_at(&self, target: &mut Target) -> Result<(), String> {
        let (project, exports) = project_of(&self.folder)?;
        let variant = variant_of(&project, self.variant.as_deref())?;
        let origins = Origins {
            exports: &exports,
            variant: variant.as_ref(),
        };
        let script = self.folder.locate(&self.script);
        let script = script.map_err(|error| sentence(&error.to_string()))?;
        // Only what says whose it is: the script has not run.
        let inputs = Inputs {
            script: &script,
            variant: variant.as_ref(),
            settings: &Choices::default(),
            detail: self.detail,
            files: &[],
        };
        let origin = exports.origin(&inputs).map_err(said)?;
        let name = exports.root().file_name().unwrap_or_default();
        target.project = name.to_string_lossy().into_owned();
        let mut say = |file: &str| {
            target.is_beside = exports.whole(file).parent() == script.parent();
            target.file = file.to_owned();
        };
        let file = self.file(&origins, &script)?;
        say(&file);
        let (file, before) = exports
            .target(&origin, &file, self.is_named())
            .map_err(said)?;
        say(&file);
        let is_there = fs::symlink_metadata(exports.whole(&file)).is_ok();
        let Some(before) = before else {
            return match is_there {
                true => Err(said(ExportError::Foreign(file))),
                false => Ok(()),
            };
        };
        target.is_there = is_there;
        target.was = is_there.then_some(before.detail);
        let alone = Listed {
            exports: vec![before],
            ..Listed::default()
        };
        // It is looked for where the record says: one that was moved is where it was exported to.
        let is_ours = alone.exports[0].file != file
            || !is_there
            || exports.check(&alone)[0].place == Place::There;
        match is_ours {
            true => Ok(()),
            false => Err(said(ExportError::NotAsWritten(file))),
        }
    }

    fn is_named(&self) -> bool {
        self.into.is_some() || self.name.is_some()
    }

    /// From the root of the project.
    fn file(&self, origins: &Origins, script: &Path) -> Result<String, String> {
        let exports = origins.exports;
        let usual = exports.default_file(script, origins.variant, self.detail);
        if !self.is_named() {
            return usual.map_err(said);
        }
        let name = match &self.name {
            // Nobody has to type the end of the name.
            Some(name) if Path::new(name).extension().is_none() => format!("{name}.glb"),
            Some(name) => name.clone(),
            None => exports
                .default_name(script, origins.variant, self.detail)
                .map_err(said)?,
        };
        // A place that was chosen does not need the usual one, which may not be: as `--to`.
        let folder = match (&self.into, &usual) {
            (Some(into), _) => into.clone(),
            (None, Ok(usual)) => {
                let is_alone = matches!(
                    Path::new(&name).components().collect::<Vec<_>>()[..],
                    [Component::Normal(_)]
                );
                // Its folder, in the folder of the models, may not be there yet.
                if is_alone {
                    let file = match usual.rsplit_once('/') {
                        Some((folder, _)) => format!("{folder}/{name}"),
                        None => name,
                    };
                    check_format(Path::new(&file)).map_err(said)?;
                    return Ok(file);
                }
                let usual = exports.whole(usual);
                usual.parent().unwrap_or(&usual).to_owned()
            }
            (None, Err(_)) => script.parent().unwrap_or(script).to_owned(),
        };
        let file = exports.file_at(&folder.join(name)).map_err(said)?;
        file.ok_or_else(|| {
            "It is out of the project, where nothing would say that it is out of date.".to_owned()
        })
    }
}

/// What a click asks for.
#[derive(Clone, Debug)]
pub enum Order {
    New(Wanted),
    /// The same as its record says, where it is now.
    Again {
        folder: Folder,
        script: PathBuf,
        row: Box<Row>,
    },
}

impl Order {
    /// The name of its record, when it has one.
    pub fn record(&self) -> Option<&str> {
        match self {
            Self::New(_) => None,
            Self::Again { row, .. } => Some(&row.export.record),
        }
    }
}

/// An export that is on the disk.
#[derive(Debug)]
pub struct Exported {
    /// From the root of the project, whose name comes with it.
    pub file: String,
    pub project: String,
    /// What the file does not hold, one sentence each.
    pub lost: Vec<String>,
    /// Empty when it was up to date already.
    pub undo: Undo,
}

/// Makes an export and writes it. None once `go_on` says no: nothing is written then.
pub fn write(
    scripts: &Scripts,
    order: &Order,
    go_on: &(dyn Fn() -> bool + Sync),
) -> Option<Result<Exported, String>> {
    let none = Choices::default();
    let (folder, script, variant, settings, detail) = match order {
        Order::New(it) => (&it.folder, &it.script, &it.variant, &none, it.detail),
        Order::Again {
            folder,
            script,
            row,
        } => {
            let it = &row.export;
            (folder, script, &it.variant, &it.settings, it.detail)
        }
    };
    let work = || -> Result<Option<Exported>, String> {
        let (project, exports) = project_of(folder)?;
        let variant = variant_of(&project, variant.as_deref())?;
        let changes = variant.as_ref().map(|it| it.changes.clone());
        let changes = changes.unwrap_or_default();
        let asked = Asked {
            kept: changes.choices().clone(),
            settings: settings
                .iter()
                .map(|(name, value)| (name.to_owned(), value.clone()))
                .collect(),
            detail,
            ..Asked::default()
        };
        let Some(made) = scripts.make(folder, script, &asked, go_on) else {
            return Ok(None);
        };
        let made = made.map_err(|error| not_made(&error))?;
        // By the same door as the command line: the settings that share its picture are run first,
        // and it is made from what they read too.
        let run = |asked: &Asked| match scripts.make(folder, script, asked, go_on) {
            Some(Ok(it)) => Ok((it.made, it.files)),
            Some(Err(error)) => Err(not_made(&error)),
            None => Err("it is not wanted any more".to_owned()),
        };
        let runs = picture::Runs::of((made.made.picture, &made.made.sharing), detail, run);
        if !go_on() {
            return Ok(None);
        }
        let used = made.files.read().chain(&made.files.missing);
        let files: Vec<PathBuf> = used.cloned().collect();
        let files = match &runs {
            Some(runs) => runs.files.after(files),
            None => files,
        };
        let inputs = Inputs {
            script: &made.script,
            variant: variant.as_ref(),
            settings,
            detail,
            files: &files,
        };
        // First: what changes while the pictures are read is then seen.
        let origin: Origin = exports.origin(&inputs).map_err(said)?;
        let clips = if made.made.clips {
            let not_run = |kind, what: String| ScriptError {
                kind,
                file: made.script.clone(),
                line: None,
                what,
                placed: None,
            };
            let run = |asked: &Asked| match scripts.make(folder, script, asked, go_on) {
                Some(Ok(it)) => Ok((it.made, it.files)),
                Some(Err(Unread::Script(error))) => Err(error),
                Some(Err(error)) => Err(not_run(ScriptErrorKind::NotRun, error.to_string())),
                None => {
                    let what = "it is not wanted any more";
                    Err(not_run(ScriptErrorKind::Stopped, what.to_owned()))
                }
            };
            // A window keeps the cores for what is seen.
            match Clips::of(&made.made, &asked, 1, run) {
                Ok(clips) => clips,
                Err(Unwritten::Stopped) => return Ok(None),
                Err(Unwritten::Refused(why)) => return Err(sentence(&why)),
            }
        } else {
            Clips::default()
        };
        let origin = clips.origin(origin, &exports, &inputs).map_err(said)?;
        let (seen, not_there, beside) = match runs {
            Some(runs) => {
                let name = made
                    .script
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy();
                let shown = Shown::from(&made.made);
                let seen = runs.seen(shown, &name, &changes, &project, go_on);
                if !go_on() {
                    return Ok(None);
                }
                let (seen, beside) = seen.map_err(|why| sentence(&why))?;
                (seen, Vec::new(), beside)
            }
            None => {
                let (model, not_there) = zones::on(&made.made.reading.model, &changes);
                let looks = Places::of(&model).looks(&changes);
                let seen = export::as_seen(&model, &looks, &project, &Limits::default());
                let mut seen = seen.map_err(|error| sentence(&error.to_string()))?;
                seen.say_labels(&made.made.made_of);
                if !made.made.numbers.is_empty() {
                    seen.lost.push(sentence(picture::NO_NUMBERS));
                }
                if picture::has_sign_with_alpha(&made.made.signs) {
                    seen.lost.push(sentence(picture::NO_ALPHA));
                }
                (seen, not_there, picture::Beside::new())
            }
        };
        let (file, before, is_named) = match order {
            Order::Again { row, .. } => (row.file.clone(), Some(row.export.clone()), true),
            Order::New(wanted) => {
                let origins = Origins {
                    exports: &exports,
                    variant: variant.as_ref(),
                };
                let file = wanted.file(&origins, &made.script)?;
                let target = exports.target(&origin, &file, wanted.is_named());
                let (file, before) = target.map_err(said)?;
                (file, before, wanted.is_named())
            }
        };
        if !go_on() {
            return Ok(None);
        }
        let is_new = before.is_none();
        // By the same door as the command line.
        let clips = clips.in_file(&seen.became);
        let model = (&seen.model, &beside[..], &clips[..]);
        let written = exports.write_moving(&origin, &file, before.as_ref(), model);
        let written = written.map_err(said)?;
        let mut lost = seen.lost;
        lost.extend(not_moving(&made.made, &made.folder));
        lost.extend(not_there.iter().map(|it| sentence(&unfound(it))));
        lost.extend(written.lost);
        for name in &written.parts_gone {
            lost.push(format!(
                "The part {} is no longer in it: what an engine gave it by its name is lost.",
                shown(name)
            ));
        }
        // Said once, when the model goes in the folder of the models.
        if !is_named && is_new {
            for before in exports.elsewhere(&origin, &written.export.file) {
                lost.push(format!(
                    "{}, its export of before, stays where it is.",
                    shown(&before)
                ));
            }
        }
        let project = exports.root().file_name().unwrap_or_default();
        Ok(Some(Exported {
            file: written.export.file,
            project: project.to_string_lossy().into_owned(),
            lost,
            undo: written.undo,
        }))
    };
    work().transpose()
}

/// The movements that a file does not hold, in a sentence each.
fn not_moving(made: &Made, folder: &Folder) -> Vec<String> {
    let mut said = clips::left_out(&made.made_of, folder);
    if !made.clips && !made.motions.is_empty() {
        said.push(clips::NONE_ASKED.to_owned());
    }
    said.iter().map(|it| sentence(it)).collect()
}

/// Puts the disk back as it was before some exports.
pub fn take_back(folder: &Folder, undo: &Undo) -> Result<(), ExportError> {
    Exports::of(folder)?.take_back(undo)
}

/// What the file would not hold of what is seen, kept or not. None once `go_on` says no, or when the
/// script gives no model: who exports is told why.
pub fn lost(
    scripts: &Scripts,
    folder: &Folder,
    script: &Path,
    (changes, detail): (&Changes, Detail),
    go_on: &dyn Fn() -> bool,
) -> Option<Vec<String>> {
    let asked = Asked {
        kept: changes.choices().clone(),
        detail,
        ..Asked::default()
    };
    let mut made = scripts.make(folder, script, &asked, go_on)?.ok()?;
    made.made.reading.model.dressed_for(&made.folder, folder);
    let (model, not_there) = zones::on(&made.made.reading.model, changes);
    let looks = Places::of(&model).looks(changes);
    let mut seen = export::as_seen(&model, &looks, folder, &Limits::default()).ok()?;
    seen.say_labels(&made.made.made_of);
    let mut lost = seen.lost;
    lost.extend(not_there.iter().map(|it| sentence(&unfound(it))));
    if go_on() {
        // As the project says its files hold the volumes.
        let exports = Exports::of(folder);
        let volumes = exports.ok().and_then(|it| it.volumes().ok());
        let volumes = volumes.unwrap_or_default();
        lost.extend(glb::lost(&seen.model, volumes).ok()?);
    }
    Some(lost)
}

/// The project a folder is in, and its exports.
fn project_of(folder: &Folder) -> Result<(Folder, Exports), String> {
    let project = Folder::open(root_of(folder));
    let project = project.map_err(|error| sentence(&error.to_string()))?;
    let exports = Exports::of(&project).map_err(|error| sentence(&error.to_string()))?;
    Ok((project, exports))
}

/// As it is on the disk now.
fn variant_of(project: &Folder, file: Option<&str>) -> Result<Option<Variant>, String> {
    let Some(file) = file else {
        return Ok(None);
    };
    let variant = Variants::of(project).and_then(|variants| variants.open(file));
    let variant = variant.map_err(|why| sentence(&format!("the variant {file}.toml: {why}")))?;
    Ok(Some(variant))
}

fn said(error: ExportError) -> String {
    sentence(&error.to_string())
}

fn not_made(error: &Unread) -> String {
    match error {
        Unread::Script(error) => match error.line {
            Some(line) => {
                let file = shown(&error.file.to_string_lossy());
                format!("Line {line} of {file}: {}", sentence(&error.what))
            }
            None => sentence(&error.what),
        },
        Unread::File(_) | Unread::Untrusted(_) => sentence(&error.to_string()),
    }
}

/// When a file was written, in a few words.
pub fn ago(when: SystemTime, now: SystemTime) -> String {
    const MINUTE: u64 = 60;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    // A clock that was put back says nothing.
    let seconds = now.duration_since(when).unwrap_or_default().as_secs();
    match seconds {
        0..MINUTE => "now".to_owned(),
        MINUTE..HOUR => format!("{} min ago", seconds / MINUTE),
        HOUR..DAY => format!("{} h ago", seconds / HOUR),
        _ => match seconds / DAY {
            1 => "1 day ago".to_owned(),
            days => format!("{} days ago", grouped(days)),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_date_is_said_in_a_few_words() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1 << 30);
        for (seconds, words) in [
            (0, "now"),
            (59, "now"),
            (60, "1 min ago"),
            (3_599, "59 min ago"),
            (3_600, "1 h ago"),
            (86_399, "23 h ago"),
            (86_400, "1 day ago"),
            (864_000, "10 days ago"),
        ] {
            assert_eq!(ago(now - Duration::from_secs(seconds), now), words);
        }
        assert_eq!(ago(now + Duration::from_secs(90), now), "now");
    }
}
