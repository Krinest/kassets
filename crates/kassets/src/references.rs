//! `ka references`: the pictures a project keeps with where a model was looked at from, and the one
//! that `render` is asked for.

use std::fs;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use kassets_core::pictures::Photo;
use kassets_core::references::{
    KeptError, Listed, Placed, REFERENCES, Reference, ReferenceError, References, Stood, Taken, Way,
};
use kassets_core::scripts::is_script;
use kassets_core::sizes::Sizes;
use kassets_core::solids::grouped;
use kassets_core::{Folder, Limits, is_model, project};
use kassets_render::{Camera, Prepared, Viewpoint};
use serde::Serialize;

use crate::asked::{Asked, Making, Opened};
use crate::categories::by_folder;
use crate::inspect::{not_misnamed, open, table};
use crate::named::{ENDING, Named, is_file, listing, matching, some_of, word};
use crate::output::{self, Code, Failure, shown};
use crate::render::{CameraValues, Look, bounds};
use crate::validate::listable;

#[derive(Args)]
pub struct Options {
    /// Only those of this model [default: all those of the project]
    // Its own id: `add` has a model too.
    #[arg(id = "listed", value_name = "MODEL")]
    model: Option<PathBuf>,
    /// A folder of the project [default: the one of the model, or the current one]
    #[arg(long, global = true)]
    folder: Option<PathBuf>,
    #[command(subcommand)]
    change: Option<Change>,
}

#[derive(Subcommand)]
enum Change {
    /// Keep a copy of a picture, with where the model is looked at from
    Add(Box<Added>),
    /// Rename a reference. Its files keep their own names
    Rename {
        #[arg(value_name = "NAME OR FILE")]
        reference: String,
        #[arg(value_name = "NEW NAME")]
        name: String,
    },
    /// Delete a reference, and the copy of its picture
    Delete {
        #[arg(value_name = "NAME OR FILE")]
        reference: String,
    },
}

// Not for the help, where it would be the one of the command.
#[derive(Args)]
struct Added {
    /// The model: FBX, GLB or glTF, or the script that makes it, which is run unless --camera is given
    model: PathBuf,
    /// The picture: PNG, JPEG or WebP. It is copied, and never written
    picture: PathBuf,
    /// [default: the name of the picture]
    #[arg(long, allow_hyphen_values = true)]
    name: Option<String>,
    #[command(flatten)]
    look: Look,
    /// Put the picture over the model [default: beside it]
    #[arg(long)]
    over: bool,
    /// Over the model: from 0, where it is not seen, to 1 [default: 0.5]
    #[arg(long, requires = "over", allow_hyphen_values = true)]
    opacity: Option<f32>,
    /// Over the model: how far its middle is from the one of the view, in shares of its height
    /// [default: 0,0]
    #[arg(
        long = "move",
        value_name = "RIGHT,DOWN",
        value_parser = moved,
        requires = "over",
        allow_hyphen_values = true
    )]
    moved: Option<[f32; 2]>,
    /// Over the model: how high it is, 1 being as high as the view [default: 1]
    #[arg(long, requires = "over", allow_hyphen_values = true)]
    scale: Option<f32>,
}

fn moved(text: &str) -> Result<[f32; 2], &'static str> {
    let both = text.split_once(',').and_then(|(right, down)| {
        let [right, down] = [right, down].map(|it| it.trim().parse().ok());
        Some([right?, down?])
    });
    both.ok_or("it is RIGHT,DOWN, two numbers")
}

/// A reference as it is listed, with the words of its file.
#[derive(Serialize)]
struct Entry {
    name: String,
    /// The name of its file, as `--reference` takes it.
    file: String,
    /// Said as `folder` is.
    model: String,
    /// The name of its picture, beside its file.
    picture: String,
    camera: CameraValues,
    /// `beside` or `over`.
    place: &'static str,
    opacity: f32,
    r#move: [f32; 2],
    scale: f32,
    /// Whether the model is.
    is_there: bool,
    has_picture: bool,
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
    /// By model, then by name.
    references: Vec<Entry>,
    unread: Vec<Unread>,
    /// Whether every file was looked at.
    complete: bool,
}

#[derive(Serialize)]
struct Changed {
    /// `written`, `removed` or `unchanged`.
    action: &'static str,
    /// The file of the reference, said as `folder` is.
    file: String,
    /// What it is now, or was before it was removed.
    reference: Entry,
    #[serde(flatten)]
    listing: Listing,
}

const UNCHANGED: &str = "unchanged";

