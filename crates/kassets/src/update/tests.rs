//! The command, with a published build that is a file of its own and a false `curl`: the binary of
//! the tests is a local build, which is never replaced.

use std::os::unix::fs::{PermissionsExt, symlink};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;
use tempfile::TempDir;

use super::*;

/// A home with an installed version, and what is published. The tests of the window use it too.
pub(crate) struct Home {
    folder: TempDir,
    /// The newest last.
    released: Vec<serde_json::Value>,
}

impl Home {
    pub(crate) fn new(installed: &str) -> Self {
        let folder = TempDir::new().unwrap();
        let curl = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/common/false-curl.sh");
        symlink(curl, folder.path().join("curl")).unwrap();
        fs::create_dir(folder.path().join("bin")).unwrap();
        fs::write(folder.path().join("bin/kassets"), installed).unwrap();
        symlink("kassets", folder.path().join("bin/ka")).unwrap();
        let mut home = Self {
            folder,
            released: Vec::new(),
        };
        home.list();
        home
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// As GitHub does: the newest first, a hundred to a page, and an empty page after the last.
    fn list(&mut self) {
        let newest: Vec<_> = self.released.iter().rev().cloned().collect();
        let mut pages: Vec<_> = newest.chunks(100).map(<[_]>::to_vec).collect();
        pages.push(Vec::new());
        for (n, page) in pages.into_iter().enumerate() {
            let page = serde_json::Value::from(page).to_string();
            fs::write(self.path(&format!("releases-{}.json", n + 1)), page).unwrap();
        }
    }

    /// Only listed: it cannot be downloaded.
    fn list_tag(&mut self, tag: &str, notes: &str) {
        self.released
            .push(json!({"tag_name": tag, "draft": false, "body": notes}));
    }

    /// A release whose binary says `says`.
    pub(crate) fn publish_saying(&mut self, version: &str, says: &str, notes: &str) {
        let release = self.path("releases").join(format!("v{version}"));
        let pack = self.path("pack");
        fs::create_dir_all(&release).unwrap();
        fs::create_dir_all(&pack).unwrap();
        // Packed by a shell: the file that is started is never open for writing here.
        let archive = format!("kassets-{version}-x86_64-linux.tar.gz");
        let script = "printf '#!/bin/sh\\necho \"%s\"\\n' \"$1\" >kassets && chmod 755 kassets \
                      && ln -sf kassets ka && tar -czf \"$2/$3\" kassets ka && cd \"$2\" && sha256sum \"$3\" >\"$3.sha256\"";
        let status = Command::new("sh")
            .current_dir(&pack)
            .args(["-c", script, "sh", says])
            .arg(&release)
            .arg(&archive)
            .status()
            .unwrap();
        assert!(status.success());
        let size = fs::metadata(release.join(&archive)).unwrap().len();
        let assets = json!([{"name": archive, "size": size}]);
        let tag = format!("v{version}");
        self.released
            .push(json!({"tag_name": tag, "draft": false, "body": notes, "assets": assets}));
        self.list();
    }

    pub(crate) fn publish(&mut self, version: &str) {
        let says = format!("kassets {version} (beta, 0123456789ab)");
        self.publish_saying(version, &says, &format!("- feat: of {version}\n"));
    }

    pub(crate) fn settings(&self) -> PathBuf {
        self.path("config/kassets/settings.toml")
    }

    fn world<'a>(&self, installed: &str) -> World<'a> {
        World {
            installed: Some(Installed {
                version: Version::parse(installed).unwrap(),
                file: self.path("bin/ka"),
            }),
            curl: self.path("curl"),
            settings: Some(self.settings()),
            confirm: None,
            watch: None,
        }
    }

    /// What the window is given, for a build installed in this home.
    pub(crate) fn here(&self, installed: &str) -> Here {
        let (file, curl) = (self.path("bin/ka"), self.path("curl"));
        Here::given(installed, file, curl, self.settings(), self.path(""))
    }

    /// What the installed file holds: the version it says, or what `new` wrote.
    pub(crate) fn installed(&self) -> String {
        let text = fs::read_to_string(self.path("bin/kassets")).unwrap();
        match text.split_once("kassets ") {
            Some((_, rest)) => rest.split(' ').next().unwrap().to_owned(),
            None => text,
        }
    }

    /// The arguments of each `curl`, one line for each.
    pub(crate) fn asked(&self) -> Vec<String> {
        let asked = fs::read_to_string(self.path("asked")).unwrap_or_default();
        asked.lines().map(str::to_owned).collect()
    }

    /// What `tools/install.sh` installs in a folder of its own, or `none`, and what it says.
    fn script(&self, args: &[&str]) -> (String, String) {
        let user = self.path("user");
        let _ = fs::remove_dir_all(&user);
        let output = Command::new("sh")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/install.sh"))
            .args(args)
            .env_clear()
            .env("HOME", &user)
            .env("PATH", format!("{}:/usr/bin:/bin", self.path("").display()))
            .output()
            .unwrap();
        let there = fs::read_to_string(user.join(".local/bin/kassets"));
        let version = there.ok().and_then(|text| {
            let (_, rest) = text.split_once("kassets ")?;
            Some(rest.split(' ').next()?.to_owned())
        });
        assert_eq!(output.status.success(), version.is_some());
        let said = String::from_utf8(output.stderr).unwrap();
        (version.unwrap_or("none".into()), said)
    }

    pub(crate) fn nothing_left(&self) {
        let mut names: Vec<_> = fs::read_dir(self.path("bin"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, ["ka", "kassets"]);
        assert!(
            fs::symlink_metadata(self.path("bin/ka"))
                .unwrap()
                .is_symlink()
        );
    }
}

fn plain() -> Options {
    Options {
        channel: None,
        check: false,
        to: None,
        yes: false,
    }
}

fn chosen(channel: Channel) -> Options {
    Options {
        channel: Some(channel),
        ..plain()
    }
}

fn refused(result: Result<Update, Failure>) -> (String, i32) {
    let (message, _, code) = refused_with_detail(result);
    (message, code)
}

/// The same, and what a tool said under the message.
fn refused_with_detail(result: Result<Update, Failure>) -> (String, Option<String>, i32) {
    let failure = result.expect_err("refused");
    let code = failure.code() as i32;
    let error = failure.into_error();
    (
        error.message().to_owned(),
        error.detail().map(str::to_owned),
        code,
    )
}

#[test]
fn the_channels_give_what_the_cases_say() {
    let cases = include_str!("../../../../tools/channel-cases.txt");
    for case in cases.lines().filter(|l| !l.starts_with('#')) {
        let mut words = case.split_whitespace();
        let channel = Channel::parse(words.next().unwrap()).unwrap();
        let expected = words.next().unwrap();
        let published = parsed(
            words
                .filter(|tag| !tag.starts_with("draft:"))
                .map(|tag| (tag.to_owned(), String::new())),
        );
        let found = choose(channel, published.iter().map(|release| release.version));
        let found = found.map_or("none".into(), |version| format!("v{version}"));
        assert_eq!(found, expected, "{case}");
    }
}

#[test]
fn update_installs_the_latest_of_the_channel_in_use() {
    let mut home = Home::new("old");
    home.publish("0.1.0-beta.1");
    home.publish("0.1.0-beta.2");
    home.publish("0.1.0-beta.3");
    let done = update(&plain(), home.world("0.1.0-beta.1")).unwrap();
    assert_eq!(home.installed(), "0.1.0-beta.3");
    assert_eq!(
        text(&done, &plain()),
        "0.1.0-beta.1 -> 0.1.0-beta.3\n  feat: of 0.1.0-beta.3\n  feat: of 0.1.0-beta.2\n"
    );
    assert!(!home.settings().exists(), "no choice was made");
    home.nothing_left();

    let done = update(&plain(), home.world("0.1.0-beta.3")).unwrap();
    assert_eq!(
        text(&done, &plain()),
        "already the latest beta: 0.1.0-beta.3\n"
    );
}

#[test]
fn the_version_that_is_there_writes_its_entry_in_the_menu() {
    let mut home = Home::new("old");
    // It notes beside itself what else it is asked.
    let says = "kassets 0.1.0-beta.2 (beta, 0)$(echo $* >>$(dirname $0)/noted)";
    home.publish_saying("0.1.0-beta.2", says, "");
    let asked = || fs::read_to_string(home.path("bin/noted")).unwrap_or_default();
    let check = Options {
        check: true,
        ..plain()
    };
    update(&check, home.world("0.1.0-beta.1")).unwrap();
    assert_eq!(asked(), "");
    update(&plain(), home.world("0.1.0-beta.1")).unwrap();
    assert_eq!(asked(), "update --desktop-entry\n");
    // The one from before the entry did not ask for it: the next update does.
    update(&plain(), home.world("0.1.0-beta.2")).unwrap();
    assert_eq!(asked(), "update --desktop-entry\n".repeat(2));
}

#[test]
fn a_channel_that_is_chosen_is_kept() {
    let mut home = Home::new("old");
    home.publish("0.1.0-beta.1");
    home.publish("0.2.0-next.1");
    update(&chosen(Channel::Next), home.world("0.1.0-beta.1")).unwrap();
    assert_eq!(home.installed(), "0.2.0-next.1");
    let kept = fs::read_to_string(home.settings()).unwrap();
    assert_eq!(kept, "channel = \"next\"\n");

    home.publish("0.2.0-next.2");
    // The kept choice, not the channel of what is installed.
    update(&plain(), home.world("0.1.0-beta.1")).unwrap();
    assert_eq!(home.installed(), "0.2.0-next.2");
}

#[test]
fn beta_gives_the_stable_version_when_it_is_above() {
    let mut home = Home::new("old");
    home.publish("0.1.0-beta.9");
    home.publish("0.1.0");
    update(&plain(), home.world("0.1.0-beta.9")).unwrap();
    assert_eq!(home.installed(), "0.1.0");
}

#[test]
fn an_empty_channel_says_so_and_changes_nothing() {
    let mut home = Home::new("old");
    home.publish("0.1.0-beta.1");
    for channel in [Channel::Next, Channel::Stable] {
        let done = update(&chosen(channel), home.world("0.1.0-beta.1")).unwrap();
        let name = channel.name();
        assert_eq!(
            text(&done, &plain()),
            format!("no version in the {name} channel yet: nothing is changed\n")
        );
    }
    assert_eq!(home.installed(), "old");
    assert!(!home.settings().exists());
}

#[test]
fn check_installs_nothing() {
    let mut home = Home::new("old");
    home.publish("0.1.0-beta.2");
    let options = Options {
        check: true,
        ..chosen(Channel::Beta)
    };
    let done = update(&options, home.world("0.1.0-beta.1")).unwrap();
    assert_eq!(done.action, Action::Available);
    assert_eq!(
        text(&done, &options),
        "0.1.0-beta.1 -> 0.1.0-beta.2, not installed (--check)\n  feat: of 0.1.0-beta.2\n"
    );
    assert_eq!(home.installed(), "old");
    assert!(!home.settings().exists());

    let done = update(&options, home.world("0.1.0-beta.2")).unwrap();
    assert_eq!(done.action, Action::Current);
}

#[test]
fn a_damaged_archive_is_not_installed() {
    let mut home = Home::new("old");
    home.publish("0.1.0-beta.2");
    let archive = home.path("releases/v0.1.0-beta.2/kassets-0.1.0-beta.2-x86_64-linux.tar.gz");
    let mut bytes = fs::read(&archive).unwrap();
    bytes.push(0);
    fs::write(&archive, bytes).unwrap();
    let (message, code) = refused(update(&chosen(Channel::Beta), home.world("0.1.0-beta.1")));
    assert!(message.contains("sum is wrong"), "{message}");
    assert_eq!(code, 1);
    assert_eq!(home.installed(), "old");
    assert!(!home.settings().exists());
    home.nothing_left();
}

#[test]
fn a_binary_that_is_not_the_version_asked_for_is_not_installed() {
    let mut home = Home::new("old");
    home.publish_saying("0.1.0-beta.2", "kassets 0.1.0-beta.1 (beta, 0)", "");
    let (message, _) = refused(update(&plain(), home.world("0.1.0-beta.1")));
    assert!(message.contains("is not what it says"), "{message}");
    assert_eq!(home.installed(), "old");
    home.nothing_left();
}

#[test]
fn going_to_an_older_version_is_asked_for() {
    let mut home = Home::new("old");
    home.publish("0.1.0-beta.1");
    home.publish("0.1.0-beta.2");
    let options = Options {
        to: Some("0.1.0-beta.1".into()),
        ..plain()
    };
    let (message, code) = refused(update(&options, home.world("0.1.0-beta.2")));
    assert_eq!(
        message,
        "0.1.0-beta.1 is older than 0.1.0-beta.2: add --yes to install it"
    );
    assert_eq!(code, 2);

    let mut asked = String::new();
    let mut no = |question: &str| {
        asked = question.to_owned();
        false
    };
    let mut world = home.world("0.1.0-beta.2");
    world.confirm = Some(&mut no);
    let done = update(&options, world).unwrap();
    assert_eq!(text(&done, &options), "nothing is changed\n");
    assert_eq!(
        asked,
        "0.1.0-beta.1 is older than 0.1.0-beta.2. Install it?"
    );
    assert_eq!(home.installed(), "old");

    let yes = Options {
        yes: true,
        ..options
    };
    let done = update(&yes, home.world("0.1.0-beta.2")).unwrap();
    assert_eq!(
        text(&done, &yes),
        "0.1.0-beta.2 -> 0.1.0-beta.1 (an older version)\n"
    );
    assert_eq!(home.installed(), "0.1.0-beta.1");
}

#[test]
fn a_dozen_changes_at_most_are_said() {
    let mut home = Home::new("old");
    let notes: String = (1..=14).map(|n| format!("- fix: {n}\n")).collect();
    home.publish_saying("0.1.0-beta.2", "kassets 0.1.0-beta.2 (beta, 0)", &notes);
    let done = update(&plain(), home.world("0.1.0-beta.1")).unwrap();
    assert_eq!(done.changes.len(), 12);
    assert!(text(&done, &plain()).ends_with("  fix: 12\n  and 2 more\n"));
}

#[test]
fn a_version_that_is_not_published_is_refused() {
    let mut home = Home::new("old");
    home.publish("0.1.0-beta.1");
    for (to, said) in [
        ("9.9.9", "there is no release"),
        ("latest", "is not a version"),
    ] {
        let options = Options {
            to: Some(to.into()),
            ..plain()
        };
        let (message, code) = refused(update(&options, home.world("0.1.0-beta.1")));
        assert!(message.contains(said), "{message}");
        assert_eq!(code, 2);
    }
}

#[test]
fn an_update_needs_no_account() {
    let mut home = Home::new("old");
    home.publish("0.1.0-beta.2");
    update(&plain(), home.world("0.1.0-beta.1")).unwrap();
    assert_eq!(home.installed(), "0.1.0-beta.2");
    let asked = home.asked();
    let counted = asked.iter().filter(|line| line.contains("api.github.com"));
    assert_eq!(counted.count(), 1, "{asked:?}");
    for line in asked {
        // Nothing that says who asks, even when an account is there.
        for word in ["--header", "--user", "--netrc", "--oauth2", "-H", "-u "] {
            assert!(!line.contains(word), "{line}");
        }
    }

    let mut world = home.world("0.1.0-beta.1");
    world.curl = home.path("no-curl");
    let (message, code) = refused(update(&plain(), world));
    assert!(message.contains("curl is needed"), "{message}");
    assert_eq!(code, 1);
}

#[test]
fn too_many_questions_to_github_is_said() {
    let mut home = Home::new("old");
    home.publish("0.1.0-beta.2");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let reset = now.as_secs() + 11 * 60 + 30;
    let used = format!("x-ratelimit-remaining: 0\r\nX-RateLimit-Reset: {reset}\r\n");
    // What the command says, and what the script of the installer says.
    for (status, headers, said, words) in [
        (
            403,
            used.as_str(),
            "again in 12 minutes",
            "again in 12 minutes",
        ),
        (
            429,
            "Retry-After: 61\r\n",
            "again in 2 minutes",
            "again in 2 minutes",
        ),
        (429, "", "again in 1 minute", "again in 1 minute"),
        // A refusal that is not about the number of questions: the words of curl come second.
        (
            403,
            "x-ratelimit-remaining: 41\r\n",
            "error: 403",
            "GitHub answered with an error",
        ),
    ] {
        let refusal = format!("HTTP/2 {status} \r\nserver: github.com\r\n{headers}\r\n");
        fs::write(home.path("refused"), refusal).unwrap();
        let (message, detail, code) =
            refused_with_detail(update(&plain(), home.world("0.1.0-beta.1")));
        assert!(message.contains(words), "{message}");
        assert_eq!(code, 1);
        if words != said {
            assert_eq!(message, format!("the releases cannot be read: {words}"));
            assert!(detail.unwrap().contains(said));
        }
        assert_eq!(home.installed(), "old");
        let (installed, message) = home.script(&[]);
        assert_eq!(installed, "none");
        assert!(message.contains(said), "{message}");
    }
}

#[test]
fn what_curl_says_is_said_in_plain_words_first() {
    let mut home = Home::new("old");
    home.publish("0.1.0-beta.2");
    for (code, words) in [
        (6, "GitHub cannot be reached, there is no network"),
        (7, "GitHub cannot be reached"),
        (28, "GitHub cannot be reached, the network does not answer"),
        (35, "the secure connection to GitHub could not be made"),
        (60, "the secure connection to GitHub could not be made"),
        (22, "GitHub answered with an error"),
        (99, "GitHub could not be asked"),
    ] {
        fs::write(home.path("fails"), code.to_string()).unwrap();
        let world = home.world("0.1.0-beta.1");
        let (message, detail, _) = refused_with_detail(update(&plain(), world));
        assert!(
            message.ends_with(&format!(": {words}")),
            "{code}: {message}"
        );
        assert_eq!(
            detail.as_deref(),
            Some(&*format!("curl: ({code}) Something the test wants"))
        );
    }
}

#[test]
fn what_a_tool_said_is_in_the_json_too() {
    let home = Home::new("old");
    fs::write(home.path("offline"), "").unwrap();
    let error = update(&plain(), home.world("0.1.0-beta.1"))
        .expect_err("offline")
        .into_error();
    let json = serde_json::to_value(&error).unwrap();
    assert_eq!(
        json["detail"],
        "curl: (6) Could not resolve host: api.github.com"
    );
    assert_eq!(json["message"], error.message());
    // An error that no tool spoke of has none.
    let json = serde_json::to_value(Failure::usage("no").into_error()).unwrap();
    assert_eq!(json["detail"], serde_json::Value::Null);
}

#[test]
fn no_network_is_said() {
    let mut home = Home::new("old");
    home.publish("0.1.0-beta.2");
    fs::write(home.path("offline"), "").unwrap();
    let (message, code) = refused(update(&chosen(Channel::Beta), home.world("0.1.0-beta.1")));
    assert!(message.contains("GitHub cannot be reached"), "{message}");
    assert_eq!(code, 1);
    assert_eq!(home.installed(), "old");
    assert!(!home.settings().exists());
    home.nothing_left();
    let (installed, message) = home.script(&[]);
    assert_eq!(installed, "none");
    assert!(message.contains("GitHub cannot be reached"), "{message}");
}

#[test]
fn the_script_and_the_command_choose_the_same_version() {
    let same = |home: &Home, channel: &str, expected: &str| {
        fs::write(home.path("bin/kassets"), "none").unwrap();
        let options = chosen(Channel::parse(channel).unwrap());
        // From a version under all the others, that none of them is.
        update(&options, home.world("0.0.0")).unwrap();
        assert_eq!(home.installed(), expected, "the command, {channel}");
        let (installed, said) = home.script(&["--channel", channel]);
        assert_eq!(installed, expected, "the script, {channel}: {said}");
    };
    let cases = include_str!("../../../../tools/channel-cases.txt");
    for case in cases.lines().filter(|l| !l.starts_with('#')) {
        let mut words = case.split_whitespace();
        let (channel, expected) = (words.next().unwrap(), words.next().unwrap());
        let mut home = Home::new("none");
        // Without an account a draft is not in the list.
        for tag in words.filter(|tag| !tag.starts_with("draft:")) {
            home.list_tag(tag, "- fix: \"tag_name\": \"v9.9.9\"");
        }
        match expected.strip_prefix('v') {
            Some(version) => home.publish(version),
            None => home.list(),
        }
        same(&home, channel, expected.trim_start_matches('v'));
    }

    // A stable version behind more betas than a page holds.
    let mut home = Home::new("none");
    home.publish("0.1.0");
    for n in 1..=120 {
        home.list_tag(&format!("v0.2.0-beta.{n}"), "");
    }
    home.publish("0.2.0-beta.121");
    same(&home, "stable", "0.1.0");
    same(&home, "beta", "0.2.0-beta.121");
}

#[test]
fn a_build_that_was_not_published_is_not_replaced() {
    assert!(installed(None, None).is_none());
    assert!(installed(Some("0.1.0-beta.1"), Some("try")).is_none());
    assert!(installed(Some("0.1.0-beta.1"), Some("beta")).is_some());
    let home = Home::new("old");
    let mut world = home.world("0.1.0-beta.1");
    world.installed = None;
    let (message, _) = refused(update(&plain(), world));
    assert!(message.contains("was not published"), "{message}");
}

#[test]
fn a_folder_that_cannot_be_written_is_not_touched() {
    let mut home = Home::new("old");
    home.publish("0.1.0-beta.2");
    let bin = home.path("bin");
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o555)).unwrap();
    let result = update(&plain(), home.world("0.1.0-beta.1"));
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    let (message, _) = refused(result);
    assert!(message.contains("nothing is changed"), "{message}");
    assert_eq!(home.installed(), "old");
}

