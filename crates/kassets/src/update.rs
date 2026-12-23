//! `ka update`: the only command that uses the network, through `gh` while the repository is
//! private (`docs/releases.md`).

mod version;

use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use kassets_core::settings::{Channel, Settings};
use serde::{Deserialize, Serialize};

use crate::output::{self, Code, Failure, shown};
use version::{Version, choose};

const REPOSITORY: &str = "Krinest/kassets";
/// How many subjects of what changed are said.
const MOST_CHANGES: usize = 12;

pub struct Options {
    pub channel: Option<Channel>,
    pub check: bool,
    pub to: Option<String>,
    pub yes: bool,
}

/// A published build, and the file it runs from.
struct Installed {
    version: Version,
    file: PathBuf,
}

/// What an update reads and changes, so that the tests give their own.
struct World<'a> {
    /// `None` for a build that was not published.
    installed: Option<Installed>,
    gh: PathBuf,
    settings: Option<PathBuf>,
    /// Asks a question to whoever is at the terminal; `None` when nobody is.
    confirm: Option<&'a mut dyn FnMut(&str) -> bool>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Installed,
    Available,
    Current,
    NoVersion,
    Declined,
}

#[derive(Debug, Serialize)]
struct Update {
    from: String,
    to: Option<String>,
    channel: &'static str,
    action: Action,
    older: bool,
    changes: Vec<String>,
    /// The changes that are not listed.
    more: usize,
}

struct Release {
    version: Version,
    changes: Vec<String>,
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    let env = |name| std::env::var_os(name);
    let mut ask = |question: &str| {
        eprint!("{question} [y/N] ");
        let mut answer = String::new();
        let read = io::stderr()
            .flush()
            .and_then(|()| io::stdin().read_line(&mut answer));
        read.is_ok() && matches!(answer.trim(), "y" | "Y" | "yes")
    };
    let attended = !json && io::stdin().is_terminal() && io::stderr().is_terminal();
    let world = World {
        installed: installed(
            option_env!("KASSETS_VERSION"),
            option_env!("KASSETS_CHANNEL"),
        ),
        gh: "gh".into(),
        settings: Settings::path(env("XDG_CONFIG_HOME").as_deref(), env("HOME").as_deref()),
        confirm: attended.then_some(&mut ask as &mut dyn FnMut(&str) -> bool),
    };
    let done = update(options, world)?;
    Ok(if json {
        output::print_document(&done, Code::Done)
    } else {
        output::print(&text(&done, options), Code::Done)
    })
}

/// A build of `try`, or of a developer, is not one that was published.
fn installed(version: Option<&str>, channel: Option<&str>) -> Option<Installed> {
    Channel::parse(channel?)?;
    Some(Installed {
        version: Version::parse(version?)?,
        // Without it, nothing is replaced: it is said then.
        file: std::env::current_exe().unwrap_or_default(),
    })
}

fn update(options: &Options, world: World) -> Result<Update, Failure> {
    return Err(Failure::usage("not written yet"));
    let Some(installed) = world.installed else {
        let what = "this build was not published, so it is not updated: install a published one with tools/install.sh";
        return Err(Failure::update(
            Code::ModelErrors,
            "local_build",
            None,
            what,
        ));
    };
    let from = installed.version;
    let wanted = match &options.to {
        Some(to) => {
            let number = to.strip_prefix('v').unwrap_or(to);
            let what = format!("{to} is not a version, such as 0.1.0 or 0.1.0-beta.7");
            Some(Version::parse(number).ok_or_else(|| Failure::usage(what))?)
        }
        None => None,
    };

    let mut settings = Settings::default();
    let mut kept = None;
    if let Some(path) = &world.settings {
        let failed = |error: io::Error| {
            Failure::update(Code::Unreadable, "settings", Some(path), error.to_string())
        };
        settings = Settings::read(path).map_err(failed)?;
        kept = settings.channel().map_err(failed)?;
    }
    let channel = options.channel.or(kept).unwrap_or(from.channel());

    let releases = releases(&world.gh)?;
    let target = match wanted {
        Some(wanted) => {
            if !releases.iter().any(|release| release.version == wanted) {
                let what = format!("there is no release {wanted}");
                return Err(Failure::update(Code::Usage, "no_release", None, what));
            }
            Some(wanted)
        }
        None => choose(channel, releases.iter().map(|release| release.version)),
    };

    let mut done = Update {
        from: from.to_string(),
        to: target.map(|version| version.to_string()),
        channel: channel.name(),
        action: Action::NoVersion,
        older: false,
        changes: Vec::new(),
        more: 0,
    };
    let Some(target) = target else {
        return Ok(done);
    };
    done.older = target < from;
    (done.changes, done.more) = changes(&releases, channel, from, target);

    if options.check {
        done.action = if target == from {
            Action::Current
        } else {
            Action::Available
        };
        return Ok(done);
    }

    if target == from {
        done.action = Action::Current;
    } else {
        if done.older && !options.yes {
            let question = format!("{target} is older than {from}. Install it?");
            let Some(confirm) = world.confirm else {
                let what = format!("{target} is older than {from}: add --yes to install it");
                return Err(Failure::update(Code::Usage, "older", None, what));
            };
            if !confirm(&question) {
                done.action = Action::Declined;
                return Ok(done);
            }
        }
        install(&world.gh, &installed.file, target)?;
        done.action = Action::Installed;
    }

    if let Some(chosen) = options.channel {
        let keep = |path: &PathBuf| {
            settings.set_channel(chosen);
            settings.write(path).map_err(|error| {
                let what = format!("{target} is installed, but the channel is not kept: {error}");
                Failure::update(Code::Unreadable, "settings", Some(path), what)
            })
        };
        match &world.settings {
            Some(path) => keep(path)?,
            None => {
                let what =
                    format!("{target} is installed, but the channel is not kept: HOME is not set");
                return Err(Failure::update(Code::Unreadable, "settings", None, what));
            }
        }
    }
    Ok(done)
}

