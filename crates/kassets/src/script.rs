//! A script, as the commands run it: the one that was named, or one of a project whose scripts may
//! run. What is wrong with it is said by its line.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::slice;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use kassets_core::changes::{Changes, Known, Places};
use kassets_core::facts::{self, Facts, SourceFacts};
use kassets_core::made_of::{MadeOf, ValueFrom};
use kassets_core::motions::{Motion, Noted};
use kassets_core::report::{ScriptLine, Side};
use kassets_core::solids::{Detail, grouped};
use kassets_core::times;
use kassets_core::trust::Runnable;
use kassets_core::typed::Typed;
use kassets_core::{Folder, Reading};
use kassets_render::Scripts;
use kassets_script::motions::{Runs, Unnoted, note};
use kassets_script::{
    Asked, Chosen, Files, Given, Limits, Lines, Made, ScriptError, ScriptErrorKind, SettingKind,
    Sleeping, Stop, model, plain,
};
use serde::Serialize;
use serde_json::Value;

use crate::engine;
use crate::inspect::open;
use crate::kept_motions::Kept;
use crate::output::{Code, Failure, shown};

/// The words of Luau that name nothing. `continue`, `type` and `export` may.
pub const RESERVED: [&str; 21] = [
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in", "local",
    "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
];

/// How many words of a choice the text says.
const MOST_WORDS: usize = 8;

/// How many settings that a source was not given the text says.
const MOST_NOT_GIVEN: usize = 8;

/// How many settings of a run a line of `KASSETS_TIMES` says: a variant may give a hundred.
const MOST_TIMED: usize = 4;

pub struct Script {
    runnable: Runnable,
    /// As it was given to the command.
    given: PathBuf,
    /// Beside a window: the turns that its scripts take, and what stops this one. None for a command,
    /// where it is alone.
    beside: Option<(Scripts, Stop)>,
    /// What stops it when it runs alone.
    alone: Stop,
    /// What it used, over all its runs: they may go on several threads at once.
    used: Mutex<Files>,
    /// How long it waited for its turns.
    waited: Mutex<Duration>,
    /// When it first ran: a file that changed since may have been read either way.
    began: OnceLock<SystemTime>,
    /// What its first run was asked, and what that run read: the model at rest of the movements that a
    /// command notes.
    first: Mutex<Option<(String, Files)>>,
    /// Where its movements are kept from a command to the next. None beside a window, with texts that were
    /// typed, and in a project that is not trusted.
    kept: OnceLock<Option<Kept>>,
}

impl Script {
    /// The one that is named on the command line: naming it is asking for it to run.
    pub fn named(given: &Path, folder: Option<&Path>) -> Result<Self, Failure> {
        let (opened, real) = open(given, folder)?;
        let runnable = Runnable::named(&opened, &real);
        let runnable = runnable.map_err(|error| Failure::unreadable(given, error.to_string()))?;
        Ok(Self::of(runnable, given))
    }

    /// `given` names it in the messages.
    pub fn of(runnable: Runnable, given: &Path) -> Self {
        Self {
            runnable,
            given: given.to_owned(),
            beside: None,
            alone: Stop::default(),
            used: Mutex::default(),
            waited: Mutex::default(),
            began: OnceLock::new(),
            first: Mutex::default(),
            kept: OnceLock::new(),
        }
    }

    /// The same, with its movements kept there.
    #[cfg(test)]
    pub fn kept_in(self, kept: Kept) -> Self {
        let _ = self.kept.set(Some(kept));
        self
    }

    /// Looked for once, when a movement is first noted.
    pub(crate) fn kept(&self) -> Option<&Kept> {
        let kept = self.kept.get_or_init(|| {
            if self.beside.is_some() || !self.runnable.typed().is_empty() {
                return None;
            }
            Kept::of(&self.runnable)
        });
        kept.as_ref()
    }

    /// It runs while a window is open, whose own scripts go first, until `stop` is asked.
    pub fn beside(self, scripts: Scripts, stop: Stop) -> Self {
        Self {
            beside: Some((scripts, stop)),
            ..self
        }
    }

    /// It runs alone until `stop` is asked.
    pub fn stopped_by(self, stop: Stop) -> Self {
        Self {
            alone: stop,
            ..self
        }
    }

    /// The same, run alone with texts that stand for those of the disk.
    pub fn with(&self, typed: Typed) -> Self {
        Self::of(self.runnable.clone().with(typed), &self.given)
    }

