//! `ka update`: the only command that uses the network, through `curl` and without an account
//! (`docs/releases.md`).

mod version;

use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kassets_core::settings::{Channel, Settings};
use kassets_core::solids::grouped;
use serde::{Deserialize, Serialize};

use crate::output::{self, Code, Failure, message_line, shown};
use version::{Version, choose};

const REPOSITORY: &str = "Krinest/kassets";
/// The releases of one page, the most that GitHub gives, and the pages that are read at most.
/// Without an account, GitHub answers 60 questions an hour to an address that many may share.
const PAGE: usize = 100;
const MOST_PAGES: usize = 10;
/// In bytes: nothing longer is downloaded.
const MOST_LIST: u64 = 16 << 20;
const MOST_SUM: u64 = 4 << 10;
const MOST_ARCHIVE: u64 = 256 << 20;
/// How many subjects of what changed are said.
const MOST_CHANGES: usize = 12;

pub struct Options {
    pub channel: Option<Channel>,
    pub check: bool,
    pub to: Option<String>,
    pub yes: bool,
}

/// A published build, and the file it runs from.
#[derive(Clone)]
struct Installed {
    version: Version,
    file: PathBuf,
}

/// What an update reads and changes, so that the tests give their own.
struct World<'a> {
    /// `None` for a build that was not published.
    installed: Option<Installed>,
    curl: PathBuf,
    settings: Option<PathBuf>,
    /// Asks a question to whoever is at the terminal; `None` when nobody is.
    confirm: Option<&'a mut dyn FnMut(&str) -> bool>,
    /// What the window sees of a download, and how it stops it. `None` for the command.
    watch: Option<&'a Watch>,
}

/// How far the archive of a download has come, and what stops it. Nothing is replaced once it is
/// stopped.
#[derive(Default)]
pub struct Watch {
    /// Its bytes that are on the disk.
    pub fetched: AtomicU64,
    pub stop: AtomicBool,
}

impl Watch {
    fn is_stopped(watch: Option<&Self>) -> bool {
        watch.is_some_and(|watch| watch.stop.load(Ordering::Relaxed))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Installed,
    Available,
    Current,
    NoVersion,
    Declined,
}

#[derive(Clone, Debug, Serialize)]
pub struct Update {
    pub from: String,
    pub to: Option<String>,
    pub channel: &'static str,
    pub action: Action,
    pub older: bool,
    pub changes: Vec<String>,
    /// The changes that are not listed.
    pub more: usize,
    /// In bytes, the archive of `to`, when GitHub says it.
    #[serde(skip)]
    pub size: Option<u64>,
}

struct Release {
    version: Version,
    changes: Vec<String>,
    size: Option<u64>,
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    let env = |name| std::env::var_os(name);
    let mut ask = output::ask;
    let attended = !json && io::stdin().is_terminal() && io::stderr().is_terminal();
    let world = World {
        installed: this_build(),
        curl: "curl".into(),
        settings: Settings::path(env("XDG_CONFIG_HOME").as_deref(), env("HOME").as_deref()),
        confirm: attended.then_some(&mut ask as &mut dyn FnMut(&str) -> bool),
        watch: None,
    };
    let done = update(options, world)?;
    Ok(if json {
        output::print_document(&done, Code::Done)
    } else {
        output::print(&text(&done, options), Code::Done)
    })
}

fn this_build() -> Option<Installed> {
    installed(
        option_env!("KASSETS_VERSION"),
        option_env!("KASSETS_CHANNEL"),
    )
}

/// Whether this build is one that an update replaces.
pub fn is_published() -> bool {
    this_build().is_some()
}

/// Whether `program` is in the home folder, where `tools/install.sh` and `ka update` put it. Out of
/// it, a package of the system put it there.
pub fn is_in_home(program: &Path, home: &Path) -> bool {
    let whole = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    whole(program).starts_with(whole(home))
}

/// What the window asks of this build, by the code of the command.
#[derive(Clone)]
pub struct Here {
    installed: Option<Installed>,
    curl: PathBuf,
    settings: Option<PathBuf>,
    home: Option<PathBuf>,
}

impl Here {
    pub fn of_this_build() -> Self {
        let env = |name| std::env::var_os(name);
        Self {
            installed: this_build(),
            curl: "curl".into(),
            settings: Settings::path(env("XDG_CONFIG_HOME").as_deref(), env("HOME").as_deref()),
            home: env("HOME").map(PathBuf::from),
        }
    }