/// The releases that can be installed: published, and named as a version.
fn releases(gh: &Path) -> Result<Vec<Release>, Failure> {
    #[derive(Deserialize)]
    struct Listed {
        tag_name: String,
        draft: bool,
        body: Option<String>,
    }
    let path = format!("repos/{REPOSITORY}/releases?per_page=100");
    let listed = run_gh(
        gh,
        &["api".into(), path.into()],
        "the releases cannot be read",
    )?;
    let listed: Vec<Listed> = serde_json::from_slice(&listed.stdout).map_err(|error| {
        let what = format!("the releases cannot be read: {error}");
        Failure::update(Code::ModelErrors, "gh", None, what)
    })?;
    Ok(parsed(
        listed
            .into_iter()
            .filter(|release| !release.draft)
            .map(|release| (release.tag_name, release.body.unwrap_or_default())),
    ))
}

fn parsed(published: impl Iterator<Item = (String, String)>) -> Vec<Release> {
    published
        .filter_map(|(tag, notes)| {
            let version = Version::parse(tag.strip_prefix('v')?)?;
            let changes = notes
                .lines()
                .filter_map(|line| line.trim_end().strip_prefix("- "))
                .map(str::to_owned)
                .collect();
            Some(Release { version, changes })
        })
        .collect()
}

/// The subjects of what comes with the new version, the newest first, each once.
fn changes(
    releases: &[Release],
    channel: Channel,
    from: Version,
    to: Version,
) -> (Vec<String>, usize) {
    let mut newer: Vec<&Release> = releases
        .iter()
        .filter(|release| release.version > from && release.version <= to)
        // The version asked for by name says its own, whatever the channel.
        .filter(|release| release.version.is_in(channel) || release.version == to)
        .collect();
    newer.sort_by(|a, b| b.version.cmp(&a.version));
    let mut subjects: Vec<String> = Vec::new();
    for subject in newer.iter().flat_map(|release| &release.changes) {
        if !subjects.contains(subject) {
            subjects.push(subject.clone());
        }
    }
    let more = subjects.len().saturating_sub(MOST_CHANGES);
    subjects.truncate(MOST_CHANGES);
    (subjects, more)
}

