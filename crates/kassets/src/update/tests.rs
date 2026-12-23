//! The command, with a published build that is a file of its own and a false `gh`: the binary of
//! the tests is a local build, which is never replaced.

use std::os::unix::fs::{PermissionsExt, symlink};

use serde_json::json;
use tempfile::TempDir;

use super::*;

/// A home with an installed version, and what is published.
struct Home {
    folder: TempDir,
    released: Vec<serde_json::Value>,
}

impl Home {
    fn new(installed: &str) -> Self {
        let folder = TempDir::new().unwrap();
        let gh = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/common/false-gh.sh");
        symlink(gh, folder.path().join("gh")).unwrap();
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

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn list(&mut self) {
        let list = serde_json::Value::from(self.released.clone());
        fs::write(self.path("releases.json"), list.to_string()).unwrap();
    }

    /// A release whose binary says `says`.
    fn publish_saying(&mut self, version: &str, says: &str, notes: &str) {
        let release = self.path("releases").join(format!("v{version}"));
        let pack = self.path("pack");
        fs::create_dir_all(&release).unwrap();
        fs::create_dir_all(&pack).unwrap();
        // Packed by a shell: the file that is started is never open for writing here.
        let archive = format!("kassets-{version}-x86_64-linux.tar.gz");
        let script = "printf '#!/bin/sh\\necho \"%s\"\\n' \"$1\" >kassets && chmod 755 kassets \
                      && tar -czf \"$2/$3\" kassets && cd \"$2\" && sha256sum \"$3\" >\"$3.sha256\"";
        let status = Command::new("sh")
            .current_dir(&pack)
            .args(["-c", script, "sh", says])
            .arg(&release)
            .arg(&archive)
            .status()
            .unwrap();
        assert!(status.success());
        self.released
            .push(json!({"tag_name": format!("v{version}"), "draft": false, "body": notes}));
        self.list();
    }

    fn publish(&mut self, version: &str) {
        let says = format!("kassets {version} (beta, 0123456789ab)");
        self.publish_saying(version, &says, &format!("- feat: of {version}\n"));
    }

    fn settings(&self) -> PathBuf {
        self.path("config/kassets/settings.toml")
    }

    fn world(&self, installed: &str) -> World<'static> {
        World {
            installed: Some(Installed {
                version: Version::parse(installed).unwrap(),
                file: self.path("bin/ka"),
            }),
            gh: self.path("gh"),
            settings: Some(self.settings()),
            confirm: None,
        }
    }

    /// What the installed file holds: the version it says, or what `new` wrote.
    fn installed(&self) -> String {
        let text = fs::read_to_string(self.path("bin/kassets")).unwrap();
        match text.split_once("kassets ") {
            Some((_, rest)) => rest.split(' ').next().unwrap().to_owned(),
            None => text,
        }
    }

    fn nothing_left(&self) {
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
    let failure = result.expect_err("refused");
    let code = failure.code() as i32;
    (failure.into_error().message().to_owned(), code)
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
fn a_damaged_archive_leaves_the_installed_version() {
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
fn gh_missing_or_signed_out_says_what_to_do() {
    let home = Home::new("old");
    let mut world = home.world("0.1.0-beta.1");
    world.gh = home.path("no-gh");
    let (message, code) = refused(update(&plain(), world));
    assert!(message.contains("https://cli.github.com"), "{message}");
    assert_eq!(code, 1);

    fs::write(home.path("signed-out"), "").unwrap();
    let (message, _) = refused(update(&plain(), home.world("0.1.0-beta.1")));
    assert!(message.contains("gh auth login"), "{message}");
    assert_eq!(home.installed(), "old");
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
