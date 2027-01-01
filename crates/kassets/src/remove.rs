//! `ka remove`: takes Kassets away from this machine, once what goes and what stays is said.
//!
//! Only files with a name that Kassets gives, in the folders it has for the user, are removed, then
//! the folders that are empty. A link is removed, and never what it leads to. Nothing is looked for in
//! a project.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};

use clap::Args;
use kassets_core::solids::grouped;
use kassets_core::trials::Trials;
use kassets_core::unsaved::Unsaved;
use kassets_core::{is_texture, state, user_folder};
use serde::Serialize;

use crate::desktop::{Desktop, Found, Written};
use crate::output::{self, Code, Failure, message_line, shown};
use crate::update;

/// How many of the last projects a text says.
const MOST_PROJECTS: usize = 10;

const PROGRAM: &str = "the program";
const UNKNOWN: &str = "Kassets does not know it";
const SETTINGS: &str = "the settings";
const STATE: &str =
    "the state: the trials, the unsaved texts, the favourites, the tabs, the trusted projects";

#[derive(Args)]
pub struct Options {
    /// Take away the settings and the state too, with the trials that are not kept
    #[arg(long)]
    all: bool,
    /// Remove without asking
    #[arg(long)]
    yes: bool,
}

/// What a removal reads and asks, so that the tests give their own.
struct World<'a> {
    /// The variables of the environment.
    env: &'a dyn Fn(&str) -> Option<OsString>,
    /// The real path of the one that runs.
    program: PathBuf,
    is_published: bool,
    /// Shows what is found, and says whether to go on; `None` when nobody can answer.
    confirm: Option<&'a mut dyn FnMut(&Report) -> bool>,
}

#[derive(Default, Serialize)]
struct Report {
    /// `removed`, `declined` or `nothing`.
    action: &'static str,
    /// What is removed, or would have been.
    takes: Vec<Item>,
    stays: Vec<Left>,
    /// The last folders that were opened and are still there, the last one first.
    projects: Vec<String>,
    trials: Vec<Trial>,
    /// The scripts whose text is not saved.
    texts: Vec<String>,
    /// What cannot be read or removed.
    failed: Vec<Failed>,
    /// The trials and the texts go away too.
    #[serde(skip)]
    all: bool,
}

/// A file of Kassets, or a folder with what Kassets wrote in it.
#[derive(Default, Serialize)]
struct Item {
    path: String,
    what: &'static str,
    #[serde(skip)]
    files: Vec<PathBuf>,
    /// Each after those that it holds.
    #[serde(skip)]
    folders: Vec<PathBuf>,
    /// The folders above that are empty then go away too, up to this one.
    #[serde(skip)]
    until: PathBuf,
}

#[derive(Serialize)]
struct Left {
    path: String,
    what: &'static str,
    why: &'static str,
}

#[derive(Serialize)]
struct Trial {
    model: String,
    /// The name of its file, without `.toml`.
    variant: Option<String>,
}

#[derive(Serialize)]
struct Failed {
    path: String,
    message: String,
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    let program = env::current_exe().map_err(|error| {
        let what = format!("the program does not find itself: {error}");
        Failure::of_kind(Code::Unreadable, "unreadable", None, what)
    })?;
    let mut show = |report: &Report| {
        if !json {
            output::print(&report.text(), Code::Done);
        }
        true
    };
    let mut ask = |report: &Report| output::ask(&format!("{}Remove it?", report.text()));
    let attended = !json && io::stdin().is_terminal() && io::stderr().is_terminal();
    let confirm: Option<&mut dyn FnMut(&Report) -> bool> = if options.yes {
        Some(&mut show)
    } else if attended {
        Some(&mut ask)
    } else {
        None
    };
    let world = World {
        env: &variable,
        program,
        is_published: update::is_published(),
        confirm,
    };
    let report = remove(options.all, world)?;
    for it in &report.failed {
        message_line("error", Some(&it.path), None, &it.message);
    }
    let code = if report.failed.is_empty() {
        Code::Done
    } else {
        Code::Unreadable
    };
    if json {
        return Ok(output::print_document(&report, code));
    }
    let line = match (report.action, report.failed.is_empty()) {
        ("nothing", _) => format!("there is nothing to remove\n{}", report.text()),
        ("declined", _) => "nothing is removed\n".to_owned(),
        (_, true) => "removed\n".to_owned(),
        (_, false) => "the rest is removed\n".to_owned(),
    };
    Ok(output::print(&line, code))
}

fn variable(name: &str) -> Option<OsString> {
    env::var_os(name)
}