/// The references of a project, and how its files are said.
struct Project<'a> {
    references: References,
    /// None when they are not understood.
    scales: Option<Sizes>,
    /// The folder that was given, or the current one.
    folder: Folder,
    given: Option<&'a Path>,
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    if options.model.is_some() && options.change.is_some() {
        let what = "a model alone lists its references: what is changed is said after the command";
        return Err(Failure::usage(what));
    }
    let given = options.folder.as_deref();
    let folder = listable(given)?;
    let of = |opened: &Folder| -> Result<Project, Failure> {
        let references = References::of(opened);
        let failed = |why| failed(Path::new(REFERENCES), &why, "unreadable");
        Ok(Project {
            references: references.map_err(failed)?,
            scales: project::sizes(opened).ok(),
            folder: folder.clone(),
            given,
        })
    };
    let Some(change) = &options.change else {
        let model = options.model.as_deref();
        let model = model.map(|model| of_the_model(model, given)).transpose()?;
        let project = of(model.as_ref().map_or(&folder, |(opened, _)| opened))?;
        let listing = project.list(model.as_ref().map(|(_, real)| real.as_path()))?;
        warn(&listing);
        return Ok(if json {
            output::print_document(&listing, Code::Done)
        } else {
            output::print(&text(&listing), Code::Done)
        });
    };
    let (project, reference, action) = match change {
        Change::Add(added) => {
            let (opened, _) = of_the_model(&added.model, given)?;
            let project = of(&opened)?;
            let reference = added.make(&project)?;
            (project, reference, "written")
        }
        Change::Rename { reference, name } => {
            let project = of(&folder)?;
            let was = project.one(reference)?;
            let renamed = project.references.rename(&was, name);
            let is = renamed.map_err(|why| project.failed(&was, &why, "unwritable"))?;
            let action = if was == is { UNCHANGED } else { "written" };
            (project, is, action)
        }
        Change::Delete { reference } => {
            let project = of(&folder)?;
            let reference = project.one(reference)?;
            let deleted = project.references.delete(&reference, &Limits::default());
            deleted.map_err(|why| project.failed(&reference, &why, "unwritable"))?;
            (project, reference, "removed")
        }
    };
    let listing = project.list(None)?;
    warn(&listing);
    let entry = project.entry(&reference, action == "removed");
    let file = project.said(&reference.path());
    if json {
        let body = Changed {
            action,
            file,
            reference: entry,
            listing,
        };
        return Ok(output::print_document(&body, Code::Done));
    }
    if action == UNCHANGED {
        return Ok(output::print("nothing to change\n", Code::Done));
    }
    let row = table(vec![row(&entry)]).concat();
    let text = format!("{}\n{action}: {}\n", row.trim(), shown(&file));
    Ok(output::print(&text, Code::Done))
}

/// The folder to open for a model, and its real path.
fn of_the_model(model: &Path, folder: Option<&Path>) -> Result<(Folder, PathBuf), Failure> {
    not_misnamed(model)?;
    if !is_model(model) && !is_script(model) {
        let what = "it is neither a model, FBX, GLB or glTF, nor a script";
        return Err(Failure::usage_of(model, what));
    }
    open(model, folder)
}

impl Added {
    fn make(&self, project: &Project) -> Result<Reference, Failure> {
        // All that is wrong in the command is said before any work.
        let sight = self.look.sight()?;
        let usual = Placed::default();
        let placed = Placed {
            way: if self.over { Way::Over } else { Way::Beside },
            opacity: self.opacity.unwrap_or(usual.opacity),
            moved: self.moved.unwrap_or(usual.moved),
            scale: self.scale.unwrap_or(usual.scale),
        };
        placed.check().map_err(Failure::usage)?;
        let limits = Limits::default();
        let picture = Taken::of_file(&self.picture, &limits);
        let picture = picture.map_err(|why| failed(&self.picture, &why, "unreadable"))?;

        let (opened, real) = of_the_model(&self.model, project.given)?;
        let (viewpoint, ..) = sight.viewpoint(&opened)?;
        let (camera, scale) = match viewpoint {
            Viewpoint::Exact(camera) => (camera, project.scale_of(&real)),
            // The others are made for the size of the model.
            viewpoint => {
                let asked = Asked {
                    model: &self.model,
                    folder: project.given,
                    making: &Making::default(),
                    variant: None,
                    trial: false,
                };
                let opened = asked.open(&limits)?;
                let prepared = Prepared::new(&opened.folder, &opened.reading.model, &limits);
                let camera = viewpoint.camera(&bounds(&prepared, &self.model)?, 1.0);
                (camera, Some(opened.scale()))
            }
        };
        let name = match &self.name {
            Some(name) => name.clone(),
            None => {
                let name = self.picture.file_stem().unwrap_or_default();
                name.to_string_lossy().into_owned()
            }
        };
        let references = &project.references;
        let stood = Stood {
            sight: camera.into(),
            scale,
        };
        let added = references.add(&real, &name, &picture, stood, placed);
        added.map_err(|why| failed(Path::new(&project.said(REFERENCES)), &why, "unwritable"))
    }
}

