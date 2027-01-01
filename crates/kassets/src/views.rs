//! `ka views`: the views a project keeps under a name, and the one that `render` is asked for.

use std::path::{Path, PathBuf};

use clap::{Args, Subcommand, ValueEnum};
use kassets_core::Folder;
use kassets_core::eyes::{self, EyeLevel};
use kassets_core::solids::grouped;
use kassets_core::views::{KeptError, TAKEN, VIEWS, View, ViewError, Views, name_of};
use kassets_render::View as Side;
use serde::Serialize;

use crate::categories::by_folder;
use crate::inspect::table;
use crate::named::{ENDING, is_file, listing, matching, some_of, word};
use crate::output::{self, Code, Failure, shown};
use crate::render::INSIDE;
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
    /// Keep a view: where someone looks at any model from
    Keep {
        name: String,
        #[command(flatten)]
        eyes: Eyes,
        /// The light it is drawn in, when it is not the usual one: `inside` comes from every side, for
        /// what is under a roof
        #[arg(long)]
        light: Option<LightName>,
        /// Give these numbers to the view that has this name already
        #[arg(long)]
        replace: bool,
    },
    /// Rename a view. Its file keeps its own name
    Rename {
        #[arg(value_name = "NAME OR FILE")]
        view: String,
        #[arg(value_name = "NEW NAME")]
        name: String,
    },
    /// Delete a view
    Delete {
        #[arg(value_name = "NAME OR FILE")]
        view: String,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum LightName {
    Inside,
}

// The numbers of the eye level, the same for `render`. Not for the help, where it would be the one of
// the command.
#[derive(Args)]
pub struct Eyes {
    /// At eye level: the height of the eyes above the ground, in metres [default: 1.6]
    #[arg(long, value_name = "METRES", allow_hyphen_values = true)]
    eye_height: Option<f32>,
    /// At eye level: how far the model is, on the ground [default: 3]
    #[arg(long, value_name = "METRES", allow_hyphen_values = true)]
    distance: Option<f32>,
    /// At eye level: the field of view, from bottom to top [default: 60]
    #[arg(long, value_name = "DEGREES", allow_hyphen_values = true)]
    fov: Option<f32>,
    /// At eye level: the side the eyes are on, as three-quarters, front, right, back or left, or in
    /// degrees around the model: 0 in front, 90 on its right [default: three-quarters]
    #[arg(long, value_name = "SIDE OR DEGREES", value_parser = direction, allow_hyphen_values = true)]
    direction: Option<f32>,
}

impl Eyes {
    pub fn is_given(&self) -> bool {
        let given = [self.eye_height, self.distance, self.fov, self.direction];
        given.iter().any(Option::is_some)
    }

    /// Those that are not given are the usual ones.
    pub fn values(&self) -> (EyeLevel, f32) {
        let usual = EyeLevel::default();
        let eyes = EyeLevel {
            height: self.eye_height.unwrap_or(usual.height),
            distance: self.distance.unwrap_or(usual.distance),
            field_of_view: self.fov.unwrap_or(usual.field_of_view),
        };
        (eyes, self.direction.unwrap_or(eyes::THREE_QUARTERS))
    }
}

/// The side of a model that has this name.
pub fn side(name: &str) -> Option<Side> {
    Some(match name {
        "three-quarters" => Side::ThreeQuarters,
        "front" => Side::Front,
        "right" => Side::Right,
        "back" => Side::Back,
        "left" => Side::Left,
        "top" => Side::Top,
        _ => return None,
    })
}

fn direction(text: &str) -> Result<f32, &'static str> {
    let side = side(text).filter(|side| *side != Side::Top);
    let yaw = side.map(Side::yaw).or_else(|| text.trim().parse().ok());
    yaw.filter(|yaw| eyes::yaw(*yaw).is_ok())
        .ok_or("a direction is three-quarters, front, right, back, left or a number of degrees")
}

/// The side that a direction is on, or its degrees.
fn direction_words(yaw: f32) -> String {
    eyes::side(yaw).map_or_else(|| format!("{yaw}°"), str::to_owned)
}

/// A view as it is listed, with the words of its file.
#[derive(Serialize)]
struct Entry {
    name: String,
    /// The name of its file, as `--view` takes it.
    file: String,
    height: f32,
    distance: f32,
    fov: f32,
    direction: f32,
    /// `inside`, or None for the usual one.
    light: Option<&'static str>,
}