    /// A published build in `file`, with its own `curl`, settings and home.
    #[cfg(test)]
    pub fn given(
        version: &str,
        file: PathBuf,
        curl: PathBuf,
        settings: PathBuf,
        home: PathBuf,
    ) -> Self {
        Self {
            installed: Some(Installed {
                version: Version::parse(version).expect("a version"),
                file,
            }),
            curl,
            settings: Some(settings),
            home: Some(home),
        }
    }

    /// None for a build that was not published.
    pub fn version(&self) -> Option<String> {
        let installed = self.installed.as_ref()?;
        Some(installed.version.to_string())
    }

    /// A build that a package of the system put there: it is updated with the other packages.
    pub fn is_of_a_package(&self) -> bool {
        let (Some(installed), Some(home)) = (&self.installed, &self.home) else {
            return false;
        };
        !is_in_home(&installed.file, home)
    }

    /// The channel the command would look at: the one chosen last, or that of this build.
    pub fn channel(&self) -> Option<Channel> {
        let installed = self.installed.as_ref()?;
        let settings = self.settings.as_deref().map(Settings::read);
        let kept = settings.and_then(|settings| settings.ok()?.channel().ok()?);
        Some(kept.unwrap_or(installed.version.channel()))
    }

    /// Whether the window looks for a new version as it starts.
    pub fn looks_at_start(&self) -> bool {
        let settings = self.settings.as_deref().map(Settings::read);
        let settings = settings.and_then(Result::ok);
        settings.is_none_or(|settings| settings.looks_at_start())
    }

    pub fn look_at_start(&self, looks: bool) -> Result<(), Failure> {
        self.keep(|settings| settings.set_looks_at_start(looks))
    }

    fn keep(&self, change: impl FnOnce(&mut Settings)) -> Result<(), Failure> {
        let Some(path) = &self.settings else {
            let what = "the settings are not kept: HOME is not set";
            return Err(Failure::of_kind(Code::Unreadable, "settings", None, what));
        };
        let failed = |error: io::Error| {
            Failure::of_kind(Code::Unreadable, "settings", Some(path), error.to_string())
        };
        let mut settings = Settings::read(path).map_err(failed)?;
        change(&mut settings);
        settings.write(path).map_err(failed)
    }

    /// What `ka update --check` says, or `ka update --channel <channel> --check`: nothing is kept.
    pub fn look(&self, channel: Option<Channel>) -> Result<Update, Failure> {
        let options = Options {
            channel,
            check: true,
            to: None,
            yes: false,
        };
        update(&options, self.world(None))
    }

    /// What `ka update --version <to> --yes` does, with `--channel <channel>` when one was chosen: `to`
    /// was looked for, and a lower one was asked about first.
    pub fn install(
        &self,
        to: &str,
        channel: Option<Channel>,
        watch: &Watch,
    ) -> Result<Update, Failure> {
        let options = Options {
            channel,
            check: false,
            to: Some(to.to_owned()),
            yes: true,
        };
        update(&options, self.world(Some(watch)))
    }

