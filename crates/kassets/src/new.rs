//! `ka new`: a script to start from, written over nothing.

use std::ffi::OsStr;
use std::path::{Path, PathBuf, is_separator};
use std::{fmt, fs, io};

use clap::Args;
use kassets_core::Folder;
use kassets_core::scripts::{SCRIPT, is_script, write_new};
use kassets_script::api::START;
use serde::Serialize;

use crate::named::typed;
use crate::output::{self, Code, Failure, shown};
use crate::trust;

const HIDDEN: &str = "a name that begins with a dot is hidden: Kassets passes over it";

#[derive(Args)]
pub struct Options {
    /// The script to write. `.kasset` is added to a name without an ending
    file: PathBuf,
}

#[derive(Serialize)]
struct Report {
    /// As it was given, with its ending.
    file: String,
    /// The root of its project, a whole path.
    project: Option<String>,
    /// Whether the commands on a folder run the scripts of that project.
    trusted: bool,
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    let path = script_at(&options.file).map_err(|why| why.failure(&options.file))?;
    // `path` passed `script_at`: it is UTF-8.
    let file = path.to_string_lossy().into_owned();
    let folder = match path.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    };
    write(&path).map_err(|why| why.failure(&path))?;

    // The script is written: what cannot be known of its project is left unsaid.
    let project = Folder::open(folder).ok().map(|folder| {
        let project = trust::of_folder(&folder, false);
        match project {
            Ok(trusted) => (trusted.root().to_owned(), None),
            Err(not) => (not.root.clone(), Some(not)),
        }
    });
    if json {
        let trusted = matches!(&project, Some((_, None)));
        let root = project.map(|(root, _)| root.display().to_string());
        let report = Report {
            file,
            project: root,
            trusted,
        };
        return Ok(output::print_document(&report, Code::Done));
    }
    // A name that begins as an option would be taken for one.
    let written = if file.starts_with('-') {
        format!("./{file}")
    } else {
        file.clone()
    };
    let mut lines = format!(
        "{}: written. See it: ka render {}\n",
        shown(&file),
        shown(&typed(&written))
    );
    if let Some((_, Some(not))) = &project
        && let Some(line) = not.line_for_a_new_script()
    {
        lines.push_str(&shown(&line));
        lines.push('\n');
    }
    Ok(output::print(&lines, Code::Done))
}

/// Why a script is not started. The window says it in the same words as the command.
#[derive(Debug)]
pub enum Refused {
    /// The name itself, and the one that would do.
    Name(&'static str, Option<String>),
    /// Something has this path.
    Taken(PathBuf),
    /// As it was named.
    NoFolder(PathBuf),
    Outside,
    Io(io::Error),
}

impl Refused {
    /// `how` says what to do with the name that would do.
    fn said(&self, how: impl FnOnce(&str) -> String) -> String {
        match self {
            Self::Name(what, None) => (*what).to_owned(),
            Self::Name(what, Some(right)) => format!("{what}: {}", how(right)),
            Self::Taken(_) => "it is there already: it is left as it is. Give another name".into(),
            Self::NoFolder(folder) => {
                format!("there is no folder \"{}\": make it first", folder.display())
            }
            Self::Outside => "this is out of the opened folder".into(),
            Self::Io(error) => error.to_string(),
        }
    }

    fn failure(&self, file: &Path) -> Failure {
        let what = self.said(|right| format!("`ka new {}`", typed(right)));
        match self {
            Self::NoFolder(_) | Self::Io(_) => {
                Failure::of_kind(Code::Unreadable, "unwritable", Some(file), what)
            }
            Self::Name(..) | Self::Taken(_) | Self::Outside => Failure::usage_of(file, what),
        }
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.said(|right| format!("write {right}")))
    }
}

/// The path of the script that is meant, or what is wrong with its name.
fn script_at(given: &Path) -> Result<PathBuf, Refused> {
    let wrong = |what| Err(Refused::Name(what, None));
    let Some(text) = given.to_str() else {
        return wrong(
            "the name is not UTF-8: an export could not say which script it was made from",
        );
    };
    // `seats/` would otherwise be read as `seats`.
    let name = given.file_name().and_then(OsStr::to_str);
    let Some(name) = name.filter(|name| text.ends_with(name)) else {
        let what = "this is no name of a file";
        return Err(Refused::Name(what, Some("chair.kasset".into())));
    };
    if name.starts_with('.') {
        return wrong(HIDDEN);
    }
    if name.contains(char::is_control) {
        return wrong("the name holds a control character");
    }
    // A script asks for another one by a path, where `\` parts folders.
    if name.contains('\\') && !is_separator('\\') {
        return wrong("the name holds a \\, which parts folders where a script names a file");
    }
    if given.extension().is_none() {
        return Ok(given.with_extension(SCRIPT));
    }
    if !is_script(given) {
        let right = given.with_extension(SCRIPT).to_string_lossy().into_owned();
        return Err(Refused::Name("a script ends in .kasset", Some(right)));
    }
    Ok(given.to_owned())
}