impl From<&View> for Entry {
    fn from(view: &View) -> Self {
        Self {
            name: view.name.clone(),
            file: file_of(view),
            height: view.eyes.height,
            distance: view.eyes.distance,
            fov: view.eyes.field_of_view,
            direction: view.direction,
            light: view.is_inside.then_some(INSIDE),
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
    views: Vec<Entry>,
    unread: Vec<Unread>,
    /// Whether every file was looked at.
    complete: bool,
}

#[derive(Serialize)]
struct Changed {
    /// `written`, `removed` or `unchanged`.
    action: &'static str,
    /// The file of the view, said as `folder` is.
    file: String,
    /// What it is now, or was before it was removed.
    view: Entry,
    #[serde(flatten)]
    listing: Listing,
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    let folder = listable(options.folder.as_deref())?;
    let project = Project {
        views: Views::of(&folder),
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
    let (view, action) = change.make(&project, &before)?;
    let file = project.said(&view)?;
    let after = project.list()?;
    warn(&after);
    if json {
        let body = Changed {
            action,
            file,
            view: Entry::from(&view),
            listing: after.listing,
        };
        return Ok(output::print_document(&body, Code::Done));
    }
    if action == UNCHANGED {
        return Ok(output::print("nothing to change\n", Code::Done));
    }
    let row = table(vec![row(&Entry::from(&view))]).concat();
    let text = format!("{}\n{action}: {}\n", row.trim(), shown(&file));
    Ok(output::print(&text, Code::Done))
}

const UNCHANGED: &str = "unchanged";

/// The views of the project a folder is in, and how that folder was given.
struct Project<'a> {
    views: Views,
    folder: Folder,
    given: Option<&'a Path>,
}

struct Listed {
    views: Vec<View>,
    listing: Listing,
}

impl Project<'_> {
    fn by_folder(&self, path: PathBuf) -> PathBuf {
        by_folder(path, &self.folder, self.given)
    }

    fn list(&self) -> Result<Listed, Failure> {
        let folder = self.by_folder(self.views.root().join(VIEWS));
        let listed = self.views.list();
        let listed = listed.map_err(|why| failed(&folder, &why, "unreadable"))?;
        let unread = listed.unread.into_iter().map(|(path, why)| Unread {
            file: self.by_folder(path).to_string_lossy().into_owned(),
            message: why.to_string(),
        });
        Ok(Listed {
            listing: Listing {
                folder: folder.to_string_lossy().into_owned(),
                views: listed.views.iter().map(Entry::from).collect(),
                unread: unread.collect(),
                complete: !listed.cut,
            },
            views: listed.views,
        })
    }

    /// The file of a view, as it is said.
    fn said(&self, view: &View) -> Result<String, Failure> {
        let path = self.views.path_of(view);
        let path = path.map_err(|why| failed(Path::new(VIEWS), &why, "unreadable"))?;
        Ok(self.by_folder(path).to_string_lossy().into_owned())
    }
}

impl Change {
    /// The view that was changed, as it is now or was, and the word of what was done.
    fn make(&self, project: &Project, before: &Listed) -> Result<(View, &'static str), Failure> {
        let views = &project.views;
        let refused = |view: &View, why: ViewError| match project.said(view) {
            Ok(file) => failed(Path::new(&file), &why, "unwritable"),
            Err(failure) => failure,
        };
        let one = |given: &str| find(&project.folder, views, given);
        let after = |was: &View, is: View| {
            let action = if *was == is { UNCHANGED } else { "written" };
            (is, action)
        };
        match self {
            Self::Keep {
                name,
                eyes,
                light,
                replace,
            } => {
                let is_inside = light.is_some();
                let (eyes, direction) = eyes.values();
                let same = named(&before.views, name);
                match same[..] {
                    [] => {
                        let kept = views.keep(name, eyes, direction, is_inside);
                        let folder = PathBuf::from(&before.listing.folder);
                        let kept = kept.map_err(|why| failed(&folder, &why, "unwritable"))?;
                        Ok((kept, "written"))
                    }
                    [one] if *replace => {
                        let kept = views.keep_over(one, eyes, direction, is_inside);
                        Ok(after(one, kept.map_err(|why| refused(one, why))?))
                    }
                    [one] => {
                        let what = format!(
                            "a view is called `{}` already, {}: --replace gives it other numbers",
                            one.name,
                            file_of(one)
                        );
                        Err(Failure::usage(what))
                    }
                    _ => Err(Failure::usage(format!(
                        "{} views are called `{}` already: rename or delete one by its file, {}",
                        grouped(same.len() as u64),
                        same[0].name,
                        files(&same).join(" or ")
                    ))),
                }
            }
            Self::Rename { view, name } => {
                let view = one(view)?;
                let mut same = named(&before.views, name).into_iter();
                if let Some(other) = same.find(|it| it.file != view.file) {
                    let (name, file) = (&other.name, file_of(other));
                    let what = format!("a view is called `{name}` already, {file}");
                    return Err(Failure::usage(what));
                }
                let renamed = views.rename(&view, name);
                let renamed = renamed.map_err(|why| refused(&view, why))?;
                Ok(after(&view, renamed))
            }
            Self::Delete { view } => {
                let view = one(view)?;
                let deleted = views.delete(&view);
                deleted.map_err(|why| refused(&view, why))?;
                Ok((view, "removed"))
            }
        }
    }
}

/// The view that was asked for, in the project of the opened folder: by its name or by its file, with
/// or without `.toml`. A file that ends so is one that is meant; otherwise a name and a file both
/// count, and two views are refused.
pub fn find(folder: &Folder, views: &Views, given: &str) -> Result<View, Failure> {
    let listed = views.list();
    let mut listed = listed.map_err(|why| failed(Path::new(VIEWS), &why, "unreadable"))?;
    let all = &listed.views;
    let found = matching(all, given, |it| (&it.file, &it.name));
    match found[..] {
        [one] => return Ok(one.clone()),
        [] => {}
        _ => {
            let (count, files) = (found.len(), files(&found).join(" or "));
            let what = format!(
                "{} views are `{given}`: give one by its file, {files}",
                grouped(count as u64)
            );
            return Err(Failure::usage(what));
        }
    }
    // A file that is asked for and is not understood is not one that is missing.
    let is_it = |(path, _): &(PathBuf, ViewError)| is_file(path, given);
    if let Some(at) = listed.unread.iter().position(is_it) {
        let (path, why) = listed.unread.swap_remove(at);
        let path = path.strip_prefix(folder.root()).unwrap_or(&path);
        return Err(failed(path, &why, "unreadable"));
    }
    let mut what = format!(
        "no view is `{given}`. There are always {}",
        TAKEN.join(", ")
    );
    if all.is_empty() {
        what.push_str("; the project keeps none");
    } else {
        let names = some_of(all.iter().map(|it| it.name.as_str()));
        what.push_str(&format!("; the project keeps {names}"));
    }
    if !listed.unread.is_empty() {
        let count = listed.unread.len();
        what.push_str(&format!(
            ". Files that are not understood: {}, and {} says them",
            grouped(count as u64),
            listing("views", views.root())
        ));
    }
    Err(Failure::usage(what))
}

/// Those of this name.
fn named<'a>(views: &'a [View], name: &str) -> Vec<&'a View> {
    let name = name_of(name);
    let of_name = views.iter().filter(|it| Some(&it.name) == name.as_ref());
    of_name.collect()
}