    /// Another script of its project, that takes the same turns, hears the same stop and reads the same texts.
    pub fn another(&self, runnable: Runnable, given: &Path) -> Self {
        let runnable = runnable.with(self.runnable.typed().clone());
        Self {
            beside: self.beside.clone(),
            alone: self.alone.clone(),
            ..Self::of(runnable, given)
        }
    }

    /// Counts what another one used as used by this one.
    pub fn also_used(&self, other: &Self) {
        let other = other.used();
        lock(&self.used).also(&other);
    }

    /// Whether it is not to run any more.
    pub fn is_stopped(&self) -> bool {
        let beside = self.beside.as_ref();
        beside.map_or(&self.alone, |(_, stop)| stop).is_asked()
    }

    /// What it used, over all its runs, those that failed too.
    pub fn used(&self) -> Files {
        lock(&self.used).clone()
    }

    /// How many runs of a movement of it go at once: one beside a window, which keeps the cores for what
    /// is seen.
    pub fn runs_at_once(&self) -> usize {
        match self.beside {
            Some(_) => 1,
            None => engine::runs_at_once(),
        }
    }

    /// How long it waited for the scripts of the window, and what it had to begin again for them.
    pub fn waited(&self) -> Duration {
        *lock(&self.waited)
    }

    fn in_turn<T>(&self, mut work: impl FnMut(&Stop) -> T) -> T {
        let Some((scripts, stop)) = &self.beside else {
            return work(&self.alone);
        };
        let start = Instant::now();
        let mut began = start;
        let done = scripts.aside(stop, |stop| {
            began = Instant::now();
            work(stop)
        });
        *lock(&self.waited) += began - start;
        // With a stop that is asked already, it ends at once and says so.
        done.unwrap_or_else(|| work(stop))
    }

    /// The root of its project: what it may read, and where the paths go from.
    pub fn folder(&self) -> &Folder {
        self.runnable.folder()
    }

    /// Its real path.
    pub fn path(&self) -> &Path {
        self.runnable.path()
    }

    pub fn given(&self) -> &Path {
        &self.given
    }

    /// Runs it, and gives its model with the files it used.
    pub fn run(&self, asked: &Asked) -> Result<(Made, Files), ScriptError> {
        self.began.get_or_init(SystemTime::now);
        let limits = Limits::default();
        let run = || {
            self.in_turn(|stop| {
                let mut files = Files::default();
                let made = model(&self.runnable, asked, &limits, stop, &mut files);
                (made, files)
            })
        };
        let (made, files) = times::script(|| self.timed(asked), run);
        lock(&self.used).also(&files);
        let mut first = lock(&self.first);
        if first.is_none() {
            *first = Some((format!("{asked:?}"), files.clone()));
        }
        Ok((made?, files))
    }

    /// What the run as `asked` read, if it was the first one.
    fn first_read(&self, asked: &Asked) -> Option<Files> {
        let first = lock(&self.first);
        let (of, files) = first.as_ref()?;
        (*of == format!("{asked:?}")).then(|| files.clone())
    }

    /// Notes a movement of `rest`, the model as `asked`, with what the other ones of it ran: see [`Runs`].
    /// What a command before noted is taken when nothing that it was made from changed, and what is noted
    /// whole is kept for the next one.
    pub fn note(
        &self,
        motion: &Motion,
        rest: &Made,
        asked: &Asked,
        runs: &mut Runs,
    ) -> Result<Noted, Unnoted> {
        let (noted, _) = self.noting(motion, rest, asked, runs)?;
        Ok(noted)
    }

    /// The same, and whether it was taken: a plan says so.
    pub fn noting(
        &self,
        motion: &Motion,
        rest: &Made,
        asked: &Asked,
        runs: &mut Runs,
    ) -> Result<(Noted, bool), Unnoted> {
        let (folder, path, kept) = (self.folder(), self.path(), self.kept());
        // The run at rest set it at the latest: without one, nothing is taken nor kept.
        let began = self.began.get().copied().unwrap_or(UNIX_EPOCH);
        let used = self.used();
        let found =
            kept.and_then(|kept| kept.find(folder, path, (motion, asked), rest, (&used, began)));
        if let Some((noted, files)) = found {
            lock(&self.used).also(&files);
            times::kept();
            return Ok((noted, true));
        }
        // What the model at rest and the runs of this movement read, and nothing that other runs of the
        // command did: an export from the entry lists what one without it would.
        let read = Mutex::new(self.first_read(asked).unwrap_or(used));
        let run = |asked: &Asked| -> Result<Made, ScriptError> {
            let (made, files) = self.run(asked)?;
            lock(&read).also(&files);
            Ok(made)
        };
        let start = Instant::now();
        let noted = note(motion, rest, asked, &Stop::default(), runs, run)?;
        if let Some(kept) = kept {
            let read = read.into_inner().unwrap_or_else(PoisonError::into_inner);
            let noting = (&noted, &read, began, runs.served(start.elapsed()));
            kept.keep(folder, path, (motion, asked), rest, noting);
        }
        Ok((noted, false))
    }