impl Project<'_> {
    /// A path from the root of the project, as it is said.
    fn said(&self, path: &str) -> String {
        self.by_folder(self.references.root().join(path))
    }

    fn by_folder(&self, path: PathBuf) -> String {
        let path = by_folder(path, &self.folder, self.given);
        path.to_string_lossy().into_owned()
    }

    /// How many times the size of its file the project gives to a model, by its real path. None when it
    /// is not known.
    fn scale_of(&self, model: &Path) -> Option<f64> {
        if is_script(model) {
            return Some(1.0);
        }
        let correction = self.scales.as_ref()?.of(model);
        Some(correction.map_or(1.0, |it| it.factor))
    }

    fn entry(&self, reference: &Reference, is_removed: bool) -> Entry {
        let references = &self.references;
        // As `render` does: without a size that is understood, a model has the one of its file.
        let scale = self.scale_of(&references.model_of(reference));
        let sight = reference.stood.at(scale.unwrap_or(1.0));
        Entry {
            name: reference.name.clone(),
            file: file_of(reference),
            model: self.by_folder(reference.model.clone()),
            picture: reference.picture.clone(),
            camera: Camera::from(sight).into(),
            place: reference.placed.way.key(),
            opacity: reference.placed.opacity,
            r#move: reference.placed.moved,
            scale: reference.placed.scale,
            is_there: references.is_there(reference),
            // One that was removed went with it.
            has_picture: !is_removed && references.has_picture(reference),
        }
    }

    /// Those of a model, by its real path, or all of them.
    fn list(&self, model: Option<&Path>) -> Result<Listing, Failure> {
        let folder = self.said(REFERENCES);
        let listed = match model {
            Some(model) => self.references.of_model(model),
            None => self.references.list(),
        };
        let listed = listed.map_err(|why| failed(Path::new(&folder), &why, "unreadable"))?;
        let unread = listed.unread.into_iter().map(|(path, why)| Unread {
            file: self.by_folder(path),
            message: why.to_string(),
        });
        let entries = listed.references.iter().map(|it| self.entry(it, false));
        Ok(Listing {
            references: entries.collect(),
            unread: unread.collect(),
            complete: !listed.cut,
            folder,
        })
    }

    /// The one that was asked for, whatever its model.
    fn one(&self, given: &str) -> Result<Reference, Failure> {
        let listed = self.references.list();
        let folder = self.said(REFERENCES);
        let listed = listed.map_err(|why| failed(Path::new(&folder), &why, "unreadable"))?;
        find(listed, given, ("the project", self.references.root()))
    }

    fn failed(&self, reference: &Reference, why: &ReferenceError, on_disk: &str) -> Failure {
        failed(Path::new(&self.said(&reference.path())), why, on_disk)
    }
}

/// The reference that `render` is asked for.
pub struct Referred {
    references: References,
    reference: Reference,
    /// How many times the size of its file the model has.
    scale: f64,
}

impl Referred {
    /// Of a model that is opened, by its name or by its file.
    pub fn of(opened: &Opened, model: &Path, given: &str) -> Result<Self, Failure> {
        let refused = |why: ReferenceError| failed(Path::new(REFERENCES), &why, "unreadable");
        let references = References::of(&opened.folder).map_err(refused)?;
        let listed = references.of_model(&opened.real).map_err(refused)?;
        let whose = ("this model", references.root());
        let reference = find(listed, given, whose).map_err(|failure| {
            // A file that is not understood is named already.
            if failure.is_unreadable() {
                failure
            } else {
                failure.of(model)
            }
        })?;
        Ok(Self {
            references,
            reference,
            scale: opened.scale(),
        })
    }

    pub fn viewpoint(&self) -> Viewpoint {
        Viewpoint::Exact(self.reference.stood.at(self.scale).into())
    }

    /// Its picture, and where it is put.
    pub fn photo(&self, limits: &Limits) -> Result<(Photo, Placed), Failure> {
        let photo = self.references.photo(&self.reference, limits);
        let photo = photo.map_err(|why| {
            failed(
                Path::new(&self.reference.picture_path()),
                &why,
                "unreadable",
            )
        })?;
        Ok((photo, self.reference.placed))
    }