pub fn file_of(view: &View) -> String {
    format!("{}{ENDING}", view.file)
}

fn files(views: &[&View]) -> Vec<String> {
    views.iter().map(|view| word(&view.file)).collect()
}

/// `on_disk` is the word for what the disk refuses.
fn failed(file: &Path, why: &ViewError, on_disk: &str) -> Failure {
    let kind = match why {
        ViewError::Taken(_) | ViewError::Number(_) | ViewError::Kept(KeptError::NotAName) => {
            return Failure::usage(why.to_string());
        }
        ViewError::Kept(KeptError::Text(_)) => "not_understood",
        ViewError::Kept(_) => on_disk,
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

fn row(view: &Entry) -> Vec<String> {
    vec![
        shown(&view.name),
        shown(&view.file),
        format!("{} m high", view.height),
        format!("{} m away", view.distance),
        format!("{}°", view.fov),
        direction_words(view.direction),
        view.light.unwrap_or_default().to_owned(),
    ]
}

fn text(listing: &Listing) -> String {
    if listing.views.is_empty() {
        return "no view is kept\n".to_owned();
    }
    let rows = table(listing.views.iter().map(row).collect());
    let rows = rows.iter().map(|row| format!("{}\n", row.trim()));
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_name_that_is_taken_is_a_side_or_the_eye_level() {
        for name in TAKEN {
            assert_eq!(side(name).is_none(), name == "eye-level", "{name}");
            // The core gives them the same names.
            if let Some(side) = side(name).filter(|side| *side != Side::Top) {
                assert_eq!(eyes::side(side.yaw()), Some(name));
            }
        }
        assert_eq!(Side::ThreeQuarters.yaw(), eyes::THREE_QUARTERS);
    }

    #[test]
    fn a_direction_is_a_side_or_degrees() {
        for (text, yaw, words) in [
            ("three-quarters", 35.0, "three-quarters"),
            ("left", -90.0, "left"),
            ("90", 90.0, "right"),
            ("-12.5", -12.5, "-12.5°"),
            ("175", 175.0, "back"),
        ] {
            assert_eq!(direction(text), Ok(yaw));
            assert_eq!(direction_words(yaw), words);
        }
        for text in ["top", "eye-level", "", "nan", "inf", "35°"] {
            assert!(direction(text).is_err(), "{text}");
        }
    }
}
