//! `ka looks`: the looks a project keeps under a name.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use kassets_core::changes::{Said, Settings};
use kassets_core::looks::{KeptError, KeptLook, KeptLooks, LOOKS, LookError, name_of};
use kassets_core::solids::grouped;
use kassets_core::{Folder, project};
use serde::Serialize;

use crate::categories::by_folder;
use crate::inspect::table;
use crate::named::{ENDING, is_file, listing, matching, some_of, word};
use crate::output::{self, Code, Failure, shown};
use crate::validate::listable;

#[derive(Args)]
pub struct Options {
    /// A folder of the project [default: the current one]
    #[arg(long, global = true)]
    folder: Option<PathBuf>,
    #[command(subcommand)]
    change: Option<Change>,
}

#[derive(Subcommand)]
enum Change {
    /// Rename a look. Its file keeps its own name
    Rename {
        #[arg(value_name = "NAME OR FILE")]
        look: String,
        #[arg(value_name = "NEW NAME")]
        name: String,
    },
    /// Delete a look. The parts that took it keep what they have
    Delete {
        #[arg(value_name = "NAME OR FILE")]
        look: String,
    },
}

/// A look as it is listed, with the words of its file.
#[derive(Serialize)]
struct Entry {
    name: String,
    file: String,
    /// The files it wears, by what each is for. None when it says nothing of it.
    texture: Option<BTreeMap<&'static str, String>>,
    pattern: Option<f32>,
    tint: Option<String>,
    roughness: Option<f32>,
    metallic: Option<f32>,
    /// How many.
    layers: usize,
}

fn told<T: Clone>(said: &Option<Said<T>>) -> Option<T> {
    said.clone().and_then(Said::value)
}

impl From<&KeptLook> for Entry {
    fn from(kept: &KeptLook) -> Self {
        let Settings {
            texture,
            pattern,
            tint,
            roughness,
            metallic,
            hidden: _,
        } = kept.look.settings();
        let files = told(texture).map(|worn| {
            let files = worn.files().iter();
            files
                .map(|(role, file)| (role.key(), file.path().to_owned()))
                .collect()
        });
        Self {
            name: kept.name.clone(),
            file: file_of(kept),
            texture: files,
            pattern: told(pattern).map(|it| it.get()),
            tint: told(tint).map(|it| it.to_string()),
            roughness: told(roughness).map(|it| it.get()),
            metallic: told(metallic).map(|it| it.get()),
            layers: kept.look.layers().len(),
        }
    }
}

/// A file that is not understood.
#[derive(Serialize)]
struct Unread {
    file: String,
    message: String,
}

#[derive(Serialize)]
struct Listing {
    /// Where they are, by the folder given, or the whole path when it is not in that folder.
    folder: String,
    /// By name.
    looks: Vec<Entry>,
    unread: Vec<Unread>,
    /// Whether every file was looked at.
    complete: bool,
}

#[derive(Serialize)]
struct Changed {
    /// `written`, `removed` or `unchanged`.
    action: &'static str,
    /// The file of the look, said as `folder` is.
    file: String,
    /// What it is now, or was before it was removed.
    look: Entry,
    #[serde(flatten)]
    listing: Listing,
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    let folder = listable(options.folder.as_deref())?;
    let unreadable = |why: &KeptError| {
        let kept = Path::new(LOOKS);
        Failure::of_kind(Code::Unreadable, "unreadable", Some(kept), why.to_string())
    };
    // From the root: the paths of the pictures are said as the files say them.
    let root = project::open(&folder).map_err(|why| unreadable(&why.into()))?;
    let project = Project {
        looks: KeptLooks::of(&root).map_err(|why| unreadable(&why))?,
        folder,
        given: options.folder.as_deref(),
    };
    let before = project.list()?;
    let Some(change) = &options.change else {
        warn(&before);
        return Ok(if json {
            output::print_document(&before.listing, Code::Done)
        } else {
            output::print(&text(&before.listing), Code::Done)
        });
    };
    let (look, action) = change.make(&project, before)?;
    let file = project.said(&look);
    let after = project.list()?;
    warn(&after);
    if json {
        let body = Changed {
            action,
            file,
            look: Entry::from(&look),
            listing: after.listing,
        };
        return Ok(output::print_document(&body, Code::Done));
    }
    if action == UNCHANGED {
        return Ok(output::print("nothing to change\n", Code::Done));
    }
    let row = table(vec![row(&Entry::from(&look))]).concat();
    let text = format!("{}\n{action}: {}\n", row.trim(), shown(&file));
    Ok(output::print(&text, Code::Done))
}

const UNCHANGED: &str = "unchanged";

/// The looks of the project a folder is in, and how that folder was given.
struct Project<'a> {
    looks: KeptLooks,
    folder: Folder,
    given: Option<&'a Path>,
}

struct Listed {
    looks: Vec<KeptLook>,
    /// The files that are not understood.
    unread: Vec<(PathBuf, KeptError)>,
    listing: Listing,
}

