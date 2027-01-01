//! A program that counts as published, put by `tools/install.sh` in a home of its own with a false
//! `curl`: the binary of the tests is a local build, which is never removed. The only variable that
//! a removal is told is `HOME`, and it is this home.

use std::os::unix::fs::{PermissionsExt, symlink};
use std::process::Command;
use std::thread;
use std::time::Duration;

use kassets_core::settings::{Channel, Settings};
use kassets_core::state::WindowState;
use tempfile::TempDir;

use super::*;

const CACHED: &str = ".cache/kassets/thumbnails/7/0123456789abcdef0123456789abcdef";
/// A movement that was noted, the pieces of a part, and one of each that was being written.
const KEPT: [&str; 4] = [
    ".cache/kassets/motions/1/0123456789abcdef0123456789abcdef",
    ".cache/kassets/motions/1/.4242-0",
    ".cache/kassets/pieces/1/0123456789abcdef0123456789abcdef",
    ".cache/kassets/pieces/1/.4242-1",
];

struct Home {
    /// Removed at the end.
    _folder: TempDir,
    user: PathBuf,
}

impl Home {
    /// With all that Kassets writes for a user.
    fn installed() -> Self {
        let folder = TempDir::new().unwrap();
        let root = fs::canonicalize(folder.path()).unwrap();
        let sources = Path::new(env!("CARGO_MANIFEST_DIR"));
        let curl = sources.join("tests/common/false-curl.sh");
        symlink(curl, root.join("curl")).unwrap();
        fs::create_dir(root.join("user")).unwrap();
        let pack = "mkdir -p releases/v0.1.0 && cd releases/v0.1.0 && archive=kassets-0.1.0-x86_64-linux.tar.gz \
                    && printf '#!/bin/sh\\n' >kassets && chmod 755 kassets && ln -s kassets ka \
                    && tar -czf $archive kassets ka && sha256sum $archive >$archive.sha256";
        let packed = Command::new("sh")
            .args(["-c", pack])
            .current_dir(&root)
            .status();
        assert!(packed.unwrap().success());
        let user = root.join("user");
        let installed = Command::new("sh")
            .arg(sources.join("../../tools/install.sh"))
            .arg("0.1.0")
            .env_clear()
            .env("HOME", &user)
            .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
            .output()
            .unwrap();
        assert!(installed.status.success(), "{installed:?}");

        let home = Self {
            _folder: folder,
            user,
        };
        assert!(home.program().is_file());
        // What a real program does when the script asks it.
        let desktop = Desktop::of(None, Some(home.user.as_os_str())).unwrap();
        desktop.write(&home.program()).unwrap();
        let mut settings = Settings::default();
        settings.set_channel(Channel::Next);
        let file = home.user.join(".config/kassets/settings.toml");
        settings.write(&file).unwrap();
        let state = home.user.join(".local/state/kassets/state.toml");
        state::keep_window(&state, &WindowState::default()).unwrap();
        let cached = home.user.join(CACHED);
        fs::create_dir_all(cached.parent().unwrap()).unwrap();
        fs::write(cached, "a picture").unwrap();
        for kept in KEPT {
            let kept = home.user.join(kept);
            fs::create_dir_all(kept.parent().unwrap()).unwrap();
            fs::write(kept, "a movement").unwrap();
        }
        home
    }

    fn program(&self) -> PathBuf {
        self.user.join(".local/bin/kassets")
    }

    fn remove(&self, program: &Path, answer: bool) -> Result<Report, Failure> {
        let env = |name: &str| (name == "HOME").then(|| self.user.clone().into_os_string());
        let mut confirm = |_: &Report| answer;
        let world = World {
            env: &env,
            program: program.to_owned(),
            is_published: true,
            confirm: Some(&mut confirm),
        };
        remove(true, world)
    }

    fn is_there(&self, name: &str) -> bool {
        fs::symlink_metadata(self.user.join(name)).is_ok()
    }
}

#[test]
fn nothing_is_left_in_an_empty_home() {
    let home = Home::installed();
    let report = home.remove(&home.program(), true).unwrap();
    println!("{}", report.text());
    assert_eq!(report.action, "removed");
    assert!(report.failed.is_empty() && report.stays.is_empty());
    let left: Vec<_> = fs::read_dir(&home.user).unwrap().collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_no_removes_nothing_and_another_program_is_left() {
    let home = Home::installed();
    let report = home.remove(&home.program(), false).unwrap();
    assert_eq!(report.action, "declined");
    assert!(home.program().is_file() && home.is_there(CACHED));

    // As a package would put it.
    let elsewhere = home.user.with_file_name("kassets");
    fs::write(&elsewhere, "").unwrap();
    let report = home.remove(&elsewhere, true).unwrap();
    let [left] = report.stays.as_slice() else {
        panic!("{}", report.text())
    };
    assert_eq!(left.path, elsewhere.display().to_string());
    assert!(left.why.contains("out of the home folder"), "{}", left.why);
    assert!(elsewhere.is_file() && home.program().is_file());
    assert!(!home.is_there(".cache"));
}

#[test]
fn what_cannot_be_removed_stops_nothing() {
    let home = Home::installed();
    let folder = home.user.join(CACHED).parent().unwrap().to_owned();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
    let report = home.remove(&home.program(), true);
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    let report = report.unwrap();
    let failed: Vec<&str> = report.failed.iter().map(|it| &*it.path).collect();
    assert_eq!(failed, [home.user.join(CACHED).to_str().unwrap()]);
    assert!(home.is_there(CACHED));
    assert!(!home.is_there(".local") && !home.is_there(".config"));
}

#[test]
fn nothing_is_removed_as_long_as_the_program_runs() {
    let home = Home::installed();
    let mut running = Command::new("sleep").arg("60").spawn().unwrap();
    let exe = format!("/proc/{}/exe", running.id());
    // For a moment after it is started, it still runs the program of the tests.
    let own = fs::read_link("/proc/self/exe").unwrap();
    let program = loop {
        let program = fs::read_link(&exe).unwrap();
        if program != own {
            break program;
        }
        thread::sleep(Duration::from_millis(1));
    };
    let refused = home.remove(&program, true);
    running.kill().unwrap();
    running.wait().unwrap();
    let Err(failure) = refused else {
        panic!("it was removed")
    };
    assert_eq!(failure.code() as i32, 1);
    let message = failure.into_error().message().to_owned();
    assert!(message.contains("is running"), "{message}");
    assert!(home.program().is_file() && home.is_there(CACHED));
}