/// `gh`, with its arguments apart: no shell reads them.
fn run_gh(gh: &Path, args: &[OsString], doing: &str) -> Result<Output, Failure> {
    let failed = |what: String| Failure::update(Code::ModelErrors, "gh", None, what);
    let output = Command::new(gh).args(args).output().map_err(|error| {
        failed(match error.kind() {
            io::ErrorKind::NotFound => {
                "gh is needed: install it from https://cli.github.com, then run `gh auth login`"
                    .into()
            }
            _ => format!("gh does not start: {error}"),
        })
    })?;
    if output.status.success() {
        return Ok(output);
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let said = said.lines().find(|line| !line.trim().is_empty());
    Err(failed(format!(
        "{doing}: {}. Is gh signed in with an account that can read {REPOSITORY} (`gh auth login`)?",
        said.unwrap_or("gh failed").trim_end_matches('.')
    )))
}

/// A folder beside the file to replace, removed whatever happens.
struct Staging(PathBuf);

impl Staging {
    fn beside(folder: &Path) -> io::Result<Self> {
        let mut n = 0;
        loop {
            // Its own for each update: two at once do not mix their files.
            let path = folder.join(format!(".kassets.{}.{n}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists && n < 100 => n += 1,
                Err(error) => return Err(error),
            }
        }
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Puts `version` in the place of `file`, in one step, once it is checked. A window that is open
/// keeps the file it was started from.
fn install(gh: &Path, file: &Path, version: Version) -> Result<(), Failure> {
    let unwritable = |path: &Path, error: io::Error| {
        let what = format!("it cannot be replaced, so nothing is changed: {error}");
        Failure::update(Code::ModelErrors, "not_writable", Some(path), what)
    };
    let file = fs::canonicalize(file).map_err(|error| unwritable(file, error))?;
    let folder = file.parent().unwrap_or(Path::new("/"));
    let staging = Staging::beside(folder).map_err(|error| unwritable(folder, error))?;
    let staged = &staging.0;

    let archive = format!("kassets-{version}-x86_64-linux.tar.gz");
    let sum = format!("{archive}.sha256");
    let tag = format!("v{version}");
    let args: [&OsStr; 11] = [
        "release".as_ref(),
        "download".as_ref(),
        tag.as_ref(),
        "-R".as_ref(),
        REPOSITORY.as_ref(),
        "-D".as_ref(),
        staged.as_ref(),
        "-p".as_ref(),
        archive.as_ref(),
        "-p".as_ref(),
        sum.as_ref(),
    ];
    let doing = format!("{version} cannot be downloaded");
    run_gh(gh, &args.map(OsString::from), &doing)?;

    let damaged = |what: &str| {
        let what = format!("{version} {what}: nothing is changed");
        Failure::update(Code::ModelErrors, "damaged", None, what)
    };
    let expected = fs::read_to_string(staged.join(&sum)).unwrap_or_default();
    let found = tool(staged, "sha256sum", &["--", &archive])?;
    let first = |text: &str| text.split_whitespace().next().map(str::to_owned);
    if !found.status.success()
        || first(&expected).is_none()
        || first(&expected) != first(&String::from_utf8_lossy(&found.stdout))
    {
        return Err(damaged("has a damaged archive (its sum is wrong)"));
    }
    let new = staged.join("kassets");
    let unpacked = tool(staged, "tar", &["-xzf", &archive, "kassets"])?;
    if !unpacked.status.success() || !fs::symlink_metadata(&new).is_ok_and(|m| m.is_file()) {
        return Err(damaged("has an archive that cannot be unpacked"));
    }
    let said = Command::new(&new).arg("--version").output();
    let expected = format!("kassets {version} (");
    let said = said
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned());
    if !said.is_some_and(|said| said.starts_with(&expected)) {
        return Err(damaged("does not start here, or is not what it says"));
    }
    File::open(&new)
        .and_then(|new| new.sync_all())
        .and_then(|()| fs::rename(&new, &file))
        .map_err(|error| unwritable(&file, error))
}

fn tool(folder: &Path, name: &str, args: &[&str]) -> Result<Output, Failure> {
    let output = Command::new(name).current_dir(folder).args(args).output();
    output.map_err(|error| {
        let what = format!("{name} does not start, so nothing is changed: {error}");
        Failure::update(Code::ModelErrors, "tool", None, what)
    })
}

/// Little to read: the versions, then what changed.
fn text(done: &Update, options: &Options) -> String {
    let Update {
        from,
        to,
        channel,
        action,
        older,
        changes,
        more,
    } = done;
    let to = to.as_deref().unwrap_or_default();
    let older = if *older { " (an older version)" } else { "" };
    let mut text = match action {
        Action::NoVersion => {
            format!("no version in the {channel} channel yet: nothing is changed\n")
        }
        Action::Current if options.to.is_some() => format!("already {from}\n"),
        Action::Current => format!("already the latest {channel}: {from}\n"),
        Action::Declined => "nothing is changed\n".to_owned(),
        Action::Installed => format!("{from} -> {to}{older}\n"),
        Action::Available => format!("{from} -> {to}{older}, not installed (--check)\n"),
    };
    if matches!(action, Action::Installed | Action::Available) {
        for change in changes {
            text.push_str(&format!("  {}\n", shown(change)));
        }
        if *more > 0 {
            text.push_str(&format!("  and {more} more\n"));
        }
    }
    text
}

#[cfg(test)]
mod tests;