    fn world<'a>(&self, watch: Option<&'a Watch>) -> World<'a> {
        World {
            installed: self.installed.clone(),
            curl: self.curl.clone(),
            settings: self.settings.clone(),
            confirm: None,
            watch,
        }
    }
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
    let Some(installed) = world.installed else {
        let what = "this build was not published, so it is not updated: install a published one with tools/install.sh";
        return Err(Failure::of_kind(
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
            Failure::of_kind(Code::Unreadable, "settings", Some(path), error.to_string())
        };
        settings = Settings::read(path).map_err(failed)?;
        kept = settings.channel().map_err(failed)?;
    }
    let channel = options.channel.or(kept).unwrap_or(from.channel());

    let releases = releases(&world.curl)?;
    let target = match wanted {
        Some(wanted) => {
            if !releases.iter().any(|release| release.version == wanted) {
                let what = format!("there is no release {wanted}");
                return Err(Failure::of_kind(Code::Usage, "no_release", None, what));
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
        size: None,
    };
    let Some(target) = target else {
        return Ok(done);
    };
    done.older = target < from;
    let release = releases.iter().find(|release| release.version == target);
    done.size = release.and_then(|release| release.size);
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
                return Err(Failure::of_kind(Code::Usage, "older", None, what));
            };
            if !confirm(&question) {
                done.action = Action::Declined;
                return Ok(done);
            }
        }
        install(&world.curl, &installed.file, target, world.watch)?;
        done.action = Action::Installed;
    }
    // By the current version too: the one that installed it may not know of the entry.
    write_entry(&installed.file);

    if let Some(chosen) = options.channel {
        let not_kept = |path: Option<&Path>, why: &str| {
            let what = format!("{target} is installed, but the channel is not kept: {why}");
            Failure::of_kind(Code::Unreadable, "settings", path, what)
        };
        let Some(path) = &world.settings else {
            return Err(not_kept(None, "HOME is not set"));
        };
        settings.set_channel(chosen);
        settings
            .write(path)
            .map_err(|error| not_kept(Some(path), &error.to_string()))?;
    }
    Ok(done)
}

/// The releases that can be installed: published, and named as a version.
fn releases(curl: &Path) -> Result<Vec<Release>, Failure> {
    #[derive(Deserialize)]
    struct Listed {
        tag_name: String,
        draft: bool,
        body: Option<String>,
        #[serde(default)]
        assets: Vec<Asset>,
    }
    #[derive(Deserialize)]
    struct Asset {
        name: String,
        size: u64,
    }
    let doing = "the releases cannot be read";
    let mut all = Vec::new();
    for page in 1..=MOST_PAGES {
        let url = format!(
            "https://api.github.com/repos/{REPOSITORY}/releases?per_page={PAGE}&page={page}"
        );
        let listed = fetch(curl, &url, MOST_LIST, None, None, doing)?;
        let listed: Vec<Listed> = serde_json::from_slice(&listed).map_err(|error| {
            let what =
                format!("{doing}: GitHub answered something else than the list of the versions");
            not_given(what).detailed(error.to_string())
        })?;
        let last = listed.len() < PAGE;
        all.extend(listed);
        if last {
            break;
        }
    }
    let all: Vec<Listed> = all.into_iter().filter(|release| !release.draft).collect();
    let sizes: HashMap<&str, u64> = all
        .iter()
        .flat_map(|release| &release.assets)
        .map(|asset| (asset.name.as_str(), asset.size))
        .collect();
    let mut releases = parsed(all.iter().map(|release| {
        let notes = release.body.clone().unwrap_or_default();
        (release.tag_name.clone(), notes)
    }));
    for release in &mut releases {
        release.size = sizes.get(archive_of(release.version).as_str()).copied();
    }
    Ok(releases)
}