    /// The parts that some changes say, that the shown model does not have, and that come back with
    /// other settings. It is run to know it, when one is missing.
    pub fn known(&self, sleeping: &mut Sleeping, shown: &Places, changes: &Changes) -> Known {
        let limits = Limits::default();
        let is_empty = changes.is_empty();
        let changes = slice::from_ref(changes);
        let mut known = || {
            self.in_turn(|stop| sleeping.known_for(&self.runnable, shown, changes, &limits, stop))
        };
        // Nothing to run for: a line would only be noise.
        if is_empty {
            return known();
        }
        let what = || "what a variant takes away".to_owned();
        times::spent_with(times::SCRIPT, what, known)
    }

    /// What a run makes, in few words: the script from the root of its project, and what it is asked.
    fn timed(&self, asked: &Asked) -> String {
        let said = |(name, value): (&str, &Given)| format!("{name} = {}", typed(value));
        let variant = asked.placed_with.iter().map(|it| format!("variant {it}"));
        let kept = asked.kept.iter().map(said);
        let settings = asked.settings.iter();
        let settings = settings.map(|(name, value)| said((name.as_str(), value)));
        let as_typed = asked.typed.iter();
        let as_typed = as_typed.map(|(name, value)| format!("{name} = {value}"));
        let light = (asked.detail == Detail::Light).then(|| "detail = light".to_owned());
        let tried = (!asked.placed.is_empty()).then(|| format!("{} tried", asked.placed.len()));
        let all = variant.chain(kept).chain(settings).chain(as_typed);
        let all: Vec<String> = all.chain(light).chain(tried).collect();
        let name = facts::relative(self.folder(), self.path());
        match all.len() {
            0 => format!("{name} as written"),
            count if count > MOST_TIMED => format!(
                "{name} with {} and {} more",
                all[..MOST_TIMED].join(", "),
                count - MOST_TIMED
            ),
            _ => format!("{name} with {}", all.join(", ")),
        }
    }

    /// The facts of a model it made, with the lines that led to the faces that are in one plane.
    pub fn facts(&self, made: &Made) -> Result<Facts, Failure> {
        self.facts_of(&made.reading, &made.made_of, Some(&made.lines))
    }

    /// The same, of what is left of it. Without the lines, they are not said.
    pub fn facts_of(
        &self,
        reading: &Reading,
        made_of: &MadeOf,
        lines: Option<&Lines>,
    ) -> Result<Facts, Failure> {
        let mut facts = Facts::of_script(&self.given, reading, self.folder(), made_of)?;
        let Some(lines) = lines else {
            return Ok(facts);
        };
        let conflicts = facts.findings.iter_mut();
        for conflict in conflicts.filter_map(|finding| finding.conflict.as_mut()) {
            conflict.lines = Some(conflict.sides.map(|side| self.lines_of(lines, side)));
        }
        Ok(facts)
    }

    /// The lines that led to the shapes of a material in a part, each once.
    fn lines_of(&self, all: &Lines, (part, material): Side) -> Vec<ScriptLine> {
        let mut seen = HashSet::new();
        let calls = all.of_shapes(part, material);
        let lines = calls.flat_map(|calls| calls.iter());
        let lines = lines.filter(|line| seen.insert(**line));
        let lines = lines.filter_map(|line| {
            let script = all.scripts().get(line.script as usize)?;
            let file = self.named_from_here(&script.path);
            Some(ScriptLine {
                file: file.to_string_lossy().into_owned(),
                line: line.line,
            })
        });
        lines.collect()
    }