#[test]
fn two_updates_at_once_break_nothing() {
    let mut home = Home::new("old");
    home.publish("0.1.0-beta.2");
    std::thread::scope(|scope| {
        let both = [(), ()]
            .map(|()| scope.spawn(|| update(&plain(), home.world("0.1.0-beta.1")).map(drop)));
        for one in both {
            assert!(one.join().unwrap().is_ok());
        }
    });
    assert_eq!(home.installed(), "0.1.0-beta.2");
    home.nothing_left();
}

#[test]
fn a_damaged_file_of_settings_stops_the_update() {
    let mut home = Home::new("old");
    home.publish("0.1.0-beta.2");
    fs::create_dir_all(home.settings().parent().unwrap()).unwrap();
    fs::write(home.settings(), "channel = ").unwrap();
    let (_, code) = refused(update(&chosen(Channel::Beta), home.world("0.1.0-beta.1")));
    assert_eq!(code, 3);
    assert_eq!(home.installed(), "old");
    assert_eq!(fs::read_to_string(home.settings()).unwrap(), "channel = ");
}

#[test]
fn a_download_that_is_watched_says_how_far_and_can_be_stopped() {
    let mut home = Home::new("old");
    home.publish("0.1.0-beta.2");
    let here = home.here("0.1.0-beta.1");
    let found = here.look(None).unwrap();
    assert_eq!(found.action, Action::Available);
    let archive = home.path("releases/v0.1.0-beta.2/kassets-0.1.0-beta.2-x86_64-linux.tar.gz");
    let size = fs::metadata(archive).unwrap().len();
    assert_eq!(found.size, Some(size));

    let watch = Watch::default();
    watch.stop.store(true, Ordering::Relaxed);
    let (message, code) = refused(here.install("0.1.0-beta.2", None, &watch));
    assert_eq!(
        message,
        "0.1.0-beta.2 cannot be downloaded: it was stopped, so nothing is changed"
    );
    assert_eq!(code, 1);
    assert_eq!(home.installed(), "old");
    home.nothing_left();

    let watch = Watch::default();
    let done = here.install("0.1.0-beta.2", None, &watch).unwrap();
    assert_eq!(done.action, Action::Installed);
    assert_eq!(home.installed(), "0.1.0-beta.2");
    assert_eq!(watch.fetched.load(Ordering::Relaxed), size);
    home.nothing_left();
}