fn remove(all: bool, world: World) -> Result<Report, Failure> {
    let mut report = look(&world, all)?;
    if report.takes.is_empty() {
        report.action = "nothing";
        return Ok(report);
    }
    let Some(confirm) = world.confirm else {
        let what = "nothing is removed: there is no terminal to ask on. Add --yes to remove without \
                    asking";
        return Err(Failure::usage(what));
    };
    if is_open(&world.program) {
        let what = "nothing is removed: Kassets is running, and a window writes its state again as it \
                    closes. Close it, then try again";
        return Err(Failure::of_kind(Code::ModelErrors, "running", None, what));
    }
    if !confirm(&report) {
        report.action = "declined";
        return Ok(report);
    }
    for item in &report.takes {
        report.failed.extend(item.remove());
    }
    report.action = "removed";
    Ok(report)
}

/// What is there, and what of it goes. Nothing is written.
fn look(world: &World, all: bool) -> Result<Report, Failure> {
    let env = world.env;
    let home = env("HOME").map(PathBuf::from);
    let home = home.filter(|home| home.is_absolute());
    let no_home = || Failure::usage("there is no HOME: what Kassets wrote cannot be found");
    let home = home.ok_or_else(no_home)?;
    let folder = |variable: &str, by_default: &str| {
        user_folder(env(variable).as_deref(), Some(home.as_os_str()), by_default)
            .ok_or_else(no_home)
    };
    // The folders of the specification are made with the first file of any program. The one that a
    // variable says out of the home was there before.
    let until = |folder: &Path| match folder.starts_with(&home) {
        true => home.clone(),
        false => folder.to_owned(),
    };
    let mut report = Report {
        all,
        ..Report::default()
    };

    let desktop = Desktop::of(env("XDG_DATA_HOME").as_deref(), Some(home.as_os_str()));
    let desktop = desktop.ok_or_else(no_home)?;
    let of_desktop = until(&desktop.folder);
    report.take_written(&desktop.entry, "the entry of the menu", &of_desktop);
    report.take_written(&desktop.icon, "the icon", &of_desktop);

    for (of, what, folder) in [
        (Of::Cache, "the cache", folder("XDG_CACHE_HOME", ".cache")?),
        (
            Of::Settings,
            SETTINGS,
            folder("XDG_CONFIG_HOME", ".config")?,
        ),
        (Of::State, STATE, folder("XDG_STATE_HOME", ".local/state")?),
    ] {
        let until = until(folder.parent().unwrap_or(&folder));
        if all || matches!(of, Of::Cache) {
            report.take_folder(of, what, &folder, until);
        } else if fs::symlink_metadata(&folder).is_ok() {
            report.leave(&folder, what, "`--all` takes it");
        }
    }
    report.take_program(world, &home);
    report.say_state(&folder("XDG_STATE_HOME", ".local/state")?.join("state.toml"));
    Ok(report)
}

impl Report {
    fn leave(&mut self, path: &Path, what: &'static str, why: &'static str) {
        let path = path.display().to_string();
        self.stays.push(Left { path, what, why });
    }

    fn fail(&mut self, path: &Path, error: &io::Error) {
        self.failed.push(Failed::of(path, error));
    }

    fn take_file(&mut self, file: &Path, what: &'static str, until: &Path) {
        self.takes.push(Item {
            path: file.display().to_string(),
            what,
            files: vec![file.to_owned()],
            folders: Vec::new(),
            until: until.to_owned(),
        });
    }

    fn take_written(&mut self, written: &Written, what: &'static str, until: &Path) {
        match written.found() {
            Ok(Found::Nothing) => {}
            Ok(Found::Changed) if !self.all => {
                let why = "it is not as Kassets wrote it. `--all` takes it";
                self.leave(&written.path, what, why);
            }
            Ok(Found::AsWritten | Found::Changed) => self.take_file(&written.path, what, until),
            Err(error) => self.fail(&written.path, &error),
        }
    }

    fn take_folder(&mut self, of: Of, what: &'static str, folder: &Path, until: PathBuf) {
        let known = match fs::symlink_metadata(folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return,
            Err(error) => return self.fail(folder, &error),
            Ok(known) => known,
        };
        if known.is_symlink() {
            self.take_file(folder, what, &until);
            if let Ok(to) = fs::canonicalize(folder) {
                self.leave(&to, what, "a link led to it, and only the link goes");
            }
            return;
        }
        if !known.is_dir() {
            return self.leave(folder, "a file", UNKNOWN);
        }
        let mut item = Item {
            path: folder.display().to_string(),
            what,
            until,
            ..Item::default()
        };
        let before = (self.stays.len(), self.failed.len());
        self.walk(of, folder, &[], &mut item);
        let is_whole = before == (self.stays.len(), self.failed.len());
        if is_whole || !item.files.is_empty() {
            self.takes.push(item);
        }
    }