impl Project<'_> {
    fn by_folder(&self, path: PathBuf) -> String {
        let path = by_folder(path, &self.folder, self.given);
        path.to_string_lossy().into_owned()
    }

    fn list(&self) -> Result<Listed, Failure> {
        let folder = self.by_folder(self.looks.root().join(LOOKS));
        let listed = self.looks.list();
        let listed = listed.map_err(|why| failed(Path::new(&folder), &why.into(), "unreadable"))?;
        let unread = listed.unread.iter().map(|(path, why)| Unread {
            file: self.by_folder(path.clone()),
            message: why.to_string(),
        });
        Ok(Listed {
            listing: Listing {
                folder,
                looks: listed.looks.iter().map(Entry::from).collect(),
                unread: unread.collect(),
                complete: !listed.cut,
            },
            looks: listed.looks,
            unread: listed.unread,
        })
    }

    /// The file of a look, as it is said.
    fn said(&self, look: &KeptLook) -> String {
        self.by_folder(self.looks.root().join(look.path()))
    }

    /// The look that was asked for: by its name or by its file, with or without `.toml`.
    fn find(&self, mut listed: Listed, given: &str) -> Result<KeptLook, Failure> {
        let found = matching(&listed.looks, given, |it| (&it.file, &it.name));
        match found[..] {
            [one] => return Ok(one.clone()),
            [] => {}
            _ => {
                let files: Vec<String> = found.iter().map(|it| word(&it.file)).collect();
                let (count, files) = (found.len(), files.join(" or "));
                let what = format!(
                    "{} looks are `{given}`: give one by its file, {files}",
                    grouped(count as u64)
                );
                return Err(Failure::usage(what));
            }
        }
        // A file that is asked for and is not understood is not one that is missing.
        let is_it = |(path, _): &(PathBuf, KeptError)| is_file(path, given);
        if let Some(at) = listed.unread.iter().position(is_it) {
            let (path, why) = listed.unread.swap_remove(at);
            let path = self.by_folder(path);
            return Err(failed(Path::new(&path), &why.into(), "unreadable"));
        }
        let mut what = format!("no look is `{given}`: the project keeps ");
        if listed.looks.is_empty() {
            what.push_str("none");
        } else {
            what.push_str(&some_of(listed.looks.iter().map(|it| it.name.as_str())));
        }
        if !listed.unread.is_empty() {
            let count = listed.unread.len();
            what.push_str(&format!(
                ". Files that are not understood: {}, and {} says them",
                grouped(count as u64),
                listing("looks", self.looks.root())
            ));
        }
        Err(Failure::usage(what))
    }
}

impl Change {
    /// The look that was changed, as it is now or was, and the word of what was done.
    fn make(&self, project: &Project, before: Listed) -> Result<(KeptLook, &'static str), Failure> {
        let refused = |look: &KeptLook, why: LookError| {
            failed(Path::new(&project.said(look)), &why, "unwritable")
        };
        match self {
            Self::Rename { look, name } => {
                let is_taken = |it: &&KeptLook| Some(&it.name) == name_of(name).as_ref();
                let taken = before.looks.iter().find(is_taken);
                let taken = taken.map(|it| (it.file.clone(), file_of(it)));
                let was = project.find(before, look)?;
                if let Some((_, file)) = taken.filter(|(file, _)| *file != was.file) {
                    let what = format!("a look is called `{name}` already, {file}");
                    return Err(Failure::usage(what));
                }
                let renamed = project.looks.rename(&was, name);
                let renamed = renamed.map_err(|why| refused(&was, why))?;
                let action = if was.is_as(&renamed) {
                    UNCHANGED
                } else {
                    "written"
                };
                Ok((renamed, action))
            }
            Self::Delete { look } => {
                let look = project.find(before, look)?;
                let deleted = project.looks.delete(&look);
                deleted.map_err(|why| refused(&look, why))?;
                Ok((look, "removed"))
            }
        }
    }
}

fn file_of(look: &KeptLook) -> String {
    format!("{}{ENDING}", look.file)
}

/// `on_disk` is the word for what the disk refuses.
fn failed(file: &Path, why: &LookError, on_disk: &str) -> Failure {
    let kind = match why {
        LookError::Taken(_) | LookError::Kept(KeptError::NotAName) => {
            return Failure::usage(why.to_string());
        }
        LookError::Kept(KeptError::Text(_)) => "not_understood",
        LookError::Texture(..) | LookError::Model(_) | LookError::NoHome | LookError::Kept(_) => {
            on_disk
        }
    };
    Failure::of_kind(Code::Unreadable, kind, Some(file), why.to_string())
}

fn warn(listed: &Listed) {
    for unread in &listed.listing.unread {
        output::message_line("warning", Some(&unread.file), None, &unread.message);
    }
    if !listed.listing.complete {
        let what = "there are too many files: some were not looked at";
        output::message_line("warning", Some(&listed.listing.folder), None, what);
    }
}

fn row(look: &Entry) -> Vec<String> {
    // Its colour is what a texture is known by.
    let texture = look.texture.as_ref();
    let texture = texture.and_then(|files| files.get("color").or_else(|| files.values().next()));
    let layers = match look.layers {
        0 => None,
        1 => Some("1 layer".to_owned()),
        many => Some(format!("{} layers", grouped(many as u64))),
    };
    let held = [
        texture.cloned(),
        look.pattern.map(|it| format!("pattern {it} m")),
        look.tint.as_ref().map(|it| format!("tint {it}")),
        look.roughness.map(|it| format!("roughness {it}")),
        look.metallic.map(|it| format!("metal {it}")),
        layers,
    ];
    let held: Vec<String> = held.into_iter().flatten().collect();
    vec![
        shown(&look.name),
        shown(&look.file),
        shown(&held.join(", ")),
    ]
}

fn text(listing: &Listing) -> String {
    if listing.looks.is_empty() {
        return "no look is kept\n".to_owned();
    }
    let rows = table(listing.looks.iter().map(row).collect());
    let rows = rows.iter().map(|row| format!("{}\n", row.trim()));
    rows.collect()
}