    /// A render is not written over it.
    pub fn never_its_picture(&self, output: &Path) -> Result<(), Failure> {
        let picture = self.references.root().join(self.reference.picture_path());
        let [output_is, picture] = [output, &picture].map(fs::canonicalize);
        if let (Ok(output_is), Ok(picture)) = (output_is, picture)
            && output_is == picture
        {
            let what = "this file is the picture of the reference: it is never written over";
            return Err(Failure::usage_of(output, what));
        }
        Ok(())
    }

    pub fn named(self) -> Named {
        Named {
            file: file_of(&self.reference),
            name: self.reference.name,
        }
    }
}

/// The reference that is meant, by its name or by its file, with or without `.toml`. A file that ends
/// so is one that is meant; otherwise a name and a file both count, and two references are refused.
fn find(listed: Listed, given: &str, (whose, root): (&str, &Path)) -> Result<Reference, Failure> {
    let all = &listed.references;
    let found = matching(all, given, |it| (&it.file, &it.name));
    match found[..] {
        [one] => return Ok(one.clone()),
        [] => {}
        _ => {
            let files: Vec<_> = found.iter().map(|it| word(&it.file)).collect();
            let what = format!(
                "{} references are `{given}`: give one by its file, {}",
                grouped(found.len() as u64),
                files.join(" or ")
            );
            return Err(Failure::usage(what));
        }
    }
    // A file that is asked for and is not understood is not one that is missing.
    if let Some((path, why)) = listed.unread.iter().find(|(path, _)| is_file(path, given)) {
        let file = Path::new(REFERENCES).join(path.file_name().unwrap_or_default());
        return Err(failed(&file, why, "unreadable"));
    }
    let mut what = format!("{whose} has no reference `{given}`");
    if all.is_empty() {
        what.push_str(": it has none");
    } else {
        let names = some_of(all.iter().map(|it| it.name.as_str()));
        what.push_str(&format!(". It has {names}"));
    }
    if !listed.unread.is_empty() {
        let count = listed.unread.len();
        what.push_str(&format!(
            ". Files that are not understood: {}, and {} says them",
            grouped(count as u64),
            listing("references", root)
        ));
    }
    Err(Failure::usage(what))
}

fn file_of(reference: &Reference) -> String {
    format!("{}{ENDING}", reference.file)
}

/// `on_disk` is the word for what the disk refuses.
fn failed(file: &Path, why: &ReferenceError, on_disk: &str) -> Failure {
    let kind = match why {
        ReferenceError::Taken(_)
        | ReferenceError::Number(_)
        | ReferenceError::Kept(KeptError::NotAName) => return Failure::usage(why.to_string()),
        // They name the picture, and it is the file.
        ReferenceError::Picture(_, why) => return Failure::unreadable(file, why.to_string()),
        ReferenceError::Damaged(_, why) => {
            return Failure::of_kind(Code::Unreadable, "damaged", Some(file), why.as_str());
        }
        ReferenceError::Kept(KeptError::Text(_)) => "not_understood",
        ReferenceError::Model(_) => "unreadable",
        ReferenceError::Kept(_) => on_disk,
    };
    Failure::of_kind(Code::Unreadable, kind, Some(file), why.to_string())
}

fn warn(listing: &Listing) {
    for unread in &listing.unread {
        output::message_line("warning", Some(&unread.file), None, &unread.message);
    }
    if !listing.complete {
        let what = "there are too many files: some were not looked at";
        output::message_line("warning", Some(&listing.folder), None, what);
    }
}

fn row(reference: &Entry) -> Vec<String> {
    let mut is = match reference.place {
        "over" => format!("over it at {} %", (reference.opacity * 100.0).round()),
        _ => "beside it".to_owned(),
    };
    if !reference.is_there {
        is.push_str(", the model is not there");
    }
    vec![
        shown(&reference.model),
        shown(&reference.name),
        shown(&reference.file),
        is,
    ]
}

fn text(listing: &Listing) -> String {
    if listing.references.is_empty() {
        return "no reference is kept\n".to_owned();
    }
    let missing = |it: &Entry| {
        let mut row = row(it);
        if !it.has_picture {
            row[3].push_str(", its picture is not there");
        }
        row
    };
    let rows = table(listing.references.iter().map(missing).collect());
    let rows = rows.iter().map(|row| format!("{}\n", row.trim()));
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_is_two_numbers() {
        assert_eq!(moved("0.1,-0.25"), Ok([0.1, -0.25]));
        for text in ["", "1", "1,", "1,2,3", "a,b"] {
            assert!(moved(text).is_err(), "{text}");
        }
    }
}