    pub fn failure(&self, error: ScriptError) -> Failure {
        let (code, kind) = match error.kind {
            // Only the script itself is a file that cannot be read. One that it asks for is on a line
            // of it, to be corrected there.
            ScriptErrorKind::Unreadable if error.line.is_none() => (Code::Unreadable, "unreadable"),
            ScriptErrorKind::Unreadable => (Code::ModelErrors, "unreadable"),
            ScriptErrorKind::NotUnderstood => (Code::ModelErrors, "not_luau"),
            ScriptErrorKind::Failed => (Code::ModelErrors, "script_failed"),
            ScriptErrorKind::Refused => (Code::Usage, "usage"),
            ScriptErrorKind::TooMuchMemory => (Code::ModelErrors, "too_large"),
            ScriptErrorKind::TooLong => (Code::ModelErrors, "too_long"),
            ScriptErrorKind::Stopped | ScriptErrorKind::NotRun => (Code::ModelErrors, "not_run"),
        };
        let file = self.named_from_here(&error.file);
        Failure::of_kind(code, kind, Some(&file), error.sentence()).on_line(error.line)
    }

    /// A script of the project, given by its real path or by the one from the root, as it is found
    /// from the current folder.
    fn named_from_here(&self, file: &Path) -> PathBuf {
        let real = self.folder().root().join(file);
        if real == self.path() {
            return self.given.clone();
        }
        let from = self.path().parent().unwrap_or(self.path());
        let here = self.given.parent().unwrap_or(Path::new(""));
        let asked = if here.as_os_str().is_empty() {
            Path::new(".")
        } else {
            here
        };
        // Beside a link, there is nothing of what is beside the script.
        if fs::canonicalize(asked).is_ok_and(|asked| asked == from) {
            let mut up = here.to_owned();
            for at in from.ancestors() {
                if let Ok(rest) = real.strip_prefix(at) {
                    return up.join(rest);
                }
                up.push("..");
            }
        }
        real
    }
}

fn lock<T>(it: &Mutex<T>) -> MutexGuard<'_, T> {
    it.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A setting as `inspect` writes it in JSON: described in `docs/cli.md`.
#[derive(Serialize)]
pub struct SettingFacts {
    name: String,
    kind: &'static str,
    value: Value,
    min: Option<Value>,
    max: Option<Value>,
    unit: Option<&'static str>,
    choices: Option<Vec<String>>,
    /// By the word, for those that have one. None when none has.
    colours: Option<BTreeMap<String, String>>,
    group: Option<String>,
    note: Option<String>,
    is_read: bool,
}

impl From<&Chosen> for SettingFacts {
    fn from(chosen: &Chosen) -> Self {
        let setting = &chosen.setting;
        let (kind, unit) = match &setting.kind {
            SettingKind::Length { .. } => ("length", Some("m")),
            SettingKind::Angle { .. } => ("angle", Some("degrees")),
            SettingKind::Number { .. } => ("number", None),
            SettingKind::Whole { .. } => ("whole", None),
            SettingKind::Switch => ("switch", None),
            SettingKind::Choice(_) => ("choice", None),
        };
        let (min, max) = limits(&setting.kind);
        let number = |limit: f64| json(&setting.kind, &Given::Number(limit));
        Self {
            name: setting.name.clone(),
            kind,
            value: json(&setting.kind, &chosen.value),
            min: min.map(number),
            max: max.map(number),
            unit,
            choices: match &setting.kind {
                SettingKind::Choice(all) => Some(all.clone()),
                _ => None,
            },
            colours: (!setting.colours.is_empty()).then(|| {
                let colours = setting.colours.iter();
                colours
                    .map(|(word, tint)| (word.clone(), tint.to_string()))
                    .collect()
            }),
            group: setting.group.clone(),
            note: setting.note.clone(),
            is_read: chosen.is_read,
        }
    }
}

pub fn limits(kind: &SettingKind) -> (Option<f64>, Option<f64>) {
    match *kind {
        SettingKind::Length { min, max }
        | SettingKind::Angle { min, max }
        | SettingKind::Number { min, max } => (Some(min), Some(max)),
        SettingKind::Whole { min, max } => (min, max),
        SettingKind::Switch | SettingKind::Choice(_) => (None, None),
    }
}

/// The value of a setting in JSON. A whole number is written as one.
pub fn json(kind: &SettingKind, value: &Given) -> Value {
    /// Every whole number is exact up to there.
    const LARGEST: f64 = (1_u64 << 53) as f64;
    match value {
        Given::Number(number)
            if matches!(kind, SettingKind::Whole { .. })
                && number.fract() == 0.0
                && number.abs() <= LARGEST =>
        {
            Value::from(*number as i64)
        }
        Given::Number(number) => Value::from(*number),
        Given::Switch(value) => Value::from(*value),
        Given::Word(word) => Value::from(word.as_str()),
    }
}

/// The value of a setting as `--set` takes it.
pub fn typed(value: &Given) -> String {
    match value {
        Given::Number(number) => plain(*number),
        Given::Switch(value) => value.to_string(),
        Given::Word(word) => word.clone(),
    }
}