#[test]
fn what_a_killed_update_left_is_taken_away_by_the_next() {
    let mut home = Home::new("old");
    home.publish("0.1.0-beta.2");
    let gone = {
        let mut child = Command::new("true").spawn().unwrap();
        child.wait().unwrap();
        child.id()
    };
    let left = home.path(&format!("bin/.kassets.{gone}.0"));
    fs::create_dir(&left).unwrap();
    fs::write(
        left.join("kassets-0.1.0-beta.2-x86_64-linux.tar.gz"),
        "half",
    )
    .unwrap();
    // The first process never ends; the others are not of that very form, or are links.
    let running = home.path("bin/.kassets.1.0");
    let other = home.path(&format!("bin/.kassets.{gone}"));
    let elsewhere = home.path("elsewhere");
    let link = home.path(&format!("bin/.kassets.{gone}.1"));
    for folder in [&running, &other, &elsewhere] {
        fs::create_dir(folder).unwrap();
        fs::write(folder.join("mine"), "mine").unwrap();
    }
    symlink(&elsewhere, &link).unwrap();

    let done = update(&plain(), home.world("0.1.0-beta.1")).unwrap();
    assert_eq!(done.action, Action::Installed);
    assert!(!left.exists());
    for folder in [&running, &other, &elsewhere] {
        assert_eq!(fs::read_to_string(folder.join("mine")).unwrap(), "mine");
    }
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
}

#[test]
fn a_build_out_of_the_home_is_of_a_package() {
    let home = Home::new("old");
    assert!(!home.here("0.1.0").is_of_a_package());
    let elsewhere = TempDir::new().unwrap();
    let file = home.path("bin/ka");
    let here = Here::given(
        "0.1.0",
        file,
        home.path("curl"),
        home.settings(),
        elsewhere.path().into(),
    );
    assert!(here.is_of_a_package());
}
