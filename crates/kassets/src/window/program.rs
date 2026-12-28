//! The file of the program the window was started from. `ka update` and a package put another one
//! in its place: the window says it, and opens again with it when it is asked to.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read as _};
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// How long the program that is there now has to say its version.
const ANSWER: Duration = Duration::from_secs(2);

/// The bytes of its answer that are read: one line.
const MOST_ANSWER: u64 = 256;

/// What the desktop gives a program to take the focus, once: a window that is opened again with
/// one that was used would go behind the others.
const USED_ONCE: [&str; 2] = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"];

/// What tells a file from another one that took its path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    pub device: u64,
    pub inode: u64,
}

impl Identity {
    /// None when nothing is there.
    pub fn of(path: &Path) -> Option<Self> {
        let about = fs::metadata(path).ok()?;
        Some(Self {
            device: about.dev(),
            inode: about.ino(),
        })
    }
}

/// What the window looks at, and what opens it again. The tests give their own: they never replace
/// the real program, nor start it.
pub trait Program: Send + Sync {
    /// The file that is there now, by one `stat`. None when nothing is.
    fn there(&self) -> Option<Identity>;

    /// The version line of the program that is there now. None when it does not say it in time.
    fn version(&self) -> Option<String>;

    /// The window closes, all of it written: the program that is there now takes its place, on
    /// this folder.
    fn open_again(&self, folder: Option<PathBuf>);
}

/// The real one.
pub struct Installed {
    /// Where its file was when the window started: once it is replaced, the process says another
    /// name.
    path: PathBuf,
    /// The name it was started by, which may be a link to it.
    name: OsString,
    /// The file it was started from.
    pub started: Identity,
    /// The folder to open again on, once the window is closed.
    asked: Mutex<Option<Option<PathBuf>>>,
}

impl Installed {
    /// From the start of the window. None when its file is not known.
    pub fn new() -> Option<Self> {
        let path = env::current_exe().ok()?;
        let started = Identity::of(&path)?;
        let name = env::args_os().next().unwrap_or_else(|| path.clone().into());
        Some(Self {
            path,
            name,
            started,
            asked: Mutex::default(),
        })
    }

    /// The program that is there now takes the place of this one, if that was asked: one process,
    /// and never two windows. What comes back is why it could not.
    pub fn go_on(&self) -> Option<io::Error> {
        let folder = self
            .asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()?;
        let mut command = Command::new(&self.path);
        command.arg0(&self.name).args(folder);
        for name in USED_ONCE {
            command.env_remove(name);
        }
        Some(command.exec())
    }
}

impl Program for Installed {
    fn there(&self) -> Option<Identity> {
        Identity::of(&self.path)
    }

    fn version(&self) -> Option<String> {
        let mut command = Command::new(&self.path);
        command
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for name in USED_ONCE {
            command.env_remove(name);
        }
        let mut child = command.spawn().ok()?;
        let end = Instant::now() + ANSWER;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < end => thread::sleep(Duration::from_millis(10)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        };
        let mut answer = Vec::new();
        let out = child.stdout.take()?;
        out.take(MOST_ANSWER).read_to_end(&mut answer).ok()?;
        let answer = String::from_utf8_lossy(&answer);
        let line = answer.lines().next()?.trim();
        (status.success() && !line.is_empty()).then(|| line.to_owned())
    }

    fn open_again(&self, folder: Option<PathBuf>) {
        *self.asked.lock().unwrap_or_else(PoisonError::into_inner) = Some(folder);
    }
}

/// The version a line of `ka --version` says: `kassets 1.2.0 (stable, …)` is 1.2.0.
pub fn number(line: &str) -> Option<&str> {
    let number = line.strip_prefix("kassets ")?.split_whitespace().next()?;
    let is_one = number.len() <= 32 && number.chars().all(|it| it.is_ascii_graphic());
    is_one.then_some(number)
}
