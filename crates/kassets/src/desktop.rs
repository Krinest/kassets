//! The entry of Kassets in the menu of the desktop, and its icon, for the user alone. Both end with
//! the sum of what is before it: one that the user changed is known, whatever the version that wrote
//! it, and is left as it is.
//!
//! Nothing here says that folders are opened by Kassets unless another program is chosen: no list of
//! the default programs is written.

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use kassets_core::unsaved::number_of;
use kassets_core::user_folder;

use crate::output::{Code, Failure};

const ICON: &str = include_str!("../../../assets/icon/kassets.svg");

/// What is around the sum, on the last line of a file.
type Mark = (&'static str, &'static str);
const OF_ENTRY: Mark = ("X-Kassets-Sum=", "\n");
const OF_ICON: Mark = ("<!-- kassets ", " -->\n");

/// In bytes: neither file is ever that long.
const MOST: u64 = 64 << 10;

pub struct Desktop {
    /// The one of the user for the data of all the programs.
    pub folder: PathBuf,
    pub entry: Written,
    pub icon: Written,
}

/// One of the two files, there or not.
pub struct Written {
    pub path: PathBuf,
    mark: Mark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    Nothing,
    AsWritten,
    /// By the user, or by another program.
    Changed,
}

/// `ka update --desktop-entry`: what `tools/install.sh`, and `ka update`, ask of the program they
/// have just put there.
pub fn run() -> Result<Code, Failure> {
    let desktop = Desktop::of(
        env::var_os("XDG_DATA_HOME").as_deref(),
        env::var_os("HOME").as_deref(),
    );
    let desktop = desktop.ok_or_else(|| Failure::usage("there is no HOME"))?;
    let written = env::current_exe().and_then(|program| desktop.write(&program));
    written.map_err(|error| {
        let file = Some(&*desktop.entry.path);
        Failure::of_kind(Code::Unreadable, "unwritable", file, error.to_string())
    })?;
    Ok(Code::Done)
}

impl Desktop {
    /// From `XDG_DATA_HOME` and `HOME`.
    pub fn of(data_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<Self> {
        // Beside the folder that Kassets would have there.
        let ours = user_folder(data_home, home, ".local/share")?;
        let folder = ours.parent()?.to_owned();
        Some(Self {
            entry: Written {
                path: folder.join("applications/kassets.desktop"),
                mark: OF_ENTRY,
            },
            icon: Written {
                path: folder.join("icons/hicolor/scalable/apps/kassets.svg"),
                mark: OF_ICON,
            },
            folder,
        })
    }

    /// Writes both for the program at this path.
    pub fn write(&self, program: &Path) -> io::Result<()> {
        self.icon.write(ICON)?;
        self.entry.write(&entry(program)?)
    }
}

impl Written {
    pub fn found(&self) -> io::Result<Found> {
        let known = match fs::symlink_metadata(&self.path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Found::Nothing),
            known => known?,
        };
        // A link is never what was written.
        if !known.is_file() || known.len() > MOST {
            return Ok(Found::Changed);
        }
        let bytes = fs::read(&self.path)?;
        let text = str::from_utf8(&bytes).ok();
        let before = text.and_then(|text| text.rsplit_once(self.mark.0));
        let is_ours = before.is_some_and(|(before, _)| self.marked(before).as_bytes() == bytes);
        Ok(if is_ours {
            Found::AsWritten
        } else {
            Found::Changed
        })
    }

    fn marked(&self, text: &str) -> String {
        let (before, after) = self.mark;
        format!("{text}{before}{}{after}", number_of(text))
    }

    /// In one step, unless it was changed.
    fn write(&self, text: &str) -> io::Result<()> {
        let new = self.marked(text);
        let is_same = || fs::read(&self.path).is_ok_and(|old| old == new.as_bytes());
        if self.found()? == Found::Changed || is_same() {
            return Ok(());
        }
        let folder = self.path.parent().unwrap_or(Path::new("/"));
        fs::create_dir_all(folder)?;
        let mut beside = tempfile::Builder::new()
            .prefix(".kassets-")
            .tempfile_in(folder)?;
        beside.write_all(new.as_bytes())?;
        beside.persist(&self.path).map_err(|error| error.error)?;
        Ok(())
    }
}

/// The id of the window is given in `window.rs`. The preference is read by KDE: the lowest, for the
/// program that opens the folders to stay the same.
fn entry(program: &Path) -> io::Result<String> {
    // The specification refuses this sign in the path of a program.
    let path = program.to_str().filter(|path| !path.contains('='));
    let path = path.ok_or_else(|| {
        let program = program.display();
        let what = format!("{program} has a `=` or is not UTF-8, which no entry can hold");
        io::Error::new(io::ErrorKind::InvalidInput, what)
    })?;
    Ok(format!(
        "\
[Desktop Entry]
Type=Application
Name=Kassets
Comment=Find, look at and vary 3D assets
Exec={} %f
Icon=kassets
Terminal=false
Categories=Graphics;3DGraphics;
MimeType=inode/directory;
InitialPreference=0
StartupWMClass=kassets
",
        quoted(path)
    ))
}

/// A path as `Exec` takes it: an argument in quotes, whose escapes are then escaped as those of any
/// text of an entry. A percent alone would be a code.
fn quoted(path: &str) -> String {
    let mut quoted = String::from('"');
    for c in path.chars() {
        match c {
            '"' | '`' | '$' => quoted.extend(['\\', '\\', c]),
            '\\' => quoted.push_str(r"\\\\"),
            '%' => quoted.push_str("%%"),
            '\n' => quoted.push_str(r"\n"),
            '\r' => quoted.push_str(r"\r"),
            '\t' => quoted.push_str(r"\t"),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}