    /// Finds what Kassets wrote in a folder, by its name. `at` goes from the folder of Kassets.
    fn walk(&mut self, of: Of, folder: &Path, at: &[&str], item: &mut Item) {
        let entries = fs::read_dir(folder);
        let entries = entries.and_then(|it| it.collect::<io::Result<Vec<_>>>());
        let mut entries = match entries {
            Ok(entries) => entries,
            Err(error) => return self.fail(folder, &error),
        };
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            let path = entry.path();
            let kind = match entry.file_type() {
                Ok(kind) => kind,
                Err(error) => {
                    self.fail(&path, &error);
                    continue;
                }
            };
            let name = entry.file_name();
            // Kassets gives no name that is not UTF-8.
            let at = [at, &[name.to_str().unwrap_or_default()]].concat();
            if kind.is_dir() && of.names(&at, true) {
                self.walk(of, &path, &at, item);
            } else if !kind.is_dir()
                && (of.names(&at, false) || (kind.is_symlink() && of.names(&at, true)))
            {
                item.files.push(path);
            } else {
                self.leave(&path, "a file or a folder", UNKNOWN);
            }
        }
        item.folders.push(folder.to_owned());
    }

    /// Only what `tools/install.sh` or `ka update` put there: a build that was published, in the home
    /// of the user. It is the last thing to go, so that the command can be typed again.
    fn take_program(&mut self, world: &World, home: &Path) {
        let program = &world.program;
        let home = fs::canonicalize(home).unwrap_or_else(|_| home.to_owned());
        if !world.is_published {
            let why = "this build was not published: it goes as it came";
            return self.leave(program, PROGRAM, why);
        }
        if !update::is_in_home(program, &home) {
            let why =
                "it is out of the home folder: it goes as it came, with a package for instance";
            return self.leave(program, PROGRAM, why);
        }
        let ka = program.with_file_name("ka");
        if fs::read_link(&ka).is_ok_and(|to| program.with_file_name(to) == *program) {
            self.take_file(&ka, "the other name of the program", &home);
        }
        self.take_file(program, PROGRAM, &home);
    }

    /// The projects, and what is not kept in them.
    fn say_state(&mut self, state: &Path) {
        let opened = state::opened(state).into_iter();
        let opened = opened.filter(|folder| folder.is_dir());
        self.projects = opened.map(|it| it.display().to_string()).collect();
        match Trials::beside(state).all() {
            Ok(trials) => {
                let trials = trials.into_iter();
                let trials = trials.map(|(model, variant)| Trial { model, variant });
                self.trials = trials.collect();
            }
            Err(error) => self.fail(state, &error),
        }
        match Unsaved::beside(state).scripts() {
            Ok(texts) => {
                let texts = texts.iter();
                self.texts = texts.map(|it| it.display().to_string()).collect();
            }
            Err(error) => self.fail(state, &error),
        }
    }

    fn text(&self) -> String {
        let trials = self.trials.iter().map(|it| match &it.variant {
            Some(variant) => format!("{}, on its variant `{variant}`", it.model),
            None => it.model.clone(),
        });
        let mut not_kept = titled("the trials that are not kept", trials);
        let texts = self.texts.iter().cloned();
        not_kept.push_str(&titled("the texts of scripts that are not saved", texts));

        let mut text = String::new();
        if !self.takes.is_empty() {
            text.push_str("Kassets takes away:\n");
            for Item { path, what, .. } in &self.takes {
                text.push_str(&format!("  {}: {what}\n", shown(path)));
            }
            if self.all {
                text.push_str(&not_kept);
            }
        }
        if !self.failed.is_empty() {
            text.push_str("It cannot read:\n");
        }
        for Failed { path, message } in &self.failed {
            text.push_str(&format!("  {}: {}\n", shown(path), shown(message)));
        }
        text.push_str("It leaves:\n");
        for Left { path, what, why } in &self.stays {
            text.push_str(&format!("  {}: {what} ({why})\n", shown(path)));
        }
        text.push_str(
            "  what is kept in the projects, always: their `kassets` folders and `kassets.toml`\n",
        );
        let projects = self.projects.iter().take(MOST_PROJECTS).cloned();
        let more = self.projects.len().saturating_sub(MOST_PROJECTS);
        let more = (more > 0).then(|| format!("and {} more", grouped(more as u64)));
        let projects = titled("the last ones that were opened", projects.chain(more));
        text.push_str(&projects);
        if !self.all {
            text.push_str(&not_kept);
        }
        text
    }
}

/// Lines under a title, or nothing without a line.
fn titled(title: &str, lines: impl Iterator<Item = String>) -> String {
    let lines: String = lines
        .map(|line| format!("    {}\n", shown(&line)))
        .collect();
    match lines.is_empty() {
        true => lines,
        false => format!("  {title}:\n{lines}"),
    }
}