/// What a model was given, on one line: its variant, then the settings that come over it.
pub fn given(source: &SourceFacts) -> String {
    let variant = source.variant.iter().map(|it| format!("variant {it}"));
    let settings = source.settings.iter();
    let settings = settings.map(|(name, value)| format!("{name} = {}", typed(value)));
    variant.chain(settings).collect::<Vec<_>>().join(", ")
}

/// What makes a model another one than its script, on one line: its variant, then the settings that
/// differ, and the detail when it is `light`.
pub fn differing(source: &SourceFacts) -> String {
    let variant = source.variant.iter().map(|it| format!("variant {it}"));
    let settings = source.made_with.differing();
    let settings = settings.map(|(setting, value)| {
        let value = setting.kind.on_grid(value);
        format!("{} = {value}", setting.name)
    });
    let light = (source.detail == Detail::Light).then(|| "detail = light".to_owned());
    let all = variant.chain(settings).chain(light);
    all.collect::<Vec<_>>().join(", ")
}

/// What a model was not given, on one line: each other setting of its script with its value, `(variant)`
/// after one that its variant gives. The first ones only: a script may have a thousand. Then the detail,
/// when it is `light`.
pub fn not_given(source: &SourceFacts) -> String {
    let made_with = &source.made_with;
    let all = made_with.settings.iter().zip(&made_with.values);
    let others = all.filter(|(_, made)| made.from != ValueFrom::Given);
    let count = others.clone().count();
    let said = others.take(MOST_NOT_GIVEN).map(|(setting, made)| {
        let from = match made.from {
            ValueFrom::Variant => " (variant)",
            ValueFrom::Given | ValueFrom::Script => "",
        };
        format!("{} = {}{from}", setting.name, typed(&made.value))
    });
    let mut said = said.collect::<Vec<_>>().join(", ");
    if count > MOST_NOT_GIVEN {
        said.push_str(&format!(
            " and {} more",
            grouped((count - MOST_NOT_GIVEN) as u64)
        ));
    }
    // It came with what places the model: another line may say the same settings without it.
    let is_given = source.settings.iter().any(|(name, _)| name == "detail");
    if source.detail == Detail::Light && !is_given {
        let before = if said.is_empty() { "" } else { ", " };
        said.push_str(&format!("{before}detail = light"));
    }
    said
}

/// The rows of the settings in the text of `inspect`: the title of a group, or the cells of a
/// setting.
pub enum Row {
    Group(String),
    Setting(Vec<String>),
}

pub fn rows(settings: &[&Chosen]) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut last = None;
    for chosen in settings {
        let setting = &chosen.setting;
        let group = setting.group.as_deref();
        if let Some(group) = group.filter(|_| group != last) {
            rows.push(Row::Group(shown(group)));
        }
        last = group;
        let inside = if group.is_some() { "  " } else { "" };
        let mut takes = takes(&setting.kind);
        if !chosen.is_read {
            takes.push_str("; not read");
        }
        rows.push(Row::Setting(vec![
            format!("{inside}{}", shown(&setting.name)),
            shown(&format!("{}{}", typed(&chosen.value), unit(&setting.kind))),
            shown(&takes),
            shown(setting.note.as_deref().unwrap_or_default()),
        ]));
    }
    rows
}

fn unit(kind: &SettingKind) -> &'static str {
    match kind {
        SettingKind::Length { .. } => " m",
        SettingKind::Angle { .. } => "°",
        _ => "",
    }
}

/// What a setting takes, in a few words.
fn takes(kind: &SettingKind) -> String {
    let unit = unit(kind);
    match kind {
        SettingKind::Switch => "true or false".to_owned(),
        SettingKind::Choice(words) if words.len() > MOST_WORDS => {
            let more = words.len() - MOST_WORDS;
            format!(
                "{} or {} more",
                words[..MOST_WORDS].join(", "),
                grouped(more as u64)
            )
        }
        SettingKind::Choice(words) => match words.split_last() {
            Some((last, before)) if !before.is_empty() => {
                format!("{} or {last}", before.join(", "))
            }
            _ => words.concat(),
        },
        _ => match limits(kind) {
            (Some(min), Some(max)) => format!("{} to {}{unit}", plain(min), plain(max)),
            (Some(min), None) => format!("{}{unit} at least", plain(min)),
            (None, Some(max)) => format!("{}{unit} at most", plain(max)),
            (None, None) => "a whole number".to_owned(),
        },
    }
}