/// Where a script goes in an opened folder. A name alone goes in `into`, and a path is from the root.
/// Nothing is written, and it is for the background.
pub fn place(folder: &Folder, into: &Path, name: &str) -> Result<PathBuf, Refused> {
    let given = script_at(Path::new(name))?;
    let given = given.to_string_lossy();
    let from = if given.contains('/') {
        folder.root()
    } else {
        into
    };
    let whole = folder.whole(from, &given).ok_or(Refused::Outside)?;
    let (Some(parent), Some(file)) = (whole.parent(), whole.file_name()) else {
        return Err(Refused::Outside);
    };
    let below = |path: &Path| path.strip_prefix(folder.root()).map(Path::to_owned);
    let named = below(parent).map_err(|_| Refused::Outside)?;
    let is_absent = |error: &io::Error| {
        matches!(
            error.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
        )
    };
    // A link may lead out of the folder.
    let real = match fs::canonicalize(parent) {
        Ok(real) if real.is_dir() => real,
        Ok(_) => return Err(Refused::NoFolder(named)),
        Err(error) if is_absent(&error) => return Err(Refused::NoFolder(named)),
        Err(error) => return Err(Refused::Io(error)),
    };
    let inside = below(&real).map_err(|_| Refused::Outside)?;
    let is_hidden = |path: &Path| {
        let mut names = path.iter();
        names.any(|name| name.as_encoded_bytes().starts_with(b"."))
    };
    if is_hidden(&named) || is_hidden(&inside) {
        return Err(Refused::Name(HIDDEN, None));
    }
    let path = real.join(file);
    match fs::symlink_metadata(&path) {
        Ok(_) => Err(Refused::Taken(path)),
        Err(error) if is_absent(&error) => Ok(path),
        Err(error) => Err(Refused::Io(error)),
    }
}

/// Writes the script to start from, over nothing.
pub fn write(path: &Path) -> Result<(), Refused> {
    let folder = match path.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    };
    write_new(path, START.as_bytes()).map_err(|error| match error.kind() {
        io::ErrorKind::AlreadyExists => Refused::Taken(path.to_owned()),
        _ if !folder.is_dir() => Refused::NoFolder(folder.to_owned()),
        _ => Refused::Io(error),
    })
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use tempfile::TempDir;

    use super::*;

    fn opened() -> (TempDir, Folder) {
        let home = TempDir::new().unwrap();
        for folder in ["opened/seats/.kept", "opened/.git", "elsewhere"] {
            fs::create_dir_all(home.path().join(folder)).unwrap();
        }
        let folder = Folder::open(&home.path().join("opened")).unwrap();
        (home, folder)
    }

    /// Where it goes from the root, or why it does not.
    fn placed(folder: &Folder, into: &str, name: &str) -> String {
        match place(folder, &folder.root().join(into), name) {
            Ok(path) => path
                .strip_prefix(folder.root())
                .unwrap()
                .display()
                .to_string(),
            Err(why) => why.to_string(),
        }
    }

    #[test]
    fn a_name_goes_in_its_folder_and_a_path_is_from_the_root() {
        let (_home, folder) = opened();
        assert_eq!(placed(&folder, "", "chair"), "chair.kasset");
        assert_eq!(placed(&folder, "seats", "chair"), "seats/chair.kasset");
        assert_eq!(placed(&folder, "seats", "./chair"), "chair.kasset");
        assert_eq!(placed(&folder, "", "seats/../chair"), "chair.kasset");
        assert_eq!(
            placed(&folder, "seats", "seats/arm.kasset"),
            "seats/arm.kasset"
        );
    }

    #[test]
    fn nothing_goes_out_of_the_folder_nor_where_it_is_not_seen() {
        let (home, folder) = opened();
        let elsewhere = home.path().join("elsewhere");
        symlink(&elsewhere, folder.root().join("link")).unwrap();
        symlink(folder.root().join(".git"), folder.root().join("plain")).unwrap();
        let outside = "this is out of the opened folder";
        let whole = elsewhere.join("chair");
        for name in ["../chair", "link/chair", whole.to_str().unwrap()] {
            assert_eq!(placed(&folder, "", name), outside, "{name}");
        }
        for name in [".git/chair", "seats/.kept/chair", "plain/chair", ".chair"] {
            assert_eq!(placed(&folder, "", name), HIDDEN, "{name}");
        }
        assert_eq!(fs::read_dir(elsewhere).unwrap().count(), 0);
    }

    #[test]
    fn what_is_there_is_taken_a_link_that_leads_nowhere_too() {
        let (home, folder) = opened();
        fs::write(folder.root().join("file.kasset"), "mine").unwrap();
        let gone = home.path().join("elsewhere/gone.kasset");
        symlink(&gone, folder.root().join("link.kasset")).unwrap();
        for name in ["file", "link", "link.kasset"] {
            let why = placed(&folder, "", name);
            assert!(why.starts_with("it is there already"), "{name}: {why}");
        }
        // It comes between the look and the writing.
        for name in ["file.kasset", "link.kasset"] {
            let written = write(&folder.root().join(name));
            assert!(matches!(written, Err(Refused::Taken(_))), "{name}");
        }
        assert!(!gone.exists());
        let file = fs::read_to_string(folder.root().join("file.kasset"));
        assert_eq!(file.unwrap(), "mine");
        let absent = "there is no folder \"gone\": make it first";
        assert_eq!(placed(&folder, "", "gone/chair"), absent);
        let absent = "there is no folder \"file.kasset\": make it first";
        assert_eq!(placed(&folder, "", "file.kasset/chair"), absent);
    }
}