impl Failed {
    fn of(path: &Path, error: &io::Error) -> Self {
        Self {
            path: path.display().to_string(),
            message: error.to_string(),
        }
    }
}

impl Item {
    /// What cannot be removed is given, and stops nothing.
    fn remove(&self) -> Vec<Failed> {
        let files = self.files.iter().map(|it| (it, fs::remove_file(it)));
        // One that is not empty holds what is said to stay, or what could not be removed.
        let folders = self.folders.iter().map(|it| (it, fs::remove_dir(it)));
        let is_fine = |error: &io::Error| {
            let kind = error.kind();
            matches!(
                kind,
                io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
            )
        };
        let failed = files.chain(folders).filter_map(|(path, removed)| {
            let error = removed.err().filter(|error| !is_fine(error))?;
            Some(Failed::of(path, &error))
        });
        let failed = failed.collect();
        // The first of all is the last of its folders.
        let first = self.folders.last().or(self.files.first());
        let above = first.into_iter().flat_map(|it| it.ancestors().skip(1));
        for folder in above {
            let is_below = folder.starts_with(&self.until) && *folder != *self.until;
            if !is_below || fs::remove_dir(folder).is_err() {
                break;
            }
        }
        failed
    }
}

/// The folders that Kassets has for the user, each with the names that it gives there.
#[derive(Clone, Copy)]
enum Of {
    Cache,
    Settings,
    State,
}

impl Of {
    /// Whether Kassets writes a file, or a folder, at this place.
    fn names(self, at: &[&str], is_folder: bool) -> bool {
        match (self, at, is_folder) {
            (Self::Cache, ["thumbnails" | "motions" | "pieces"], true) => true,
            (Self::Cache, ["thumbnails" | "motions" | "pieces", version], true) => {
                is_number(version)
            }
            (Self::Cache, ["thumbnails" | "motions" | "pieces", _, name], false) => {
                // The second is one that was being written.
                let beside = name.strip_prefix('.').and_then(|it| it.split_once('-'));
                is_hash(name, 32) || beside.is_some_and(|(a, b)| is_number(a) && is_number(b))
            }
            (Self::Settings, [name], false) => is_toml(name, |name| name == "settings.toml"),
            (Self::State, [name], false) => {
                *name == "trusted.lock"
                    || name.starts_with(".trusted.")
                    || is_toml(name, |name| matches!(name, "state.toml" | "trusted.toml"))
            }
            (Self::State, ["folders" | "trials" | "texts" | "pictures"], true) => true,
            (Self::State, ["trials", ".lock"], false) => true,
            (Self::State, ["folders" | "trials" | "texts", name], false) => {
                let is_hashed = |name: &str| {
                    let hash = name.strip_suffix(".toml");
                    hash.is_some_and(|hash| is_hash(hash, 16))
                };
                name.starts_with(".text.") || is_toml(name, is_hashed)
            }
            (Self::State, ["pictures", name], true) => {
                let hash = name.rsplit_once('-');
                name.starts_with(".copy-") || hash.is_some_and(|(_, hash)| is_hash(hash, 16))
            }
            (Self::State, ["pictures", _, name], false) => is_texture(Path::new(name)),
            _ => false,
        }
    }
}

/// Whether this is the name of such a file, of one that was set aside, or of one that was being
/// written.
fn is_toml(name: &str, is_it: impl Fn(&str) -> bool) -> bool {
    let whole = match (name.strip_prefix('.'), name.split_once(".damaged")) {
        (Some(beside), _) => {
            let beside = beside.rsplit_once('.');
            beside.and_then(|(whole, process)| is_number(process).then_some(whole))
        }
        (None, Some((whole, round))) => {
            let is_round = round.is_empty() || round.strip_prefix('-').is_some_and(is_number);
            is_round.then_some(whole)
        }
        (None, None) => Some(name),
    };
    whole.is_some_and(is_it)
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_hash(text: &str, length: usize) -> bool {
    let is_digit = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    text.len() == length && text.bytes().all(is_digit)
}

/// Whether another process runs this file, or the one that an update replaced since.
fn is_open(program: &Path) -> bool {
    let mut replaced = program.as_os_str().to_owned();
    replaced.push(" (deleted)");
    let processes = fs::read_dir("/proc").into_iter().flatten().flatten();
    let mut others = processes.filter(|process| {
        let number = process.file_name().to_str().and_then(|it| it.parse().ok());
        number.is_some_and(|number: u32| number != std::process::id())
    });
    others.any(|process| {
        let file = fs::read_link(process.path().join("exe"));
        file.is_ok_and(|file| file == program || file.as_os_str() == replaced)
    })
}

#[cfg(test)]
mod tests;