fn archive_of(version: Version) -> String {
    format!("kassets-{version}-x86_64-linux.tar.gz")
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
            Some(Release {
                version,
                changes,
                size: None,
            })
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
    newer.sort_by_key(|release| Reverse(release.version));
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

/// The kind keeps the word it had when `gh` was what asked GitHub.
fn not_given(what: String) -> Failure {
    Failure::of_kind(Code::ModelErrors, "gh", None, what)
}

/// What GitHub gives at `url`, or nothing when it is written in the file `to`. No token is sent,
/// even when there is one: the result is the same for everybody.
fn fetch(
    curl: &Path,
    url: &str,
    most: u64,
    to: Option<&Path>,
    watch: Option<&Watch>,
    doing: &str,
) -> Result<Vec<u8>, Failure> {
    let mut command = Command::new(curl);
    command
        .args(["--silent", "--show-error", "--fail", "--location"])
        .args(["--proto", "=https", "--proto-redir", "=https"])
        .args(["--max-redirs", "5", "--connect-timeout", "15"])
        // Under 1 kB/s for 30 seconds, it stops.
        .args(["--speed-limit", "1000", "--speed-time", "30"])
        .args(["--max-filesize", &most.to_string()])
        // On the standard output, before what is asked.
        .args(["--dump-header", "-"]);
    if let Some(to) = to {
        command.arg("--output").arg(to);
    }
    command.arg(url);
    let output = match watch {
        None => command.output().map(Some),
        Some(watch) => watched(&mut command, to, watch),
    };
    let output = output.map_err(|error| {
        not_given(match error.kind() {
            io::ErrorKind::NotFound => "curl is needed: install it, then try again".into(),
            _ => format!("curl does not start: {error}"),
        })
    })?;
    let Some(output) = output else {
        return Err(stopped(doing));
    };
    let (headers, body) = answer(&output.stdout);
    if output.status.success() {
        return Ok(body.to_vec());
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    if let Some(minutes) = minutes_to_wait(&headers, now.unwrap_or_default().as_secs()) {
        let s = if minutes == 1 { "" } else { "s" };
        return Err(not_given(format!(
            "{doing}: GitHub was asked too many questions from this address, try again in {minutes} minute{s}"
        )));
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let said = said.lines().find(|line| !line.trim().is_empty());
    let said = said.unwrap_or("curl failed");
    // In plain words first: the words of curl are for whoever looks further.
    let plainly = |why: &str| {
        let what = format!("{doing}: {why}");
        not_given(what).detailed(said)
    };
    Err(match output.status.code() {
        // No proxy, no address.
        Some(5 | 6) => plainly("GitHub cannot be reached, there is no network"),
        // Nothing listens there: no network is not known.
        Some(7) => plainly("GitHub cannot be reached"),
        // Too slow, or cut.
        Some(28 | 52 | 56) => plainly("GitHub cannot be reached, the network does not answer"),
        Some(22) => plainly("GitHub answered with an error"),
        // A certificate that is refused, or a handshake that fails.
        Some(35 | 60) => plainly("the secure connection to GitHub could not be made"),
        _ => plainly("GitHub could not be asked"),
    })
}

/// How often a download that is watched is looked at.
const WATCHED: Duration = Duration::from_millis(50);

/// `output`, the size of `to` noted as it grows. None once it is stopped: curl is then ended.
fn watched(command: &mut Command, to: Option<&Path>, watch: &Watch) -> io::Result<Option<Output>> {
    // Only the headers and a line of error come through them: they never fill.
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    loop {
        if Watch::is_stopped(Some(watch)) {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
        let is_done = child.try_wait()?.is_some();
        if let Some(to) = to {
            let size = fs::metadata(to).map_or(0, |about| about.len());
            watch.fetched.store(size, Ordering::Relaxed);
        }
        if is_done {
            return child.wait_with_output().map(Some);
        }
        thread::sleep(WATCHED);
    }
}

fn stopped(doing: &str) -> Failure {
    let what = format!("{doing}: it was stopped, so nothing is changed");
    Failure::of_kind(Code::ModelErrors, "stopped", None, what)
}

/// The headers of the last answer, and what follows them: a proxy and a redirection answer first.
fn answer(output: &[u8]) -> (String, &[u8]) {
    let (mut headers, mut rest) = (&[][..], output);
    while rest.starts_with(b"HTTP/") {
        let Some(end) = rest.windows(4).position(|four| four == b"\r\n\r\n") else {
            break;
        };
        (headers, rest) = (&rest[..end], &rest[end + 4..]);
    }
    (String::from_utf8_lossy(headers).into_owned(), rest)
}

/// When GitHub refuses because it was asked too much, how long it says to wait. `tools/install.sh`
/// holds the same rule.
fn minutes_to_wait(headers: &str, now: u64) -> Option<u64> {
    let status = headers.split_whitespace().nth(1)?;
    if !matches!(status, "403" | "429") {
        return None;
    }
    let number = |wanted: &str| {
        headers.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            let found = name.eq_ignore_ascii_case(wanted);
            found.then(|| value.trim().parse::<u64>().ok()).flatten()
        })
    };
    let seconds = match (number("retry-after"), number("x-ratelimit-remaining")) {
        (Some(seconds), _) => seconds,
        // The count starts again each hour: more would come from a clock that is wrong.
        (None, Some(0)) => number("x-ratelimit-reset")?.saturating_sub(now).min(3600),
        _ if status == "429" => 60,
        _ => return None,
    };
    Some(seconds.div_ceil(60).max(1))
}

/// A folder beside the file to replace, removed whatever happens.
struct Staging(PathBuf);

impl Staging {
    fn beside(folder: &Path) -> io::Result<Self> {
        Self::take_away_the_dead(folder);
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

    /// What an update that was killed left: its `Drop` never ran. Only a folder of that very form whose
    /// process is no more, never a link, nor what another update that runs is writing.
    fn take_away_the_dead(folder: &Path) {
        // Without it, every process would look gone.
        if !Path::new("/proc/self").exists() {
            return;
        }
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(process) = name.to_str().and_then(process_of_staging) else {
                continue;
            };
            // The type of the entry itself: a link is not followed.
            let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if is_folder && !Path::new("/proc").join(process).exists() {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
}

/// The process of a name that `Staging::beside` gives: `.kassets.<pid>.<n>`.
fn process_of_staging(name: &str) -> Option<&str> {
    let (process, n) = name.strip_prefix(".kassets.")?.split_once('.')?;
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    (is_number(process) && is_number(n)).then_some(process)
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Puts `version` in the place of `file`, in one step, once it is checked. A window that is open
/// keeps the file it was started from.
fn install(
    curl: &Path,
    file: &Path,
    version: Version,
    watch: Option<&Watch>,
) -> Result<(), Failure> {
    let unwritable = |path: &Path, error: io::Error| {
        let what = format!("it cannot be replaced, so nothing is changed: {error}");
        Failure::of_kind(Code::ModelErrors, "not_writable", Some(path), what)
    };
    let file = fs::canonicalize(file).map_err(|error| unwritable(file, error))?;
    let folder = file.parent().unwrap_or(Path::new("/"));
    let staging = Staging::beside(folder).map_err(|error| unwritable(folder, error))?;
    let staged = &staging.0;

    let archive = archive_of(version);
    let sum = format!("{archive}.sha256");
    let from = format!("https://github.com/{REPOSITORY}/releases/download/v{version}");
    let doing = format!("{version} cannot be downloaded");
    for (name, most) in [(&sum, MOST_SUM), (&archive, MOST_ARCHIVE)] {
        let to = staged.join(name);
        fetch(
            curl,
            &format!("{from}/{name}"),
            most,
            Some(&to),
            watch,
            &doing,
        )?;
    }

    let damaged = |what: &str| {
        let what = format!("{version} {what}: nothing is changed");
        Failure::of_kind(Code::ModelErrors, "damaged", None, what)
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
    // The last moment a stop changes nothing.
    if Watch::is_stopped(watch) {
        return Err(stopped(&doing));
    }
    File::open(&new)
        .and_then(|new| new.sync_all())
        .and_then(|()| fs::rename(&new, &file))
        .map_err(|error| unwritable(&file, error))
}

/// The version that is there writes its own entry in the menu. An older one refuses the option, as a
/// wrong command: it has none.
fn write_entry(program: &Path) {
    let output = Command::new(program)
        .args(["update", "--desktop-entry"])
        .output();
    let why = match output {
        Ok(output) if output.status.success() => return,
        Ok(output) if output.status.code() == Some(Code::Usage as i32) => return,
        Ok(output) => String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        Err(error) => error.to_string(),
    };
    let what = format!("Kassets is not written in the menu of the desktop: {why}");
    message_line("warning", None, None, &what);
}

fn tool(folder: &Path, name: &str, args: &[&str]) -> Result<Output, Failure> {
    let output = Command::new(name).current_dir(folder).args(args).output();
    output.map_err(|error| {
        let what = format!("{name} does not start, so nothing is changed: {error}");
        Failure::of_kind(Code::ModelErrors, "tool", None, what)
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
        size: _,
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
            text.push_str(&format!("  and {} more\n", grouped(*more as u64)));
        }
    }
    text
}

#[cfg(test)]
pub(crate) mod tests;
